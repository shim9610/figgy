//! Tests for the review items without a repro in `review_repro.rs` (B8–B13,
//! R1, R2, A8 and the key nit). Each fails on 2541e6d4.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::{
    Candles, DataIndex, FiggyContext, FiggyOptions, FiggyStyle, Heatmap, Legend, Line,
    MonotonicBuffer, MonotonicGroup, MonotonicLine, MonotonicPlot, MonotonicSlices, PieChart, Plot,
    PlotBounds, PlotResponse, Points, PolarPlot, Slice,
};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

/// A render state whose device holds at most `bytes` in one binding.
fn small_render_state(bytes: u64) -> egui_wgpu::RenderState {
    let mut setup = default_wgpu_setup();
    if let egui_wgpu::WgpuSetup::CreateNew(create) = &mut setup {
        let base = create.device_descriptor.clone();
        create.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = base(adapter);
            descriptor.required_limits.max_storage_buffer_binding_size = bytes;
            descriptor.required_limits.max_buffer_size = bytes;
            descriptor
        });
    }
    create_render_state(setup, egui_wgpu::RendererOptions::PREDICTABLE)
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

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn click<S>(h: &mut Harness<'_, S>, at: egui::Pos2) {
    h.hover_at(at);
    h.step();
    h.event(button(at, true));
    h.step();
    h.event(button(at, false));
    h.run_steps(3);
}

#[derive(Default, Clone, Debug)]
struct Seen {
    id: Option<egui::Id>,
    rect: Option<egui::Rect>,
    plot_rect: Option<egui::Rect>,
    bounds: Option<PlotBounds>,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    keys: bool,
    errors: Vec<String>,
}

impl Seen {
    fn record<R>(&mut self, r: &PlotResponse<R>) {
        self.id = Some(r.id);
        self.rect = Some(r.response.rect);
        self.plot_rect = r.plot_rect;
        self.bounds = r.bounds;
        self.hovered = r.hovered_data.clone();
        self.selected = r.selected_data.clone();
        self.keys |= r.interaction.consumed.keys;
        if let Some(e) = &r.error {
            self.errors.push(e.to_string());
        }
    }
}

/// Where data `[x, y]` is on screen, from the last frame's bounds.
fn screen(seen: &Seen, [x, y]: [f64; 2]) -> egui::Pos2 {
    let rect = seen.plot_rect.expect("plot rect");
    let b = seen.bounds.expect("bounds");
    let fx = (x - b.min[0]) / (b.max[0] - b.min[0]);
    let fy = (y - b.min[1]) / (b.max[1] - b.min[1]);
    egui::pos2(
        rect.left() + fx as f32 * rect.width(),
        rect.bottom() - fy as f32 * rect.height(),
    )
}

fn colourful(p: &image::Rgba<u8>) -> bool {
    let [r, g, b, _] = p.0;
    r.max(g).max(b) - r.min(g).min(b) > 60
}

// ---- B8. the host's radius label ray after the first frame ----

struct Ray {
    ray: f64,
}

#[test]
fn a_host_radius_label_angle_change_moves_the_labels() {
    let rs = render_state();
    let theta: Vec<f64> = (0..=360).map(f64::from).collect();
    let r: Vec<f64> = theta.iter().map(|t| 2.0 + t.to_radians().cos()).collect();
    let mut h = harness(
        &rs,
        move |ui, s: &mut Ray| {
            PolarPlot::new("ray")
                .radius_label_angle(s.ray)
                .show(ui, |plot| {
                    plot.line(Line::new("r", theta.as_slice(), r.as_slice()));
                });
        },
        Ray { ray: 30.0 },
    );
    h.run_steps(3);
    let before = h.render().expect("render");
    h.state_mut().ray = 150.0;
    h.run_steps(3);
    let after = h.render().expect("render");
    let changed = before
        .pixels()
        .zip(after.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed > 50,
        "the radius labels move: {changed} pixels changed"
    );
}

// ---- B9. the colour bar scales with the display ----

struct Heat {
    x: Vec<f64>,
    y: Vec<f64>,
    columns: Vec<Vec<f64>>,
    seen: Seen,
}

fn heat() -> Heat {
    Heat {
        x: (0..20).map(f64::from).collect(),
        y: (0..10).map(f64::from).collect(),
        columns: (0..20)
            .map(|i| (0..10).map(|j| f64::from(i * j)).collect())
            .collect(),
        seen: Seen::default(),
    }
}

fn bar_width(ppp: f32) -> u32 {
    let rs = render_state();
    let mut h = harness_at(
        &rs,
        ppp,
        |ui, s: &mut Heat| {
            let r = Plot::new("heat")
                .style(FiggyStyle::from_visuals(&egui::Visuals::dark()))
                .show(ui, |plot| {
                    plot.heatmap(Heatmap::new(
                        "h",
                        s.x.as_slice(),
                        s.y.as_slice(),
                        s.columns.iter().map(Vec::as_slice),
                    ));
                });
            s.seen.record(&r);
        },
        heat(),
    );
    h.run_steps(3);
    let image = h.render().expect("render");
    let plot = h.state().seen.plot_rect.expect("plot rect");
    let row = (plot.center().y * ppp) as u32;
    let start = ((plot.right() + 2.0) * ppp) as u32;
    // The first colourful run right of the plot: the bar.
    let mut x = start;
    while x < image.width() && !colourful(image.get_pixel(x, row)) {
        x += 1;
    }
    let first = x;
    while x < image.width() && colourful(image.get_pixel(x, row)) {
        x += 1;
    }
    x - first
}

#[test]
fn the_colour_bar_scales_with_pixels_per_point() {
    let one = bar_width(1.0);
    let two = bar_width(2.0);
    assert!(one > 4, "the bar draws: {one}");
    assert!(
        two * 10 >= one * 17,
        "the bar is about twice as wide at 2x: {one} -> {two}"
    );
}

// ---- B10. a pie too small to draw reports it ----

#[test]
fn a_pie_too_small_to_draw_reports_an_error_and_exports_it() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Seen| {
            let r = PieChart::new("small")
                .width(120.0)
                .height(120.0)
                .show(ui, |pie| {
                    pie.slice(Slice::new("a", 1.0));
                    pie.slice(Slice::new("b", 2.0));
                });
            s.record(&r);
        },
        Seen::default(),
    );
    h.run_steps(2);
    assert!(
        !h.state().errors.is_empty(),
        "a pie the renderer cannot lay out reports it"
    );
    let id = h.state().id.expect("id");
    let error = egui_figure::export_png(&h.ctx, id, egui_figure::ExportScale::X1)
        .expect_err("too small to export");
    assert!(
        !matches!(error, egui_figure::Error::UnknownWidget),
        "the renderer's size error, not UnknownWidget: {error}"
    );
}

// ---- B11. a release while the widget was hidden ----

struct Hidden {
    shown: bool,
    x: Vec<f64>,
    y: Vec<f64>,
    seen: Seen,
}

#[test]
fn a_release_while_the_plot_was_hidden_ends_the_gesture() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Hidden| {
            if !s.shown {
                ui.label("hidden");
                return;
            }
            let r = Plot::new("hidden").allow_drag(false).show(ui, |plot| {
                plot.points(Points::new("p", s.x.as_slice(), s.y.as_slice()).radius(5.0));
            });
            s.seen.record(&r);
        },
        Hidden {
            shown: true,
            x: (0..10).map(f64::from).collect(),
            y: vec![0.0; 10],
            seen: Seen::default(),
        },
    );
    h.run_steps(3);
    let at = screen(&h.state().seen, [5.0, 0.0]);
    let off = at + egui::vec2(0.0, 60.0);
    // A press on the plot, then the plot goes while the button is down
    // and comes back after the release.
    h.hover_at(off);
    h.step();
    h.event(button(off, true));
    h.step();
    h.state_mut().shown = false;
    h.run_steps(2);
    h.event(button(off, false));
    h.run_steps(2);
    h.state_mut().shown = true;
    h.run_steps(2);
    h.hover_at(at);
    h.run_steps(5);
    assert!(
        matches!(
            h.state().seen.hovered,
            Some(DataIndex::Point { index: 5, .. })
        ),
        "the hover picks again: {:?}",
        h.state().seen.hovered
    );
}

#[test]
fn a_pie_released_while_hidden_hovers_again() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Hidden| {
            if !s.shown {
                ui.label("hidden");
                return;
            }
            let r = PieChart::new("pie")
                .title("Pie")
                .edit_decorations(true)
                .width(400.0)
                .height(300.0)
                .show(ui, |pie| {
                    pie.slice(Slice::new("a", 1.0));
                    pie.slice(Slice::new("b", 1.0));
                });
            s.seen.record(&r);
        },
        Hidden {
            shown: true,
            x: Vec::new(),
            y: Vec::new(),
            seen: Seen::default(),
        },
    );
    h.run_steps(3);
    let rect = h.state().seen.rect.expect("rect");
    // The title: the topmost bright ink in the widget's top band, where a
    // decoration drag starts.
    let before = h.render().expect("render");
    let ground = *before.get_pixel(rect.left() as u32 + 2, rect.top() as u32 + 2);
    let ink = |p: &image::Rgba<u8>| {
        (0..3)
            .map(|c| u32::from(p.0[c].abs_diff(ground.0[c])))
            .sum::<u32>()
            > 150
    };
    let title = (rect.top() as u32 + 2..rect.top() as u32 + 60)
        .flat_map(|y| (rect.left() as u32 + 2..rect.right() as u32 - 2).map(move |x| (x, y)))
        .find(|&(x, y)| ink(before.get_pixel(x, y)))
        .map(|(x, y)| egui::pos2(x as f32 + 1.0, y as f32 + 3.0))
        .expect("the title's ink");
    h.hover_at(title);
    h.step();
    h.event(button(title, true));
    h.step();
    h.event(egui::Event::PointerMoved(title + egui::vec2(10.0, 0.0)));
    h.step();
    h.event(egui::Event::PointerMoved(title + egui::vec2(20.0, 0.0)));
    h.step();
    let dragged = h.render().expect("render");
    assert_ne!(before.as_raw(), dragged.as_raw(), "the title drag started");
    h.state_mut().shown = false;
    h.run_steps(2);
    h.event(button(title + egui::vec2(20.0, 0.0), false));
    h.run_steps(2);
    h.state_mut().shown = true;
    h.run_steps(2);
    let pie = h.state().seen.plot_rect.unwrap_or(rect);
    h.hover_at(pie.center() + egui::vec2(30.0, 0.0));
    h.run_steps(5);
    assert!(
        h.state().seen.hovered.is_some(),
        "the pie hovers again after a release it did not see"
    );
}

// ---- B12. the colour bar goes with the last item that read it ----

#[test]
fn a_removed_heatmap_takes_its_colour_bar() {
    struct Both {
        with_heat: bool,
        heat: Heat,
        lx: Vec<f64>,
        ly: Vec<f64>,
    }
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Both| {
            let r = Plot::new("both")
                .style(FiggyStyle::from_visuals(&egui::Visuals::dark()))
                .show(ui, |plot| {
                    if s.with_heat {
                        plot.heatmap(Heatmap::new(
                            "h",
                            s.heat.x.as_slice(),
                            s.heat.y.as_slice(),
                            s.heat.columns.iter().map(Vec::as_slice),
                        ));
                    }
                    plot.line(
                        Line::new("l", s.lx.as_slice(), s.ly.as_slice()).color(egui::Color32::GRAY),
                    );
                });
            s.heat.seen.record(&r);
        },
        Both {
            with_heat: true,
            heat: heat(),
            lx: (0..20).map(f64::from).collect(),
            ly: (0..20).map(|i| f64::from(i) / 2.0).collect(),
        },
    );
    h.run_steps(3);
    let right_of_plot = |h: &mut Harness<'_, Both>| {
        let image = h.render().expect("render");
        let plot = h.state().heat.seen.plot_rect.expect("plot rect");
        image
            .enumerate_pixels()
            .filter(|(x, y, p)| {
                *x as f32 > plot.right() + 2.0
                    && (*y as f32) > plot.top()
                    && (*y as f32) < plot.bottom()
                    && colourful(p)
            })
            .count()
    };
    let with_bar = right_of_plot(&mut h);
    assert!(with_bar > 100, "the bar draws: {with_bar}");
    h.state_mut().with_heat = false;
    h.run_steps(3);
    let without = right_of_plot(&mut h);
    assert!(without < 10, "the bar went with the heatmap: {without}");
}

// ---- B13. forget clears the plot's memory, and a refusal retries ----

struct Zoomed {
    x: Vec<f64>,
    y: Vec<f64>,
    seen: Seen,
}

#[test]
fn forget_clears_the_plots_memory() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Zoomed| {
            let r = Plot::new("zoomed").show(ui, |plot| {
                plot.line(Line::new("l", s.x.as_slice(), s.y.as_slice()));
            });
            s.seen.record(&r);
        },
        Zoomed {
            x: (0..100).map(f64::from).collect(),
            y: (0..100).map(|i| (f64::from(i) * 0.1).sin()).collect(),
            seen: Seen::default(),
        },
    );
    h.run_steps(3);
    let fitted = h.state().seen.bounds.expect("bounds");
    let center = h.state().seen.plot_rect.expect("plot").center();
    h.hover_at(center);
    h.step();
    h.event(egui::Event::Zoom(3.0));
    h.run_steps(3);
    assert_ne!(h.state().seen.bounds, Some(fitted), "zoomed");
    let id = h.state().seen.id.expect("id");
    let ctx = h.ctx.clone();
    FiggyContext::get(&ctx)
        .expect("context")
        .forget(&ctx, id)
        .expect("forget");
    h.hover_at(egui::pos2(1.0, 1.0));
    h.run_steps(3);
    assert_eq!(
        h.state().seen.bounds,
        Some(fitted),
        "a forgotten plot starts afresh, not at the zoom its memory kept"
    );
}

struct Two {
    show_b: bool,
    a: (Vec<f64>, Vec<f64>),
    b: (Vec<f64>, Vec<f64>),
    a_error: Option<String>,
    b_id: Option<egui::Id>,
}

#[test]
fn a_refused_plot_retries_once_memory_was_freed() {
    // 4 MiB: 524,288 values. b holds 600k, a needs 600k.
    let rs = small_render_state(4 << 20);
    let column =
        |n: usize| -> (Vec<f64>, Vec<f64>) { ((0..n).map(|i| i as f64).collect(), vec![1.0; n]) };
    let mut h = harness(
        &rs,
        |ui, s: &mut Two| {
            ui.horizontal(|ui| {
                if s.show_b {
                    let r = Plot::new("b").width(200.0).height(200.0).show(ui, |plot| {
                        plot.line(Line::new("b", s.b.0.as_slice(), s.b.1.as_slice()));
                    });
                    s.b_id = Some(r.id);
                }
                let r = Plot::new("a").width(200.0).height(200.0).show(ui, |plot| {
                    plot.line(Line::new("a", s.a.0.as_slice(), s.a.1.as_slice()));
                });
                s.a_error = r.error.as_ref().map(ToString::to_string);
            });
        },
        Two {
            show_b: true,
            a: column(150_000),
            b: column(150_000),
            a_error: None,
            b_id: None,
        },
    );
    h.run_steps(3);
    assert!(h.state().a_error.is_some(), "a does not fit beside b");
    let id = h.state().b_id.expect("b");
    h.state_mut().show_b = false;
    let ctx = h.ctx.clone();
    FiggyContext::get(&ctx)
        .expect("context")
        .forget(&ctx, id)
        .expect("forget");
    h.run_steps(3);
    assert_eq!(h.state().a_error, None, "a fits once b was forgotten");
}

// ---- R1. every candle series whose summary changed ends its selection ----

struct Market {
    x: Vec<f64>,
    open: [Vec<f64>; 2],
    high: [Vec<f64>; 2],
    low: [Vec<f64>; 2],
    close: [Vec<f64>; 2],
    seen: Seen,
}

#[test]
fn a_selection_on_the_first_of_two_summarised_candle_series_ends() {
    let n = 20_000;
    let series = |base: f64| {
        let open: Vec<f64> = (0..n).map(|i| base + (i as f64 * 0.01).sin()).collect();
        let close: Vec<f64> = open.iter().map(|o| o + 0.5).collect();
        let high: Vec<f64> = close.iter().map(|c| c + 1.0).collect();
        let low: Vec<f64> = open.iter().map(|o| o - 1.0).collect();
        (open, high, low, close)
    };
    let (o0, h0, l0, c0) = series(100.0);
    let (o1, h1, l1, c1) = series(0.0);
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, m: &mut Market| {
            let r = Plot::new("market").show(ui, |plot| {
                for k in 0..2 {
                    plot.candles(Candles::new(
                        format!("c{k}"),
                        m.x.as_slice(),
                        &m.open[k],
                        &m.high[k],
                        &m.low[k],
                        &m.close[k],
                    ));
                }
            });
            m.seen.record(&r);
        },
        Market {
            x: (0..n).map(|i| i as f64).collect(),
            open: [o0, o1],
            high: [h0, h1],
            low: [l0, l1],
            close: [c0, c1],
            seen: Seen::default(),
        },
    );
    h.run_steps(3);
    let mid = h.state().seen.bounds.expect("bounds");
    let x = (mid.min[0] + mid.max[0]) / 2.0;
    let at = screen(&h.state().seen, [x, 100.5]);
    click(&mut h, at);
    let selected = h.state().seen.selected.clone();
    assert!(
        matches!(&selected, Some(DataIndex::Range { series_id, .. }) if series_id == "item0"),
        "a summary candle of the first series: {selected:?}"
    );
    // A zoom in changes both series' summary level.
    h.hover_at(at);
    h.step();
    for _ in 0..3 {
        h.event(egui::Event::Zoom(4.0));
        h.step();
    }
    h.run_steps(3);
    assert_eq!(
        h.state().seen.selected,
        None,
        "the first series' summary changed: its selection ends"
    );
}

// ---- R2. a live selection on a line whose index another took ----

struct Lines {
    with_first: bool,
    a: Vec<f32>,
    b: Vec<f32>,
    seen: Seen,
}

#[test]
fn a_live_selection_stays_on_its_line_when_an_earlier_line_goes() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, g: &mut Lines| {
            let channels = [g.a.as_slice(), g.b.as_slice()];
            let source = MonotonicSlices::new(0.0, 1.0, &channels);
            let r = MonotonicPlot::new("lines")
                .legend(Legend::default())
                .show(ui, |plot| {
                    let mut group = MonotonicGroup::new("daq", &source);
                    if g.with_first {
                        group = group.line(MonotonicLine::new("a").channel(0));
                    }
                    plot.group(group.line(MonotonicLine::new("b").channel(1)));
                });
            g.seen.record(&r);
        },
        Lines {
            with_first: true,
            a: vec![0.0; 200],
            b: vec![10.0; 200],
            seen: Seen::default(),
        },
    );
    h.run_steps(3);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    let at = screen(&h.state().seen, [100.0, 10.0]);
    click(&mut h, at);
    let selected = h.state().seen.selected.clone();
    assert!(
        matches!(&selected, Some(DataIndex::Point { series_id, .. }) if series_id == "daq/b"),
        "a sample of b: {selected:?}"
    );
    h.state_mut().with_first = false;
    h.run_steps(3);
    assert_eq!(
        h.state().seen.selected,
        selected,
        "the selection stays on b, now the only line"
    );
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
}

// ---- A8. retain after pushes keeps the newest samples ----

#[test]
fn retain_after_pushes_keeps_the_newest_samples() {
    let mut buffer = MonotonicBuffer::<f32>::new(1, 0.0, 1.0);
    let values: Vec<f32> = (0..10).map(|i| i as f32).collect();
    buffer.push(&[values.as_slice()]).expect("push");
    let buffer = buffer.retain(4);
    assert_eq!(buffer.len(), 4, "the newest four are kept");
    assert_eq!(buffer.start(), 6.0, "starting at sample 6");
    assert_eq!(buffer.newest(), 9.0);
}

// ---- nit: select(false) leaves the keys to the parent ----

#[test]
fn select_off_takes_no_key() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Zoomed| {
            let r = Plot::new("keys").select(false).show(ui, |plot| {
                plot.line(Line::new("l", s.x.as_slice(), s.y.as_slice()));
            });
            s.seen.record(&r);
        },
        Zoomed {
            x: (0..10).map(f64::from).collect(),
            y: (0..10).map(f64::from).collect(),
            seen: Seen::default(),
        },
    );
    h.run_steps(2);
    let center = h.state().seen.plot_rect.expect("plot").center();
    click(&mut h, center);
    h.key_press(egui::Key::ArrowRight);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().seen.keys, "no key is taken with select off");
}

// ---- Re-review: N2, N3, N4 and the B5 box span ----

struct Named {
    frame: u64,
    x: Vec<f64>,
    y: Vec<f64>,
    id: Option<egui::Id>,
}

#[test]
fn a_name_carrying_a_live_value_uploads_and_fits_nothing_again() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Named| {
            s.frame += 1;
            let r = Plot::new("named").show(ui, |plot| {
                // A label carrying a live value sets an id (F1).
                plot.line(
                    Line::new(
                        format!("signal ({} fps)", s.frame),
                        s.x.as_slice(),
                        s.y.as_slice(),
                    )
                    .id(egui::Id::unique("signal")),
                );
            });
            s.id = Some(r.id);
        },
        Named {
            frame: 0,
            x: (0..100_000).map(|i| i as f64).collect(),
            y: (0..100_000).map(|i| (i as f64 * 1e-3).sin()).collect(),
            id: None,
        },
    );
    h.run_steps(3);
    let id = h.state().id.expect("id");
    let figgy = FiggyContext::get(&h.ctx).expect("context");
    let uploads = figgy.upload_attempts(id).expect("uploads");
    let fits = figgy.plot_stats(id).expect("stats").expect("shown").fits;
    h.run_steps(10);
    assert_eq!(
        figgy.upload_attempts(id).expect("uploads"),
        uploads,
        "a renamed item keeps its columns"
    );
    assert_eq!(
        figgy.plot_stats(id).expect("stats").expect("shown").fits,
        fits,
        "a rename asks no fit"
    );
}

struct Pair {
    with_first: bool,
    first: (Vec<f64>, Vec<f64>),
    second: (Vec<f64>, Vec<f64>),
    swap: bool,
    seen: Seen,
}

fn pair() -> Pair {
    let n = 100;
    Pair {
        with_first: true,
        first: ((0..n).map(|i| i as f64).collect(), vec![0.0; n]),
        second: ((0..n).map(|i| i as f64).collect(), vec![1000.0; n]),
        swap: false,
        seen: Seen::default(),
    }
}

#[test]
fn removing_the_first_of_two_unnamed_lines_draws_the_second_s_data() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Pair| {
            let r = Plot::new("unnamed").show(ui, |plot| {
                if s.with_first {
                    plot.line(Line::new("", s.first.0.as_slice(), s.first.1.as_slice()));
                }
                plot.line(Line::new("", s.second.0.as_slice(), s.second.1.as_slice()));
            });
            s.seen.record(&r);
        },
        pair(),
    );
    h.run_steps(3);
    h.state_mut().with_first = false;
    h.run_steps(3);
    let bounds = h.state().seen.bounds.expect("bounds");
    assert!(
        bounds.min[1] >= 900.0,
        "only the second line (y = 1000) is drawn: {bounds:?}"
    );
}

#[test]
fn items_with_ids_keep_their_columns_when_reordered() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Pair| {
            let r = Plot::new("ids").show(ui, |plot| {
                let a = Line::new("same", s.first.0.as_slice(), s.first.1.as_slice())
                    .id(egui::Id::unique("a"));
                let b = Line::new("same", s.second.0.as_slice(), s.second.1.as_slice())
                    .id(egui::Id::unique("b"));
                if s.swap {
                    plot.line(b);
                    plot.line(a);
                } else {
                    plot.line(a);
                    plot.line(b);
                }
            });
            s.seen.record(&r);
        },
        pair(),
    );
    h.run_steps(3);
    let id = h.state().seen.id.expect("id");
    let figgy = FiggyContext::get(&h.ctx).expect("context");
    let uploads = figgy.upload_attempts(id).expect("uploads");
    h.state_mut().swap = true;
    h.run_steps(3);
    assert_eq!(
        figgy.upload_attempts(id).expect("uploads"),
        uploads,
        "reordered items with ids upload nothing again"
    );
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
}

struct Grow {
    n: usize,
    revision: u64,
    a: Seen,
    b: Seen,
}

#[test]
fn a_linked_plot_keeps_fitting_its_own_growing_data() {
    let rs = render_state();
    let group = egui::Id::unique("grow group");
    let mut h = harness(
        &rs,
        move |ui, s: &mut Grow| {
            let xs: Vec<f64> = (0..s.n).map(|i| i as f64).collect();
            ui.horizontal(|ui| {
                let r = Plot::new("ga")
                    .width(230.0)
                    .height(300.0)
                    .link_axis(group, [true, true])
                    .show(ui, |plot| {
                        const X: [f64; 2] = [0.0, 9.0];
                        plot.line(Line::new("a", &X[..], &X[..]));
                    });
                s.a.record(&r);
                let r = Plot::new("gb")
                    .width(230.0)
                    .height(300.0)
                    .link_axis(group, [true, true])
                    .show(ui, |plot| {
                        plot.line(
                            Line::new("b", xs.as_slice(), xs.as_slice()).revision(s.revision),
                        );
                    });
                s.b.record(&r);
            });
        },
        Grow {
            n: 10,
            revision: 0,
            a: Seen::default(),
            b: Seen::default(),
        },
    );
    h.run_steps(3);
    for step in 1..=10 {
        h.state_mut().n = 10 + step * 10;
        h.state_mut().revision = step as u64;
        h.run_steps(2);
    }
    let b = h.state().b.bounds.expect("bounds");
    assert!(
        b.max[0] >= 109.0,
        "the linked plot follows its own data to 109: {b:?}"
    );
}

#[test]
fn a_live_box_into_the_right_margin_starts_where_it_was_pressed() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Seen| {
            let samples: Vec<f32> = (0..4000).map(|i| (i as f32 * 0.02).sin()).collect();
            let channels = [samples.as_slice()];
            let source = MonotonicSlices::new(0.0, 1e-3, &channels);
            let r = MonotonicPlot::new("live").show(ui, |plot| {
                plot.group(MonotonicGroup::new("g", &source).line(MonotonicLine::new("l")));
            });
            s.record(&r);
        },
        Seen::default(),
    );
    h.run_steps(3);
    let seen = h.state().clone();
    let plot = seen.plot_rect.expect("plot");
    let rect = seen.rect.expect("rect");
    let before = seen.bounds.expect("bounds");
    let from = egui::pos2(plot.center().x, plot.top() + 10.0);
    let pressed_x = before.min[0]
        + (before.max[0] - before.min[0]) * f64::from((from.x - plot.left()) / plot.width());
    let to = egui::pos2((plot.right() + rect.right()) / 2.0, plot.bottom() - 10.0);
    h.hover_at(from);
    h.step();
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Secondary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    for k in 1..=6 {
        h.event(egui::Event::PointerMoved(
            from + (to - from) * (k as f32 / 6.0),
        ));
        h.step();
    }
    h.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(3);
    let after = h.state().bounds.expect("bounds");
    let column = (before.max[0] - before.min[0]) / f64::from(plot.width());
    assert!(
        (after.min[0] - pressed_x).abs() <= 3.0 * column,
        "the window starts where the box was pressed: {} vs {pressed_x}",
        after.min[0]
    );
}

// ---- Final pass: F1 and F3 ----

struct Combo {
    which: usize,
    x: Vec<f64>,
    sets: [Vec<f64>; 2],
    seen: Seen,
}

#[test]
fn switching_a_line_to_another_dataset_of_equal_length_draws_the_new_data() {
    let rs = render_state();
    let names = ["temperature", "pressure"];
    let mut h = harness(
        &rs,
        move |ui, s: &mut Combo| {
            let r = Plot::new("combo").show(ui, |plot| {
                plot.line(Line::new(
                    names[s.which],
                    s.x.as_slice(),
                    s.sets[s.which].as_slice(),
                ));
            });
            s.seen.record(&r);
        },
        Combo {
            which: 0,
            x: (0..100).map(f64::from).collect(),
            sets: [vec![0.0; 100], vec![1000.0; 100]],
            seen: Seen::default(),
        },
    );
    h.run_steps(3);
    h.state_mut().which = 1;
    h.run_steps(3);
    let b = h.state().seen.bounds.expect("bounds");
    assert!(
        b.min[1] >= 900.0,
        "pressure (y = 1000) draws its own data: {b:?}"
    );
}

#[test]
fn a_one_axis_link_leaves_the_other_axis_fitting_its_own_data() {
    let rs = render_state();
    let group = egui::Id::unique("x only");
    let mut h = harness(
        &rs,
        move |ui, s: &mut Grow| {
            let xs: Vec<f64> = (0..s.n).map(|i| i as f64).collect();
            ui.horizontal(|ui| {
                let r = Plot::new("xa")
                    .width(230.0)
                    .height(300.0)
                    .link_axis(group, [true, false])
                    .show(ui, |plot| {
                        const X: [f64; 2] = [0.0, 9.0];
                        plot.line(Line::new("a", &X[..], &X[..]));
                    });
                s.a.record(&r);
                let r = Plot::new("xb")
                    .width(230.0)
                    .height(300.0)
                    .link_axis(group, [true, false])
                    .show(ui, |plot| {
                        plot.line(
                            Line::new("b", xs.as_slice(), xs.as_slice()).revision(s.revision),
                        );
                    });
                s.b.record(&r);
            });
        },
        Grow {
            n: 10,
            revision: 0,
            a: Seen::default(),
            b: Seen::default(),
        },
    );
    h.run_steps(3);
    for step in 1..=10 {
        h.state_mut().n = 10 + step * 10;
        h.state_mut().revision = step as u64;
        h.run_steps(2);
    }
    let b = h.state().b.bounds.expect("bounds");
    assert!(b.max[0] >= 109.0, "b keeps fitting its own data: {b:?}");
}

// ---- G1: an x-only link leaves y automatic; a y-only move marks y ----

#[test]
fn a_zoom_in_an_x_linked_plot_leaves_the_others_y_fitting_its_own_data() {
    let rs = render_state();
    let group = egui::Id::unique("g1 x only");
    let mut h = harness(
        &rs,
        move |ui, s: &mut Grow| {
            let xs: Vec<f64> = (0..10).map(f64::from).collect();
            let ys: Vec<f64> = (0..10).map(|i| f64::from(i) * s.n as f64 / 9.0).collect();
            ui.horizontal(|ui| {
                let r = Plot::new("g1a")
                    .width(230.0)
                    .height(300.0)
                    .link_axis(group, [true, false])
                    .show(ui, |plot| {
                        const X: [f64; 2] = [0.0, 9.0];
                        const Y: [f64; 2] = [-0.25, 0.25];
                        plot.line(Line::new("a", &X[..], &Y[..]));
                    });
                s.a.record(&r);
                let r = Plot::new("g1b")
                    .width(230.0)
                    .height(300.0)
                    .link_axis(group, [true, false])
                    .show(ui, |plot| {
                        plot.line(
                            Line::new("b", xs.as_slice(), ys.as_slice()).revision(s.revision),
                        );
                    });
                s.b.record(&r);
            });
        },
        Grow {
            n: 1,
            revision: 0,
            a: Seen::default(),
            b: Seen::default(),
        },
    );
    h.run_steps(3);
    let own = h.state().b.bounds.expect("bounds");
    let center = h.state().a.plot_rect.expect("plot").center();
    h.hover_at(center);
    h.step();
    h.event(egui::Event::Zoom(2.0));
    h.run_steps(3);
    let a = h.state().a.bounds.expect("bounds");
    let b = h.state().b.bounds.expect("bounds");
    assert_eq!(a.x(), b.x(), "x is linked");
    assert_eq!(b.y(), own.y(), "b's y is its own fit, not a's {:?}", a.y());
    h.state_mut().n = 500;
    h.state_mut().revision = 1;
    h.run_steps(3);
    let b = h.state().b.bounds.expect("bounds");
    assert!(b.max[1] >= 500.0, "b's y keeps fitting its own data: {b:?}");
    assert_eq!(
        h.state().a.bounds.expect("bounds").x(),
        b.x(),
        "x stays linked"
    );
}

#[test]
fn a_scroll_in_y_leaves_x_fitting_the_data() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Grow| {
            let xs: Vec<f64> = (0..s.n).map(|i| i as f64).collect();
            let ys: Vec<f64> = xs.iter().map(|x| (x * 0.3).sin()).collect();
            let r = Plot::new("ymove")
                .allow_scroll([false, true])
                .show(ui, |plot| {
                    plot.line(Line::new("l", xs.as_slice(), ys.as_slice()).revision(s.revision));
                });
            s.a.record(&r);
        },
        Grow {
            n: 10,
            revision: 0,
            a: Seen::default(),
            b: Seen::default(),
        },
    );
    h.run_steps(3);
    let before = h.state().a.bounds.expect("bounds");
    let center = h.state().a.plot_rect.expect("plot").center();
    h.hover_at(center);
    h.step();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 40.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    // egui smooths the wheel over frames: wait until the scroll settles.
    let mut scrolled = h.state().a.bounds.expect("bounds");
    for _ in 0..60 {
        h.step();
        let now = h.state().a.bounds.expect("bounds");
        if now == scrolled {
            break;
        }
        scrolled = now;
    }
    assert_ne!(scrolled.y(), before.y(), "the scroll moved y");
    assert_eq!(scrolled.x(), before.x(), "and not x");
    h.state_mut().n = 200;
    h.state_mut().revision = 1;
    h.run_steps(3);
    let now = h.state().a.bounds.expect("bounds");
    assert!(now.max[0] >= 199.0, "x still fits the data: {now:?}");
    assert_eq!(now.y(), scrolled.y(), "the y the user scrolled to stays");
}

// ---- #615. a pie larger than the device's texture limit ----

/// A render state whose device's largest 2D texture is `limit` pixels.
fn limited_render_state(limit: u32) -> egui_wgpu::RenderState {
    let mut setup = default_wgpu_setup();
    if let egui_wgpu::WgpuSetup::CreateNew(create) = &mut setup {
        let base = create.device_descriptor.clone();
        create.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = base(adapter);
            descriptor.required_limits.max_texture_dimension_2d = limit;
            descriptor
        });
    }
    create_render_state(setup, egui_wgpu::RendererOptions::PREDICTABLE)
}

/// A pie of 1,200 x 1,200 points at 2 pixels per point (2,400 px) on a
/// device whose texture limit is 2,048 px (egui's own font atlas needs
/// that much), inside a scroll area of 240 x 200
/// points: it draws its visible part with no error, a scroll shows the
/// rest, and a hover answers. Before #615 it reported the texture limit
/// and drew nothing.
#[test]
fn a_pie_past_the_texture_limit_draws_its_visible_part() {
    let rs = limited_render_state(2048);
    struct State {
        offset: egui::Vec2,
        seen: Seen,
    }
    let installed = rs.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(240.0, 200.0))
        .with_pixels_per_point(2.0)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(true)
        .renderer(WgpuTestRenderer::from_render_state(rs.clone()))
        .build_ui_state(
            move |ui, s: &mut State| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(
                        ui.ctx(),
                        &installed,
                        FiggyOptions::default().with_column_pool_bytes(1 << 20),
                    )
                    .expect("context");
                }
                egui::ScrollArea::both()
                    .scroll_offset(s.offset)
                    .show(ui, |ui| {
                        let r =
                            PieChart::new("large")
                                .width(1200.0)
                                .height(1200.0)
                                .show(ui, |pie| {
                                    pie.slice(Slice::new("a", 1.0).color(egui::Color32::RED));
                                    pie.slice(Slice::new("b", 3.0).color(egui::Color32::BLUE));
                                });
                        s.seen.record(&r);
                    });
            },
            State {
                // The middle of the pie.
                offset: egui::vec2(480.0, 500.0),
                seen: Seen::default(),
            },
        );
    let ink = |image: &image::RgbaImage| {
        image
            .pixels()
            .filter(|p| {
                let [r, g, b, _] = p.0;
                (r > 200 && g < 60 && b < 60) || (b > 200 && r < 60 && g < 60)
            })
            .count()
    };
    h.run_steps(3);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    let first = h.render().expect("render");
    let before = ink(&first);
    assert!(
        before > 2_000,
        "the visible part draws: {before} slice pixels"
    );
    // Scrolled toward the lower right: another part of the chart draws.
    h.state_mut().offset = egui::vec2(700.0, 760.0);
    h.run_steps(3);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    let scrolled = h.render().expect("render");
    assert!(ink(&scrolled) > 2_000, "the scrolled part draws");
    assert_ne!(
        first.as_raw(),
        scrolled.as_raw(),
        "the scroll moved the pie"
    );
    // A hover over a slice answers through the whole chart's frame: the
    // pointer in the middle of the screen, inside the pie.
    h.input_mut()
        .events
        .push(egui::Event::PointerMoved(egui::pos2(120.0, 100.0)));
    h.run_steps(3);
    assert!(h.state().seen.hovered.is_some(), "the centre is on a slice");
}

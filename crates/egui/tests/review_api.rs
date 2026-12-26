//! The API changes from the review before 0.1.0 (A1–A5, A7, A9, A10),
//! each against what 2541e6d4 did.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::{
    Error, FiggyContext, FiggyOptions, FiggyStyle, Line, MonotonicBuffer, MonotonicGroup,
    MonotonicLine, MonotonicPlot, MonotonicSlices, PieChart, Plot, Plot3D, Points3D, Slice,
    ThemeFamily,
};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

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

fn figgy<S>(h: &Harness<'_, S>) -> FiggyContext {
    FiggyContext::get(&h.ctx).expect("context")
}

// ---- A1. eviction of plots not shown, keep_alive, clear_unused ----

struct Tabs {
    tab: usize,
    keep_first: bool,
    columns: [(Vec<f64>, Vec<f64>); 3],
    errors: Vec<Option<String>>,
    reloaded: Vec<bool>,
    selected: Option<egui_figure::DataIndex>,
    plot: Option<egui::Rect>,
}

fn column(n: usize, y: f64) -> (Vec<f64>, Vec<f64>) {
    ((0..n).map(|i| i as f64).collect(), vec![y; n])
}

fn show_tab(ui: &mut egui::Ui, s: &mut Tabs) {
    let k = s.tab;
    let (x, y) = &s.columns[k];
    let r = Plot::new(("tab", k))
        .keep_alive(k == 0 && s.keep_first)
        .show(ui, |plot| {
            plot.line(Line::new("l", x.as_slice(), y.as_slice()));
        });
    s.errors[k] = r.error.as_ref().map(ToString::to_string);
    s.reloaded[k] = r.reloaded;
    if k == 0 {
        s.selected = r.selected_data.clone();
        s.plot = r.plot_rect;
    }
}

fn tabs(keep_first: bool) -> Tabs {
    // 4 MiB holds 524,288 values: two tabs of 2 x 120k fit, three do not.
    Tabs {
        tab: 0,
        keep_first,
        columns: [
            column(120_000, 1.0),
            column(120_000, 2.0),
            column(120_000, 3.0),
        ],
        errors: vec![None; 3],
        reloaded: vec![false; 3],
        selected: None,
        plot: None,
    }
}

#[test]
fn a_plot_that_would_not_fit_evicts_the_least_recently_shown() {
    let rs = small_render_state(4 << 20);
    let mut h = harness(&rs, show_tab, tabs(false));
    for tab in 0..3 {
        h.state_mut().tab = tab;
        h.run_steps(3);
        assert_eq!(h.state().errors[tab], None, "tab {tab} draws");
    }
    assert!(
        figgy(&h).evictions().expect("evictions") >= 1,
        "the third tab made room"
    );
    // Back to the first tab, evicted: it uploads again and says so.
    h.state_mut().tab = 0;
    h.step();
    assert!(h.state().reloaded[0], "the first tab reloads");
    h.run_steps(2);
    assert_eq!(h.state().errors[0], None);
    assert!(!h.state().reloaded[0], "only on the frame it reloaded");
}

#[test]
fn keep_alive_exempts_a_plot_and_the_upload_is_refused_without_room() {
    let rs = small_render_state(4 << 20);
    let mut h = harness(&rs, show_tab, tabs(true));
    h.state_mut().tab = 0;
    h.run_steps(3);
    h.state_mut().tab = 1;
    h.run_steps(3);
    // Tab 2 needs tab 0's or tab 1's room; tab 0 is kept alive, so tab 1
    // goes.
    h.state_mut().tab = 2;
    h.run_steps(3);
    assert_eq!(h.state().errors[2], None);
    h.state_mut().tab = 0;
    h.step();
    assert!(!h.state().reloaded[0], "the kept tab was not evicted");
    h.state_mut().tab = 1;
    h.step();
    assert!(h.state().reloaded[1], "the other one was");
}

#[test]
fn clear_unused_frees_every_plot_not_shown_and_an_evicted_plot_keeps_its_selection() {
    let rs = render_state();
    let mut tabs = tabs(true);
    tabs.columns = [column(100, 1.0), column(100, 2.0), column(100, 3.0)];
    let mut h = harness(&rs, show_tab, tabs);
    h.run_steps(3);
    // A selection on tab 0, by the arrow keys after a click.
    // The middle of the constant line, at the plot's centre.
    let center = h.state().plot.expect("plot rect").center();
    h.hover_at(center);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    h.run_steps(2);
    let selected = h.state().selected.clone();
    assert!(selected.is_some(), "a point of tab 0 is selected");
    h.state_mut().tab = 1;
    h.run_steps(2);
    let freed = figgy(&h).clear_unused().expect("clear");
    assert_eq!(
        freed, 1,
        "tab 0, kept alive or not, is freed; tab 1 is shown"
    );
    let in_use = figgy(&h).capacity().expect("capacity").values_in_use;
    // Two f64 columns of 100 values, two `f32` lanes each, and the pool's
    // headers and alignment.
    assert!(
        in_use <= 2 * 2 * 100 + 256,
        "only tab 1's columns are left: {in_use}"
    );
    h.state_mut().tab = 0;
    h.step();
    assert!(h.state().reloaded[0]);
    h.run_steps(2);
    assert_eq!(h.state().selected, selected, "the selection came back");
}

// ---- A2. ids follow egui's id scheme ----

#[test]
fn one_salt_in_two_scopes_is_two_plots_and_an_explicit_id_is_used_as_given() {
    #[derive(Default)]
    struct Ids {
        ids: Vec<egui::Id>,
    }
    let rs = render_state();
    let explicit = egui::Id::unique("my plot");
    let mut h = harness(
        &rs,
        move |ui, s: &mut Ids| {
            s.ids.clear();
            let x = [0.0, 1.0];
            for scope in 0..2 {
                ui.push_id(scope, |ui| {
                    let r = Plot::new("same")
                        .width(200.0)
                        .height(100.0)
                        .show(ui, |plot| {
                            plot.line(Line::new("l", &x[..], &x[..]));
                        });
                    s.ids.push(r.id);
                });
            }
            let r = Plot::new("other")
                .id(explicit)
                .width(200.0)
                .height(100.0)
                .show(ui, |plot| {
                    plot.line(Line::new("l", &x[..], &x[..]));
                });
            s.ids.push(r.id);
        },
        Ids::default(),
    );
    h.run_steps(2);
    let ids = &h.state().ids;
    assert_ne!(ids[0], ids[1], "one salt in two scopes: two ids");
    assert_eq!(ids[2], explicit, "an explicit id is used as given");
}

// ---- A3. the error type is the crate's own ----

#[test]
fn a_renderer_error_keeps_its_source() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, error: &mut Option<Error>| {
            let r = PieChart::new("small")
                .width(100.0)
                .height(100.0)
                .show(ui, |pie| {
                    pie.slice(Slice::new("a", 1.0));
                });
            *error = r.error;
        },
        None,
    );
    h.run_steps(2);
    let error = h
        .state_mut()
        .take()
        .expect("the renderer refuses a tiny pie");
    assert!(
        matches!(error, Error::Renderer(_)),
        "a renderer error: {error:?}"
    );
    assert!(
        std::error::Error::source(&error).is_some(),
        "with the renderer's error as its source"
    );
}

// ---- A4. a named theme keeps explicit colours ----

#[test]
fn a_named_theme_keeps_an_items_explicit_colour() {
    let rs = render_state();
    const MAGENTA: egui::Color32 = egui::Color32::from_rgb(230, 20, 230);
    let x: Vec<f64> = (0..50).map(f64::from).collect();
    let y: Vec<f64> = x.iter().map(|v| (v * 0.2).sin()).collect();
    let mut h = harness(
        &rs,
        move |ui, _: &mut ()| {
            Plot::new("named")
                .style(FiggyStyle::named(ThemeFamily::Gallery))
                .show(ui, |plot| {
                    plot.line(
                        Line::new("l", x.as_slice(), y.as_slice())
                            .color(MAGENTA)
                            .width(3.0),
                    );
                });
        },
        (),
    );
    h.run_steps(3);
    let image = h.render().expect("render");
    let magenta = image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            r.abs_diff(230) < 40 && g.abs_diff(20) < 40 && b.abs_diff(230) < 40
        })
        .count();
    assert!(magenta > 100, "the line keeps its colour: {magenta} pixels");
}

// ---- A5. a still pointer over a pie asks no new pick ----

#[test]
fn a_still_pointer_over_a_pie_asks_no_new_pick() {
    #[derive(Default)]
    struct Pie {
        id: Option<egui::Id>,
        rect: Option<egui::Rect>,
    }
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Pie| {
            let r = PieChart::new("pie")
                .width(300.0)
                .height(300.0)
                .show(ui, |pie| {
                    pie.slice(Slice::new("a", 1.0));
                    pie.slice(Slice::new("b", 1.0));
                });
            s.id = Some(r.id);
            s.rect = Some(r.response.rect);
        },
        Pie::default(),
    );
    h.run_steps(2);
    let id = h.state().id.expect("id");
    let at = h.state().rect.expect("rect").center() + egui::vec2(30.0, 5.0);
    h.hover_at(at);
    h.run_steps(3);
    let picks = |h: &Harness<'_, Pie>| {
        figgy(h)
            .plot_stats(id)
            .expect("stats")
            .expect("shown")
            .picks
    };
    let before = picks(&h);
    h.run_steps(10);
    assert_eq!(picks(&h), before, "ten still frames, no pick");
}

// ---- A7. a live plot's id names its own export ----

#[test]
fn exporting_a_live_plot_by_id_names_its_own_export() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, id: &mut Option<egui::Id>| {
            let samples = [vec![0.5_f32; 100]];
            let channels = [samples[0].as_slice()];
            let source = MonotonicSlices::new(0.0, 1.0, &channels);
            let r = MonotonicPlot::new("live").show(ui, |plot| {
                plot.group(MonotonicGroup::new("g", &source).line(MonotonicLine::new("l")));
            });
            *id = Some(r.id);
        },
        None,
    );
    h.run_steps(2);
    let id = h.state().expect("id");
    let error = egui_figure::export_png(&h.ctx, id, egui_figure::ExportScale::X1)
        .expect_err("a live plot exports with its sources");
    assert!(
        matches!(error, Error::ExportNeedsSources),
        "{error:?}: {error}"
    );
    assert!(error.to_string().contains("MonotonicPlot::export_png"));
}

// ---- A9. an item that goes frees its columns ----

#[test]
fn a_removed_item_frees_its_columns() {
    struct Two {
        both: bool,
        a: (Vec<f64>, Vec<f64>),
        b: (Vec<f64>, Vec<f64>),
    }
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Two| {
            Plot::new("two").show(ui, |plot| {
                if s.both {
                    plot.line(Line::new("a", s.a.0.as_slice(), s.a.1.as_slice()));
                }
                plot.line(Line::new("b", s.b.0.as_slice(), s.b.1.as_slice()));
            });
        },
        Two {
            both: true,
            a: column(50_000, 1.0),
            b: column(1_000, 2.0),
        },
    );
    h.run_steps(3);
    let with_a = figgy(&h).capacity().expect("capacity").values_in_use;
    h.state_mut().both = false;
    h.run_steps(3);
    let without = figgy(&h).capacity().expect("capacity").values_in_use;
    // a's 100k f64 values count as 200k `f32` values.
    assert!(
        with_a >= 200_000 && without + 200_000 <= with_a,
        "a's 100k values are freed: {with_a} -> {without}"
    );
}

// ---- #592. capacity counts a column at the width it is stored ----

#[test]
fn capacity_counts_f32_columns_at_half_the_width_of_f64_ones() {
    struct Wide {
        single: bool,
        narrow: (Vec<f32>, Vec<f32>),
        wide: (Vec<f64>, Vec<f64>),
    }
    const N: usize = 10_000;
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Wide| {
            Plot::new("wide").show(ui, |plot| {
                if s.single {
                    let (x, y) = &s.narrow;
                    plot.line(Line::new("narrow", x.as_slice(), y.as_slice()));
                } else {
                    let (x, y) = &s.wide;
                    plot.line(Line::new("wide", x.as_slice(), y.as_slice()));
                }
            });
        },
        Wide {
            single: true,
            narrow: ((0..N).map(|i| i as f32).collect(), vec![1.0; N]),
            wide: ((0..N).map(|i| i as f64).collect(), vec![1.0; N]),
        },
    );
    h.run_steps(3);
    let capacity = figgy(&h).capacity().expect("capacity");
    let narrow = capacity.values_in_use;
    // Two columns of N `f32` values, 4 bytes each, plus the pool's headers
    // and alignment.
    assert!(
        (2 * N as u64..2 * N as u64 + 256).contains(&narrow),
        "an f32 line counts its values once: {narrow}"
    );
    let limits = rs.device.limits();
    let binding = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    assert_eq!(capacity.values, binding / 4, "the binding over 4 bytes");
    h.state_mut().single = false;
    h.run_steps(3);
    figgy(&h).clear_unused().expect("clear");
    let wide = figgy(&h).capacity().expect("capacity").values_in_use;
    assert!(
        (4 * N as u64..4 * N as u64 + 256).contains(&wide),
        "an f64 line counts each value twice: {wide}"
    );
}

// ---- A10. 3D camera builders hold their ranges ----

#[test]
fn camera_builders_past_their_ranges_draw_without_an_error() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, errors: &mut Vec<String>| {
            let x = [0.0, 1.0, 2.0];
            let r = Plot3D::new("camera")
                .elevation(200.0)
                .distance(0.1)
                .box_aspect([0.0, f64::NAN, 50.0])
                .show(ui, |plot| {
                    plot.points(Points3D::new("p", &x[..], &x[..], &x[..]));
                });
            if let Some(error) = r.error {
                errors.push(error.to_string());
            }
        },
        Vec::new(),
    );
    h.run_steps(3);
    assert!(h.state().is_empty(), "{:?}", h.state());
}

// ---- N1. a plot shown later in the frame is not evicted ----

struct Stack {
    with_a: bool,
    a: (Vec<f64>, Vec<f64>),
    b: (Vec<f64>, Vec<f64>),
    a_error: Option<String>,
    b_error: Option<String>,
}

#[test]
fn a_plot_shown_later_in_the_frame_is_not_evicted_by_an_earlier_one() {
    // 3 MiB: 393,216 values. Each plot holds 60% of them, so the two never
    // fit together: a's upload is refused, and b, shown in the frame
    // before, is not evicted for it.
    let rs = small_render_state(3 << 20);
    let mut h = harness(
        &rs,
        |ui, s: &mut Stack| {
            if s.with_a {
                let r = Plot::new("a").height(140.0).show(ui, |plot| {
                    plot.line(Line::new("a", s.a.0.as_slice(), s.a.1.as_slice()));
                });
                s.a_error = r.error.as_ref().map(ToString::to_string);
            }
            let r = Plot::new("b").height(140.0).show(ui, |plot| {
                plot.line(Line::new("b", s.b.0.as_slice(), s.b.1.as_slice()));
            });
            s.b_error = r.error.as_ref().map(ToString::to_string);
        },
        Stack {
            with_a: false,
            a: column(118_000, 1.0),
            b: column(118_000, 2.0),
            a_error: None,
            b_error: None,
        },
    );
    h.run_steps(3);
    assert_eq!(h.state().b_error, None, "b alone draws");
    h.state_mut().with_a = true;
    h.run_steps(4);
    assert_eq!(
        h.state().b_error,
        None,
        "b, shown after a in the frame, keeps its data (a's error: {:?})",
        h.state().a_error
    );
    assert!(h.state().a_error.is_some(), "a's upload was refused");
    assert_eq!(figgy(&h).evictions().expect("evictions"), 0);
}

// ---- A live plot of several groups (#618) ----

#[test]
fn a_live_plot_of_two_groups_draws_both() {
    #[derive(Default)]
    struct Two {
        errors: Vec<String>,
    }
    const RED: egui::Color32 = egui::Color32::from_rgb(230, 40, 40);
    const BLUE: egui::Color32 = egui::Color32::from_rgb(20, 90, 250);
    let rs = render_state();
    let mut h = harness(
        &rs,
        |ui, s: &mut Two| {
            let a = [vec![0.2_f32; 300]];
            let b = [vec![0.8_f32; 150]];
            let ca = [a[0].as_slice()];
            let cb = [b[0].as_slice()];
            let sa = MonotonicSlices::new(0.0, 1.0, &ca);
            let sb = MonotonicSlices::new(0.0, 2.0, &cb);
            let r = MonotonicPlot::new("two").show(ui, |plot| {
                plot.group(
                    MonotonicGroup::new("fast", &sa)
                        .line(MonotonicLine::new("a").color(RED).width(3.0)),
                );
                plot.group(
                    MonotonicGroup::new("slow", &sb)
                        .line(MonotonicLine::new("b").color(BLUE).width(3.0)),
                );
            });
            if let Some(error) = r.error {
                s.errors.push(error.to_string());
            }
        },
        Two::default(),
    );
    h.run_steps(4);
    assert!(
        h.state().errors.is_empty(),
        "no error: {:?}",
        h.state().errors
    );
    let image = h.render().expect("render");
    let near = |color: egui::Color32| {
        image
            .pixels()
            .filter(|p| {
                let [r, g, b, _] = p.0;
                r.abs_diff(color.r()) < 40
                    && g.abs_diff(color.g()) < 40
                    && b.abs_diff(color.b()) < 40
            })
            .count()
    };
    assert!(near(RED) > 100, "the first group draws");
    assert!(near(BLUE) > 100, "the second group draws");
}

#[test]
fn two_live_buffers_at_other_rates_slide_together() {
    struct Live {
        fast: MonotonicBuffer<f32>,
        slow: MonotonicBuffer<f32>,
        t: usize,
        errors: Vec<String>,
        bounds: Option<[f64; 2]>,
        full: Option<u64>,
    }
    let rs = render_state();
    let mut fast = MonotonicBuffer::<f32>::new(1, 0.0, 1e-3).retain(100_000);
    let mut slow = MonotonicBuffer::<f32>::new(1, 0.0, 0.1).retain(1_000);
    let first: Vec<f32> = (0..4000).map(|i| (i as f32 * 0.002).sin()).collect();
    fast.push(&[first.as_slice()]).unwrap();
    let first: Vec<f32> = (0..40).map(|i| (i as f32 * 0.3).cos()).collect();
    slow.push(&[first.as_slice()]).unwrap();
    let mut h = harness(
        &rs,
        |ui, s: &mut Live| {
            // 100 ms of each per frame.
            let chunk: Vec<f32> = (s.t..s.t + 100).map(|i| (i as f32 * 0.002).sin()).collect();
            s.fast.push(&[chunk.as_slice()]).unwrap();
            let k = s.t / 100;
            s.slow.push(&[&[(k as f32 * 0.3).cos()]]).unwrap();
            s.t += 100;
            let r = MonotonicPlot::new("rates").show(ui, |p| {
                p.group(MonotonicGroup::from_buffer("fast", &s.fast).line(MonotonicLine::new("f")));
                p.group(MonotonicGroup::from_buffer("slow", &s.slow).line(MonotonicLine::new("s")));
            });
            if let Some(error) = r.error {
                s.errors.push(error.to_string());
            }
            s.bounds = r.bounds.map(|b| b.x());
            let figgy = FiggyContext::get(ui.ctx()).expect("context");
            s.full = figgy
                .plot_stats(r.id)
                .expect("stats")
                .map(|stats| stats.full_reductions);
        },
        Live {
            fast,
            slow,
            t: 4000,
            errors: Vec::new(),
            bounds: None,
            full: None,
        },
    );
    h.run_steps(4);
    let settled = h.state().full.expect("reductions");
    let before = h.state().bounds.expect("bounds");
    h.run_steps(10);
    assert!(
        h.state().errors.is_empty(),
        "no error: {:?}",
        h.state().errors
    );
    let after = h.state().bounds.expect("bounds");
    // Ten frames of 100 ms each moved the window by one second, at its span.
    assert!(
        ((after[1] - before[1]) - 1.0).abs() < 1e-6
            && ((after[1] - after[0]) - (before[1] - before[0])).abs() < 1e-6,
        "{before:?} -> {after:?}"
    );
    assert_eq!(
        h.state().full.expect("reductions"),
        settled,
        "the appends slid the window without a full reduction"
    );
}

// ---- A1 recency in frames, not passes ----

#[test]
fn a_discarded_pass_does_not_age_a_plot_out_of_its_frame() {
    struct Discard {
        frame: u64,
        with_a: bool,
        discard_at: u64,
        stack: Stack,
    }
    let rs = small_render_state(3 << 20);
    let mut h = harness(
        &rs,
        |ui, d: &mut Discard| {
            // The frame that adds a discards its first pass, as a host's
            // layout pass does, and shows the plots in the second. Each
            // plot holds 60% of the device, as in the test above.
            if ui.ctx().current_pass_index() == 0 {
                d.frame += 1;
                if d.frame == d.discard_at {
                    ui.ctx().request_discard("a layout pass");
                    return;
                }
            }
            let s = &mut d.stack;
            if d.with_a {
                let r = Plot::new("a").height(140.0).show(ui, |plot| {
                    plot.line(Line::new("a", s.a.0.as_slice(), s.a.1.as_slice()));
                });
                s.a_error = r.error.as_ref().map(ToString::to_string);
            }
            let r = Plot::new("b").height(140.0).show(ui, |plot| {
                plot.line(Line::new("b", s.b.0.as_slice(), s.b.1.as_slice()));
            });
            s.b_error = r.error.as_ref().map(ToString::to_string);
        },
        Discard {
            frame: 0,
            with_a: false,
            discard_at: u64::MAX,
            stack: Stack {
                with_a: false,
                a: column(118_000, 1.0),
                b: column(118_000, 2.0),
                a_error: None,
                b_error: None,
            },
        },
    );
    h.run_steps(3);
    assert_eq!(h.state().stack.b_error, None);
    let next = h.state().frame + 1;
    h.state_mut().discard_at = next;
    h.state_mut().with_a = true;
    h.run_steps(4);
    assert_eq!(
        h.state().stack.b_error,
        None,
        "b, shown in the frame before, is not evicted by a's second-pass upload"
    );
    assert!(h.state().stack.a_error.is_some(), "a's upload was refused");
    assert_eq!(figgy(&h).evictions().expect("evictions"), 0);
}

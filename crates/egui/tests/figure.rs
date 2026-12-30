//! The figure widget (#971 part 2b): a builder's whole document (the
//! renderer's bio charts) shown as a plot, its columns lent through the
//! figure, the builder run only when its input or the size moves.
#![cfg(all(not(target_arch = "wasm32"), feature = "bio"))]

use std::cell::Cell;
use std::rc::Rc;

use egui_figure::renderer::bio::{Oncoprint, Volcano};
use egui_figure::{
    DataIndex, ExportScale, FiggyContext, FiggyOptions, Figure, HLine, PlotResponse,
};
use egui_kittest::Harness;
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
    ppp: f32,
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    let installed = rs.clone();
    Harness::builder()
        .with_size(size)
        .with_pixels_per_point(ppp)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(true)
        .renderer(WgpuTestRenderer::from_render_state(rs.clone()))
        .build_ui_state(
            move |ui, state| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("context");
                }
                app(ui, state);
            },
            state,
        )
}

/// A volcano plot's genes.
struct Genes {
    fold: Vec<f64>,
    log_p: Vec<f64>,
    revision: u64,
    lend: bool,
    note: bool,
    builds: Rc<Cell<u32>>,
    id: Option<egui::Id>,
    plot: Option<egui::Rect>,
    bounds: Option<egui_figure::PlotBounds>,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    errors: Vec<String>,
}

fn genes(n: usize) -> Genes {
    let fold = (0..n)
        .map(|i| ((i * 7919) % 1000) as f64 / 125.0 - 4.0)
        .collect::<Vec<_>>();
    let log_p = fold
        .iter()
        .enumerate()
        .map(|(i, f)| f.abs() * 1.5 + ((i * 104_729) % 100) as f64 / 50.0)
        .collect();
    Genes {
        fold,
        log_p,
        revision: 0,
        lend: true,
        note: false,
        builds: Rc::default(),
        id: None,
        plot: None,
        bounds: None,
        hovered: None,
        selected: None,
        errors: Vec::new(),
    }
}

fn record<R>(g: &mut Genes, response: &PlotResponse<R>) {
    g.id = Some(response.id);
    g.plot = response.plot_rect;
    g.bounds = response.bounds;
    g.hovered = response.hovered_data.clone();
    g.selected = response.selected_data.clone();
    if let Some(error) = &response.error {
        g.errors.push(error.to_string());
    }
}

fn show_volcano(ui: &mut egui::Ui, g: &mut Genes) {
    let builds = g.builds.clone();
    let response = Figure::new("volcano").allow_drag(true).show(ui, |fig| {
        if !g.lend {
            return;
        }
        let fold = fig.column("fold", g.revision, g.fold.as_slice());
        let log_p = fig.column("log_p", g.revision, g.log_p.as_slice());
        fig.build(0, move |renderer, width, height| {
            builds.set(builds.get() + 1);
            Volcano::new(fold, log_p).build(renderer, width, height)
        });
        if g.note {
            fig.hline(HLine::new("host line", 7.5));
        }
    });
    record(g, &response);
}

fn no_errors(g: &Genes) {
    assert!(g.errors.is_empty(), "{:?}", g.errors);
}

fn decode(png: &[u8]) -> image::RgbaImage {
    image::load_from_memory(png).expect("png").to_rgba8()
}

/// Pixels far from the egui background (27, 27, 27): ink.
fn ink(image: &image::RgbaImage) -> usize {
    image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            r.max(g).max(b) > 90
        })
        .count()
}

#[test]
fn a_volcano_figure_draws_hovers_selects_and_exports() {
    let rs = render_state();
    let mut h = harness(&rs, egui::vec2(640.0, 420.0), 1.0, show_volcano, genes(400));
    h.run_steps(4);
    no_errors(h.state());
    assert_eq!(h.state().builds.get(), 1, "built once");
    let image = h.render().expect("render");
    if let Ok(dir) = std::env::var("FIGURE_SHOTS") {
        image.save(format!("{dir}/volcano.png")).expect("save");
    }
    assert!(ink(&image) > 500, "the classed genes draw: {}", ink(&image));
    // Hover a gene: find coloured ink inside the plot and pick there.
    let rect = h.state().plot.expect("plot rect");
    let at = (rect.min.y as u32..rect.max.y as u32)
        .flat_map(|y| (rect.min.x as u32..rect.max.x as u32).map(move |x| (x, y)))
        .find(|&(x, y)| {
            // A gene's grey disc, away from the grid lines.
            let grey = |x: u32, y: u32| {
                let [r, g, b, _] = image.get_pixel(x, y).0;
                (100..=150).contains(&r) && r.abs_diff(g) < 8 && r.abs_diff(b) < 8
            };
            (0..3).all(|dx| (0..3).all(|dy| grey(x + dx, y + dy)))
        })
        .expect("a gene");
    let at = egui::pos2(at.0 as f32 + 1.0, at.1 as f32 + 1.0);
    h.hover_at(at);
    h.run_steps(4);
    let hovered = h.state().hovered.clone();
    assert!(
        matches!(&hovered, Some(DataIndex::Point { .. })),
        "{hovered:?}"
    );
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(2);
    assert_eq!(h.state().selected, hovered);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert!(
        matches!(&h.state().selected, Some(DataIndex::Point { .. }))
            && h.state().selected != hovered,
        "a step moves: {:?}",
        h.state().selected
    );
    // Hover and selection run no builder.
    assert_eq!(h.state().builds.get(), 1);
    let id = h.state().id.expect("id");
    let one = decode(&egui_figure::export_png(&h.ctx, id, ExportScale::X1).expect("1x"));
    let two = decode(&egui_figure::export_png(&h.ctx, id, ExportScale::X2).expect("2x"));
    assert_eq!(
        (two.width(), two.height()),
        (2 * one.width(), 2 * one.height())
    );
    let ratio = ink(&two) as f64 / ink(&one) as f64;
    assert!((2.5..=5.5).contains(&ratio), "2x ink {ratio} times 1x");
    let svg = egui_figure::export_svg(&h.ctx, id, ExportScale::X1, |_| {}).expect("svg");
    assert!(svg.contains("<svg"));
    egui_figure::export_pdf(&h.ctx, id, ExportScale::X1, |_| {}).expect("pdf");
    no_errors(h.state());
}

#[test]
fn the_builder_runs_on_new_input_and_size_and_a_resize_keeps_the_view() {
    let rs = render_state();
    let mut h = harness(&rs, egui::vec2(640.0, 420.0), 1.0, show_volcano, genes(200));
    h.run_steps(4);
    assert_eq!(h.state().builds.get(), 1);
    // A pan moves the view; a frame with nothing new runs no builder.
    let rect = h.state().plot.expect("plot");
    let before = h.state().bounds.expect("bounds");
    let from = rect.center();
    h.hover_at(from);
    h.step();
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(
            from + egui::vec2(12.0 * k as f32, 0.0),
        ));
        h.step();
    }
    h.event(egui::Event::PointerButton {
        pos: from + egui::vec2(60.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(3);
    let panned = h.state().bounds.expect("bounds");
    assert!(panned.min[0] < before.min[0], "{before:?} -> {panned:?}");
    assert_eq!(h.state().builds.get(), 1, "a pan runs no builder");
    // A new size runs the builder and keeps the pan.
    h.set_size(egui::vec2(560.0, 380.0));
    h.run_steps(4);
    assert_eq!(h.state().builds.get(), 2, "a resize builds");
    let resized = h.state().bounds.expect("bounds");
    assert!(
        (resized.min[0] - panned.min[0]).abs() < 1e-9,
        "{panned:?} -> {resized:?}"
    );
    // New data builds again; the user's view stays, as a plot's does.
    h.state_mut().revision += 1;
    h.run_steps(4);
    assert_eq!(h.state().builds.get(), 3, "new data builds");
    // A double click returns to the builder's ranges.
    let at = h.state().plot.expect("plot").center();
    h.hover_at(at);
    h.step();
    for _ in 0..2 {
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
    }
    h.run_steps(4);
    let reset = h.state().bounds.expect("bounds");
    assert!(
        (reset.min[0] - before.min[0]).abs() < 1e-9,
        "{before:?} after a reset: {reset:?}"
    );
    no_errors(h.state());
}

#[test]
fn the_host_annotations_follow_the_builders_and_columns_go_with_the_figure() {
    let rs = render_state();
    let mut state = genes(300);
    state.note = true;
    let mut h = harness(&rs, egui::vec2(640.0, 420.0), 1.0, show_volcano, state);
    h.run_steps(4);
    no_errors(h.state());
    let id = h.state().id.expect("id");
    let svg = egui_figure::export_svg(&h.ctx, id, ExportScale::X1, |options| {
        options.text = egui_figure::renderer::VectorText::Text { embed_fonts: false };
    })
    .expect("svg");
    // The builder's own title stays beside the host's line.
    assert!(svg.contains("Differential expression"), "builder text");
    let figgy = FiggyContext::get(&h.ctx).expect("figgy");
    let with = figgy.gpu_memory_bytes().expect("bytes");
    h.state_mut().lend = false;
    h.run_steps(3);
    let without = figgy.gpu_memory_bytes().expect("bytes");
    assert!(
        without < with,
        "the lent columns are freed: {with} -> {without}"
    );
    assert!(
        h.state().errors.iter().any(|e| e.contains("builder")),
        "a frame without a builder says so: {:?}",
        h.state().errors
    );
}

#[test]
fn a_builder_error_is_the_figures_error() {
    let rs = render_state();
    let mut h = harness(
        &rs,
        egui::vec2(480.0, 320.0),
        1.0,
        |ui, errors: &mut Vec<String>| {
            let response = Figure::new("broken").show(ui, |fig| {
                // The builder names a column the figure did not lend.
                fig.build(0, |renderer, width, height| {
                    Volcano::new("missing", "also missing").build(renderer, width, height)
                });
            });
            if let Some(error) = response.error {
                errors.push(error.to_string());
            }
        },
        Vec::new(),
    );
    h.run_steps(3);
    assert!(!h.state().is_empty(), "the refusal shows");
}

#[test]
fn a_subplot_figure_draws_small_large_and_at_2x() {
    struct Matrix {
        sample: Vec<f64>,
        gene: Vec<f64>,
        code: Vec<f64>,
        errors: Vec<String>,
    }
    let samples = 40;
    let genes = 12;
    let mut m = Matrix {
        sample: Vec::new(),
        gene: Vec::new(),
        code: Vec::new(),
        errors: Vec::new(),
    };
    for s in 0..samples {
        for g in 0..genes {
            if (s * 31 + g * 17) % 5 == 0 {
                m.sample.push(s as f64);
                m.gene.push(g as f64);
                m.code.push(((s + g) % 5) as f64);
            }
        }
    }
    let show = |ui: &mut egui::Ui, m: &mut Matrix| {
        let response = Figure::new("onco").show(ui, |fig| {
            let sample = fig.column("sample", 0, m.sample.as_slice());
            let gene = fig.column("gene", 0, m.gene.as_slice());
            let code = fig.column("code", 0, m.code.as_slice());
            fig.build(0, move |renderer, width, height| {
                Oncoprint::new(
                    sample,
                    gene,
                    code,
                    (0..samples).map(|s| format!("S{s}")).collect(),
                    (0..genes).map(|g| format!("G{g}")).collect(),
                )
                .build(renderer, width, height)
            });
        });
        if let Some(error) = response.error {
            m.errors.push(error.to_string());
        }
    };
    for (size, ppp) in [
        ((320.0, 240.0), 1.0),
        ((1200.0, 800.0), 1.0),
        ((640.0, 420.0), 2.0),
    ] {
        let rs = render_state();
        let mut h = harness(
            &rs,
            egui::vec2(size.0, size.1),
            ppp,
            show,
            Matrix {
                sample: m.sample.clone(),
                gene: m.gene.clone(),
                code: m.code.clone(),
                errors: Vec::new(),
            },
        );
        h.run_steps(4);
        assert!(
            h.state().errors.is_empty(),
            "{size:?} @{ppp}: {:?}",
            h.state().errors
        );
        let image = h.render().expect("render");
        assert!(ink(&image) > 200, "{size:?} @{ppp}: the matrix draws");
    }
    let _ = &mut m.errors;
}

#[test]
fn a_drag_in_a_docked_panel_moves_that_panel() {
    use egui_figure::renderer::Color;
    use egui_figure::renderer::bio::{MirrorSpectrum, StemClass};
    struct Spectrum {
        mz: Vec<f64>,
        measured: Vec<f64>,
        library: Vec<f64>,
        plot: Option<egui::Rect>,
        bounds: Option<egui_figure::PlotBounds>,
        errors: Vec<String>,
    }
    let mz: Vec<f64> = (0..60).map(|i| 100.0 + f64::from(i) * 15.0).collect();
    let measured = (0..60).map(|i| f64::from((i * 37) % 100)).collect();
    let library = (0..60).map(|i| f64::from((i * 53) % 100)).collect();
    let show = |ui: &mut egui::Ui, s: &mut Spectrum| {
        let response = Figure::new("mirror").show(ui, |fig| {
            let mz = fig.column("mz", 0, s.mz.as_slice());
            let measured = fig.column("measured", 0, s.measured.as_slice());
            let library = fig.column("library", 0, s.library.as_slice());
            fig.build(0, move |renderer, width, height| {
                MirrorSpectrum::new(vec![StemClass::new(
                    "measured",
                    Color::from_rgb8(220, 60, 60),
                    mz.clone(),
                    measured,
                )])
                .with_library(vec![StemClass::new(
                    "library",
                    Color::from_rgb8(60, 120, 220),
                    mz,
                    library,
                )])
                .build(renderer, width, height)
            });
        });
        s.plot = response.plot_rect;
        s.bounds = response.bounds;
        if let Some(error) = response.error {
            s.errors.push(error.to_string());
        }
    };
    let rs = render_state();
    let mut h = harness(
        &rs,
        egui::vec2(640.0, 480.0),
        1.0,
        show,
        Spectrum {
            mz,
            measured,
            library,
            plot: None,
            bounds: None,
            errors: Vec::new(),
        },
    );
    h.run_steps(4);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    let drag = |h: &mut Harness<'_, Spectrum>, from: egui::Pos2, by: egui::Vec2| {
        h.hover_at(from);
        h.step();
        h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        for k in 1..=4 {
            h.event(egui::Event::PointerMoved(from + by * (k as f32 / 4.0)));
            h.step();
        }
        h.event(egui::Event::PointerButton {
            pos: from + by,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(3);
    };
    // The pointer rests on the title while the images are taken.
    let rest = egui::pos2(20.0, 20.0);
    let shot = |h: &mut Harness<'_, Spectrum>, name: &str| {
        h.hover_at(rest);
        h.run_steps(2);
        let image = h.render().expect("render");
        if let Ok(dir) = std::env::var("FIGURE_SHOTS") {
            image.save(format!("{dir}/{name}.png")).expect("save");
        }
        image
    };
    let changed = |a: &image::RgbaImage, b: &image::RgbaImage, rows: std::ops::Range<u32>| {
        rows.flat_map(|y| (0..a.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| a.get_pixel(x, y) != b.get_pixel(x, y))
            .count()
    };
    let before = shot(&mut h, "mirror");
    let parent = h.state().bounds.expect("bounds");
    let plot = h.state().plot.expect("plot rect");
    // The library panel hangs below the measured one, near the bottom.
    let lower = egui::pos2(plot.center().x, 480.0 - 90.0);
    assert!(lower.y > plot.bottom() + 20.0, "{plot:?}");
    // A vertical drag there pans the library's own intensity axis.
    drag(&mut h, lower, egui::vec2(0.0, 40.0));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    let after = shot(&mut h, "mirror_dragged");
    assert_eq!(
        h.state().bounds.expect("bounds"),
        parent,
        "the parent stays"
    );
    let split = plot.bottom() as u32 + 8;
    assert_eq!(
        changed(&before, &after, 0..split),
        0,
        "the measured panel stays"
    );
    assert!(
        changed(&before, &after, split..before.height()) > 500,
        "the library panel moved"
    );
    // A sideways drag there moves the shared x, which the link carries to
    // the parent.
    drag(&mut h, lower, egui::vec2(-80.0, 0.0));
    let moved = h.state().bounds.expect("bounds");
    let _ = shot(&mut h, "mirror_sideways");
    let width = parent.max[0] - parent.min[0];
    assert!(
        ((moved.max[0] - moved.min[0]) - width).abs() < width * 1e-9,
        "a pan, not a zoom: {parent:?} -> {moved:?}"
    );
    assert_eq!(moved.y(), parent.y());
    assert!(moved.min[0] > parent.min[0], "{parent:?} -> {moved:?}");
}

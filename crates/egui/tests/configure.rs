//! The door to the renderer's document (`configure`, #971): a host's edit
//! runs on the frames the widget writes its document, after the widget's
//! writes; navigation follows the axes an edit sets (logarithmic, broken);
//! SVG and PDF export; the live plot's thread count.
#![cfg(not(target_arch = "wasm32"))]

use std::cell::Cell;
use std::rc::Rc;

use egui_figure::renderer::config::{AxisBreak, AxisBreaks, AxisScale};
use egui_figure::renderer::data_config::{CellBorder, CellGaps, FieldFillConfig};
use egui_figure::renderer::{
    Color, DataRenderType, FillPattern, FillPatternKind, PaperSize, VectorData,
};
use egui_figure::{
    BarChart, Error, ExportScale, FiggyContext, FiggyOptions, Heatmap, Line, MonotonicGroup,
    MonotonicLine, MonotonicPlot, MonotonicSlices, PieChart, Plot, PlotResponse, Points, PolarPlot,
    Slice,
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
    options: FiggyOptions,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    sized(rs, egui::vec2(480.0, 320.0), options, app, state)
}

fn sized<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    size: egui::Vec2,
    options: FiggyOptions,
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
                    FiggyContext::install(ui.ctx(), &installed, options).expect("context");
                }
                app(ui, state);
            },
            state,
        )
}

/// What a widget reported on the last frame.
#[derive(Default)]
struct Seen {
    id: Option<egui::Id>,
    plot: Option<egui::Rect>,
    pointer: Option<[f64; 2]>,
    bounds: Option<egui_figure::PlotBounds>,
    error: Option<String>,
}

impl Seen {
    fn record<R>(&mut self, response: &PlotResponse<R>) {
        self.id = Some(response.id);
        self.plot = response.plot_rect;
        self.pointer = response.pointer;
        self.bounds = response.bounds;
        self.error = response.error.as_ref().map(ToString::to_string);
    }
}

fn decode(png: &[u8]) -> image::RgbaImage {
    image::load_from_memory(png).expect("png").to_rgba8()
}

fn differs(a: &image::RgbaImage, b: &image::RgbaImage) -> usize {
    a.pixels()
        .zip(b.pixels())
        .filter(|(p, q)| p.0.iter().zip(q.0).any(|(x, y)| x.abs_diff(y) > 24))
        .count()
}

fn png(harness: &Harness<'_, impl Sized>, id: egui::Id, scale: ExportScale) -> image::RgbaImage {
    decode(&egui_figure::export_png(&harness.ctx, id, scale).expect("png"))
}

// ---- the edit runs when the document is written, and only then ----

struct Counted {
    revision: u64,
    runs: Rc<Cell<u32>>,
    item_runs: Rc<Cell<u32>>,
    title: u32,
    xs: Vec<f64>,
    ys: Vec<f64>,
    seen: Seen,
}

fn show_counted(ui: &mut egui::Ui, state: &mut Counted) {
    let (runs, item_runs) = (state.runs.clone(), state.item_runs.clone());
    let response = Plot::new("counted")
        .title(format!("title {}", state.title))
        .show(ui, |plot_ui| {
            plot_ui.configure(state.revision, move |config| {
                runs.set(runs.get() + 1);
                config.left_y.breaks = None;
            });
            plot_ui.line(Line::new("line", &state.xs, &state.ys).configure(
                state.revision,
                move |series| {
                    item_runs.set(item_runs.get() + 1);
                    series.pixel_offset = [0.0, 0.0];
                },
            ));
        });
    state.seen.record(&response);
}

#[test]
fn an_edit_runs_on_the_frames_the_document_is_written() {
    let rs = render_state();
    let state = Counted {
        revision: 0,
        runs: Rc::default(),
        item_runs: Rc::default(),
        title: 0,
        xs: (0..50).map(f64::from).collect(),
        ys: (0..50).map(|i| f64::from(i).sin()).collect(),
        seen: Seen::default(),
    };
    let mut h = harness(&rs, FiggyOptions::default(), show_counted, state);
    h.run_steps(3);
    let (runs, items) = (h.state().runs.clone(), h.state().item_runs.clone());
    assert_eq!(h.state().seen.error, None);
    // The first show writes the document once.
    assert_eq!((runs.get(), items.get()), (1, 1));
    h.run_steps(5);
    assert_eq!((runs.get(), items.get()), (1, 1), "no write, no run");
    // Another revision writes the document again.
    h.state_mut().revision = 1;
    h.run_steps(3);
    assert_eq!((runs.get(), items.get()), (2, 2));
    // So does a change of the widget's own builders.
    h.state_mut().title = 1;
    h.run_steps(3);
    assert_eq!((runs.get(), items.get()), (3, 3));
    h.run_steps(5);
    assert_eq!((runs.get(), items.get()), (3, 3));
}

// ---- a heat map's cell borders and gaps, bar patterns, through the door ----

struct Cells {
    styled: bool,
    border: f32,
    /// The edit's revision: a new one writes the document again.
    revision: u64,
    xs: Vec<f64>,
    ys: Vec<f64>,
    columns: Vec<Vec<f64>>,
    seen: Seen,
}

fn show_cells(ui: &mut egui::Ui, state: &mut Cells) {
    let columns: Vec<&[f64]> = state.columns.iter().map(Vec::as_slice).collect();
    let (styled, border) = (state.styled, state.border);
    let response = Plot::new("cells").show(ui, |plot_ui| {
        let heatmap = Heatmap::new("cells", &state.xs, &state.ys, columns).configure(
            state.revision,
            move |series| {
                if !styled {
                    return;
                }
                let DataRenderType::Field(field) = &mut series.render_type else {
                    panic!("a heat map's series is a field");
                };
                let fill = field.fill.get_or_insert_with(FieldFillConfig::new);
                fill.cell_border = Some(CellBorder::new(Color::WHITE, border));
                fill.cell_gaps = Some(CellGaps::new(vec![3], vec![2], 6.0));
            },
        );
        plot_ui.heatmap(heatmap);
    });
    state.seen.record(&response);
}

fn cells() -> Cells {
    Cells {
        styled: false,
        border: 2.0,
        revision: 0,
        xs: (0..8).map(f64::from).collect(),
        ys: (0..6).map(f64::from).collect(),
        columns: (0..8)
            .map(|x| (0..6).map(|y| f64::from(x * 6 + y)).collect())
            .collect(),
        seen: Seen::default(),
    }
}

/// The plot after its document is written again with the edit as
/// `styled` says.
fn restyle(h: &mut Harness<'_, Cells>, styled: bool) {
    h.state_mut().styled = styled;
    h.state_mut().revision += 1;
    h.run_steps(4);
}

#[test]
fn heat_map_cell_borders_and_gaps_draw_through_the_door_at_1x_and_2x() {
    let rs = render_state();
    let mut h = harness(&rs, FiggyOptions::default(), show_cells, cells());
    h.run_steps(4);
    let id = h.state().seen.id.expect("id");
    // The reference: the document written again by an edit that sets
    // nothing.
    restyle(&mut h, false);
    let plain = [png(&h, id, ExportScale::X1), png(&h, id, ExportScale::X2)];
    restyle(&mut h, true);
    assert_eq!(h.state().seen.error, None);
    let styled = [png(&h, id, ExportScale::X1), png(&h, id, ExportScale::X2)];
    for (plain, styled) in plain.iter().zip(&styled) {
        assert_eq!(plain.dimensions(), styled.dimensions());
        // White borders and clear gaps over a dark-to-light ramp.
        assert!(differs(plain, styled) > 500, "{}", differs(plain, styled));
    }
    // The 2x border is twice as wide: about four times the changed pixels.
    let one = differs(&plain[0], &styled[0]) as f64;
    let two = differs(&plain[1], &styled[1]) as f64;
    assert!((2.5..6.0).contains(&(two / one)), "{one} {two}");
    // Without the edit, the document is written again without it.
    restyle(&mut h, false);
    assert_eq!(differs(&plain[0], &png(&h, id, ExportScale::X1)), 0);
}

#[test]
fn an_edit_the_renderer_refuses_is_the_plots_error_while_kept() {
    let rs = render_state();
    let mut h = harness(&rs, FiggyOptions::default(), show_cells, cells());
    h.run_steps(4);
    let id = h.state().seen.id.expect("id");
    restyle(&mut h, false);
    let plain = png(&h, id, ExportScale::X1);
    // A border wider than 64 logical pixels is refused (`HeatmapCellStyle`).
    h.state_mut().border = 100.0;
    restyle(&mut h, true);
    let error = h.state().seen.error.clone().expect("refused");
    assert!(error.to_lowercase().contains("cell"), "{error}");
    // Still refused on later frames, and the plot draws as it wrote it.
    h.run_steps(4);
    assert!(h.state().seen.error.is_some());
    assert_eq!(differs(&plain, &png(&h, id, ExportScale::X1)), 0);
    // A valid edit clears it.
    h.state_mut().border = 2.0;
    restyle(&mut h, true);
    assert_eq!(h.state().seen.error, None);
}

struct Bars {
    patterned: bool,
    values: Vec<f64>,
    move_area: bool,
    seen: Seen,
}

fn show_bars(ui: &mut egui::Ui, state: &mut Bars) {
    let (patterned, move_area) = (state.patterned, state.move_area);
    let response = Plot::new("bars").show(ui, |plot_ui| {
        if move_area {
            plot_ui.configure(1, |config| {
                config.chart_area.0.x += 100;
                config.chart_area.0.width /= 2;
            });
        }
        let mut bars =
            BarChart::new("bars", &state.values).color(egui::Color32::from_rgb(40, 90, 200));
        if patterned {
            bars = bars.configure(0, |series| {
                if let DataRenderType::CategoryBars(bars) = &mut series.render_type {
                    bars.style.pattern = Some(FillPattern::new(FillPatternKind::Diagonal));
                }
            });
        }
        plot_ui.bar_chart(bars);
    });
    state.seen.record(&response);
}

#[test]
fn a_bar_fill_pattern_draws_and_the_chart_area_stays_the_plots() {
    let rs = render_state();
    let state = Bars {
        patterned: false,
        values: vec![3.0, 5.0, 2.0, 4.0],
        move_area: false,
        seen: Seen::default(),
    };
    let mut h = harness(&rs, FiggyOptions::default(), show_bars, state);
    h.run_steps(4);
    let id = h.state().seen.id.expect("id");
    let rect = h.state().seen.plot.expect("plot rect");
    let plain = png(&h, id, ExportScale::X1);
    h.state_mut().patterned = true;
    h.run_steps(4);
    assert_eq!(h.state().seen.error, None);
    let patterned = png(&h, id, ExportScale::X1);
    assert!(differs(&plain, &patterned) > 300);
    // An edit of where the chart is drawn is undone: the host's rectangle
    // is the widget's (rule 11).
    h.state_mut().move_area = true;
    h.run_steps(4);
    assert_eq!(h.state().seen.error, None);
    assert_eq!(h.state().seen.plot, Some(rect));
    assert_eq!(differs(&patterned, &png(&h, id, ExportScale::X1)), 0);
}

// ---- navigation on the axes an edit sets ----

struct Axes {
    log: bool,
    broken: bool,
    xs: Vec<f64>,
    ys: Vec<f64>,
    seen: Seen,
}

fn show_axes(ui: &mut egui::Ui, state: &mut Axes) {
    let (log, broken) = (state.log, state.broken);
    let response = Plot::new("axes")
        .default_y_bounds(if log { 1.0 } else { 0.0 }, 1000.0)
        .show(ui, |plot_ui| {
            plot_ui.configure(u64::from(log) | u64::from(broken) << 1, move |config| {
                if log {
                    // A logarithmic axis needs positive bounds: the fit
                    // follows from them.
                    config.left_y.scale = AxisScale::Logarithmic;
                    config.left_y.min = config.left_y.min.max(1.0);
                    config.left_y.max = config.left_y.max.max(10.0);
                }
                if broken {
                    config.left_y.breaks =
                        Some(AxisBreaks::new().with_ranges(vec![AxisBreak::new(100.0, 900.0)]));
                }
            });
            plot_ui.points(Points::new("points", &state.xs, &state.ys));
        });
    state.seen.record(&response);
}

fn axes(log: bool, broken: bool) -> Axes {
    let ys: Vec<f64> = if log {
        (0..60).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect()
    } else {
        (0..60)
            .map(|i| {
                if i % 2 == 0 {
                    f64::from(i)
                } else {
                    940.0 + f64::from(i)
                }
            })
            .collect()
    };
    Axes {
        log,
        broken,
        xs: (0..60).map(f64::from).collect(),
        ys,
        seen: Seen::default(),
    }
}

fn pointer_at(h: &mut Harness<'_, Axes>, at: egui::Pos2) -> Option<[f64; 2]> {
    h.hover_at(at);
    h.run_steps(2);
    h.state().seen.pointer
}

fn pinch(h: &mut Harness<'_, Axes>, at: egui::Pos2, factor: f32) {
    h.hover_at(at);
    h.step();
    h.event(egui::Event::Zoom(factor));
    h.run_steps(3);
}

fn drag(h: &mut Harness<'_, Axes>, from: egui::Pos2, to: egui::Pos2) {
    drag_with(h, egui::PointerButton::Primary, from, to);
}

fn drag_with(
    h: &mut Harness<'_, Axes>,
    which: egui::PointerButton,
    from: egui::Pos2,
    to: egui::Pos2,
) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: which,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.hover_at(from);
    h.step();
    h.event(button(from, true));
    h.step();
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(
            from + (to - from) * (k as f32 / 5.0),
        ));
        h.step();
    }
    h.event(button(to, false));
    h.run_steps(3);
}

/// `a` and `b` agree to `tolerance` of a decade.
fn same_decade(a: f64, b: f64, tolerance: f64) -> bool {
    (a.log10() - b.log10()).abs() < tolerance
}

/// The value at `fraction` of the logarithmic y range of `bounds`, from
/// its bottom.
fn log_value(bounds: egui_figure::PlotBounds, fraction: f64) -> f64 {
    let (low, high) = (bounds.min[1].log10(), bounds.max[1].log10());
    10f64.powf(low + fraction * (high - low))
}

#[test]
fn a_logarithmic_axis_zooms_and_pans_about_the_pointer() {
    let rs = render_state();
    let mut h = harness(&rs, FiggyOptions::default(), show_axes, axes(true, false));
    h.run_steps(4);
    assert_eq!(h.state().seen.error, None);
    let rect = h.state().seen.plot.expect("plot rect");
    let at = egui::pos2(rect.center().x, rect.top() + rect.height() * 0.25);
    let [_, before] = pointer_at(&mut h, at).expect("pointer");
    // The readout at three quarters of a 1..1000 log axis: 10^2.25.
    assert!(same_decade(before, 10f64.powf(2.25), 0.002), "{before}");
    // A zoom keeps that value at the pointer's place in the new range
    // (a linear zoom about 178 would put it at 0.44 of the decades).
    pinch(&mut h, at, 1.5);
    let zoomed = h.state().seen.bounds.expect("bounds");
    assert!(zoomed.min[1] > 0.0, "{zoomed:?}");
    assert!(
        same_decade(log_value(zoomed, 0.75), before, 0.002),
        "{zoomed:?}"
    );
    // Three decades zoomed by 1.5: two.
    let decades = zoomed.max[1].log10() - zoomed.min[1].log10();
    assert!((decades - 2.0).abs() < 0.002, "{decades}");
    // A drag moves the grabbed value with the pointer: 50 px down.
    let rect = h.state().seen.plot.expect("plot rect");
    let from = egui::pos2(rect.center().x, rect.top() + rect.height() * 0.5);
    let grabbed = log_value(zoomed, 0.5);
    drag(&mut h, from, from + egui::vec2(0.0, 50.0));
    let panned = h.state().seen.bounds.expect("bounds");
    let fraction = 0.5 - 50.0 / f64::from(rect.height());
    assert!(
        same_decade(log_value(panned, fraction), grabbed, 0.003),
        "{panned:?}"
    );
    // A box zoom shows the values its corners stood over.
    let rect = h.state().seen.plot.expect("plot rect");
    let (top, bottom) = (
        egui::pos2(rect.left() + 40.0, rect.top() + rect.height() * 0.25),
        egui::pos2(rect.right() - 40.0, rect.top() + rect.height() * 0.75),
    );
    let (high, low) = (log_value(panned, 0.75), log_value(panned, 0.25));
    drag_with(&mut h, egui::PointerButton::Secondary, top, bottom);
    let boxed = h.state().seen.bounds.expect("bounds");
    assert!(same_decade(boxed.max[1], high, 0.003), "{boxed:?} {high}");
    assert!(same_decade(boxed.min[1], low, 0.003), "{boxed:?} {low}");
    assert_eq!(h.state().seen.error, None);
}

#[test]
fn a_broken_axis_reads_no_value_in_its_gap_and_zooms_about_the_pointer() {
    let rs = render_state();
    let mut h = harness(&rs, FiggyOptions::default(), show_axes, axes(false, true));
    h.run_steps(4);
    assert_eq!(h.state().seen.error, None);
    let rect = h.state().seen.plot.expect("plot rect");
    // 0..100 and 900..1000 share the axis about equally, with a gap
    // between them in the middle: the middle reads no value.
    assert_eq!(pointer_at(&mut h, rect.center()), None);
    let low = egui::pos2(rect.center().x, rect.bottom() - rect.height() * 0.2);
    let [_, before] = pointer_at(&mut h, low).expect("pointer below the gap");
    assert!((0.0..=100.0).contains(&before), "{before}");
    let high = egui::pos2(rect.center().x, rect.top() + rect.height() * 0.2);
    let [_, top] = pointer_at(&mut h, high).expect("pointer above the gap");
    assert!((900.0..=1000.0).contains(&top), "{top}");
    // A zoom keeps the value under the pointer to within the gap's fixed
    // width, which a linear reading of 0..1000 would miss by hundreds.
    pinch(&mut h, low, 1.25);
    let [_, after] = pointer_at(&mut h, low).expect("pointer");
    assert!(
        (after - before).abs() < 15.0,
        "zoom moved {before} to {after}"
    );
    assert_eq!(h.state().seen.error, None);
}

// ---- SVG and PDF ----

#[test]
fn plots_and_pies_export_svg_and_pdf_on_paper() {
    struct Page {
        xs: Vec<f64>,
        ys: Vec<f64>,
        plot: Option<egui::Id>,
        pie: Option<egui::Id>,
        polar: Option<egui::Id>,
        pattern: bool,
    }
    let rs = render_state();
    let page = Page {
        xs: (0..40).map(f64::from).collect(),
        ys: (0..40).map(|i| f64::from(i).sqrt()).collect(),
        plot: None,
        pie: None,
        polar: None,
        pattern: false,
    };
    let mut h = sized(
        &rs,
        egui::vec2(1200.0, 400.0),
        FiggyOptions::default(),
        |ui, page: &mut Page| {
            ui.columns(3, |columns| {
                let r = Plot::new("plot").show(&mut columns[0], |plot_ui| {
                    plot_ui.line(Line::new("line", &page.xs, &page.ys));
                });
                page.plot = Some(r.id);
                let pattern = page.pattern;
                let r = PieChart::new("pie").show(&mut columns[1], |pie| {
                    pie.slice(Slice::new("a", 2.0));
                    pie.slice(Slice::new("b", 3.0));
                    pie.configure(u64::from(pattern), move |chart| {
                        if pattern {
                            chart.style.pattern = Some(FillPattern::new(FillPatternKind::Dots));
                        }
                    });
                });
                assert!(r.error.is_none(), "{:?}", r.error);
                page.pie = Some(r.id);
                let r = PolarPlot::new("polar").show(&mut columns[2], |plot_ui| {
                    plot_ui.line(Line::new("line", &page.xs, &page.ys));
                });
                page.polar = Some(r.id);
            });
        },
        page,
    );
    h.run_steps(4);
    let ctx = h.ctx.clone();
    let ids = [
        h.state().plot.expect("plot"),
        h.state().pie.expect("pie"),
        h.state().polar.expect("polar"),
    ];
    for id in ids {
        for scale in [ExportScale::X1, ExportScale::X2] {
            let svg = egui_figure::export_svg(&ctx, id, scale, |_| {}).expect("svg");
            assert!(svg.contains("<svg"), "{}", &svg[..svg.len().min(80)]);
            let pdf = egui_figure::export_pdf(&ctx, id, scale, |_| {}).expect("pdf");
            assert!(pdf.starts_with(b"%PDF"));
        }
        // 85 mm wide on paper: 240.9 pt.
        let svg = egui_figure::export_svg(&ctx, id, ExportScale::X1, |options| {
            options.paper = Some(PaperSize::width_millimetres(85.0));
        })
        .expect("svg on paper");
        assert!(
            svg.contains("width=\"240.9"),
            "{}",
            &svg[..svg.len().min(200)]
        );
    }
    // The plot's line as vector marks.
    let marks = egui_figure::export_svg(&ctx, ids[0], ExportScale::X1, |options| {
        options.vector_data = VectorData::Marks;
    })
    .expect("marks");
    assert!(!marks.contains("<image"), "the data is written as marks");
    // The pie's edit draws.
    let plain = decode(&egui_figure::export_png(&ctx, ids[1], ExportScale::X1).expect("png"));
    h.state_mut().pattern = true;
    h.run_steps(3);
    let dotted = decode(&egui_figure::export_png(&ctx, ids[1], ExportScale::X1).expect("png"));
    assert!(differs(&plain, &dotted) > 100);
}

// ---- the live plot: its edit, an edit that moves its mapping, threads ----

struct Live {
    samples: Vec<f32>,
    move_x: bool,
    titled: bool,
    seen: Seen,
}

fn show_live(ui: &mut egui::Ui, state: &mut Live) {
    let channels = [state.samples.as_slice()];
    let source = MonotonicSlices::new(0.0, 1e-3, &channels);
    let (move_x, titled) = (state.move_x, state.titled);
    let response = MonotonicPlot::new("live").show(ui, |plot_ui| {
        plot_ui.configure(u64::from(move_x) | u64::from(titled) << 1, move |config| {
            if titled {
                config.left_y.breaks = None;
                config.clip_markers = Some(true);
            }
            if move_x {
                config.bottom_x.min -= 1.0;
            }
        });
        plot_ui.group(MonotonicGroup::new("daq", &source).line(MonotonicLine::new("ch0")));
    });
    state.seen.record(&response);
}

#[test]
fn a_live_plot_takes_an_edit_and_refuses_one_that_moves_its_mapping() {
    let rs = render_state();
    let state = Live {
        samples: (0..5000).map(|i| (i as f32 * 0.01).sin()).collect(),
        move_x: false,
        titled: true,
        seen: Seen::default(),
    };
    let mut h = harness(
        &rs,
        FiggyOptions::default().with_monotonic_threads(1),
        show_live,
        state,
    );
    h.run_steps(4);
    assert_eq!(h.state().seen.error, None);
    assert_eq!(
        FiggyContext::get(&h.ctx)
            .expect("context")
            .monotonic_threads()
            .expect("threads"),
        1
    );
    let id = h.state().seen.id.expect("id");
    let channels = [h.state().samples.clone()];
    let source_channels = [channels[0].as_slice()];
    let source = MonotonicSlices::new(0.0, 1e-3, &source_channels);
    let groups = [MonotonicGroup::new("daq", &source).line(MonotonicLine::new("ch0"))];
    let svg = MonotonicPlot::export_svg(&h.ctx, id, ExportScale::X1, &groups, |_| {}).expect("svg");
    assert!(svg.contains("<svg"));
    let pdf = MonotonicPlot::export_pdf(&h.ctx, id, ExportScale::X2, &groups, |_| {}).expect("pdf");
    assert!(pdf.starts_with(b"%PDF"));
    // Only the four source calls move the x mapping (M4).
    h.state_mut().move_x = true;
    h.run_steps(2);
    assert!(
        h.state().seen.error.is_some(),
        "an x mapping edit is refused"
    );
    h.state_mut().move_x = false;
    h.run_steps(3);
    assert_eq!(h.state().seen.error, None);
    // A plot id that is no live plot.
    assert!(matches!(
        MonotonicPlot::export_svg(
            &h.ctx,
            egui::Id::unique("none"),
            ExportScale::X1,
            &groups,
            |_| {}
        ),
        Err(Error::UnknownWidget)
    ));
}

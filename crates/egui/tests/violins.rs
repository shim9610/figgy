//! Violins and raw points on a box plot (#971 part 2a): the host's density
//! curves drawn behind the boxes, raw points beside them; their picks,
//! selection, steps and highlight; export; the columns freed with them.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::renderer::Color;
use egui_figure::renderer::data_config::{DataRenderType, ViolinBody};
use egui_figure::{
    BoxPlot, DataIndex, ExportScale, FiggyContext, FiggyOptions, Plot, PlotResponse, Violin,
    ViolinCurve,
};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

const BLUE: egui::Color32 = egui::Color32::from_rgb(20, 90, 250);
const GREEN: egui::Color32 = egui::Color32::from_rgb(30, 200, 60);
const RED: egui::Color32 = egui::Color32::from_rgb(230, 40, 40);

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

fn harness<'a, S: 'a>(
    rs: &egui_wgpu::RenderState,
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    let installed = rs.clone();
    Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .with_pixels_per_point(1.0)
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

fn close(pixel: image::Rgba<u8>, color: egui::Color32, tolerance: i32) -> bool {
    let target = [color.r(), color.g(), color.b()];
    (0..3).all(|c| (i32::from(pixel.0[c]) - i32::from(target[c])).abs() <= tolerance)
}

fn count(image: &image::RgbaImage, color: egui::Color32) -> usize {
    image.pixels().filter(|p| close(**p, color, 40)).count()
}

/// The widest run of `color` along row `y`.
fn widest_run(image: &image::RgbaImage, y: u32, color: egui::Color32) -> u32 {
    let (mut best, mut run) = (0, 0);
    for x in 0..image.width() {
        if close(*image.get_pixel(x, y), color, 40) {
            run += 1;
            best = best.max(run);
        } else {
            run = 0;
        }
    }
    best
}

fn rgb(color: egui::Color32) -> Color {
    Color::from_rgb8(color.r(), color.g(), color.b())
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn click<S>(harness: &mut Harness<'_, S>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.step();
    harness.event(button(at, true));
    harness.step();
    harness.event(button(at, false));
    harness.run_steps(2);
}

/// Three boxes with the host's density curves and raw points.
struct Groups {
    low: Vec<f64>,
    q1: Vec<f64>,
    median: Vec<f64>,
    q3: Vec<f64>,
    high: Vec<f64>,
    /// Each box's 41 grid positions on the value axis, one group per box.
    grid: Vec<f64>,
    offsets: Vec<f64>,
    density: Vec<f64>,
    /// The high half's density (a split violin): a narrower curve.
    density_high: Vec<f64>,
    point_box: Vec<f64>,
    point_value: Vec<f64>,
    split: bool,
    violin: bool,
    points: bool,
    revision: u64,
    id: Option<egui::Id>,
    plot: Option<egui::Rect>,
    bounds: Option<egui_figure::PlotBounds>,
    hovered: Option<DataIndex>,
    selected: Option<DataIndex>,
    errors: Vec<String>,
}

fn groups() -> Groups {
    let median = vec![4.0, 5.0, 6.0];
    let mut grid = Vec::new();
    let mut offsets = vec![0.0];
    let mut density = Vec::new();
    let mut density_high = Vec::new();
    for &centre in &median {
        for k in 0..=40 {
            let value = f64::from(k) * 0.25;
            grid.push(value);
            // The host's density: a normal curve around the median.
            let z: f64 = (value - centre) / 1.5;
            density.push((-0.5 * z * z).exp());
            density_high.push(0.5 * (-0.5 * z * z * 4.0).exp());
        }
        offsets.push(grid.len() as f64);
    }
    // Three raw points per box, off the median.
    let point_box = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0];
    let point_value = vec![2.0, 4.0, 7.0, 3.0, 5.0, 8.0, 4.0, 6.0, 9.0];
    Groups {
        low: vec![1.0, 2.0, 3.0],
        q1: vec![3.0, 4.0, 5.0],
        median,
        q3: vec![5.0, 6.0, 7.0],
        high: vec![8.0, 9.0, 9.5],
        grid,
        offsets,
        density,
        density_high,
        point_box,
        point_value,
        split: false,
        violin: true,
        points: true,
        revision: 0,
        id: None,
        plot: None,
        bounds: None,
        hovered: None,
        selected: None,
        errors: Vec::new(),
    }
}

fn record<R>(g: &mut Groups, response: &PlotResponse<R>) {
    g.id = Some(response.id);
    g.plot = response.plot_rect;
    g.bounds = response.bounds;
    g.hovered = response.hovered_data.clone();
    g.selected = response.selected_data.clone();
    if let Some(error) = &response.error {
        g.errors.push(error.to_string());
    }
}

fn show(ui: &mut egui::Ui, g: &mut Groups) {
    let response = Plot::new("violins")
        .allow_drag(false)
        .default_y_bounds(0.0, 10.0)
        .show(ui, |plot_ui| {
            let mut boxes = BoxPlot::new(
                "dose",
                g.low.as_slice(),
                g.q1.as_slice(),
                g.median.as_slice(),
                g.q3.as_slice(),
                g.high.as_slice(),
            )
            .color(BLUE)
            .revision(g.revision);
            if g.violin {
                let curve = ViolinCurve::new(
                    g.grid.as_slice(),
                    g.offsets.as_slice(),
                    g.density.as_slice(),
                );
                boxes = boxes.violin(if g.split {
                    Violin::split(
                        Some(curve),
                        Some(ViolinCurve::new(
                            g.grid.as_slice(),
                            g.offsets.as_slice(),
                            g.density_high.as_slice(),
                        )),
                    )
                } else {
                    Violin::symmetric(curve)
                });
            }
            if g.points {
                boxes = boxes.points(g.point_box.as_slice(), g.point_value.as_slice());
            }
            // The look is the series': a green violin, red points placed on
            // the slot's right edge line without jitter.
            plot_ui.box_plot(boxes.configure(0, |series| {
                let DataRenderType::BoxPlot(boxes) = &mut series.render_type else {
                    return;
                };
                if let Some(violin) = &mut boxes.violin {
                    match &mut violin.body {
                        ViolinBody::Symmetric(half) => half.style.fill = Some(rgb(GREEN)),
                        ViolinBody::Split { low, high } => {
                            for half in [low, high].into_iter().flatten() {
                                half.style.fill = Some(rgb(GREEN));
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(points) = &mut boxes.points {
                    points.style.color = rgb(RED);
                    points.style.size = 8.0;
                    points.style.jitter = 0.0;
                    points.style.offset = 0.8;
                }
            }));
        });
    record(g, &response);
}

/// The screen point of box `index` at value `value`, `across` half slots
/// right of its centre.
fn at(g: &Groups, index: usize, across: f32, value: f64) -> egui::Pos2 {
    let rect = g.plot.expect("plot rect");
    let bounds = g.bounds.expect("bounds");
    let slot = rect.width() / 3.0;
    let x = rect.min.x + slot * (index as f32 + 0.5) + across * slot / 2.0;
    let fraction = (value - bounds.min[1]) / (bounds.max[1] - bounds.min[1]);
    let y = rect.max.y - fraction as f32 * rect.height();
    egui::pos2(x, y)
}

fn no_errors(g: &Groups) {
    assert!(g.errors.is_empty(), "{:?}", g.errors);
}

#[test]
fn violins_and_raw_points_draw_and_export_at_1x_and_2x() {
    let rs = render_state();
    let mut h = harness(&rs, show, groups());
    h.run_steps(4);
    no_errors(h.state());
    let image = h.render().expect("render");
    if let Ok(dir) = std::env::var("VIOLIN_SHOTS") {
        image.save(format!("{dir}/draw.png")).expect("save");
    }
    // The violin is wider than its box at the median: the box keeps a
    // quarter of the slot, the violin's widest point the whole slot.
    // Below the box (q1 = 4): the curve there is 0.65 of its widest.
    let row = at(h.state(), 1, 0.0, 3.6).y as u32;
    let slot = h.state().plot.expect("plot").width() / 3.0;
    let centre = at(h.state(), 1, 0.0, 3.6).x;
    // Green on that row within box 1's slot (the whisker line splits it).
    let violin = ((centre - slot / 2.0) as u32..(centre + slot / 2.0) as u32)
        .filter(|&x| close(*image.get_pixel(x, row), GREEN, 40))
        .count();
    let boxed = widest_run(&image, at(h.state(), 1, 0.0, 5.5).y as u32, BLUE);
    assert!(
        violin as f32 > 0.3 * slot && violin > 2 * boxed as usize,
        "violin {violin} px, box {boxed} px, in a {slot} px slot"
    );
    assert!(count(&image, BLUE) > 50, "the boxes draw over the violin");
    assert!(count(&image, RED) > 9 * 20, "nine raw points");
    let id = h.state().id.expect("id");
    let one = egui_figure::export_png(&h.ctx, id, ExportScale::X1).expect("1x");
    let two = egui_figure::export_png(&h.ctx, id, ExportScale::X2).expect("2x");
    let (one, two) = (
        image::load_from_memory(&one).expect("png").to_rgba8(),
        image::load_from_memory(&two).expect("png").to_rgba8(),
    );
    assert_eq!(
        (two.width(), two.height()),
        (2 * one.width(), 2 * one.height())
    );
    for (color, name) in [(GREEN, "violin"), (RED, "points"), (BLUE, "boxes")] {
        let (a, b) = (count(&one, color), count(&two, color));
        assert!(a > 0, "{name} at 1x");
        let ratio = b as f64 / a as f64;
        assert!(
            (2.5..=5.5).contains(&ratio),
            "{name}: {a} px at 1x, {b} px at 2x"
        );
    }
    let svg = egui_figure::export_svg(&h.ctx, id, ExportScale::X1, |_| {}).expect("svg");
    assert!(svg.starts_with("<svg") || svg.starts_with("<?xml"), "svg");
    egui_figure::export_pdf(&h.ctx, id, ExportScale::X2, |_| {}).expect("pdf");
}

#[test]
fn a_split_violin_reports_its_half_and_selects_it() {
    let rs = render_state();
    let mut state = groups();
    state.split = true;
    state.points = false;
    let mut h = harness(&rs, show, state);
    h.run_steps(4);
    no_errors(h.state());
    let image = h.render().expect("render");
    // The high half's density peaks at half the low half's: narrower.
    let row = at(h.state(), 1, 0.0, 5.0).y as u32 + 6;
    assert!(widest_run(&image, row, GREEN) > 0);
    let half = |high| {
        Some(DataIndex::ViolinHalf {
            series_id: "item0".into(),
            index: 1,
            high,
        })
    };
    // Outside the box (a quarter of the slot), inside each half.
    let low = at(h.state(), 1, -0.6, 5.2);
    h.hover_at(low);
    h.run_steps(4);
    assert_eq!(h.state().hovered, half(false));
    let high = at(h.state(), 1, 0.3, 5.2);
    h.hover_at(high);
    h.run_steps(4);
    assert_eq!(h.state().hovered, half(true));
    let before = h.render().expect("render");
    click(&mut h, low);
    assert_eq!(h.state().selected, half(false));
    // The renderer draws the picked half highlighted.
    let after = h.render().expect("render");
    let changed = before
        .pixels()
        .zip(after.pixels())
        .filter(|(a, b)| a.0 != b.0)
        .count();
    assert!(changed > 20, "the selection highlight draws: {changed} px");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().selected, None);
    no_errors(h.state());
}

#[test]
fn raw_points_hover_select_and_step() {
    let rs = render_state();
    let mut state = groups();
    state.violin = false;
    let mut h = harness(&rs, show, state);
    h.run_steps(4);
    no_errors(h.state());
    // Point 4: box 1, value 5, right of the box: found by its ink on the
    // row of value 5, in box 1's slot.
    let image = h.render().expect("render");
    let row = at(h.state(), 1, 0.0, 5.0);
    let slot = h.state().plot.expect("plot").width() / 3.0;
    let xs: Vec<u32> = (row.x as u32..(row.x + slot / 2.0) as u32)
        .filter(|&x| close(*image.get_pixel(x, row.y as u32), RED, 40))
        .collect();
    assert!(!xs.is_empty(), "point 4's ink");
    let point = egui::pos2((xs[0] + xs[xs.len() - 1]) as f32 / 2.0, row.y);
    h.hover_at(point);
    h.run_steps(4);
    let picked = |index| {
        Some(DataIndex::Point {
            series_id: "item0".into(),
            index,
        })
    };
    assert_eq!(h.state().hovered, picked(4));
    click(&mut h, point);
    assert_eq!(h.state().selected, picked(4));
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    let stepped = h.state().selected.clone();
    assert!(
        matches!(&stepped, Some(DataIndex::Point { index, .. }) if *index != 4),
        "a step moves to another point: {stepped:?}"
    );
    // With raw points, a pick names the nearest raw point (the
    // renderer's rule), also over the box.
    let inside = at(h.state(), 1, 0.0, 7.6);
    h.hover_at(inside);
    h.run_steps(4);
    assert_eq!(h.state().hovered, picked(5), "box 1's point at 8");
    no_errors(h.state());
}

#[test]
fn removing_the_violin_and_points_frees_their_columns() {
    let rs = render_state();
    let mut state = groups();
    state.violin = false;
    state.points = false;
    let mut h = harness(&rs, show, state);
    h.run_steps(3);
    let figgy = FiggyContext::get(&h.ctx).expect("figgy");
    let boxes_only = figgy.gpu_memory_bytes().expect("bytes");
    h.state_mut().violin = true;
    h.state_mut().points = true;
    h.run_steps(3);
    no_errors(h.state());
    let with = figgy.gpu_memory_bytes().expect("bytes");
    assert!(with > boxes_only, "{with} > {boxes_only}");
    let image = h.render().expect("render");
    assert!(count(&image, GREEN) > 0 && count(&image, RED) > 0);
    h.state_mut().violin = false;
    h.state_mut().points = false;
    h.run_steps(3);
    no_errors(h.state());
    assert_eq!(figgy.gpu_memory_bytes().expect("bytes"), boxes_only);
    let image = h.render().expect("render");
    assert_eq!(count(&image, GREEN), 0, "no violin");
    assert_eq!(count(&image, RED), 0, "no points");
}

#[test]
fn new_densities_at_a_new_revision_keep_the_violin_in_its_slot() {
    let rs = render_state();
    let mut state = groups();
    state.points = false;
    let mut h = harness(&rs, show, state);
    h.run_steps(4);
    let width = |h: &mut Harness<'_, Groups>| {
        let image = h.render().expect("render");
        let row = at(h.state(), 1, 0.0, 3.6).y as u32;
        let slot = h.state().plot.expect("plot").width() / 3.0;
        let centre = at(h.state(), 1, 0.0, 3.6).x;
        ((centre - slot / 2.0) as u32..(centre + slot / 2.0) as u32)
            .filter(|&x| close(*image.get_pixel(x, row), GREEN, 40))
            .count()
    };
    let before = width(&mut h);
    // The host's densities ten times larger: the scale follows them.
    for density in &mut h.state_mut().density {
        *density *= 10.0;
    }
    h.state_mut().revision += 1;
    h.run_steps(4);
    no_errors(h.state());
    let after = width(&mut h);
    assert!(before.abs_diff(after) <= 2, "{before} px, then {after} px");
}

#[test]
fn many_boxes_with_violins_and_points_draw() {
    // No count is capped (rule 10): 400 boxes, 400 curves of 41 positions,
    // 40,000 raw points.
    struct Many {
        g: Groups,
    }
    let n = 400;
    let mut g = groups();
    g.low = vec![1.0; n];
    g.q1 = vec![3.0; n];
    g.median = vec![5.0; n];
    g.q3 = vec![7.0; n];
    g.high = vec![9.0; n];
    let grid: Vec<f64> = (0..=40).map(|k| f64::from(k) * 0.25).collect();
    g.grid = (0..n).flat_map(|_| grid.iter().copied()).collect();
    g.offsets = (0..=n).map(|i| (i * 41) as f64).collect();
    g.density = g
        .grid
        .iter()
        .map(|v| (-0.5 * ((v - 5.0) / 1.5).powi(2)).exp())
        .collect();
    g.point_box = (0..n * 100).map(|i| (i / 100) as f64).collect();
    g.point_value = (0..n * 100)
        .map(|i| 1.0 + (i % 100) as f64 * 0.08)
        .collect();
    let rs = render_state();
    let mut h = harness(&rs, |ui, m: &mut Many| show(ui, &mut m.g), Many { g });
    h.run_steps(3);
    no_errors(&h.state().g);
    let image = h.render().expect("render");
    if let Ok(dir) = std::env::var("VIOLIN_SHOTS") {
        image.save(format!("{dir}/many.png")).expect("save");
    }
    assert!(count(&image, RED) > 0, "the points");
    // The points cover the slots; without them the violins show.
    h.state_mut().g.points = false;
    h.run_steps(3);
    no_errors(&h.state().g);
    let with = h.render().expect("render");
    // At 1.3 px a slot the outlines cover the fill: the violins show as a
    // difference from the boxes alone.
    h.state_mut().g.violin = false;
    h.run_steps(3);
    no_errors(&h.state().g);
    let without = h.render().expect("render");
    let changed = with
        .pixels()
        .zip(without.pixels())
        .filter(|(a, b)| a.0 != b.0)
        .count();
    assert!(changed > 1000, "the violins draw: {changed} px");
}

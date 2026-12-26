//! Lasso and box selection in the egui widget (#684): `DragAction::Lasso`
//! and `DragAction::BoxSelect` select the rows drawn inside the dragged
//! region, join them by the modifiers held at release, highlight them,
//! and report them through `FiggyContext::region_selection`.
#![cfg(not(target_arch = "wasm32"))]

use egui_figure::{BarChart, DragAction, FiggyContext, FiggyOptions, Plot, PlotBounds, Points};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

/// More rows than any fixed size the code could hold (rule 10).
const ROWS: usize = 40_003;

fn render_state() -> egui_wgpu::RenderState {
    create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    )
}

struct Page {
    xs: Vec<f64>,
    ys: Vec<f64>,
    tool: DragAction,
    bars: bool,
    revision: u64,
    id: Option<egui::Id>,
    plot: Option<egui::Rect>,
    bounds: Option<PlotBounds>,
    reported: usize,
    errors: Vec<String>,
}

impl Page {
    fn new(tool: DragAction) -> Self {
        // A scrambled cloud over [0, 1]²: neighbours in data order are far
        // apart on screen, so a selection by row ranges would fail.
        let (xs, ys) = (0..ROWS)
            .map(|i| {
                let i = i as f64;
                (
                    (i * 0.618_033_988_75).fract(),
                    (i * 0.414_213_562_37).fract(),
                )
            })
            .unzip();
        Self {
            xs,
            ys,
            tool,
            bars: false,
            revision: 0,
            id: None,
            plot: None,
            bounds: None,
            reported: 0,
            errors: Vec::new(),
        }
    }
}

fn show(ui: &mut egui::Ui, page: &mut Page) {
    if FiggyContext::get(ui.ctx()).is_none() {
        unreachable!("installed by the harness");
    }
    let (xs, ys) = (page.xs.as_slice(), page.ys.as_slice());
    let (bars, revision) = (page.bars, page.revision);
    let r = Plot::new("region")
        .primary_drag(page.tool)
        .include_x(0.0)
        .include_x(1.0)
        .include_y(0.0)
        .include_y(1.0)
        .show(ui, |plot| {
            plot.points(Points::new("cloud", xs, ys).radius(1.5).revision(revision));
            if bars {
                plot.bar_chart(BarChart::new("bars", &[0.2, 0.4][..]));
            }
        });
    page.id = Some(r.id);
    page.plot = r.plot_rect;
    page.bounds = r.bounds;
    page.reported += usize::from(r.interaction.region_selected);
    if let Some(error) = &r.error {
        page.errors.push(error.to_string());
    }
}

fn harness(rs: &egui_wgpu::RenderState, ppp: f32, page: Page) -> Harness<'static, Page> {
    let installed = rs.clone();
    Harness::builder()
        .with_size(egui::vec2(480.0, 360.0))
        .with_pixels_per_point(ppp)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(true)
        .renderer(WgpuTestRenderer::from_render_state(rs.clone()))
        .build_ui_state(
            move |ui, page: &mut Page| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(
                        ui.ctx(),
                        &installed,
                        FiggyOptions::default().with_column_pool_bytes(16 << 20),
                    )
                    .expect("context");
                }
                show(ui, page);
            },
            page,
        )
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// A primary drag through `path` (points), released with `held`.
fn drag(h: &mut Harness<'_, Page>, path: &[egui::Pos2], held: egui::Modifiers) {
    h.hover_at(path[0]);
    h.step();
    h.event(button(path[0], true));
    h.step();
    for &at in &path[1..] {
        h.hover_at(at);
        h.step();
    }
    h.event(egui::Event::ModifiersChanged(held));
    h.event(button(path[path.len() - 1], false));
    h.step();
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(3);
}

/// The plot point (in egui points) of data `(x, y)`.
fn placed(page: &Page, x: f64, y: f64) -> egui::Pos2 {
    let (plot, bounds) = (page.plot.expect("plot"), page.bounds.expect("bounds"));
    let tx = (x - bounds.min[0]) / (bounds.max[0] - bounds.min[0]);
    let ty = (y - bounds.min[1]) / (bounds.max[1] - bounds.min[1]);
    egui::pos2(
        plot.left() + tx as f32 * plot.width(),
        plot.bottom() - ty as f32 * plot.height(),
    )
}

/// Data `(x, y)` at a fraction of the plot area.
fn at(page: &Page, fx: f32, fy: f32) -> egui::Pos2 {
    let plot = page.plot.expect("plot");
    egui::pos2(
        plot.left() + fx * plot.width(),
        plot.top() + fy * plot.height(),
    )
}

fn inside(polygon: &[egui::Pos2], p: egui::Pos2) -> bool {
    let mut inside = false;
    let mut previous = polygon[polygon.len() - 1];
    for &current in polygon {
        if (current.y > p.y) != (previous.y > p.y) {
            let t = (p.y - current.y) / (previous.y - current.y);
            if p.x < current.x + t * (previous.x - current.x) {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

fn edge_distance(polygon: &[egui::Pos2], p: egui::Pos2) -> f32 {
    let mut best = f32::INFINITY;
    let mut previous = polygon[polygon.len() - 1];
    for &current in polygon {
        let edge = current - previous;
        let t = ((p - previous).dot(edge) / edge.length_sq().max(1e-12)).clamp(0.0, 1.0);
        best = best.min((previous + t * edge).distance(p));
        previous = current;
    }
    best
}

/// The rows selected in the cloud, or none.
fn selected(h: &Harness<'_, Page>, ctx: &egui::Context) -> Option<Vec<u32>> {
    let figgy = FiggyContext::get(ctx).expect("context");
    let id = h.state().id.expect("id");
    figgy
        .region_selection(id, "item0", |rows| rows.rows().collect())
        .expect("state")
}

/// Every row clearly inside `polygon` is selected and none clearly
/// outside; rows within `margin` points of an edge may go either way.
fn check(h: &Harness<'_, Page>, polygon: &[egui::Pos2], rows: &[u32], margin: f32, what: &str) {
    let page = h.state();
    let set: std::collections::HashSet<u32> = rows.iter().copied().collect();
    let (mut wanted, mut checked) = (0, 0);
    for i in 0..ROWS {
        let p = placed(page, page.xs[i], page.ys[i]);
        if edge_distance(polygon, p) < margin {
            continue;
        }
        checked += 1;
        let expect = inside(polygon, p);
        wanted += usize::from(expect);
        assert_eq!(
            set.contains(&(i as u32)),
            expect,
            "{what}: row {i} at {p:?} inside {expect}"
        );
    }
    assert!(wanted > 500, "{what}: the region holds rows ({wanted})");
    assert!(
        checked > ROWS / 2,
        "{what}: most rows are checked ({checked})"
    );
}

#[test]
fn a_box_and_a_lasso_select_the_rows_drawn_inside_at_1x_and_2x() {
    for ppp in [1.0, 2.0] {
        let rs = render_state();
        let mut h = harness(&rs, ppp, Page::new(DragAction::BoxSelect));
        h.run_steps(4);
        let ctx = h.ctx.clone();
        assert!(selected(&h, &ctx).is_none(), "nothing before a drag");
        let (a, b) = (at(h.state(), 0.2, 0.25), at(h.state(), 0.55, 0.7));
        let path: Vec<egui::Pos2> = (0..=8).map(|k| a + (b - a) * (k as f32 / 8.0)).collect();
        drag(&mut h, &path, egui::Modifiers::NONE);
        let rows = selected(&h, &ctx).expect("a box selection");
        let corners = [a, egui::pos2(b.x, a.y), b, egui::pos2(a.x, b.y)];
        check(&h, &corners, &rows, 2.0, &format!("box @{ppp}x"));
        assert_eq!(h.state().reported, 1, "@{ppp}x: reported once");

        // A self-crossing lasso, its every move a vertex.
        h.state_mut().tool = DragAction::Lasso;
        h.run_steps(2);
        let page = h.state();
        let star: Vec<egui::Pos2> = (0..=40)
            .map(|k| {
                let t = k as f32 / 40.0 * std::f32::consts::TAU * 2.0;
                let r = 0.3;
                let c = at(page, 0.5, 0.5);
                let plot = page.plot.expect("plot");
                // A pentagram traced twice around: 0, 2, 4, 1, 3 of five.
                let angle = t * 2.5 / 2.0;
                c + egui::vec2(
                    r * plot.width() * angle.cos(),
                    r * plot.height() * angle.sin(),
                )
            })
            .collect();
        drag(&mut h, &star, egui::Modifiers::NONE);
        let rows = selected(&h, &ctx).expect("a lasso selection");
        check(&h, &star, &rows, 2.0, &format!("lasso @{ppp}x"));
        assert_eq!(h.state().reported, 2, "@{ppp}x: the lasso is reported");
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn modifiers_join_escape_clears_and_the_highlight_draws() {
    let rs = render_state();
    let mut h = harness(&rs, 1.0, Page::new(DragAction::BoxSelect));
    h.run_steps(4);
    let ctx = h.ctx.clone();
    // The pointer off the plot, as it is when the highlight is checked
    // gone below.
    h.hover_at(egui::pos2(-10.0, -10.0));
    h.run_steps(3);
    let before = h.render().expect("render");
    let page = h.state();
    let left = [at(page, 0.1, 0.1), at(page, 0.5, 0.9)];
    let right = [at(page, 0.4, 0.1), at(page, 0.9, 0.9)];
    drag(&mut h, &left, egui::Modifiers::NONE);
    let first = selected(&h, &ctx).expect("first");
    let highlighted = h.render().expect("render");
    assert!(
        before.as_raw() != highlighted.as_raw(),
        "the selected rows are highlighted"
    );

    // Shift adds, Alt subtracts, both intersect: as the masks combine.
    let union_of = |a: &[u32], b: &[u32]| {
        let mut all: Vec<u32> = a.iter().chain(b).copied().collect();
        all.sort_unstable();
        all.dedup();
        all
    };
    drag(&mut h, &right, egui::Modifiers::NONE);
    let second = selected(&h, &ctx).expect("second");
    drag(&mut h, &left, egui::Modifiers::SHIFT);
    assert!(
        selected(&h, &ctx).expect("union") == union_of(&first, &second),
        "Shift adds"
    );
    drag(&mut h, &right, egui::Modifiers::ALT);
    let only_left: Vec<u32> = first
        .iter()
        .copied()
        .filter(|row| !second.contains(row))
        .collect();
    assert!(
        selected(&h, &ctx).expect("difference") == only_left,
        "Alt subtracts"
    );
    drag(&mut h, &left, egui::Modifiers::NONE);
    drag(
        &mut h,
        &right,
        egui::Modifiers::SHIFT | egui::Modifiers::ALT,
    );
    let both: Vec<u32> = first
        .iter()
        .copied()
        .filter(|row| second.contains(row))
        .collect();
    assert!(!both.is_empty(), "the boxes overlap");
    assert!(
        selected(&h, &ctx).expect("intersection") == both,
        "Shift + Alt intersects"
    );

    // Escape clears the rows and the highlight: the plot draws as before.
    let reported = h.state().reported;
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(selected(&h, &ctx).is_none(), "Escape clears the selection");
    assert_eq!(h.state().reported, reported + 1, "the clear is reported");
    // The pointer leaves, as before the first drag: no hover.
    h.hover_at(egui::pos2(-10.0, -10.0));
    h.run_steps(3);
    let cleared = h.render().expect("render");
    let differ = before
        .pixels()
        .zip(cleared.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(differ, 0, "no highlight is left");
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn other_series_hold_none_and_new_data_drops_the_selection() {
    let rs = render_state();
    let mut page = Page::new(DragAction::BoxSelect);
    page.bars = true;
    let mut h = harness(&rs, 1.0, page);
    h.run_steps(4);
    let ctx = h.ctx.clone();
    let page = h.state();
    let path = [at(page, 0.0, 0.0), at(page, 1.0, 1.0)];
    drag(&mut h, &path, egui::Modifiers::NONE);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    assert!(selected(&h, &ctx).is_some(), "the points are selected");
    let figgy = FiggyContext::get(&ctx).expect("context");
    let id = h.state().id.expect("id");
    assert_eq!(
        figgy
            .region_selection(id, "item1", |rows| rows.len())
            .expect("state"),
        None,
        "the bars are not region-selectable: they hold none"
    );
    // New data: the rows were the old data's.
    h.state_mut().ys.iter_mut().for_each(|y| *y = 1.0 - *y);
    h.state_mut().revision += 1;
    h.run_steps(3);
    assert!(selected(&h, &ctx).is_none(), "new data drops the selection");
    // A plot forgotten frees its selection with its chart.
    h.state_mut().tool = DragAction::BoxSelect;
    drag(&mut h, &path, egui::Modifiers::NONE);
    assert!(selected(&h, &ctx).is_some());
    figgy.forget(&ctx, id).expect("forget");
    assert_eq!(
        figgy
            .region_selection(id, "item0", |rows| rows.len())
            .expect("state"),
        None
    );
}

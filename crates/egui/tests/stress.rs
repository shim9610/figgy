//! Stateful random interaction sequences, edge data and lifecycle cases
//! (#566): the input matrix tests one input from a reset state; these
//! drive many inputs, data changes, resizes and display changes in a row
//! and check invariants after every step.
//!
//! The seeds are fixed so a failure reproduces; `FIGGY_STRESS_SEED` varies
//! them and `FIGGY_STRESS_SEQUENCES` / `FIGGY_STRESS_STEPS` scale the run
//! (defaults keep the file under about a minute on lavapipe).
//! `FIGGY_STRESS_SHOTS=<dir>` saves a capture of every failing step, and
//! `FIGGY_STRESS_TRACE` prints every step's state; `FIGGY_STRESS_KINDS`
//! picks the widgets.

use egui_figure::{
    AutoFit, Band, BarChart, BoxPlot, Candles, DataIndex, DragAction, FiggyContext, FiggyOptions,
    Heatmap, Histogram, Legend, Line, Line3D, MonotonicBuffer, MonotonicGroup, MonotonicLine,
    MonotonicPlot, PieChart, Plot, Plot3D, PlotBounds, Points, Points3D, PolarPlot, RadarChart,
    RadarPolygon, Slice, Surface,
};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

// ---- a small seeded generator (no dependency) ----

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

fn env_or(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

// ---- the widget under test ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Line,
    Live,
    Candles,
    Heatmap,
    Polar,
    Surface,
}

impl Kind {
    const ALL: [Kind; 6] = [
        Kind::Line,
        Kind::Live,
        Kind::Candles,
        Kind::Heatmap,
        Kind::Polar,
        Kind::Surface,
    ];

    fn rectangular(self) -> bool {
        matches!(
            self,
            Kind::Line | Kind::Live | Kind::Candles | Kind::Heatmap
        )
    }
}

const ACTIONS: [DragAction; 7] = [
    DragAction::Pan,
    DragAction::BoxZoom,
    DragAction::ZoomX,
    DragAction::ZoomY,
    DragAction::ScaleX,
    DragAction::ScaleY,
    DragAction::None,
];

/// The toolbox's label for a tool.
fn tool_label(action: DragAction) -> Option<&'static str> {
    Some(match action {
        DragAction::Pan => "Pan",
        DragAction::BoxZoom => "Box",
        DragAction::ZoomX => "X",
        DragAction::ZoomY => "Y",
        DragAction::ScaleX => "Sx",
        DragAction::ScaleY => "Sy",
        _ => return None,
    })
}

/// What the last frames showed.
#[derive(Clone, Debug, Default)]
struct Seen {
    /// A double click reached the plot's response during the step.
    double_clicked: bool,
    id: Option<egui::Id>,
    rect: Option<egui::Rect>,
    plot_rect: Option<egui::Rect>,
    bounds: Option<PlotBounds>,
    following: Option<bool>,
    selected: Option<DataIndex>,
    primary_drag: Option<DragAction>,
    /// OR-ed over the frames of one step.
    view_changed: bool,
    errors: Vec<String>,
}

impl Seen {
    fn record<R>(&mut self, r: &egui_figure::PlotResponse<R>) {
        self.id = Some(r.id);
        self.rect = Some(r.response.rect);
        self.plot_rect = r.plot_rect;
        self.bounds = r.bounds;
        self.following = r.following;
        self.selected = r.selected_data.clone();
        self.primary_drag = Some(r.primary_drag);
        self.view_changed |= r.interaction.view_changed;
        self.double_clicked |= r.response.double_clicked();
        if let Some(error) = &r.error {
            self.errors.push(error.to_string());
        }
    }
}

struct Page {
    kind: Kind,
    size: egui::Vec2,
    /// Frames still hidden.
    hidden: u32,
    toolbox: bool,
    auto_fit: AutoFit,
    secondary: DragAction,
    /// Line, candles, heatmap and polar data; the heatmap is `side`².
    xs: Vec<f64>,
    ys: Vec<f64>,
    side: usize,
    /// A live plot's samples.
    live: MonotonicBuffer<f32>,
    live_pushed: usize,
    revision: u64,
    seen: Seen,
}

impl Page {
    fn new(kind: Kind, rng: &mut Rng) -> Self {
        let n = 200 + rng.below(800);
        let mut page = Self {
            kind,
            size: egui::vec2(420.0, 300.0),
            hidden: 0,
            toolbox: rng.chance(0.5),
            auto_fit: AutoFit::Grow,
            secondary: DragAction::BoxZoom,
            xs: Vec::new(),
            ys: Vec::new(),
            side: 12,
            live: MonotonicBuffer::new(2, 0.0, 1e-3).retain(20_000),
            live_pushed: 0,
            revision: 0,
            seen: Seen::default(),
        };
        page.rewrite(n, rng);
        if kind == Kind::Live {
            page.push_live(5_000);
        }
        page
    }

    fn rewrite(&mut self, n: usize, rng: &mut Rng) {
        let scale = 0.5 + 4.0 * f64::from(rng.unit());
        self.xs = (0..n).map(|i| i as f64).collect();
        self.ys = (0..n)
            .map(|i| scale * ((i as f64) * 0.05).sin() + 0.1 * f64::from(rng.unit()))
            .collect();
        self.side = 4 + rng.below(20);
        self.revision += 1;
    }

    fn push_live(&mut self, n: usize) {
        let from = self.live_pushed;
        let a: Vec<f32> = (from..from + n).map(|i| (i as f32 * 0.01).sin()).collect();
        let b: Vec<f32> = (from..from + n)
            .map(|i| (i as f32 * 0.003).cos() * 2.0)
            .collect();
        self.live.push(&[a.as_slice(), b.as_slice()]).expect("push");
        self.live_pushed += n;
    }

    /// The host restarts its acquisition: a new buffer of `n` samples
    /// replaces the old one (its revisions start again).
    fn restart_live(&mut self, n: usize) {
        self.live = MonotonicBuffer::new(2, 0.0, 1e-3).retain(20_000);
        self.live_pushed = 0;
        if n > 0 {
            self.push_live(n);
        }
    }

    /// The x of the newest sample a live plot holds.
    fn newest(&self) -> f64 {
        (self.live_pushed.saturating_sub(1)) as f64 * 1e-3
    }

    /// The candles' columns from `ys`.
    fn ohlc(&self) -> [Vec<f64>; 4] {
        let n = self.ys.len();
        let open: Vec<f64> = self.ys.clone();
        let close: Vec<f64> = (0..n).map(|i| self.ys[(i + 1) % n.max(1)]).collect();
        let high = open
            .iter()
            .zip(&close)
            .map(|(o, c)| o.max(*c) + 0.2)
            .collect();
        let low = open
            .iter()
            .zip(&close)
            .map(|(o, c)| o.min(*c) - 0.2)
            .collect();
        [open, high, low, close]
    }
}

macro_rules! sized {
    ($plot:expr, $page:expr) => {
        $plot.width($page.size.x).height($page.size.y)
    };
}

/// [`sized!`] with the rectangular plots' tools: a polar or 3D plot has no
/// toolbox or drag actions to set.
macro_rules! tooled {
    ($plot:expr, $page:expr) => {
        sized!($plot, $page)
            .toolbox($page.toolbox)
            .secondary_drag($page.secondary)
    };
}

fn show(ui: &mut egui::Ui, page: &mut Page) {
    if page.hidden > 0 {
        page.hidden -= 1;
        return;
    }
    let (xs, ys) = (page.xs.as_slice(), page.ys.as_slice());
    let revision = page.revision;
    let mut seen = std::mem::take(&mut page.seen);
    match page.kind {
        Kind::Line => {
            let r = tooled!(Plot::new("stress"), page)
                .legend(Legend::default())
                .auto_fit(page.auto_fit)
                .show(ui, |p| {
                    p.line(Line::new("signal", xs, ys).revision(revision));
                    p.line(Line::new("other", xs, ys).revision(revision));
                });
            seen.record(&r);
        }
        Kind::Live => {
            // No legend: a click that hid every line would hold the window
            // still (documented), which this sequence cannot observe;
            // `a_live_plot_with_every_line_hidden_holds_and_resumes` covers it.
            let r = tooled!(MonotonicPlot::new("stress"), page).show(ui, |p| {
                p.group(
                    MonotonicGroup::from_buffer("daq", &page.live)
                        .line(MonotonicLine::new("ch0"))
                        .line(MonotonicLine::new("ch1")),
                );
            });
            seen.record(&r);
        }
        Kind::Candles => {
            let [open, high, low, close] = page.ohlc();
            let r = tooled!(Plot::new("stress"), page)
                .legend(Legend::default())
                .auto_fit(page.auto_fit)
                .show(ui, |p| {
                    p.candles(
                        Candles::new("price", xs, &open, &high, &low, &close).revision(revision),
                    );
                });
            seen.record(&r);
        }
        Kind::Heatmap => {
            let side = page.side;
            let axis: Vec<f64> = (0..side).map(|i| i as f64).collect();
            let field: Vec<f64> = (0..side * side)
                .map(|k| ((k % side) as f64 * 0.3).sin() + ((k / side) as f64 * 0.2).cos())
                .collect();
            let r = tooled!(Plot::new("stress"), page)
                .auto_fit(page.auto_fit)
                .show(ui, |p| {
                    p.heatmap(
                        Heatmap::new("field", &axis, &axis, field.chunks(side)).revision(revision),
                    );
                });
            seen.record(&r);
        }
        Kind::Polar => {
            let theta: Vec<f64> = (0..xs.len())
                .map(|i| i as f64 * 360.0 / xs.len().max(1) as f64)
                .collect();
            let r_: Vec<f64> = ys.iter().map(|y| y.abs() + 0.5).collect();
            let r = sized!(PolarPlot::new("stress"), page)
                .legend(Legend::default())
                .show(ui, |p| {
                    p.line(Line::new("rose", &theta, &r_).revision(revision));
                });
            seen.record(&r);
        }
        Kind::Surface => {
            let side = page.side;
            let axis: Vec<f64> = (0..side).map(|i| i as f64).collect();
            let heights: Vec<f64> = (0..side * side)
                .map(|k| ((k % side) as f64 * 0.4).sin() * ((k / side) as f64 * 0.3).cos())
                .collect();
            let r = sized!(Plot3D::new("stress"), page).show(ui, |p| {
                p.surface(Surface::new("s", &axis, &axis, heights.chunks(side)).revision(revision));
            });
            seen.record(&r);
        }
    }
    page.seen = seen;
}

fn harness(kind: Kind, rng: &mut Rng) -> Harness<'static, Page> {
    let render_state = create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    );
    let installed = render_state.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(640.0, 480.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, page: &mut Page| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("figgy context");
                }
                show(ui, page);
            },
            Page::new(kind, rng),
        );
    h.run_steps(3);
    h
}

// ---- operations ----

#[derive(Clone, Copy, Debug)]
enum Op {
    Wheel(u8, egui::Pos2),
    Pinch(f32, egui::Pos2),
    Drag(egui::PointerButton, egui::Pos2, egui::Vec2),
    SetPrimary(DragAction),
    Toolbox(DragAction),
    Secondary(DragAction),
    DoubleClick(egui::Pos2),
    Click(egui::Pos2),
    Arrow(egui::Key),
    Escape,
    Legend,
    Resize(egui::Vec2),
    Scale(f32),
    Hide(u32),
    Append(usize),
    Rewrite(usize),
    Shrink(usize),
    AutoFit(u8),
}

impl Op {
    /// An input the user gives with the pointer or keys over the plot.
    fn is_navigation(self) -> bool {
        matches!(
            self,
            Op::Wheel(..) | Op::Pinch(..) | Op::Drag(..) | Op::DoubleClick(..)
        )
    }
}

fn pick_op(rng: &mut Rng, page: &Page) -> Op {
    let rect = page
        .seen
        .plot_rect
        .or(page.seen.rect)
        .unwrap_or(egui::Rect::from_min_size(egui::Pos2::ZERO, page.size));
    let at = |rng: &mut Rng| {
        egui::pos2(
            rect.left() + rect.width() * rng.unit(),
            rect.top() + rect.height() * rng.unit(),
        )
    };
    match rng.below(100) {
        0..=17 => Op::Wheel(rng.below(6) as u8, at(rng)),
        18..=21 => Op::Pinch(if rng.chance(0.5) { 1.4 } else { 0.7 }, at(rng)),
        22..=39 => {
            let button = match rng.below(5) {
                0..=2 => egui::PointerButton::Primary,
                3 => egui::PointerButton::Secondary,
                _ => egui::PointerButton::Middle,
            };
            let d = egui::vec2(rng.unit() - 0.5, rng.unit() - 0.5) * 240.0;
            Op::Drag(button, at(rng), d)
        }
        40..=44 => Op::SetPrimary(ACTIONS[rng.below(ACTIONS.len())]),
        45..=49 => Op::Toolbox(ACTIONS[rng.below(6)]),
        50..=51 => Op::Secondary(ACTIONS[rng.below(ACTIONS.len())]),
        52..=56 => Op::DoubleClick(at(rng)),
        57..=61 => Op::Click(at(rng)),
        62..=65 => Op::Arrow([egui::Key::ArrowLeft, egui::Key::ArrowRight][rng.below(2)]),
        66 => Op::Escape,
        67..=68 => Op::Legend,
        69..=71 => Op::Resize(egui::vec2(
            200.0 + 380.0 * rng.unit(),
            150.0 + 300.0 * rng.unit(),
        )),
        72..=73 => Op::Scale([1.0, 1.5, 2.0][rng.below(3)]),
        74..=75 => Op::Hide(1 + rng.below(4) as u32),
        76..=85 => Op::Append(1 + rng.below(3000)),
        86..=90 => Op::Rewrite(rng.below(1500)),
        91..=95 => Op::Shrink(rng.below(40)),
        _ => Op::AutoFit(rng.below(3) as u8),
    }
}

fn button_event(pos: egui::Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn apply(h: &mut Harness<'_, Page>, op: Op, rng: &mut Rng) {
    let id = h.state().seen.id;
    match op {
        Op::Wheel(kind, at) => {
            let modifiers = match kind {
                0 => egui::Modifiers::NONE,
                1 => egui::Modifiers::SHIFT,
                2 => egui::Modifiers::COMMAND,
                3 => egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                4 => egui::Modifiers::COMMAND | egui::Modifiers::ALT,
                _ => egui::Modifiers::ALT,
            };
            h.hover_at(at);
            h.step();
            h.event(egui::Event::ModifiersChanged(modifiers));
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, if rng.chance(0.5) { 60.0 } else { -60.0 }),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers,
            });
            h.run_steps(4);
            h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
            h.run_steps(4);
        }
        Op::Pinch(f, at) => {
            h.hover_at(at);
            h.step();
            h.event(egui::Event::Zoom(f));
            h.run_steps(2);
        }
        Op::Drag(button, from, d) => {
            h.hover_at(from);
            h.step();
            h.event(button_event(from, button, true));
            for k in 1..=4 {
                h.hover_at(from + d * (k as f32 / 4.0));
                h.step();
            }
            h.event(button_event(from + d, button, false));
            h.run_steps(2);
        }
        Op::SetPrimary(action) => {
            if let Some(id) = id {
                let ctx = h.ctx.clone();
                match h.state().kind {
                    Kind::Live => MonotonicPlot::set_primary_drag(&ctx, id, action),
                    // A polar or 3D plot has no primary drag to set.
                    Kind::Polar | Kind::Surface => {}
                    _ => Plot::set_primary_drag(&ctx, id, action),
                }
            }
            h.run_steps(2);
        }
        Op::Toolbox(action) => {
            let label = tool_label(action);
            if h.state().toolbox
                && h.state().kind.rectangular()
                && let Some(label) = label
                && let Some(node) = h.query_by_label(label)
            {
                node.click();
            }
            h.run_steps(2);
        }
        Op::Secondary(action) => {
            h.state_mut().secondary = action;
            h.run_steps(2);
        }
        Op::DoubleClick(at) => {
            // egui counts a click within 0.3 s of the two before it as a
            // triple click, which is not a double click: an earlier step's
            // click must be older than that.
            h.hover_at(at);
            h.run_steps(20);
            for _ in 0..2 {
                h.event(button_event(at, egui::PointerButton::Primary, true));
                h.step();
                h.event(button_event(at, egui::PointerButton::Primary, false));
                h.step();
            }
            h.run_steps(2);
        }
        Op::Click(at) => {
            h.run_steps(20);
            h.hover_at(at);
            h.step();
            h.event(button_event(at, egui::PointerButton::Primary, true));
            h.step();
            h.event(button_event(at, egui::PointerButton::Primary, false));
            h.run_steps(3);
        }
        Op::Arrow(key) => {
            h.key_press(key);
            h.run_steps(2);
        }
        Op::Escape => {
            h.key_press(egui::Key::Escape);
            h.run_steps(2);
        }
        Op::Legend => {
            if let Some(plot) = h.state().seen.plot_rect {
                let at = egui::pos2(plot.right() - 40.0, plot.top() + 12.0);
                h.hover_at(at);
                h.step();
                h.event(button_event(at, egui::PointerButton::Primary, true));
                h.step();
                h.event(button_event(at, egui::PointerButton::Primary, false));
            }
            h.run_steps(3);
        }
        Op::Resize(size) => {
            h.state_mut().size = size;
            h.run_steps(2);
        }
        Op::Scale(ppp) => {
            h.ctx.set_pixels_per_point(ppp);
            h.run_steps(3);
        }
        Op::Hide(frames) => {
            h.state_mut().hidden = frames;
            h.run_steps(frames as usize + 2);
        }
        Op::Append(n) => {
            let page = h.state_mut();
            if page.kind == Kind::Live {
                page.push_live(n);
            } else {
                let len = (page.xs.len() + n.min(500)).min(4000);
                page.rewrite(len, rng);
            }
            h.run_steps(2);
        }
        Op::Rewrite(n) => {
            if h.state().kind == Kind::Live {
                h.state_mut().restart_live(n);
            } else {
                h.state_mut().rewrite(n.min(4000), rng);
            }
            h.run_steps(2);
        }
        Op::Shrink(n) if h.state().kind == Kind::Live => {
            h.state_mut().restart_live(n);
            h.run_steps(2);
        }
        Op::Shrink(n) => {
            let page = h.state_mut();
            let len = n.min(page.xs.len());
            page.xs.truncate(len);
            page.ys.truncate(len);
            page.side = page.side.min(2 + n / 4);
            page.revision += 1;
            h.run_steps(2);
        }
        Op::AutoFit(k) => {
            h.state_mut().auto_fit = [AutoFit::Grow, AutoFit::Always, AutoFit::Once][k as usize];
            h.run_steps(2);
        }
    }
}

// ---- invariants ----

fn check(
    h: &Harness<'_, Page>,
    op: Op,
    before: Option<PlotBounds>,
    was_following: Option<bool>,
) -> Vec<String> {
    let page = h.state();
    let seen = &page.seen;
    let mut bad = Vec::new();
    for error in &seen.errors {
        bad.push(format!("error: {error}"));
    }
    if let Some(b) = seen.bounds {
        for axis in 0..2 {
            let (min, max) = (b.min[axis], b.max[axis]);
            if !(min.is_finite() && max.is_finite() && min < max) {
                bad.push(format!(
                    "axis {axis} bounds not finite or empty: {min}..{max}"
                ));
            }
        }
    }
    // A live plot's follow: while following, the right edge is on the newest
    // sample; a double click resumes it.
    // One sample has no span to place a window by (the renderer keeps the
    // axis, reported with this test).
    if page.kind == Kind::Live && page.hidden == 0 && page.live_pushed > 1 {
        if let (Some(true), Some(b)) = (seen.following, seen.bounds) {
            let span = b.max[0] - b.min[0];
            let newest = page.newest();
            if (b.max[0] - newest).abs() > 1e-6 * span.max(1e-9) + 2e-3 {
                bad.push(format!(
                    "following but the right edge {} is not the newest sample {newest}",
                    b.max[0]
                ));
            }
        }
        // A double click that reached the plot (not the toolbox, the
        // legend, or a point past the window's edge).
        if matches!(op, Op::DoubleClick(_)) && seen.double_clicked && seen.following == Some(false)
        {
            bad.push("a double click did not resume the follow".into());
        }
        let _ = was_following;
    }
    // The selection names data the plot still has.
    match (&seen.selected, page.kind) {
        (Some(DataIndex::Point { index, .. }), Kind::Line | Kind::Polar)
            if *index >= page.xs.len() =>
        {
            bad.push(format!("selected point {index} of {}", page.xs.len()));
        }
        (Some(DataIndex::Point { index, .. }), Kind::Live) if *index >= page.live_pushed => {
            bad.push(format!("selected sample {index} of {}", page.live_pushed));
        }
        (Some(DataIndex::Range { last, .. }), Kind::Candles) if *last >= page.xs.len() => {
            bad.push(format!(
                "selected candles up to {last} of {}",
                page.xs.len()
            ));
        }
        _ => {}
    }
    // A navigation that moved the view says so.
    if op.is_navigation()
        && page.kind != Kind::Live
        && page.hidden == 0
        && before.is_some()
        && seen.bounds != before
        && !seen.view_changed
    {
        bad.push(format!(
            "the view moved ({before:?} -> {:?}) without view_changed",
            seen.bounds
        ));
    }
    // The toolbox shows the tool in effect.
    if page.toolbox
        && page.kind.rectangular()
        && page.hidden == 0
        && let Some(action) = seen.primary_drag
    {
        for tool in ACTIONS {
            let Some(label) = tool_label(tool) else {
                continue;
            };
            if let Some(node) = h.query_by_label(label) {
                // egui publishes a selected button as toggled.
                let selected =
                    node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True);
                if selected != (tool == action) {
                    bad.push(format!(
                        "toolbox {label} highlighted={selected} but primary_drag={action:?}"
                    ));
                }
            }
        }
    }
    bad
}

fn shots_dir() -> Option<String> {
    std::env::var("FIGGY_STRESS_SHOTS").ok()
}

/// Runs `sequences` × `steps` random steps on `kind`, returning the failures.
fn run_kind(kind: Kind, seed: u64, sequences: u64, steps: u64) -> Vec<String> {
    let mut failures = Vec::new();
    for s in 0..sequences {
        let seq_seed = seed ^ (s.wrapping_mul(0xA24B_AED4_963E_E407)) ^ (kind as u64) << 56;
        let mut rng = Rng::new(seq_seed);
        let mut h = harness(kind, &mut rng);
        let mut log: Vec<Op> = Vec::new();
        let mut peak_memory = 0u64;
        let mut early_memory = None;
        for step in 0..steps {
            let op = pick_op(&mut rng, h.state());
            log.push(op);
            let before = h.state().seen.bounds;
            let was_following = h.state().seen.following;
            h.state_mut().seen.view_changed = false;
            h.state_mut().seen.double_clicked = false;
            h.state_mut().seen.errors.clear();
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                apply(&mut h, op, &mut rng);
            }));
            if let Err(panic) = outcome {
                let message = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                failures.push(format!(
                    "{kind:?} seed {seq_seed:#x} step {step} {op:?}: PANIC {message}\n  ops: {:?}",
                    &log[log.len().saturating_sub(8)..]
                ));
                break;
            }
            let bad = check(&h, op, before, was_following);
            if std::env::var_os("FIGGY_STRESS_TRACE").is_some() {
                let seen = &h.state().seen;
                eprintln!(
                    "TRACE {kind:?} {seq_seed:#x} {step} {op:?} bounds={:?} following={:?} selected={:?} plot={:?} dbl={} ppp={}",
                    seen.bounds,
                    seen.following,
                    seen.selected,
                    seen.plot_rect,
                    seen.double_clicked,
                    h.ctx.pixels_per_point()
                );
            }
            if !bad.is_empty() {
                if let Some(dir) = shots_dir()
                    && let Ok(image) = h.render()
                {
                    let _ = image.save(format!("{dir}/{kind:?}-{seq_seed:x}-{step}.png"));
                }
                failures.push(format!(
                    "{kind:?} seed {seq_seed:#x} step {step} {op:?}: {}\n  ops: {:?}",
                    bad.join("; "),
                    &log[log.len().saturating_sub(8)..]
                ));
                break;
            }
            // Every few steps the GPU draws, so picks and uploads run too.
            if step % 7 == 0 {
                let _ = h.render();
            }
            if let Some(figgy) = FiggyContext::get(&h.ctx) {
                let bytes = figgy.gpu_memory_bytes().unwrap_or(0);
                peak_memory = peak_memory.max(bytes);
                if step == steps / 4 {
                    early_memory = Some(peak_memory);
                }
            }
        }
        // No leak: the GPU memory at the end is of the order of what the
        // first quarter needed (the data is capped).
        if let (Some(early), Some(figgy)) = (early_memory, FiggyContext::get(&h.ctx)) {
            let last = figgy.gpu_memory_bytes().unwrap_or(0);
            if last > early.saturating_mul(4).max(64 << 20) {
                failures.push(format!(
                    "{kind:?} seed {seq_seed:#x}: GPU memory grew from {early} to {last} (peak {peak_memory})"
                ));
            }
        }
    }
    failures
}

#[test]
fn random_interaction_sequences_keep_every_invariant() {
    let seed = env_or("FIGGY_STRESS_SEED", 0x5EED_F166);
    let sequences = env_or("FIGGY_STRESS_SEQUENCES", 3);
    let steps = env_or("FIGGY_STRESS_STEPS", 60);
    let mut failures = Vec::new();
    // `FIGGY_STRESS_KINDS=Live,Line` runs only those kinds.
    let only = std::env::var("FIGGY_STRESS_KINDS").ok();
    for kind in Kind::ALL {
        if only
            .as_deref()
            .is_some_and(|only| !only.split(',').any(|name| name == format!("{kind:?}")))
        {
            continue;
        }
        failures.extend(run_kind(kind, seed, sequences, steps));
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---- edge data for every item kind ----

/// The item kinds, each shown alone in the widget it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EdgeKind {
    Line,
    Points,
    Bars,
    Histogram,
    Heatmap,
    BoxPlot,
    Candles,
    Band,
    PolarLine,
    Radar,
    Pie,
    Line3D,
    Points3D,
    Surface,
    Live,
}

const EDGE_KINDS: [EdgeKind; 15] = [
    EdgeKind::Line,
    EdgeKind::Points,
    EdgeKind::Bars,
    EdgeKind::Histogram,
    EdgeKind::Heatmap,
    EdgeKind::BoxPlot,
    EdgeKind::Candles,
    EdgeKind::Band,
    EdgeKind::PolarLine,
    EdgeKind::Radar,
    EdgeKind::Pie,
    EdgeKind::Line3D,
    EdgeKind::Points3D,
    EdgeKind::Surface,
    EdgeKind::Live,
];

/// The data cases. Log axes are not offered by the widgets, so negative
/// values on one are not a case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Empty,
    One,
    Equal,
    NanInf,
    /// 1e300: past the f32 range the column pool's value pairs hold, so
    /// the upload is refused (#609).
    Huge,
    /// 1e-300: below it, refused the same way.
    Tiny,
    /// 1e30 and 1e-30: large and small, inside it.
    Large,
    Small,
    Descending,
    Mismatched,
}

const CASES: [Case; 10] = [
    Case::Empty,
    Case::One,
    Case::Equal,
    Case::NanInf,
    Case::Huge,
    Case::Tiny,
    Case::Large,
    Case::Small,
    Case::Descending,
    Case::Mismatched,
];

fn case_data(case: Case) -> (Vec<f64>, Vec<f64>) {
    let n = 24;
    let ramp = |scale: f64| -> (Vec<f64>, Vec<f64>) {
        (
            (0..n).map(|i| i as f64 * scale).collect(),
            (0..n)
                .map(|i| (i as f64 * 0.5).sin().abs() * scale + scale)
                .collect(),
        )
    };
    match case {
        Case::Empty => (Vec::new(), Vec::new()),
        Case::One => (vec![2.0], vec![3.0]),
        Case::Equal => (vec![1.0; n], vec![5.0; n]),
        Case::NanInf => {
            let (mut x, mut y) = ramp(1.0);
            y[3] = f64::NAN;
            y[7] = f64::INFINITY;
            y[11] = f64::NEG_INFINITY;
            x[15] = f64::NAN;
            (x, y)
        }
        Case::Huge => ramp(1e300),
        Case::Tiny => ramp(1e-300),
        Case::Large => ramp(1e30),
        Case::Small => ramp(1e-30),
        Case::Descending => {
            let (mut x, y) = ramp(1.0);
            x.reverse();
            (x, y)
        }
        Case::Mismatched => {
            let (x, mut y) = ramp(1.0);
            y.truncate(n / 2);
            (x, y)
        }
    }
}

struct Edge {
    kind: EdgeKind,
    xs: Vec<f64>,
    ys: Vec<f64>,
    live: MonotonicBuffer<f64>,
    revision: u64,
    seen: Seen,
}

impl Edge {
    fn new(kind: EdgeKind) -> Self {
        Self {
            kind,
            xs: Vec::new(),
            ys: Vec::new(),
            live: MonotonicBuffer::new(1, 0.0, 1.0),
            revision: 0,
            seen: Seen::default(),
        }
    }

    fn set(&mut self, xs: Vec<f64>, ys: Vec<f64>) {
        self.live = MonotonicBuffer::new(1, 0.0, 1.0);
        if !ys.is_empty() {
            self.live.push(&[ys.as_slice()]).expect("push");
        }
        self.xs = xs;
        self.ys = ys;
        self.revision += 1;
    }
}

fn show_edge(ui: &mut egui::Ui, e: &mut Edge) {
    let (xs, ys) = (e.xs.as_slice(), e.ys.as_slice());
    let rev = e.revision;
    let lower: Vec<f64> = ys.iter().map(|y| y - 1.0).collect();
    let upper: Vec<f64> = ys.iter().map(|y| y + 1.0).collect();
    let mut seen = std::mem::take(&mut e.seen);
    let plot = || Plot::new("edge").width(400.0).height(300.0);
    match e.kind {
        EdgeKind::Line => seen.record(&plot().show(ui, |p| {
            p.line(Line::new("l", xs, ys).revision(rev));
        })),
        EdgeKind::Points => seen.record(&plot().show(ui, |p| {
            p.points(Points::new("p", xs, ys).revision(rev));
        })),
        EdgeKind::Bars => seen.record(&plot().show(ui, |p| {
            p.bar_chart(BarChart::new("b", ys).revision(rev));
        })),
        EdgeKind::Histogram => {
            let mut edges = xs.to_vec();
            if let Some(last) = edges.last().copied() {
                edges.push(last + 1.0);
            }
            seen.record(&plot().show(ui, |p| {
                p.histogram(Histogram::new("h", &edges, ys).revision(rev));
            }));
        }
        EdgeKind::Heatmap => seen.record(&plot().show(ui, |p| {
            p.heatmap(Heatmap::new("f", xs, xs, std::iter::repeat_n(ys, xs.len())).revision(rev));
        })),
        EdgeKind::BoxPlot => seen.record(&plot().show(ui, |p| {
            p.box_plot(BoxPlot::new("bx", &lower, &lower, ys, &upper, &upper).revision(rev));
        })),
        EdgeKind::Candles => seen.record(&plot().show(ui, |p| {
            p.candles(Candles::new("c", xs, ys, &upper, &lower, ys).revision(rev));
        })),
        EdgeKind::Band => seen.record(&plot().show(ui, |p| {
            p.band(Band::new("bd", xs, &lower, &upper).revision(rev));
        })),
        EdgeKind::PolarLine => seen.record(
            &PolarPlot::new("edge")
                .width(400.0)
                .height(300.0)
                .show(ui, |p| {
                    p.line(Line::new("r", xs, ys).revision(rev));
                }),
        ),
        EdgeKind::Radar => {
            // The categories are the host's configuration, not data: they
            // stay while the values change.
            let names: Vec<String> = (0..24).map(|i| format!("c{i}")).collect();
            seen.record(
                &RadarChart::new("edge")
                    .width(400.0)
                    .height(300.0)
                    .categories(&names)
                    .show(ui, |p| {
                        p.polygon(RadarPolygon::new("poly", ys).revision(rev));
                    }),
            );
        }
        EdgeKind::Pie => seen.record(&PieChart::new("edge").width(400.0).height(300.0).show(
            ui,
            |p| {
                for (i, y) in ys.iter().enumerate() {
                    p.slice(Slice::new(format!("s{i}"), *y));
                }
            },
        )),
        EdgeKind::Line3D => seen.record(&Plot3D::new("edge").width(400.0).height(300.0).show(
            ui,
            |p| {
                p.line(Line3D::new("l3", xs, ys, &upper).revision(rev));
            },
        )),
        EdgeKind::Points3D => seen.record(&Plot3D::new("edge").width(400.0).height(300.0).show(
            ui,
            |p| {
                p.points(Points3D::new("p3", xs, ys, &upper).revision(rev));
            },
        )),
        EdgeKind::Surface => seen.record(&Plot3D::new("edge").width(400.0).height(300.0).show(
            ui,
            |p| {
                p.surface(
                    Surface::new("s", xs, xs, std::iter::repeat_n(ys, xs.len())).revision(rev),
                );
            },
        )),
        EdgeKind::Live => seen.record(&MonotonicPlot::new("edge").width(400.0).height(300.0).show(
            ui,
            |p| {
                p.group(MonotonicGroup::from_buffer("daq", &e.live).line(MonotonicLine::new("ch")));
            },
        )),
    }
    e.seen = seen;
}

fn edge_harness(kind: EdgeKind) -> Harness<'static, Edge> {
    let render_state = create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    );
    let installed = render_state.clone();
    Harness::builder()
        .with_size(egui::vec2(480.0, 360.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, e: &mut Edge| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("figgy context");
                }
                show_edge(ui, e);
            },
            Edge::new(kind),
        )
}

/// Runs `f` and turns a panic into its message.
fn caught(f: impl FnOnce()) -> Result<(), String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|panic| {
        panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_default()
    })
}

/// The checks every edge state passes: the bounds a widget reports are
/// finite and not empty.
fn edge_bad(seen: &Seen) -> Vec<String> {
    let mut bad = Vec::new();
    if let Some(b) = seen.bounds {
        for axis in 0..2 {
            let (min, max) = (b.min[axis], b.max[axis]);
            if !(min.is_finite() && max.is_finite() && min < max) {
                bad.push(format!("axis {axis} bounds {min}..{max}"));
            }
        }
    }
    bad
}

/// Shows the case, clicks the middle, zooms, steps the selection and
/// draws, then empties the data while zoomed and selected.
fn edge_case(h: &mut Harness<'_, Edge>, case: Case) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    let (xs, ys) = case_data(case);
    h.state_mut().set(xs.clone(), ys.clone());
    h.state_mut().seen.errors.clear();
    caught(|| h.run_steps(3))?;
    let center = h
        .state()
        .seen
        .plot_rect
        .or(h.state().seen.rect)
        .map_or(egui::pos2(200.0, 150.0), |r| r.center());
    // A double click ends the last case's zoom: the new data is fitted.
    caught(|| {
        h.hover_at(center);
        h.run_steps(20);
        for _ in 0..2 {
            h.event(button_event(center, egui::PointerButton::Primary, true));
            h.step();
            h.event(button_event(center, egui::PointerButton::Primary, false));
            h.step();
        }
        h.run_steps(3);
    })?;
    caught(|| {
        if let Ok(image) = h.render()
            && let Some(dir) = shots_dir()
        {
            let kind = h.state().kind;
            let _ = image.save(format!("{dir}/edge-{kind:?}-{case:?}-fit.png"));
        }
    })?;
    let mut bad = edge_bad(&h.state().seen);
    // The fitted x range holds every finite x a plot with an x column
    // draws (huge and tiny magnitudes included).
    let has_x = matches!(
        h.state().kind,
        EdgeKind::Line | EdgeKind::Points | EdgeKind::Band | EdgeKind::Candles
    );
    // The pool holds each value as an f32 pair (`split_f64_to_f32_pair`)
    // and refuses magnitudes past f32 (#609), so `Huge` and `Tiny` check
    // only that nothing panics, the bounds stay valid and the widget
    // reports the refusal.
    let representable = !matches!(case, Case::Huge | Case::Tiny);
    if has_x
        && representable
        && let Some(b) = h.state().seen.bounds
    {
        let n = xs.len().min(ys.len());
        let finite = || {
            xs[..n]
                .iter()
                .zip(&ys[..n])
                .filter(|(x, y)| x.is_finite() && y.is_finite())
                .map(|(x, _)| *x)
        };
        if let (Some(lo), Some(hi)) = (finite().reduce(f64::min), finite().reduce(f64::max))
            && (lo < b.min[0] || hi > b.max[0])
        {
            bad.push(format!(
                "fitted x {}..{} misses the data {lo}..{hi}",
                b.min[0], b.max[0]
            ));
        }
    }
    caught(|| {
        h.hover_at(center);
        h.run_steps(20);
        h.event(button_event(center, egui::PointerButton::Primary, true));
        h.step();
        h.event(button_event(center, egui::PointerButton::Primary, false));
        h.step();
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 3.0),
            modifiers: egui::Modifiers::CTRL,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(2);
        h.key_press(egui::Key::ArrowRight);
        h.run_steps(2);
    })?;
    caught(|| {
        if let Ok(image) = h.render()
            && let Some(dir) = shots_dir()
        {
            let kind = h.state().kind;
            let _ = image.save(format!("{dir}/edge-{kind:?}-{case:?}.png"));
        }
    })?;
    bad.extend(edge_bad(&h.state().seen));
    // Emptied while zoomed and selected.
    h.state_mut().set(Vec::new(), Vec::new());
    caught(|| h.run_steps(3))?;
    caught(|| {
        let _ = h.render();
    })?;
    bad.extend(edge_bad(&h.state().seen));
    if let Some(selected) = &h.state().seen.selected
        && h.state().kind != EdgeKind::Live
    {
        bad.push(format!("selection {selected:?} kept on empty data"));
    }
    let errors = std::mem::take(&mut h.state_mut().seen.errors);
    for error in errors {
        if expected_error(h.state().kind, case, &error) {
            notes.push(format!("error: {error}"));
        } else {
            bad.push(error);
        }
    }
    bad.dedup();
    if bad.is_empty() {
        Ok(notes)
    } else {
        Err(bad.join("; "))
    }
}

/// The errors that are the widget's clear answer to data it cannot draw,
/// rather than a defect: a pie's slices are its configuration (1..64
/// finite, nonnegative values, a DataLess limit), and a radar polygon holds
/// one value per category the host named.
fn expected_error(kind: EdgeKind, case: Case, error: &str) -> bool {
    // A value outside f32's range is refused at upload (#609).
    if matches!(case, Case::Huge | Case::Tiny) && error.contains("outside the f32 range") {
        return true;
    }
    match kind {
        EdgeKind::Pie => error.contains("radial chart"),
        EdgeKind::Radar => {
            matches!(case, Case::One | Case::Mismatched) && error.contains("one value per category")
        }
        _ => false,
    }
}

#[test]
fn every_item_kind_takes_edge_data() {
    let mut failures = Vec::new();
    let mut notes = Vec::new();
    for kind in EDGE_KINDS {
        let mut h = edge_harness(kind);
        for case in CASES {
            match edge_case(&mut h, case) {
                Ok(n) => notes.extend(n.into_iter().map(|n| format!("{kind:?}/{case:?}: {n}"))),
                Err(e) => failures.push(format!("{kind:?}/{case:?}: {e}")),
            }
        }
    }
    // The errors a case reports are the widget's answer to bad data; they
    // are printed for review and must not panic.
    for note in &notes {
        eprintln!("{note}");
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---- regressions: one deterministic test per defect the sequences found ----

/// A harness over `state`, drawn by `show`.
fn harness_with<S: 'static>(
    state: S,
    show: impl Fn(&mut egui::Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let render_state = create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    );
    let installed = render_state.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(480.0, 360.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, state: &mut S| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("figgy context");
                }
                show(ui, state);
            },
            state,
        );
    h.run_steps(3);
    h
}

/// A click at `at`, spaced from any earlier click so egui counts it once.
/// A frame is drawn first: a pick reads the ink drawn.
fn click_at<S>(h: &mut Harness<'_, S>, at: egui::Pos2) {
    let _ = h.render();
    h.hover_at(at);
    h.run_steps(20);
    h.event(button_event(at, egui::PointerButton::Primary, true));
    h.step();
    h.event(button_event(at, egui::PointerButton::Primary, false));
    h.run_steps(3);
}

fn double_click_at<S>(h: &mut Harness<'_, S>, at: egui::Pos2) {
    h.hover_at(at);
    h.run_steps(20);
    for _ in 0..2 {
        h.event(button_event(at, egui::PointerButton::Primary, true));
        h.step();
        h.event(button_event(at, egui::PointerButton::Primary, false));
        h.step();
    }
    h.run_steps(3);
}

/// The screen position of the data point `[x, y]` in the plot seen.
fn screen_of(seen: &Seen, [x, y]: [f64; 2]) -> egui::Pos2 {
    let rect = seen.plot_rect.expect("plot rect");
    let b = seen.bounds.expect("bounds");
    let fx = (x - b.min[0]) / (b.max[0] - b.min[0]);
    let fy = (y - b.min[1]) / (b.max[1] - b.min[1]);
    egui::pos2(
        rect.left() + fx as f32 * rect.width(),
        rect.bottom() - fy as f32 * rect.height(),
    )
}

struct Data {
    xs: Vec<f64>,
    ys: Vec<f64>,
    revision: u64,
    seen: Seen,
}

impl Data {
    fn new(xs: Vec<f64>, ys: Vec<f64>) -> Self {
        Self {
            xs,
            ys,
            revision: 1,
            seen: Seen::default(),
        }
    }

    fn set(&mut self, xs: Vec<f64>, ys: Vec<f64>) {
        self.xs = xs;
        self.ys = ys;
        self.revision += 1;
    }
}

fn ramp(n: usize) -> (Vec<f64>, Vec<f64>) {
    (
        (0..n).map(|i| i as f64).collect(),
        (0..n).map(|i| (i as f64 * 0.3).sin()).collect(),
    )
}

/// An item with no rows drew an error over the whole plot ("ColumnPool:
/// empty source not allowed"), and dropping it would renumber the items
/// after it: it draws nothing, and the others keep their series ids.
#[test]
fn an_empty_item_draws_nothing_and_the_others_keep_their_ids() {
    let (xs, ys) = ramp(10);
    let mut h = harness_with(Data::new(xs, ys), |ui, d: &mut Data| {
        let mut seen = std::mem::take(&mut d.seen);
        let none: &[f64] = &[];
        seen.record(
            &Plot::new("empty").width(400.0).height(300.0).show(ui, |p| {
                p.line(Line::new("empty", none, none));
                p.line(Line::new("full", &d.xs, &d.ys).revision(d.revision));
            }),
        );
        d.seen = seen;
    });
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    let at = screen_of(&h.state().seen, [5.0, (5.0_f64 * 0.3).sin()]);
    click_at(&mut h, at);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    match &h.state().seen.selected {
        Some(DataIndex::Point { series_id, .. }) => assert_eq!(series_id, "item1"),
        other => panic!("the full line's point is selected, not {other:?}"),
    }
}

/// A selection outlived the data it named: after the host shrank the
/// rows, the response still reported the old index (a point, or a cell of
/// a smaller grid). It ends.
#[test]
fn a_selection_past_shrunk_data_ends() {
    let (xs, ys) = ramp(50);
    let mut h = harness_with(Data::new(xs, ys), |ui, d: &mut Data| {
        let mut seen = std::mem::take(&mut d.seen);
        seen.record(
            &Plot::new("shrink")
                .width(400.0)
                .height(300.0)
                .show(ui, |p| {
                    p.line(Line::new("l", &d.xs, &d.ys).revision(d.revision));
                }),
        );
        d.seen = seen;
    });
    let at = screen_of(&h.state().seen, [45.0, (45.0_f64 * 0.3).sin()]);
    click_at(&mut h, at);
    let Some(DataIndex::Point { index, .. }) = h.state().seen.selected.clone() else {
        panic!("a point is selected: {:?}", h.state().seen.selected);
    };
    assert!(index >= 40, "the click picked point {index}");
    let (xs, ys) = ramp(5);
    h.state_mut().set(xs, ys);
    h.run_steps(3);
    assert_eq!(h.state().seen.selected, None, "the selection ends");

    // A heatmap cell past a smaller grid.
    let side = std::rc::Rc::new(std::cell::Cell::new(10_usize));
    let grid = side.clone();
    let mut h = harness_with(
        Data::new(Vec::new(), Vec::new()),
        move |ui, d: &mut Data| {
            let n = grid.get();
            let axis: Vec<f64> = (0..n).map(|i| i as f64).collect();
            let field: Vec<f64> = (0..n * n).map(|k| k as f64).collect();
            let mut seen = std::mem::take(&mut d.seen);
            seen.record(
                &Plot::new("cells").width(400.0).height(300.0).show(ui, |p| {
                    p.heatmap(Heatmap::new("f", &axis, &axis, field.chunks(n)).revision(n as u64));
                }),
            );
            d.seen = seen;
        },
    );
    let at = screen_of(&h.state().seen, [8.0, 8.0]);
    click_at(&mut h, at);
    let Some(DataIndex::Cell { x, y, .. }) = h.state().seen.selected.clone() else {
        panic!("a cell is selected: {:?}", h.state().seen.selected);
    };
    assert!(x >= 3 && y >= 3, "the click picked cell {x}, {y}");
    side.set(3);
    h.run_steps(3);
    assert_eq!(h.state().seen.selected, None, "the cell selection ends");
}

/// A bar chart emptied and filled again: empty, its categorical axis had
/// no category (or, skipped, its series stayed in the document), and the
/// plot showed an error instead of nothing, then the bars again.
#[test]
fn a_bar_chart_emptied_and_filled_again_draws() {
    let mut h = harness_with(
        Data::new(Vec::new(), vec![1.0, 2.0, 3.0]),
        |ui, d: &mut Data| {
            let mut seen = std::mem::take(&mut d.seen);
            seen.record(&Plot::new("bars").width(400.0).height(300.0).show(ui, |p| {
                p.bar_chart(BarChart::new("b", &d.ys).revision(d.revision));
            }));
            d.seen = seen;
        },
    );
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    h.state_mut().set(Vec::new(), Vec::new());
    h.run_steps(3);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    h.state_mut().set(Vec::new(), vec![1.0, 2.0, 3.0, 4.0, 5.0]);
    h.run_steps(3);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    h.state_mut().set(Vec::new(), vec![2.0]);
    h.run_steps(3);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
}

/// One point, or values that are all equal, have no span: the renderer's
/// fit left the axes at their default 0..1, with the data out of view.
#[test]
fn one_point_and_equal_values_are_fitted_in_view() {
    for (xs, ys) in [(vec![2.0], vec![3.0]), (vec![7.0; 5], vec![-4.0; 5])] {
        let (x, y) = (xs[0], ys[0]);
        let h = harness_with(Data::new(xs, ys), |ui, d: &mut Data| {
            let mut seen = std::mem::take(&mut d.seen);
            seen.record(&Plot::new("one").width(400.0).height(300.0).show(ui, |p| {
                p.points(Points::new("p", &d.xs, &d.ys).revision(d.revision));
            }));
            d.seen = seen;
        });
        let b = h.state().seen.bounds.expect("bounds");
        assert!(
            b.min[0] < x && x < b.max[0] && b.min[1] < y && y < b.max[1],
            "({x}, {y}) is inside {b:?}"
        );
    }
}

/// Candles replaced by a much shorter series were summarised at the level
/// the old, wider view asked for: the new candles merged into a few at
/// the old scale, and the fit followed them away from the data.
#[test]
fn candles_replaced_by_a_shorter_series_are_fitted_to_it() {
    let candles = |n: usize| {
        let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
        let ys: Vec<f64> = (0..n).map(|i| 10.0 + (i as f64 * 0.1).sin()).collect();
        (xs, ys)
    };
    let (xs, ys) = candles(5000);
    let mut h = harness_with(Data::new(xs, ys), |ui, d: &mut Data| {
        let high: Vec<f64> = d.ys.iter().map(|y| y + 0.5).collect();
        let low: Vec<f64> = d.ys.iter().map(|y| y - 0.5).collect();
        let mut seen = std::mem::take(&mut d.seen);
        seen.record(
            &Plot::new("candles")
                .width(400.0)
                .height(300.0)
                .show(ui, |p| {
                    p.candles(
                        Candles::new("c", &d.xs, &d.ys, &high, &low, &d.ys).revision(d.revision),
                    );
                }),
        );
        d.seen = seen;
    });
    h.run_steps(3);
    let (xs, ys) = candles(30);
    h.state_mut().set(xs, ys);
    h.run_steps(6);
    let b = h.state().seen.bounds.expect("bounds");
    assert!(
        b.min[0] <= 0.0 && b.max[0] >= 29.0 && b.max[0] - b.min[0] < 60.0,
        "the 30 candles fill the view: {b:?}"
    );
}

struct LiveData {
    buffer: MonotonicBuffer<f32>,
    pushed: usize,
    /// A falling line: the plot's top right holds only the legend.
    falling: bool,
    seen: Seen,
}

impl LiveData {
    fn new(n: usize) -> Self {
        let mut data = Self {
            buffer: MonotonicBuffer::new(1, 0.0, 1e-3).retain(20_000),
            pushed: 0,
            falling: false,
            seen: Seen::default(),
        };
        data.push(n);
        data
    }

    fn push(&mut self, n: usize) {
        let from = self.pushed;
        let chunk: Vec<f32> = (from..from + n)
            .map(|i| {
                if self.falling {
                    -(i as f32) * 1e-4
                } else {
                    (i as f32 * 0.01).sin()
                }
            })
            .collect();
        if n > 0 {
            self.buffer.push(&[chunk.as_slice()]).expect("push");
        }
        self.pushed += n;
    }

    /// The host restarts: a new buffer of `n` samples.
    fn restart(&mut self, n: usize) {
        self.buffer = MonotonicBuffer::new(1, 0.0, 1e-3).retain(20_000);
        self.pushed = 0;
        self.push(n);
    }

    fn newest(&self) -> f64 {
        self.pushed.saturating_sub(1) as f64 * 1e-3
    }
}

fn live_harness(n: usize, legend: bool) -> Harness<'static, LiveData> {
    let mut data = LiveData::new(0);
    data.falling = legend;
    data.push(n);
    harness_with(data, move |ui, d: &mut LiveData| {
        let mut seen = std::mem::take(&mut d.seen);
        let mut plot = MonotonicPlot::new("live").width(400.0).height(300.0);
        if legend {
            plot = plot.legend(Legend::default());
        }
        seen.record(&plot.show(ui, |p| {
            p.group(MonotonicGroup::from_buffer("daq", &d.buffer).line(MonotonicLine::new("ch0")));
        }));
        d.seen = seen;
    })
}

/// The pixels of the default first series colour (blue) drawn.
fn line_pixels<S>(h: &mut Harness<'_, S>) -> usize {
    let image = h.render().expect("render");
    image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            b > 140 && i32::from(b) - i32::from(r) > 80 && g > 70
        })
        .count()
}

fn assert_follows(d: &LiveData) {
    let b = d.seen.bounds.expect("bounds");
    assert_eq!(d.seen.following, Some(true), "the plot follows");
    let span = b.max[0] - b.min[0];
    assert!(
        (b.max[0] - d.newest()).abs() <= 1e-6 * span + 1e-9,
        "the right edge {} is the newest sample {}",
        b.max[0],
        d.newest()
    );
}

/// Hiding the only line of a live plot's group left calls that name the
/// group with no series to name it: every append, zoom or double click
/// failed with "no series of the chart names monotonic group daq".
#[test]
fn a_live_plot_with_every_line_hidden_holds_and_resumes() {
    let mut h = live_harness(5000, true);
    let plot = h.state().seen.plot_rect.expect("plot rect");
    // The legend's symbol: the line's colour in the plot's top-right part.
    let image = h.render().expect("render");
    let (x, y) = image
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            let [r, g, b, _] = p.0;
            *x as f32 > plot.center().x
                && (*y as f32) < plot.top() + 60.0
                && b > 140
                && i32::from(b) - i32::from(r) > 80
                && g > 70
        })
        .map(|(x, y, _)| (x, y))
        .min_by_key(|&(_, y)| y)
        .expect("the legend symbol");
    let legend = egui::pos2(x as f32 + 2.0, y as f32);
    let before = line_pixels(&mut h);
    click_at(&mut h, legend);
    let after = line_pixels(&mut h);
    assert!(
        after < before / 4,
        "the line is hidden: {before} -> {after}"
    );
    h.state_mut().push(500);
    h.run_steps(3);
    double_click_at(&mut h, plot.center());
    h.state_mut().push(500);
    h.run_steps(3);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    // Shown again: the group is reduced at the newest sample.
    click_at(&mut h, legend);
    h.state_mut().push(10);
    h.run_steps(3);
    assert!(line_pixels(&mut h) > before / 2, "the line shows again");
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    assert_follows(h.state());
}

/// A buffer that replaced the one a group lent starts its revisions again:
/// at a revision the old buffer had, the plot took it for the data it had
/// reduced and kept drawing the old samples, and a selection kept naming
/// one of them.
#[test]
fn a_replaced_buffer_is_reduced_even_at_the_same_revision() {
    let mut h = live_harness(5000, false);
    let at = h.state().seen.plot_rect.expect("plot rect").center();
    click_at(&mut h, at);
    assert!(
        matches!(h.state().seen.selected, Some(DataIndex::Point { .. })),
        "a sample is selected: {:?}",
        h.state().seen.selected
    );
    let old = h.state().buffer.revision();
    // A new buffer of other samples, pushed up to the old revision.
    let mut buffer = MonotonicBuffer::new(1, 0.0, 1e-3).retain(20_000);
    let chunk: Vec<f32> = (0..500).map(|i| 5.0 + (i as f32 * 0.05).sin()).collect();
    let mut pushed = 0;
    while buffer.revision() < old {
        buffer.push(&[chunk.as_slice()]).expect("push");
        pushed += chunk.len();
    }
    assert_eq!(buffer.revision(), old, "the revisions match");
    h.state_mut().buffer = buffer;
    h.state_mut().pushed = pushed;
    h.run_steps(4);
    let b = h.state().seen.bounds.expect("bounds");
    assert!(
        (b.max[0] - h.state().newest()).abs() < 1e-9,
        "x ends at the new buffer's newest sample: {b:?}"
    );
    assert!(
        b.min[1] < 5.0 && 5.0 < b.max[1],
        "y shows the new values: {b:?}"
    );
    assert_eq!(
        h.state().seen.selected,
        None,
        "the old sample's selection ends"
    );
}

/// A following window that a restart left off the newest sample: one
/// sample has no span to autoscale to, so the axis stayed, and every later
/// append slid that stale window instead of following the data.
#[test]
fn a_restarted_live_window_follows_the_newest_sample() {
    let mut h = live_harness(5000, false);
    assert_follows(h.state());
    h.state_mut().restart(1);
    h.run_steps(3);
    h.state_mut().push(2765);
    h.run_steps(3);
    assert_follows(h.state());
    // Paused past the newest sample of restarted data, a zoom out that
    // reaches the newest sample resumes the follow there. (History longer
    // than the window first, so a pan back has somewhere to go.)
    h.state_mut().push(8000);
    h.run_steps(3);
    let plot = h.state().seen.plot_rect.expect("plot rect");
    h.hover_at(plot.center());
    h.run_steps(20);
    h.event(button_event(
        plot.center(),
        egui::PointerButton::Primary,
        true,
    ));
    h.step();
    for k in 1..=6 {
        h.hover_at(plot.center() + egui::vec2(20.0 * k as f32, 0.0));
        h.step();
    }
    h.event(button_event(
        plot.center() + egui::vec2(120.0, 0.0),
        egui::PointerButton::Primary,
        false,
    ));
    h.run_steps(3);
    assert_eq!(h.state().seen.following, Some(false), "a pan back pauses");
    h.state_mut().restart(20);
    h.run_steps(3);
    for _ in 0..6 {
        h.event(egui::Event::Zoom(0.5));
        h.step();
    }
    h.run_steps(3);
    assert_follows(h.state());
}

// ---- lifecycle ----

/// No `FiggyContext::install`: the plot answers with a clear error and
/// draws nothing, without a panic.
#[test]
fn a_plot_without_a_context_reports_it() {
    let (xs, ys) = ramp(20);
    let mut h = Harness::builder()
        .with_size(egui::vec2(480.0, 360.0))
        .build_ui_state(
            |ui, d: &mut Data| {
                let mut seen = std::mem::take(&mut d.seen);
                seen.record(&Plot::new("bare").width(400.0).height(300.0).show(ui, |p| {
                    p.line(Line::new("l", &d.xs, &d.ys));
                }));
                d.seen = seen;
            },
            Data::new(xs, ys),
        );
    h.run_steps(3);
    let errors = &h.state().seen.errors;
    assert!(
        !errors.is_empty() && errors.iter().all(|e| e.contains("no figgy context")),
        "{errors:?}"
    );
}

/// The same plot id shown twice in a frame (a host's id clash): the first
/// draws, the second reports `Error::DuplicateId` (in every build, #686),
/// and egui's own id-clash warning marks both where egui warns (the
/// default in debug builds); no panic.
#[test]
fn the_same_plot_id_shown_twice_shows_egui_s_id_clash_warning() {
    let warning_pixels = |same: bool| {
        let (xs, ys) = ramp(40);
        let mut h = harness_with(Data::new(xs, ys), move |ui, d: &mut Data| {
            // egui's warning text starts with an emoji the test fonts lack;
            // the harness's default policy panics on it.
            ui.ctx()
                .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            let mut seen = std::mem::take(&mut d.seen);
            ui.horizontal(|ui| {
                for (k, scale) in [1.0, 10.0].into_iter().enumerate() {
                    let ys: Vec<f64> = d.ys.iter().map(|y| y * scale).collect();
                    let id = if same { 0 } else { k };
                    seen.record(&Plot::new(("twice", id)).width(220.0).height(160.0).show(
                        ui,
                        |p| {
                            p.line(Line::new("l", &d.xs, &ys).revision(d.revision));
                        },
                    ));
                }
            });
            // A pie, too.
            ui.horizontal(|ui| {
                for k in 0..2 {
                    let id = if same { 0 } else { k };
                    seen.record(&PieChart::new(("pie", id)).width(220.0).height(160.0).show(
                        ui,
                        |p| {
                            p.slice(Slice::new("a", 1.0));
                            p.slice(Slice::new("b", 2.0));
                        },
                    ));
                }
            });
            d.seen = seen;
        });
        h.run_steps(5);
        let warn = h.ctx.global_style().visuals.error_fg_color;
        let image = h.render().expect("render");
        if let Some(dir) = shots_dir() {
            let _ = image.save(format!("{dir}/same-id-twice-{same}.png"));
        }
        let errors = &h.state().seen.errors;
        if same {
            assert!(
                !errors.is_empty()
                    && errors
                        .iter()
                        .all(|e| e.contains("another widget shown in this frame")),
                "{errors:?}"
            );
        } else {
            assert!(errors.is_empty(), "{errors:?}");
        }
        image
            .pixels()
            .filter(|p| {
                let [r, g, b, _] = p.0;
                r.abs_diff(warn.r()) < 30 && g.abs_diff(warn.g()) < 30 && b.abs_diff(warn.b()) < 30
            })
            .count()
    };
    let distinct = warning_pixels(false);
    let same = warning_pixels(true);
    assert!(
        same > distinct + 500,
        "egui's warning marks the clash: {distinct} warning-coloured pixels with distinct ids, {same} with one"
    );
}

/// A plot not shown for many frames, its data changing meanwhile, comes
/// back with the new data and no error; a live plot comes back at the
/// newest sample.
#[test]
fn a_plot_hidden_for_frames_comes_back_current() {
    let shown = std::rc::Rc::new(std::cell::Cell::new(true));
    let visible = shown.clone();
    let (xs, ys) = ramp(40);
    let mut h = harness_with(Data::new(xs, ys), move |ui, d: &mut Data| {
        if !visible.get() {
            return;
        }
        let mut seen = std::mem::take(&mut d.seen);
        seen.record(
            &Plot::new("away")
                .width(400.0)
                .height(300.0)
                .auto_fit(AutoFit::Always)
                .show(ui, |p| {
                    p.line(Line::new("l", &d.xs, &d.ys).revision(d.revision));
                }),
        );
        d.seen = seen;
    });
    shown.set(false);
    h.run_steps(120);
    let (xs, ys) = ramp(400);
    h.state_mut().set(xs, ys);
    h.run_steps(10);
    shown.set(true);
    h.run_steps(3);
    let _ = h.render();
    let b = h.state().seen.bounds.expect("bounds");
    assert!(b.max[0] >= 399.0, "the new data is fitted: {b:?}");
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );

    let shown = std::rc::Rc::new(std::cell::Cell::new(true));
    let visible = shown.clone();
    let mut h = harness_with(LiveData::new(5000), move |ui, d: &mut LiveData| {
        if !visible.get() {
            return;
        }
        let mut seen = std::mem::take(&mut d.seen);
        seen.record(
            &MonotonicPlot::new("away")
                .width(400.0)
                .height(300.0)
                .show(ui, |p| {
                    p.group(
                        MonotonicGroup::from_buffer("daq", &d.buffer)
                            .line(MonotonicLine::new("ch0")),
                    );
                }),
        );
        d.seen = seen;
    });
    shown.set(false);
    for _ in 0..60 {
        h.state_mut().push(100);
        h.step();
    }
    shown.set(true);
    h.run_steps(3);
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    assert_follows(h.state());
}

/// Fifty plots in a scroll area, scrolled through top to bottom and back:
/// no error, and the GPU memory the context holds stays of the order the
/// plots need (each keeps its columns; nothing grows per frame).
#[test]
fn fifty_plots_in_a_scroll_area_scroll_through() {
    let (xs, ys) = ramp(2000);
    let mut h = harness_with(Data::new(xs, ys), |ui, d: &mut Data| {
        let mut seen = std::mem::take(&mut d.seen);
        egui::ScrollArea::vertical().show(ui, |ui| {
            for k in 0..50 {
                let ys: Vec<f64> = d.ys.iter().map(|y| y + k as f64).collect();
                let r = Plot::new(("many", k))
                    .width(400.0)
                    .height(160.0)
                    .show(ui, |p| {
                        p.line(Line::new("l", &d.xs, &ys).revision(d.revision));
                    });
                seen.errors.extend(r.error.iter().map(ToString::to_string));
            }
        });
        d.seen = seen;
    });
    let figgy = FiggyContext::get(&h.ctx).expect("figgy");
    let mut peak = 0;
    let mut after_first_pass = 0;
    for pass in 0..2 {
        for direction in [-1.0_f32, 1.0] {
            for _ in 0..40 {
                h.hover_at(egui::pos2(200.0, 180.0));
                h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, 240.0 * direction),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                });
                h.run_steps(2);
                let _ = h.render();
                peak = peak.max(figgy.gpu_memory_bytes().unwrap_or(0));
            }
        }
        if pass == 0 {
            after_first_pass = peak;
        }
    }
    assert!(
        h.state().seen.errors.is_empty(),
        "{:?}",
        h.state().seen.errors
    );
    // The second pass draws the same plots: it needs no more memory.
    assert!(
        peak <= after_first_pass + (after_first_pass >> 3),
        "GPU memory grew on the second pass: {after_first_pass} -> {peak}"
    );
    eprintln!("fifty plots: peak GPU memory {peak} bytes");
}

/// The device lost under a plot (destroyed, as a driver reset would): the
/// plot reports an error, without a panic.
#[test]
fn a_lost_device_is_an_error_not_a_panic() {
    let render_state = create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    );
    let installed = render_state.clone();
    let device = render_state.device.clone();
    let (xs, ys) = ramp(100);
    let mut h = Harness::builder()
        .with_size(egui::vec2(480.0, 360.0))
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, d: &mut Data| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("figgy context");
                }
                let mut seen = std::mem::take(&mut d.seen);
                seen.record(&Plot::new("lost").width(400.0).height(300.0).show(ui, |p| {
                    p.line(Line::new("l", &d.xs, &d.ys).revision(d.revision));
                }));
                d.seen = seen;
            },
            Data::new(xs, ys),
        );
    h.run_steps(3);
    device.destroy();
    let outcome = caught(|| {
        let (xs, ys) = ramp(200);
        h.state_mut().set(xs, ys);
        h.run_steps(3);
    });
    assert!(outcome.is_ok(), "a panic: {outcome:?}");
    eprintln!(
        "after the device was lost: {:?}",
        h.state().seen.errors.first()
    );
}

/// A chunk of another channel count than the buffer's was dropped without
/// a word: it is refused with a clear error, and nothing is added.
#[test]
fn a_buffer_push_of_the_wrong_channel_count_is_refused() {
    let mut buffer = MonotonicBuffer::<f32>::new(2, 0.0, 1.0);
    buffer
        .push(&[&[1.0, 2.0], &[3.0, 4.0]])
        .expect("two channels");
    let revision = buffer.revision();
    let one: [&[f32]; 1] = [&[5.0]];
    let three: [&[f32]; 3] = [&[5.0], &[6.0], &[7.0]];
    for chunk in [&one[..], &three[..]] {
        let error = buffer.push(chunk).expect_err("refused");
        assert!(
            matches!(error, egui_figure::Error::ChannelCount { expected: 2, got } if got == chunk.len()),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!("the chunk holds {} channels; the buffer has 2", chunk.len())
        );
    }
    assert_eq!(buffer.len(), 2, "nothing was added");
    assert_eq!(buffer.revision(), revision);
    // An empty chunk of the right count adds nothing and is fine.
    buffer.push(&[&[], &[]]).expect("empty chunk");
    assert_eq!(buffer.len(), 2);
}

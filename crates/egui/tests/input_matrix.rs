//! The input matrix: every input over every region of a plot inside a
//! `ScrollArea`, under every configuration the README documents, each set at
//! run time. A cell passes when the axes that moved and how, whether the
//! page scrolled, and what `PlotResponse::interaction` reported all match
//! the README's bindings.
//!
//! `FIGGY_MATRIX_OUT=<file>` writes the whole matrix as a Markdown table.

use egui_figure::{
    BarChart, Candles, DragAction, FiggyContext, FiggyOptions, Heatmap, InputPolicy, Line,
    MonotonicGroup, MonotonicLine, MonotonicPlot, MonotonicSlices, PieChart, Plot, Plot3D,
    PlotBounds, PolarPlot, Propagation, RadarChart, RadarPolygon, Slice, Surface, ZoomModifiers,
};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};

// ---- inputs ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    Wheel,
    ShiftWheel,
    CtrlWheel,
    CtrlShiftWheel,
    CtrlAltWheel,
    AltWheel,
    Pinch,
    LeftDrag,
    RightDrag,
    MiddleDrag,
    Click,
    DoubleClick,
}

const INPUTS: [Input; 12] = [
    Input::Wheel,
    Input::ShiftWheel,
    Input::CtrlWheel,
    Input::CtrlShiftWheel,
    Input::CtrlAltWheel,
    Input::AltWheel,
    Input::Pinch,
    Input::LeftDrag,
    Input::RightDrag,
    Input::MiddleDrag,
    Input::Click,
    Input::DoubleClick,
];

impl Input {
    /// The modifiers held with a wheel input.
    fn modifiers(self) -> egui::Modifiers {
        use egui::Modifiers as M;
        match self {
            Self::ShiftWheel => M::SHIFT,
            Self::CtrlWheel => M::CTRL,
            Self::CtrlShiftWheel => M::CTRL | M::SHIFT,
            Self::CtrlAltWheel => M::CTRL | M::ALT,
            Self::AltWheel => M::ALT,
            _ => M::NONE,
        }
    }

    fn is_wheel(self) -> bool {
        matches!(
            self,
            Self::Wheel
                | Self::ShiftWheel
                | Self::CtrlWheel
                | Self::CtrlShiftWheel
                | Self::CtrlAltWheel
                | Self::AltWheel
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Region {
    Plot,
    XLabels,
    YLabels,
}

const REGIONS: [Region; 3] = [Region::Plot, Region::XLabels, Region::YLabels];

// ---- configurations ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Via {
    Builder,
    Code,
    Toolbox,
}

#[derive(Clone, Copy, Debug)]
struct Config {
    name: &'static str,
    primary: DragAction,
    via: Via,
    secondary: DragAction,
    modifiers: Option<ZoomModifiers>,
    /// egui's own zoom modifier changed to Alt (and its vertical scroll
    /// modifier to nothing, so Alt is only the zoom).
    egui_alt_zoom: bool,
    zoom: [bool; 2],
    drag: [bool; 2],
    scroll: [bool; 2],
    /// `allow_axis_zoom_drag`.
    axis_drag: [bool; 2],
    policy: InputPolicy,
}

fn base() -> Config {
    Config {
        name: "defaults",
        primary: DragAction::Pan,
        via: Via::Builder,
        secondary: DragAction::BoxZoom,
        modifiers: None,
        egui_alt_zoom: false,
        zoom: [true, true],
        drag: [true, true],
        scroll: [true, true],
        axis_drag: [true, true],
        policy: InputPolicy::default(),
    }
}

const ACTIONS: [(DragAction, &str); 7] = [
    (DragAction::Pan, "Pan"),
    (DragAction::BoxZoom, "Box"),
    (DragAction::ZoomX, "X"),
    (DragAction::ZoomY, "Y"),
    (DragAction::ScaleX, "Sx"),
    (DragAction::ScaleY, "Sy"),
    (DragAction::None, "None"),
];

fn configs() -> Vec<Config> {
    let mut all = vec![base()];
    // Names live as long as the test: leaked once.
    let name = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    for via in [Via::Builder, Via::Code, Via::Toolbox] {
        for (action, _) in ACTIONS {
            // The toolbox has no "None" tool.
            if via == Via::Toolbox && action == DragAction::None {
                continue;
            }
            let how = match via {
                Via::Builder => "builder",
                Via::Code => "set_primary_drag",
                Via::Toolbox => "toolbox",
            };
            all.push(Config {
                name: name(format!("primary {action:?} ({how})")),
                primary: action,
                via,
                ..base()
            });
        }
    }
    for (action, _) in ACTIONS {
        all.push(Config {
            name: name(format!("secondary {action:?}")),
            secondary: action,
            ..base()
        });
    }
    // The scales under every mask, on both buttons.
    for (action, _) in [ACTIONS[4], ACTIONS[5]] {
        for (label, mask) in [
            ("[t,f]", [true, false]),
            ("[f,t]", [false, true]),
            ("[f,f]", [false, false]),
        ] {
            all.push(Config {
                name: name(format!("primary {action:?}, masks {label}")),
                primary: action,
                zoom: mask,
                drag: mask,
                scroll: mask,
                ..base()
            });
            all.push(Config {
                name: name(format!("secondary {action:?}, masks {label}")),
                secondary: action,
                zoom: mask,
                drag: mask,
                scroll: mask,
                ..base()
            });
        }
    }
    for (label, mask) in [("[f,f]", [false, false]), ("[t,f]", [true, false])] {
        all.push(Config {
            name: name(format!("allow_axis_zoom_drag {label}")),
            axis_drag: mask,
            ..base()
        });
        all.push(Config {
            name: name(format!("allow_axis_zoom_drag {label}, primary BoxZoom")),
            axis_drag: mask,
            primary: DragAction::BoxZoom,
            ..base()
        });
    }
    all.push(Config {
        name: "zoom_modifiers(ALT)",
        modifiers: Some(ZoomModifiers::new(egui::Modifiers::ALT)),
        ..base()
    });
    all.push(Config {
        name: "egui InputOptions: Alt zooms",
        egui_alt_zoom: true,
        ..base()
    });
    for (name, mask) in [
        ("masks [t,f]", [true, false]),
        ("masks [f,t]", [false, true]),
        ("masks [f,f]", [false, false]),
    ] {
        all.push(Config {
            name,
            zoom: mask,
            drag: mask,
            scroll: mask,
            ..base()
        });
    }
    let kinds: [(&str, fn(InputPolicy, Propagation) -> InputPolicy); 7] = [
        ("scroll", InputPolicy::scroll),
        ("zoom", InputPolicy::zoom),
        ("primary_drag", InputPolicy::primary_drag),
        ("secondary_drag", InputPolicy::secondary_drag),
        ("click", InputPolicy::click),
        ("double_click", InputPolicy::double_click),
        ("keys", InputPolicy::keys),
    ];
    let names: [[&str; 3]; 7] = [
        [
            "scroll PassThrough",
            "scroll AlwaysConsume",
            "scroll ConsumeWhenUsed",
        ],
        [
            "zoom PassThrough",
            "zoom AlwaysConsume",
            "zoom ConsumeWhenUsed",
        ],
        [
            "primary_drag PassThrough",
            "primary_drag AlwaysConsume",
            "primary_drag ConsumeWhenUsed",
        ],
        [
            "secondary_drag PassThrough",
            "secondary_drag AlwaysConsume",
            "secondary_drag ConsumeWhenUsed",
        ],
        [
            "click PassThrough",
            "click AlwaysConsume",
            "click ConsumeWhenUsed",
        ],
        [
            "double_click PassThrough",
            "double_click AlwaysConsume",
            "double_click ConsumeWhenUsed",
        ],
        [
            "keys PassThrough",
            "keys AlwaysConsume",
            "keys ConsumeWhenUsed",
        ],
    ];
    for (k, (_, set)) in kinds.into_iter().enumerate() {
        for (p, propagation) in [
            Propagation::PassThrough,
            Propagation::AlwaysConsume,
            Propagation::ConsumeWhenUsed,
        ]
        .into_iter()
        .enumerate()
        {
            all.push(Config {
                name: names[k][p],
                policy: set(base().policy, propagation),
                ..base()
            });
        }
    }
    all
}

// ---- expectations, from the README's bindings ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Still,
    Pan,
    ZoomIn,
    ZoomOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Outcome {
    axes: [Change; 2],
    page: bool,
}

fn acts(propagation: Propagation) -> bool {
    propagation != Propagation::PassThrough
}

/// The zoom axes of a wheel with `held`, as the plot's configuration reads
/// them; `None` when the wheel is not a zoom.
fn wheel_zoom(config: &Config, held: egui::Modifiers) -> Option<[bool; 2]> {
    if let Some(m) = config.modifiers {
        if !held.contains(m.zoom) {
            return None;
        }
        let extra = egui::Modifiers {
            alt: held.alt && !m.zoom.alt,
            ctrl: held.ctrl && !m.zoom.ctrl,
            shift: held.shift && !m.zoom.shift,
            mac_cmd: false,
            command: held.command && !m.zoom.command,
        };
        let x = !m.x_only.is_none() && extra.contains(m.x_only);
        let y = !m.y_only.is_none() && extra.contains(m.y_only);
        return Some(match (x, y) {
            (true, false) => [true, false],
            (false, true) => [false, true],
            _ => [true, true],
        });
    }
    // egui's: the zoom modifier, then its horizontal and vertical scroll
    // modifiers pick an axis.
    let (zoom, horizontal, vertical) = egui_modifiers(config);
    if !held.matches_any(zoom) {
        return None;
    }
    let h = held.matches_any(horizontal);
    let v = !vertical.is_none() && held.matches_any(vertical);
    Some(match (h, v) {
        (true, false) => [true, false],
        (false, true) => [false, true],
        _ => [true, true],
    })
}

fn egui_modifiers(config: &Config) -> (egui::Modifiers, egui::Modifiers, egui::Modifiers) {
    if config.egui_alt_zoom {
        (
            egui::Modifiers::ALT,
            egui::Modifiers::SHIFT,
            egui::Modifiers::NONE,
        )
    } else {
        (
            egui::Modifiers::COMMAND,
            egui::Modifiers::SHIFT,
            egui::Modifiers::ALT,
        )
    }
}

/// What a zoom on `axes` does over `region`: the strip beside the plot
/// keeps only its axis.
fn zoomed(config: &Config, axes: [bool; 2], region: Region) -> [Change; 2] {
    let strip = match region {
        Region::Plot => [true, true],
        Region::XLabels => [true, false],
        Region::YLabels => [false, true],
    };
    std::array::from_fn(|d| {
        if axes[d] && strip[d] && config.zoom[d] && acts(config.policy.zoom) {
            Change::ZoomIn
        } else {
            Change::Still
        }
    })
}

/// A box drag with `action`: the axes it zooms in.
fn boxed(action: DragAction) -> Option<[Change; 2]> {
    use Change::{Still, ZoomIn};
    match action {
        DragAction::BoxZoom => Some([ZoomIn, ZoomIn]),
        DragAction::ZoomX => Some([ZoomIn, Still]),
        DragAction::ZoomY => Some([Still, ZoomIn]),
        _ => None,
    }
}

/// A scale drag with `action` (right and down zoom in), masked by
/// `allow_zoom`.
fn scaled(config: &Config, action: DragAction) -> Option<[Change; 2]> {
    let axis = match action {
        DragAction::ScaleX => 0,
        DragAction::ScaleY => 1,
        _ => return None,
    };
    let mut axes = [Change::Still; 2];
    if config.zoom[axis] {
        axes[axis] = Change::ZoomIn;
    }
    Some(axes)
}

/// The axis whose tick labels `region` is.
fn strip_axis(region: Region) -> Option<usize> {
    match region {
        Region::Plot => None,
        Region::XLabels => Some(0),
        Region::YLabels => Some(1),
    }
}

/// A right drag is the secondary action wherever it starts, tick labels
/// included: the axis zoom is the primary button's.
fn expect(config: &Config, input: Input, region: Region) -> Outcome {
    use Change::{Pan, Still, ZoomIn};
    let still = [Still, Still];
    let policy = config.policy;
    if input.is_wheel() {
        let held = input.modifiers();
        // Wheel inputs: a zoom turns up (zoom in), a scroll turns down.
        if let Some(axes) = wheel_zoom(config, held) {
            return Outcome {
                axes: zoomed(config, axes, region),
                page: false,
            };
        }
        // egui's zoom modifier on a plot with its own: not a zoom, and egui
        // does not scroll with it either.
        let (zoom, horizontal, _) = egui_modifiers(config);
        if config.modifiers.is_some() && held.matches_any(zoom) {
            return Outcome {
                axes: still,
                page: false,
            };
        }
        // A scroll: egui's horizontal modifier turns it to x.
        let axis = usize::from(!held.matches_any(horizontal));
        let pans = config.scroll[axis] && acts(policy.scroll);
        let mut axes = still;
        if pans {
            axes[axis] = Pan;
        }
        // A vertical scroll the plot did not take reaches the page; a
        // horizontal one cannot scroll it.
        let page = axis == 1 && !pans && policy.scroll != Propagation::AlwaysConsume;
        return Outcome { axes, page };
    }
    let axes = match input {
        Input::Pinch => zoomed(config, [true, true], region),
        Input::LeftDrag => {
            if !acts(policy.primary_drag) {
                still
            } else if let Some(axis) = strip_axis(region)
                && config.axis_drag[axis]
                && config.zoom[axis]
            {
                // A drag on an axis's tick labels zooms that axis, where it
                // may zoom; elsewhere it is a drag on the plot.
                let mut axes = still;
                axes[axis] = ZoomIn;
                axes
            } else {
                match config.primary {
                    DragAction::Pan => [
                        if config.drag[0] { Pan } else { Still },
                        if config.drag[1] { Pan } else { Still },
                    ],
                    action => boxed(action)
                        .or_else(|| scaled(config, action))
                        .unwrap_or(still),
                }
            }
        }
        Input::RightDrag => {
            if !acts(policy.secondary_drag) {
                still
            } else {
                match config.secondary {
                    DragAction::Pan => [
                        if config.drag[0] { Pan } else { Still },
                        if config.drag[1] { Pan } else { Still },
                    ],
                    action => boxed(action)
                        .or_else(|| scaled(config, action))
                        .unwrap_or(still),
                }
            }
        }
        // Back to the whole data from a zoom made before it.
        Input::DoubleClick if acts(policy.double_click) => [Change::ZoomOut, Change::ZoomOut],
        _ => still,
    };
    Outcome { axes, page: false }
}

/// Whether `input` over `region` is a box drag that zooms x.
fn x_box(config: &Config, input: Input, region: Region) -> bool {
    let action = match input {
        Input::LeftDrag if acts(config.policy.primary_drag) => {
            if strip_axis(region).is_some_and(|axis| config.axis_drag[axis] && config.zoom[axis]) {
                return false;
            }
            config.primary
        }
        Input::RightDrag if acts(config.policy.secondary_drag) => config.secondary,
        _ => return false,
    };
    boxed(action).is_some_and(|axes| axes[0] == Change::ZoomIn)
}

/// A live plot, which starts following: the plot's outcome, with the
/// follow's rules on x (`MonotonicPlot`'s docs), and the follow after it.
///
/// - A zoom in x that is not a box (the wheel, a pinch, a scale drag, a
///   drag on the x tick labels) keeps the right edge on the newest sample
///   and keeps following.
/// - A box over x and a pan back pause the follow; a pan forward (the
///   shifted wheel's scroll) has nothing newer to reach and is dropped.
/// - A y-only action never pauses; a double click resumes.
fn expect_live(config: &Config, input: Input, region: Region) -> (Outcome, Option<bool>) {
    let mut outcome = expect(config, input, region);
    let follow = match outcome.axes[0] {
        Change::Pan if input.is_wheel() => {
            outcome.axes[0] = Change::Still;
            true
        }
        Change::Pan => false,
        Change::ZoomIn => !x_box(config, input, region),
        Change::Still | Change::ZoomOut => true,
    };
    (outcome, Some(follow))
}

/// The polar, radar, 3D and pie widgets under a plain wheel: they zoom
/// with it where the policy and `allow_scroll` let them take both the zoom
/// and the scroll (a plain wheel is a scroll gesture) and hold the page;
/// otherwise the page scrolls unless the policy keeps the scroll.
fn expect_other(config: &Config, widget: Widget) -> Outcome {
    // A pie has no scroll or zoom (`PieChart::input_policy`): the wheel
    // is always the page's.
    if widget == Widget::Pie {
        return Outcome {
            axes: [Change::Still; 2],
            page: true,
        };
    }
    let zooms = acts(config.policy.zoom)
        && acts(config.policy.scroll)
        && config.scroll[1]
        && config.zoom.iter().any(|on| *on);
    Outcome {
        axes: [Change::Still; 2],
        page: !zooms && config.policy.scroll != Propagation::AlwaysConsume,
    }
}

// ---- the plot in a page ----

/// The widget under test: the rectangular ones share the shell's input,
/// the polar, radar, 3D and pie widgets their own drags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Widget {
    Line,
    Live,
    Heatmap,
    Bars,
    Candles,
    Polar,
    Radar,
    Surface,
    Pie,
}

impl Widget {
    /// Plot-like: bounds, tick-label strips and the drag actions.
    fn rectangular(self) -> bool {
        matches!(
            self,
            Self::Line | Self::Live | Self::Heatmap | Self::Bars | Self::Candles
        )
    }
}

struct Page {
    widget: Widget,
    xs: Vec<f64>,
    ys: Vec<f64>,
    config: Config,
    /// One frame of default bindings, to return to the whole data.
    resetting: bool,
    toolbox: bool,
    bounds: Option<PlotBounds>,
    plot_rect: Option<egui::Rect>,
    rect: Option<egui::Rect>,
    id: Option<egui::Id>,
    primary_drag: Option<DragAction>,
    following: Option<bool>,
    /// The interaction reported over the frames of one input, OR-ed.
    seen: Seen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Seen {
    view_changed: bool,
    scroll: [bool; 2],
    zoom: bool,
    primary: bool,
    secondary: bool,
}

macro_rules! configure {
    ($plot:expr, $c:expr, $page:expr) => {{
        let mut plot = $plot
            .primary_drag(if $c.via == Via::Builder {
                $c.primary
            } else {
                DragAction::Pan
            })
            .secondary_drag($c.secondary)
            .allow_zoom($c.zoom)
            .allow_drag($c.drag)
            .allow_scroll($c.scroll)
            .allow_axis_zoom_drag($c.axis_drag)
            .input_policy($c.policy)
            .toolbox($page.toolbox);
        if let Some(modifiers) = $c.modifiers {
            plot = plot.zoom_modifiers(modifiers);
        }
        plot
    }};
}

fn show(ui: &mut egui::Ui, page: &mut Page) {
    let mut area = egui::ScrollArea::vertical();
    // Between cells the page returns to its top, as the plot to its data.
    if page.resetting {
        area = area.vertical_scroll_offset(0.0);
    }
    area.show(ui, |ui| {
        ui.add_space(60.0);
        let c = if page.resetting { base() } else { page.config };
        let (xs, ys) = (page.xs.as_slice(), page.ys.as_slice());
        let response = match page.widget {
            Widget::Line => configure!(Plot::new("matrix").height(260.0), c, page)
                .show(ui, |plot_ui| plot_ui.line(Line::new("signal", xs, ys))),
            Widget::Heatmap => {
                configure!(Plot::new("matrix").height(260.0), c, page).show(ui, |plot_ui| {
                    let columns = (0..20).map(|k| &ys[k * 20..k * 20 + 20]);
                    plot_ui.heatmap(Heatmap::new("field", &xs[..20], &xs[..20], columns));
                })
            }
            Widget::Bars => configure!(Plot::new("matrix").height(260.0), c, page)
                .show(ui, |plot_ui| {
                    plot_ui.bar_chart(BarChart::new("bars", &ys[..40]))
                }),
            Widget::Candles => {
                configure!(Plot::new("matrix").height(260.0), c, page).show(ui, |plot_ui| {
                    plot_ui.candles(Candles::new(
                        "price",
                        &xs[..60],
                        &ys[..60],
                        &ys[1..61],
                        &ys[2..62],
                        &ys[3..63],
                    ));
                })
            }
            Widget::Live => {
                let channels = [&page.ys[..]];
                let source = MonotonicSlices::new(0.0, 0.05, &channels);
                let newest = (page.ys.len() - 1) as f64 * 0.05;
                // A window of the newest quarter: history to pan back into.
                configure!(
                    MonotonicPlot::new("matrix")
                        .height(260.0)
                        .default_x_bounds(newest * 0.75, newest),
                    c,
                    page
                )
                .show(ui, |plot_ui| {
                    plot_ui
                        .group(MonotonicGroup::new("daq", &source).line(MonotonicLine::new("ch0")));
                })
            }
            Widget::Polar => PolarPlot::new("matrix")
                .height(260.0)
                .input_policy(c.policy)
                .show(ui, |plot_ui| plot_ui.line(Line::new("rose", xs, ys))),
            Widget::Radar => RadarChart::new("matrix")
                .height(260.0)
                .categories(["a", "b", "c", "d", "e"])
                .input_policy(c.policy)
                .show(ui, |radar| radar.polygon(RadarPolygon::new("p", &ys[..5]))),
            Widget::Surface => Plot3D::new("matrix")
                .height(260.0)
                .input_policy(c.policy)
                .show(ui, |plot| {
                    plot.surface(Surface::new(
                        "s",
                        &xs[..10],
                        &xs[..10],
                        (0..10).map(|k| &ys[k * 10..k * 10 + 10]),
                    ));
                }),
            Widget::Pie => PieChart::new("matrix")
                .height(260.0)
                .input_policy(c.policy)
                .show(ui, |pie| {
                    pie.slice(Slice::new("a", 2.0));
                    pie.slice(Slice::new("b", 3.0));
                }),
        };
        page.bounds = response.bounds;
        page.plot_rect = response.plot_rect;
        page.rect = Some(response.response.rect);
        page.id = Some(response.id);
        page.primary_drag = Some(response.primary_drag);
        page.following = response.following;
        let done = response.interaction;
        page.seen.view_changed |= done.view_changed;
        page.seen.scroll[0] |= done.consumed.scroll[0];
        page.seen.scroll[1] |= done.consumed.scroll[1];
        page.seen.zoom |= done.consumed.zoom;
        page.seen.primary |= done.consumed.primary_drag;
        page.seen.secondary |= done.consumed.secondary_drag;
        ui.add_space(900.0);
    });
}

fn page(widget: Widget) -> Harness<'static, Page> {
    let render_state = create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    );
    let installed = render_state.clone();
    let xs: Vec<f64> = (0..400).map(|i| f64::from(i) * 0.05).collect();
    let ys = xs.iter().map(|x| (x * 0.9).sin()).collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(560.0, 460.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_render_every_step(false)
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, page: &mut Page| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("figgy context");
                }
                show(ui, page);
            },
            Page {
                widget,
                xs,
                ys,
                config: base(),
                resetting: false,
                toolbox: true,
                bounds: None,
                plot_rect: None,
                rect: None,
                id: None,
                primary_drag: None,
                following: None,
                seen: Seen::default(),
            },
        );
    harness.run_steps(4);
    harness
}

fn button(pos: egui::Pos2, which: egui::PointerButton, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: which,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn double_click(harness: &mut Harness<'_, Page>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.step();
    for _ in 0..2 {
        harness.event(button(at, egui::PointerButton::Primary, true));
        harness.step();
        harness.event(button(at, egui::PointerButton::Primary, false));
        harness.step();
    }
}

fn drag(
    harness: &mut Harness<'_, Page>,
    which: egui::PointerButton,
    from: egui::Pos2,
    to: egui::Pos2,
) {
    harness.hover_at(from);
    harness.step();
    harness.event(button(from, which, true));
    harness.step();
    for k in 1..=5 {
        let t = k as f32 / 5.0;
        harness.event(egui::Event::PointerMoved(from + (to - from) * t));
        harness.step();
    }
    harness.event(button(to, which, false));
    harness.run_steps(2);
}

fn at(page: &Page, region: Region) -> egui::Pos2 {
    let Some(plot) = page.plot_rect else {
        return page.rect.expect("rect").center();
    };
    match region {
        Region::Plot => plot.center(),
        Region::XLabels => egui::pos2(plot.center().x, plot.bottom() + 10.0),
        Region::YLabels => egui::pos2(plot.left() - 12.0, plot.center().y),
    }
}

fn apply(harness: &mut Harness<'_, Page>, input: Input, region: Region) {
    let from = at(harness.state(), region);
    match input {
        input if input.is_wheel() => {
            let modifiers = input.modifiers();
            // A zoom wheel turns up (in); a scroll turns down.
            let zoom = wheel_zoom(&harness.state().config, modifiers).is_some()
                || (harness.state().config.modifiers.is_some()
                    && modifiers.matches_any(egui_modifiers(&harness.state().config).0));
            let delta = if zoom { 60.0 } else { -60.0 };
            harness.hover_at(from);
            harness.step();
            harness.event(egui::Event::ModifiersChanged(modifiers));
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers,
            });
            harness.run_steps(12);
            harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
            harness.run_steps(20);
        }
        Input::Pinch => {
            harness.hover_at(from);
            harness.step();
            harness.event(egui::Event::Zoom(1.5));
            harness.run_steps(3);
        }
        Input::LeftDrag => drag(
            harness,
            egui::PointerButton::Primary,
            from,
            from + egui::vec2(60.0, 40.0),
        ),
        Input::RightDrag => drag(
            harness,
            egui::PointerButton::Secondary,
            from,
            from + egui::vec2(60.0, 40.0),
        ),
        Input::MiddleDrag => drag(
            harness,
            egui::PointerButton::Middle,
            from,
            from + egui::vec2(60.0, 40.0),
        ),
        Input::Click => {
            harness.hover_at(from);
            harness.step();
            harness.event(button(from, egui::PointerButton::Primary, true));
            harness.step();
            harness.event(button(from, egui::PointerButton::Primary, false));
            harness.run_steps(3);
        }
        Input::DoubleClick => {
            double_click(harness, from);
            harness.run_steps(3);
        }
        _ => {}
    }
}

/// Back to the whole data with the default bindings, then the
/// configuration under test from the next frame.
fn reset(harness: &mut Harness<'_, Page>, config: &Config) {
    harness.state_mut().resetting = true;
    // A pause first, so the double click does not pair with a click before.
    harness.run_steps(30);
    let center = harness.state().plot_rect.expect("plot rect").center();
    double_click(harness, center);
    harness.run_steps(30);
    harness.state_mut().resetting = false;
    harness.state_mut().config = *config;
    let ctx = harness.ctx.clone();
    ctx.options_mut(|options| {
        let input = &mut options.input_options;
        let (zoom, horizontal, vertical) = egui_modifiers(config);
        input.zoom_modifier = zoom;
        input.horizontal_scroll_modifier = horizontal;
        input.vertical_scroll_modifier = vertical;
    });
    harness.step();
}

/// Sets the run-time primary drag the configuration names, and checks the
/// plot reports it from the next frame.
fn choose_tool(harness: &mut Harness<'_, Page>, config: &Config) -> Result<(), String> {
    let id = harness.state().id.expect("id");
    match config.via {
        Via::Builder => {
            Plot::reset_primary_drag(&harness.ctx.clone(), id);
            harness.step();
        }
        Via::Code => {
            Plot::set_primary_drag(&harness.ctx.clone(), id, config.primary);
            harness.step();
        }
        Via::Toolbox => {
            let label = ACTIONS
                .iter()
                .find(|(action, _)| *action == config.primary)
                .map_or("Pan", |(_, label)| *label);
            toolbox_click(harness, label);
        }
    }
    harness.step();
    let reported = harness.state().primary_drag;
    if reported != Some(config.primary) {
        return Err(format!(
            "the plot reports {reported:?}, not {:?}",
            config.primary
        ));
    }
    Ok(())
}

/// Clicks the toolbox button `label`, found by its accessible name.
fn toolbox_click(harness: &mut Harness<'_, Page>, label: &str) {
    use egui_kittest::kittest::Queryable as _;
    harness.get_by_label(label).click();
    harness.run_steps(2);
}

fn classify(before: PlotBounds, after: PlotBounds) -> [Change; 2] {
    std::array::from_fn(|d| {
        let (s0, s1) = (before.max[d] - before.min[d], after.max[d] - after.min[d]);
        let moved = (after.min[d] - before.min[d]).abs() > 1e-9 * s0.abs().max(1.0);
        if (s1 - s0).abs() <= 1e-6 * s0.abs() {
            if moved { Change::Pan } else { Change::Still }
        } else if s1 < s0 {
            Change::ZoomIn
        } else {
            Change::ZoomOut
        }
    })
}

struct Cell {
    config: &'static str,
    input: Input,
    region: Region,
    expected: Outcome,
    got: Outcome,
    seen: Seen,
    problem: Option<String>,
}

/// Runs `inputs` over `regions` under `configs` on `widget`, checking each
/// cell against the oracle; writes the matrix to `FIGGY_MATRIX_OUT/<widget>.md`.
fn run(widget: Widget, configs: &[Config], inputs: &[Input], regions: &[Region]) {
    let mut harness = page(widget);
    let whole = harness.state().bounds.unwrap_or(PlotBounds {
        min: [0.0; 2],
        max: [1.0; 2],
    });
    let mut cells = Vec::new();
    for &config in configs {
        harness.state_mut().toolbox = widget.rectangular();
        for &region in regions {
            for &input in inputs {
                reset(&mut harness, &config);
                let tool = if widget.rectangular() {
                    choose_tool(&mut harness, &config).err()
                } else {
                    None
                };
                // A double click returns from a zoom: zoom in first with
                // the defaults.
                if input == Input::DoubleClick {
                    harness.state_mut().resetting = true;
                    let center = harness.state().plot_rect.expect("plot rect").center();
                    harness.hover_at(center);
                    harness.step();
                    harness.event(egui::Event::Zoom(2.0));
                    harness.run_steps(30);
                    harness.state_mut().resetting = false;
                    harness.step();
                }
                let before = harness.state().bounds.unwrap_or(whole);
                // Every cell starts from the whole data (a double click's
                // cell from a zoom into it).
                let start = if input == Input::DoubleClick {
                    None
                } else {
                    Some(before)
                };
                let reset_failed = widget.rectangular() && start.is_some_and(|b| b != whole);
                let top = harness.state().rect.expect("rect").top();
                harness.state_mut().seen = Seen::default();
                apply(&mut harness, input, region);
                let state = harness.state();
                let after = state.bounds.unwrap_or(whole);
                let mut got = Outcome {
                    axes: classify(before, after),
                    page: (state.rect.expect("rect").top() - top).abs() > 1.0,
                };
                let following = state.following;
                let (expected, follow) = match widget {
                    Widget::Live => expect_live(&config, input, region),
                    widget if widget.rectangular() => (expect(&config, input, region), None),
                    widget => {
                        // Their own drags and zoom: only what reaches the
                        // page is the shell's.
                        got.axes = [Change::Still; 2];
                        (expect_other(&config, widget), None)
                    }
                };
                let seen = state.seen;
                let mut problem = tool;
                if reset_failed {
                    problem = Some(format!("started from {before:?}, not the whole data"));
                }
                if got != expected {
                    problem
                        .get_or_insert_with(String::new)
                        .push_str("outcome differs");
                }
                // A live plot: the follow as the README states, and an x zoom
                // while following keeps the right edge.
                if let Some(follow) = follow {
                    if following != Some(follow) {
                        problem
                            .get_or_insert_with(String::new)
                            .push_str(&format!(" following {following:?}"));
                    }
                    if follow
                        && got.axes[0] == Change::ZoomIn
                        && (after.max[0] - before.max[0]).abs()
                            > 1e-6 * (before.max[0] - before.min[0])
                    {
                        problem
                            .get_or_insert_with(String::new)
                            .push_str(" the right edge moved");
                    }
                }
                // The report: a moved view is reported, a still one not; a
                // wheel the plot panned with is reported taken.
                let moved = got.axes != [Change::Still; 2];
                if widget.rectangular() && seen.view_changed != moved {
                    problem
                        .get_or_insert_with(String::new)
                        .push_str(&format!(" view_changed {}", seen.view_changed));
                }
                if input.is_wheel() && !got.page {
                    let panned: [bool; 2] = std::array::from_fn(|d| got.axes[d] == Change::Pan);
                    for d in 0..2 {
                        if panned[d] && !seen.scroll[d] {
                            problem
                                .get_or_insert_with(String::new)
                                .push_str(" a used scroll not reported");
                        }
                    }
                }
                // A zoom that moved the view is reported as a zoom; a wheel
                // the policy always takes is reported taken.
                let zoomed = got.axes.contains(&Change::ZoomIn)
                    && (input.is_wheel() || input == Input::Pinch);
                if zoomed && !seen.zoom {
                    problem
                        .get_or_insert_with(String::new)
                        .push_str(" a zoom not reported");
                }
                // (A pie has no scroll to take: `PieChart::input_policy`.)
                if input.is_wheel()
                    && !zoomed
                    && widget != Widget::Pie
                    && config.policy.scroll == Propagation::AlwaysConsume
                    && !(seen.scroll[0] || seen.scroll[1])
                {
                    problem
                        .get_or_insert_with(String::new)
                        .push_str(" AlwaysConsume did not take the wheel");
                }
                // A sample of captures: each configuration's left drag on the
                // plot, the toolbox showing the tool in effect.
                if let Ok(dir) = std::env::var("FIGGY_MATRIX_SHOTS")
                    && widget == Widget::Line
                    && input == Input::LeftDrag
                    && region == Region::Plot
                {
                    let image = harness.render().expect("render");
                    let name: String = config
                        .name
                        .chars()
                        .map(|c| if c.is_alphanumeric() { c } else { '_' })
                        .collect();
                    image.save(format!("{dir}/{name}.png")).expect("save");
                }
                cells.push(Cell {
                    config: config.name,
                    input,
                    region,
                    expected,
                    got,
                    seen,
                    problem,
                });
            }
        }
    }
    let failing: Vec<&Cell> = cells.iter().filter(|cell| cell.problem.is_some()).collect();
    if let Ok(dir) = std::env::var("FIGGY_MATRIX_OUT") {
        let path = format!("{dir}/{widget:?}.md");
        use std::fmt::Write as _;
        let mut table = String::from(
            "| Configuration | Input | Region | Expected | Got | Page | Reported | Pass |\n|---|---|---|---|---|---|---|---|\n",
        );
        for cell in &cells {
            let _ = writeln!(
                table,
                "| {} | {:?} | {:?} | {:?} {} | {:?} {} | {} | changed {} scroll {:?} zoom {} | {} |",
                cell.config,
                cell.input,
                cell.region,
                cell.expected.axes,
                if cell.expected.page { "page" } else { "" },
                cell.got.axes,
                if cell.got.page { "page" } else { "" },
                cell.got.page,
                cell.seen.view_changed,
                cell.seen.scroll,
                cell.seen.zoom,
                cell.problem.as_deref().unwrap_or("pass"),
            );
        }
        std::fs::write(path, table).expect("write the matrix");
    }
    assert!(
        failing.is_empty(),
        "{widget:?}: {} of {} cells fail:\n{}",
        failing.len(),
        cells.len(),
        failing
            .iter()
            .take(60)
            .map(|cell| format!(
                "{} / {:?} / {:?}: expected {:?}, got {:?}, seen {:?}: {}",
                cell.config,
                cell.input,
                cell.region,
                cell.expected,
                cell.got,
                cell.seen,
                cell.problem.as_deref().unwrap_or("")
            ))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The widgets' cells: the full matrix on `Plot` and `MonotonicPlot`; the
/// wheel, drag and propagation rows on the other rectangular widgets; the
/// wheel's propagation rows on the polar, radar, 3D and pie widgets.
#[test]
fn every_input_does_what_the_readme_says_on_a_plot() {
    run(Widget::Line, &configs(), &INPUTS, &REGIONS);
}

#[test]
fn every_input_does_what_the_readme_says_on_a_live_plot() {
    run(Widget::Live, &configs(), &INPUTS, &REGIONS);
}

/// The defaults, the masks and every propagation.
fn shared_configs() -> Vec<Config> {
    configs()
        .into_iter()
        .filter(|config| {
            config.name == "defaults"
                || config.name.starts_with("masks")
                || config.name.contains("PassThrough")
                || config.name.contains("AlwaysConsume")
                || config.name.contains("ConsumeWhenUsed")
        })
        .collect()
}

const SHARED_INPUTS: [Input; 5] = [
    Input::Wheel,
    Input::ShiftWheel,
    Input::CtrlWheel,
    Input::LeftDrag,
    Input::RightDrag,
];

#[test]
fn the_wheel_drag_and_propagation_rows_hold_on_every_rectangular_widget() {
    for widget in [Widget::Heatmap, Widget::Bars, Widget::Candles] {
        run(widget, &shared_configs(), &SHARED_INPUTS, &REGIONS);
    }
}

#[test]
fn the_propagation_rows_hold_on_the_polar_radar_3d_and_pie_widgets() {
    let configs: Vec<Config> = shared_configs()
        .into_iter()
        .filter(|config| !config.name.starts_with("masks"))
        .collect();
    for widget in [Widget::Polar, Widget::Radar, Widget::Surface, Widget::Pie] {
        run(widget, &configs, &[Input::Wheel], &[Region::Plot]);
    }
}

/// On a live plot, a `ScaleX` drag keeps the right edge on the newest
/// sample and the plot following; a `ScaleY` drag scales y and never
/// pauses the follow. Both, from the builder and from the primary drag set
/// at run time, keep following through the appends after them.
#[test]
fn a_live_plot_keeps_following_through_a_scale_drag() {
    use egui_figure::{MonotonicGroup, MonotonicLine, MonotonicPlot, MonotonicSlices};
    struct Live {
        window: Vec<f32>,
        fresh: Vec<f32>,
        start: f64,
        revision: u64,
        action: DragAction,
        bounds: Option<PlotBounds>,
        plot_rect: Option<egui::Rect>,
        following: Option<bool>,
    }
    let render_state = create_render_state(
        default_wgpu_setup(),
        egui_wgpu::RendererOptions::PREDICTABLE,
    );
    let installed = render_state.clone();
    let wave = |n: usize, phase: usize| -> Vec<f32> {
        (0..n).map(|i| ((i + phase) as f32 * 0.02).sin()).collect()
    };
    let mut harness = Harness::builder()
        .with_size(egui::vec2(480.0, 320.0))
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, live: &mut Live| {
                if FiggyContext::get(ui.ctx()).is_none() {
                    FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                        .expect("figgy context");
                }
                let channels = [live.window.as_slice()];
                let source = MonotonicSlices::new(live.start, 1e-3, &channels);
                let new = [live.fresh.as_slice()];
                let appended = MonotonicSlices::new(0.0, 1e-3, &new);
                let response = MonotonicPlot::new("live scale")
                    .primary_drag(live.action)
                    .show(ui, |plot_ui| {
                        plot_ui.group(
                            MonotonicGroup::new("daq", &source)
                                .revision(live.revision)
                                .appended(&appended)
                                .line(MonotonicLine::new("ch0")),
                        );
                    });
                live.bounds = response.bounds;
                live.plot_rect = response.plot_rect;
                live.following = response.following;
            },
            Live {
                window: wave(4000, 0),
                fresh: Vec::new(),
                start: 0.0,
                revision: 0,
                action: DragAction::Pan,
                bounds: None,
                plot_rect: None,
                following: None,
            },
        );
    harness.run_steps(4);
    let arrive = |harness: &mut Harness<'_, Live>| {
        let live = harness.state_mut();
        let phase = (live.start * 1000.0).round() as usize + live.window.len();
        let fresh = wave(40, phase);
        live.window.drain(..40);
        live.window.extend_from_slice(&fresh);
        live.fresh = fresh;
        live.start += 0.04;
        live.revision += 1;
        harness.step();
    };
    let newest = |live: &Live| live.start + (live.window.len() - 1) as f64 * 1e-3;
    for action in [DragAction::ScaleX, DragAction::ScaleY] {
        harness.state_mut().action = action;
        harness.run_steps(30);
        let plot = harness.state().plot_rect.expect("plot rect");
        let before = harness.state().bounds.expect("bounds");
        let (from, to) = match action {
            DragAction::ScaleX => (plot.center(), plot.center() + egui::vec2(60.0, 0.0)),
            _ => (plot.center(), plot.center() + egui::vec2(0.0, 40.0)),
        };
        harness.hover_at(from);
        harness.step();
        harness.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
        for k in 1..=5 {
            harness.event(egui::Event::PointerMoved(
                from + (to - from) * (k as f32 / 5.0),
            ));
            harness.step();
        }
        harness.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(2);
        let after = harness.state().bounds.expect("bounds");
        assert_eq!(
            harness.state().following,
            Some(true),
            "{action:?}: still live"
        );
        match action {
            DragAction::ScaleX => {
                assert!(
                    after.max[0] - after.min[0] < before.max[0] - before.min[0],
                    "ScaleX zooms x in: {before:?} -> {after:?}"
                );
                assert!(
                    (after.max[0] - newest(harness.state())).abs() < 2e-3,
                    "the right edge stays on the newest sample"
                );
                let (b, a) = (before.y(), after.y());
                assert!(
                    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9,
                    "y stays: {b:?} -> {a:?}"
                );
            }
            _ => {
                assert!(after.max[1] - after.min[1] < before.max[1] - before.min[1]);
                let (b, a) = (before.x(), after.x());
                assert!(
                    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9,
                    "x stays: {b:?} -> {a:?}"
                );
            }
        }
        for _ in 0..5 {
            arrive(&mut harness);
        }
        let slid = harness.state().bounds.expect("bounds");
        assert!(
            slid.max[0] > after.max[0] + 0.1,
            "{action:?}: it keeps sliding"
        );
        assert_eq!(harness.state().following, Some(true));
        // Back to the whole window for the next action.
        let at = plot.center();
        harness.hover_at(at);
        harness.run_steps(30);
        for _ in 0..2 {
            for pressed in [true, false] {
                harness.event(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                harness.step();
            }
        }
        harness.run_steps(4);
    }
}

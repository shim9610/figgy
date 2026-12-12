//! Input as an app configures it, explained on screen.
//!
//! - The toolbar chooses what a left drag does (`Plot::set_primary_drag`);
//!   the highlighted button is what the plot reports
//!   (`PlotResponse::primary_drag`), from the first frame.
//! - The help panel lists every binding of the plot as it is configured
//!   right now, so it changes with the toolbar and the checkboxes.
//! - The status line says, every frame, the last input the plot took or
//!   left to the page (`PlotResponse::interaction`).
//! - The plot sits in a scrolling page with text above and below it, so
//!   the wheel's two meanings (pan the plot, scroll the page) can be tried.
//!
//! Run with:
//! `cargo run -p egui_figure --example custom_input`
//!
//! `-- --capture <dir>` renders the window headlessly and writes
//! `egui-custom-input.png` to `<dir>`. `-- --drive <dir>` drives the window
//! headlessly through every binding, writing a capture after each step and
//! `drive.txt`, what each step did.

use egui_figure::{
    DragAction, FiggyContext, FiggyOptions, Line, Plot, PlotBounds, Propagation, ZoomModifiers,
};

const PLOT: &str = "custom input";

struct App {
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// The left drag action the plot reported last frame (the builder's,
    /// `Pan`, before the first).
    tool: DragAction,
    /// Whether the wheel over the plot scrolls the page.
    page_scrolls: bool,
    /// Alt + wheel zooms instead of egui's Ctrl + wheel.
    alt_zoom: bool,
    /// The last input the plot took or passed on, and the frame it was in.
    last: String,
    last_frame: u64,
    frame: u64,
    /// What the plot showed last frame, for the drive log.
    bounds: Option<PlotBounds>,
    plot_rect: Option<egui::Rect>,
    status: String,
}

impl App {
    fn new() -> Self {
        let xs: Vec<f64> = (0..2000).map(|i| f64::from(i) * 0.01).collect();
        let ys = xs
            .iter()
            .map(|x| (x * 1.3).sin() * (x * 0.11).cos())
            .collect();
        Self {
            xs,
            ys,
            tool: DragAction::Pan,
            page_scrolls: false,
            alt_zoom: false,
            last: "nothing yet: move the pointer over the plot".to_owned(),
            last_frame: 0,
            frame: 0,
            bounds: None,
            plot_rect: None,
            status: String::new(),
        }
    }

    /// The plot's bindings as configured now: input, then what it does.
    fn bindings(&self) -> Vec<(&'static str, String)> {
        let left = match self.tool {
            DragAction::Pan => "pans the plot",
            DragAction::BoxZoom => "zooms to the box you drag",
            DragAction::ZoomX => "zooms x to the span you drag",
            DragAction::ZoomY => "zooms y to the span you drag",
            DragAction::ScaleX => "scales x while you drag (right zooms in)",
            DragAction::ScaleY => "scales y while you drag (down zooms in)",
            _ => "does nothing",
        };
        let wheel = if self.page_scrolls {
            "scrolls the page (the plot passes it on)"
        } else {
            "pans the plot vertically (the page stays)"
        };
        let (zoom, zoom_x, zoom_y, ctrl) = if self.alt_zoom {
            (
                "Alt + wheel",
                "Alt + Shift + wheel",
                "Alt + Ctrl + wheel",
                "Ctrl + wheel: not a zoom here",
            )
        } else {
            (
                "Ctrl + wheel",
                "Ctrl + Shift + wheel",
                "Ctrl + Alt + wheel",
                "",
            )
        };
        let mut rows = vec![
            ("Left drag", left.to_owned()),
            ("Right drag", "zooms to the box you drag".to_owned()),
            ("Wheel", wheel.to_owned()),
            (
                "Shift + wheel",
                if self.page_scrolls {
                    "passes to the page".to_owned()
                } else {
                    "pans the plot horizontally".to_owned()
                },
            ),
            (zoom, "zooms around the pointer".to_owned()),
            (zoom_x, "zooms x only".to_owned()),
            (zoom_y, "zooms y only".to_owned()),
            (
                "Zoom over a tick-label axis",
                "zooms that axis only".to_owned(),
            ),
            ("Drag on a tick-label axis", "zooms that axis".to_owned()),
            ("Pinch", "zooms around the fingers".to_owned()),
            ("Double click", "back to the whole data".to_owned()),
            ("Click", "selects the point under the pointer".to_owned()),
            (
                "Arrow keys, Escape",
                "step the selection, clear it".to_owned(),
            ),
        ];
        if !ctrl.is_empty() {
            rows.push(("Ctrl + wheel", ctrl.to_owned()));
        }
        rows
    }

    /// What the plot did with this frame's input, in words; `None` when
    /// it had no input.
    fn describe(
        response: &egui_figure::PlotResponse<()>,
        wheel: egui::Vec2,
        zoom: f32,
        page_scrolls: bool,
        alt_zoom: bool,
    ) -> Option<String> {
        let done = response.interaction;
        let took = done.consumed;
        let r = &response.response;
        let primary = egui::PointerButton::Primary;
        let secondary = egui::PointerButton::Secondary;
        if done.tool_changed {
            return Some(format!(
                "toolbar: left drag now {:?}",
                response.primary_drag
            ));
        }
        if r.double_clicked() {
            return Some("double click: back to the whole data".to_owned());
        }
        if r.dragged_by(primary) || r.drag_stopped_by(primary) {
            let what = match response.primary_drag {
                egui_figure::DragAction::Pan => "pans",
                egui_figure::DragAction::BoxZoom => "zooms to the box",
                egui_figure::DragAction::ZoomX => "zooms x to the span",
                egui_figure::DragAction::ZoomY => "zooms y to the span",
                egui_figure::DragAction::ScaleX => "scales x",
                egui_figure::DragAction::ScaleY => "scales y",
                _ => "does nothing",
            };
            let state = if r.drag_stopped_by(primary) {
                "released"
            } else {
                "dragging"
            };
            return Some(format!(
                "left drag ({state}): {what}; on a tick-label axis it zooms that axis"
            ));
        }
        if r.dragged_by(secondary) || r.drag_stopped_by(secondary) {
            let state = if r.drag_stopped_by(secondary) {
                "released: zoomed to the box"
            } else {
                "dragging a zoom box"
            };
            return Some(format!("right drag ({state})"));
        }
        if took.zoom {
            return Some("zoom: the plot zoomed around the pointer".to_owned());
        }
        if took.scroll[0] || took.scroll[1] {
            return Some("wheel: the plot panned and kept the wheel from the page".to_owned());
        }
        if done.picked {
            return Some(match &response.selected_data {
                Some(index) => format!("click: selected {index:?}"),
                None => "click: selection cleared".to_owned(),
            });
        }
        if r.clicked() {
            return Some("click: nothing under the pointer".to_owned());
        }
        if took.keys {
            return Some("key: stepped the selection".to_owned());
        }
        if r.hovered() && wheel != egui::Vec2::ZERO {
            return Some(if page_scrolls {
                "wheel: passed to the page (the plot leaves it)".to_owned()
            } else {
                "wheel: the plot could not use it; passed to the page".to_owned()
            });
        }
        if r.hovered() && zoom != 1.0 {
            // egui's Ctrl + wheel zoom that the plot did not take: with the
            // Alt binding it is not this plot's; otherwise a limit stopped it.
            return Some(if alt_zoom {
                "Ctrl + wheel: not this plot's zoom (Alt + wheel zooms here)".to_owned()
            } else {
                "Ctrl + wheel: the plot could not zoom further (a limit stopped it)".to_owned()
            });
        }
        None
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        self.frame += 1;
        let plot_id = egui::Id::unique(PLOT);
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Left drag:");
                for (label, action, tip) in [
                    ("Pan", DragAction::Pan, "A left drag pans the plot."),
                    (
                        "Box zoom",
                        DragAction::BoxZoom,
                        "A left drag draws a box; the plot zooms to it.",
                    ),
                    (
                        "Zoom X",
                        DragAction::ZoomX,
                        "A left drag marks an x span; the plot zooms x to it.",
                    ),
                    (
                        "Zoom Y",
                        DragAction::ZoomY,
                        "A left drag marks a y span; the plot zooms y to it.",
                    ),
                    (
                        "Scale X",
                        DragAction::ScaleX,
                        "A left drag scales x while it moves: right zooms in, left out.",
                    ),
                    (
                        "Scale Y",
                        DragAction::ScaleY,
                        "A left drag scales y while it moves: down zooms in, up out.",
                    ),
                    ("Nothing", DragAction::None, "A left drag does nothing."),
                ] {
                    let button = ui.selectable_label(self.tool == action, label);
                    if button.on_hover_text(tip).clicked() {
                        Plot::set_primary_drag(ui.ctx(), plot_id, action);
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.page_scrolls, "Wheel scrolls the page")
                    .on_hover_text("On: the plot leaves the wheel to the page (PassThrough).");
                ui.checkbox(&mut self.alt_zoom, "Alt + wheel zooms")
                    .on_hover_text("On: this plot zooms with Alt instead of egui's Ctrl.");
            });
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            // Wrapped, so a long status is never cut at the window's edge.
            ui.add(
                egui::Label::new(format!(
                    "Last input, {} frames ago: {}",
                    self.frame - self.last_frame,
                    self.last
                ))
                .wrap(),
            );
            if !self.status.is_empty() {
                ui.add(egui::Label::new(&self.status).wrap());
            }
        });
        egui::Panel::right("help").show(ui, |ui| {
            ui.heading("Bindings");
            ui.label("As this plot is configured now:");
            egui::Grid::new("bindings")
                .striped(true)
                .num_columns(2)
                .show(ui, |ui| {
                    for (input, action) in self.bindings() {
                        ui.strong(input);
                        ui.label(action);
                        ui.end_row();
                    }
                });
        });
        // This frame's raw wheel and zoom, before the plot takes any.
        let (wheel, zoom) = ui.input(|input| (input.smooth_scroll_delta, input.zoom_delta()));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.label(
                    "This page scrolls. Above and below the plot is page content; \
                     whether the wheel over the plot pans it or scrolls the page \
                     is the plot's choice (see the checkbox).",
                );
                ui.add_space(12.0);
                let mut plot = Plot::new(PLOT)
                    .id(plot_id)
                    .height(320.0)
                    .x_axis_label("t")
                    .scroll_propagation(if self.page_scrolls {
                        Propagation::PassThrough
                    } else {
                        Propagation::ConsumeWhenUsed
                    });
                if self.alt_zoom {
                    plot = plot.zoom_modifiers(ZoomModifiers::new(egui::Modifiers::ALT));
                }
                let response = plot.show(ui, |plot_ui| {
                    plot_ui.line(Line::new("signal", self.xs.as_slice(), self.ys.as_slice()));
                });
                self.tool = response.primary_drag;
                self.bounds = response.bounds;
                self.plot_rect = response.plot_rect;
                if let Some(text) =
                    Self::describe(&response, wheel, zoom, self.page_scrolls, self.alt_zoom)
                {
                    self.last = text;
                    self.last_frame = self.frame;
                }
                ui.add_space(16.0);
                for k in 1..=40 {
                    ui.label(format!("Page content below the plot, line {k}."));
                }
            });
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        App::ui(self, ui);
    }
}

type Harness = egui_kittest::Harness<'static, App>;

fn harness() -> Harness {
    use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
    let render_state =
        create_render_state(default_wgpu_setup(), egui_wgpu::RendererOptions::default());
    let installed = render_state.clone();
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1100.0, 640.0))
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, app: &mut App| {
                if FiggyContext::get(ui.ctx()).is_none()
                    && let Err(error) =
                        FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                {
                    app.status = error.to_string();
                }
                app.ui(ui);
            },
            App::new(),
        );
    harness.run_steps(4);
    harness
}

/// Renders the window headlessly and writes the image to `dir`.
fn capture(dir: &std::path::Path) -> Result<(), String> {
    let mut harness = harness();
    let image = harness.render()?;
    let path = dir.join("egui-custom-input.png");
    image.save(&path).map_err(|error| error.to_string())?;
    println!("wrote {}", path.display());
    Ok(())
}

/// One step of the drive: the inputs a person would give.
enum Input {
    Wheel(egui::Vec2, egui::Modifiers),
    Pinch(f32),
    Drag(egui::PointerButton, egui::Vec2, egui::Vec2),
    /// A drag starting `below` px under the plot area (on the x tick
    /// labels).
    AxisDrag(f32, egui::Vec2),
    DoubleClick,
    Click,
    Key(egui::Key),
    Toolbar(&'static str),
}

fn button(pos: egui::Pos2, which: egui::PointerButton, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: which,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn apply(harness: &mut Harness, input: &Input) {
    let plot = harness.state().plot_rect.unwrap_or(egui::Rect::ZERO);
    let center = plot.center();
    match input {
        Input::Wheel(delta, modifiers) => {
            harness.hover_at(center);
            harness.step();
            harness.event(egui::Event::ModifiersChanged(*modifiers));
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: *delta,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: *modifiers,
            });
            harness.run_steps(10);
            harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
            harness.step();
        }
        Input::Pinch(factor) => {
            harness.hover_at(center);
            harness.step();
            harness.event(egui::Event::Zoom(*factor));
            harness.run_steps(2);
        }
        Input::Drag(which, from, to) => {
            let (from, to) = (center + *from, center + *to);
            harness.hover_at(from);
            harness.step();
            harness.event(button(from, *which, true));
            harness.step();
            for k in 1..=6 {
                let t = k as f32 / 6.0;
                harness.event(egui::Event::PointerMoved(from + (to - from) * t));
                harness.step();
            }
            harness.event(button(to, *which, false));
            harness.run_steps(2);
        }
        Input::AxisDrag(below, delta) => {
            let from = egui::pos2(center.x, plot.bottom() + below);
            let to = from + *delta;
            let primary = egui::PointerButton::Primary;
            harness.hover_at(from);
            harness.step();
            harness.event(button(from, primary, true));
            harness.step();
            for k in 1..=6 {
                let t = k as f32 / 6.0;
                harness.event(egui::Event::PointerMoved(from + (to - from) * t));
                harness.step();
            }
            harness.event(button(to, primary, false));
            harness.run_steps(2);
        }
        Input::DoubleClick => {
            harness.hover_at(center);
            harness.step();
            for _ in 0..2 {
                harness.event(button(center, egui::PointerButton::Primary, true));
                harness.step();
                harness.event(button(center, egui::PointerButton::Primary, false));
                harness.step();
            }
            harness.run_steps(2);
        }
        Input::Click => {
            // On the line, a quarter of the way in.
            let state = harness.state();
            let at = match state.bounds {
                Some(b) => {
                    let x = b.min[0] + 0.25 * (b.max[0] - b.min[0]);
                    let i = ((x / 0.01).round() as usize).min(state.ys.len() - 1);
                    let y = state.ys[i];
                    egui::pos2(
                        plot.left() + 0.25 * plot.width(),
                        plot.bottom()
                            - ((y - b.min[1]) / (b.max[1] - b.min[1])) as f32 * plot.height(),
                    )
                }
                None => center,
            };
            harness.hover_at(at);
            harness.step();
            harness.event(button(at, egui::PointerButton::Primary, true));
            harness.step();
            harness.event(button(at, egui::PointerButton::Primary, false));
            harness.run_steps(3);
        }
        Input::Key(key) => {
            harness.key_press(*key);
            harness.run_steps(2);
        }
        Input::Toolbar(label) => {
            use egui_kittest::kittest::Queryable as _;
            harness.get_by_label(label).click();
            harness.run_steps(3);
        }
    }
}

/// Drives the window through every binding, writing a capture after each
/// step and `drive.txt`.
fn drive(dir: &std::path::Path) -> Result<(), String> {
    use std::fmt::Write as _;
    let none = egui::Modifiers::NONE;
    let shift = egui::Modifiers::SHIFT;
    let ctrl = egui::Modifiers::CTRL;
    let alt = egui::Modifiers::ALT;
    let primary = egui::PointerButton::Primary;
    let secondary = egui::PointerButton::Secondary;
    let steps: Vec<(&str, Input)> = vec![
        ("wheel down", Input::Wheel(egui::vec2(0.0, -60.0), none)),
        ("Shift + wheel", Input::Wheel(egui::vec2(0.0, -60.0), shift)),
        ("Ctrl + wheel up", Input::Wheel(egui::vec2(0.0, 60.0), ctrl)),
        (
            "Ctrl + Shift + wheel",
            Input::Wheel(egui::vec2(0.0, 60.0), ctrl | shift),
        ),
        (
            "Ctrl + Alt + wheel",
            Input::Wheel(egui::vec2(0.0, 60.0), ctrl | alt),
        ),
        ("pinch out", Input::Pinch(1.5)),
        ("double click", Input::DoubleClick),
        (
            "left drag",
            Input::Drag(primary, egui::vec2(-80.0, -40.0), egui::vec2(60.0, 30.0)),
        ),
        (
            "right drag",
            Input::Drag(secondary, egui::vec2(-80.0, -40.0), egui::vec2(60.0, 30.0)),
        ),
        ("double click", Input::DoubleClick),
        (
            "drag on the x tick labels",
            Input::AxisDrag(10.0, egui::vec2(80.0, 0.0)),
        ),
        ("double click", Input::DoubleClick),
        ("click on the line", Input::Click),
        ("arrow right", Input::Key(egui::Key::ArrowRight)),
        ("toolbar: Zoom X", Input::Toolbar("Zoom X")),
        (
            "left drag with Zoom X",
            Input::Drag(primary, egui::vec2(-80.0, -40.0), egui::vec2(60.0, 30.0)),
        ),
        ("toolbar: Scale X", Input::Toolbar("Scale X")),
        (
            "left drag with Scale X",
            Input::Drag(primary, egui::vec2(-40.0, 0.0), egui::vec2(60.0, 0.0)),
        ),
        ("toolbar: Scale Y", Input::Toolbar("Scale Y")),
        (
            "left drag with Scale Y",
            Input::Drag(primary, egui::vec2(0.0, -30.0), egui::vec2(0.0, 40.0)),
        ),
        ("toolbar: Pan", Input::Toolbar("Pan")),
        ("double click", Input::DoubleClick),
        (
            "check: Wheel scrolls the page",
            Input::Toolbar("Wheel scrolls the page"),
        ),
        (
            "wheel down, passing",
            Input::Wheel(egui::vec2(0.0, -60.0), none),
        ),
        (
            "check off: Wheel scrolls the page",
            Input::Toolbar("Wheel scrolls the page"),
        ),
        (
            "check: Alt + wheel zooms",
            Input::Toolbar("Alt + wheel zooms"),
        ),
        ("Alt + wheel up", Input::Wheel(egui::vec2(0.0, 60.0), alt)),
        (
            "Alt + Ctrl + wheel, y only",
            Input::Wheel(egui::vec2(0.0, 60.0), alt | ctrl),
        ),
        (
            "Ctrl + wheel up, not a zoom now",
            Input::Wheel(egui::vec2(0.0, 60.0), ctrl),
        ),
    ];
    let mut harness = harness();
    let mut log = String::new();
    let shot = |harness: &mut Harness, name: &str| -> Result<(), String> {
        let image = harness.render()?;
        image
            .save(dir.join(format!("{name}.png")))
            .map_err(|error| error.to_string())
    };
    shot(&mut harness, "00-first-frame")?;
    let _ = writeln!(
        log,
        "00 first frame: tool {:?}, status \"{}\", bounds {:?}",
        harness.state().tool,
        harness.state().last,
        harness.state().bounds
    );
    for (k, (name, input)) in steps.iter().enumerate() {
        // A person pauses between inputs: no click pairs with the last one.
        harness.run_steps(30);
        let before = (harness.state().bounds, harness.state().plot_rect);
        apply(&mut harness, input);
        let state = harness.state();
        let after = (state.bounds, state.plot_rect);
        let fmt = |b: Option<PlotBounds>| {
            b.map_or("-".to_owned(), |b| {
                format!(
                    "x {:.3}..{:.3} y {:.3}..{:.3}",
                    b.min[0], b.max[0], b.min[1], b.max[1]
                )
            })
        };
        let page = match (before.1, after.1) {
            (Some(a), Some(b)) => a.top() - b.top(),
            _ => 0.0,
        };
        let _ = writeln!(
            log,
            "{:02} {name}: {} -> {} | page scrolled {page:.0} px | tool {:?} | status \"{}\"",
            k + 1,
            fmt(before.0),
            fmt(after.0),
            state.tool,
            state.last
        );
        shot(
            &mut harness,
            &format!("{:02}-{}", k + 1, name.replace([' ', ':', '+', ','], "_")),
        )?;
    }
    std::fs::write(dir.join("drive.txt"), &log).map_err(|error| error.to_string())?;
    print!("{log}");
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let dir = |at: usize| std::path::PathBuf::from(args.get(at + 1).map_or(".", String::as_str));
    if let Some(at) = args.iter().position(|arg| arg == "--capture") {
        return capture(&dir(at)).map_err(Into::into);
    }
    if let Some(at) = args.iter().position(|arg| arg == "--drive") {
        return drive(&dir(at)).map_err(Into::into);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 640.0])
            .with_title("egui_figure custom input"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "egui_figure custom input",
        options,
        Box::new(|cc| {
            let mut app = App::new();
            match cc.wgpu_render_state.as_ref() {
                Some(render_state) => {
                    if let Err(error) =
                        FiggyContext::install(&cc.egui_ctx, render_state, FiggyOptions::default())
                    {
                        app.status = error.to_string();
                    }
                }
                None => app.status = "eframe's wgpu renderer is required".to_owned(),
            }
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}

//! Input as an app configures it: an app-side toolbar that drives the
//! plot's primary drag (`Plot::set_primary_drag`, read back from
//! `PlotResponse::primary_drag`), and a plot inside a `ScrollArea` whose
//! wheel either pans the plot or scrolls the page (`scroll_propagation`).
//! The status line shows what the plot did each frame
//! (`PlotResponse::interaction`).
//!
//! Run with:
//! `cargo run -p egui_figure --example custom_input`
//!
//! `-- --capture <dir>` renders the window headlessly and writes
//! `egui-custom-input.png` to `<dir>`.

use egui_figure::{DragAction, FiggyContext, FiggyOptions, Line, Plot, Propagation, ZoomModifiers};

struct App {
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// Whether the wheel over the plot scrolls the page.
    page_scrolls: bool,
    /// Alt + wheel zooms instead of egui's Ctrl + wheel.
    alt_zoom: bool,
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
            page_scrolls: false,
            alt_zoom: false,
            status: String::new(),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let plot_id = Plot::new("custom input").id();
        // The current tool, as the plot reported it last frame.
        let current: Option<DragAction> = ui
            .ctx()
            .data(|data| data.get_temp(plot_id.with("app tool")));
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Left drag:");
                for (label, action) in [
                    ("Pan", DragAction::Pan),
                    ("Box zoom", DragAction::BoxZoom),
                    ("Zoom X", DragAction::ZoomX),
                    ("Zoom Y", DragAction::ZoomY),
                    ("Nothing", DragAction::None),
                ] {
                    if ui
                        .selectable_label(current == Some(action), label)
                        .clicked()
                    {
                        Plot::set_primary_drag(ui.ctx(), plot_id, action);
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.page_scrolls, "Wheel scrolls the page");
                ui.checkbox(&mut self.alt_zoom, "Alt + wheel zooms");
            });
            ui.label(&self.status);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.label("Scroll the page: the plot is part of it.");
                ui.add_space(240.0);
                let mut plot = Plot::new("custom input")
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
                ui.ctx().data_mut(|data| {
                    data.insert_temp(plot_id.with("app tool"), response.primary_drag)
                });
                let done = response.interaction;
                if done.view_changed || done.tool_changed || done.picked {
                    self.status = format!(
                        "view changed: {}, tool changed: {}, picked: {}, took the scroll: {:?}",
                        done.view_changed, done.tool_changed, done.picked, done.consumed.scroll
                    );
                }
                ui.add_space(900.0);
                ui.label("The end of the page.");
            });
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        App::ui(self, ui);
    }
}

/// Renders the window headlessly and writes the image to `dir`.
fn capture(dir: &std::path::Path) -> Result<(), String> {
    use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
    let render_state =
        create_render_state(default_wgpu_setup(), egui_wgpu::RendererOptions::default());
    let installed = render_state.clone();
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(900.0, 620.0))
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
    let image = harness.render()?;
    let path = dir.join("egui-custom-input.png");
    image.save(&path).map_err(|error| error.to_string())?;
    println!("wrote {}", path.display());
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(at) = args.iter().position(|arg| arg == "--capture") {
        let dir = args.get(at + 1).map_or(".", String::as_str);
        return capture(std::path::Path::new(dir)).map_err(Into::into);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 620.0])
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

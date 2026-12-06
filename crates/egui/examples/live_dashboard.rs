//! A live sensor dashboard: a monotonic plot of three channels that slides
//! as new samples arrive, beside a bar chart of each channel's level, with
//! a dark / light switch and PNG export.
//!
//! The host keeps the samples: one window buffer per channel, and every
//! frame appends the new samples to it and drops the oldest. The plot gets
//! only the new samples through `append_monotonic` (a sliding append), and
//! `show` lends the whole window for a resize. The bar values are
//! registered columns, replaced from the host once a second.
//!
//! Run with:
//! `cargo run -p figgy-egui --example live_dashboard`
//!
//! `-- --capture <dir>` renders the dashboard headlessly in dark and light
//! (egui_kittest on a software adapter) and writes `egui-dashboard-dark.png`
//! and `egui-dashboard-light.png` to `<dir>`: the gallery images.

use egui_wgpu::RenderState;
use figgy_egui::renderer::config::Category;
use figgy_egui::renderer::monotonic::{MonotonicAppend, MonotonicSlices};
use figgy_egui::renderer::{
    self, Color, LayoutState, MonotonicGroupRef, MonotonicRange, SeriesConfig,
};
use figgy_egui::{Chart, ExportScale, FiggyContext, FiggyOptions, FiggyStyle, MonotonicPlot};

/// Samples per second of the simulated sensors.
const RATE: f64 = 2000.0;
/// The window the plot shows, in samples (5 s).
const WINDOW: usize = 10_000;
/// New samples per frame (60 frames per second).
const PER_FRAME: usize = 33;
const CHANNELS: usize = 3;
const NAMES: [&str; CHANNELS] = ["Pressure", "Flow", "Vibration"];

/// The simulated sensors: deterministic, so the captures repeat.
struct Sensors {
    /// The total samples produced so far, per channel.
    produced: usize,
    /// The last `WINDOW` samples of each channel.
    window: [Vec<f32>; CHANNELS],
}

impl Sensors {
    fn new() -> Self {
        let mut sensors = Self {
            produced: 0,
            window: [Vec::new(), Vec::new(), Vec::new()],
        };
        let fresh = sensors.produce(WINDOW);
        sensors.window = fresh;
        sensors
    }

    fn sample(channel: usize, i: usize) -> f32 {
        let t = i as f64 / RATE;
        let noise = ((i as f64 * 12.9898 + channel as f64 * 78.233).sin() * 43758.5453).fract();
        let value = match channel {
            0 => 2.0 + 0.8 * (t * 0.9).sin() + 0.15 * (t * 7.0).sin(),
            1 => 0.6 * (t * 2.3).sin() + 0.25 * (t * 0.4).cos(),
            _ => -1.6 + 0.35 * (t * 31.0).sin() * (t * 0.7).cos() + 0.12 * noise,
        };
        value as f32
    }

    /// `n` new samples of each channel.
    fn produce(&mut self, n: usize) -> [Vec<f32>; CHANNELS] {
        let start = self.produced;
        self.produced += n;
        std::array::from_fn(|channel| {
            (start..start + n)
                .map(|i| Self::sample(channel, i))
                .collect()
        })
    }

    /// The x of the window's first sample.
    fn window_start(&self) -> f64 {
        (self.produced - WINDOW) as f64 / RATE
    }

    /// The mean of each channel over the last second.
    fn levels(&self) -> Vec<f64> {
        let tail = RATE as usize;
        self.window
            .iter()
            .map(|channel| {
                let recent = &channel[channel.len() - tail..];
                recent.iter().map(|&v| f64::from(v)).sum::<f64>() / tail as f64
            })
            .collect()
    }
}

struct Dashboard {
    figgy: FiggyContext,
    plot: MonotonicPlot,
    bars: Chart,
    sensors: Sensors,
    dark: bool,
    frame: u64,
    status: String,
}

const COLORS: [Color; CHANNELS] = [
    Color::from_rgb8(66, 133, 244),
    Color::from_rgb8(52, 168, 83),
    Color::from_rgb8(234, 67, 53),
];

impl Dashboard {
    fn new(render_state: &RenderState) -> Result<Self, figgy_egui::Error> {
        let figgy = FiggyContext::new(render_state, FiggyOptions::default())?;
        let sensors = Sensors::new();

        // The live plot: one monotonic line per channel, all in group
        // "sensors".
        let mut config = renderer::default::default_config();
        config.chart_title.text = renderer::text::RichText::plain(
            "Live sensors (5 s window, 2 kHz)",
            Color::BLACK,
            16.0,
            "sans-serif",
        );
        config.bottom_x.title_option.text =
            renderer::text::RichText::plain("t [s]", Color::BLACK, 13.0, "sans-serif");
        let series = (0..CHANNELS)
            .map(|channel| {
                SeriesConfig::monotonic_line(NAMES[channel], "sensors", channel)
                    .label(NAMES[channel])
                    .color(COLORS[channel])
                    .width(1.5)
            })
            .collect();
        let plot = MonotonicPlot::new(&figgy, config, series)?;
        let channels = sensors.window.each_ref().map(Vec::as_slice);
        plot.set_monotonic(
            "sensors",
            &MonotonicSlices::new(sensors.window_start(), 1.0 / RATE, &channels),
            MonotonicRange::Autoscale,
        )?;

        // The levels: one bar per channel over a categorical axis.
        figgy.add_column("level_pos", &vec![0.0_f64, 1.0, 2.0])?;
        figgy.add_column("level_val", &sensors.levels())?;
        let mut config = renderer::default::default_config();
        config.layout_state = LayoutState::Fitted;
        config.legend.visible = false;
        config.chart_title.text = renderer::text::RichText::plain(
            "Level (last second)",
            Color::BLACK,
            16.0,
            "sans-serif",
        );
        config.bottom_x.categories = Some(
            NAMES
                .iter()
                .enumerate()
                .map(|(i, name)| Category::new(format!("c{i}"), *name))
                .collect(),
        );
        let bars = Chart::new(
            &figgy,
            config,
            vec![SeriesConfig::category_bars("level", "level_pos", "level_val").color(COLORS[0])],
        )?;
        Ok(Self {
            figgy,
            plot,
            bars,
            sensors,
            dark: true,
            frame: 0,
            status: String::new(),
        })
    }

    /// One frame of new samples: the host's window slides, and the plot
    /// gets only the new samples.
    fn advance(&mut self) -> Result<(), figgy_egui::Error> {
        let fresh = self.sensors.produce(PER_FRAME);
        for (window, new) in self.sensors.window.iter_mut().zip(&fresh) {
            window.drain(..PER_FRAME);
            window.extend_from_slice(new);
        }
        let new = fresh.each_ref().map(Vec::as_slice);
        self.plot.append_monotonic(
            "sensors",
            &MonotonicSlices::new(0.0, 1.0 / RATE, &new),
            MonotonicAppend::sliding(),
        )?;
        // The bar values are registered columns: replace them once a second.
        if self.frame.is_multiple_of(60) {
            self.figgy.with_renderer(|renderer| {
                renderer.upsert_column("level_val", &self.sensors.levels())
            })??;
        }
        self.frame += 1;
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let visuals = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        ui.ctx().set_visuals(visuals.clone());
        let style = FiggyStyle::from_visuals(&visuals);
        self.plot.set_style(style.clone());
        self.bars.set_style(style);
        if let Err(error) = self.advance() {
            self.status = error.to_string();
        }
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("figgy-egui live dashboard");
                if ui
                    .selectable_label(self.dark, if self.dark { "Dark" } else { "Light" })
                    .clicked()
                {
                    self.dark = !self.dark;
                }
                for (label, scale) in [("PNG 1x", ExportScale::X1), ("PNG 2x", ExportScale::X2)] {
                    if ui.button(label).clicked() {
                        self.status = self.export(scale);
                    }
                }
                ui.label(&self.status);
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let channels = self.sensors.window.each_ref().map(Vec::as_slice);
            let source = MonotonicSlices::new(self.sensors.window_start(), 1.0 / RATE, &channels);
            let groups = [MonotonicGroupRef::new("sensors", &source)];
            let width = ui.available_width();
            let height = ui.available_height();
            ui.horizontal(|ui| {
                let plot = ui
                    .allocate_ui(egui::vec2(width * 0.68, height), |ui| {
                        self.plot.show(ui, &groups)
                    })
                    .inner;
                let bars = ui
                    .allocate_ui(ui.available_size(), |ui| self.bars.show(ui))
                    .inner;
                if let Some(hovered) = plot.hovered.as_ref().or(bars.hovered.as_ref()) {
                    self.status = format!("hovering {hovered:?}");
                }
                if let Some(error) = plot.error.or(bars.error) {
                    self.status = error.to_string();
                }
            });
        });
        // A live view: draw the next frame.
        ui.ctx().request_repaint();
    }

    fn export(&self, scale: ExportScale) -> String {
        let channels = self.sensors.window.each_ref().map(Vec::as_slice);
        let source = MonotonicSlices::new(self.sensors.window_start(), 1.0 / RATE, &channels);
        let path = std::env::temp_dir().join(format!("figgy-egui-plot-{scale:?}.png"));
        match self
            .plot
            .export_png(scale, &[MonotonicGroupRef::new("sensors", &source)])
            .map_err(|error| error.to_string())
            .and_then(|png| std::fs::write(&path, png).map_err(|error| error.to_string()))
        {
            Ok(()) => format!("saved {}", path.display()),
            Err(error) => error,
        }
    }
}

struct App {
    dashboard: Result<Dashboard, String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let dashboard = match cc.wgpu_render_state.as_ref() {
            Some(render_state) => Dashboard::new(render_state).map_err(|error| error.to_string()),
            None => Err("eframe's wgpu renderer is required".to_owned()),
        };
        Self { dashboard }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        match &mut self.dashboard {
            Ok(dashboard) => dashboard.ui(ui),
            Err(error) => {
                ui.label(error.as_str());
            }
        }
    }

    fn on_exit(&mut self) {
        if let Ok(dashboard) = &self.dashboard
            && let Err(error) = dashboard.figgy.shutdown()
        {
            eprintln!("figgy shutdown: {error}");
        }
    }
}

/// Renders the dashboard headlessly in dark and light and writes the two
/// gallery images to `dir`.
fn capture(dir: &std::path::Path) -> Result<(), String> {
    use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
    for dark in [true, false] {
        let render_state =
            create_render_state(default_wgpu_setup(), egui_wgpu::RendererOptions::default());
        let mut dashboard = Dashboard::new(&render_state).map_err(|error| error.to_string())?;
        dashboard.dark = dark;
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1100.0, 480.0))
            .with_pixels_per_point(2.0)
            .renderer(WgpuTestRenderer::from_render_state(render_state))
            .build_ui_state(|ui, dashboard: &mut Dashboard| dashboard.ui(ui), dashboard);
        // Three seconds of live data, then the captured frame.
        harness.run_steps(180);
        let image = harness.render()?;
        let name = if dark { "dark" } else { "light" };
        let path = dir.join(format!("egui-dashboard-{name}.png"));
        image.save(&path).map_err(|error| error.to_string())?;
        println!("wrote {}", path.display());
    }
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
            .with_inner_size([1100.0, 480.0])
            .with_title("figgy-egui live dashboard"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "figgy-egui live dashboard",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )?;
    Ok(())
}

//! A live sensor dashboard: a monotonic plot of three channels that slides
//! as new samples arrive, beside a bar chart of each channel's level, with
//! a dark / light switch and PNG export.
//!
//! The host keeps the samples: a retention buffer per channel holding the
//! last minute, apart from the 5 s the plot shows. Every frame appends the
//! new samples, drops what is older than a minute and moves the revision on
//! by one; the plot is lent the whole minute and the new samples, and
//! merges only the new ones. A zoom out or a pan back shows the retained
//! history and stops at its oldest sample. The bar values are the host's
//! too, re-uploaded once a second when their revision moves.
//!
//! Run with:
//! `cargo run -p egui_figure --example live_dashboard`
//!
//! `-- --capture <dir>` renders the dashboard headlessly in dark and light
//! (egui_kittest on a software adapter) and writes `egui-dashboard-dark.png`
//! and `egui-dashboard-light.png` to `<dir>`.

use egui_figure::MonotonicSlices;
use egui_figure::{
    BarChart, ExportScale, FiggyContext, FiggyOptions, FiggyStyle, Legend, MonotonicGroup,
    MonotonicLine, MonotonicPlot, Plot,
};

/// Samples per second of the simulated sensors (about 1 kHz: a fixed
/// number per frame at 60 frames per second keeps the captures repeatable).
const RATE: f64 = 1020.0;
/// New samples per frame.
const PER_FRAME: usize = 17;
/// The span the plot shows at first, in samples (5 s).
const WINDOW: usize = 5 * 1020;
/// The history the host keeps, in samples (60 s): 61,200 samples of 4
/// bytes, 245 kB per channel.
const RETAIN: usize = 60 * 1020;
const CHANNELS: usize = 3;
const NAMES: [&str; CHANNELS] = ["Pressure", "Flow", "Vibration"];
const COLORS: [egui::Color32; CHANNELS] = [
    egui::Color32::from_rgb(66, 133, 244),
    egui::Color32::from_rgb(52, 168, 83),
    egui::Color32::from_rgb(234, 67, 53),
];

/// The simulated sensors: deterministic, so the captures repeat.
struct Sensors {
    /// The total samples produced so far, per channel.
    produced: usize,
    /// The last `RETAIN` samples of each channel.
    window: [Vec<f32>; CHANNELS],
    /// The samples of the last frame.
    fresh: [Vec<f32>; CHANNELS],
    /// Moves on by one with every frame of new samples.
    revision: u64,
    /// The mean of each channel over the last second, and its revision.
    levels: Vec<f64>,
    levels_revision: u64,
}

impl Sensors {
    fn new() -> Self {
        let mut sensors = Self {
            produced: 0,
            window: [Vec::new(), Vec::new(), Vec::new()],
            fresh: [Vec::new(), Vec::new(), Vec::new()],
            revision: 0,
            levels: Vec::new(),
            levels_revision: 0,
        };
        sensors.window = sensors.produce(WINDOW);
        sensors.levels = sensors.levels();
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

    /// One frame of new samples: the window slides, the revision moves on.
    fn advance(&mut self) {
        let fresh = self.produce(PER_FRAME);
        for (window, new) in self.window.iter_mut().zip(&fresh) {
            window.extend_from_slice(new);
            let over = window.len().saturating_sub(RETAIN);
            window.drain(..over);
        }
        self.fresh = fresh;
        self.revision += 1;
        if self.revision.is_multiple_of(60) {
            self.levels = self.levels();
            self.levels_revision += 1;
        }
    }

    /// The x of the oldest kept sample.
    fn window_start(&self) -> f64 {
        (self.produced - self.window[0].len()) as f64 / RATE
    }

    /// The x of the newest sample.
    fn newest(&self) -> f64 {
        (self.produced - 1) as f64 / RATE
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
    sensors: Sensors,
    dark: bool,
    live: bool,
    /// Whether the sensor plot followed the newest samples last frame.
    following: bool,
    /// The x span the sensor plot showed last frame, in seconds.
    shown: f64,
    status: String,
}

impl Dashboard {
    fn new() -> Self {
        Self {
            sensors: Sensors::new(),
            dark: true,
            live: true,
            following: true,
            shown: WINDOW as f64 / RATE,
            status: String::new(),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let visuals = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        ui.ctx().set_visuals(visuals.clone());
        let style = FiggyStyle::from_visuals(&visuals);
        if self.live {
            self.sensors.advance();
        }
        let mut export = None;
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("egui_figure live dashboard");
                ui.checkbox(&mut self.dark, "Dark");
                ui.checkbox(&mut self.live, "Stream");
                // Live while the plot follows the newest samples. A pan back
                // in time pauses it; a click here resumes or pauses.
                let label = if self.following {
                    "Live"
                } else {
                    "Paused: click to follow"
                };
                if ui.selectable_label(self.following, label).clicked() {
                    let plot = MonotonicPlot::new("sensors").id();
                    MonotonicPlot::set_following(ui.ctx(), plot, !self.following);
                }
                // The history the host keeps beside the span shown.
                let kept = self.sensors.window[0].len() as f64 / RATE;
                ui.label(format!(
                    "kept {kept:.1} s of {:.0} s, shown {:.1} s",
                    RETAIN as f64 / RATE,
                    self.shown
                ));
                for (label, scale) in [("PNG 1x", ExportScale::X1), ("PNG 2x", ExportScale::X2)] {
                    if ui.button(label).clicked() {
                        export = Some(scale);
                    }
                }
                ui.label(&self.status);
            });
        });
        let sensors = &self.sensors;
        let channels = sensors.window.each_ref().map(Vec::as_slice);
        let source = MonotonicSlices::new(sensors.window_start(), 1.0 / RATE, &channels);
        let new = sensors.fresh.each_ref().map(Vec::as_slice);
        let appended = MonotonicSlices::new(0.0, 1.0 / RATE, &new);
        let mut plot_id = None;
        let mut following = None;
        let mut shown = None;
        egui::CentralPanel::default().show(ui, |ui| {
            let (width, height) = (ui.available_width(), ui.available_height());
            ui.horizontal(|ui| {
                let plot = MonotonicPlot::new("sensors")
                    .title("Live sensors (1 kHz, a minute kept)")
                    .x_axis_label("t [s]")
                    .default_x_bounds(sensors.newest() - WINDOW as f64 / RATE, sensors.newest())
                    .legend(Legend::default())
                    .style(style.clone())
                    .width(width * 0.68)
                    .height(height)
                    .show(ui, |plot_ui| {
                        let mut group = MonotonicGroup::new("sensors", &source)
                            .revision(sensors.revision)
                            .appended(&appended);
                        for channel in 0..CHANNELS {
                            group = group.line(
                                MonotonicLine::new(NAMES[channel])
                                    .color(COLORS[channel])
                                    .width(1.5),
                            );
                        }
                        plot_ui.group(group);
                    });
                plot_id = Some(plot.id);
                following = plot.following;
                if let Some(bounds) = plot.bounds {
                    shown = Some(bounds.max[0] - bounds.min[0]);
                }
                let bars = Plot::new("levels")
                    .title("Level (last second)")
                    .height(height)
                    .style(style)
                    .show(ui, |plot_ui| {
                        plot_ui.bar_chart(
                            BarChart::new("level", sensors.levels.as_slice())
                                .categories(NAMES)
                                .color(COLORS[0])
                                .revision(sensors.levels_revision),
                        );
                    });
                if let Some(hovered) = plot.hovered.as_ref().or(bars.hovered.as_ref()) {
                    self.status = format!("hovering {hovered:?}");
                }
                if let Some(error) = plot.error.or(bars.error) {
                    self.status = error.to_string();
                }
            });
        });
        self.following = following.unwrap_or(true);
        if let Some(shown) = shown {
            self.shown = shown;
        }
        if let (Some(scale), Some(id)) = (export, plot_id) {
            let path = std::env::temp_dir().join(format!("egui_figure-plot-{scale:?}.png"));
            self.status = match MonotonicPlot::export_png(
                ui.ctx(),
                id,
                scale,
                &[MonotonicGroup::new("sensors", &source)],
            )
            .map_err(|error| error.to_string())
            .and_then(|png| std::fs::write(&path, png).map_err(|error| error.to_string()))
            {
                Ok(()) => format!("saved {}", path.display()),
                Err(error) => error,
            };
        }
        // A live view: draw the next frame.
        if self.live {
            ui.ctx().request_repaint();
        }
    }
}

struct App {
    dashboard: Dashboard,
    error: Option<String>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        match &self.error {
            Some(error) => {
                ui.label(error.as_str());
            }
            None => self.dashboard.ui(ui),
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
        let installed = render_state.clone();
        let mut dashboard = Dashboard::new();
        dashboard.dark = dark;
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1100.0, 480.0))
            .with_pixels_per_point(2.0)
            .renderer(WgpuTestRenderer::from_render_state(render_state))
            .build_ui_state(
                move |ui, dashboard: &mut Dashboard| {
                    if FiggyContext::get(ui.ctx()).is_none()
                        && let Err(error) =
                            FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                    {
                        dashboard.status = error.to_string();
                    }
                    dashboard.ui(ui);
                },
                dashboard,
            );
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
            .with_title("egui_figure live dashboard"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "egui_figure live dashboard",
        options,
        Box::new(|cc| {
            let error = match cc.wgpu_render_state.as_ref() {
                Some(render_state) => {
                    FiggyContext::install(&cc.egui_ctx, render_state, FiggyOptions::default())
                        .err()
                        .map(|error| error.to_string())
                }
                None => Some("eframe's wgpu renderer is required".to_owned()),
            };
            Ok(Box::new(App {
                dashboard: Dashboard::new(),
                error,
            }))
        }),
    )?;
    Ok(())
}

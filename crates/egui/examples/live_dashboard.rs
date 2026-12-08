//! A live sensor dashboard: a monotonic plot of three channels holding
//! 100 million samples each, beside a bar chart of each channel's level,
//! with a dark / light switch and PNG export.
//!
//! The host keeps the samples in a retention buffer per channel (shared
//! with `monotonic_bench --demo`, `support/retained.rs`). It fills up in
//! chunks, drawn live while it grows, to `--samples` per channel (default
//! 100M, 400 MB of f32 per channel, 1.2 GB for the three), then takes
//! `--rate` live samples per second (default 1M) and drops the oldest. The
//! whole history is lent to the plot every frame; the plot keeps only its
//! envelope, so the GPU pool stays at a few MiB. A zoom out reaches the
//! whole history and a pan back stops at its oldest sample. The bar values
//! are the host's too, re-uploaded once a second when their revision moves.
//!
//! Run with:
//! `cargo run --release -p egui_figure --example live_dashboard`
//! (`-- --samples 10000000` for 10M per channel, `--chunk` for the fill-up
//! chunk, `--rate` for the live rate).
//!
//! `-- --capture <dir>` renders the dashboard headlessly in dark and light
//! (egui_kittest on a software adapter) and writes `egui-dashboard-dark.png`
//! and `egui-dashboard-light.png` to `<dir>`.

#[path = "support/retained.rs"]
mod retained;

use egui_figure::{
    BarChart, ExportScale, FiggyContext, FiggyOptions, FiggyStyle, Legend, MonotonicGroup,
    MonotonicLine, MonotonicPlot, Plot,
};
use retained::Retained;

const CHANNELS: usize = 3;
const NAMES: [&str; CHANNELS] = ["Pressure", "Flow", "Vibration"];
const COLORS: [egui::Color32; CHANNELS] = [
    egui::Color32::from_rgb(66, 133, 244),
    egui::Color32::from_rgb(52, 168, 83),
    egui::Color32::from_rgb(234, 67, 53),
];

/// The command line: the retention target, the fill-up chunk and the live
/// rate, per channel.
#[derive(Clone, Copy)]
struct Sizes {
    samples: usize,
    chunk: usize,
    rate: f64,
}

impl Sizes {
    fn parse(args: &[String]) -> Self {
        let value = |flag: &str| {
            args.iter()
                .position(|arg| arg == flag)
                .and_then(|at| args.get(at + 1))
                .and_then(|value| value.parse::<f64>().ok())
        };
        Self {
            samples: value("--samples").map_or(100_000_000, |v| v as usize),
            chunk: value("--chunk").map_or(10_000_000, |v| v as usize),
            rate: value("--rate").unwrap_or(1_000_000.0),
        }
    }
}

/// The simulated sensors and the bar values the host derives from them.
struct Sensors {
    stream: Retained<CHANNELS>,
    /// The mean of each channel over the last second, and its revision.
    levels: Vec<f64>,
    levels_revision: u64,
    frames: u64,
}

impl Sensors {
    fn new(sizes: Sizes) -> Self {
        Self {
            stream: Retained::new(sizes.samples, sizes.chunk, sizes.rate),
            levels: vec![0.0; CHANNELS],
            levels_revision: 0,
            frames: 0,
        }
    }

    fn advance(&mut self, dt: f64) {
        self.stream.step(dt);
        self.frames += 1;
        if self.frames.is_multiple_of(60) {
            // The mean over the last second, from the host's own samples.
            let tail = (self.stream.rate as usize).min(self.stream.len()).max(1);
            self.levels = (0..CHANNELS)
                .map(|c| {
                    let kept = self.stream.kept(c);
                    let recent = &kept[kept.len().saturating_sub(tail)..];
                    recent.iter().map(|&v| f64::from(v)).sum::<f64>() / tail as f64
                })
                .collect();
            self.levels_revision += 1;
        }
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
    /// The frame time, smoothed, in ms.
    frame_ms: f64,
    last: std::time::Instant,
    status: String,
}

impl Dashboard {
    fn new(sizes: Sizes) -> Self {
        Self {
            sensors: Sensors::new(sizes),
            dark: true,
            live: true,
            following: true,
            shown: 0.0,
            frame_ms: 16.0,
            last: std::time::Instant::now(),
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
        let now = std::time::Instant::now();
        self.frame_ms = 0.9 * self.frame_ms + 0.1 * (now - self.last).as_secs_f64().min(1.0) * 1e3;
        self.last = now;
        if self.live {
            // A frame of a 60 Hz display: the captures repeat.
            self.sensors.advance(1.0 / 60.0);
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
                for (label, scale) in [("PNG 1x", ExportScale::X1), ("PNG 2x", ExportScale::X2)] {
                    if ui.button(label).clicked() {
                        export = Some(scale);
                    }
                }
                ui.label(&self.status);
            });
            // The history the host keeps beside the span shown, its host
            // memory and the GPU pool's.
            ui.label(
                self.sensors
                    .stream
                    .status(ui.ctx(), self.frame_ms, self.shown),
            );
        });
        let sensors = &self.sensors;
        let stream = &sensors.stream;
        let kept: [&[f32]; CHANNELS] = std::array::from_fn(|c| stream.kept(c));
        let fresh: [&[f32]; CHANNELS] = std::array::from_fn(|c| stream.fresh(c));
        let (source, appended) = stream.sources(&kept, &fresh);
        let mut plot_id = None;
        let mut following = None;
        let mut shown = None;
        egui::CentralPanel::default().show(ui, |ui| {
            let (width, height) = (ui.available_width(), ui.available_height());
            ui.horizontal(|ui| {
                let plot = MonotonicPlot::new("sensors")
                    .title("Live sensors")
                    .x_axis_label("t [s]")
                    .legend(Legend::default())
                    .style(style.clone())
                    .width(width * 0.68)
                    .height(height)
                    .show(ui, |plot_ui| {
                        let mut group =
                            MonotonicGroup::new("sensors", &source).revision(stream.revision);
                        if let Some(appended) = appended.as_ref() {
                            group = group.appended(appended);
                        }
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
fn capture(dir: &std::path::Path, sizes: Sizes) -> Result<(), String> {
    use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
    for dark in [true, false] {
        let render_state =
            create_render_state(default_wgpu_setup(), egui_wgpu::RendererOptions::default());
        let installed = render_state.clone();
        let mut dashboard = Dashboard::new(sizes);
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
        // The fill-up, then live data, then the captured frame.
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
    let sizes = Sizes::parse(&args);
    if let Some(at) = args.iter().position(|arg| arg == "--capture") {
        let dir = args.get(at + 1).map_or(".", String::as_str);
        return capture(std::path::Path::new(dir), sizes).map_err(Into::into);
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
                dashboard: Dashboard::new(sizes),
                error,
            }))
        }),
    )?;
    Ok(())
}

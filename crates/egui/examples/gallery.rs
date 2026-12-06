//! What egui_figure draws inside egui: lines and areas, points with error
//! bars, bars, a histogram of host-binned data, a heatmap and a live plot
//! of a million samples, in one eframe window.
//!
//! Run with:
//! `cargo run -p egui_figure --example gallery`
//!
//! `-- --capture <dir>` takes the window's own screenshots
//! (`ViewportCommand::Screenshot`) in dark and light, writes
//! `egui-gallery-dark.png` and `egui-gallery-light.png` to `<dir>`, and
//! quits. Under a virtual display: `xvfb-run -s "-screen 0 1400x900x24"
//! cargo run -p egui_figure --example gallery -- --capture <dir>`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use egui_figure::renderer::monotonic::MonotonicSlices;
use egui_figure::{
    BarChart, FiggyContext, FiggyOptions, FiggyStyle, Heatmap, Histogram, Legend, Line, LineStyle,
    MonotonicGroup, MonotonicLine, MonotonicPlot, Plot, Points,
};

const LIVE_WINDOW: usize = 1_000_000;
const LIVE_STEP: usize = 5_000;

/// The host's data, made once; the plots borrow it every frame.
struct Data {
    xs: Vec<f64>,
    damped: Vec<f64>,
    envelope: Vec<f64>,
    px: Vec<f64>,
    py: Vec<f64>,
    errors: Vec<f64>,
    bars: Vec<f64>,
    edges: Vec<f64>,
    counts: Vec<f64>,
    hx: Vec<f64>,
    hy: Vec<f64>,
    field: Vec<Vec<f64>>,
    live: Vec<f32>,
    frame: usize,
}

impl Data {
    fn new() -> Self {
        let xs: Vec<f64> = (0..400).map(|i| f64::from(i) * 0.05).collect();
        let damped = xs
            .iter()
            .map(|x| (-x * 0.15).exp() * (x * 2.0).sin())
            .collect();
        let envelope = xs.iter().map(|x| (-x * 0.15).exp()).collect();
        let px: Vec<f64> = (0..12).map(f64::from).collect();
        let py = px.iter().map(|x| 2.0 + 0.8 * x - 0.04 * x * x).collect();
        let errors = px.iter().map(|x| 0.4 + 0.08 * x).collect();
        // The host bins its samples; the plot draws the bins.
        let edges: Vec<f64> = (0..=24).map(|i| -3.0 + f64::from(i) * 0.25).collect();
        let counts = edges
            .windows(2)
            .map(|bin| {
                let c = 0.5 * (bin[0] + bin[1]);
                (1000.0 * (-0.5 * c * c).exp()).round()
            })
            .collect();
        let hx: Vec<f64> = (0..48).map(f64::from).collect();
        let hy: Vec<f64> = (0..32).map(f64::from).collect();
        let field = hx
            .iter()
            .map(|x| {
                hy.iter()
                    .map(|y| ((x * 0.2).sin() * (y * 0.25).cos() + 0.02 * x).tanh())
                    .collect()
            })
            .collect();
        let live = (0..LIVE_WINDOW + 4000 * LIVE_STEP)
            .map(|i| {
                let t = i as f64 * 1e-5;
                ((t * 3.0).sin() + 0.25 * (t * 211.0).sin() * (t * 0.7).cos()) as f32
            })
            .collect();
        Self {
            xs,
            damped,
            envelope,
            px,
            py,
            errors,
            bars: vec![4.2, 6.8, 3.1, 7.5, 5.4],
            edges,
            counts,
            hx,
            hy,
            field,
            live,
            frame: 0,
        }
    }
}

struct Gallery {
    data: Data,
    dark: bool,
    capture: Option<std::path::PathBuf>,
    frames: u64,
    written: Arc<AtomicUsize>,
}

impl Gallery {
    fn ui(&mut self, ui: &mut egui::Ui) {
        self.frames += 1;
        let visuals = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        ui.ctx().set_visuals(visuals.clone());
        let style = FiggyStyle::from_visuals(&visuals);
        let data = &mut self.data;
        if (data.frame + 2) * LIVE_STEP + LIVE_WINDOW < data.live.len() {
            data.frame += 1;
        }
        let data = &*data;
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("egui_figure gallery");
                ui.checkbox(&mut self.dark, "Dark");
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let height = (ui.available_height() - 8.0) / 2.0;
            let width = (ui.available_width() - 16.0) / 3.0;
            ui.horizontal(|ui| {
                Plot::new("lines")
                    .title("Lines and areas")
                    .legend(Legend::default())
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.line(
                            Line::new("damped", data.xs.as_slice(), data.damped.as_slice())
                                .width(2.0)
                                .fill(0.0),
                        );
                        plot_ui.line(
                            Line::new("envelope", data.xs.as_slice(), data.envelope.as_slice())
                                .style(LineStyle::Dashed),
                        );
                    });
                Plot::new("points")
                    .title("Points with error bars")
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.points(
                            Points::new("measured", data.px.as_slice(), data.py.as_slice())
                                .radius(4.0)
                                .y_errors(data.errors.as_slice()),
                        );
                    });
                Plot::new("bars")
                    .title("Bars")
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.bar_chart(
                            BarChart::new("sales", data.bars.as_slice())
                                .categories(["Mon", "Tue", "Wed", "Thu", "Fri"]),
                        );
                    });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                Plot::new("histogram")
                    .title("Histogram (host-binned)")
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.histogram(Histogram::new(
                            "counts",
                            data.edges.as_slice(),
                            data.counts.as_slice(),
                        ));
                    });
                Plot::new("heatmap")
                    .title("Heatmap")
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.heatmap(Heatmap::new(
                            "field",
                            data.hx.as_slice(),
                            data.hy.as_slice(),
                            data.field.iter().map(Vec::as_slice),
                        ));
                    });
                let start = data.frame * LIVE_STEP;
                let channels = [&data.live[start..start + LIVE_WINDOW]];
                let source = MonotonicSlices::new(start as f64 * 1e-5, 1e-5, &channels);
                let end = start + LIVE_WINDOW;
                let new = [&data.live[end - LIVE_STEP..end]];
                let appended = MonotonicSlices::new(0.0, 1e-5, &new);
                MonotonicPlot::new("live")
                    .title("Live: 1M samples in view")
                    .width(width)
                    .height(height)
                    .style(style)
                    .show(ui, |plot_ui| {
                        plot_ui.group(
                            MonotonicGroup::new("live", &source)
                                .revision(data.frame as u64)
                                .appended(&appended)
                                .line(MonotonicLine::new("signal")),
                        );
                    });
            });
        });
        ui.ctx().request_repaint();
        self.capture_frames(ui.ctx());
    }

    /// Takes the window's screenshots: dark at frame 40, light at frame 80,
    /// and closes the window once both are written.
    fn capture_frames(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.capture.clone() else {
            return;
        };
        if self.frames == 40 || self.frames == 80 {
            let name = if self.dark { "dark" } else { "light" };
            let path = dir.join(format!("egui-gallery-{name}.png"));
            let written = self.written.clone();
            let repaint = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    save(&image, &path);
                    written.fetch_add(1, Ordering::Release);
                    repaint.request_repaint();
                }),
            ));
        }
        if self.frames > 40 && self.dark && self.written.load(Ordering::Acquire) >= 1 {
            self.dark = false;
        }
        if self.written.load(Ordering::Acquire) >= 2 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn save(image: &egui::ColorImage, path: &std::path::Path) {
    let [w, h] = image.resolution();
    let bytes = image.as_raw().to_vec();
    match image::RgbaImage::from_raw(w as u32, h as u32, bytes).map(|img| img.save(path)) {
        Some(Ok(())) => println!("wrote {}", path.display()),
        Some(Err(error)) => eprintln!("{}: {error}", path.display()),
        None => eprintln!("{}: bad image size", path.display()),
    }
}

struct App {
    gallery: Gallery,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.gallery.ui(ui);
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let capture = args
        .iter()
        .position(|arg| arg == "--capture")
        .map(|at| std::path::PathBuf::from(args.get(at + 1).map_or(".", String::as_str)));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 760.0])
            .with_title("egui_figure gallery"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "egui_figure gallery",
        options,
        Box::new(move |cc| {
            if let Some(render_state) = cc.wgpu_render_state.as_ref()
                && let Err(error) =
                    FiggyContext::install(&cc.egui_ctx, render_state, FiggyOptions::default())
            {
                eprintln!("figgy: {error}");
            }
            Ok(Box::new(App {
                gallery: Gallery {
                    data: Data::new(),
                    dark: true,
                    capture,
                    frames: 0,
                    written: Arc::default(),
                },
            }))
        }),
    )
}

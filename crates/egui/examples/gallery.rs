//! What egui_figure draws inside egui, in one eframe window: lines and
//! areas with annotations, points with error bars, bars, a histogram of
//! host-binned data, a heatmap, box plots of host summaries, candlesticks,
//! a band, a live plot of a million samples, a polar plot, a radar chart
//! and a sunburst.
//!
//! Run with:
//! `cargo run -p egui_figure --example gallery`
//!
//! `-- --capture <dir>` takes the window's own screenshots
//! (`ViewportCommand::Screenshot`) in dark and light, writes
//! `egui-gallery-dark.png` and `egui-gallery-light.png` to `<dir>`, and
//! quits. Under a virtual display: `xvfb-run -s "-screen 0 1400x1450x24"
//! cargo run -p egui_figure --example gallery -- --capture <dir>`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use egui_figure::MonotonicSlices;
use egui_figure::{
    Arrows, Band, BarChart, BoxPlot, Candles, Corner, FiggyContext, FiggyOptions, FiggyStyle,
    HLine, Heatmap, Histogram, Legend, Line, LineStyle, MonotonicGroup, MonotonicLine,
    MonotonicPlot, Note, Plot, Points, Span,
};
use egui_figure::{PieChart, PolarPlot, RadarChart, RadarPolygon, Slice};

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
    /// Box plot summaries the host computed: whiskers, quartiles, median.
    boxes: [Vec<f64>; 5],
    /// Daily candles: time, open, high, low, close.
    candles: [Vec<f64>; 5],
    /// A forecast with its band.
    days: Vec<f64>,
    forecast: Vec<f64>,
    lower: Vec<f64>,
    upper: Vec<f64>,
    arrow_from: Vec<[f64; 2]>,
    arrow_to: Vec<[f64; 2]>,
    /// An antenna's gain pattern over the turn, and its measured points.
    bearing: Vec<f64>,
    gain: Vec<f64>,
    probe_bearing: Vec<f64>,
    probe_gain: Vec<f64>,
    /// Two models' scores over six categories.
    model_a: Vec<f64>,
    model_b: Vec<f64>,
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
            boxes: summaries(),
            candles: candles(),
            days: (0..60).map(f64::from).collect(),
            forecast: (0..60)
                .map(|d| 20.0 + 6.0 * (f64::from(d) * 0.12).sin())
                .collect(),
            lower: (0..60)
                .map(|d| 20.0 + 6.0 * (f64::from(d) * 0.12).sin() - 1.0 - 0.06 * f64::from(d))
                .collect(),
            upper: (0..60)
                .map(|d| 20.0 + 6.0 * (f64::from(d) * 0.12).sin() + 1.0 + 0.06 * f64::from(d))
                .collect(),
            // From the note to the first peak of exp(-0.15 x) sin(2 x), at
            // x = atan(2 / 0.15) / 2 ≈ 0.75.
            arrow_from: vec![[9.0, 0.86]],
            arrow_to: vec![[0.95, 0.89]],
            bearing: (0..=360).map(f64::from).collect(),
            gain: (0..=360)
                .map(|d| {
                    let t = f64::from(d).to_radians();
                    1.0 + 9.0 * (t.cos() * 0.5 + 0.5).powi(4) + 1.5 * (3.0 * t).cos().abs()
                })
                .collect(),
            probe_bearing: (0..12).map(|i| f64::from(i) * 30.0).collect(),
            probe_gain: (0..12)
                .map(|i| {
                    let t = (f64::from(i) * 30.0).to_radians();
                    1.0 + 9.0 * (t.cos() * 0.5 + 0.5).powi(4) + 1.5 * (3.0 * t).cos().abs() + 0.6
                })
                .collect(),
            model_a: vec![8.0, 6.5, 7.0, 4.5, 9.0, 6.0],
            model_b: vec![5.5, 9.0, 4.5, 8.0, 5.0, 7.5],
        }
    }
}

/// Five-number summaries of five groups, as a host computes them.
fn summaries() -> [Vec<f64>; 5] {
    let centre = [4.0, 5.5, 3.2, 6.1, 4.8];
    let spread = [1.0, 1.6, 0.7, 1.2, 2.0];
    let at = |k: f64| -> Vec<f64> { centre.iter().zip(spread).map(|(c, s)| c + k * s).collect() };
    [at(-2.2), at(-0.7), at(0.0), at(0.8), at(2.4)]
}

/// Forty days of synthetic prices.
fn candles() -> [Vec<f64>; 5] {
    let (mut t, mut open, mut high, mut low, mut close) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut price = 100.0_f64;
    for day in 0..40 {
        let d = f64::from(day);
        let o = price;
        let c = o + 2.2 * (d * 0.7).sin() + 0.8 * (d * 0.23).cos();
        t.push(d);
        open.push(o);
        close.push(c);
        high.push(o.max(c) + 0.6 + 0.4 * (d * 1.3).sin().abs());
        low.push(o.min(c) - 0.6 - 0.4 * (d * 0.9).cos().abs());
        price = c;
    }
    [t, open, high, low, close]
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
            let height = (ui.available_height() - 24.0) / 4.0;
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
                        plot_ui.span(Span::new("settling", 12.0..=20.0));
                        plot_ui.hline(HLine::new("zero", 0.0).style(LineStyle::Dotted));
                        plot_ui.arrows(Arrows::new(
                            "peak",
                            data.arrow_from.as_slice(),
                            data.arrow_to.as_slice(),
                        ));
                        plot_ui.note(Note::new("first peak", [9.2, 0.92], "first peak"));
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
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.group(
                            MonotonicGroup::new("live", &source)
                                .revision(data.frame as u64)
                                .appended(&appended)
                                .line(MonotonicLine::new("signal")),
                        );
                    });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let [low, q1, median, q3, high] = &data.boxes;
                Plot::new("boxes")
                    .title("Box plots (host summaries)")
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.box_plot(
                            BoxPlot::new(
                                "groups",
                                low.as_slice(),
                                q1.as_slice(),
                                median.as_slice(),
                                q3.as_slice(),
                                high.as_slice(),
                            )
                            .categories(["A", "B", "C", "D", "E"]),
                        );
                    });
                let [t, open, high, low, close] = &data.candles;
                Plot::new("candles")
                    .title("Candles")
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.candles(Candles::new(
                            "price",
                            t.as_slice(),
                            open.as_slice(),
                            high.as_slice(),
                            low.as_slice(),
                            close.as_slice(),
                        ));
                    });
                Plot::new("band")
                    .title("Band")
                    .legend(Legend::default().position(Corner::LeftBottom))
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.band(Band::new(
                            "80% interval",
                            data.days.as_slice(),
                            data.lower.as_slice(),
                            data.upper.as_slice(),
                        ));
                        plot_ui.line(
                            Line::new("forecast", data.days.as_slice(), data.forecast.as_slice())
                                .width(2.0),
                        );
                    });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                PolarPlot::new("polar")
                    .title("Polar")
                    .skip_inner_radius_labels(3)
                    .legend(Legend::default())
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |plot_ui| {
                        plot_ui.line(
                            Line::new("gain [dBi]", data.bearing.as_slice(), data.gain.as_slice())
                                .width(2.0)
                                .fill(0.0),
                        );
                        plot_ui.points(
                            Points::new(
                                "measured",
                                data.probe_bearing.as_slice(),
                                data.probe_gain.as_slice(),
                            )
                            .radius(3.5),
                        );
                    });
                RadarChart::new("radar")
                    .title("Radar")
                    // Between Range and Cost, where both polygons stay
                    // inside the 6 ring.
                    .radius_label_angle(-60.0)
                    .skip_inner_radius_labels(3)
                    .categories(["Speed", "Power", "Range", "Cost", "Comfort", "Safety"])
                    .range(0.0..=10.0)
                    .legend(Legend::default())
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |radar| {
                        radar.polygon(RadarPolygon::new("Model A", data.model_a.as_slice()));
                        radar.polygon(RadarPolygon::new("Model B", data.model_b.as_slice()));
                    });
                PieChart::new("pie")
                    .title("Sunburst")
                    .donut(0.3)
                    .width(width)
                    .height(height)
                    .style(style.clone())
                    .show(ui, |pie| {
                        pie.slice(
                            Slice::new("Compute", 42.0)
                                .children([Slice::new("GPU", 30.0), Slice::new("CPU", 12.0)]),
                        );
                        pie.slice(
                            Slice::new("Storage", 28.0)
                                .children([Slice::new("SSD", 18.0), Slice::new("HDD", 10.0)]),
                        );
                        pie.slice(Slice::new("Network", 18.0));
                        pie.slice(Slice::new("Other", 12.0));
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
            .with_inner_size([1320.0, 1400.0])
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

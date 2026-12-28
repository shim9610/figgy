//! What egui_figure draws inside egui, in one eframe window: lines and
//! areas with annotations, points with error bars, bars, a histogram of
//! host-binned data, a heatmap, box plots of host summaries, candlesticks
//! (20,000, summarised by the widget at the panel's size),
//! a band, a live plot filling up to 100 million samples, a polar plot, a radar chart,
//! a sunburst, and 3D surfaces, lines and points.
//!
//! Run with:
//! `cargo run -p egui_figure --example gallery`
//!
//! `-- --capture <dir>` takes the window's own screenshots
//! (`ViewportCommand::Screenshot`) in dark and light, writes
//! `egui-gallery-dark.png` and `egui-gallery-light.png` to `<dir>`, and
//! quits. Under a virtual display: `xvfb-run -s "-screen 0 1400x1850x24"
//! cargo run -p egui_figure --example gallery -- --capture <dir>`.
//!
//! The live plot's host keeps up to `--samples` samples (default 100M,
//! 400 MB), filled in chunks of `--chunk` a frame and drawn while they
//! arrive, then takes `--rate` live samples a second (default 1M); its
//! title shows the samples kept, host memory and the GPU pool.
//!
//! The window asks for 1320 x 1760 points; on a shorter screen each cell
//! keeps at least 300 x 300 points and the page scrolls.
//!
//! `-- --scroll` draws the same plots at a fixed size inside a scroll area
//! that fills a smaller window, so scrolling cuts them at the window's
//! edges: `cargo run -p egui_figure --example gallery -- --scroll`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "support/retained.rs"]
mod retained;

use egui_figure::{
    Arrows, Band, BarChart, BoxPlot, Candles, Corner, FiggyContext, FiggyOptions, FiggyStyle,
    HLine, Heatmap, Histogram, Legend, Line, LineStyle, MonotonicLine, MonotonicPlot, Note, Plot,
    Points, Span,
};
use egui_figure::{
    Line3D, PieChart, Plot3D, Points3D, PolarPlot, Projection3d, RadarChart, RadarPolygon, Slice,
    Surface,
};
use retained::Retained;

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
    live: Retained<1>,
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
    /// A terrain grid, one column of heights per x, with a trail over it.
    grid: Vec<f64>,
    terrain: Vec<Vec<f64>>,
    trail: [Vec<f64>; 3],
    /// A point cloud: three clusters.
    cloud: [Vec<f64>; 3],
    /// A wave surface.
    wave: Vec<Vec<f64>>,
}

impl Data {
    fn new(sizes: (usize, usize, f64)) -> Self {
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
        let live = Retained::new(sizes.0, sizes.1, sizes.2);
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
            grid: (0..40).map(|i| f64::from(i) / 39.0 * 6.0 - 3.0).collect(),
            terrain: (0..40)
                .map(|i| {
                    let x = f64::from(i) / 39.0 * 6.0 - 3.0;
                    (0..40)
                        .map(|j| {
                            let y = f64::from(j) / 39.0 * 6.0 - 3.0;
                            terrain(x, y)
                        })
                        .collect()
                })
                .collect(),
            trail: {
                let t: Vec<f64> = (0..60).map(|i| f64::from(i) / 59.0).collect();
                let x: Vec<f64> = t.iter().map(|t| -2.4 + 4.4 * t).collect();
                let y: Vec<f64> = t
                    .iter()
                    .map(|t| -1.8 + 2.6 * t + 0.8 * (6.0 * t).sin())
                    .collect();
                let z = x
                    .iter()
                    .zip(&y)
                    .map(|(x, y)| terrain(*x, *y) + 0.05)
                    .collect();
                [x, y, z]
            },
            cloud: {
                let centers = [[-1.0, -1.0, 0.5], [1.2, 0.4, 1.8], [-0.2, 1.4, 3.0]];
                let mut out = [Vec::new(), Vec::new(), Vec::new()];
                for i in 0..360 {
                    let c = centers[i % 3];
                    let f = i as f64;
                    let jitter =
                        |k: f64| ((f * 12.9898 + k * 78.233).sin() * 43758.5453).fract() - 0.5;
                    for axis in 0..3 {
                        out[axis].push(c[axis] + 0.9 * jitter(axis as f64 + 1.0));
                    }
                }
                out
            },
            wave: (0..40)
                .map(|i| {
                    let x = f64::from(i) / 39.0 * 6.0 - 3.0;
                    (0..40)
                        .map(|j| {
                            let y = f64::from(j) / 39.0 * 6.0 - 3.0;
                            let r = (x * x + y * y).sqrt();
                            (2.0 * r).cos() * (-0.25 * r).exp()
                        })
                        .collect()
                })
                .collect(),
        }
    }
}

/// A terrain's height: two hills and a valley.
fn terrain(x: f64, y: f64) -> f64 {
    let hill =
        |cx: f64, cy: f64, h: f64, w: f64| h * (-((x - cx).powi(2) + (y - cy).powi(2)) / w).exp();
    hill(-1.0, -0.6, 1.6, 1.4) + hill(1.4, 1.0, 1.1, 0.9) - hill(0.6, -1.6, 0.5, 0.8)
}

/// Five-number summaries of five groups, as a host computes them.
fn summaries() -> [Vec<f64>; 5] {
    let centre = [4.0, 5.5, 3.2, 6.1, 4.8];
    let spread = [1.0, 1.6, 0.7, 1.2, 2.0];
    let at = |k: f64| -> Vec<f64> { centre.iter().zip(spread).map(|(c, s)| c + k * s).collect() };
    [at(-2.2), at(-0.7), at(0.0), at(0.8), at(2.4)]
}

/// The candles the gallery draws: enough that at a panel's width they draw
/// narrower than about 3 px, so the widget summarises them.
const CANDLES: usize = 20_000;

/// [`CANDLES`] periods of synthetic prices: a random walk with a slow swing.
fn candles() -> [Vec<f64>; 5] {
    let mut t = Vec::with_capacity(CANDLES);
    let mut open = Vec::with_capacity(CANDLES);
    let mut high = Vec::with_capacity(CANDLES);
    let mut low = Vec::with_capacity(CANDLES);
    let mut close = Vec::with_capacity(CANDLES);
    // murmur3's 32-bit finaliser of the period and a stream, in 0..1:
    // noise without a random number crate.
    let noise = |i: usize, stream: u32| {
        let fmix = |mut h: u32| {
            h ^= h >> 16;
            h = h.wrapping_mul(0x85EB_CA6B);
            h ^= h >> 13;
            h = h.wrapping_mul(0xC2B2_AE35);
            h ^ (h >> 16)
        };
        f64::from(fmix(i as u32 ^ fmix(stream ^ 0x9E37_79B9)) >> 8) / 16_777_216.0
    };
    // A multiplicative walk (log returns), so a price stays positive, with
    // a weak pull back towards 100 and a slow swing: it wanders over the
    // 20,000 periods without drifting away.
    let mut log_price = 100.0_f64.ln();
    for i in 0..CANDLES {
        let d = i as f64;
        let o = log_price.exp();
        log_price += (noise(i, 1) - 0.5) * 0.016 + 0.0004 * (d * 0.002).sin()
            - 0.002 * (log_price - 100.0_f64.ln());
        let c = log_price.exp();
        t.push(d);
        open.push(o);
        close.push(c);
        high.push(o.max(c) * (1.0 + 0.005 * noise(i, 2)));
        low.push(o.min(c) * (1.0 - 0.005 * noise(i, 3)));
    }
    [t, open, high, low, close]
}

struct Gallery {
    data: Data,
    dark: bool,
    capture: Option<std::path::PathBuf>,
    /// The plots at a fixed size inside a scroll area that fills the window.
    scroll: bool,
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
        data.live.step(ui.input(|input| f64::from(input.stable_dt)));
        let data = &*data;
        let scroll = self.scroll;
        let capturing = self.capture.is_some();
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("egui_figure gallery");
                ui.checkbox(&mut self.dark, "Dark");
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            // Five rows fill the window, each cell no smaller than
            // `MIN_CELL`: a polar, radar, pie or 3D plot gives its labels a
            // fixed band first and needs the rest for its circle or box. A
            // window too small for that (a screen shorter than 1760 points
            // shrinks it) scrolls. With `--scroll` the plots keep a fixed
            // size, larger than the window holds, inside a scroll area that
            // fills it: scrolling cuts them at its edges.
            const MIN_CELL: f32 = 300.0;
            let (width, height) = if scroll {
                (560.0, 420.0)
            } else {
                (
                    ((ui.available_width() - 16.0) / 3.0).max(MIN_CELL),
                    ((ui.available_height() - 48.0) / 5.0).max(MIN_CELL),
                )
            };
            let rows = |ui: &mut egui::Ui| {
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
                    let live = &data.live;
                    let gpu = FiggyContext::get(ui.ctx())
                        .and_then(|figgy| figgy.gpu_memory_bytes().ok())
                        .unwrap_or(0);
                    MonotonicPlot::new("live")
                        .title(format!(
                            "Live: {:.0}M of {:.0}M samples, host {:.0} MiB, GPU {:.0} MiB",
                            live.len() as f64 / 1e6,
                            live.target as f64 / 1e6,
                            live.host_bytes() as f64 / 1048576.0,
                            gpu as f64 / 1048576.0
                        ))
                        .width(width)
                        .height(height)
                        .style(style.clone())
                        .show(ui, |plot_ui| {
                            plot_ui.group(live.group("live").line(MonotonicLine::new("signal")));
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
                    // Summarised at this size (the legend names the
                    // period); zoom in for single candles. Room above the
                    // highest high keeps the legend off the candles.
                    let top = high.iter().copied().fold(f64::MIN, f64::max);
                    let bottom = low.iter().copied().fold(f64::MAX, f64::min);
                    Plot::new("candles")
                        .title("Candles: 20,000, summarised; zoom in for single candles")
                        .legend(Legend::default().position(Corner::LeftTop))
                        .include_y(top + 0.3 * (top - bottom))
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
                                Line::new(
                                    "forecast",
                                    data.days.as_slice(),
                                    data.forecast.as_slice(),
                                )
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
                                Line::new(
                                    "gain [dBi]",
                                    data.bearing.as_slice(),
                                    data.gain.as_slice(),
                                )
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
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    Plot3D::new("terrain")
                        .title("3D surface (publication look)")
                        .publication(true)
                        .azimuth(-58.0)
                        .elevation(28.0)
                        .distance(2.6)
                        .width(width)
                        .height(height)
                        .style(style.clone())
                        .show(ui, |plot| {
                            plot.surface(
                                Surface::new(
                                    "terrain",
                                    data.grid.as_slice(),
                                    data.grid.as_slice(),
                                    data.terrain.iter().map(Vec::as_slice),
                                )
                                .contours((-4..=16).map(|k| f64::from(k) * 0.1)),
                            );
                            let [x, y, z] = &data.trail;
                            plot.line(
                                Line3D::new("trail", x.as_slice(), y.as_slice(), z.as_slice())
                                    .color(egui::Color32::from_rgb(230, 60, 60))
                                    .width(2.5),
                            );
                        });
                    let [cx, cy, cz] = &data.cloud;
                    Plot3D::new("cloud")
                        .title("3D points, coloured by height")
                        .azimuth(-40.0)
                        .width(width)
                        .height(height)
                        .style(style.clone())
                        .show(ui, |plot| {
                            plot.points(
                                Points3D::new(
                                    "samples",
                                    cx.as_slice(),
                                    cy.as_slice(),
                                    cz.as_slice(),
                                )
                                .radius(3.0)
                                .color_by_z(true)
                                .colormap(egui_figure::ColorMap::Viridis),
                            );
                        });
                    Plot3D::new("wave")
                        .title("Perspective wireframe")
                        .projection(Projection3d::Perspective)
                        .elevation(35.0)
                        .distance(2.4)
                        .width(width)
                        .height(height)
                        .style(style.clone())
                        .show(ui, |plot| {
                            plot.surface(
                                Surface::new(
                                    "wave",
                                    data.grid.as_slice(),
                                    data.grid.as_slice(),
                                    data.wave.iter().map(Vec::as_slice),
                                )
                                .colormap(egui_figure::ColorMap::Magma)
                                .wireframe(true),
                            );
                        });
                });
            };
            if scroll {
                let mut area = egui::ScrollArea::both().auto_shrink(false);
                if capturing {
                    // A capture shows the plots cut at the top and left.
                    area = area.scroll_offset(egui::vec2(260.0, 180.0));
                }
                area.show(ui, rows);
            } else {
                // The rows fit, or keep their floor and scroll.
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, rows);
            }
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
    let scroll = args.iter().any(|arg| arg == "--scroll");
    let value = |flag: &str| {
        args.iter()
            .position(|arg| arg == flag)
            .and_then(|at| args.get(at + 1))
            .and_then(|value| value.parse::<f64>().ok())
    };
    let sizes = (
        value("--samples").map_or(100_000_000, |v| v as usize),
        value("--chunk").map_or(10_000_000, |v| v as usize),
        value("--rate").unwrap_or(1_000_000.0),
    );
    let size = if scroll {
        [1100.0, 800.0]
    } else {
        [1320.0, 1760.0]
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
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
                    data: Data::new(sizes),
                    dark: true,
                    capture,
                    scroll,
                    frames: 0,
                    written: Arc::default(),
                },
            }))
        }),
    )
}

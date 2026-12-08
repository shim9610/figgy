//! Realtime benchmark of the general `Plot` items: data that is rewritten
//! or appended every frame, drawn by `egui_figure::Plot` and, where it has
//! the item, by egui_plot on the same data.
//!
//! Scenarios (`--scenario`):
//!
//! - `scatter`: `--n` points, all rewritten every frame (`Points`).
//! - `line`: a line with non-uniform x. `--mode append` grows it from
//!   `--n` by `--step` points per frame; `--mode slide` keeps a window of
//!   `--n` that moves by `--step` points per frame (`Line`).
//! - `bars`: `--n` bars whose values change every frame (`BarChart`).
//! - `heatmap`: an `--n` × `--n` field rewritten every frame (`Heatmap`).
//! - `candles`: `--n` candles, one appended per frame (`Candles`).
//! - `polar`: a signal's level by bearing in `--n` bins, rewritten every
//!   frame on a `PolarPlot`: a filled `Line` with `Points` on the three
//!   strongest sources, or, with `--mode rose`, a rose of `--n` bars
//!   (`BarChart`). egui_plot has no polar plot.
//!
//! Each case runs in its own process, so the peak memory it reports is its
//! own, and prints one line of results:
//!
//! ```sh
//! cargo run --release -p egui_figure --example realtime_bench -- \
//!     --scenario scatter --n 100000 --frames 120
//! cargo run --release -p egui_figure --example realtime_bench -- \
//!     --scenario scatter --n 100000 --frames 20 --case egui_plot
//! cargo run --release -p egui_figure --example realtime_bench -- \
//!     --scenario scatter --n 100000 --frames 120 --static
//! ```
//!
//! `--static` draws the same data without changing it, the frame an idle
//! plot costs. `--png <path>` saves the last frame.
//!
//! Those runs are headless, on the adapter egui_kittest picks: a software
//! adapter where there is one (lavapipe, WARP), so they do not measure a
//! machine's GPU. Two windowed modes do, on the adapter eframe picks, with
//! vsync off, on any platform:
//!
//! - `--demo` opens one scenario in a window. The top bar shows the
//!   adapter and backend, the scenario and size, and the median and p95
//!   frame time and the median upload time over the last 120 frames. Tab,
//!   or the button, switches between `Plot` and egui_plot on the same data
//!   where egui_plot has the item.
//! - `--report` runs every scenario and size for both plots in one window
//!   and writes a Markdown table to `realtime_report.md` (`--out <path>`
//!   for another file), printing its name at the end. Each row is up to
//!   `--frames` changing frames (or as many as fit in 15 seconds) and then
//!   idle frames.
//!
//! figgy keeps a context's columns in one GPU buffer, so the data a plot
//! can hold is bounded by the device's `max_storage_buffer_binding_size`
//! and `max_buffer_size`. The windowed modes ask the device for the
//! adapter's own limits; `--default-limits` keeps eframe's (wgpu's
//! defaults, 128 MiB: a line of 8.3M points). A plot that cannot upload
//! draws nothing and reports it in `PlotResponse::error`, which every mode
//! here prints, and the windows show in red.
//!
//! A windowed frame time is the time from one frame's start to the next,
//! less the host's own update of its data. Peak memory is read from
//! `/proc/self/status` and printed as `n/a` where there is none.
//!
//! What is measured, per frame, after three settling frames:
//!
//! - `frame`: egui's pass, the plot's work, the GPU's work and the readback
//!   of the frame together, as in `monotonic_bench`. The host's own rewrite
//!   of its data runs before the clock starts.
//! - `ui`: the egui pass alone. `Plot::show` uploads the changed columns
//!   inside it.
//! - `upload`: from the plot's first look at an item's column to the end of
//!   the last column's write into the renderer's staging buffer. It covers
//!   every `upsert_column` call of the frame but the last one's commit,
//!   which touches no data. The host's sources are wrapped to take the
//!   times ([`Timed`]); neither the widget nor the renderer is changed.
//! - `write`: the part of `upload` inside `ColumnSource::write_pairs`, the
//!   copy of the values and their statistics.
//!
//! egui_plot is a dev-dependency of this example only.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Instant;

use egui_figure::{
    BarChart, Candles, ColumnLanes, ColumnPairWriter, ColumnSource, FiggyContext, FiggyOptions,
    Heatmap, Line, Plot, Points, PolarPlot,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Scatter,
    Line,
    Bars,
    Heatmap,
    Candles,
    Polar,
}

impl Scenario {
    fn name(self) -> &'static str {
        match self {
            Self::Scatter => "scatter",
            Self::Line => "line",
            Self::Bars => "bars",
            Self::Heatmap => "heatmap",
            Self::Candles => "candles",
            Self::Polar => "polar",
        }
    }
}

#[derive(Clone)]
struct Args {
    case: String,
    scenario: Scenario,
    n: usize,
    step: usize,
    slide: bool,
    rose: bool,
    frames: usize,
    fixed: bool,
    demo: bool,
    report: bool,
    /// The report's file.
    out: String,
    /// The host keeps its data in both plots' forms, so a demo can switch.
    both: bool,
    /// The windowed modes keep eframe's default device limits.
    default_limits: bool,
    /// Where to save the last measured frame, to look at what was drawn.
    png: Option<String>,
}

fn args() -> Args {
    let mut args = Args {
        case: "figure".to_owned(),
        scenario: Scenario::Scatter,
        n: 0,
        step: 100,
        slide: false,
        rose: false,
        frames: 120,
        fixed: false,
        demo: false,
        report: false,
        out: "realtime_report.md".to_owned(),
        both: false,
        default_limits: false,
        png: None,
    };
    let list: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while let Some(flag) = list.get(i) {
        let value = list.get(i + 1).cloned().unwrap_or_default();
        match flag.as_str() {
            "--case" => args.case = value,
            "--scenario" => {
                args.scenario = match value.as_str() {
                    "line" => Scenario::Line,
                    "bars" => Scenario::Bars,
                    "heatmap" => Scenario::Heatmap,
                    "candles" => Scenario::Candles,
                    "polar" => Scenario::Polar,
                    _ => Scenario::Scatter,
                }
            }
            "--n" => args.n = value.parse().unwrap_or(args.n),
            "--step" => args.step = value.parse().unwrap_or(args.step),
            "--mode" => {
                args.slide = value == "slide";
                args.rose = value == "rose";
            }
            "--frames" => args.frames = value.parse().unwrap_or(args.frames),
            "--png" => args.png = Some(value),
            "--out" => args.out = value,
            "--default-limits" => {
                args.default_limits = true;
                i += 1;
                continue;
            }
            "--report" => {
                args.report = true;
                i += 1;
                continue;
            }
            "--static" => {
                args.fixed = true;
                i += 1;
                continue;
            }
            "--demo" => {
                args.demo = true;
                i += 1;
                continue;
            }
            _ => {}
        }
        i += 2;
    }
    if args.n == 0 {
        args.n = match args.scenario {
            Scenario::Scatter | Scenario::Line => 100_000,
            Scenario::Bars => 10_000,
            Scenario::Heatmap => 256,
            Scenario::Candles => 1_000,
            Scenario::Polar => 360,
        };
    }
    args
}

/// The times of one frame's column uploads, taken by the [`Timed`] sources.
#[derive(Default)]
struct Probe {
    /// Set once the frame's items are built: a look at a column from here
    /// on is the plot's.
    armed: Cell<bool>,
    first_look: Cell<Option<Instant>>,
    last_write: Cell<Option<Instant>>,
    write_seconds: Cell<f64>,
}

impl Probe {
    fn reset(&self) {
        self.armed.set(false);
        self.first_look.set(None);
        self.last_write.set(None);
        self.write_seconds.set(0.0);
    }

    fn arm(&self) {
        self.armed.set(true);
    }

    fn timed<'a, S: ColumnSource + ?Sized>(&'a self, source: &'a S) -> Timed<'a, S> {
        Timed {
            source,
            probe: self,
        }
    }

    /// The frame's upload and write times, in ms: zero when no column was
    /// written.
    fn times(&self) -> (f64, f64) {
        match (self.first_look.get(), self.last_write.get()) {
            (Some(first), Some(last)) => (
                last.duration_since(first).as_secs_f64() * 1e3,
                self.write_seconds.get() * 1e3,
            ),
            _ => (0.0, 0.0),
        }
    }
}

/// A host column that reports when the plot reads it.
struct Timed<'a, S: ColumnSource + ?Sized> {
    source: &'a S,
    probe: &'a Probe,
}

impl<S: ColumnSource + ?Sized> ColumnSource for Timed<'_, S> {
    fn len(&self) -> usize {
        if self.probe.armed.get() && self.probe.first_look.get().is_none() {
            self.probe.first_look.set(Some(Instant::now()));
        }
        self.source.len()
    }

    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        let start = Instant::now();
        self.source.write_pairs(dst);
        let end = Instant::now();
        self.probe
            .write_seconds
            .set(self.probe.write_seconds.get() + end.duration_since(start).as_secs_f64());
        self.probe.last_write.set(Some(end));
    }

    fn lanes(&self) -> ColumnLanes {
        self.source.lanes()
    }
}

/// A value in `0..1` from an index and a stream number: repeatable noise for
/// the synthetic data, a different sequence per stream.
fn unit(index: usize, stream: u32) -> f32 {
    let mut hash = (index as u32 ^ stream.wrapping_mul(0x9E37_79B1)).wrapping_mul(0x85EB_CA77);
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(0xC2B2_AE3D);
    hash ^= hash >> 13;
    (hash >> 8) as f32 / 16_777_216.0
}

/// A triangle wave of period 1 in `0..1`.
fn wave(phase: f32) -> f32 {
    2.0 * (phase.fract() - 0.5).abs()
}

/// The host's data for one scenario. A case fills only the form its plot
/// takes: `f32` (and `f64` x) columns for figgy, egui_plot's own types for
/// egui_plot.
enum Host {
    Scatter {
        x: Vec<f32>,
        y: Vec<f32>,
        points: Vec<egui_plot::PlotPoint>,
    },
    /// The window and the points still to come, in one buffer.
    Line {
        x: Vec<f64>,
        y: Vec<f32>,
        points: Vec<egui_plot::PlotPoint>,
        window: usize,
        step: usize,
        slide: bool,
    },
    Bars {
        values: Vec<f32>,
    },
    /// `field` holds the columns one after another, as figgy takes them;
    /// `rows` holds the rows one after another, as egui_plot takes them.
    Heatmap {
        side: usize,
        x: Vec<f32>,
        y: Vec<f32>,
        field: Vec<f32>,
        rows: Vec<f64>,
    },
    /// The candles shown and the candles still to come.
    Candles {
        x: Vec<f64>,
        open: Vec<f32>,
        high: Vec<f32>,
        low: Vec<f32>,
        close: Vec<f32>,
        shown: usize,
    },
    /// A level per bearing bin, and the bearing and level of the three
    /// sources, which the host knows.
    Polar {
        bearing: Vec<f32>,
        level: Vec<f32>,
        source_bearing: [f32; 3],
        source_level: [f32; 3],
        rose: bool,
    },
}

struct Bench {
    host: Host,
    figure: bool,
    /// The frames of appended data the buffers hold; an append starts over
    /// after them.
    capacity: usize,
    frame: usize,
    revision: u64,
    probe: Probe,
    /// What the plot's last frame reported in `PlotResponse::error`.
    error: RefCell<Option<String>>,
    /// Whether an error was printed.
    reported: Cell<bool>,
}

impl Bench {
    /// Keeps the frame's error, and prints the first one: a plot that
    /// draws nothing says why.
    fn note(&self, error: Option<String>) {
        if let Some(error) = &error
            && !self.reported.replace(true)
        {
            eprintln!("{}: {error}", self.describe());
        }
        *self.error.borrow_mut() = error;
    }

    fn new(args: &Args, capacity: usize) -> Self {
        let figure = args.case != "egui_plot";
        // The forms the host keeps: its plot's, or both.
        let (for_figure, for_egui_plot) = (figure || args.both, !figure || args.both);
        let n = args.n;
        let host = match args.scenario {
            Scenario::Scatter => Host::Scatter {
                x: vec![0.0; if for_figure { n } else { 0 }],
                y: vec![0.0; if for_figure { n } else { 0 }],
                points: vec![
                    egui_plot::PlotPoint::new(0.0, 0.0);
                    if for_egui_plot { n } else { 0 }
                ],
            },
            Scenario::Line => {
                let total = n + capacity * args.step;
                let mut at = 0.0_f64;
                let mut x = Vec::new();
                let mut y = Vec::new();
                let mut points = Vec::new();
                for i in 0..total {
                    // Non-uniform x: a step of 0.5 to 1.5.
                    at += 0.5 + f64::from(unit(i, 7));
                    let value =
                        (at * 2e-3).sin() + 0.3 * (at * 0.15).sin() + 0.2 * f64::from(unit(i, 9));
                    if for_figure {
                        x.push(at);
                        y.push(value as f32);
                    }
                    if for_egui_plot {
                        points.push(egui_plot::PlotPoint::new(at, value));
                    }
                }
                Host::Line {
                    x,
                    y,
                    points,
                    window: n,
                    step: args.step,
                    slide: args.slide,
                }
            }
            Scenario::Bars => Host::Bars {
                values: vec![0.0; n],
            },
            Scenario::Heatmap => Host::Heatmap {
                side: n,
                x: (0..n).map(|i| i as f32).collect(),
                y: (0..n).map(|i| i as f32).collect(),
                field: vec![0.0; if for_figure { n * n } else { 0 }],
                rows: vec![0.0; if for_egui_plot { n * n } else { 0 }],
            },
            Scenario::Candles => {
                let total = n + capacity;
                let mut price = 100.0_f32;
                let (mut open, mut high, mut low, mut close) =
                    (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                for i in 0..total {
                    let from = price;
                    price += unit(i, 11) - 0.5;
                    open.push(from);
                    close.push(price);
                    high.push(from.max(price) + 0.4 * unit(i, 12));
                    low.push(from.min(price) - 0.4 * unit(i, 13));
                }
                Host::Candles {
                    x: (0..total).map(|i| i as f64).collect(),
                    open,
                    high,
                    low,
                    close,
                    shown: n,
                }
            }
            Scenario::Polar => Host::Polar {
                bearing: (0..n).map(|i| i as f32 * 360.0 / n as f32).collect(),
                level: vec![0.0; n],
                source_bearing: [0.0; 3],
                source_level: [0.0; 3],
                rose: args.rose,
            },
        };
        let mut bench = Self {
            host,
            figure,
            capacity,
            frame: 0,
            revision: 0,
            probe: Probe::default(),
            error: RefCell::new(None),
            reported: Cell::new(false),
        };
        bench.rewrite();
        bench
    }

    /// The bytes of the host's own data.
    fn bytes(&self) -> u64 {
        fn of<T>(list: &[T]) -> usize {
            std::mem::size_of_val(list)
        }
        (match &self.host {
            Host::Scatter { x, y, points } => of(x) + of(y) + of(points),
            Host::Line { x, y, points, .. } => of(x) + of(y) + of(points),
            Host::Bars { values } => of(values),
            Host::Heatmap {
                x, y, field, rows, ..
            } => of(x) + of(y) + of(field) + of(rows),
            Host::Candles {
                x,
                open,
                high,
                low,
                close,
                ..
            } => of(x) + of(open) + of(high) + of(low) + of(close),
            Host::Polar { bearing, level, .. } => of(bearing) + of(level),
        }) as u64
    }

    /// The host's update of one frame: every value written again, or the
    /// next points taken from the buffer.
    fn advance(&mut self) {
        self.frame += 1;
        if self.frame > self.capacity {
            self.frame = 0;
        }
        self.revision += 1;
        self.rewrite();
    }

    fn rewrite(&mut self) {
        let t = self.frame as f32 * 0.02;
        match &mut self.host {
            Host::Scatter { x, y, points } => {
                let place = |i: usize| {
                    (
                        unit(i, 1) + 0.05 * wave(t + unit(i, 3)),
                        unit(i, 2) + 0.05 * wave(1.3 * t + unit(i, 4)),
                    )
                };
                for (i, (x, y)) in x.iter_mut().zip(y.iter_mut()).enumerate() {
                    (*x, *y) = place(i);
                }
                for (i, point) in points.iter_mut().enumerate() {
                    let (x, y) = place(i);
                    *point = egui_plot::PlotPoint::new(x, y);
                }
            }
            Host::Bars { values } => {
                for (i, value) in values.iter_mut().enumerate() {
                    *value = 0.2 + wave(t + i as f32 * 0.013) + 0.2 * unit(i, 5);
                }
            }
            Host::Heatmap {
                side, field, rows, ..
            } => {
                let side = *side;
                let shift = self.frame as f32 * 0.01;
                let cell = |column: usize, row: usize| {
                    wave(shift + column as f32 / side as f32)
                        + wave(1.7 * shift + row as f32 / side as f32)
                };
                for (column, values) in field.chunks_mut(side.max(1)).enumerate() {
                    for (row, value) in values.iter_mut().enumerate() {
                        *value = cell(column, row);
                    }
                }
                for (row, values) in rows.chunks_mut(side.max(1)).enumerate() {
                    for (column, value) in values.iter_mut().enumerate() {
                        *value = f64::from(cell(column, row));
                    }
                }
            }
            Host::Polar {
                level,
                source_bearing,
                source_level,
                ..
            } => {
                // Three sources drifting around the turn over a noise
                // floor; each is a lobe an eighth of a turn wide.
                let bins = level.len();
                let turn = self.frame as f32 * 0.002;
                let sources = [
                    ((0.10 + turn).fract(), 1.0),
                    ((0.45 + 1.0 - (1.7 * turn).fract()).fract(), 0.7),
                    ((0.80 + 0.4 * turn).fract(), 0.5),
                ];
                for (i, level) in level.iter_mut().enumerate() {
                    let at = i as f32 / bins as f32;
                    let floor = 0.1 + 0.05 * unit(i + self.frame * bins, 6);
                    *level = sources.iter().fold(floor, |sum, (centre, strength)| {
                        let apart = (at - centre).abs();
                        let apart = apart.min(1.0 - apart);
                        let lobe = (1.0 - 16.0 * apart).max(0.0);
                        sum + strength * lobe * lobe
                    });
                }
                for (slot, (centre, _)) in sources.iter().enumerate() {
                    let bin = ((centre * bins as f32) as usize).min(bins.saturating_sub(1));
                    source_bearing[slot] = bin as f32 * 360.0 / bins as f32;
                    source_level[slot] = level.get(bin).copied().unwrap_or(0.0);
                }
            }
            Host::Line { .. } | Host::Candles { .. } => {}
        }
    }

    /// The points a line shows this frame.
    fn line_range(&self, window: usize, step: usize, slide: bool) -> std::ops::Range<usize> {
        let end = window + self.frame * step;
        if slide { end - window..end } else { 0..end }
    }

    fn describe(&self) -> String {
        match &self.host {
            Host::Scatter { x, points, .. } => {
                format!(
                    "{} points, all rewritten every frame",
                    x.len().max(points.len())
                )
            }
            Host::Line {
                window,
                step,
                slide,
                ..
            } => {
                let range = self.line_range(*window, *step, *slide);
                format!(
                    "a line of {} points, {step} new per frame ({})",
                    range.len(),
                    if *slide { "sliding window" } else { "growing" }
                )
            }
            Host::Bars { values } => format!("{} bars, all changing every frame", values.len()),
            Host::Heatmap { side, .. } => {
                format!("a {side} x {side} heatmap, rewritten every frame")
            }
            Host::Candles { shown, .. } => {
                format!("{} candles, one new per frame", shown + self.frame)
            }
            Host::Polar { level, rose, .. } => format!(
                "a level by bearing in {} bins ({}), rewritten every frame",
                level.len(),
                if *rose { "rose" } else { "line" }
            ),
        }
    }
}

fn show(ui: &mut egui::Ui, bench: &Bench) {
    if bench.figure {
        show_figure(ui, bench);
    } else {
        show_egui_plot(ui, bench);
    }
}

fn show_figure(ui: &mut egui::Ui, bench: &Bench) {
    let probe = &bench.probe;
    let revision = bench.revision;
    let plot = Plot::new("bench");
    let error;
    match &bench.host {
        Host::Scatter { x, y, .. } => {
            let (x, y) = (probe.timed(x.as_slice()), probe.timed(y.as_slice()));
            error = plot
                .show(ui, |plot_ui| {
                    plot_ui.points(Points::new("cloud", &x, &y).radius(2.0).revision(revision));
                    probe.arm();
                })
                .error;
        }
        Host::Line {
            x,
            y,
            window,
            step,
            slide,
            ..
        } => {
            let range = bench.line_range(*window, *step, *slide);
            let (x, y) = (probe.timed(&x[range.clone()]), probe.timed(&y[range]));
            error = plot
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new("signal", &x, &y).revision(revision));
                    probe.arm();
                })
                .error;
        }
        Host::Bars { values } => {
            let values = probe.timed(values.as_slice());
            error = plot
                .show(ui, |plot_ui| {
                    plot_ui.bar_chart(BarChart::new("levels", &values).revision(revision));
                    probe.arm();
                })
                .error;
        }
        Host::Heatmap {
            side, x, y, field, ..
        } => {
            let (x, y) = (probe.timed(x.as_slice()), probe.timed(y.as_slice()));
            let columns: Vec<Timed<'_, [f32]>> = field
                .chunks((*side).max(1))
                .map(|column| probe.timed(column))
                .collect();
            error = plot
                .show(ui, |plot_ui| {
                    plot_ui
                        .heatmap(Heatmap::new("field", &x, &y, columns.iter()).revision(revision));
                    probe.arm();
                })
                .error;
        }
        Host::Candles {
            x,
            open,
            high,
            low,
            close,
            shown,
        } => {
            let end = shown + bench.frame;
            let x = probe.timed(&x[..end]);
            let open = probe.timed(&open[..end]);
            let high = probe.timed(&high[..end]);
            let low = probe.timed(&low[..end]);
            let close = probe.timed(&close[..end]);
            error = plot
                .show(ui, |plot_ui| {
                    plot_ui.candles(
                        Candles::new("price", &x, &open, &high, &low, &close).revision(revision),
                    );
                    probe.arm();
                })
                .error;
        }
        Host::Polar {
            bearing,
            level,
            source_bearing,
            source_level,
            rose,
        } => {
            // North at the top, bearings clockwise.
            let polar = PolarPlot::new("bench").zero_angle(90.0).clockwise(true);
            let level = probe.timed(level.as_slice());
            if *rose {
                error = polar
                    .show(ui, |plot_ui| {
                        plot_ui.bar_chart(BarChart::new("level", &level).revision(revision));
                        probe.arm();
                    })
                    .error;
            } else {
                let bearing = probe.timed(bearing.as_slice());
                let source_bearing = probe.timed(source_bearing.as_slice());
                let source_level = probe.timed(source_level.as_slice());
                error = polar
                    .show(ui, |plot_ui| {
                        plot_ui.line(
                            Line::new("level", &bearing, &level)
                                .fill(0.0)
                                .revision(revision),
                        );
                        plot_ui.points(
                            Points::new("sources", &source_bearing, &source_level)
                                .radius(5.0)
                                .revision(revision),
                        );
                        probe.arm();
                    })
                    .error;
            }
        }
    }
    bench.note(error.map(|error| error.to_string()));
}

/// egui_plot's frame on the same data. Its `BarChart` and `Heatmap` take
/// their data by value, so the host builds a list for them every frame;
/// that is part of the frame. It has no candle item.
fn show_egui_plot(ui: &mut egui::Ui, bench: &Bench) {
    bench.note(None);
    let plot = egui_plot::Plot::new("bench");
    match &bench.host {
        Host::Scatter { points, .. } => {
            plot.show(ui, |plot_ui| {
                plot_ui.points(
                    egui_plot::Points::new("cloud", egui_plot::PlotPoints::Borrowed(points))
                        .radius(2.0),
                );
            });
        }
        Host::Line {
            points,
            window,
            step,
            slide,
            ..
        } => {
            let points = &points[bench.line_range(*window, *step, *slide)];
            plot.show(ui, |plot_ui| {
                plot_ui.line(egui_plot::Line::new(
                    "signal",
                    egui_plot::PlotPoints::Borrowed(points),
                ));
            });
        }
        Host::Bars { values } => {
            let bars = values
                .iter()
                .enumerate()
                .map(|(i, value)| egui_plot::Bar::new(i as f64, f64::from(*value)))
                .collect();
            plot.show(ui, |plot_ui| {
                plot_ui.bar_chart(egui_plot::BarChart::new("levels", bars));
            });
        }
        Host::Heatmap { side, rows, .. } => {
            let heatmap = egui_plot::Heatmap::new(rows.clone(), *side).show_labels(false);
            plot.show(ui, |plot_ui| plot_ui.heatmap(heatmap));
        }
        Host::Candles { .. } => {
            ui.label("egui_plot has no candle item");
        }
        Host::Polar { .. } => {
            ui.label("egui_plot has no polar plot");
        }
    }
}

/// Resident memory and its peak, in bytes (Linux `/proc/self/status`);
/// `None` where there is no such file.
fn memory() -> Option<(u64, u64)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let field = |name: &str| {
        status
            .lines()
            .find(|line| line.starts_with(name))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|kb| kb.parse::<u64>().ok())
            .map(|kb| kb * 1024)
    };
    Some((field("VmRSS:")?, field("VmHWM:")?))
}

/// Whether egui_plot has the scenario's item.
fn egui_plot_has(scenario: Scenario) -> bool {
    !matches!(scenario, Scenario::Candles | Scenario::Polar)
}

/// The median and the 95th percentile of `values`, which it sorts.
fn median_p95(values: &mut [f64]) -> (f64, f64) {
    values.sort_by(f64::total_cmp);
    let Some(last) = values.len().checked_sub(1) else {
        return (f64::NAN, f64::NAN);
    };
    let at = |p: f64| values[((last as f64 * p).round() as usize).min(last)];
    (at(0.5), at(0.95))
}

/// One frame's times, in ms.
#[derive(Clone, Copy, Default)]
struct FrameTimes {
    frame: f64,
    ui: f64,
    upload: f64,
    write: f64,
}

struct Measured {
    first: FrameTimes,
    frames: Vec<FrameTimes>,
    gpu: u64,
    adapter: String,
    error: Option<String>,
}

/// Renders the first frame, three settling frames and `args.frames`
/// measured ones headlessly.
fn run(args: &Args, bench: Bench) -> Measured {
    use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
    let render_state =
        create_render_state(default_wgpu_setup(), egui_wgpu::RendererOptions::default());
    let adapter = render_state.adapter.get_info().name;
    let installed = render_state.clone();
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1280.0, 720.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, bench: &mut Bench| {
                // An egui_plot case runs without figgy, so its memory is
                // egui_plot's alone.
                if bench.figure
                    && FiggyContext::get(ui.ctx()).is_none()
                    && let Err(error) =
                        FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                {
                    eprintln!("figgy: {error}");
                }
                egui::CentralPanel::default().show(ui, |ui| show(ui, bench));
            },
            bench,
        );
    let frame = |harness: &mut egui_kittest::Harness<'_, Bench>| {
        harness.state().probe.reset();
        let start = Instant::now();
        harness.step();
        let ui = start.elapsed().as_secs_f64() * 1e3;
        if let Err(error) = harness.render() {
            eprintln!("render: {error}");
        }
        let (upload, write) = harness.state().probe.times();
        FrameTimes {
            frame: start.elapsed().as_secs_f64() * 1e3,
            ui,
            upload,
            write,
        }
    };
    let first = frame(&mut harness);
    let advance = |harness: &mut egui_kittest::Harness<'_, Bench>| {
        if !args.fixed {
            harness.state_mut().advance();
        }
    };
    // Three frames to settle: pipelines, and the first replacement of each
    // column.
    for _ in 0..3 {
        advance(&mut harness);
        frame(&mut harness);
    }
    let mut frames = Vec::with_capacity(args.frames);
    for _ in 0..args.frames {
        advance(&mut harness);
        frames.push(frame(&mut harness));
    }
    if let Some(path) = &args.png {
        match harness.render() {
            Ok(image) => {
                if let Err(error) = image.save(path) {
                    eprintln!("{path}: {error}");
                }
            }
            Err(error) => eprintln!("render: {error}"),
        }
    }
    let gpu = FiggyContext::get(&harness.ctx)
        .and_then(|figgy| figgy.gpu_memory_bytes().ok())
        .unwrap_or(0);
    let error = harness.state().error.borrow().clone();
    Measured {
        first,
        frames,
        gpu,
        adapter,
        error,
    }
}

fn main() {
    let args = args();
    if args.report {
        report(&args);
        return;
    }
    if args.demo {
        demo(&args);
        return;
    }
    if args.case == "egui_plot" && !egui_plot_has(args.scenario) {
        eprintln!("egui_plot has no candle item and no polar plot");
        return;
    }
    let before = memory();
    let bench = Bench::new(&args, args.frames + 3);
    let host = bench.bytes();
    let measured = run(&args, bench);
    let after = memory();
    let column = |pick: fn(&FrameTimes) -> f64| {
        let mut values: Vec<f64> = measured.frames.iter().map(pick).collect();
        median_p95(&mut values)
    };
    let (frame, frame_p95) = column(|times| times.frame);
    let (ui, _) = column(|times| times.ui);
    let (upload, upload_p95) = column(|times| times.upload);
    let (write, _) = column(|times| times.write);
    let mib = |bytes: u64| format!("{:.1}", bytes as f64 / (1024.0 * 1024.0));
    let (rss, peak, beyond) = match (before, after) {
        (Some((before, _)), Some((rss, peak))) => (
            mib(rss),
            mib(peak),
            mib(peak.saturating_sub(host).saturating_sub(before)),
        ),
        _ => ("n/a".to_owned(), "n/a".to_owned(), "n/a".to_owned()),
    };
    println!(
        "case={} scenario={} n={} step={} mode={} update={} frames={} adapter=\"{}\" first_ms={:.1} median_ms={:.2} p95_ms={:.2} ui_ms={:.2} upload_ms={:.2} upload_p95_ms={:.2} write_ms={:.2} rest_ms={:.2} host_mib={} rss_mib={} peak_rss_mib={} beyond_host_peak_mib={} gpu_figure_mib={} error=\"{}\"",
        args.case,
        args.scenario.name(),
        args.n,
        args.step,
        mode_name(&args),
        if args.fixed { "none" } else { "every_frame" },
        measured.frames.len(),
        measured.adapter,
        measured.first.frame,
        frame,
        frame_p95,
        ui,
        upload,
        upload_p95,
        write,
        frame - upload,
        mib(host),
        rss,
        peak,
        beyond,
        mib(measured.gpu),
        measured.error.as_deref().unwrap_or("none"),
    );
}

fn mode_name(args: &Args) -> &'static str {
    match args.scenario {
        Scenario::Line if args.slide => "slide",
        Scenario::Line => "append",
        Scenario::Polar if args.rose => "rose",
        Scenario::Polar => "line",
        _ => "-",
    }
}

/// The frames a window's statistics cover.
const WINDOW: usize = 120;

/// A scenario running in a window: the host's update, the plot, and the
/// times of the last [`WINDOW`] frames.
struct Live {
    bench: Bench,
    fixed: bool,
    last: Option<Instant>,
    /// The host's update time inside the frame that `last` started.
    host_ms: f64,
    frames: VecDeque<f64>,
    uploads: VecDeque<f64>,
}

impl Live {
    fn new(bench: Bench, fixed: bool) -> Self {
        Self {
            bench,
            fixed,
            last: None,
            host_ms: 0.0,
            frames: VecDeque::with_capacity(WINDOW),
            uploads: VecDeque::with_capacity(WINDOW),
        }
    }

    fn clear(&mut self) {
        self.last = None;
        self.frames.clear();
        self.uploads.clear();
    }

    /// Starts a frame: records the last frame's times, then runs the
    /// host's update. A frame time is the time from the last frame's start
    /// to this one's, less the host's update in between.
    fn begin_frame(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.last {
            let keep = |list: &mut VecDeque<f64>, value: f64| {
                if list.len() == WINDOW {
                    list.pop_front();
                }
                list.push_back(value);
            };
            keep(
                &mut self.frames,
                (now - last).as_secs_f64() * 1e3 - self.host_ms,
            );
            keep(&mut self.uploads, self.bench.probe.times().0);
        }
        self.last = Some(now);
        self.bench.probe.reset();
        self.host_ms = 0.0;
        if !self.fixed {
            self.bench.advance();
            self.host_ms = now.elapsed().as_secs_f64() * 1e3;
        }
    }

    /// The median and p95 frame time and the median upload time of the
    /// frames kept.
    fn times(&self) -> (f64, f64, f64) {
        let mut frames: Vec<f64> = self.frames.iter().copied().collect();
        let mut uploads: Vec<f64> = self.uploads.iter().copied().collect();
        let (median, p95) = median_p95(&mut frames);
        (median, p95, median_p95(&mut uploads).0)
    }
}

/// The adapter a window draws on, as the top bar and the report name it.
fn adapter_name(cc: &eframe::CreationContext<'_>) -> String {
    cc.wgpu_render_state.as_ref().map_or_else(
        || "no wgpu adapter".to_owned(),
        |state| {
            let info = state.adapter.get_info();
            // The pool's ceiling: the smaller of the two limits.
            let limits = state.device.limits();
            let pool = limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size);
            format!(
                "{} ({:?}, {:?}, {} {}), column pool up to {} MiB",
                info.name,
                info.backend,
                info.device_type,
                info.driver,
                info.driver_info,
                pool / (1024 * 1024),
            )
        },
    )
}

fn install(cc: &eframe::CreationContext<'_>) {
    eprintln!("adapter: {}", adapter_name(cc));
    if let Some(render_state) = cc.wgpu_render_state.as_ref()
        && let Err(error) =
            FiggyContext::install(&cc.egui_ctx, render_state, FiggyOptions::default())
    {
        eprintln!("figgy: {error}");
    }
}

/// A 1280×720 window on eframe's wgpu renderer with vsync off, so a frame
/// is not held to the display's refresh.
fn window(title: String, default_limits: bool) -> eframe::NativeOptions {
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 720.0])
            .with_title(title),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    options.wgpu_options.surface.present_mode = wgpu::PresentMode::AutoNoVsync;
    // figgy keeps every column of a context in one buffer, bound as one
    // storage binding, so the pool holds what the device's
    // `max_storage_buffer_binding_size` and `max_buffer_size` allow. eframe
    // asks for wgpu's defaults, 128 MiB and 256 MiB: 16.7M values, a line
    // of 8.3M points. Ask for what the adapter has instead.
    if !default_limits
        && let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup
    {
        let base = setup.device_descriptor.clone();
        setup.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = base(adapter);
            let adapter = adapter.limits();
            let limits = &mut descriptor.required_limits;
            limits.max_storage_buffer_binding_size = adapter.max_storage_buffer_binding_size;
            limits.max_buffer_size = adapter.max_buffer_size;
            descriptor
        });
    }
    options
}

/// The interactive demo: the scenario in a window, updating every frame.
fn demo(args: &Args) {
    struct App {
        live: Live,
        adapter: String,
        can_switch: bool,
    }
    impl eframe::App for App {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            self.live.begin_frame();
            let (median, p95, upload) = self.live.times();
            let mut switch = self.can_switch && ui.input(|input| input.key_pressed(egui::Key::Tab));
            egui::Panel::top("status").show(ui, |ui| {
                ui.label(format!("{}, vsync off", self.adapter));
                if let Some(error) = self.live.bench.error.borrow().as_ref() {
                    ui.colored_label(egui::Color32::RED, format!("Plot error: {error}"));
                }
                ui.horizontal(|ui| {
                    let plot = if self.live.bench.figure {
                        "egui_figure"
                    } else {
                        "egui_plot"
                    };
                    ui.label(format!(
                        "{plot}: {}. Last {} frames: median {median:.2} ms, p95 {p95:.2} ms, column upload {upload:.2} ms, host's own update {:.2} ms",
                        self.live.bench.describe(),
                        self.live.frames.len(),
                        self.live.host_ms,
                    ));
                    if self.can_switch {
                        let other = if self.live.bench.figure {
                            "egui_plot"
                        } else {
                            "egui_figure"
                        };
                        switch |= ui.button(format!("Switch to {other} (Tab)")).clicked();
                    }
                });
            });
            egui::CentralPanel::default().show(ui, |ui| show(ui, &self.live.bench));
            if switch {
                self.live.bench.figure = !self.live.bench.figure;
                self.live.clear();
            }
            ui.ctx().request_repaint();
        }
    }
    // The appended scenarios hold this many frames of data and start over
    // after them.
    let capacity = 20_000;
    let can_switch = egui_plot_has(args.scenario);
    let mut args = args.clone();
    args.both = can_switch;
    if !can_switch {
        args.case = "figure".to_owned();
    }
    let live = Live::new(Bench::new(&args, capacity), args.fixed);
    let result = eframe::run_native(
        "egui_figure realtime demo",
        window(
            format!("egui_figure realtime: {}", args.scenario.name()),
            args.default_limits,
        ),
        Box::new(move |cc| {
            install(cc);
            Ok(Box::new(App {
                live,
                adapter: adapter_name(cc),
                can_switch,
            }))
        }),
    );
    if let Err(error) = result {
        eprintln!("eframe: {error}");
    }
}

/// One row of the report: a scenario at a size on one plot.
struct Row {
    args: Args,
    /// Why the row is not run, where it is not.
    skipped: Option<&'static str>,
    frames: usize,
    median: f64,
    p95: f64,
    upload: f64,
    idle: f64,
    gpu: Option<u64>,
    /// The plot's error, where it reported one.
    error: Option<String>,
}

/// Every scenario and size, on `Plot` and then on egui_plot where it has
/// the item.
fn report_rows(args: &Args) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut add = |scenario: Scenario, n: usize, slide: bool, rose: bool| {
        for case in ["figure", "egui_plot"] {
            if case == "egui_plot" && !egui_plot_has(scenario) {
                continue;
            }
            // Headless on lavapipe, egui_plot's 2048² heatmap asks for a
            // 336 MB vertex buffer and wgpu's validation panics.
            let skipped = (case == "egui_plot" && scenario == Scenario::Heatmap && n > 1024)
                .then_some("not run: its vertex buffer is over wgpu's 256 MiB default limit");
            let mut args = args.clone();
            args.case = case.to_owned();
            (args.scenario, args.n, args.slide, args.rose) = (scenario, n, slide, rose);
            (args.both, args.fixed) = (false, false);
            rows.push(Row {
                args,
                skipped,
                frames: 0,
                median: f64::NAN,
                p95: f64::NAN,
                upload: f64::NAN,
                idle: f64::NAN,
                gpu: None,
                error: None,
            });
        }
    };
    for n in [10_000, 100_000, 1_000_000] {
        add(Scenario::Scatter, n, false, false);
    }
    for slide in [false, true] {
        for n in [10_000, 100_000, 1_000_000] {
            add(Scenario::Line, n, slide, false);
        }
    }
    for n in [100, 10_000] {
        add(Scenario::Bars, n, false, false);
    }
    for n in [256, 1024, 2048] {
        add(Scenario::Heatmap, n, false, false);
    }
    for n in [1_000, 100_000] {
        add(Scenario::Candles, n, false, false);
    }
    for rose in [false, true] {
        for n in [36, 360, 3600] {
            add(Scenario::Polar, n, false, rose);
        }
    }
    rows
}

/// The report as Markdown: what was measured on, then one row per case.
fn report_text(header: &str, rows: &[Row]) -> String {
    let mut text = format!(
        "{header}\n\n| Scenario | Size | Plot | Frames | Median frame | p95 frame | Column upload (median) | Idle frame (median) | figgy GPU memory |\n|---|---|---|---|---|---|---|---|---|\n"
    );
    let ms = |value: f64| {
        if value.is_nan() {
            "–".to_owned()
        } else {
            format!("{value:.2} ms")
        }
    };
    for row in rows {
        let scenario = match mode_name(&row.args) {
            "-" => row.args.scenario.name().to_owned(),
            mode => format!("{} ({mode})", row.args.scenario.name()),
        };
        let size = if row.args.scenario == Scenario::Heatmap {
            format!("{0}×{0}", row.args.n)
        } else {
            row.args.n.to_string()
        };
        let figure = row.args.case != "egui_plot";
        let plot = if figure { "`Plot`" } else { "egui_plot" };
        if let Some(why) = row.skipped {
            text += &format!("| {scenario} | {size} | {plot} | {why} | | | | | |\n");
            continue;
        }
        if let Some(error) = &row.error {
            let error = error.replace('|', "/").replace('\n', " ");
            text += &format!("| {scenario} | {size} | {plot} | error: {error} | | | | | |\n");
            continue;
        }
        if row.frames == 0 {
            text += &format!("| {scenario} | {size} | {plot} | not reached | | | | | |\n");
            continue;
        }
        text += &format!(
            "| {scenario} | {size} | {plot} | {} | {} | {} | {} | {} | {} |\n",
            row.frames,
            ms(row.median),
            ms(row.p95),
            if figure {
                ms(row.upload)
            } else {
                "–".to_owned()
            },
            ms(row.idle),
            row.gpu.map_or_else(
                || "–".to_owned(),
                |bytes| format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
            ),
        );
    }
    text
}

/// Runs every row in one window and writes the table to `args.out`, after
/// every row and at the end.
fn report(args: &Args) {
    /// Frames drawn before a row's measured frames: pipelines, and the
    /// first replacement of each column.
    const SETTLE: usize = 5;
    /// Idle frames skipped, then measured.
    const IDLE: (usize, usize) = (3, 30);
    /// The longest a row's changing frames may take, in seconds.
    const LIMIT: f64 = 15.0;
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Phase {
        Settle,
        Change,
        Idle,
    }
    struct App {
        rows: Vec<Row>,
        index: usize,
        live: Option<Live>,
        phase: Phase,
        /// Frames drawn in the phase, and when it started.
        drawn: usize,
        since: Instant,
        frames: usize,
        header: String,
        adapter: String,
        out: String,
        done: bool,
        closing: bool,
    }
    impl App {
        fn write(&self) {
            if let Err(error) = std::fs::write(&self.out, report_text(&self.header, &self.rows)) {
                eprintln!("{}: {error}", self.out);
            }
        }

        /// Starts the next row that runs, forgetting the last row's plot.
        fn start(&mut self, ctx: &egui::Context) {
            if let Some(figgy) = FiggyContext::get(ctx) {
                for id in [Plot::new("bench").id(), PolarPlot::new("bench").id()] {
                    if let Err(error) = figgy.forget(id) {
                        eprintln!("figgy: {error}");
                    }
                }
            }
            self.live = None;
            while self
                .rows
                .get(self.index)
                .is_some_and(|row| row.skipped.is_some())
            {
                self.index += 1;
            }
            let Some(row) = self.rows.get(self.index) else {
                self.done = true;
                return;
            };
            self.live = Some(Live::new(
                Bench::new(&row.args, self.frames + SETTLE),
                false,
            ));
            self.phase = Phase::Settle;
            self.drawn = 0;
        }

        /// Moves through the row's phases as their frames are drawn.
        fn step(&mut self, ctx: &egui::Context) {
            let Some(live) = self.live.as_mut() else {
                return;
            };
            self.drawn += 1;
            match self.phase {
                Phase::Settle if self.drawn > SETTLE => {
                    live.clear();
                    (self.phase, self.drawn, self.since) = (Phase::Change, 0, Instant::now());
                }
                Phase::Change
                    if self.drawn > self.frames
                        || (self.drawn > 3 && self.since.elapsed().as_secs_f64() > LIMIT) =>
                {
                    let (median, p95, upload) = live.times();
                    let row = &mut self.rows[self.index];
                    (row.frames, row.median, row.p95, row.upload) =
                        (live.frames.len(), median, p95, upload);
                    row.error = live.bench.error.borrow().clone();
                    row.gpu = FiggyContext::get(ctx)
                        .filter(|_| live.bench.figure)
                        .and_then(|figgy| figgy.gpu_memory_bytes().ok());
                    live.fixed = true;
                    (self.phase, self.drawn) = (Phase::Idle, 0);
                }
                Phase::Idle if self.drawn == IDLE.0 => live.clear(),
                Phase::Idle if self.drawn > IDLE.0 + IDLE.1 => {
                    self.rows[self.index].idle = live.times().0;
                    self.write();
                    self.index += 1;
                    self.start(ctx);
                }
                _ => {}
            }
        }
    }
    impl eframe::App for App {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            if self.done {
                // The window may draw again before it closes.
                if !std::mem::replace(&mut self.closing, true) {
                    self.write();
                    println!("report written to {}", self.out);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                return;
            }
            if self.live.is_none() {
                // The first frame: the window's size in pixels is known.
                let size = ctx.content_rect().size() * ctx.pixels_per_point();
                self.header = format!(
                    "Adapter: {}. Window: {:.0}×{:.0} px at {} pixels per point, vsync off. Build: {}. OS: {}. Up to {} changing frames per row (or {LIMIT} s), then {} idle frames. A frame time is the time from one frame's start to the next, less the host's own update. figgy GPU memory is the renderer's count when the row ended; all rows share one renderer, whose column pool grows and does not shrink.",
                    self.adapter,
                    size.x,
                    size.y,
                    ctx.pixels_per_point(),
                    if cfg!(debug_assertions) {
                        "debug"
                    } else {
                        "release"
                    },
                    std::env::consts::OS,
                    self.frames,
                    IDLE.1,
                );
                self.start(&ctx);
            }
            if let Some(live) = self.live.as_mut() {
                live.begin_frame();
                let row = &self.rows[self.index];
                egui::Panel::top("status").show(ui, |ui| {
                    ui.label(format!(
                        "Row {} of {}: {} on {}",
                        self.index + 1,
                        self.rows.len(),
                        live.bench.describe(),
                        if row.args.case == "egui_plot" {
                            "egui_plot"
                        } else {
                            "egui_figure"
                        },
                    ));
                });
                if let Some(error) = live.bench.error.borrow().as_ref() {
                    egui::Panel::top("error").show(ui, |ui| {
                        ui.colored_label(egui::Color32::RED, format!("Plot error: {error}"));
                    });
                }
                egui::CentralPanel::default().show(ui, |ui| show(ui, &live.bench));
            }
            self.step(&ctx);
            ctx.request_repaint();
        }
    }
    let rows = report_rows(args);
    let (frames, out) = (args.frames.max(4), args.out.clone());
    let result = eframe::run_native(
        "egui_figure realtime report",
        window(
            "egui_figure realtime report".to_owned(),
            args.default_limits,
        ),
        Box::new(move |cc| {
            install(cc);
            Ok(Box::new(App {
                rows,
                index: 0,
                live: None,
                phase: Phase::Settle,
                drawn: 0,
                since: Instant::now(),
                frames,
                header: String::new(),
                adapter: adapter_name(cc),
                out,
                done: false,
                closing: false,
            }))
        }),
    );
    if let Err(error) = result {
        eprintln!("eframe: {error}");
    }
}

//! Benchmark of the general `Plot` items, drawn by `egui_figure` and, where
//! it has the item, by egui_plot on the same data.
//!
//! A row is a scenario (`--scenario`, what is drawn), a size (`--n`) and a
//! drive (`--drive`, what changes from frame to frame).
//!
//! Scenarios:
//!
//! - `scatter`: `--n` points (`Points`).
//! - `line`: a line of `--n` points with non-uniform x (`Line`).
//! - `bars`: `--n` bars (`BarChart`).
//! - `heatmap`: an `--n` × `--n` field (`Heatmap`).
//! - `candles`: `--n` candles (`Candles`). egui_plot has no candle item.
//! - `polar`: a spectrum around the circle in `--n` bins on a `PolarPlot`,
//!   as a filled `Line` or, with `--mode rose`, as a rose of bars
//!   (`BarChart`). egui_plot has no polar plot.
//! - `monotonic`: a window of `--n` samples on a `MonotonicPlot`, the
//!   widget for a growing series.
//!
//! Drives:
//!
//! - `idle`: nothing changes.
//! - `pan`, `zoom-x`, `zoom`: the data is fixed and the view moves every
//!   frame, by the scroll and zoom input a user would give (so the plot's
//!   bounds are manual): an x pan, an x-only zoom, a zoom of both axes.
//! - `hover`: the data is fixed and the pointer moves over the plot every
//!   frame.
//! - `select`: the data is fixed; a click selects a point and the right
//!   arrow key steps the selection every frame (`Plot` only).
//! - `resize`: the data is fixed and the plot's rect changes every frame.
//! - `trickle`: three values change ten times a second while the plot is
//!   drawn every frame, as a dashboard does.
//! - `rewrite` (the default): the data changes every frame. Every value is
//!   written again; a `line` grows by `--step` points (`--mode append`) or
//!   slides by them (`--mode slide`), `candles` gain one candle, and a
//!   `monotonic` window slides by `--step` samples.
//!
//! Each row runs in its own process and prints one line of results:
//!
//! ```sh
//! cargo run --release -p egui_figure --example realtime_bench -- \
//!     --scenario line --n 1000000 --drive pan --frames 120
//! cargo run --release -p egui_figure --example realtime_bench -- \
//!     --scenario line --n 1000000 --drive pan --frames 20 --case egui_plot
//! ```
//!
//! That run is headless, on the adapter egui_kittest picks: a software
//! adapter where there is one (lavapipe, WARP), so it does not measure a
//! machine's GPU. `--png <path>` saves its last frame. Three windowed modes
//! draw on the adapter eframe picks, with vsync off, on any platform:
//!
//! - `--window` measures the row in a window and prints the same line.
//! - `--report` runs every row, each as a `--window` child process, and
//!   writes a Markdown report to `realtime_report.md` (`--out <path>` for
//!   another file), printing its name at the end. A row measures up to
//!   `--frames` frames or `--seconds` seconds (15 by default); a row that
//!   ends by a panic or runs far over its time is recorded as such, and the
//!   run goes on.
//! - `--demo` opens the row in a window and keeps it running. The top bar
//!   shows the adapter and the column pool's ceiling, the row, and the
//!   median and p95 frame time and the median upload time over the last
//!   120 frames. Tab, or the button, switches between `Plot` and egui_plot
//!   on the same data where egui_plot has the item; Space pauses and
//!   resumes the drive; D steps to the next drive. A demo's candles are
//!   summarised as the widget does by default (coarser periods once
//!   candles would draw narrower than about 3 px, the period in the
//!   legend, `price (64:1)`); `--no-summary` draws every candle. Measured
//!   rows draw every candle unless `--summary` is given.
//!
//! figgy keeps a context's columns in one GPU buffer, so the data a plot
//! can hold is bounded by the device's `max_storage_buffer_binding_size`
//! and `max_buffer_size`. The windowed modes ask the device for the
//! adapter's own limits; `--default-limits` keeps eframe's (wgpu's
//! defaults, 128 MiB: a line of 8.3M points). A plot that cannot upload
//! draws nothing and reports it in `PlotResponse::error`, which every mode
//! here prints, and the windows show in red.
//!
//! What a line holds:
//!
//! - `median_ms`, `p95_ms`: the frame time after the settling frames.
//!   Headless, a frame is egui's pass, the plot's work, the GPU's work and
//!   the readback together. In a window it is the time from one frame's
//!   start to the next. The host's own update of its data is left out of
//!   both.
//! - `changed_ms`: the median of the frames whose data changed.
//! - `upload_ms`: from the plot's first look at an item's column to the end
//!   of the last column's write into the renderer's staging buffer. It
//!   covers every `upsert_column` call of the frame but the last one's
//!   commit. The host's sources are wrapped to take the times ([`Timed`]);
//!   neither the widget nor the renderer is changed. `write_ms` is the part
//!   inside `ColumnSource::write_pairs`.
//! - `moved`, `hovered`, `selections`: the measured frames in which the
//!   plot's bounds changed, a hover pick was reported, and the selection
//!   changed: whether the drive did what it is named for.
//! - `peak_rss_mib`, `beyond_host_peak_mib`: peak resident memory, and the
//!   same less the host's data and the memory before the run, from
//!   `/proc/self/status`; `n/a` where there is none.
//!
//! egui_plot is a dev-dependency of this example only.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use egui_figure::{
    BarChart, Candles, ColumnLanes, ColumnPairWriter, ColumnSource, FiggyContext, FiggyOptions,
    Heatmap, Legend, Line, MonotonicGroup, MonotonicLine, MonotonicPlot, MonotonicSlices, Plot,
    Points, PolarPlot,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Scatter,
    Line,
    Bars,
    Heatmap,
    Candles,
    Polar,
    Monotonic,
}

impl Scenario {
    const ALL: [Self; 7] = [
        Self::Scatter,
        Self::Line,
        Self::Bars,
        Self::Heatmap,
        Self::Candles,
        Self::Polar,
        Self::Monotonic,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Scatter => "scatter",
            Self::Line => "line",
            Self::Bars => "bars",
            Self::Heatmap => "heatmap",
            Self::Candles => "candles",
            Self::Polar => "polar",
            Self::Monotonic => "monotonic",
        }
    }

    /// The item as the report names it.
    fn item(self) -> &'static str {
        match self {
            Self::Scatter => "`Points`",
            Self::Line => "`Line`",
            Self::Bars => "`BarChart`",
            Self::Heatmap => "`Heatmap`",
            Self::Candles => "`Candles`",
            Self::Polar => "`PolarPlot`",
            Self::Monotonic => "`MonotonicPlot`",
        }
    }

    /// Whether egui_plot has the scenario's item.
    fn in_egui_plot(self) -> bool {
        !matches!(self, Self::Candles | Self::Polar | Self::Monotonic)
    }
}

/// What changes from one frame to the next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Drive {
    Rewrite,
    Idle,
    Pan,
    ZoomX,
    Zoom,
    Hover,
    Select,
    Resize,
    Trickle,
}

impl Drive {
    const ALL: [Self; 9] = [
        Self::Rewrite,
        Self::Idle,
        Self::Pan,
        Self::ZoomX,
        Self::Zoom,
        Self::Hover,
        Self::Select,
        Self::Resize,
        Self::Trickle,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Rewrite => "rewrite",
            Self::Idle => "idle",
            Self::Pan => "pan",
            Self::ZoomX => "zoom-x",
            Self::Zoom => "zoom",
            Self::Hover => "hover",
            Self::Select => "select",
            Self::Resize => "resize",
            Self::Trickle => "trickle",
        }
    }

    /// Whether the drive applies: a monotonic plot is live or idle, only
    /// `Plot` has a selection, and a trickle needs single values to change.
    fn fits(self, scenario: Scenario, figure: bool) -> bool {
        match self {
            Self::Rewrite | Self::Idle => true,
            Self::Select => figure && !matches!(scenario, Scenario::Polar | Scenario::Monotonic),
            Self::Trickle => matches!(
                scenario,
                Scenario::Scatter | Scenario::Line | Scenario::Bars | Scenario::Candles
            ),
            _ => scenario != Scenario::Monotonic,
        }
    }
}

#[derive(Clone)]
struct Args {
    case: String,
    scenario: Scenario,
    drive: Drive,
    n: usize,
    step: usize,
    slide: bool,
    rose: bool,
    frames: usize,
    /// The longest a windowed row measures, in seconds.
    seconds: f64,
    demo: bool,
    report: bool,
    window: bool,
    /// The report's file.
    out: String,
    /// The host keeps its data in both plots' forms, so a demo can switch.
    both: bool,
    /// The windowed modes keep eframe's default device limits.
    default_limits: bool,
    /// Where to save the last measured frame, to look at what was drawn.
    png: Option<String>,
    /// Whether candles are summarised (`--summary`, `--no-summary`); by
    /// default a demo summarises, as the widget does, and a measured row
    /// draws every candle.
    summary: Option<bool>,
}

fn args() -> Args {
    let mut args = Args {
        case: "figure".to_owned(),
        scenario: Scenario::Scatter,
        drive: Drive::Rewrite,
        n: 0,
        step: 100,
        slide: false,
        rose: false,
        frames: 120,
        seconds: 15.0,
        demo: false,
        report: false,
        window: false,
        out: "realtime_report.md".to_owned(),
        both: false,
        default_limits: false,
        png: None,
        summary: None,
    };
    let list: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while let Some(flag) = list.get(i) {
        let value = list.get(i + 1).cloned().unwrap_or_default();
        let switch = match flag.as_str() {
            "--static" => {
                args.drive = Drive::Idle;
                true
            }
            "--demo" => {
                args.demo = true;
                true
            }
            "--report" => {
                args.report = true;
                true
            }
            "--window" => {
                args.window = true;
                true
            }
            "--default-limits" => {
                args.default_limits = true;
                true
            }
            "--summary" => {
                args.summary = Some(true);
                true
            }
            "--no-summary" => {
                args.summary = Some(false);
                true
            }
            _ => false,
        };
        if switch {
            i += 1;
            continue;
        }
        match flag.as_str() {
            "--case" => args.case = value,
            "--scenario" => {
                if let Some(scenario) = Scenario::ALL.iter().find(|s| s.name() == value) {
                    args.scenario = *scenario;
                } else {
                    eprintln!("unknown scenario {value}");
                }
            }
            "--drive" => {
                if let Some(drive) = Drive::ALL.iter().find(|d| d.name() == value) {
                    args.drive = *drive;
                } else {
                    eprintln!("unknown drive {value}");
                }
            }
            "--n" => args.n = value.parse().unwrap_or(args.n),
            "--step" => args.step = value.parse().unwrap_or(args.step),
            "--mode" => {
                args.slide = value == "slide";
                args.rose = value == "rose";
            }
            "--frames" => args.frames = value.parse().unwrap_or(args.frames),
            "--seconds" => args.seconds = value.parse().unwrap_or(args.seconds),
            "--png" => args.png = Some(value),
            "--out" => args.out = value,
            _ => {}
        }
        i += 2;
    }
    if args.n == 0 {
        args.n = match args.scenario {
            Scenario::Scatter | Scenario::Line | Scenario::Monotonic => 100_000,
            Scenario::Bars => 10_000,
            Scenario::Heatmap => 256,
            Scenario::Candles => 1_000,
            Scenario::Polar => 1_024,
        };
    }
    args
}

impl Args {
    fn figure(&self) -> bool {
        self.case != "egui_plot"
    }

    fn mode(&self) -> &'static str {
        match self.scenario {
            Scenario::Line if self.slide => "slide",
            Scenario::Line => "append",
            Scenario::Polar if self.rose => "rose",
            Scenario::Polar => "line",
            _ => "-",
        }
    }

    /// The row's arguments, for a child process.
    fn row(&self) -> Vec<String> {
        let mut list = vec![
            "--case".to_owned(),
            self.case.clone(),
            "--scenario".to_owned(),
            self.scenario.name().to_owned(),
            "--drive".to_owned(),
            self.drive.name().to_owned(),
            "--n".to_owned(),
            self.n.to_string(),
            "--step".to_owned(),
            self.step.to_string(),
            "--frames".to_owned(),
            self.frames.to_string(),
            "--seconds".to_owned(),
            self.seconds.to_string(),
        ];
        if self.mode() != "-" {
            list.push("--mode".to_owned());
            list.push(self.mode().to_owned());
        }
        if self.default_limits {
            list.push("--default-limits".to_owned());
        }
        list
    }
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
        open: Vec<f64>,
        high: Vec<f64>,
        low: Vec<f64>,
        close: Vec<f64>,
        shown: usize,
    },
    /// A level per bearing bin.
    Polar {
        bearing: Vec<f32>,
        level: Vec<f32>,
        rose: bool,
    },
    /// The window and the samples still to come, lent to the monotonic
    /// plot as slices.
    Monotonic {
        data: Vec<f32>,
        window: usize,
        step: usize,
    },
}

/// What the plot reported over the measured frames.
#[derive(Default)]
struct Seen {
    /// The frame's `PlotResponse::error`.
    error: RefCell<Option<String>>,
    /// Whether an error was printed.
    reported: Cell<bool>,
    /// The plot's rect and bounds (`[x0, x1, y0, y1]`) last frame.
    rect: Cell<Option<egui::Rect>>,
    bounds: Cell<Option<[f64; 4]>>,
    selected: RefCell<Option<String>>,
    /// Frames in which the bounds changed, a hover pick was reported, and
    /// the selection changed.
    moved: Cell<usize>,
    hovered: Cell<usize>,
    selections: Cell<usize>,
    /// The view is the user's: a zoom or pan put it there, so new data is
    /// not fitted until a double click returns it to the automatic bounds.
    manual: Cell<bool>,
}

impl Seen {
    /// Starts the counts over.
    fn count(&self) {
        self.moved.set(0);
        self.hovered.set(0);
        self.selections.set(0);
    }

    fn bounds(&self, bounds: Option<[f64; 4]>) {
        if bounds.is_some() && self.bounds.get().is_some() && bounds != self.bounds.get() {
            self.moved.set(self.moved.get() + 1);
        }
        if bounds.is_some() {
            self.bounds.set(bounds);
        }
    }
}

struct Bench {
    host: Host,
    figure: bool,
    /// Candles are summarised into coarser periods, with the period in the
    /// legend.
    summary: bool,
    drive: Drive,
    /// The frames of appended data the buffers hold; an append starts over
    /// after them.
    capacity: usize,
    /// Frames shown, and frames of appended data taken.
    frame: usize,
    grown: usize,
    revision: u64,
    /// Whether the last update changed the data.
    changed: bool,
    probe: Probe,
    seen: Seen,
}

impl Bench {
    fn new(args: &Args, capacity: usize) -> Self {
        let figure = args.figure();
        // The forms the host keeps: its plot's, or both.
        let (for_figure, for_egui_plot) = (figure || args.both, !figure || args.both);
        // Only a rewrite takes appended data.
        let capacity = if args.drive == Drive::Rewrite {
            capacity
        } else {
            0
        };
        let n = args.n;
        let signal = |at: f64, i: usize| {
            (at * 2e-3).sin() + 0.3 * (at * 0.15).sin() + 0.2 * f64::from(unit(i, 9))
        };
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
                let mut x = Vec::with_capacity(if for_figure { total } else { 0 });
                let mut y = Vec::with_capacity(if for_figure { total } else { 0 });
                let mut points = Vec::with_capacity(if for_egui_plot { total } else { 0 });
                for i in 0..total {
                    // Non-uniform x: a step of 0.5 to 1.5.
                    at += 0.5 + f64::from(unit(i, 7));
                    let value = signal(at, i);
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
                let mut price = 100.0_f64;
                let mut open = Vec::with_capacity(total);
                let mut high = Vec::with_capacity(total);
                let mut low = Vec::with_capacity(total);
                let mut close = Vec::with_capacity(total);
                for i in 0..total {
                    let from = price;
                    price += f64::from(unit(i, 11)) - 0.5;
                    open.push(from);
                    close.push(price);
                    high.push(from.max(price) + 0.4 * f64::from(unit(i, 12)));
                    low.push(from.min(price) - 0.4 * f64::from(unit(i, 13)));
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
                rose: args.rose,
            },
            Scenario::Monotonic => Host::Monotonic {
                data: (0..n + capacity * args.step)
                    .map(|i| signal(i as f64, i) as f32)
                    .collect(),
                window: n,
                step: args.step,
            },
        };
        let mut bench = Self {
            host,
            figure,
            summary: args.summary.unwrap_or(args.demo),
            drive: args.drive,
            capacity,
            frame: 0,
            grown: 0,
            revision: 0,
            changed: false,
            probe: Probe::default(),
            seen: Seen::default(),
        };
        // A spectrum settles over a few frames.
        for _ in 0..if args.scenario == Scenario::Polar {
            30
        } else {
            1
        } {
            bench.rewrite();
        }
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
            Host::Monotonic { data, .. } => of(data),
        }) as u64
    }

    /// The host's update of one frame, by the drive.
    fn advance(&mut self) {
        self.frame += 1;
        self.changed = false;
        match self.drive {
            Drive::Rewrite => {
                self.grown += 1;
                if self.grown > self.capacity {
                    self.grown = 0;
                }
                self.rewrite();
                self.revision += 1;
                self.changed = true;
            }
            // Ten times a second at 60 frames a second.
            Drive::Trickle if self.frame.is_multiple_of(6) => {
                self.trickle();
                self.revision += 1;
                self.changed = true;
            }
            _ => {}
        }
    }

    /// Every value written again.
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
            Host::Polar { level, .. } => {
                // A spectrum: three peaks drifting around the circle over a
                // noise floor, each bin easing towards its new level.
                let bins = level.len();
                let turn = self.frame as f32 * 0.004;
                let peaks = [
                    ((0.10 + turn).fract(), 1.0, 30.0),
                    ((0.45 + 1.0 - (1.7 * turn).fract()).fract(), 0.7, 18.0),
                    ((0.80 + 0.4 * turn).fract(), 0.5, 45.0),
                ];
                for (i, level) in level.iter_mut().enumerate() {
                    let at = i as f32 / bins as f32;
                    let floor = 0.08 + 0.10 * unit(i + self.frame * bins, 6);
                    let target = peaks
                        .iter()
                        .fold(floor, |sum, (centre, strength, sharpness)| {
                            let apart = (at - centre).abs();
                            let apart = (apart.min(1.0 - apart) * sharpness).min(8.0);
                            let beat = 0.8 + 0.2 * wave(7.0 * turn + centre);
                            sum + strength * beat / (1.0 + apart * apart)
                        });
                    *level += 0.35 * (target - *level);
                }
            }
            Host::Line { .. } | Host::Candles { .. } | Host::Monotonic { .. } => {}
        }
    }

    /// Three values written again: the newest of a line or of the candles,
    /// three anywhere of a scatter or of the bars.
    fn trickle(&mut self) {
        let t = self.frame as f32 * 0.02;
        match &mut self.host {
            Host::Scatter { x, y, points } => {
                let n = x.len().max(points.len()).max(1);
                for k in 0..3 {
                    let i = (self.frame * 7919 + k * 104_729) % n;
                    let (px, py) = (unit(i + self.frame, 1), unit(i + self.frame, 2));
                    if let (Some(x), Some(y)) = (x.get_mut(i), y.get_mut(i)) {
                        (*x, *y) = (px, py);
                    }
                    if let Some(point) = points.get_mut(i) {
                        *point = egui_plot::PlotPoint::new(px, py);
                    }
                }
            }
            Host::Line { y, points, .. } => {
                let n = y.len().max(points.len());
                for i in n.saturating_sub(3)..n {
                    let value = 0.5 * wave(t + i as f32 * 0.3);
                    if let Some(y) = y.get_mut(i) {
                        *y = value;
                    }
                    if let Some(point) = points.get_mut(i) {
                        point.y = f64::from(value);
                    }
                }
            }
            Host::Bars { values } => {
                let n = values.len().max(1);
                for k in 0..3 {
                    let i = (self.frame * 7919 + k * 104_729) % n;
                    if let Some(value) = values.get_mut(i) {
                        *value = 0.2 + wave(t + i as f32 * 0.013);
                    }
                }
            }
            Host::Candles {
                open,
                high,
                low,
                close,
                ..
            } => {
                // The newest candle moves, as a live one does.
                if let (Some(open), Some(high), Some(low), Some(close)) = (
                    open.last(),
                    high.last_mut(),
                    low.last_mut(),
                    close.last_mut(),
                ) {
                    *close = open + f64::from(wave(t)) - 0.5;
                    *high = open.max(*close) + 0.2;
                    *low = open.min(*close) - 0.2;
                }
            }
            Host::Heatmap { .. } | Host::Polar { .. } | Host::Monotonic { .. } => {}
        }
    }

    /// The points a line shows this frame.
    fn line_range(&self, window: usize, step: usize, slide: bool) -> std::ops::Range<usize> {
        let end = window + self.grown * step;
        if slide { end - window..end } else { 0..end }
    }

    /// A data point near the middle of the data, to click on.
    fn middle(&self) -> Option<[f64; 2]> {
        match &self.host {
            Host::Scatter { x, y, .. } => {
                let i = x.len() / 2;
                Some([f64::from(*x.get(i)?), f64::from(*y.get(i)?)])
            }
            Host::Line {
                x,
                y,
                window,
                step,
                slide,
                ..
            } => {
                let range = self.line_range(*window, *step, *slide);
                let i = range.start + range.len() / 2;
                Some([*x.get(i)?, f64::from(*y.get(i)?)])
            }
            Host::Bars { values } => {
                let i = values.len() / 2;
                Some([i as f64, f64::from(*values.get(i)?) / 2.0])
            }
            Host::Heatmap { side, .. } => Some([(*side / 2) as f64, (*side / 2) as f64]),
            Host::Candles {
                x,
                open,
                close,
                shown,
                ..
            } => {
                let i = (shown + self.grown) / 2;
                Some([*x.get(i)?, f64::from(*open.get(i)? + *close.get(i)?) / 2.0])
            }
            Host::Polar { .. } | Host::Monotonic { .. } => None,
        }
    }

    /// The input of one frame, as a user would give it: the pointer over
    /// the plot with a scroll or a zoom, the pointer on a path, or a click
    /// and the arrow key.
    fn script(&self, screen: egui::Rect) -> (Vec<egui::Event>, egui::Modifiers) {
        let rect = self.seen.rect.get().unwrap_or(screen);
        let centre = rect.center();
        let none = egui::Modifiers::NONE;
        // Forty frames one way, forty back, so the view stays on the data.
        let forward = (self.frame / 40).is_multiple_of(2);
        let zoom = if forward { 1.02 } else { 1.0 / 1.02 };
        let over = egui::Event::PointerMoved(centre);
        match self.drive {
            Drive::Pan => (
                vec![
                    over,
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(if forward { 12.0 } else { -12.0 }, 0.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: none,
                    },
                ],
                none,
            ),
            // Shift makes a zoom horizontal only.
            Drive::ZoomX => (vec![over, egui::Event::Zoom(zoom)], egui::Modifiers::SHIFT),
            Drive::Zoom => (vec![over, egui::Event::Zoom(zoom)], none),
            Drive::Hover => {
                let turn = self.frame as f32 * 0.07;
                let at = centre
                    + egui::vec2(
                        0.4 * rect.width() * turn.cos(),
                        0.4 * rect.height() * (1.3 * turn).sin(),
                    );
                (vec![egui::Event::PointerMoved(at)], none)
            }
            Drive::Select => {
                // A click on a data point, then the right arrow key.
                let at = match (self.middle(), self.seen.bounds.get()) {
                    (Some([x, y]), Some([x0, x1, y0, y1])) if x1 > x0 && y1 > y0 => egui::pos2(
                        rect.left() + ((x - x0) / (x1 - x0)) as f32 * rect.width(),
                        rect.bottom() - ((y - y0) / (y1 - y0)) as f32 * rect.height(),
                    ),
                    _ => centre,
                };
                let button = |pressed| egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: none,
                };
                let key = |pressed| egui::Event::Key {
                    key: egui::Key::ArrowRight,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: none,
                };
                let events = match self.frame {
                    0..=3 => vec![egui::Event::PointerMoved(at)],
                    4 => vec![button(true)],
                    5 => vec![button(false)],
                    _ => vec![key(true), key(false)],
                };
                (events, none)
            }
            Drive::Rewrite | Drive::Idle | Drive::Resize | Drive::Trickle => (Vec::new(), none),
        }
    }

    /// The plot's size this frame, where the drive changes it.
    fn size(&self, available: egui::Vec2) -> Option<egui::Vec2> {
        (self.drive == Drive::Resize).then(|| {
            let t = wave(self.frame as f32 / 60.0);
            egui::vec2(
                (available.x - 20.0 - 200.0 * t).max(100.0),
                (available.y - 20.0 - 120.0 * t).max(100.0),
            )
        })
    }

    /// Keeps the frame's error, and prints the first one: a plot that
    /// draws nothing says why.
    fn note(&self, error: Option<String>) {
        if let Some(error) = &error
            && !self.seen.reported.replace(true)
        {
            eprintln!("{}: {error}", self.describe());
        }
        *self.seen.error.borrow_mut() = error;
    }

    fn describe(&self) -> String {
        let what = match &self.host {
            Host::Scatter { x, points, .. } => {
                format!("{} points", x.len().max(points.len()))
            }
            Host::Line {
                window,
                step,
                slide,
                ..
            } => format!(
                "a line of {} points",
                self.line_range(*window, *step, *slide).len()
            ),
            Host::Bars { values } => format!("{} bars", values.len()),
            Host::Heatmap { side, .. } => format!("a {side} x {side} heatmap"),
            Host::Candles { shown, .. } => format!(
                "{} candles, {}",
                shown + self.grown,
                if self.summary {
                    "summarised (the legend shows the period)"
                } else {
                    "every candle drawn"
                }
            ),
            Host::Polar { level, rose, .. } => format!(
                "a polar {} of {} bins",
                if *rose { "rose" } else { "line" },
                level.len()
            ),
            Host::Monotonic { window, .. } => {
                format!("a monotonic window of {window} samples")
            }
        };
        format!("{what}, drive {}", self.drive.name())
    }
}

fn show(ui: &mut egui::Ui, bench: &Bench) {
    if bench.figure {
        show_figure(ui, bench);
    } else {
        show_egui_plot(ui, bench);
    }
}

/// A plot with the frame's size, where the drive sets one.
macro_rules! sized {
    ($plot:expr, $size:expr) => {
        match $size {
            Some(size) => $plot.width(size.x).height(size.y),
            None => $plot,
        }
    };
}

fn show_figure(ui: &mut egui::Ui, bench: &Bench) {
    let probe = &bench.probe;
    let revision = bench.revision;
    let size = bench.size(ui.available_size());
    let plot = sized!(Plot::new("bench"), size);
    let response = match &bench.host {
        Host::Scatter { x, y, .. } => {
            let (x, y) = (probe.timed(x.as_slice()), probe.timed(y.as_slice()));
            plot.show(ui, |plot_ui| {
                plot_ui.points(Points::new("cloud", &x, &y).radius(2.0).revision(revision));
                probe.arm();
            })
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
            plot.show(ui, |plot_ui| {
                plot_ui.line(Line::new("signal", &x, &y).revision(revision));
                probe.arm();
            })
        }
        Host::Bars { values } => {
            let values = probe.timed(values.as_slice());
            plot.show(ui, |plot_ui| {
                plot_ui.bar_chart(BarChart::new("levels", &values).revision(revision));
                probe.arm();
            })
        }
        Host::Heatmap {
            side, x, y, field, ..
        } => {
            let (x, y) = (probe.timed(x.as_slice()), probe.timed(y.as_slice()));
            let columns: Vec<Timed<'_, [f32]>> = field
                .chunks((*side).max(1))
                .map(|column| probe.timed(column))
                .collect();
            plot.show(ui, |plot_ui| {
                plot_ui.heatmap(Heatmap::new("field", &x, &y, columns.iter()).revision(revision));
                probe.arm();
            })
        }
        Host::Candles {
            x,
            open,
            high,
            low,
            close,
            shown,
        } => {
            let end = shown + bench.grown;
            // Candles take the host's slices (the widget reads them to
            // summarise), so their upload is not probed. A measured row
            // draws every candle, as the other scenarios draw every value;
            // a demo summarises as the widget does by default, and its
            // legend names the period (`price (64:1)`).
            let plot = if bench.summary {
                plot.legend(Legend::default())
            } else {
                plot
            };
            plot.show(ui, |plot_ui| {
                plot_ui.candles(
                    Candles::new(
                        "price",
                        &x[..end],
                        &open[..end],
                        &high[..end],
                        &low[..end],
                        &close[..end],
                    )
                    .summarize(bench.summary)
                    .revision(revision),
                );
                probe.arm();
            })
        }
        Host::Polar {
            bearing,
            level,
            rose,
        } => {
            // Bin 0 at the top, bins clockwise.
            let polar = sized!(PolarPlot::new("bench"), size)
                .zero_angle(90.0)
                .clockwise(true);
            let level = probe.timed(level.as_slice());
            if *rose {
                polar.show(ui, |plot_ui| {
                    plot_ui.bar_chart(BarChart::new("level", &level).revision(revision));
                    probe.arm();
                })
            } else {
                let bearing = probe.timed(bearing.as_slice());
                polar.show(ui, |plot_ui| {
                    plot_ui.line(
                        Line::new("level", &bearing, &level)
                            .fill(0.0)
                            .revision(revision),
                    );
                    probe.arm();
                })
            }
        }
        Host::Monotonic { data, window, step } => {
            // The window and the samples appended this frame, lent as
            // slices; the plot keeps none of them.
            let start = bench.grown * step;
            let end = start + window;
            let channels = [&data[start..end]];
            let source = MonotonicSlices::new(start as f64, 1.0, &channels);
            let fresh = [&data[end - (*step).min(*window)..end]];
            let appended = MonotonicSlices::new(0.0, 1.0, &fresh);
            sized!(MonotonicPlot::new("bench"), size).show(ui, |plot_ui| {
                plot_ui.group(
                    MonotonicGroup::new("signal", &source)
                        .revision(revision)
                        .appended(&appended)
                        .line(MonotonicLine::new("signal")),
                );
            })
        }
    };
    let seen = &bench.seen;
    let done = response.interaction;
    if done.consumed.double_click {
        seen.manual.set(false);
    } else if done.view_changed {
        seen.manual.set(true);
    }
    seen.rect.set(response.plot_rect);
    seen.bounds(
        response
            .bounds
            .map(|bounds| [bounds.min[0], bounds.max[0], bounds.min[1], bounds.max[1]]),
    );
    if response.hovered.is_some() {
        seen.hovered.set(seen.hovered.get() + 1);
    }
    let selected = response.selected.as_ref().map(|index| format!("{index:?}"));
    if selected.is_some() && selected != *seen.selected.borrow() {
        seen.selections.set(seen.selections.get() + 1);
    }
    *seen.selected.borrow_mut() = selected;
    bench.note(response.error.map(|error| error.to_string()));
}

/// egui_plot's frame on the same data. Its `BarChart` and `Heatmap` take
/// their data by value, so the host builds a list for them every frame;
/// that is part of the frame.
fn show_egui_plot(ui: &mut egui::Ui, bench: &Bench) {
    bench.note(None);
    let size = bench.size(ui.available_size());
    let plot = sized!(egui_plot::Plot::new("bench"), size);
    let transform = match &bench.host {
        Host::Scatter { points, .. } => {
            plot.show(ui, |plot_ui| {
                plot_ui.points(
                    egui_plot::Points::new("cloud", egui_plot::PlotPoints::Borrowed(points))
                        .radius(2.0),
                );
            })
            .transform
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
            })
            .transform
        }
        Host::Bars { values } => {
            let bars = values
                .iter()
                .enumerate()
                .map(|(i, value)| egui_plot::Bar::new(i as f64, f64::from(*value)))
                .collect();
            plot.show(ui, |plot_ui| {
                plot_ui.bar_chart(egui_plot::BarChart::new("levels", bars));
            })
            .transform
        }
        Host::Heatmap { side, rows, .. } => {
            let heatmap = egui_plot::Heatmap::new(rows.clone(), *side).show_labels(false);
            plot.show(ui, |plot_ui| plot_ui.heatmap(heatmap)).transform
        }
        Host::Candles { .. } | Host::Polar { .. } | Host::Monotonic { .. } => {
            ui.label("egui_plot has no such item");
            return;
        }
    };
    let bounds = transform.bounds();
    bench.seen.rect.set(Some(*transform.frame()));
    bench.seen.bounds(Some([
        bounds.min()[0],
        bounds.max()[0],
        bounds.min()[1],
        bounds.max()[1],
    ]));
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

/// The median and the 95th percentile of `values`, which it sorts.
fn median_p95(values: &mut [f64]) -> (f64, f64) {
    values.sort_by(f64::total_cmp);
    let Some(last) = values.len().checked_sub(1) else {
        return (f64::NAN, f64::NAN);
    };
    let at = |p: f64| values[((last as f64 * p).round() as usize).min(last)];
    (at(0.5), at(0.95))
}

/// One measured frame's times, in ms.
#[derive(Clone, Copy, Default)]
struct FrameTimes {
    frame: f64,
    upload: f64,
    write: f64,
    /// Whether the frame's data changed.
    changed: bool,
}

/// What a run measured, for its line of results.
struct Measured {
    first_ms: f64,
    frames: Vec<FrameTimes>,
    gpu: Option<u64>,
    adapter: String,
    /// The device's `max_storage_buffer_binding_size` and
    /// `max_buffer_size`.
    limits: (u64, u64),
}

/// Renders the first frame, the settling frames and `args.frames` measured
/// ones headlessly, and prints the row's line.
fn headless(args: &Args) {
    use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
    let before = memory();
    let bench = Bench::new(args, args.frames + 10);
    let host = bench.bytes();
    let render_state =
        create_render_state(default_wgpu_setup(), egui_wgpu::RendererOptions::default());
    let adapter = adapter_name(&render_state.adapter);
    let limits = render_state.device.limits();
    let installed = render_state.clone();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
    let mut harness = egui_kittest::Harness::builder()
        .with_size(screen.size())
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
        let (events, modifiers) = harness.state().script(screen);
        let input = harness.input_mut();
        input.events.push(egui::Event::ModifiersChanged(modifiers));
        input.events.extend(events);
        let start = Instant::now();
        harness.step();
        if let Err(error) = harness.render() {
            eprintln!("render: {error}");
        }
        let (upload, write) = harness.state().probe.times();
        FrameTimes {
            frame: start.elapsed().as_secs_f64() * 1e3,
            upload,
            write,
            changed: harness.state().changed,
        }
    };
    let first = frame(&mut harness);
    // Frames to settle: pipelines, the first replacement of each column,
    // and a selection's click.
    for _ in 0..8 {
        harness.state_mut().advance();
        frame(&mut harness);
    }
    harness.state().seen.count();
    let mut frames = Vec::with_capacity(args.frames);
    for _ in 0..args.frames {
        harness.state_mut().advance();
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
    let measured = Measured {
        first_ms: first.frame,
        frames,
        gpu: FiggyContext::get(&harness.ctx).and_then(|figgy| figgy.gpu_memory_bytes().ok()),
        adapter,
        limits: (
            limits.max_storage_buffer_binding_size,
            limits.max_buffer_size,
        ),
    };
    println!(
        "{}",
        result_line(args, harness.state(), &measured, host, before)
    );
}

/// The adapter as the lines, the top bar and the report name it.
fn adapter_name(adapter: &wgpu::Adapter) -> String {
    let info = adapter.get_info();
    format!(
        "{} ({:?}, {:?}, {} {})",
        info.name, info.backend, info.device_type, info.driver, info.driver_info
    )
}

/// One line of results, as `key=value` fields.
fn result_line(
    args: &Args,
    bench: &Bench,
    measured: &Measured,
    host: u64,
    before: Option<(u64, u64)>,
) -> String {
    let column = |pick: fn(&FrameTimes) -> f64, changed_only: bool| {
        let mut values: Vec<f64> = measured
            .frames
            .iter()
            .filter(|times| !changed_only || times.changed)
            .map(pick)
            .collect();
        median_p95(&mut values)
    };
    let (frame, frame_p95) = column(|times| times.frame, false);
    let (changed, _) = column(|times| times.frame, true);
    let (upload, _) = column(|times| times.upload, true);
    let (write, _) = column(|times| times.write, true);
    let mib = |bytes: u64| format!("{:.1}", bytes as f64 / (1024.0 * 1024.0));
    let ms = |value: f64| {
        if value.is_nan() {
            "n/a".to_owned()
        } else {
            format!("{value:.2}")
        }
    };
    let (peak, beyond) = match (before, memory()) {
        (Some((before, _)), Some((_, peak))) => (
            mib(peak),
            mib(peak.saturating_sub(host).saturating_sub(before)),
        ),
        _ => ("n/a".to_owned(), "n/a".to_owned()),
    };
    let seen = &bench.seen;
    format!(
        "case={} scenario={} n={} step={} mode={} drive={} frames={} adapter=\"{}\" first_ms={:.1} median_ms={} p95_ms={} changed_ms={} upload_ms={} write_ms={} moved={} hovered={} selections={} host_mib={} peak_rss_mib={} beyond_host_peak_mib={} gpu_figure_mib={} max_binding_mib={} max_buffer_mib={} error=\"{}\"",
        args.case,
        args.scenario.name(),
        args.n,
        args.step,
        args.mode(),
        args.drive.name(),
        measured.frames.len(),
        measured.adapter,
        measured.first_ms,
        ms(frame),
        ms(frame_p95),
        ms(changed),
        ms(upload),
        ms(write),
        seen.moved.get(),
        seen.hovered.get(),
        seen.selections.get(),
        mib(host),
        peak,
        beyond,
        measured.gpu.map_or_else(|| "n/a".to_owned(), mib),
        measured.limits.0 / (1024 * 1024),
        measured.limits.1 / (1024 * 1024),
        seen.error
            .borrow()
            .as_deref()
            .unwrap_or("none")
            .replace('"', "'"),
    )
}

fn main() {
    let args = args();
    if args.report {
        report(&args);
        return;
    }
    if !args.figure() && !args.scenario.in_egui_plot() {
        eprintln!("egui_plot has no {} item", args.scenario.name());
        return;
    }
    if !args.drive.fits(args.scenario, args.figure()) {
        eprintln!(
            "drive {} does not apply to {} on {}",
            args.drive.name(),
            args.scenario.name(),
            args.case
        );
        return;
    }
    if args.demo || args.window {
        windowed(&args);
    } else {
        headless(&args);
    }
}

/// The frames a window's statistics cover.
const WINDOW: usize = 120;

/// A row running in a window: the host's update, the plot, and the times
/// of the frames kept.
struct Live {
    bench: Bench,
    paused: bool,
    last: Option<Instant>,
    /// The host's update time inside the frame that `last` started, and
    /// whether it changed the data.
    host_ms: f64,
    changed: bool,
    /// The frames kept: the last [`WINDOW`], or every one of a measured
    /// row.
    keep: usize,
    frames: VecDeque<FrameTimes>,
}

impl Live {
    fn new(bench: Bench, keep: usize) -> Self {
        Self {
            bench,
            paused: false,
            last: None,
            host_ms: 0.0,
            changed: false,
            keep,
            frames: VecDeque::new(),
        }
    }

    fn clear(&mut self) {
        self.last = None;
        self.frames.clear();
        self.bench.seen.count();
    }

    /// Starts a frame: records the last frame's times, then runs the
    /// host's update. A frame time is the time from the last frame's start
    /// to this one's, less the host's update in between.
    fn begin_frame(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.last {
            if self.frames.len() == self.keep {
                self.frames.pop_front();
            }
            let (upload, write) = self.bench.probe.times();
            self.frames.push_back(FrameTimes {
                frame: (now - last).as_secs_f64() * 1e3 - self.host_ms,
                upload,
                write,
                changed: self.changed,
            });
        }
        self.last = Some(now);
        self.bench.probe.reset();
        (self.host_ms, self.changed) = (0.0, false);
        if !self.paused {
            self.bench.advance();
            self.host_ms = now.elapsed().as_secs_f64() * 1e3;
            self.changed = self.bench.changed;
        }
    }

    /// The median and p95 frame time and the median upload time of the
    /// frames kept.
    fn times(&self) -> (f64, f64, f64) {
        let mut frames: Vec<f64> = self.frames.iter().map(|times| times.frame).collect();
        let mut uploads: Vec<f64> = self
            .frames
            .iter()
            .filter(|times| times.changed)
            .map(|times| times.upload)
            .collect();
        let (median, p95) = median_p95(&mut frames);
        let upload = median_p95(&mut uploads).0;
        (median, p95, if upload.is_nan() { 0.0 } else { upload })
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

/// The row in a window: measured and closed (`--window`), or kept running
/// with its numbers in the top bar (`--demo`).
fn windowed(args: &Args) {
    /// Frames drawn before the measured ones.
    const SETTLE: usize = 8;
    struct App {
        args: Args,
        live: Live,
        adapter: String,
        limits: (u64, u64),
        can_switch: bool,
        host: u64,
        before: Option<(u64, u64)>,
        /// A measured row: the frames drawn, when the first one started,
        /// its time, and when the measured ones started.
        measure: bool,
        drawn: usize,
        opened: Option<Instant>,
        first_ms: f64,
        since: Instant,
        done: bool,
    }
    impl App {
        /// Ends a measured row once its frames or its time are up.
        fn finish(&mut self, ctx: &egui::Context) {
            let over = self.live.frames.len() >= self.args.frames
                || (self.live.frames.len() >= 3
                    && self.since.elapsed().as_secs_f64() > self.args.seconds);
            if self.drawn <= SETTLE + 1 || !over {
                return;
            }
            let measured = Measured {
                first_ms: self.first_ms,
                frames: self.live.frames.iter().copied().collect(),
                gpu: FiggyContext::get(ctx)
                    .filter(|_| self.live.bench.figure)
                    .and_then(|figgy| figgy.gpu_memory_bytes().ok()),
                adapter: self.adapter.clone(),
                limits: self.limits,
            };
            println!(
                "{}",
                result_line(
                    &self.args,
                    &self.live.bench,
                    &measured,
                    self.host,
                    self.before
                )
            );
            self.done = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    impl eframe::App for App {
        fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
            if self.live.paused || self.done {
                return;
            }
            let (events, modifiers) = self.live.bench.script(ctx.content_rect());
            if !events.is_empty() {
                raw_input
                    .events
                    .push(egui::Event::ModifiersChanged(modifiers));
                raw_input.events.extend(events);
            }
        }

        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            if self.done {
                return;
            }
            let ctx = ui.ctx().clone();
            self.drawn += 1;
            if self.measure {
                match self.drawn {
                    1 => self.opened = Some(Instant::now()),
                    2 => {
                        self.first_ms = self
                            .opened
                            .map_or(0.0, |opened| opened.elapsed().as_secs_f64() * 1e3);
                    }
                    _ => {}
                }
                if self.drawn == SETTLE + 1 {
                    self.live.clear();
                    self.since = Instant::now();
                }
            }
            self.live.begin_frame();
            if self.measure {
                self.finish(&ctx);
            }
            let (median, p95, upload) = self.live.times();
            let (mut switch, mut pause, mut next) = (false, false, false);
            if !self.measure {
                ui.input(|input| {
                    switch = self.can_switch && input.key_pressed(egui::Key::Tab);
                    pause = input.key_pressed(egui::Key::Space);
                    next = input.key_pressed(egui::Key::D);
                });
            }
            egui::Panel::top("status").show(ui, |ui| {
                ui.label(format!(
                    "{}, column pool up to {} MiB, vsync off",
                    self.adapter,
                    self.limits.0.min(self.limits.1) / (1024 * 1024)
                ));
                if let Some(error) = self.live.bench.seen.error.borrow().as_ref() {
                    ui.colored_label(egui::Color32::RED, format!("Plot error: {error}"));
                }
                // A zoom or pan makes the bounds the user's: new data (a
                // candle above the view) is not fitted until a double click.
                if self.live.bench.figure {
                    if self.live.bench.seen.manual.get() {
                        ui.colored_label(
                            egui::Color32::YELLOW,
                            "Bounds: yours (a zoom or pan set them), so new data is not fitted. Double click the plot to follow the data again.",
                        );
                    } else {
                        ui.label("Bounds: automatic, grown to new data (AutoFit::Grow).");
                    }
                }
                ui.horizontal(|ui| {
                    let plot = if self.live.bench.figure {
                        "egui_figure"
                    } else {
                        "egui_plot"
                    };
                    ui.label(format!(
                        "{plot}: {}{}. Last {} frames: median {median:.2} ms, p95 {p95:.2} ms, column upload {upload:.2} ms, host's own update {:.2} ms",
                        self.live.bench.describe(),
                        if self.live.paused { " (paused)" } else { "" },
                        self.live.frames.len(),
                        self.live.host_ms,
                    ));
                    if self.measure {
                        return;
                    }
                    if self.can_switch {
                        let other = if self.live.bench.figure {
                            "egui_plot"
                        } else {
                            "egui_figure"
                        };
                        switch |= ui.button(format!("Switch to {other} (Tab)")).clicked();
                    }
                    let label = if self.live.paused {
                        "Resume (Space)"
                    } else {
                        "Pause (Space)"
                    };
                    pause |= ui.button(label).clicked();
                    next |= ui.button("Next drive (D)").clicked();
                });
            });
            egui::CentralPanel::default().show(ui, |ui| show(ui, &self.live.bench));
            if switch {
                self.live.bench.figure = !self.live.bench.figure;
                self.live.clear();
            }
            if pause {
                self.live.paused = !self.live.paused;
                self.live.clear();
            }
            if next {
                // The next drive that applies to this plot.
                let bench = &mut self.live.bench;
                let at = Drive::ALL
                    .iter()
                    .position(|drive| *drive == bench.drive)
                    .unwrap_or(0);
                if let Some(drive) = (1..Drive::ALL.len())
                    .map(|step| Drive::ALL[(at + step) % Drive::ALL.len()])
                    .find(|drive| drive.fits(self.args.scenario, bench.figure))
                {
                    bench.drive = drive;
                    bench.frame = 0;
                }
                self.live.clear();
            }
            ctx.request_repaint();
        }
    }
    let before = memory();
    let mut row = args.clone();
    let can_switch = args.demo && args.scenario.in_egui_plot();
    row.both = can_switch;
    // A demo's appended data lasts this many frames and starts over; a
    // measured row's lasts its frames.
    let capacity = if args.demo { 20_000 } else { args.frames + 20 };
    let bench = Bench::new(&row, capacity);
    let host = bench.bytes();
    let keep = if args.demo { WINDOW } else { args.frames };
    let live = Live::new(bench, keep.max(3));
    let title = format!(
        "egui_figure realtime: {} {} {}",
        args.scenario.name(),
        args.n,
        args.drive.name()
    );
    let (measure, default_limits) = (!args.demo, args.default_limits);
    let result = eframe::run_native(
        "egui_figure realtime",
        window(title, default_limits),
        Box::new(move |cc| {
            let (adapter, limits) = cc.wgpu_render_state.as_ref().map_or_else(
                || ("no wgpu adapter".to_owned(), (0, 0)),
                |state| {
                    let limits = state.device.limits();
                    (
                        adapter_name(&state.adapter),
                        (
                            limits.max_storage_buffer_binding_size,
                            limits.max_buffer_size,
                        ),
                    )
                },
            );
            eprintln!(
                "adapter: {adapter}, column pool up to {} MiB",
                limits.0.min(limits.1) / (1024 * 1024)
            );
            // An egui_plot row is measured without figgy.
            if (!measure || row.figure())
                && let Some(render_state) = cc.wgpu_render_state.as_ref()
                && let Err(error) =
                    FiggyContext::install(&cc.egui_ctx, render_state, FiggyOptions::default())
            {
                eprintln!("figgy: {error}");
            }
            Ok(Box::new(App {
                args: row,
                live,
                adapter,
                limits,
                can_switch,
                host,
                before,
                measure,
                drawn: 0,
                opened: None,
                first_ms: 0.0,
                since: Instant::now(),
                done: false,
            }))
        }),
    );
    if let Err(error) = result {
        eprintln!("eframe: {error}");
    }
}

/// A group of the report's rows, under one heading.
struct Group {
    title: &'static str,
    /// What the group measures, under the heading.
    about: &'static str,
    rows: Vec<Args>,
}

/// The sizes of a scenario's fixed data.
fn sizes(scenario: Scenario) -> &'static [usize] {
    match scenario {
        Scenario::Bars => &[100, 10_000],
        Scenario::Heatmap => &[256, 1024, 2048],
        _ => &[10_000, 1_000_000, 10_000_000, 80_000_000],
    }
}

/// Every row of the report, grouped, the common cases first.
fn report_groups(args: &Args) -> Vec<Group> {
    let row = |scenario: Scenario, n: usize, drive: Drive, case: &str| {
        let mut row = args.clone();
        row.case = case.to_owned();
        (row.scenario, row.n, row.drive) = (scenario, n, drive);
        (row.slide, row.rose, row.both) = (false, false, false);
        row
    };
    // The scenarios at their sizes under each drive, on both plots where
    // each has the item and the drive.
    let rows = |scenarios: &[Scenario], drives: &[Drive]| {
        let mut list = Vec::new();
        for &scenario in scenarios {
            for &drive in drives {
                for &n in sizes(scenario) {
                    for case in ["figure", "egui_plot"] {
                        let figure = case == "figure";
                        if (figure || scenario.in_egui_plot()) && drive.fits(scenario, figure) {
                            list.push(row(scenario, n, drive, case));
                        }
                    }
                }
            }
        }
        list
    };
    let mut live = Vec::new();
    for &n in sizes(Scenario::Monotonic) {
        live.push(row(Scenario::Monotonic, n, Drive::Rewrite, "figure"));
        let mut line = row(Scenario::Line, n, Drive::Rewrite, "egui_plot");
        line.slide = true;
        live.push(line);
    }
    let mut spectrum = Vec::new();
    for n in [360, 1_024, 3_600] {
        spectrum.push(row(Scenario::Polar, n, Drive::Rewrite, "figure"));
    }
    for n in [16, 36, 64, 128, 256] {
        let mut rose = row(Scenario::Polar, n, Drive::Rewrite, "figure");
        rose.rose = true;
        spectrum.push(rose);
    }
    let mut worst = Vec::new();
    for (scenario, slide) in [
        (Scenario::Scatter, false),
        (Scenario::Line, false),
        (Scenario::Line, true),
    ] {
        for n in [10_000, 100_000, 1_000_000] {
            for case in ["figure", "egui_plot"] {
                let mut row = row(scenario, n, Drive::Rewrite, case);
                row.slide = slide;
                worst.push(row);
            }
        }
    }
    worst.extend(rows(
        &[Scenario::Bars, Scenario::Heatmap],
        &[Drive::Rewrite],
    ));
    for n in [1_000, 100_000] {
        worst.push(row(Scenario::Candles, n, Drive::Rewrite, "figure"));
    }
    // The view and idle rows cover the point clouds; bars, heatmaps and
    // candles are in the worst-case group only for now.
    let clouds = [Scenario::Scatter, Scenario::Line];
    vec![
        Group {
            title: "Fixed data, moving view",
            about: "The data is uploaded once; every frame the view moves by a scroll or a zoom, as a user's does (manual bounds): an x pan, an x-only zoom, a zoom of both axes.",
            rows: rows(&clouds, &[Drive::Pan, Drive::ZoomX, Drive::Zoom]),
        },
        Group {
            title: "Idle",
            about: "Nothing changes; the plot is drawn every frame.",
            rows: rows(&clouds, &[Drive::Idle]),
        },
        Group {
            title: "Live data: MonotonicPlot",
            about: "A growing series belongs in `MonotonicPlot`: a window of N samples sliding by 100 new samples a frame, beside egui_plot's `Line` on the same window. `examples/monotonic_bench.rs` measures it in more depth.",
            rows: live,
        },
        Group {
            title: "Polar spectrum",
            about: "An audio visualiser: a spectrum around the circle, every bin written again each frame, as a filled polar line and as a rose of bars.",
            rows: spectrum,
        },
        Group {
            title: "Worst case: every value replaced every frame",
            about: "Every value of the item is written again every frame, which re-uploads whole columns. It happens when a simulation or a decoder produces a new frame of data each time; a series that only grows belongs in `MonotonicPlot`.",
            rows: worst,
        },
    ]
}

/// A row's outcome: its fields, or why it has none.
enum Outcome {
    Line(Vec<(String, String)>),
    Stopped(f64),
    Crashed(String),
}

/// The `key=value` fields of a line of results.
fn fields(line: &str) -> Vec<(String, String)> {
    let mut list = Vec::new();
    let mut rest = line.trim();
    while let Some((key, after)) = rest.split_once('=') {
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => after.split_once(' ').unwrap_or((after, "")),
        };
        list.push((key.trim().to_owned(), value.to_owned()));
        rest = next.trim_start();
    }
    list
}

/// Runs one row as a child process in its own window, so a panic or a
/// device loss in one row does not end the report, and waits for it up to
/// its time and a margin for building its data.
fn run_row(row: &Args) -> Outcome {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return Outcome::Crashed(error.to_string()),
    };
    let mut child = match Command::new(exe)
        .arg("--window")
        .args(row.row())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => return Outcome::Crashed(error.to_string()),
    };
    // The pipes are read on their own threads, so a child that writes a
    // lot does not wait on a full pipe.
    fn reader(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    }
    let out = reader(child.stdout.take());
    let err = reader(child.stderr.take());
    let started = Instant::now();
    // The row's own limit covers its measured frames; building 80M values
    // and the first frames come on top.
    let limit = row.seconds * 4.0 + 240.0;
    let mut stopped = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed().as_secs_f64() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                stopped = true;
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => return Outcome::Crashed(error.to_string()),
        }
    }
    let (out, err) = (
        out.join().unwrap_or_default(),
        err.join().unwrap_or_default(),
    );
    if let Some(line) = out.lines().find(|line| line.starts_with("case=")) {
        return Outcome::Line(fields(line));
    }
    if stopped {
        return Outcome::Stopped(started.elapsed().as_secs_f64());
    }
    // A panic's message follows its "panicked at" line.
    let lines: Vec<&str> = err.lines().collect();
    let message = lines
        .iter()
        .position(|line| line.contains("panicked at"))
        .map(|at| {
            lines[at + 1..]
                .iter()
                .take_while(|line| !line.trim().is_empty() && !line.contains("stack backtrace"))
                .map(|line| line.trim())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .or_else(|| lines.last().map(|line| (*line).to_owned()))
        .unwrap_or_else(|| "no output".to_owned());
    Outcome::Crashed(message)
}

/// The report as Markdown: what it was measured on, then a table per
/// group.
fn report_text(header: &str, groups: &[Group], outcomes: &[Vec<Option<Outcome>>]) -> String {
    let mut text = format!("{header}\n");
    let cell = |text: &str| text.replace('|', "/").replace('\n', " ");
    for (group, outcomes) in groups.iter().zip(outcomes) {
        text += &format!(
            "\n### {}\n\n{}\n\n| Item | Size | Drive | Plot | Frames | Median frame | p95 frame | Column upload | figgy GPU memory | Peak RSS beyond the data | Note |\n|---|---|---|---|---|---|---|---|---|---|---|\n",
            group.title, group.about
        );
        for (row, outcome) in group.rows.iter().zip(outcomes) {
            let item = match row.mode() {
                "-" => row.scenario.item().to_owned(),
                mode => format!("{} ({mode})", row.scenario.item()),
            };
            let size = if row.scenario == Scenario::Heatmap {
                format!("{0}×{0}", row.n)
            } else {
                row.n.to_string()
            };
            let plot = if !row.figure() {
                "egui_plot"
            } else if row.scenario == Scenario::Monotonic {
                "`MonotonicPlot`"
            } else if row.scenario == Scenario::Polar {
                "`PolarPlot`"
            } else {
                "`Plot`"
            };
            let start = format!("| {item} | {size} | {} | {plot} |", row.drive.name());
            let fields = match outcome {
                None => {
                    text += &format!("{start} not run yet | | | | | | | |\n");
                    continue;
                }
                Some(Outcome::Stopped(seconds)) => {
                    text += &format!("{start} | | | | | | | stopped after {seconds:.0} s |\n");
                    continue;
                }
                Some(Outcome::Crashed(message)) => {
                    text += &format!("{start} | | | | | | | ended early: {} |\n", cell(message));
                    continue;
                }
                Some(Outcome::Line(fields)) => fields,
            };
            let get = |key: &str| {
                fields
                    .iter()
                    .find(|(name, _)| name == key)
                    .map_or("", |(_, value)| value.as_str())
            };
            let with = |key: &str, unit: &str| match get(key) {
                "" | "n/a" => "–".to_owned(),
                value => format!("{value} {unit}"),
            };
            let count = |key: &str| get(key).parse::<usize>().unwrap_or(0);
            // A row says so when its drive did not do what it is named for.
            let mut notes = Vec::new();
            if get("error") != "none" && !get("error").is_empty() {
                notes.push(format!("error: {}", cell(get("error"))));
            }
            match row.drive {
                Drive::Pan | Drive::ZoomX | Drive::Zoom if count("moved") == 0 => {
                    notes.push("the view did not move".to_owned());
                }
                Drive::Hover if row.figure() => {
                    notes.push(format!("{} frames with a hover pick", count("hovered")));
                }
                Drive::Select => {
                    notes.push(format!("{} selection steps", count("selections")));
                }
                Drive::Trickle => {
                    notes.push(format!("changed frames: median {} ms", get("changed_ms")));
                }
                _ => {}
            }
            let uploads = row.figure() && row.scenario != Scenario::Monotonic;
            text += &format!(
                "{start} {} | {} | {} | {} | {} | {} | {} |\n",
                get("frames"),
                with("median_ms", "ms"),
                with("p95_ms", "ms"),
                if uploads {
                    with("upload_ms", "ms")
                } else {
                    "–".to_owned()
                },
                with("gpu_figure_mib", "MiB"),
                with("beyond_host_peak_mib", "MiB"),
                notes.join("; "),
            );
        }
    }
    text
}

/// Runs every row, each in its own process and window, and writes the
/// report to `args.out` after every row.
fn report(args: &Args) {
    let groups = report_groups(args);
    let total: usize = groups.iter().map(|group| group.rows.len()).sum();
    let mut outcomes: Vec<Vec<Option<Outcome>>> = groups
        .iter()
        .map(|group| group.rows.iter().map(|_| None).collect())
        .collect();
    let mut header = String::from("No row has finished yet.");
    let mut known = false;
    let mut done = 0;
    for (g, group) in groups.iter().enumerate() {
        for (r, row) in group.rows.iter().enumerate() {
            done += 1;
            eprintln!(
                "row {done} of {total}: {} {} {} {} on {}",
                row.scenario.name(),
                row.mode(),
                row.n,
                row.drive.name(),
                row.case
            );
            let outcome = run_row(row);
            if let (false, Outcome::Line(fields)) = (known, &outcome) {
                let get = |key: &str| {
                    fields
                        .iter()
                        .find(|(name, _)| name == key)
                        .map_or("?", |(_, value)| value.as_str())
                };
                header = format!(
                    "Adapter: {}. Device limits: `max_storage_buffer_binding_size` {} MiB, `max_buffer_size` {} MiB{}; figgy's column pool holds the smaller of the two, at 8 bytes per value. Window: 1280×720 points, vsync off. Build: {}. OS: {}. Each row runs in its own process and window: up to {} frames or {} s after 8 settling frames. A frame time is the time from one frame's start to the next, less the host's own update of its data.",
                    get("adapter"),
                    get("max_binding_mib"),
                    get("max_buffer_mib"),
                    if args.default_limits {
                        " (eframe's defaults)"
                    } else {
                        " (the adapter's, requested by this run)"
                    },
                    if cfg!(debug_assertions) {
                        "debug"
                    } else {
                        "release"
                    },
                    std::env::consts::OS,
                    args.frames,
                    args.seconds,
                );
                known = true;
            }
            outcomes[g][r] = Some(outcome);
            if let Err(error) = std::fs::write(&args.out, report_text(&header, &groups, &outcomes))
            {
                eprintln!("{}: {error}", args.out);
            }
        }
    }
    println!("report written to {}", args.out);
}

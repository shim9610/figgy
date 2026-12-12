//! Live-plot benchmark: a window of N samples sliding by a fixed step per
//! frame, drawn by `egui_figure::MonotonicPlot` and, for comparison, by
//! egui_plot's `Line` on the same data.
//!
//! Each case runs in its own process, so the peak memory it reports is its
//! own:
//!
//! ```sh
//! cargo run --release -p egui_figure --example monotonic_bench -- \
//!     --case figure --samples 10000000 --step 10000 --frames 60
//! cargo run --release -p egui_figure --example monotonic_bench -- \
//!     --case egui_plot --samples 1000000 --step 10000 --frames 20
//! ```
//!
//! Each prints one line of results. `--demo` opens an eframe window
//! instead: the host's history fills up in chunks of `--chunk` samples a
//! frame (default 10M) to `--samples` (default 100M), drawn live as it
//! grows, then live samples arrive at `--rate` per second (default 1M)
//! while the oldest are dropped. `--case fill` runs the same headless and
//! prints the frame times of the fill and of the live frames.
//!
//! `--pattern ruler` draws a verification pattern instead of the signal,
//! to check the plot by eye at any zoom: `y = i mod 100` over the logical
//! sample index `i` (x is `i`), with a spike of `100 + 20k` at every
//! multiple of `10^k` (`k` in 3..=8). The top bar says how to check it,
//! the samples shown and the samples per pixel column; the tooltip gives
//! a hovered sample's index and value.
//!
//! The frames are rendered headlessly through egui_kittest's wgpu renderer
//! on the adapter it picks (a software adapter where there is one), so a
//! frame time is egui's frame, the plot's work, the GPU's work and the
//! readback of the frame together, for both plots.
//!
//! egui_plot is a dev-dependency of this example only.

use std::time::Instant;

use egui_figure::MonotonicSlices;
use egui_figure::{FiggyContext, FiggyOptions, MonotonicGroup, MonotonicLine, MonotonicPlot};

struct Args {
    case: String,
    samples: usize,
    step: usize,
    frames: usize,
    demo: bool,
    /// Whether `--samples` was given (the demo's default is 100M).
    samples_given: bool,
    /// The demo's live samples per second.
    rate: f64,
    /// The demo's fill-up chunk, in samples per frame.
    chunk: usize,
    /// The demo's samples: the signal, or the ruler (`--pattern ruler`).
    pattern: retained::Pattern,
}

fn args() -> Args {
    let mut args = Args {
        case: "figure".to_owned(),
        samples: 1_000_000,
        step: 10_000,
        frames: 60,
        demo: false,
        samples_given: false,
        rate: 1_000_000.0,
        chunk: 10_000_000,
        pattern: retained::Pattern::Signal,
    };
    let list: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while let Some(flag) = list.get(i) {
        let value = list.get(i + 1).cloned().unwrap_or_default();
        match flag.as_str() {
            "--case" => args.case = value,
            "--samples" => {
                args.samples = value.parse().unwrap_or(args.samples);
                args.samples_given = true;
            }
            "--step" => args.step = value.parse().unwrap_or(args.step),
            "--frames" => args.frames = value.parse().unwrap_or(args.frames),
            "--rate" => args.rate = value.parse().unwrap_or(args.rate),
            "--chunk" => args.chunk = value.parse().unwrap_or(args.chunk),
            "--pattern" => {
                args.pattern = match value.as_str() {
                    "ruler" => retained::Pattern::Ruler,
                    "signal" => retained::Pattern::Signal,
                    other => {
                        eprintln!("unknown pattern {other}: signal or ruler");
                        args.pattern
                    }
                }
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
    args
}

/// A deterministic signal: a slow swing, a fast tone and noise.
/// murmur3's 32-bit finaliser: every input bit reaches every output bit,
/// so neighbouring indices give unrelated values (no sawtooth when zoomed
/// in to single samples).
fn fmix32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    h
}

fn signal(i: usize) -> f32 {
    let t = i as f64 * 1e-5;
    let noise = f64::from(fmix32(i as u32) >> 8) / 16_777_216.0 - 0.5;
    ((t * 2.0).sin() + 0.3 * (t * 157.0).sin() + 0.2 * noise) as f32
}

/// Resident memory and its peak, in bytes (Linux `/proc/self/status`).
fn memory() -> (u64, u64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        status
            .lines()
            .find(|line| line.starts_with(name))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|kb| kb.parse::<u64>().ok())
            .map_or(0, |kb| kb * 1024)
    };
    (field("VmRSS:"), field("VmHWM:"))
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let Some(last) = sorted.len().checked_sub(1) else {
        return f64::NAN;
    };
    sorted[((last as f64 * p).round() as usize).min(last)]
}

/// The host's samples: the window and the samples still to come in one
/// buffer, lent as slices; nothing is copied per frame.
struct Stream<T> {
    data: Vec<T>,
    window: usize,
    step: usize,
    frame: usize,
}

impl<T> Stream<T> {
    fn new(window: usize, step: usize, frames: usize, make: impl Fn(usize) -> T) -> Self {
        Self {
            data: (0..window + frames * step).map(make).collect(),
            window,
            step,
            frame: 0,
        }
    }

    fn window(&self) -> &[T] {
        let start = self.frame * self.step;
        &self.data[start..start + self.window]
    }

    fn fresh(&self) -> &[T] {
        let end = self.frame * self.step + self.window;
        &self.data[end - self.step..end]
    }

    fn start(&self) -> f64 {
        (self.frame * self.step) as f64
    }

    fn bytes(&self) -> u64 {
        (self.data.len() * std::mem::size_of::<T>()) as u64
    }
}

/// The figure plot's frame.
struct Figure {
    stream: Stream<f32>,
    revision: u64,
}

/// Shows the plot; `Some(true)` while it follows the newest samples.
fn show_figure(ui: &mut egui::Ui, state: &Figure) -> Option<bool> {
    let channels = [state.stream.window()];
    let source = MonotonicSlices::new(state.stream.start(), 1.0, &channels);
    let new = [state.stream.fresh()];
    let appended = MonotonicSlices::new(0.0, 1.0, &new);
    MonotonicPlot::new("bench")
        .id(egui::Id::unique("egui_figure bench"))
        .show(ui, |plot_ui| {
            plot_ui.group(
                MonotonicGroup::new("signal", &source)
                    .revision(state.revision)
                    .appended(&appended)
                    .line(MonotonicLine::new("signal")),
            );
        })
        .following
}

fn advance_figure(state: &mut Figure) {
    state.stream.frame += 1;
    state.revision += 1;
}

/// egui_plot's frame: the same window as `PlotPoint`s, as egui_plot takes
/// them, borrowed.
fn show_egui_plot(ui: &mut egui::Ui, stream: &Stream<egui_plot::PlotPoint>) {
    let points = stream.window();
    egui_plot::Plot::new("bench").show(ui, |plot_ui| {
        plot_ui.line(egui_plot::Line::new(
            "signal",
            egui_plot::PlotPoints::Borrowed(points),
        ));
    });
}

/// Renders the first frame and `frames` sliding ones headlessly. Returns
/// the first frame's time and the sorted sliding frames' times, in ms.
fn run<S>(
    args: &Args,
    mut app: impl FnMut(&mut egui::Ui, &mut S),
    state: S,
    advance: impl Fn(&mut S),
) -> (f64, Vec<f64>, u64, String) {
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
            move |ui, state| {
                if FiggyContext::get(ui.ctx()).is_none()
                    && let Err(error) =
                        FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                {
                    eprintln!("figgy: {error}");
                }
                egui::CentralPanel::default().show(ui, |ui| app(ui, state));
            },
            state,
        );
    let frame = |harness: &mut egui_kittest::Harness<'_, S>| {
        let start = Instant::now();
        harness.step();
        if let Err(error) = harness.render() {
            eprintln!("render: {error}");
        }
        start.elapsed().as_secs_f64() * 1e3
    };
    let first = frame(&mut harness);
    // Two frames to settle: the first slide, pipelines.
    for _ in 0..2 {
        advance(harness.state_mut());
        frame(&mut harness);
    }
    let mut times = Vec::with_capacity(args.frames);
    for _ in 0..args.frames {
        advance(harness.state_mut());
        times.push(frame(&mut harness));
    }
    times.sort_by(f64::total_cmp);
    let gpu = FiggyContext::get(&harness.ctx)
        .and_then(|figgy| figgy.gpu_memory_bytes().ok())
        .unwrap_or(0);
    (first, times, gpu, adapter)
}

fn main() {
    let args = args();
    if args.case == "fill" {
        fill_report(&args);
        return;
    }
    if args.demo {
        demo(&args);
        return;
    }
    let frames = args.frames + 3;
    let (before, _) = memory();
    let (host, (first, times, gpu, adapter)) = match args.case.as_str() {
        "egui_plot" => {
            let stream = Stream::new(args.samples, args.step, frames, |i| {
                egui_plot::PlotPoint::new(i as f64, f64::from(signal(i)))
            });
            let host = stream.bytes();
            let result = run(
                &args,
                |ui, stream: &mut Stream<egui_plot::PlotPoint>| show_egui_plot(ui, stream),
                stream,
                |stream| stream.frame += 1,
            );
            (host, result)
        }
        _ => {
            let stream = Stream::new(args.samples, args.step, frames, signal);
            let host = stream.bytes();
            let result = run(
                &args,
                |ui, state: &mut Figure| {
                    show_figure(ui, state);
                },
                Figure {
                    stream,
                    revision: 0,
                },
                advance_figure,
            );
            (host, result)
        }
    };
    let (rss, peak) = memory();
    let mib = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
    println!(
        "case={} samples={} step={} frames={} adapter=\"{}\" first_ms={:.1} median_ms={:.2} p95_ms={:.2} host_mib={:.1} rss_mib={:.1} peak_rss_mib={:.1} beyond_host_peak_mib={:.1} gpu_figure_mib={:.1}",
        args.case,
        args.samples,
        args.step,
        times.len(),
        adapter,
        first,
        percentile(&times, 0.5),
        percentile(&times, 0.95),
        mib(host),
        mib(rss),
        mib(peak),
        mib(peak.saturating_sub(host).saturating_sub(before)),
        mib(gpu),
    );
}

#[path = "support/retained.rs"]
mod retained;

use retained::Retained;

/// The demo's target: `--samples`, else 100M.
fn demo_target(args: &Args) -> usize {
    if args.samples_given {
        args.samples
    } else {
        100_000_000
    }
}

/// What the demo's plot showed in a frame.
#[derive(Clone, Copy, Default)]
struct Shown {
    following: Option<bool>,
    /// The x range shown.
    x: Option<[f64; 2]>,
    /// The plot area's width in physical pixels.
    columns: f64,
}

/// The demo's frame: the plot over everything the host keeps.
fn show_retained(ui: &mut egui::Ui, stream: &Retained<1>) -> Shown {
    let ruler = stream.pattern == retained::Pattern::Ruler;
    let name = if ruler { "ruler" } else { "signal" };
    let group = stream.group(name).line(MonotonicLine::new(name));
    let response = MonotonicPlot::new("bench")
        .id(egui::Id::unique("egui_figure bench"))
        .x_axis_label(if ruler { "sample index i" } else { "t [s]" })
        .show(ui, |plot_ui| plot_ui.group(group));
    Shown {
        following: response.following,
        x: response.bounds.map(|b| b.x()),
        columns: response.plot_rect.map_or(1.0, |rect| {
            f64::from(rect.width() * ui.ctx().pixels_per_point())
        }),
    }
}

/// How to check the ruler by eye, shown in the demo's top bar.
const RULER_HELP: &str = "How to check: y = i mod 100, a 45° staircase from 0 to 99 that restarts every 100 samples, x = the sample index i. \
Zoomed in to single samples, every step is one sample: a gap, a doubled step or a jump is a dropped, repeated or shifted sample, also at chunk edges and where the ring wraps. \
Zoomed out, the band fills 0..=99 exactly: its top and bottom sit on 99 and 0. \
At every multiple of 10^k (k = 3..=8) a spike rises to 100 + 20k (1000: 160, 10^4: 180, 10^5: 200, 10^6: 220, 10^7: 240, 10^8: 260); each spike sits on the tick that names its index. \
Hover a point: the tooltip's #index and y must satisfy y = index mod 100, or the spike height.";

/// `--case fill`: the demo headless on the adapter egui_kittest picks,
/// printing the fill frames' times, then those of 120 live frames.
fn fill_report(args: &Args) {
    use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
    let render_state =
        create_render_state(default_wgpu_setup(), egui_wgpu::RendererOptions::default());
    let adapter = render_state.adapter.get_info().name;
    let installed = render_state.clone();
    let stream =
        Retained::<1>::new(demo_target(args), args.chunk, args.rate).with_pattern(args.pattern);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1280.0, 720.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(render_state))
        .build_ui_state(
            move |ui, stream: &mut Retained<1>| {
                if FiggyContext::get(ui.ctx()).is_none()
                    && let Err(error) =
                        FiggyContext::install(ui.ctx(), &installed, FiggyOptions::default())
                {
                    eprintln!("figgy: {error}");
                }
                egui::CentralPanel::default().show(ui, |ui| show_retained(ui, stream));
            },
            stream,
        );
    let mut fill = Vec::new();
    let mut live = Vec::new();
    let mut generate = Vec::new();
    while fill.len() + live.len() < 100_000 {
        let filling = harness.state().filling();
        let t = Instant::now();
        harness.state_mut().step(1.0 / 60.0);
        generate.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        harness.step();
        if let Err(error) = harness.render() {
            eprintln!("render: {error}");
        }
        let ms = t.elapsed().as_secs_f64() * 1e3;
        if filling {
            fill.push(ms);
        } else {
            live.push(ms);
            if live.len() == 120 {
                break;
            }
        }
    }
    // Navigation over the whole history, live samples still arriving: a
    // zoom in to an eighth, a drag back in time and forward, a zoom out to
    // all of it. Each moved frame is a full call over the range shown.
    let mut navigate = Vec::new();
    let center = egui::pos2(640.0, 360.0);
    let mut timed = |harness: &mut egui_kittest::Harness<'_, Retained<1>>| {
        harness.state_mut().step(1.0 / 60.0);
        let t = Instant::now();
        harness.step();
        if let Err(error) = harness.render() {
            eprintln!("render: {error}");
        }
        navigate.push(t.elapsed().as_secs_f64() * 1e3);
    };
    harness.hover_at(center);
    harness.event(egui::Event::Zoom(8.0));
    timed(&mut harness);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(button(center, true));
    timed(&mut harness);
    for k in 1..=60 {
        let dx = if k <= 30 {
            20.0 * k as f32
        } else {
            20.0 * (60 - k) as f32
        };
        harness.event(egui::Event::PointerMoved(center + egui::vec2(dx, 0.0)));
        timed(&mut harness);
    }
    harness.event(button(center, false));
    timed(&mut harness);
    for _ in 0..4 {
        harness.event(egui::Event::Zoom(0.25));
        timed(&mut harness);
    }
    navigate.sort_by(f64::total_cmp);
    let gpu = FiggyContext::get(&harness.ctx)
        .and_then(|figgy| figgy.gpu_memory_bytes().ok())
        .unwrap_or(0);
    let stream = harness.state();
    let generate_fill: f64 = generate[..fill.len()].iter().sum::<f64>() / fill.len().max(1) as f64;
    fill.sort_by(f64::total_cmp);
    live.sort_by(f64::total_cmp);
    let (_, peak) = memory();
    println!(
        "fill {}M in {}M chunks on {adapter}: {} fill frames, median {:.1} ms, max {:.1} ms (+{:.1} ms to generate a chunk); live at {:.0}/s: median {:.2} ms, p95 {:.2} ms; zoom and pan over the history: median {:.1} ms, max {:.1} ms; host buffer {:.0} MiB, peak RSS {:.0} MiB, GPU pool {:.1} MiB",
        stream.target / 1_000_000,
        stream.chunk / 1_000_000,
        fill.len(),
        percentile(&fill, 0.5),
        percentile(&fill, 1.0),
        generate_fill,
        stream.rate,
        percentile(&live, 0.5),
        percentile(&live, 0.95),
        percentile(&navigate, 0.5),
        percentile(&navigate, 1.0),
        stream.host_bytes() as f64 / 1048576.0,
        peak as f64 / 1048576.0,
        gpu as f64 / 1048576.0,
    );
}

/// The interactive demo: the history fills up chunk by chunk, drawn live,
/// then live samples keep arriving.
fn demo(args: &Args) {
    struct App {
        stream: Retained<1>,
        last: Instant,
        frame_ms: f64,
        /// Whether the plot followed the newest samples last frame.
        following: bool,
        /// What the plot showed last frame.
        shown: Shown,
    }
    impl eframe::App for App {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            let now = Instant::now();
            let dt = (now - self.last).as_secs_f64();
            self.frame_ms = 0.9 * self.frame_ms + 0.1 * dt * 1e3;
            self.last = now;
            self.stream.step(dt);
            // The ruler's "Shown" row is filled after the plot, from this
            // frame's response: read before it, the row lagged a frame.
            let mut shown_row = None;
            egui::Panel::top("status").show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Live while the plot follows the newest samples; a pan
                    // back pauses it, and a click here resumes or pauses.
                    let label = if self.following {
                        "Live"
                    } else {
                        "Paused: click to follow"
                    };
                    if ui.selectable_label(self.following, label).clicked() {
                        let plot = egui::Id::unique("egui_figure bench");
                        MonotonicPlot::set_following(ui.ctx(), plot, !self.following);
                    }
                    // The status reads the span in seconds; the ruler's x
                    // is the sample index.
                    let span = self.shown.x.map_or(0.0, |[min, max]| max - min);
                    let seconds = match self.stream.pattern {
                        retained::Pattern::Ruler => span / self.stream.rate,
                        retained::Pattern::Signal => span,
                    };
                    ui.label(self.stream.status(ui.ctx(), self.frame_ms, seconds));
                });
                if self.stream.pattern == retained::Pattern::Ruler {
                    let height = ui.text_style_height(&egui::TextStyle::Body);
                    let width = ui.available_width();
                    let (row, _) =
                        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
                    shown_row = Some(row);
                    ui.label(RULER_HELP);
                }
            });
            let shown = egui::CentralPanel::default()
                .show(ui, |ui| show_retained(ui, &self.stream))
                .inner;
            // The indices shown and how many samples each pixel column of
            // the plot covers, this frame.
            if let (Some(row), Some([min, max])) = (shown_row, shown.x) {
                ui.new_child(egui::UiBuilder::new().max_rect(row))
                    .label(format!(
                        "Shown: samples {:.0} to {:.0}, {:.3} samples per pixel column",
                        min.ceil(),
                        max.floor(),
                        (max - min) / shown.columns.max(1.0),
                    ));
            }
            self.following = shown.following.unwrap_or(true);
            self.shown = shown;
            ui.ctx().request_repaint();
        }
    }
    let stream =
        Retained::<1>::new(demo_target(args), args.chunk, args.rate).with_pattern(args.pattern);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 720.0])
            .with_title("egui_figure: 100 million samples, live"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    let result = eframe::run_native(
        "egui_figure live demo",
        options,
        Box::new(move |cc| {
            if let Some(render_state) = cc.wgpu_render_state.as_ref()
                && let Err(error) =
                    FiggyContext::install(&cc.egui_ctx, render_state, FiggyOptions::default())
            {
                eprintln!("figgy: {error}");
            }
            Ok(Box::new(App {
                stream,
                last: Instant::now(),
                frame_ms: 16.0,
                following: true,
                shown: Shown::default(),
            }))
        }),
    );
    if let Err(error) = result {
        eprintln!("eframe: {error}");
    }
}

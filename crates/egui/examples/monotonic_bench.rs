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
//! instead: `--samples` in the window, `--step` new samples streaming in
//! every frame.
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
}

fn args() -> Args {
    let mut args = Args {
        case: "figure".to_owned(),
        samples: 1_000_000,
        step: 10_000,
        frames: 60,
        demo: false,
    };
    let list: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while let Some(flag) = list.get(i) {
        let value = list.get(i + 1).cloned().unwrap_or_default();
        match flag.as_str() {
            "--case" => args.case = value,
            "--samples" => args.samples = value.parse().unwrap_or(args.samples),
            "--step" => args.step = value.parse().unwrap_or(args.step),
            "--frames" => args.frames = value.parse().unwrap_or(args.frames),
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
fn signal(i: usize) -> f32 {
    let t = i as f64 * 1e-5;
    let noise = ((i as f64 * 12.9898).sin() * 43758.5453).fract() - 0.5;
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

/// The interactive demo: millions of samples streaming in, in a window.
fn demo(args: &Args) {
    struct App {
        state: Figure,
        frames: usize,
        last: Instant,
        frame_ms: f64,
        /// Whether the plot followed the newest samples last frame.
        following: bool,
    }
    impl eframe::App for App {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            let now = Instant::now();
            self.frame_ms = 0.9 * self.frame_ms + 0.1 * (now - self.last).as_secs_f64() * 1e3;
            self.last = now;
            if self.state.stream.frame + 1 < self.frames {
                advance_figure(&mut self.state);
            }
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
                        let plot = MonotonicPlot::new("bench").id();
                        MonotonicPlot::set_following(ui.ctx(), plot, !self.following);
                    }
                    ui.label(format!(
                        "{} samples in view, {} new per frame, {:.1} ms per frame",
                        self.state.stream.window, self.state.stream.step, self.frame_ms
                    ));
                });
            });
            let following = egui::CentralPanel::default()
                .show(ui, |ui| show_figure(ui, &self.state))
                .inner;
            self.following = following.unwrap_or(true);
            ui.ctx().request_repaint();
        }
    }
    // An hour of frames at 60 per second, generated ahead.
    let frames = 60 * 60;
    let state = Figure {
        stream: Stream::new(args.samples, args.step, frames, signal),
        revision: 0,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 720.0])
            .with_title("egui_figure: millions of samples, live"),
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
                state,
                frames,
                last: Instant::now(),
                frame_ms: 16.0,
                following: true,
            }))
        }),
    );
    if let Err(error) = result {
        eprintln!("eframe: {error}");
    }
}

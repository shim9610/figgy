//! Monotonic-x line cost probe (#271): times a monotonic chart through the
//! production calls, `set_monotonic` / `append_monotonic`,
//! `prepare_monotonic` and `paint_prepared` into an offscreen target, and
//! waits for the GPU after every frame. Runs on the native adapter wgpu
//! picks (Metal on macOS) and prints it first.
//!
//! ```text
//! cargo run --locked --release -p figgy-renderer --example monotonic_bench -- <mode> [options]
//!
//! once  --samples N [--reps R]                full call of N samples, then one frame, R times
//! slide --window N --step N --frames F        full call of N samples, then F sliding appends
//! check --samples N --type i16                1x export: the line covers each column's data range
//! zoom  --samples N [--views V,V,..] [--frames F]
//!                                             full call of N samples, then F frames at each view
//!                                             width: every frame a `set_monotonic` of that many
//!                                             samples in view, as a host that zooms and pans
//!
//! --type f64|f32|i16
//!                  f64: a random walk (default); i16: ADC counts on a y axis printed in volts;
//!                  f32: the same counts as f32
//! --views V,V,..   zoom: samples in view, widest first (default 1e9,3e8,1e8,5e7,3e7,1e7,1e6,96;
//!                  views wider than the data are skipped)
//! --scale S        display scale of the 1280x720 chart (default 1)
//! --no-grid        grid lines off
//! --sine A --noise B --spike-every K
//!                  i16 data: a slow sine of A counts plus uniform noise of +/-B counts,
//!                  and every K samples a one-sample spike to +32767 / -32768
//! --y-pad P        i16 y range widened by P counts on each side, so that full-scale
//!                  spikes stay clear of the plot frame in `check`
//! --threads T      the renderer's monotonic threads (`set_monotonic_threads`, #962;
//!                  default: the machine's threads, at most 4)
//! ```
//!
//! The data is generated before the timed calls; an append lends only its
//! new samples, as a host that drops old data would. The frame times are
//! serial (prepare, record, submit, wait), not a display rate: a window adds
//! MSAA, presentation and vsync.
//!
//! `zoom` prints one `ZOOM {...}` JSON line per view and a `MEMORY {...}`
//! line, which `ci/monotonic_zoom_bench.py` collects. In a frame,
//! `set_monotonic` is the CPU reduction on the calling thread; prepare,
//! record+submit and the GPU wait are the draw.

use std::time::Instant;

use renderer::MonotonicRange;
use renderer::layout::{ChartArea, Rect};
use renderer::monotonic::MonotonicElement;
use renderer::{
    Chart, ExportOptions, ExportSource, MonotonicAppend, MonotonicChartDrawItem, MonotonicChartId,
    MonotonicSlices, Renderer, RendererDevice, SeriesConfig,
};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
const SIZE: (u32, u32) = (1280, 720);

struct Options {
    samples: usize,
    reps: usize,
    window: usize,
    step: usize,
    frames: usize,
    kind: Kind,
    views: Vec<usize>,
    scale: f32,
    grid: bool,
    sine: f64,
    noise: i64,
    spike_every: usize,
    y_pad: f64,
    /// `--threads`: the renderer's monotonic threads; `None` keeps its
    /// default (#962).
    threads: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    F64,
    F32,
    I16,
}

fn parse(args: &[String]) -> Options {
    let mut o = Options {
        samples: 100_000_000,
        reps: 6,
        window: 50_000_000,
        step: 250_000,
        frames: 400,
        kind: Kind::F64,
        views: vec![
            1_000_000_000,
            300_000_000,
            100_000_000,
            50_000_000,
            30_000_000,
            10_000_000,
            1_000_000,
            96,
        ],
        scale: 1.0,
        grid: true,
        sine: 20_000.0,
        noise: 512,
        spike_every: 0,
        y_pad: 0.0,
        threads: None,
    };
    let mut i = 0;
    while i < args.len() {
        let value = |i: usize| -> &str {
            args.get(i + 1)
                .map(String::as_str)
                .unwrap_or_else(|| panic!("{} needs a value", args[i]))
        };
        let number = |i: usize| -> f64 { value(i).parse().expect("a number") };
        match args[i].as_str() {
            "--no-grid" => {
                o.grid = false;
                i += 1;
                continue;
            }
            "--samples" => o.samples = number(i) as usize,
            "--reps" => o.reps = number(i) as usize,
            "--window" => o.window = number(i) as usize,
            "--step" => o.step = number(i) as usize,
            "--frames" => o.frames = number(i) as usize,
            "--type" => {
                o.kind = match value(i) {
                    "i16" => Kind::I16,
                    "f32" => Kind::F32,
                    "f64" => Kind::F64,
                    other => panic!("--type takes f64, f32 or i16, not {other}"),
                }
            }
            "--views" => {
                o.views = value(i)
                    .split(',')
                    .map(|v| v.trim().parse::<f64>().expect("a view width") as usize)
                    .collect()
            }
            "--scale" => o.scale = number(i) as f32,
            "--sine" => o.sine = number(i),
            "--noise" => o.noise = number(i) as i64,
            "--spike-every" => o.spike_every = number(i) as usize,
            "--y-pad" => o.y_pad = number(i),
            "--threads" => o.threads = Some(number(i) as usize),
            other => panic!("unknown option {other}"),
        }
        i += 2;
    }
    o
}

/// A random walk with a slow swing.
fn walk(n: usize, seed: u64) -> Vec<f64> {
    let mut s = seed | 1;
    let mut y = 0.0f64;
    (0..n)
        .map(|i| {
            s = lcg(s);
            y += (s >> 33) as f64 / (1u64 << 31) as f64 - 0.5;
            y + 50.0 * (i as f64 * 2e-6).sin()
        })
        .collect()
}

/// ADC-like counts: a slow sine plus uniform noise, and optional
/// one-sample spikes to full scale, alternating in sign.
fn counts(n: usize, seed: u64, o: &Options) -> Vec<i16> {
    counts_as(n, seed, o, |c| c)
}

/// [`counts`] converted to another element type sample by sample, so that
/// a billion f32 samples never sit next to an i16 copy.
fn counts_as<T>(n: usize, seed: u64, o: &Options, to: impl Fn(i16) -> T) -> Vec<T> {
    let mut s = seed | 1;
    (0..n)
        .map(|i| {
            s = lcg(s);
            let noise = ((s >> 33) as i64 % (2 * o.noise + 1)) - o.noise;
            let mut c = (o.sine * (i as f64 * 2e-6).sin()) as i64 + noise;
            if o.spike_every > 0 && i % o.spike_every == o.spike_every / 2 {
                c = if (i / o.spike_every) % 2 == 0 {
                    32767
                } else {
                    -32768
                };
            }
            to(c.clamp(-32768, 32767) as i16)
        })
        .collect()
}

fn lcg(s: u64) -> u64 {
    s.wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407)
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

fn summary(v: &[f64]) -> String {
    if v.is_empty() {
        return "no frames".to_owned();
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let at = |p: f64| s[((s.len() - 1) as f64 * p).round() as usize];
    format!(
        "median {:.3} | p95 {:.3} | max {:.3} ms",
        at(0.5),
        at(0.95),
        s[s.len() - 1]
    )
}

struct Bench {
    r: Renderer,
    id: MonotonicChartId,
    view: renderer::ChartView,
    target: wgpu::Texture,
    surface: (u32, u32),
    volts: bool,
}

impl Bench {
    fn new(o: &Options) -> Self {
        let instance = renderer::gpu::create_instance();
        let adapter = renderer::gpu::request_adapter_blocking(&instance).expect("adapter");
        let info = adapter.get_info();
        println!("adapter: {} ({:?})", info.name, info.backend);
        let (device, queue) = renderer::gpu::request_device_blocking(&adapter).expect("device");
        let gpu = RendererDevice::new(device.clone(), queue).expect("figgy poll thread");
        let mut r = Renderer::try_new(gpu, FORMAT, 64 * 1024 * 1024).expect("renderer");
        if let Some(threads) = o.threads {
            r.set_monotonic_threads(threads);
        }
        println!("monotonic threads: {}", r.monotonic_threads());
        let mut config = renderer::default::default_config();
        config.chart_area = ChartArea(Rect {
            x: 0,
            y: 0,
            width: SIZE.0,
            height: SIZE.1,
        });
        config.grid.show_major_x = o.grid;
        config.grid.show_major_y = o.grid;
        if o.kind != Kind::F64 {
            // The data stays in counts; the y axis prints volts (#273).
            let mut chart = Chart::new(config);
            chart.set_y_range(-32768.0 - o.y_pad, 32767.0 + o.y_pad);
            config = chart.with_y_unit(5.0 / 32768.0, 0.0).config().clone();
        }
        let series = vec![SeriesConfig::monotonic_line("m", "g", 0)];
        let id = r.register_monotonic_chart(config, series).expect("chart");
        let surface = (
            (SIZE.0 as f32 * o.scale) as u32,
            (SIZE.1 as f32 * o.scale) as u32,
        );
        let area = r
            .monotonic_chart_ref(id)
            .expect("config")
            .config()
            .chart_area
            .0;
        r.monotonic_chart(id)
            .and_then(|mut chart| chart.resize(area, None, Some(surface), &[]))
            .expect("display");
        let (display, rect, scale) = r
            .monotonic_chart_ref(id)
            .expect("display config")
            .display_config();
        let view = r
            .create_chart_view(
                &Chart::new(display.into_owned()),
                rect,
                renderer::ViewOptions::new().with_display_scale(scale),
            )
            .expect("view");
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("monotonic bench target"),
            size: wgpu::Extent3d {
                width: surface.0,
                height: surface.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        println!(
            "chart {}x{} at scale {} ({}x{} px), grid {}, {}",
            SIZE.0,
            SIZE.1,
            o.scale,
            surface.0,
            surface.1,
            if o.grid { "on" } else { "off" },
            match o.kind {
                Kind::I16 => "i16 counts, y axis in volts",
                Kind::F32 => "f32 counts, y axis in volts",
                Kind::F64 => "f64, autoscaled",
            }
        );
        Self {
            r,
            id,
            view,
            target,
            surface,
            volts: o.kind != Kind::F64,
        }
    }

    /// The full call's range: a fixed x range keeps the volts y range.
    fn range(&self, len: usize) -> MonotonicRange {
        if self.volts {
            MonotonicRange::X {
                min: 0.0,
                max: (len - 1) as f64,
            }
        } else {
            MonotonicRange::Autoscale
        }
    }

    fn set<T: MonotonicElement>(&mut self, data: &[T]) -> renderer::MonotonicUpdate {
        let channels = [data];
        let range = self.range(data.len());
        self.r
            .monotonic_chart(self.id)
            .and_then(|mut chart| {
                chart.set_monotonic("g", &MonotonicSlices::new(0.0, 1.0, &channels), range)
            })
            .expect("set_monotonic")
    }

    /// `prepare_monotonic`, then the frame painted into the target,
    /// submitted and waited for: (prepare, record and submit, GPU wait) ms.
    fn frame(&mut self) -> (f64, f64, f64) {
        let t0 = Instant::now();
        let prepared = self
            .r
            .prepare_monotonic(&mut [MonotonicChartDrawItem {
                chart: self.id,
                view: &mut self.view,
            }])
            .expect("prepare");
        let prepare = ms(t0);
        let t1 = Instant::now();
        let view = self.target.create_view(&Default::default());
        let mut encoder = self.r.device().create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("monotonic bench frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.r
                .paint_prepared(&mut pass, self.surface, &prepared)
                .expect("paint");
        }
        self.r.queue().submit([encoder.finish()]);
        let record = ms(t1);
        let t2 = Instant::now();
        self.r.wait_idle().expect("wait");
        (prepare, record, ms(t2))
    }
}

fn once<T: MonotonicElement>(data: &[T], o: &Options) {
    let mut b = Bench::new(o);
    for rep in 0..o.reps {
        let t0 = Instant::now();
        let update = b.set(data);
        let set = ms(t0);
        let (prepare, record, gpu) = b.frame();
        println!(
            "rep {rep}: set_monotonic {set:.3} | prepare {prepare:.3} | record+submit {record:.3} | gpu wait {gpu:.3} | total {:.3} ms ({} samples)",
            ms(t0),
            update.len
        );
    }
}

fn slide<T: MonotonicElement>(data: &[T], o: &Options) {
    let mut b = Bench::new(o);
    let t0 = Instant::now();
    b.set(&data[..o.window]);
    let set = ms(t0);
    let (prepare, _, gpu) = b.frame();
    println!(
        "window of {}: set_monotonic {set:.3} | prepare {prepare:.3} | gpu wait {gpu:.3} ms",
        o.window
    );
    let mut times: [Vec<f64>; 5] = Default::default();
    let started = Instant::now();
    for k in 0..o.frames {
        let from = o.window + k * o.step;
        let new = [&data[from..from + o.step]];
        let t0 = Instant::now();
        b.r.monotonic_chart(b.id)
            .and_then(|mut chart| {
                chart.append_monotonic(
                    "g",
                    &MonotonicSlices::new(0.0, 1.0, &new),
                    MonotonicAppend::new(true),
                )
            })
            .expect("append_monotonic");
        let append = ms(t0);
        let (prepare, record, gpu) = b.frame();
        for (v, t) in times.iter_mut().zip([append, prepare, record, gpu, ms(t0)]) {
            v.push(t);
        }
    }
    let wall = started.elapsed().as_secs_f64();
    for (name, v) in [
        "append_monotonic",
        "prepare_monotonic",
        "record+submit",
        "gpu wait",
        "frame",
    ]
    .iter()
    .zip(&times)
    {
        println!("{name:<18} {}", summary(v));
    }
    println!(
        "{} frames of {} new samples in {wall:.3} s: {:.1} frames/s",
        o.frames,
        o.step,
        o.frames as f64 / wall
    );
}

/// Exports the chart at 1x and checks, per pixel column of the plot, that
/// the drawn line covers the data's min..max there within 1.5 px (the line
/// is looked for in the column and its two neighbours, away from the plot
/// frame), and that every spike is a kept point.
fn check(data: &[i16], o: &Options) {
    // The 1x export reuses the screen's envelope only at the screen's own
    // scale; at another scale it would need the source.
    assert!(
        o.scale == 1.0,
        "check exports at 1x and takes --scale 1 only, not {}",
        o.scale
    );
    let mut b = Bench::new(o);
    let update = b.set(data);
    let config =
        b.r.monotonic_chart_ref(b.id)
            .expect("config")
            .config()
            .clone();
    let area = config.data_area().expect("data area").0;
    let (y_min, y_max) = (config.left_y.min, config.left_y.max);
    let image =
        b.r.export_rgba_blocking(
            ExportSource::Monotonic {
                chart: b.id,
                monotonic: &[],
            },
            ExportOptions::panel(1.0),
        )
        .expect("export");
    let (x0, x1) = update.x_range;
    let columns = area.width as usize;
    let mut low = vec![i16::MAX; columns];
    let mut high = vec![i16::MIN; columns];
    for (i, v) in data.iter().enumerate() {
        let c = ((i as f64 - x0) / (x1 - x0) * columns as f64).floor() as usize;
        let c = c.min(columns - 1);
        low[c] = low[c].min(*v);
        high[c] = high[c].max(*v);
    }
    let row_of =
        |v: i16| area.y as f64 + (y_max - f64::from(v)) / (y_max - y_min) * area.height as f64;
    let ink = |x: usize, y: usize| {
        let p = &image.rgba[(y * image.width as usize + x) * 4..][..4];
        p[3] > 60 && 255 - p[0].min(p[1]).min(p[2]) > 60
    };
    let rows = area.y as usize + 4..(area.y + area.height) as usize - 4;
    let (mut missed, mut worst) = (0, 0.0f64);
    for c in 6..columns - 6 {
        let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
        for x in c - 1..=c + 1 {
            for y in rows.clone() {
                if ink(area.x as usize + x, y) {
                    top = top.min(y as f64);
                    bottom = bottom.max(y as f64 + 1.0);
                }
            }
        }
        let miss = (top - row_of(high[c]))
            .max(row_of(low[c]) - bottom)
            .max(0.0);
        if miss > 1.5 {
            missed += 1;
        }
        worst = worst.max(miss);
    }
    println!(
        "columns whose data range the line misses by more than 1.5 px: {missed} of {}; worst {worst:.2} px",
        columns - 12
    );
    if o.spike_every > 0 {
        let spikes: Vec<usize> = (o.spike_every / 2..data.len())
            .step_by(o.spike_every)
            .collect();
        let kept = spikes
            .iter()
            .filter(|&&i| {
                b.r.monotonic_chart_ref(b.id)
                    .expect("kept point")
                    .kept_point("m", i)
                    .expect("kept point")
                    == Some((i as f64, f64::from(data[i])))
            })
            .count();
        println!("spikes kept as envelope points: {kept} of {}", spikes.len());
    }
}

/// The p-th quantile of `v` (sorted in place).
fn quantile(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// Peak resident memory of this process in bytes, where the OS tells it
/// without a dependency (Linux); the harness measures it from outside
/// everywhere.
fn peak_rss() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// The full view once (the first call of the process, pipelines included),
/// then `frames` frames at every view width: each a `set_monotonic` of a
/// centred range of that many samples, panned a little every frame, and a
/// frame waited for. One warm-up frame per view is not counted.
fn zoom<T: MonotonicElement>(data: &[T], o: &Options) {
    let n = data.len();
    let mut b = Bench::new(o);
    let set_x = |b: &mut Bench, min: f64, max: f64| {
        let channels = [data];
        b.r.monotonic_chart(b.id)
            .and_then(|mut chart| {
                chart.set_monotonic(
                    "g",
                    &MonotonicSlices::new(0.0, 1.0, &channels),
                    MonotonicRange::X { min, max },
                )
            })
            .expect("set_monotonic")
    };
    let t0 = Instant::now();
    set_x(&mut b, 0.0, (n - 1) as f64);
    let first_set = ms(t0);
    let (prepare, record, gpu) = b.frame();
    println!(
        "FIRST {{\"samples\":{n},\"set_ms\":{first_set:.3},\"prepare_ms\":{prepare:.3},\"record_ms\":{record:.3},\"gpu_ms\":{gpu:.3},\"total_ms\":{:.3}}}",
        ms(t0)
    );
    let frames = o.frames.max(1);
    for &view in o.views.iter().filter(|&&v| v >= 2 && v <= n) {
        let span = (view - 1) as f64;
        // Pan by 1/200 of the view, back and forth, inside the data.
        let room = (n - view) as f64;
        let step = (span / 200.0).min(room / 4.0);
        let centre = room / 2.0;
        let mut t: [Vec<f64>; 5] = Default::default();
        for k in 0..=frames {
            let offset = [0.0, step, 0.0, -step][k % 4];
            let min = (centre + offset).clamp(0.0, room).floor();
            let t0 = Instant::now();
            let update = set_x(&mut b, min, min + span);
            let set = ms(t0);
            let (prepare, record, gpu) = b.frame();
            if k == 0 {
                assert!(update.len == n, "the update reports the source length");
                continue;
            }
            for (v, x) in t.iter_mut().zip([set, prepare, record, gpu, ms(t0)]) {
                v.push(x);
            }
        }
        let [set, prepare, record, gpu, total] = &mut t;
        println!(
            "ZOOM {{\"view\":{view},\"frames\":{frames},\"set_p50_ms\":{:.3},\"set_p95_ms\":{:.3},\"prepare_p50_ms\":{:.3},\"record_p50_ms\":{:.3},\"gpu_p50_ms\":{:.3},\"gpu_p95_ms\":{:.3},\"frame_p50_ms\":{:.3},\"frame_p95_ms\":{:.3},\"fps\":{:.2}}}",
            quantile(set, 0.5),
            quantile(set, 0.95),
            quantile(prepare, 0.5),
            quantile(record, 0.5),
            quantile(gpu, 0.5),
            quantile(gpu, 0.95),
            quantile(total, 0.5),
            quantile(total, 0.95),
            frames as f64 / (total.iter().sum::<f64>() / 1e3),
        );
    }
    let usage = b.r.gpu_memory_usage();
    let allocator = b.r.device().generate_allocator_report();
    println!(
        "MEMORY {{\"data_bytes\":{},\"figgy_gpu_bytes\":{},\"figgy_gpu_peak_bytes\":{},\"figgy_pool_bytes\":{},\"allocator_reserved_bytes\":{},\"allocator_allocated_bytes\":{},\"peak_rss_bytes\":{}}}",
        std::mem::size_of_val(data),
        usage.total_bytes(),
        usage.peak_bytes(),
        usage.pool_bytes(),
        allocator
            .as_ref()
            .map_or("null".to_owned(), |a| a.total_reserved_bytes.to_string()),
        allocator
            .as_ref()
            .map_or("null".to_owned(), |a| a.total_allocated_bytes.to_string()),
        peak_rss().map_or("null".to_owned(), |b| b.to_string()),
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("once");
    let o = parse(args.get(1..).unwrap_or(&[]));
    let n = match mode {
        "slide" => o.window + o.step * o.frames,
        _ => o.samples,
    };
    let t = Instant::now();
    if o.kind == Kind::F32 {
        let data = counts_as(n, 3, &o, f32::from);
        println!("{n} f32 samples generated in {:.0} ms", ms(t));
        match mode {
            "once" => once(&data, &o),
            "slide" => slide(&data, &o),
            "zoom" => zoom(&data, &o),
            "check" => panic!("check takes --type i16"),
            other => panic!("unknown mode {other}"),
        }
    } else if o.kind == Kind::I16 {
        let data = counts(n, 3, &o);
        println!("{n} i16 samples generated in {:.0} ms", ms(t));
        match mode {
            "once" => once(&data, &o),
            "slide" => slide(&data, &o),
            "zoom" => zoom(&data, &o),
            "check" => check(&data, &o),
            other => panic!("unknown mode {other}"),
        }
    } else {
        let data = walk(n, 1);
        println!("{n} f64 samples generated in {:.0} ms", ms(t));
        match mode {
            "once" => once(&data, &o),
            "slide" => slide(&data, &o),
            "zoom" => zoom(&data, &o),
            "check" => panic!("check takes --type i16"),
            other => panic!("unknown mode {other}"),
        }
    }
}

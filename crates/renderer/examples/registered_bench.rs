//! Registered-chart cost probe: the calls an offscreen host such as a Python
//! wrapper makes for one large line, timed one by one. Runs on the native
//! adapter wgpu picks (Metal on macOS) and prints it first.
//!
//! ```text
//! cargo run --locked --release -p figgy-renderer --example registered_bench -- [--points N] [--series S] [--reps R]
//! ```
//!
//! Prints, in milliseconds:
//! - `renderer`: the first `Renderer::try_new` of the process, then a second;
//! - `hilo column`: `add_hilo_column` of each f64 column;
//! - `first draw`: the first `prepare_registered`, paint, copy to a buffer
//!   and GPU wait;
//! - `xlim redraw` and `color redraw`: the median of R edits and redraws;
//! - `first pick`: the first pick after the last edit, resolved, and a
//!   second pick at the same place.

use std::time::Instant;

use renderer::data_config::{DataLineStyleConfig, LineInterpolation, XySeries};
use renderer::layout::{ChartArea, Rect};
use renderer::line::LineStylePreset;
use renderer::{
    Chart, ChartId, Color, Config, DataRenderType, GpuPickRequest, RegisteredChartDrawItem,
    Renderer, RendererDevice, SeriesConfig,
};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SIZE: (u32, u32) = (960, 600);

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn line(id: &str, x: &str, y: &str, color: Color) -> SeriesConfig {
    SeriesConfig::new(
        id,
        x,
        y,
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_style(LineStylePreset::Solid)
                .with_line_color(color)
                .with_line_width(1.5)
                .with_fill(None)
                .with_fill_color(None)
                .with_interpolation(LineInterpolation::Linear),
        )),
    )
}

struct Target {
    texture: wgpu::Texture,
    readback: wgpu::Buffer,
}

impl Target {
    fn new(device: &wgpu::Device) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("registered bench target"),
            size: wgpu::Extent3d {
                width: SIZE.0,
                height: SIZE.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("registered bench readback"),
            size: (SIZE.0 * 4 * SIZE.1) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self { texture, readback }
    }
}

/// One frame as an offscreen host renders it: prepare, paint, copy the
/// target to a buffer, wait for the GPU.
fn frame(r: &mut Renderer, id: ChartId, target: &Target) {
    let (config, panel, scale) = r.chart(id).unwrap().display_config();
    let chart = Chart::new(config.into_owned());
    let mut view = r
        .create_chart_view(
            &chart,
            panel,
            renderer::ViewOptions::new().with_display_scale(scale),
        )
        .unwrap();
    let prepared = r
        .prepare_registered(&mut [RegisteredChartDrawItem {
            chart_id: id,
            view: &mut view,
        }])
        .expect("prepare");
    let texture_view = target.texture.create_view(&Default::default());
    let mut encoder = r.device().create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("registered bench frame"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &texture_view,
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
        r.paint_prepared(&mut pass, SIZE, &prepared).expect("paint");
    }
    encoder.copy_texture_to_buffer(
        target.texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &target.readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIZE.0 * 4),
                rows_per_image: Some(SIZE.1),
            },
        },
        wgpu::Extent3d {
            width: SIZE.0,
            height: SIZE.1,
            depth_or_array_layers: 1,
        },
    );
    r.queue().submit([encoder.finish()]);
    r.wait_idle().expect("wait");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut points = 5_000_000usize;
    let mut series_count = 1usize;
    let mut reps = 6usize;
    let mut i = 0;
    while i < args.len() {
        let n: usize = args
            .get(i + 1)
            .and_then(|v| v.parse::<f64>().ok())
            .expect("a number") as usize;
        match args[i].as_str() {
            "--points" => points = n,
            "--series" => series_count = n,
            "--reps" => reps = n,
            other => panic!("unknown option {other}"),
        }
        i += 2;
    }

    let instance = renderer::gpu::create_instance();
    let adapter = renderer::gpu::request_adapter_blocking(&instance).expect("adapter");
    let info = adapter.get_info();
    println!("adapter: {} ({:?})", info.name, info.backend);
    let (device, queue) = renderer::gpu::request_device_blocking(&adapter).expect("device");

    let t = Instant::now();
    let first = Renderer::try_new(
        RendererDevice::new(device.clone(), queue.clone()).expect("figgy poll thread"),
        FORMAT,
        64 * 1024 * 1024,
    )
    .expect("renderer");
    let first_renderer = ms(t);
    drop(first);
    let t = Instant::now();
    let mut r = Renderer::try_new(
        RendererDevice::new(device.clone(), queue).expect("figgy poll thread"),
        FORMAT,
        64 * 1024 * 1024,
    )
    .expect("renderer");
    println!(
        "renderer: first {first_renderer:.2} ms, second {:.2} ms",
        ms(t)
    );
    let picking = std::env::var_os("BENCH_NO_PICK").is_none();
    if picking {
        let t = Instant::now();
        r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
            .unwrap();
        println!("enable picking: {:.2} ms", ms(t));
    }

    // y = sin(x) + 0.2 cos(4x) + noise, as the report's repro draws it.
    let x: Vec<f64> = (0..points)
        .map(|i| 100.0 * i as f64 / (points - 1) as f64)
        .collect();
    let mut s = 1u64;
    let mut noise = || {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((s >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 0.35
    };
    // A host's own source, as a wrapper over a foreign array writes it:
    // one `write_pair` per value (#692).
    struct PerValue<'a>(&'a [f64]);
    impl renderer::HiLoColumnSource for PerValue<'_> {
        fn len(&self) -> usize {
            self.0.len()
        }
        fn write_pairs(&self, dst: &mut renderer::ColumnPairWriter<'_>) {
            for (i, &v) in self.0.iter().enumerate() {
                let hi = v as f32;
                dst.write_pair(i, hi, (v - hi as f64) as f32);
            }
        }
    }
    let mut per_value = Vec::new();
    for k in 0..3 {
        let t = Instant::now();
        r.add_hilo_column(format!("pv{k}").as_str(), &PerValue(&x))
            .unwrap();
        per_value.push(ms(t));
        r.remove_column(format!("pv{k}").as_str()).unwrap();
        r.process_pending_maintenance().unwrap();
    }
    println!(
        "per-value hilo source ({points} f64): {}",
        per_value
            .iter()
            .map(|v| format!("{v:.2}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut hilo = Vec::new();
    let t = Instant::now();
    r.add_hilo_column("x", &x).unwrap();
    hilo.push(ms(t));
    let palette = [
        Color::from_rgb8(31, 119, 180),
        Color::from_rgb8(255, 127, 14),
        Color::from_rgb8(44, 160, 44),
        Color::from_rgb8(214, 39, 40),
    ];
    let mut series = Vec::new();
    for k in 0..series_count {
        let y: Vec<f64> = x
            .iter()
            .map(|&x| (x + k as f64).sin() + 0.2 * (4.0 * x).cos() + noise())
            .collect();
        let name = format!("y{k}");
        let t = Instant::now();
        r.add_hilo_column(name.as_str(), &y).unwrap();
        hilo.push(ms(t));
        series.push(line(
            &format!("s{k}"),
            "x",
            &name,
            palette[k % palette.len()],
        ));
    }
    println!(
        "hilo column ({points} f64): {}",
        hilo.iter()
            .map(|v| format!("{v:.2}"))
            .collect::<Vec<_>>()
            .join(", ")
    );

    let mut config: Config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: SIZE.0,
        height: SIZE.1,
    });
    let id = r.register_chart(config, series.clone()).unwrap();
    let target = Target::new(&device);
    let t = Instant::now();
    frame(&mut r, id, &target);
    println!("first draw: {:.2} ms", ms(t));

    let mut same = Vec::new();
    for _ in 0..reps {
        let t = Instant::now();
        frame(&mut r, id, &target);
        same.push(ms(t));
    }
    println!("unchanged redraw: median {:.2} ms", median(&mut same));

    let mut xlim = Vec::new();
    for k in 1..=reps {
        let mut chart = Chart::new(r.chart(id).unwrap().config().clone());
        chart.set_x_range(k as f64 * 0.2, 100.0 + k as f64 * 0.2);
        r.chart_mut(id)
            .unwrap()
            .set_config(chart.config().clone())
            .unwrap();
        let t = Instant::now();
        frame(&mut r, id, &target);
        xlim.push(ms(t));
    }
    let mut color = Vec::new();
    for k in 1..=reps {
        let mut edited = series.clone();
        edited[0] = line("s0", "x", "y0", palette[k % palette.len()]);
        r.chart_mut(id).unwrap().set_series(edited).unwrap();
        let t = Instant::now();
        frame(&mut r, id, &target);
        color.push(ms(t));
    }
    println!(
        "xlim redraw: median {:.2} ms | color redraw: median {:.2} ms",
        median(&mut xlim),
        median(&mut color)
    );

    if !picking {
        return;
    }
    let (config, panel, scale) = r.chart(id).unwrap().display_config();
    let area = config.data_area().unwrap().0;
    let at = [
        (area.x + area.width / 2) as f32,
        (area.y + area.height / 2) as f32,
    ];
    let pick = |r: &mut Renderer| {
        let t = Instant::now();
        let result = r
            .chart_mut(id)
            .unwrap()
            .pick(GpuPickRequest::new(at, panel, scale, 40.0))
            .unwrap()
            .resolve_full_blocking()
            .unwrap();
        (ms(t), result.hit.map(|hit| hit.series_id))
    };
    let (first_pick, first_hit) = pick(&mut r);
    let (second_pick, second_hit) = pick(&mut r);
    println!(
        "first pick: {first_pick:.2} ms ({first_hit:?}) | second pick: {second_pick:.2} ms ({second_hit:?})"
    );
}

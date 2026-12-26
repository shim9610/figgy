//! Annotation layer pan cost (#603): a full-screen chart with a data-anchored
//! annotation layer, panned along x one frame at a time, as a host drags it.
//! Each frame edits the x range, prepares the kept view and paints it into an
//! offscreen target, then waits for the GPU. The same pan without the layer is
//! the baseline, so the difference is what the layer costs per frame.
//!
//! ```text
//! cargo run --locked --release -p figgy-renderer --example annotation_pan_bench -- [--items N] [--reps R] [--width W] [--height H]
//! ```
//!
//! Prints the adapter, then, in milliseconds, the median pan frame with the
//! layer, without it, and the difference.

use std::time::Instant;

use renderer::data_config::{DataLineStyleConfig, LineInterpolation, XySeries};
use renderer::layout::{ChartArea, Rect};
use renderer::line::LineStylePreset;
use renderer::{
    Anchor, Annotation, AnnotationAxis, AnnotationKind, Chart, ChartId, Color, Config,
    DataRenderType, RegisteredChartDrawItem, Renderer, RendererDevice, SeriesConfig,
};
use renderer::{AnnotationLineStyle, ArrowStyle, BoxStyle, ShapeStyle};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// `n` items cycling through a boxed note, a labelled arrow, a dashed
/// reference line, a bordered ellipse, a polygon and a span, spread over
/// x in 0..100.
fn items(n: usize) -> Vec<Annotation> {
    let text = |s: String| renderer::text::RichText::plain(&s, Color::BLACK, 12.0, "");
    let line = |color: Color, width: f32, style: LineStylePreset| {
        AnnotationLineStyle::new()
            .with_color(color)
            .with_width(width)
            .with_style(style)
    };
    (0..n)
        .map(|k| {
            let x = 100.0 * (k as f64 + 0.5) / n as f64;
            let y = ((k * 37) % 17) as f64 / 17.0 * 1.6 - 0.8;
            let data = |dx: f64, dy: f64| Anchor::Data {
                x: x + dx,
                y: y + dy,
            };
            Annotation::new(match k % 6 {
                0 => AnnotationKind::Text {
                    anchor: data(0.0, 0.0),
                    text: text(format!("note {k}: {x:.1}")),
                    box_style: Some(
                        BoxStyle::new()
                            .with_fill(Color::new(1.0, 1.0, 0.9, 0.9))
                            .with_border_color(Color::BLACK)
                            .with_border_width(1.0)
                            .with_padding(4.0),
                    ),
                    align: Default::default(),
                    angle_degrees: None,
                },
                1 => AnnotationKind::Arrow {
                    from: data(-1.5, -0.3),
                    to: data(0.0, 0.0),
                    style: ArrowStyle::new().with_line(line(
                        Color::new(0.1, 0.5, 0.1, 1.0),
                        1.5,
                        LineStylePreset::Solid,
                    )),
                    text: Some(text(format!("peak {k}"))),
                },
                2 => AnnotationKind::ReferenceLine {
                    below: false,
                    axis: AnnotationAxis::X,
                    value: x,
                    style: line(Color::new(0.8, 0.1, 0.1, 1.0), 1.0, LineStylePreset::Dash),
                    label: Some(text(format!("t{k}"))),
                },
                3 => AnnotationKind::Ellipse {
                    from: data(-1.0, -0.15),
                    to: data(1.0, 0.15),
                    style: ShapeStyle::new()
                        .with_fill(Some(Color::new(0.0, 0.6, 0.9, 0.3)))
                        .with_border(line(Color::BLACK, 1.0, LineStylePreset::Solid)),
                },
                4 => AnnotationKind::Polygon {
                    vertices: vec![data(-1.0, -0.2), data(1.0, -0.1), data(0.0, 0.25)],
                    style: ShapeStyle::new()
                        .with_fill(Some(Color::new(0.9, 0.5, 0.0, 0.4)))
                        .with_border(line(
                            Color::new(0.3, 0.1, 0.0, 1.0),
                            1.5,
                            LineStylePreset::Dot,
                        )),
                },
                _ => AnnotationKind::Span {
                    axis: AnnotationAxis::X,
                    from: x - 0.4,
                    to: x + 0.4,
                    fill: Color::new(0.2, 0.4, 1.0, 0.15),
                },
            })
        })
        .collect()
}

struct Target {
    texture: wgpu::Texture,
    size: (u32, u32),
}

/// Pan `reps` frames, each moving the x range by 0.37 of a unit, through
/// one kept view: the first frame (view, prepare and paint, with any
/// pipeline it compiles) and the median pan frame.
fn pan(r: &mut Renderer, id: ChartId, target: &Target, reps: usize) -> (f64, f64) {
    let first = Instant::now();
    let (config, panel, scale) = r.chart(id).unwrap().display_config();
    let chart = Chart::new(config.into_owned());
    let mut view = r
        .create_chart_view(
            &chart,
            panel,
            renderer::ViewOptions::new().with_display_scale(scale),
        )
        .unwrap();
    let mut times = Vec::with_capacity(reps);
    let mut first_frame = 0.0;
    for k in 0..reps + 3 {
        let mut chart = Chart::new(r.chart(id).unwrap().config().clone());
        let x0 = 20.0 + k as f64 * 0.37;
        chart.set_x_range(x0, x0 + 60.0);
        r.chart_mut(id)
            .unwrap()
            .set_config(chart.config().clone())
            .unwrap();
        let t = Instant::now();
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
                label: Some("annotation pan bench frame"),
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
            r.paint_prepared(&mut pass, target.size, &prepared)
                .expect("paint");
        }
        r.queue().submit([encoder.finish()]);
        r.wait_idle().expect("wait");
        if k == 0 {
            first_frame = ms(first);
        }
        // The first frames compile and allocate; they are not a pan.
        if k >= 3 {
            times.push(ms(t));
        }
    }
    (first_frame, median(&mut times))
}

/// The process's peak resident memory, from `/proc` where there is one.
fn peak_rss_mib() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kib: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib / 1024.0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut n, mut reps, mut width, mut height) = (60usize, 30usize, 1920u32, 1080u32);
    let mut i = 0;
    while i < args.len() {
        let v: usize = args
            .get(i + 1)
            .and_then(|v| v.parse().ok())
            .expect("a number");
        match args[i].as_str() {
            "--items" => n = v,
            "--reps" => reps = v,
            "--width" => width = v as u32,
            "--height" => height = v as u32,
            other => panic!("unknown option {other}"),
        }
        i += 2;
    }
    let instance = renderer::gpu::create_instance();
    let adapter = renderer::gpu::request_adapter_blocking(&instance).expect("adapter");
    let info = adapter.get_info();
    println!("adapter: {} ({:?})", info.name, info.backend);
    let (device, queue) = renderer::gpu::request_device_blocking(&adapter).expect("device");
    let mut r = Renderer::try_new(
        RendererDevice::new(device.clone(), queue).expect("figgy poll thread"),
        FORMAT,
        128 * 1024 * 1024,
    )
    .expect("renderer");

    let x: Vec<f64> = (0..2000).map(|i| i as f64 * 0.05).collect();
    let y: Vec<f64> = x.iter().map(|x| (x * 0.7).sin()).collect();
    r.add_column("x", &x).unwrap();
    r.add_column("y", &y).unwrap();
    let series = vec![SeriesConfig::new(
        "s",
        "x",
        "y",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_style(LineStylePreset::Solid)
                .with_line_color(Color::from_rgb8(31, 119, 180))
                .with_line_width(1.5)
                .with_fill(None)
                .with_fill_color(None)
                .with_interpolation(LineInterpolation::Linear),
        )),
    )];
    let target = Target {
        texture: device.create_texture(&wgpu::TextureDescriptor {
            label: Some("annotation pan bench target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        }),
        size: (width, height),
    };
    let mut config: Config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width,
        height,
    });
    let mut annotated = config.clone();
    annotated.annotations.items = items(n);
    let with = r.register_chart(annotated, series.clone()).unwrap();
    let without = r.register_chart(config, series).unwrap();
    // The annotated chart first, so its first frame pays the pipelines the
    // layer adds.
    let (first, layer) = pan(&mut r, with, &target, reps);
    let (_, bare) = pan(&mut r, without, &target, reps);
    println!(
        "{width}x{height}, {n} items, median of {reps} pan frames: with the layer {layer:.2} ms, without {bare:.2} ms, layer {:.2} ms; first annotated frame {first:.2} ms; peak RSS {}",
        layer - bare,
        peak_rss_mib().map_or("n/a".into(), |m| format!("{m:.0} MiB"))
    );
}

//! The map benchmark (#699, G9): an imported archive drawn by the renderer's
//! map chart over a scripted fly-through, headless.
//!
//! ```text
//! cargo run --release -p figgy-geo --example map_bench -- countries.pmtiles [WIDTH HEIGHT]
//! ```
//!
//! Prints one JSON object: the first frame (registration, pipeline
//! creation, the first tiles' upload and the draw, to the GPU's
//! completion), the later frames' median and p99 (prepare, draw and GPU
//! completion), the prepare alone (the CPU's camera update and tile
//! uploads), the first pick on the last view and the median of ten more,
//! the tile arena's size, and the process's peak RSS.

use std::time::Instant;

use figgy_geo::PmTilesSource;
use renderer::{Color, MapCamera, MapConfig, MapLabelStyle, MapLayerStyle, Renderer};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or("usage: map_bench ARCHIVE [WIDTH HEIGHT]")?;
    let width: u32 = args.next().map_or(Ok(1920), |a| a.parse())?;
    let height: u32 = args.next().map_or(Ok(1080), |a| a.parse())?;
    let source = PmTilesSource::open(&path)?;

    let start = Instant::now();
    let mut renderer = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    let gpu = renderer.renderer_device();
    let device = gpu.device().clone();
    let queue = gpu.queue().clone();
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("map bench target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let draw = |frame: &renderer::MapFrame| {
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("map bench"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            frame.draw(&mut pass);
        }
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).map(|_| ())
    };

    // Every layer drawn: fills, lines and points in their own colours.
    let palette = [
        Color::new(0.80, 0.86, 0.74, 1.0),
        Color::new(0.35, 0.40, 0.55, 1.0),
        Color::new(0.85, 0.30, 0.20, 1.0),
    ];
    // FIGGY_MAP_BENCH_LABELS=1 draws each layer's labels (#699 phase 5)
    // with the documented style.
    let labels = std::env::var_os("FIGGY_MAP_BENCH_LABELS").is_some_and(|v| v == "1");
    let mut config = MapConfig::new(MapCamera::new(0.0, 20.0, 1.0), Color::WHITE);
    for layer in 0..8u32 {
        let style = MapLayerStyle::new(layer)
            .with_fill(palette[0])
            .with_line(palette[1], 1.0)
            .with_point(palette[2], 2.5);
        config = config.with_layer(if labels {
            style.with_label(MapLabelStyle::new())
        } else {
            style
        });
    }
    let map = renderer.register_map_chart(config)?;
    let size = (width, height);
    let first = {
        let frame = renderer.map_chart(map)?.prepare(&source, size, 1.0)?;
        draw(&frame)?;
        start.elapsed().as_secs_f64()
    };

    // With FIGGY_MAP_BENCH_PNG set, the first view and the last are saved
    // as PNG (`<path>-first.png`, `<path>-last.png`), to look at.
    let png = std::env::var_os("FIGGY_MAP_BENCH_PNG");
    if let Some(png) = &png {
        let bytes = renderer.map_chart(map)?.export_png_blocking(
            &source,
            size,
            renderer::ExportOptions::panel(1.0),
        )?;
        std::fs::write(format!("{}-first.png", png.to_string_lossy()), bytes)?;
    }

    // The fly-through: from the whole world to Europe at zoom 7, panning.
    let steps = 240;
    let mut total = Vec::with_capacity(steps);
    let mut prepare = Vec::with_capacity(steps);
    let mut draws = 0usize;
    for step in 0..steps {
        let t = step as f64 / (steps - 1) as f64;
        let mut chart = renderer.map_chart(map)?;
        chart.edit_config(|c| {
            c.camera = MapCamera::new(-20.0 + 30.0 * t, 20.0 + 28.0 * t, 1.0 + 6.0 * t);
        })?;
        let begin = Instant::now();
        let frame = chart.prepare(&source, size, 1.0)?;
        let prepared = begin.elapsed().as_secs_f64();
        draw(&frame)?;
        total.push(begin.elapsed().as_secs_f64());
        prepare.push(prepared);
        draws += frame.pending_tiles();
    }
    // Picks on the last view: the first one, then the median of ten
    // across the frame.
    let last = renderer.map_chart(map)?.prepare(&source, size, 1.0)?;
    let at = |k: u32| {
        [
            width as f32 * (0.1 + 0.08 * k as f32),
            height as f32 * (0.5 + 0.03 * k as f32),
        ]
    };
    let begin = Instant::now();
    last.pick(at(0))?.resolve_blocking()?;
    let first_pick = begin.elapsed().as_secs_f64();
    let mut picks = Vec::with_capacity(10);
    for k in 1..=10 {
        let begin = Instant::now();
        last.pick(at(k))?.resolve_blocking()?;
        picks.push(begin.elapsed().as_secs_f64());
    }
    if let Some(png) = &png {
        let bytes = renderer.map_chart(map)?.export_png_blocking(
            &source,
            size,
            renderer::ExportOptions::panel(1.0),
        )?;
        std::fs::write(format!("{}-last.png", png.to_string_lossy()), bytes)?;
    }
    let usage = renderer.gpu_memory_usage();
    let quantile = |v: &mut Vec<f64>, q: f64| {
        v.sort_by(f64::total_cmp);
        v[((v.len() - 1) as f64 * q).round() as usize] * 1e3
    };
    let peak_rss_kib = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        })
        .unwrap_or(0);
    println!(
        "{{\"archive\":{:?},\"tiles\":{},\"size\":[{width},{height}],\"first_frame_s\":{first:.3},\
         \"frame_ms_median\":{:.2},\"frame_ms_p99\":{:.2},\"prepare_ms_median\":{:.3},\
         \"prepare_ms_p99\":{:.3},\"first_pick_ms\":{:.2},\"pick_ms_median\":{:.2},\
         \"pending\":{draws},\"map_tiles_bytes\":{},\"peak_rss_mib\":{}}}",
        path,
        source.tile_count(),
        quantile(&mut total, 0.5),
        quantile(&mut total, 0.99),
        quantile(&mut prepare, 0.5),
        quantile(&mut prepare, 0.99),
        first_pick * 1e3,
        quantile(&mut picks, 0.5),
        usage.live_bytes_of(renderer::GpuResourceKind::MapTiles),
        peak_rss_kib / 1024,
    );
    Ok(())
}

//! The map benchmark (#699, G9): an imported archive drawn by the renderer's
//! map chart over a scripted fly-through, headless.
//!
//! ```text
//! cargo run --release -p figgy-geo --example map_bench -- countries.pmtiles [WIDTH HEIGHT] \
//!     [--path LON,LAT,ZOOM:LON,LAT,ZOOM]
//! ```
//!
//! Prints one JSON object: the first frame (registration, pipeline
//! creation, the first tiles' upload and the draw, to the GPU's
//! completion), the later frames' median and p99 (prepare, draw and GPU
//! completion), the prepare alone (the CPU's camera update and tile
//! uploads), the first pick on the last view and the median of ten more,
//! the tile load cost (four new views beside the flight's end, each drawn
//! cold and then warm), the tile arena's size, and the process's peak RSS.

use std::time::Instant;

use figgy_geo::PmTilesSource;
use renderer::{Color, MapCamera, MapConfig, MapLabelStyle, MapLayerStyle, MapSource, Renderer};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let path = args
        .next()
        .ok_or("usage: map_bench ARCHIVE [WIDTH HEIGHT] [--path LON,LAT,ZOOM:LON,LAT,ZOOM]")?;
    // The size is optional: a flag right after the archive keeps 1920x1080.
    let mut size = |default: u32| -> Result<u32, std::num::ParseIntError> {
        match args.next_if(|a| !a.starts_with("--")) {
            Some(a) => a.parse(),
            None => Ok(default),
        }
    };
    let width = size(1920)?;
    let height = size(1080)?;
    // The fly-through's ends; by default from the whole world to Europe at
    // zoom 7.
    let mut flight = [[-20.0, 20.0, 1.0], [10.0, 48.0, 7.0]];
    if let Some(flag) = args.next() {
        let value = args
            .next()
            .filter(|_| flag == "--path")
            .ok_or("--path A:B")?;
        let (a, b) = value
            .split_once(':')
            .ok_or("--path LON,LAT,ZOOM:LON,LAT,ZOOM")?;
        for (end, text) in flight.iter_mut().zip([a, b]) {
            let parts: Vec<f64> = text.split(',').map(str::parse).collect::<Result<_, _>>()?;
            *end = <[f64; 3]>::try_from(parts).map_err(|_| "three numbers per end")?;
        }
    }
    let camera = |t: f64| {
        let [a, b] = flight;
        MapCamera::new(
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        )
    };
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
    // FIGGY_MAP_BENCH_VALUES=1 colours each layer's fills, lines and points
    // and sizes its points by one value per feature (#1041): a column of
    // `id / count` per layer, through a hidden colour bar over 0..1.
    let values = std::env::var_os("FIGGY_MAP_BENCH_VALUES").is_some_and(|v| v == "1");
    let mut config = MapConfig::new(camera(0.0), Color::WHITE);
    if values {
        let mut bar = renderer::ColorBarOptions::new();
        bar.visible = false;
        bar.axis.min = 0.0;
        bar.axis.max = 1.0;
        config = config.with_colorbar(Some(bar));
    }
    for layer in 0..8u32 {
        let mut style = MapLayerStyle::new(layer)
            .with_fill(palette[0])
            .with_line(palette[1], 1.0)
            .with_point(palette[2], 2.5);
        let count = source.feature_count(layer).unwrap_or(0) as usize;
        if values && count > 0 {
            let column: Vec<f32> = (0..count).map(|i| i as f32 / count.max(1) as f32).collect();
            let id = format!("bench_values_{layer}");
            renderer.add_column(id.as_str(), &column)?;
            let by = || renderer::PolygonColor::Value {
                column: id.as_str().into(),
            };
            style = style
                .with_fill_by(by())
                .with_line_by(by())
                .with_point_by(by())
                .with_point_size_map(Some(renderer::data_config::PointSizeMap::new(
                    id.as_str(),
                    0.0,
                    1.0,
                    1.5,
                    4.0,
                )));
        }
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

    // The fly-through, panning and zooming in.
    let steps = 240;
    let mut total = Vec::with_capacity(steps);
    let mut prepare = Vec::with_capacity(steps);
    let mut draws = 0usize;
    for step in 0..steps {
        let t = step as f64 / (steps - 1) as f64;
        let mut chart = renderer.map_chart(map)?;
        chart.edit_config(|c| {
            c.camera = camera(t);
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
    // Tile loads: four views next to the flight's end that no frame drew
    // yet (1.2 screens away diagonally), each drawn twice. The first draw
    // copies its new tiles into the arena; the second finds them resident.
    // The difference is the cost of loading that view's tiles.
    let mut cold = Vec::with_capacity(4);
    let mut warm = Vec::with_capacity(4);
    let end = camera(1.0);
    let world_px = 512.0 * 2f64.powf(end.zoom);
    for (sx, sy) in [(1.2, 1.2), (-1.2, 1.2), (1.2, -1.2), (-1.2, -1.2)] {
        let w = model::map::mercator::lon_lat_to_world(end.lon, end.lat);
        let x = w[0] + sx * f64::from(width) / world_px;
        let y = w[1] + sy * f64::from(height) / world_px;
        let [lon, lat] = model::map::mercator::world_to_lon_lat(x, y);
        renderer
            .map_chart(map)?
            .edit_config(|c| c.camera = MapCamera::new(lon, lat, end.zoom))?;
        for times in [&mut cold, &mut warm] {
            let begin = Instant::now();
            let frame = renderer.map_chart(map)?.prepare(&source, size, 1.0)?;
            draw(&frame)?;
            times.push(begin.elapsed().as_secs_f64());
        }
    }
    let mut loads: Vec<f64> = cold.iter().zip(&warm).map(|(c, w)| c - w).collect();
    let usage = renderer.gpu_memory_usage();
    let quantile = |v: &mut Vec<f64>, q: f64| {
        v.sort_by(f64::total_cmp);
        v[((v.len() - 1) as f64 * q).round() as usize] * 1e3
    };
    // Linux only; elsewhere `null` (on macOS, run under `/usr/bin/time -l`
    // and read its maximum resident set size).
    let peak_rss_mib = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        })
        .map_or_else(|| "null".to_owned(), |kib| (kib / 1024).to_string());
    println!(
        "{{\"archive\":{:?},\"tiles\":{},\"size\":[{width},{height}],\"first_frame_s\":{first:.3},\
         \"frame_ms_median\":{:.2},\"frame_ms_p99\":{:.2},\"prepare_ms_median\":{:.3},\
         \"prepare_ms_p99\":{:.3},\"first_pick_ms\":{:.2},\"pick_ms_median\":{:.2},\
         \"cold_view_ms_median\":{:.2},\"warm_view_ms_median\":{:.2},\"tile_load_ms_median\":{:.2},\
         \"pending\":{draws},\"map_tiles_bytes\":{},\"peak_rss_mib\":{}}}",
        path,
        source.tile_count(),
        quantile(&mut total, 0.5),
        quantile(&mut total, 0.99),
        quantile(&mut prepare, 0.5),
        quantile(&mut prepare, 0.99),
        first_pick * 1e3,
        quantile(&mut picks, 0.5),
        quantile(&mut cold, 0.5),
        quantile(&mut warm, 0.5),
        quantile(&mut loads, 0.5),
        usage.live_bytes_of(renderer::GpuResourceKind::MapTiles),
        peak_rss_mib,
    );
    Ok(())
}

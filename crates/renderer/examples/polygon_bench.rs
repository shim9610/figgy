//! Polygon series cost (#650) at both ends of its range: a few polygons
//! with very many vertices, and very many small polygons.
//!
//! A polygon draws as one quad over its box, and each covered pixel walks
//! every edge of its polygon, so a frame costs about the box pixels times
//! the edge count. The first table grows one polygon's vertex count with
//! its box fixed at most of the plot; the second grows the count of
//! 14-vertex cells. Each row reports registration, the first export, the
//! median of three later exports and the first and a later data pick, at
//! 1x and 2x.
//!
//! cargo run --locked --release -p figgy-renderer --example polygon_bench
use renderer::layout::Rect;
use renderer::{
    Chart, Color, DataRenderType, ExportOptions, ExportSource, GpuPickRequest, PolygonColor,
    PolygonSeries, RaggedSource, Renderer, SeriesConfig,
};
use std::time::Instant;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn chart() -> Chart {
    let mut chart = Chart::sized(1200, 900).with_title("bench");
    chart.set_x_range(-1.1, 1.1);
    chart.set_y_range(-1.1, 1.1);
    chart.config_mut().legend.visible = false;
    chart.fit_layout();
    chart
}

/// `polygons` star-shaped polygons of `vertices` each, the first one over
/// most of the plot and the rest tiled in a grid when there are several.
fn shapes(polygons: usize, vertices: usize) -> (Vec<f32>, Vec<f32>, Vec<u32>) {
    let side = (polygons as f64).sqrt().ceil() as usize;
    let cell = 2.0 / side as f64;
    let mut vx = Vec::with_capacity(polygons * vertices);
    let mut vy = Vec::with_capacity(polygons * vertices);
    let mut offsets = Vec::with_capacity(polygons + 1);
    offsets.push(0u32);
    for p in 0..polygons {
        let (cx, cy) = (
            -1.0 + cell * ((p % side) as f64 + 0.5),
            -1.0 + cell * ((p / side) as f64 + 0.5),
        );
        for k in 0..vertices {
            let t = std::f64::consts::TAU * k as f64 / vertices as f64;
            // A wavy star, so the edges are not all on a circle.
            let r = 0.45 * cell * (1.0 + 0.1 * (7.0 * t).sin());
            vx.push((cx + r * t.cos()) as f32);
            vy.push((cy + r * t.sin()) as f32);
        }
        offsets.push(vx.len() as u32);
    }
    (vx, vy, offsets)
}

fn case(label: &str, polygons: usize, vertices: usize) -> Result {
    let (vx, vy, offsets) = shapes(polygons, vertices);
    let bytes = (vx.len() * 8 + offsets.len() * 4 + polygons * 4) as u64;
    let codes: Vec<f32> = (0..polygons).map(|p| (p % 7) as f32).collect();
    let t = Instant::now();
    let mut r = Renderer::headless_blocking(
        renderer::HeadlessOptions::new().with_column_pool_bytes(bytes + (16 << 20)),
    )?;
    r.upsert_ragged(
        "px",
        &RaggedSource {
            values: &vx,
            offsets: &offsets,
        },
    )?;
    r.add_column("py", &vy)?;
    r.add_column("pv", &codes)?;
    let registration = ms(t);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())?;
    let mut chart = chart();
    let mut bar = renderer::default::default_colorbar_options();
    bar.axis.min = 0.0;
    bar.axis.max = 6.0;
    chart.config_mut().colorbar = Some(bar);
    let series = vec![SeriesConfig::new(
        "p",
        "px",
        "py",
        DataRenderType::Polygons(
            PolygonSeries::new(Color::BLACK)
                .with_color_by(PolygonColor::Value {
                    column: "pv".into(),
                })
                .with_fill_opacity(0.8)
                .with_outline(Some(renderer::PolygonOutline::new(1.0))),
        ),
    )];
    let id = r.register_chart(chart.config().clone(), series.clone())?;
    for scale in [1.0f32, 2.0] {
        let export = |r: &mut Renderer| -> Result<f64> {
            let t = Instant::now();
            r.export_rgba_blocking(ExportSource::Registered(id), ExportOptions::panel(scale))?;
            Ok(ms(t))
        };
        let first = export(&mut r)?;
        let mut later = [export(&mut r)?, export(&mut r)?, export(&mut r)?];
        later.sort_by(f64::total_cmp);
        let area = chart.config().chart_area.0;
        let data = chart.config().data_area().map_or(area, |a| a.0);
        let request = GpuPickRequest::new(
            [
                (data.x as f32 + data.width as f32 * 0.5) * scale,
                (data.y as f32 + data.height as f32 * 0.5) * scale,
            ],
            Rect {
                x: 0,
                y: 0,
                width: (area.width as f32 * scale) as u32,
                height: (area.height as f32 * scale) as u32,
            },
            scale,
            4.0,
        );
        let pick = |r: &mut Renderer| -> Result<(f64, bool)> {
            let t = Instant::now();
            let hit = r.chart_mut(id)?.pick_data(request)?.resolve_blocking()?;
            Ok((ms(t), hit.is_some()))
        };
        let (first_pick, hit) = pick(&mut r)?;
        let (later_pick, _) = pick(&mut r)?;
        println!(
            "{label:<28} {scale}x | register {registration:8.1} ms | first export {first:8.1} ms | \
             later export {:8.1} ms | first pick {first_pick:7.1} ms | later pick {later_pick:7.1} ms ({})",
            later[1],
            if hit { "hit" } else { "miss" }
        );
    }
    Ok(())
}

fn main() -> Result {
    println!("One polygon over most of the plot, growing its vertex count:");
    for vertices in [1_000, 10_000, 100_000, 1_000_000] {
        case(&format!("1 x {vertices} vertices"), 1, vertices)?;
    }
    println!("Ten polygons, each over a tenth of the plot:");
    for vertices in [10_000, 100_000] {
        case(&format!("10 x {vertices} vertices"), 10, vertices)?;
    }
    println!("Many 14-vertex cells:");
    for cells in [100_000, 1_000_000, 2_000_000] {
        case(&format!("{cells} x 14 vertices"), cells, 14)?;
    }
    Ok(())
}

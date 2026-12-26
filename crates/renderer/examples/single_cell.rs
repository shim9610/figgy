//! Large single-cell embeddings (#653): every cell drawn, coloured by
//! cluster or by one gene's expression.
//!
//! - `gallery-umap-clusters.png`: one scatter series over every cell. Each
//!   cell's colour comes from its cluster code, a column that picks a slot of
//!   the series' point style table. Cluster names sit at each cluster's
//!   median.
//! - `gallery-umap-expression.png`: the same coordinate columns, coloured
//!   through the colourbar by one gene's expression.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! embedding, the cluster codes, the expression values and where the
//! cluster names go. Each value is registered once, as an `f32` column
//! (4 bytes a value in the pool, #630), and both views read the same x and
//! y columns. The data is synthetic: by default 1,000,000 cells in 14
//! clusters.
//!
//! cargo run --locked --release -p figgy-renderer --example single_cell -- [out-dir] [cells]
//!
//! With `--bench` in place of the cell count, the example measures the
//! registration, the first and a later export, and the first pick at one
//! and ten million cells. It then doubles the count until registration
//! fails (the column pool ceiling, #592):
//!
//! cargo run --locked --release -p figgy-renderer --example single_cell -- [out-dir] --bench
use renderer::data_config::{
    DataRenderType, DataScatterPointStyleConfig, DataScatterStyleConfig, PointColorMap,
    ScatterShape, XySeries,
};
use renderer::layout::Rect;
use renderer::{
    Anchor, Annotation, Chart, Color, ColorMap, ExportOptions, ExportSource, GpuPickRequest,
    NoteAlign, RegisteredChartDrawItem, Renderer, SeriesConfig,
};
use std::path::{Path, PathBuf};
use std::time::Instant;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A small deterministic generator (xorshift64*), so every run draws the
/// same cells.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        (bits as f64 + 1.0) / (1u64 << 53) as f64
    }

    /// A standard normal draw (Box–Muller).
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.unit(), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// One cluster: name, colour, share of the cells, centre, spread along and
/// across its main direction, that direction, the bend of its arc, and the
/// mean log expression of the shown gene in it.
struct Cluster {
    name: &'static str,
    color: [u8; 3],
    share: f64,
    centre: (f64, f64),
    spread: (f64, f64),
    angle: f64,
    bend: f64,
    expression: f64,
}

const fn cluster(
    name: &'static str,
    color: [u8; 3],
    share: f64,
    centre: (f64, f64),
    spread: (f64, f64),
    angle: f64,
    bend: f64,
    expression: f64,
) -> Cluster {
    Cluster {
        name,
        color,
        share,
        centre,
        spread,
        angle,
        bend,
        expression,
    }
}

/// A blood atlas in miniature. The shown gene is CD8A: high in CD8 T
/// cells, lower in γδ T, MAIT and NK cells.
const CLUSTERS: [Cluster; 14] = [
    cluster(
        "CD4 T",
        [66, 133, 196],
        0.22,
        (-4.0, 2.4),
        (1.4, 0.7),
        0.3,
        0.08,
        0.0,
    ),
    cluster(
        "CD8 T",
        [214, 96, 77],
        0.13,
        (-0.6, 5.6),
        (1.2, 0.6),
        -0.4,
        -0.08,
        2.4,
    ),
    cluster(
        "γδ T",
        [244, 165, 130],
        0.02,
        (2.4, 7.8),
        (0.45, 0.3),
        0.2,
        0.0,
        1.2,
    ),
    cluster(
        "MAIT",
        [253, 219, 140],
        0.02,
        (-4.6, 6.6),
        (0.45, 0.3),
        0.8,
        0.0,
        0.9,
    ),
    cluster(
        "NK",
        [178, 24, 43],
        0.07,
        (3.2, 4.4),
        (0.9, 0.5),
        1.1,
        0.15,
        0.6,
    ),
    cluster(
        "B",
        [146, 197, 222],
        0.10,
        (6.4, -1.6),
        (1.2, 0.6),
        -0.9,
        0.0,
        0.0,
    ),
    cluster(
        "Plasma",
        [33, 102, 172],
        0.01,
        (8.8, -4.4),
        (0.35, 0.25),
        0.0,
        0.0,
        0.0,
    ),
    cluster(
        "CD14 Mono",
        [90, 174, 97],
        0.24,
        (-3.4, -4.0),
        (1.6, 0.8),
        0.5,
        0.12,
        0.0,
    ),
    cluster(
        "CD16 Mono",
        [166, 219, 160],
        0.05,
        (0.8, -6.8),
        (0.8, 0.4),
        0.1,
        0.0,
        0.0,
    ),
    cluster(
        "cDC",
        [27, 120, 55],
        0.02,
        (-7.4, -7.0),
        (0.5, 0.35),
        0.4,
        0.0,
        0.0,
    ),
    cluster(
        "pDC",
        [153, 112, 171],
        0.01,
        (4.2, -6.8),
        (0.35, 0.25),
        0.0,
        0.0,
        0.0,
    ),
    cluster(
        "HSPC",
        [118, 42, 131],
        0.02,
        (-8.4, -0.4),
        (0.7, 0.4),
        1.4,
        -0.2,
        0.0,
    ),
    cluster(
        "Platelet",
        [140, 140, 140],
        0.04,
        (8.4, 4.4),
        (0.5, 0.4),
        0.0,
        0.0,
        0.0,
    ),
    cluster(
        "Erythroid",
        [194, 165, 207],
        0.05,
        (-9.0, 4.6),
        (0.45, 1.1),
        0.2,
        0.15,
        0.0,
    ),
];

/// The host's cells: embedding coordinates, cluster code and the shown
/// gene's log expression, each one value per cell.
struct Cells {
    x: Vec<f32>,
    y: Vec<f32>,
    cluster: Vec<f32>,
    expression: Vec<f32>,
}

fn cells(n: usize) -> Cells {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let total: f64 = CLUSTERS.iter().map(|c| c.share).sum();
    let mut cells = Cells {
        x: Vec::with_capacity(n),
        y: Vec::with_capacity(n),
        cluster: Vec::with_capacity(n),
        expression: Vec::with_capacity(n),
    };
    for _ in 0..n {
        let mut pick = rng.unit() * total;
        let k = CLUSTERS
            .iter()
            .position(|c| {
                pick -= c.share;
                pick <= 0.0
            })
            .unwrap_or(CLUSTERS.len() - 1);
        let c = &CLUSTERS[k];
        // Along the cluster's arc, then across it, then rotated in place.
        let along = c.spread.0 * rng.normal();
        let across = c.spread.1 * rng.normal() + c.bend * along * along;
        let (sin, cos) = c.angle.sin_cos();
        cells
            .x
            .push((c.centre.0 + along * cos - across * sin) as f32);
        cells
            .y
            .push((c.centre.1 + along * sin + across * cos) as f32);
        cells.cluster.push(k as f32);
        // Zero-inflated: most cells of a cluster without the gene read
        // zero, and a third of those with it drop out.
        let expressed = if c.expression > 0.0 {
            rng.unit() > 0.33
        } else {
            rng.unit() < 0.04
        };
        let level = if expressed {
            (c.expression.max(0.4) + 0.5 * rng.normal()).max(0.0)
        } else {
            0.0
        };
        cells.expression.push(level as f32);
    }
    cells
}

/// Registers the cells' coordinates and cluster codes, and their
/// expression values when `expression` is set.
fn register(r: &mut Renderer, cells: &Cells, expression: bool) -> Result {
    r.add_column("umap.x", &cells.x)?;
    r.add_column("umap.y", &cells.y)?;
    r.add_column("umap.cluster", &cells.cluster)?;
    if expression {
        r.add_column("umap.cd8a", &cells.expression)?;
    }
    Ok(())
}

fn rgb(c: [u8; 3], alpha: u8) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], alpha)
}

fn scatter(size: f32) -> DataScatterStyleConfig {
    DataScatterStyleConfig::new()
        .with_point_color(Color::from_rgba8(120, 120, 120, 180))
        .with_point_shape(ScatterShape::CircleFilled)
        .with_point_size(size)
}

/// Every cell, coloured by its cluster code through the style table.
fn by_cluster(size: f32) -> SeriesConfig {
    let table = CLUSTERS
        .iter()
        .map(|c| DataScatterPointStyleConfig::new().with_point_color(Some(rgb(c.color, 170))))
        .collect();
    SeriesConfig::new(
        "cells",
        "umap.x",
        "umap.y",
        DataRenderType::Xy(XySeries::scatter(
            scatter(size)
                .with_point_style_table(Some(table))
                .with_point_style_index_column(Some("umap.cluster".into())),
        )),
    )
}

/// Every cell, coloured by the shown gene through the colourbar.
fn by_expression(size: f32) -> SeriesConfig {
    SeriesConfig::new(
        "cells",
        "umap.x",
        "umap.y",
        DataRenderType::Xy(XySeries::scatter(
            scatter(size).with_point_color_map(Some(PointColorMap::new("umap.cd8a"))),
        )),
    )
}

/// Each cluster's name at the median of its cells, a value the host reads
/// from its own data.
fn names(cells: &Cells) -> Vec<Annotation> {
    let ink = Color::from_rgb8(30, 30, 30);
    let median = |values: &mut Vec<f32>| {
        values.sort_by(f32::total_cmp);
        f64::from(values[values.len() / 2])
    };
    CLUSTERS
        .iter()
        .enumerate()
        .filter_map(|(k, c)| {
            let members = || (0..cells.x.len()).filter(move |&i| cells.cluster[i] == k as f32);
            let mut xs: Vec<f32> = members().map(|i| cells.x[i]).collect();
            let mut ys: Vec<f32> = members().map(|i| cells.y[i]).collect();
            (!xs.is_empty()).then(|| {
                let at = Anchor::Data {
                    x: median(&mut xs),
                    y: median(&mut ys),
                };
                Annotation::text(at, c.name, ink, 14.0).with_align(NoteAlign::Center)
            })
        })
        .collect()
}

fn base(title: &str) -> Chart {
    let mut chart = Chart::sized(1000, 900)
        .with_title(title)
        .with_x_title("UMAP 1")
        .with_y_title("UMAP 2");
    chart.set_x_range(-12.0, 12.0);
    chart.set_y_range(-10.0, 10.0);
    chart.config_mut().grid.show_major_x = false;
    chart.config_mut().grid.show_major_y = false;
    chart
}

fn clusters_chart(cells: &Cells) -> Chart {
    let mut chart = base(&format!("{} cells by cluster", grouped(cells.x.len())));
    chart.config_mut().legend.visible = false;
    chart.config_mut().annotations.items = names(cells);
    chart.fit_layout();
    chart
}

fn expression_chart(cells: &Cells) -> Chart {
    let mut chart = base(&format!("CD8A in {} cells", grouped(cells.x.len())));
    chart.config_mut().legend.visible = false;
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Custom {
        stops: vec![
            Color::from_rgb8(215, 215, 215),
            Color::from_rgb8(253, 174, 97),
            Color::from_rgb8(215, 48, 39),
            Color::from_rgb8(103, 0, 13),
        ],
    };
    bar.axis.min = 0.0;
    bar.axis.max = 4.0;
    bar.axis.major_spacing = 1.0;
    chart.config_mut().colorbar = Some(bar);
    let mut chart = chart.with_colorbar_title("log(1 + counts)");
    chart.fit_layout();
    chart
}

/// `n` with thousands grouped.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(d);
    }
    out
}

fn save(r: &mut Renderer, chart: &Chart, series: &SeriesConfig, path: &Path) -> Result {
    let options = ExportOptions::panel(1.0).with_clear(Color::WHITE);
    r.save_blocking(
        ExportSource::chart(chart, std::slice::from_ref(series)),
        options,
        path,
    )?;
    println!("{}", path.display());
    Ok(())
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

/// A renderer whose initial column pool holds `n` cells' four `f32`
/// columns, so the pool need not grow while they register. A device may
/// clamp it to its largest storage binding.
fn renderer_for(n: usize) -> Result<Renderer> {
    let pool = (n as u64 * 16 + (16 << 20)).max(64 << 20);
    Ok(Renderer::headless_blocking(
        renderer::HeadlessOptions::new().with_column_pool_bytes(pool),
    )?)
}

/// One benchmark size, on a renderer of its own, coloured by cluster (three
/// columns of `f32`, 12 bytes a cell): false when the cells could not be
/// registered.
fn bench(n: usize) -> Result<bool> {
    let data = cells(n);
    let t = Instant::now();
    let registered = renderer_for(n).and_then(|mut r| {
        register(&mut r, &data, false)?;
        Ok(r)
    });
    let mut r = match registered {
        Ok(r) => r,
        Err(error) => {
            println!("{n:>12} cells: registration failed: {error}");
            return Ok(false);
        }
    };
    let registration = ms(t);
    drop(data);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())?;
    let r = &mut r;
    let chart = base("bench");
    let series = by_cluster(1.5);
    let draw = |r: &mut Renderer| -> Result<f64> {
        let t = Instant::now();
        r.export_rgba_blocking(
            ExportSource::chart(&chart, std::slice::from_ref(&series)),
            ExportOptions::panel(1.0),
        )?;
        Ok(ms(t))
    };
    let first = draw(r)?;
    let later = draw(r)?;
    let id = r.register_chart(chart.config().clone(), vec![series.clone()])?;
    let area = chart.config().chart_area.0;
    let mut view = r.create_chart_view(&chart, area, renderer::ViewOptions::new())?;
    r.prepare_registered(&mut [RegisteredChartDrawItem {
        chart_id: id,
        view: &mut view,
    }])?;
    let data = chart.config().data_area().map_or(area, |a| a.0);
    let at = [
        (data.x + data.width / 2) as f32,
        (data.y + data.height / 2) as f32,
    ];
    let t = Instant::now();
    let hit = r
        .chart_mut(id)?
        .pick(GpuPickRequest::new(
            at,
            Rect {
                x: 0,
                y: 0,
                width: area.width,
                height: area.height,
            },
            1.0,
            6.0,
        ))?
        .resolve_full_blocking()?;
    let pick = ms(t);
    println!(
        "{n:>12} cells: register {registration:8.1} ms | first export {first:8.1} ms | \
         later export {later:8.1} ms | first pick {pick:7.1} ms ({})",
        if hit.hit.is_some() { "hit" } else { "miss" }
    );
    Ok(true)
}

fn main() -> Result {
    let mut args = std::env::args().skip(1);
    let out = args
        .next()
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let mode = args.next();
    if mode.as_deref() == Some("--bench") {
        // Registration time includes creating the renderer and its pool.
        let mut n = 1_000_000;
        while bench(n)? {
            n = if n < 10_000_000 { 10_000_000 } else { n * 2 };
        }
        return Ok(());
    }
    let n = mode.map_or(Ok(1_000_000), |n| n.parse())?;
    std::fs::create_dir_all(&out)?;
    let data = cells(n);
    let mut r = renderer_for(n)?;
    register(&mut r, &data, true)?;
    save(
        &mut r,
        &clusters_chart(&data),
        &by_cluster(1.6),
        &out.join("gallery-umap-clusters.png"),
    )?;
    save(
        &mut r,
        &expression_chart(&data),
        &by_expression(1.6),
        &out.join("gallery-umap-expression.png"),
    )?;
    Ok(())
}

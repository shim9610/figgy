//! A spatial omics view (#661): a stained tissue image, the segmented cells
//! over it coloured by cluster, and every decoded transcript as a point
//! coloured by its gene, as an imaging platform (Xenium, MERFISH, CosMx)
//! exports them.
//!
//! - `gallery-spatial-cells.png`: the whole section. The image is an
//!   `RgbImage` series, the cells one `Polygons` series coloured by each
//!   cell's cluster code through a category table.
//! - `gallery-spatial-transcripts.png`: a 160 × 120 µm window of the same
//!   registered columns, the cells as outlines and the transcripts as one
//!   scatter series coloured by gene code through the point style table.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the image
//! pixels, the cell boundaries (here a Voronoi split of the nuclei, cut
//! back by a micron), the cluster codes and the transcripts' positions and
//! genes. The renderer maps the codes to colours and draws. Each value is
//! registered once: the cell outlines as one ragged column (`f32` vertex
//! x, `u32` offsets, one group per cell) with a `f32` y column, so both
//! views read the same columns. The data is synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example spatial_omics -- [out-dir]
//!
//! With `--bench`, the example measures registration, the first and a later
//! export and the first pick of a section of `n` cells with 14 vertices
//! each and 200 transcripts per cell, from 10,000 cells doubling until
//! registration fails (the column pool ceiling, #592):
//!
//! cargo run --locked --release -p figgy-renderer --example spatial_omics -- [out-dir] --bench
use renderer::data_config::{
    DataRenderType, DataScatterPointStyleConfig, DataScatterStyleConfig, MatrixRef, ScatterShape,
    Shading, XySeries,
};
use renderer::layout::Rect;
use renderer::{
    Anchor, Annotation, AnnotationKind, AnnotationLineStyle, Chart, Color, ExportOptions,
    ExportSource, GpuPickRequest, NoteAlign, PolygonCategory, PolygonColor, PolygonOutline,
    PolygonSeries, RaggedSource, RegisteredChartDrawItem, Renderer, SeriesConfig, ShapeStyle,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The section's size in µm.
const WIDTH_UM: f64 = 1200.0;
const HEIGHT_UM: f64 = 900.0;
/// The nucleus spacing in µm.
const SPACING: f64 = 13.0;
/// The image's pixel size in µm.
const PIXEL_UM: f64 = 2.0;

/// A small deterministic generator (xorshift64*), so every run draws the
/// same section.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        (bits as f64 + 1.0) / (1u64 << 53) as f64
    }
}

/// The cell types: name and colour.
const CLUSTERS: [(&str, [u8; 3]); 6] = [
    ("Tumour", [215, 48, 39]),
    ("Fibroblast", [253, 174, 97]),
    ("T cell", [69, 117, 180]),
    ("B cell", [116, 173, 209]),
    ("Macrophage", [118, 42, 131]),
    ("Endothelial", [26, 152, 80]),
];

/// The marker genes: name, colour and the cluster that expresses it.
const GENES: [(&str, [u8; 3], usize); 6] = [
    ("EPCAM", [228, 26, 28], 0),
    ("COL1A1", [255, 127, 0], 1),
    ("CD3E", [55, 126, 184], 2),
    ("MS4A1", [0, 191, 196], 3),
    ("CD68", [152, 78, 163], 4),
    ("PECAM1", [77, 175, 74], 5),
];

/// A smooth field over the section in roughly `-1..1`, a sum of a few
/// waves: the tissue's large-scale structure.
fn field(x: f64, y: f64, seed: f64) -> f64 {
    let (u, v) = (x / WIDTH_UM, y / HEIGHT_UM);
    ((7.0 * u + 3.0 * v + seed).sin()
        + (5.0 * v - 4.0 * u + 2.0 * seed).sin() * 0.7
        + (11.0 * u + 9.0 * v + 3.0 * seed).sin() * 0.3)
        / 2.0
}

/// The distance from `(x, y)` to the section's vessel, a curve across it.
fn vessel_distance(x: f64, y: f64) -> f64 {
    let curve = 0.55 * HEIGHT_UM + 120.0 * (x / 260.0).sin();
    (y - curve).abs()
}

/// The host's cell type at a nucleus.
fn cluster_at(x: f64, y: f64, rng: &mut Rng) -> usize {
    let tumour = field(x, y, 0.3);
    let follicle = ((x - 950.0).powi(2) + (y - 220.0).powi(2)).sqrt();
    let vessel = vessel_distance(x, y);
    if vessel < 18.0 {
        5
    } else if follicle < 110.0 + 20.0 * field(x, y, 4.0) {
        if rng.unit() < 0.8 { 3 } else { 2 }
    } else if tumour > 0.25 {
        if rng.unit() < 0.06 { 4 } else { 0 }
    } else if tumour > 0.05 {
        // The tumour's margin: immune cells meet the stroma.
        match rng.unit() {
            u if u < 0.45 => 2,
            u if u < 0.7 => 4,
            _ => 1,
        }
    } else if rng.unit() < 0.12 {
        2
    } else {
        1
    }
}

/// The host's section: nuclei, cell outlines, clusters and transcripts.
struct Section {
    nuclei: Vec<(f64, f64)>,
    cluster: Vec<u32>,
    /// Every cell's outline vertices, the cells one after another.
    vx: Vec<f32>,
    vy: Vec<f32>,
    /// Cell `c`'s vertices are `vx[offsets[c]..offsets[c + 1]]`.
    offsets: Vec<u32>,
    tx: Vec<f32>,
    ty: Vec<f32>,
    gene: Vec<f32>,
}

/// Cuts the convex polygon `poly` to the half-plane of points nearer `a`
/// than `b`, less `gap / 2`.
fn clip(poly: &[(f64, f64)], a: (f64, f64), b: (f64, f64), gap: f64) -> Vec<(f64, f64)> {
    let (nx, ny) = (b.0 - a.0, b.1 - a.1);
    let len = (nx * nx + ny * ny).sqrt();
    let (nx, ny) = (nx / len, ny / len);
    let limit = len / 2.0 - gap / 2.0;
    let side = |p: (f64, f64)| (p.0 - a.0) * nx + (p.1 - a.1) * ny - limit;
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, &p) in poly.iter().enumerate() {
        let q = poly[(i + 1) % poly.len()];
        let (sp, sq) = (side(p), side(q));
        if sp <= 0.0 {
            out.push(p);
        }
        if (sp <= 0.0) != (sq <= 0.0) {
            let t = sp / (sp - sq);
            out.push((p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1)));
        }
    }
    out
}

fn section() -> Section {
    let mut rng = Rng(0x5EED_CE11_D1A9_0001);
    let row_height = SPACING * 0.866;
    let (cols, rows) = (
        (WIDTH_UM / SPACING) as usize,
        (HEIGHT_UM / row_height) as usize,
    );
    // Nuclei on a jittered hexagonal lattice, with gaps where the tissue
    // tears and in the vessel's lumen.
    let mut grid: Vec<Option<usize>> = vec![None; cols * rows];
    let mut nuclei = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let x = (c as f64 + 0.5 + 0.5 * (r % 2) as f64) * SPACING
                + 0.6 * SPACING * (rng.unit() - 0.5);
            let y = (r as f64 + 0.5) * row_height + 0.6 * SPACING * (rng.unit() - 0.5);
            let tear = field(x, y, 7.0) > 0.78;
            if x < WIDTH_UM && vessel_distance(x, y) > 9.0 && !tear {
                grid[r * cols + c] = Some(nuclei.len());
                nuclei.push((x, y));
            }
        }
    }
    let cluster: Vec<u32> = nuclei
        .iter()
        .map(|&(x, y)| cluster_at(x, y, &mut rng) as u32)
        .collect();
    // Each cell: a 16-gon of radius 0.8 spacings around its nucleus, cut by
    // the bisector with every neighbour two lattice steps around.
    let (mut vx, mut vy, mut offsets) = (Vec::new(), Vec::new(), vec![0u32]);
    for r in 0..rows {
        for c in 0..cols {
            let Some(i) = grid[r * cols + c] else {
                continue;
            };
            let a = nuclei[i];
            let mut poly: Vec<(f64, f64)> = (0..16)
                .map(|k| {
                    let t = std::f64::consts::TAU * k as f64 / 16.0;
                    (a.0 + 0.8 * SPACING * t.cos(), a.1 + 0.8 * SPACING * t.sin())
                })
                .collect();
            for nr in r.saturating_sub(2)..(r + 3).min(rows) {
                for nc in c.saturating_sub(2)..(c + 3).min(cols) {
                    if let Some(j) = grid[nr * cols + nc].filter(|&j| j != i) {
                        poly = clip(&poly, a, nuclei[j], 1.0);
                    }
                }
            }
            for &(x, y) in &poly {
                vx.push(x as f32);
                vy.push(y as f32);
            }
            offsets.push(vx.len() as u32);
        }
    }
    // Transcripts: about 40 a cell inside its nucleus' reach, most of them
    // of its cluster's marker gene.
    let (mut tx, mut ty, mut gene) = (Vec::new(), Vec::new(), Vec::new());
    for (i, &(x, y)) in nuclei.iter().enumerate() {
        let n = 25 + (30.0 * rng.unit()) as usize;
        for _ in 0..n {
            let (t, s) = (std::f64::consts::TAU * rng.unit(), rng.unit().sqrt());
            tx.push((x + 0.45 * SPACING * s * t.cos()) as f32);
            ty.push((y + 0.45 * SPACING * s * t.sin()) as f32);
            let g = if rng.unit() < 0.7 {
                GENES
                    .iter()
                    .position(|g| g.2 == cluster[i] as usize)
                    .unwrap_or(0)
            } else {
                (rng.unit() * GENES.len() as f64) as usize % GENES.len()
            };
            gene.push(g as f32);
        }
    }
    Section {
        nuclei,
        cluster,
        vx,
        vy,
        offsets,
        tx,
        ty,
        gene,
    }
}

/// The host's stained image: eosin pink tissue, a dark hematoxylin
/// nucleus at each cell, white where there is no tissue. One column per
/// pixel column (`MatrixRef::columns_are_x`), values in `0..1`.
fn register_image(r: &mut Renderer, s: &Section) -> Result<[MatrixRef; 3]> {
    let (w, h) = (
        (WIDTH_UM / PIXEL_UM) as usize,
        (HEIGHT_UM / PIXEL_UM) as usize,
    );
    // The nearest nucleus of each pixel, from a coarse bucket grid.
    let bucket = 2.0 * SPACING;
    let (bw, bh) = (
        (WIDTH_UM / bucket) as usize + 1,
        (HEIGHT_UM / bucket) as usize + 1,
    );
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); bw * bh];
    for (i, &(x, y)) in s.nuclei.iter().enumerate() {
        buckets[(y / bucket) as usize * bw + (x / bucket) as usize].push(i);
    }
    let x: Vec<f32> = (0..w)
        .map(|c| ((c as f64 + 0.5) * PIXEL_UM) as f32)
        .collect();
    let y: Vec<f32> = (0..h)
        .map(|r| ((r as f64 + 0.5) * PIXEL_UM) as f32)
        .collect();
    r.add_column("he.x", &x)?;
    r.add_column("he.y", &y)?;
    let mut ids: [Vec<String>; 3] = Default::default();
    let mut channel = [vec![0f32; h], vec![0f32; h], vec![0f32; h]];
    for c in 0..w {
        for row in 0..h {
            let (px, py) = (x[c] as f64, y[row] as f64);
            let (bx, by) = ((px / bucket) as usize, (py / bucket) as usize);
            let mut nearest = (f64::INFINITY, 0usize);
            for ny in by.saturating_sub(1)..(by + 2).min(bh) {
                for nx in bx.saturating_sub(1)..(bx + 2).min(bw) {
                    for &i in &buckets[ny * bw + nx] {
                        let (dx, dy) = (s.nuclei[i].0 - px, s.nuclei[i].1 - py);
                        let d = dx * dx + dy * dy;
                        if d < nearest.0 {
                            nearest = (d, i);
                        }
                    }
                }
            }
            let d = nearest.0.sqrt();
            let rgb = if d > 1.3 * SPACING {
                [0.96, 0.95, 0.96]
            } else {
                let tumour = s.cluster[nearest.1] == 0;
                let nucleus = (1.0 - ((d - 2.6) / 1.4).clamp(0.0, 1.0)) * 0.9;
                let base: [f64; 3] = if tumour {
                    [0.90, 0.68, 0.84]
                } else {
                    [0.96, 0.72, 0.80]
                };
                let ink = [0.33, 0.20, 0.52];
                let mut out = [0.0; 3];
                for k in 0..3 {
                    out[k] = base[k] + (ink[k] - base[k]) * nucleus;
                }
                out
            };
            for k in 0..3 {
                channel[k][row] = rgb[k] as f32;
            }
        }
        for (k, name) in ["r", "g", "b"].into_iter().enumerate() {
            let id = format!("he.{name}.{c}");
            r.add_column(id.clone(), &channel[k])?;
            ids[k].push(id);
        }
    }
    Ok(ids.map(MatrixRef::columns_are_x))
}

/// Registers the cells (a ragged vertex column and its y column), their
/// cluster codes and the transcripts.
fn register_cells(r: &mut Renderer, s: &Section) -> Result {
    r.upsert_ragged(
        "cell.x",
        &RaggedSource {
            values: &s.vx,
            offsets: &s.offsets,
        },
    )?;
    r.add_column("cell.y", &s.vy)?;
    let codes: Vec<f32> = s.cluster.iter().map(|&k| k as f32).collect();
    r.add_column("cell.cluster", &codes)?;
    r.add_column("tx.x", &s.tx)?;
    r.add_column("tx.y", &s.ty)?;
    r.add_column("tx.gene", &s.gene)?;
    Ok(())
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

fn image(channels: &[MatrixRef; 3]) -> SeriesConfig {
    let [red, green, blue] = channels.clone();
    SeriesConfig::rgb_image("tissue", "he.x", "he.y", red, green, blue)
        .shading(Shading::Interpolated)
}

/// Every cell, filled by its cluster through the category table.
fn cells(fill: f32, outline: f32) -> SeriesConfig {
    let categories: Arc<[PolygonCategory]> = CLUSTERS
        .iter()
        .map(|&(name, c)| PolygonCategory::new(name, rgb(c)))
        .collect();
    let polygons = PolygonSeries::new(Color::from_rgb8(90, 90, 90))
        .with_color_by(PolygonColor::Category {
            column: "cell.cluster".into(),
            categories,
        })
        .with_fill_opacity(fill)
        .with_outline(Some(PolygonOutline::new(outline)));
    SeriesConfig::new(
        "cells",
        "cell.x",
        "cell.y",
        DataRenderType::Polygons(polygons),
    )
}

/// Every transcript, coloured by its gene code through the style table.
fn transcripts(size: f32) -> SeriesConfig {
    let table = GENES
        .iter()
        .map(|g| DataScatterPointStyleConfig::new().with_point_color(Some(rgb(g.1))))
        .collect();
    SeriesConfig::new(
        "transcripts",
        "tx.x",
        "tx.y",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(Color::from_rgb8(60, 60, 60))
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(size)
                .with_point_style_table(Some(table))
                .with_point_style_index_column(Some("tx.gene".into())),
        )),
    )
}

/// A key in the plot's top-right corner, on a white box: one coloured line
/// of text per entry.
fn key(title: &str, entries: &[(&str, [u8; 3])]) -> Vec<Annotation> {
    let ink = Color::from_rgb8(30, 30, 30);
    let (left, step) = (0.835, 0.045);
    let at = |line: usize| Anchor::Ratio {
        x: left + 0.012,
        y: 0.025 + step * line as f32,
    };
    let backdrop = Annotation::new(AnnotationKind::Rect {
        from: Anchor::Ratio { x: left, y: 0.012 },
        to: Anchor::Ratio {
            x: 0.988,
            y: 0.04 + step * (entries.len() + 1) as f32,
        },
        style: ShapeStyle::new()
            .with_fill(Some(Color::from_rgba8(255, 255, 255, 235)))
            .with_border(AnnotationLineStyle::new().with_color(Color::from_rgb8(120, 120, 120))),
    });
    std::iter::once(backdrop)
        .chain(std::iter::once(
            Annotation::text(at(0), title, ink, 15.0).with_align(NoteAlign::Left),
        ))
        .chain(entries.iter().enumerate().map(|(k, &(name, c))| {
            Annotation::text(at(k + 1), &format!("■ {name}"), rgb(c), 14.0)
                .with_align(NoteAlign::Left)
        }))
        .collect()
}

fn chart(title: &str, x: (f64, f64), y: (f64, f64)) -> Chart {
    let mut chart = Chart::sized(1160, 820)
        .with_title(title)
        .with_x_title("x (µm)")
        .with_y_title("y (µm)");
    chart.set_x_range(x.0, x.1);
    chart.set_y_range(y.0, y.1);
    let config = chart.config_mut();
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    chart
}

fn save(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], path: &Path) -> Result {
    let options = ExportOptions::panel(1.0).with_clear(Color::WHITE);
    r.save_blocking(ExportSource::chart(chart, series), options, path)?;
    println!("{}", path.display());
    Ok(())
}

fn cell_overview(s: &Section) -> Chart {
    let mut chart = chart(
        &format!("{} cells by type", grouped(s.nuclei.len())),
        (0.0, WIDTH_UM),
        (0.0, HEIGHT_UM),
    );
    let entries: Vec<(&str, [u8; 3])> = CLUSTERS.to_vec();
    chart.config_mut().annotations.items = key("Cell type", &entries);
    chart.fit_layout();
    chart
}

fn transcript_window(s: &Section) -> Chart {
    let mut chart = chart(
        &format!("{} transcripts, a 160 × 120 µm window", grouped(s.tx.len())),
        (560.0, 720.0),
        (420.0, 540.0),
    );
    let entries: Vec<(&str, [u8; 3])> = GENES.iter().map(|g| (g.0, g.1)).collect();
    chart.config_mut().annotations.items = key("Gene", &entries);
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

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

/// One benchmark size on a renderer of its own: `n` cells with 14 vertices
/// each on a plain lattice, and 200 transcripts a cell. False when the
/// columns could not be registered.
fn bench(n: usize) -> Result<bool> {
    const VERTICES: usize = 14;
    const PER_CELL: usize = 200;
    let side = (n as f64).sqrt().ceil() as usize;
    let mut rng = Rng(0xBE4C_0000_0000_0001);
    let mut vx = Vec::with_capacity(n * VERTICES);
    let mut vy = Vec::with_capacity(n * VERTICES);
    let mut offsets = Vec::with_capacity(n + 1);
    offsets.push(0u32);
    let mut codes = Vec::with_capacity(n);
    let (mut tx, mut ty, mut gene) = (
        Vec::with_capacity(n * PER_CELL),
        Vec::with_capacity(n * PER_CELL),
        Vec::with_capacity(n * PER_CELL),
    );
    for i in 0..n {
        let (cx, cy) = ((i % side) as f64 + 0.5, (i / side) as f64 + 0.5);
        for k in 0..VERTICES {
            let t = std::f64::consts::TAU * k as f64 / VERTICES as f64;
            vx.push((cx + 0.45 * t.cos()) as f32);
            vy.push((cy + 0.45 * t.sin()) as f32);
        }
        offsets.push(vx.len() as u32);
        codes.push((i % CLUSTERS.len()) as f32);
        for _ in 0..PER_CELL {
            tx.push((cx + 0.8 * (rng.unit() - 0.5)) as f32);
            ty.push((cy + 0.8 * (rng.unit() - 0.5)) as f32);
            gene.push(((rng.unit() * GENES.len() as f64) as usize % GENES.len()) as f32);
        }
    }
    // Vertices 8 B, offsets and codes 4 B a cell, transcripts 12 B each.
    let bytes = (n * VERTICES * 8 + n * 8 + n * PER_CELL * 12) as u64;
    let t = Instant::now();
    let registered = Renderer::headless_blocking(
        renderer::HeadlessOptions::new().with_column_pool_bytes(bytes + (16 << 20)),
    )
    .map_err(Into::into)
    .and_then(|mut r| -> Result<Renderer> {
        r.upsert_ragged(
            "cell.x",
            &RaggedSource {
                values: &vx,
                offsets: &offsets,
            },
        )?;
        r.add_column("cell.y", &vy)?;
        r.add_column("cell.cluster", &codes)?;
        r.add_column("tx.x", &tx)?;
        r.add_column("tx.y", &ty)?;
        r.add_column("tx.gene", &gene)?;
        Ok(r)
    });
    let mut r = match registered {
        Ok(r) => r,
        Err(error) => {
            println!(
                "{:>10} cells, {:>11} transcripts ({:6.0} MiB): registration failed: {error}",
                n,
                n * PER_CELL,
                bytes as f64 / 1048576.0
            );
            return Ok(false);
        }
    };
    let registration = ms(t);
    drop((vx, vy, offsets, codes, tx, ty, gene));
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())?;
    let mut chart = chart("bench", (0.0, side as f64), (0.0, side as f64));
    chart.fit_layout();
    let series = vec![cells(0.5, 0.5), transcripts(1.0)];
    let draw = |r: &mut Renderer| -> Result<f64> {
        let t = Instant::now();
        r.export_rgba_blocking(
            ExportSource::chart(&chart, &series),
            ExportOptions::panel(1.0),
        )?;
        Ok(ms(t))
    };
    let first = draw(&mut r)?;
    let later = draw(&mut r)?;
    let id = r.register_chart(chart.config().clone(), series.clone())?;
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
        .pick_data(GpuPickRequest::new(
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
        "{:>10} cells, {:>11} transcripts ({:6.0} MiB): register {registration:8.1} ms | \
         first export {first:8.1} ms | later export {later:8.1} ms | first pick {pick:7.1} ms ({})",
        n,
        n * PER_CELL,
        bytes as f64 / 1048576.0,
        if hit.picked.is_some() { "hit" } else { "miss" }
    );
    Ok(true)
}

fn main() -> Result {
    let mut args = std::env::args().skip(1);
    let out = args
        .next()
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    if args.next().as_deref() == Some("--bench") {
        let mut n = 10_000;
        while bench(n)? {
            n *= 2;
        }
        return Ok(());
    }
    std::fs::create_dir_all(&out)?;
    let s = section();
    let mut r = Renderer::headless_blocking(
        renderer::HeadlessOptions::new().with_column_pool_bytes(96 << 20),
    )?;
    let channels = register_image(&mut r, &s)?;
    register_cells(&mut r, &s)?;
    save(
        &mut r,
        &cell_overview(&s),
        &[image(&channels), cells(0.55, 0.6)],
        &out.join("gallery-spatial-cells.png"),
    )?;
    save(
        &mut r,
        &transcript_window(&s),
        &[image(&channels), cells(0.0, 1.2), transcripts(3.0)],
        &out.join("gallery-spatial-transcripts.png"),
    )?;
    Ok(())
}

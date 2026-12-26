//! A single-cell trajectory and gene trends along pseudotime (#680).
//!
//! - `gallery-trajectory.png`: 40,000 cells of a branching differentiation
//!   in a 2D embedding, coloured by pseudotime through the colourbar, with
//!   the fitted trajectory drawn over them: a trunk from the progenitors to
//!   the branch point and one curve to each fate, arrowheads along the
//!   direction of time, and the root, branch point and fates marked and
//!   named.
//! - `gallery-pseudotime.png`: three genes' expression in every cell
//!   against its pseudotime, faint, with the host's smoothed trend of each
//!   gene over them: a progenitor gene that falls in every cell, and in
//!   each fate's lineage a gene that rises, early in A and late in B.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! embedding, the trajectory curves, each cell's pseudotime and branch,
//! the expression and its smoothed trends (a Gaussian kernel over
//! pseudotime). The renderer draws scatter series (coloured by a column
//! through the colourbar), line series and annotations, all existing
//! parts. The data is synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example trajectory -- [out-dir]
use renderer::config::LegendCorner;
use renderer::data_config::{
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, PointColorMap, ScatterShape,
    XySeries,
};
use renderer::{
    Anchor, Annotation, AnnotationKind, AnnotationLineStyle, ArrowStyle, Chart, Color, ColorMap,
    ExportOptions, ExportSource, NoteAlign, Renderer, SeriesConfig,
};
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// How many cells the study has.
const CELLS: usize = 40_000;
/// The pseudotime at the branch point.
const BRANCH: f64 = 0.4;
/// The smoothed trends' kernel width, in pseudotime.
const BANDWIDTH: f64 = 0.04;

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

/// The trajectory's point at pseudotime `t` on `branch` (0 or 1; the trunk
/// is shared below [`BRANCH`]): a quadratic trunk from (-9, -1) to the
/// branch point (0, 0), then one quadratic curve up and one down.
fn curve(t: f64, branch: usize) -> (f64, f64) {
    if t <= BRANCH {
        let s = t / BRANCH;
        (-9.0 + 9.0 * s, -1.0 + 2.0 * s - s * s)
    } else {
        let s = (t - BRANCH) / (1.0 - BRANCH);
        let sign = if branch == 0 { 1.0 } else { -1.0 };
        (8.5 * s, sign * (7.0 * s * s + 1.5 * s))
    }
}

/// One cell: embedding, pseudotime, branch and three genes' expression.
struct Cell {
    x: f64,
    y: f64,
    time: f64,
    branch: usize,
    genes: [f64; 3],
}

/// The cells: spread around the trajectory at a random pseudotime, the
/// expression a function of pseudotime and branch plus noise.
fn cells() -> Vec<Cell> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    (0..CELLS)
        .map(|_| {
            // More cells late than early, as in a differentiating culture.
            let time = rng.unit().powf(0.8);
            let branch = usize::from(rng.unit() < 0.45);
            let (cx, cy) = curve(time, branch);
            let spread = 0.45 + 0.35 * time;
            let late = ((time - BRANCH) / (1.0 - BRANCH)).max(0.0);
            let progenitor = 3.2 * (1.0 - time).powi(2);
            // Fate A's gene turns on soon after the branch, fate B's late.
            let fate = if branch == 0 {
                3.3 * late.powf(0.7)
            } else {
                2.6 * late.powf(2.4)
            };
            let mut express = |mean: f64| (mean + 0.35 * rng.normal()).max(0.0);
            let genes = [
                express(progenitor),
                express(if branch == 0 { fate } else { 0.1 }),
                express(if branch == 1 { fate } else { 0.1 }),
            ];
            Cell {
                x: cx + spread * rng.normal(),
                y: cy + spread * rng.normal(),
                time: (time + 0.02 * rng.normal()).clamp(0.0, 1.0),
                branch,
                genes,
            }
        })
        .collect()
}

/// The genes, with their colours.
const GENES: [(&str, [u8; 3]); 3] = [
    ("Progenitor gene", [90, 90, 90]),
    ("Fate A gene", [214, 96, 38]),
    ("Fate B gene", [44, 110, 180]),
];

/// Whether `cell` lies on gene `g`'s lineage: every cell for the
/// progenitor gene, the cells of fate A or B for the fate genes.
fn on_lineage(cell: &Cell, g: usize) -> bool {
    g == 0 || cell.branch == g - 1
}

/// The points where each curve is sampled for drawing.
const SAMPLES: usize = 120;

fn register(r: &mut Renderer, cells: &[Cell]) -> Result {
    let x: Vec<f64> = cells.iter().map(|c| c.x).collect();
    let y: Vec<f64> = cells.iter().map(|c| c.y).collect();
    let time: Vec<f64> = cells.iter().map(|c| c.time).collect();
    r.add_column("cell.x", &x)?;
    r.add_column("cell.y", &y)?;
    r.add_column("cell.time", &time)?;
    // Each gene along its lineage: the progenitor gene in every cell, a
    // fate gene in the cells of its branch (the host's lineage split).
    for g in 0..GENES.len() {
        let lineage: Vec<&Cell> = cells.iter().filter(|c| on_lineage(c, g)).collect();
        let time: Vec<f64> = lineage.iter().map(|c| c.time).collect();
        let value: Vec<f64> = lineage.iter().map(|c| c.genes[g]).collect();
        r.add_column(format!("gene.{g}.time"), &time)?;
        r.add_column(format!("gene.{g}"), &value)?;
    }
    // The trajectory: the trunk and each branch, sampled.
    let trunk: Vec<(f64, f64)> = (0..=SAMPLES)
        .map(|i| curve(BRANCH * i as f64 / SAMPLES as f64, 0))
        .collect();
    let branch = |b: usize| -> Vec<(f64, f64)> {
        (0..=SAMPLES)
            .map(|i| curve(BRANCH + (1.0 - BRANCH) * i as f64 / SAMPLES as f64, b))
            .collect()
    };
    for (id, points) in [
        ("trunk", trunk),
        ("fate.a", branch(0)),
        ("fate.b", branch(1)),
    ] {
        let px: Vec<f64> = points.iter().map(|p| p.0).collect();
        let py: Vec<f64> = points.iter().map(|p| p.1).collect();
        r.add_column(format!("{id}.x"), &px)?;
        r.add_column(format!("{id}.y"), &py)?;
    }
    let nodes = [
        curve(0.0, 0),
        curve(BRANCH, 0),
        curve(1.0, 0),
        curve(1.0, 1),
    ];
    let nx: Vec<f64> = nodes.iter().map(|p| p.0).collect();
    let ny: Vec<f64> = nodes.iter().map(|p| p.1).collect();
    r.add_column("node.x", &nx)?;
    r.add_column("node.y", &ny)?;
    // Each gene's trend: a Gaussian kernel mean over pseudotime, on a grid.
    let grid: Vec<f64> = (0..=100).map(|i| f64::from(i) / 100.0).collect();
    for g in 0..GENES.len() {
        let trend: Vec<f64> = grid
            .iter()
            .map(|&t| {
                let (mut sum, mut weight) = (0.0, 0.0);
                for c in cells.iter().filter(|c| on_lineage(c, g)) {
                    let w = (-0.5 * ((c.time - t) / BANDWIDTH).powi(2)).exp();
                    sum += w * c.genes[g];
                    weight += w;
                }
                sum / weight
            })
            .collect();
        r.add_column(format!("trend.{g}"), &trend)?;
    }
    r.add_column("trend.t", &grid)?;
    Ok(())
}

/// The cells coloured by pseudotime through the colourbar.
fn cells_by_time() -> SeriesConfig {
    SeriesConfig::new(
        "cells",
        "cell.x",
        "cell.y",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(Color::from_rgba8(120, 120, 120, 200))
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(2.6)
                .with_point_color_map(Some(PointColorMap::new("cell.time"))),
        )),
    )
}

/// One curve of the trajectory as a thick dark line.
fn path(id: &str) -> SeriesConfig {
    SeriesConfig::new(
        id,
        format!("{id}.x"),
        format!("{id}.y"),
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(25, 25, 25))
                .with_line_width(3.5),
        )),
    )
}

/// The root, branch point and fates: white dots ringed in black, a black
/// dot under a smaller white one.
fn nodes(id: &str, color: Color, size: f32) -> SeriesConfig {
    SeriesConfig::new(
        id,
        "node.x",
        "node.y",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(color)
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(size),
        )),
    )
}

/// An arrowhead along the trajectory at pseudotime `t` on `branch`,
/// pointing the way time runs: the host gives the head's two points.
fn arrow(t: f64, branch: usize) -> Annotation {
    let (x0, y0) = curve(t - 0.02, branch);
    let (x1, y1) = curve(t, branch);
    let ink = Color::from_rgb8(25, 25, 25);
    Annotation::new(AnnotationKind::Arrow {
        from: Anchor::Data { x: x0, y: y0 },
        to: Anchor::Data { x: x1, y: y1 },
        style: ArrowStyle::new()
            .with_line(AnnotationLineStyle::new().with_color(ink).with_width(3.5))
            .with_head_length(16.0)
            .with_head_width(14.0),
        text: None,
    })
}

fn notes() -> Vec<Annotation> {
    let ink = Color::from_rgb8(25, 25, 25);
    let label = |(x, y): (f64, f64), dx: f64, dy: f64, text: &str, align| {
        Annotation::text(
            Anchor::Data {
                x: x + dx,
                y: y + dy,
            },
            text,
            ink,
            15.0,
        )
        .with_align(align)
    };
    vec![
        arrow(0.22, 0),
        arrow(0.75, 0),
        arrow(0.75, 1),
        label(curve(0.0, 0), 0.0, -1.6, "Progenitors", NoteAlign::Center),
        label(curve(BRANCH, 0), 0.6, -1.4, "Branch point", NoteAlign::Left),
        label(curve(1.0, 0), -0.6, 1.0, "Fate A", NoteAlign::Right),
        label(curve(1.0, 1), -0.6, -1.4, "Fate B", NoteAlign::Right),
    ]
}

fn save(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], path: &Path) -> Result {
    r.save_blocking(
        ExportSource::chart(chart, series),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        path,
    )?;
    println!("{}", path.display());
    Ok(())
}

fn trajectory_chart() -> Chart {
    let mut chart = Chart::sized(1000, 860)
        .with_title("Differentiation trajectory")
        .with_x_title("UMAP 1")
        .with_y_title("UMAP 2");
    chart.set_x_range(-12.0, 12.0);
    chart.set_y_range(-12.0, 12.0);
    let config = chart.config_mut();
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.legend.visible = false;
    config.annotations.items = notes();
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Viridis;
    bar.axis.min = 0.0;
    bar.axis.max = 1.0;
    bar.axis.major_spacing = 0.25;
    config.colorbar = Some(bar);
    let mut chart = chart.with_colorbar_title("Pseudotime");
    chart.fit_layout();
    chart
}

/// Each gene's expression per cell, faint, in the gene's colour.
fn expression(g: usize) -> SeriesConfig {
    let [r, gg, b] = GENES[g].1;
    SeriesConfig::new(
        format!("expr.{g}"),
        format!("gene.{g}.time"),
        format!("gene.{g}"),
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(Color::from_rgba8(r, gg, b, 22))
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(2.4),
        )),
    )
}

/// Each gene's smoothed trend, in the gene's colour.
fn trend(g: usize) -> SeriesConfig {
    let (name, [r, gg, b]) = GENES[g];
    SeriesConfig::new(
        format!("trend.{g}"),
        "trend.t",
        format!("trend.{g}"),
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(r, gg, b))
                .with_line_width(3.5),
        )),
    )
    .label(name)
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let cells = cells();
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    register(&mut r, &cells)?;

    let series = vec![
        cells_by_time(),
        path("trunk"),
        path("fate.a"),
        path("fate.b"),
        nodes("node.ring", Color::from_rgb8(25, 25, 25), 17.0),
        nodes("nodes", Color::WHITE, 11.0),
    ];
    save(
        &mut r,
        &trajectory_chart(),
        &series,
        &out.join("gallery-trajectory.png"),
    )?;

    let mut trends = Chart::sized(1000, 640)
        .with_title("Gene expression along pseudotime")
        .with_x_title("Pseudotime")
        .with_y_title("Expression (log)");
    trends.set_x_range(0.0, 1.0);
    trends.set_y_range(0.0, 4.5);
    trends.config_mut().grid.show_major_x = false;
    trends.config_mut().annotations.items = vec![
        Annotation::reference_line(
            renderer::AnnotationAxis::X,
            BRANCH,
            Color::from_rgb8(110, 110, 110),
            1.2,
        )
        .with_line_style(renderer::line::LineStylePreset::Dash),
        Annotation::text(
            Anchor::Data {
                x: BRANCH + 0.01,
                y: 4.3,
            },
            "Branch point",
            Color::from_rgb8(60, 60, 60),
            13.0,
        )
        .with_align(NoteAlign::Left),
    ];
    let lines: Vec<SeriesConfig> = (0..GENES.len()).map(trend).collect();
    let mut trends = trends.with_legend_from(&lines);
    trends.config_mut().legend.corner = LegendCorner::TopRight;
    trends.fit_layout();
    let mut all: Vec<SeriesConfig> = (0..GENES.len()).map(expression).collect();
    all.extend(lines);
    save(&mut r, &trends, &all, &out.join("gallery-pseudotime.png"))
}

//! Ridgeline and PCA biplot views of an expression study (#681, #682).
//!
//! - `gallery-ridgeline.png`: one gene's expression density in each of
//!   eight cell types, stacked with offsets (`Config::line_offsets`). Each
//!   ridge is a line filled to its baseline, the lower ridges in front.
//! - `gallery-biplot.png`: samples' scores on the first two principal
//!   components, coloured by condition. The genes' loadings are arrows from
//!   the origin (a vector series), named at their tips.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! densities, the scores, the loadings, the explained variance in the axis
//! titles and where the names go. The renderer shifts each ridge by its
//! member step, which is display configuration. Each value is registered
//! once. The data is synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example ridgeline_biplot -- [out-dir]
use renderer::config::{LegendCorner, TickVisibility};
use renderer::data_config::{
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, LineFill, LineOffsets,
    ScatterShape, VectorPivot, VectorScale, XySeries,
};
use renderer::{
    Anchor, Annotation, AnnotationAxis, Chart, Color, ExportOptions, ExportSource, NoteAlign,
    Renderer, SeriesConfig,
};
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A small deterministic generator (xorshift64*), so every run draws the
/// same study.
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

fn rgb(c: [u8; 3], alpha: u8) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], alpha)
}

// ── Ridgeline ──────────────────────────────────────────────────────────

/// Cell types, top to bottom: name, colour, the share of cells that
/// express the gene and its mean log expression in them.
const TYPES: [(&str, [u8; 3], f64, f64); 8] = [
    ("Naive CD4 T", [66, 133, 196], 0.30, 1.2),
    ("Memory CD4 T", [97, 160, 210], 0.45, 1.8),
    ("CD8 T", [214, 96, 77], 0.85, 3.4),
    ("NK", [178, 24, 43], 0.70, 2.6),
    ("B", [146, 197, 222], 0.10, 1.0),
    ("CD14 Mono", [90, 174, 97], 0.05, 0.9),
    ("CD16 Mono", [27, 120, 55], 0.08, 1.1),
    ("pDC", [153, 112, 171], 0.20, 1.6),
];
/// The ridges' vertical step: member `k` is drawn `k` steps down.
const STEP: f64 = -0.62;
/// The density grid: log expression 0..6.
const GRID: usize = 241;
const MAX_EXPRESSION: f64 = 6.0;

/// Each type's density of log expression over the grid: a Gaussian kernel
/// estimate over 2,000 cells, computed by the host. The peak at zero is the
/// cells that do not express the gene.
fn densities() -> Vec<Vec<f64>> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let bandwidth = 0.18;
    let norm = 1.0 / (2000.0 * bandwidth * (std::f64::consts::TAU).sqrt());
    TYPES
        .iter()
        .map(|&(_, _, share, mean)| {
            let cells: Vec<f64> = (0..2000)
                .map(|_| {
                    if rng.unit() < share {
                        (mean + 0.55 * rng.normal()).max(0.05)
                    } else {
                        0.0
                    }
                })
                .collect();
            (0..GRID)
                .map(|i| {
                    let x = MAX_EXPRESSION * i as f64 / (GRID - 1) as f64;
                    norm * cells
                        .iter()
                        .map(|&c| (-0.5 * ((x - c) / bandwidth).powi(2)).exp())
                        .sum::<f64>()
                })
                .collect()
        })
        .collect()
}

fn register_ridges(r: &mut Renderer) -> Result<f64> {
    let x: Vec<f64> = (0..GRID)
        .map(|i| MAX_EXPRESSION * i as f64 / (GRID - 1) as f64)
        .collect();
    r.add_column("ridge.x", &x)?;
    let densities = densities();
    // Scale every ridge by the tallest so the highest peak spans 1.3
    // steps: a display choice the host makes once.
    let top = densities.iter().flatten().fold(0.0f64, |a, &b| a.max(b));
    let scale = 1.3 * STEP.abs() / top;
    for (k, density) in densities.iter().enumerate() {
        // Tails below f32's range are zero to the host too (#609).
        let y: Vec<f64> = density
            .iter()
            .map(|d| if d * scale < 1e-30 { 0.0 } else { d * scale })
            .collect();
        r.add_column(format!("ridge.y.{k}"), &y)?;
    }
    Ok(scale)
}

fn ridge_series() -> Vec<SeriesConfig> {
    TYPES
        .iter()
        .enumerate()
        .map(|(k, &(name, color, ..))| {
            SeriesConfig::new(
                format!("ridge.{k}"),
                "ridge.x",
                format!("ridge.y.{k}"),
                DataRenderType::Xy(XySeries::line(
                    DataLineStyleConfig::new()
                        .with_line_color(Color::from_rgb8(40, 40, 40))
                        .with_line_width(1.2)
                        .with_fill(Some(LineFill::ToBaseline(0.0)))
                        .with_fill_color(Some(rgb(color, 230))),
                )),
            )
            .label(name)
        })
        .collect()
}

fn ridgeline() -> (Chart, Vec<SeriesConfig>) {
    let mut chart = Chart::sized(900, 800)
        .with_title("GZMB expression by cell type")
        .with_x_title(r"$\log(1 + \mathrm{counts})$");
    chart.set_x_range(0.0, MAX_EXPRESSION);
    let bottom = STEP * (TYPES.len() - 1) as f64;
    chart.set_y_range(bottom - 0.1, 1.45 * STEP.abs());
    let series = ridge_series();
    {
        let config = chart.config_mut();
        config.line_offsets = Some(
            LineOffsets::new()
                .with_series(series.iter().map(|s| s.series_id.clone().into()).collect())
                .with_step_y(STEP),
        );
        config.legend.visible = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_y = false;
        config.left_y.label_style.visible = false;
        config.left_y.tick = TickVisibility::None;
        // Each type's name above its baseline, at the right edge.
        config.annotations.items = TYPES
            .iter()
            .enumerate()
            .map(|(k, &(name, ..))| {
                Annotation::text(
                    Anchor::Data {
                        x: 0.99 * MAX_EXPRESSION,
                        y: STEP * k as f64 + 0.16,
                    },
                    name,
                    Color::from_rgb8(30, 30, 30),
                    14.0,
                )
                .with_align(NoteAlign::Right)
            })
            .collect();
    }
    chart.fit_layout();
    (chart, series)
}

// ── PCA biplot ─────────────────────────────────────────────────────────

/// The conditions: name, colour and the centre of their scores.
const CONDITIONS: [(&str, [u8; 3], (f64, f64)); 3] = [
    ("Control", [120, 120, 120], (-4.5, -0.6)),
    ("Drug A", [66, 133, 196], (2.8, 3.0)),
    ("Drug B", [214, 96, 77], (3.2, -3.2)),
];
/// The genes and their loadings on PC1 and PC2.
const LOADINGS: [(&str, f64, f64); 8] = [
    ("MKI67", 0.42, 0.05),
    ("TOP2A", 0.38, 0.12),
    ("CDKN1A", -0.35, 0.08),
    ("GADD45A", -0.28, -0.18),
    ("IFIT1", 0.15, 0.46),
    ("ISG15", 0.10, 0.41),
    ("HMOX1", 0.12, -0.44),
    ("NQO1", 0.20, -0.36),
];
/// The explained variance of PC1 and PC2, in percent.
const EXPLAINED: (f64, f64) = (41.8, 23.6);
/// The loadings are drawn this many score units per unit of loading.
const LOADING_SCALE: f64 = 14.0;

fn register_biplot(r: &mut Renderer) -> Result {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for (k, &(_, _, (cx, cy))) in CONDITIONS.iter().enumerate() {
        let (x, y): (Vec<f64>, Vec<f64>) = (0..50)
            .map(|_| (cx + 1.3 * rng.normal(), cy + 1.1 * rng.normal()))
            .unzip();
        r.add_column(format!("score.x.{k}"), &x)?;
        r.add_column(format!("score.y.{k}"), &y)?;
    }
    // Each gene's arrow tip, in score units: the arrow's anchor (its tip
    // sits there) and its components (it runs back to the origin), so a
    // pick answers the gene whose tip is nearest.
    let x: Vec<f64> = LOADINGS.iter().map(|l| l.1 * LOADING_SCALE).collect();
    let y: Vec<f64> = LOADINGS.iter().map(|l| l.2 * LOADING_SCALE).collect();
    r.add_column("loading.x", &x)?;
    r.add_column("loading.y", &y)?;
    Ok(())
}

fn biplot_series() -> Vec<SeriesConfig> {
    let mut series: Vec<SeriesConfig> = CONDITIONS
        .iter()
        .enumerate()
        .map(|(k, &(name, color, _))| {
            SeriesConfig::new(
                format!("scores.{k}"),
                format!("score.x.{k}"),
                format!("score.y.{k}"),
                DataRenderType::Xy(XySeries::scatter(
                    DataScatterStyleConfig::new()
                        .with_point_color(rgb(color, 210))
                        .with_point_shape(ScatterShape::CircleFilled)
                        .with_point_size(8.0),
                )),
            )
            .label(name)
        })
        .collect();
    series.push(
        SeriesConfig::vectors(
            "loadings",
            "loading.x",
            "loading.y",
            "loading.x",
            "loading.y",
        )
        .pivot(VectorPivot::Tip)
        .style_vectors(|style| {
            style.color = Color::from_rgb8(40, 40, 40);
            style.width_px = 1.6;
            style.scale = VectorScale::Data { factor: 1.0 };
            style.head_length_px = 10.0;
            style.head_width_px = 8.0;
        }),
    );
    series
}

fn biplot() -> (Chart, Vec<SeriesConfig>) {
    let mut chart = Chart::sized(900, 800)
        .with_title("Principal components of 150 samples")
        .with_x_title(&format!("PC1 ({:.1} %)", EXPLAINED.0))
        .with_y_title(&format!("PC2 ({:.1} %)", EXPLAINED.1));
    chart.set_x_range(-9.0, 9.0);
    chart.set_y_range(-8.0, 8.0);
    let ink = Color::from_rgb8(30, 30, 30);
    let axis = Color::from_rgb8(150, 150, 150);
    let mut notes = vec![
        Annotation::reference_line(AnnotationAxis::X, 0.0, axis, 1.0),
        Annotation::reference_line(AnnotationAxis::Y, 0.0, axis, 1.0),
    ];
    // Each gene's name just past its arrow's tip, on the side it points to.
    notes.extend(LOADINGS.iter().map(|&(name, u, v)| {
        let reach = LOADING_SCALE * 1.12;
        Annotation::text(
            Anchor::Data {
                x: u * reach,
                y: v * reach,
            },
            name,
            ink,
            13.0,
        )
        .with_align(if u < 0.0 {
            NoteAlign::Right
        } else {
            NoteAlign::Left
        })
    }));
    chart.config_mut().annotations.items = notes;
    let series = biplot_series();
    let mut chart = chart.with_legend_from(&series);
    chart.config_mut().legend.corner = LegendCorner::BottomLeft;
    chart.fit_layout();
    (chart, series)
}

fn save(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], path: &Path) -> Result {
    let options = ExportOptions::panel(1.0).with_clear(Color::WHITE);
    r.save_blocking(ExportSource::chart(chart, series), options, path)?;
    println!("{}", path.display());
    Ok(())
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    register_ridges(&mut r)?;
    register_biplot(&mut r)?;
    let (chart, series) = ridgeline();
    save(&mut r, &chart, &series, &out.join("gallery-ridgeline.png"))?;
    let (chart, series) = biplot();
    save(&mut r, &chart, &series, &out.join("gallery-biplot.png"))?;
    Ok(())
}

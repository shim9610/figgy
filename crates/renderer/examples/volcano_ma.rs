//! Volcano and MA plots of a differential expression study (#652).
//!
//! - `gallery-volcano.png`: each gene's log2 fold change against its
//!   −log10 p, coloured by significance class, with the fold change and
//!   p thresholds as reference lines and the ten most significant genes
//!   labelled.
//! - `gallery-ma.png`: each gene's mean log2 expression against its log2
//!   fold change, in the same classes.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! fold changes, −log10 p, the class of each gene and which genes to name.
//! It also places the name labels (a greedy pass that keeps them apart).
//! The classes are three series: each gene is registered once, in its
//! class's columns, and the legend names the classes. The data is
//! synthetic: 20,000 genes, 600 of them changed.
//!
//! cargo run --locked --release -p figgy-renderer --example volcano_ma -- [out-dir]
use renderer::config::LegendCorner;
use renderer::data_config::{DataRenderType, DataScatterStyleConfig, ScatterShape, XySeries};
use renderer::line::LineStylePreset;
use renderer::{
    Anchor, Annotation, AnnotationAxis, AnnotationKind, AnnotationLineStyle, ArrowStyle, Chart,
    Color, ExportOptions, ExportSource, NoteAlign, Renderer, SeriesConfig,
};
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The fold change and p thresholds.
const FOLD: f64 = 1.0;
const P: f64 = 0.05;
/// How many genes are named.
const NAMED: usize = 10;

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

/// One gene of the study.
struct Gene {
    name: String,
    mean: f64,
    fold: f64,
    log_p: f64,
}

fn study() -> Vec<Gene> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    (0..20_000)
        .map(|i| {
            let mean = 2.0 + 10.0 * rng.unit().powf(0.7);
            // Changed genes shift by 1 to 4 log2 units; the rest are noise
            // that shrinks with expression.
            let changed = i % 33 == 0;
            let noise = 0.25 + 1.2 / mean;
            let shift = if changed {
                (1.0 + 3.0 * rng.unit()) * if rng.unit() < 0.5 { -1.0 } else { 1.0 }
            } else {
                0.0
            };
            let fold = shift + noise * rng.normal();
            // A Wald-like z from the fold change and its standard error.
            let z = (fold / (1.3 * noise)).abs();
            let log_p = (z * z / 2.0 + (z * (std::f64::consts::PI / 2.0).sqrt()).ln().max(0.0))
                / std::f64::consts::LN_10;
            Gene {
                name: format!("G{:05}", i + 1),
                mean,
                fold,
                log_p,
            }
        })
        .collect()
}

/// The classes: up, down, not significant.
const CLASSES: [(&str, [u8; 3]); 3] = [
    ("Up", [200, 50, 50]),
    ("Down", [40, 90, 180]),
    ("Not significant", [175, 175, 175]),
];

fn class(gene: &Gene) -> usize {
    let significant = gene.log_p >= -P.log10() && gene.fold.abs() >= FOLD;
    match (significant, gene.fold > 0.0) {
        (true, true) => 0,
        (true, false) => 1,
        (false, _) => 2,
    }
}

/// Registers each class's columns: fold change, −log10 p and mean.
fn register(r: &mut Renderer, genes: &[Gene]) -> Result {
    for (k, _) in CLASSES.iter().enumerate() {
        let members = || genes.iter().filter(|g| class(g) == k);
        let fold: Vec<f64> = members().map(|g| g.fold).collect();
        let log_p: Vec<f64> = members().map(|g| g.log_p).collect();
        let mean: Vec<f64> = members().map(|g| g.mean).collect();
        r.add_column(format!("fold.{k}"), &fold)?;
        r.add_column(format!("logp.{k}"), &log_p)?;
        r.add_column(format!("mean.{k}"), &mean)?;
    }
    Ok(())
}

/// The three class series of `x` against `y` (column prefixes), the
/// non-significant genes drawn first, under the others.
fn series(x: &str, y: &str) -> Vec<SeriesConfig> {
    [2, 1, 0]
        .into_iter()
        .map(|k| {
            let (name, [r, g, b]) = CLASSES[k];
            SeriesConfig::new(
                name,
                format!("{x}.{k}"),
                format!("{y}.{k}"),
                DataRenderType::Xy(XySeries::scatter(
                    DataScatterStyleConfig::new()
                        .with_point_color(Color::from_rgba8(r, g, b, 200))
                        .with_point_shape(ScatterShape::CircleFilled)
                        .with_point_size(if k == 2 { 3.0 } else { 4.5 }),
                )),
            )
            .label(name)
        })
        .collect()
}

fn dashed(axis: AnnotationAxis, value: f64) -> Annotation {
    Annotation::reference_line(axis, value, Color::from_rgb8(90, 90, 90), 1.0)
        .with_line_style(LineStylePreset::Dash)
}

/// Name labels for the `NAMED` most significant genes, placed by the host:
/// each beside its point, away from zero fold change, moved up until it
/// clears the labels already placed on its side.
fn labels(genes: &[Gene], y_span: f64) -> Vec<Annotation> {
    let mut top: Vec<&Gene> = genes.iter().filter(|g| class(g) < 2).collect();
    top.sort_by(|a, b| b.log_p.total_cmp(&a.log_p));
    top.truncate(NAMED);
    // Lowest first, so a label moves up past the ones below it.
    top.sort_by(|a, b| a.log_p.total_cmp(&b.log_p));
    let gap = y_span * 0.045;
    let mut placed: [Vec<f64>; 2] = Default::default();
    let ink = Color::from_rgb8(40, 40, 40);
    let mut out = Vec::new();
    for gene in top {
        let side = usize::from(gene.fold > 0.0);
        let mut y = gene.log_p + gap;
        while placed[side].iter().any(|&other| (other - y).abs() < gap) {
            y += gap * 0.5;
        }
        placed[side].push(y);
        let dx = if side == 1 { 0.6 } else { -0.6 };
        let at = Anchor::Data {
            x: gene.fold + dx,
            y,
        };
        let align = if side == 1 {
            NoteAlign::Left
        } else {
            NoteAlign::Right
        };
        out.push(Annotation::text(at.clone(), &gene.name, ink, 13.0).with_align(align));
        out.push(Annotation::new(AnnotationKind::Arrow {
            from: at,
            to: Anchor::Data {
                x: gene.fold,
                y: gene.log_p,
            },
            style: ArrowStyle::new()
                .with_line(AnnotationLineStyle::new().with_color(ink).with_width(0.8))
                .with_head_length(0.0)
                .with_head_width(0.0),
            text: None,
        }));
    }
    out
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
    let genes = study();
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    register(&mut r, &genes)?;

    let top = genes.iter().map(|g| g.log_p).fold(0.0, f64::max);
    let reach = genes.iter().map(|g| g.fold.abs()).fold(0.0, f64::max);
    let (x_max, y_max) = ((reach + 1.0).ceil(), (top * 1.12).ceil());
    let mut volcano = Chart::sized(1000, 800)
        .with_title("Differential expression")
        .with_x_title(r"$\log_2$ fold change")
        .with_y_title(r"$-\log_{10} p$");
    volcano.set_x_range(-x_max, x_max);
    volcano.set_y_range(0.0, y_max);
    let mut notes = vec![
        dashed(AnnotationAxis::X, -FOLD),
        dashed(AnnotationAxis::X, FOLD),
        dashed(AnnotationAxis::Y, -P.log10()),
    ];
    notes.extend(labels(&genes, y_max));
    volcano.config_mut().annotations.items = notes;
    let volcano_series = series("fold", "logp");
    let mut volcano = volcano.with_legend_from(&volcano_series);
    // The named genes sit in the upper corners.
    volcano.config_mut().legend.corner = LegendCorner::BottomRight;
    volcano.fit_layout();
    save(
        &mut r,
        &volcano,
        &volcano_series,
        &out.join("gallery-volcano.png"),
    )?;

    let mut ma = Chart::sized(1000, 700)
        .with_title("MA plot")
        .with_x_title(r"Mean $\log_2$ expression")
        .with_y_title(r"$\log_2$ fold change");
    // Room past the highest mean for the legend.
    ma.set_x_range(0.0, 14.0);
    ma.set_y_range(-x_max, x_max);
    ma.config_mut().annotations.items = vec![
        Annotation::reference_line(AnnotationAxis::Y, 0.0, Color::from_rgb8(60, 60, 60), 1.2),
        dashed(AnnotationAxis::Y, -FOLD),
        dashed(AnnotationAxis::Y, FOLD),
    ];
    let ma_series = series("mean", "fold");
    let mut ma = ma.with_legend_from(&ma_series);
    ma.fit_layout();
    save(&mut r, &ma, &ma_series, &out.join("gallery-ma.png"))?;
    Ok(())
}

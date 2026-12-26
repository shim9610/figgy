//! Manhattan and QQ plots of a genome-wide association study (#658).
//!
//! - `gallery-manhattan.png`: every SNP at its position on a genomic x axis
//!   (`AxisOptions::genomic`, #645) of the 22 autosomes and X, against its
//!   −log10 p, chromosomes in alternating colours, with the genome-wide
//!   (5e-8) and suggestive (1e-5) significance lines.
//! - `gallery-qq.png`: the observed −log10 p of every SNP against the
//!   expected one under the null, with the y = x diagonal.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! −log10 p of each SNP, the sorted observed values and their expected
//! quantiles −log10((i + 0.5) / n), i counted from 0. The renderer places
//! them. The alternating colours are two series: the host splits the rows
//! by chromosome parity, so each row is registered once, in one series'
//! columns. The data is synthetic: uniform p values under the null, plus
//! three association peaks.
//!
//! cargo run --locked --release -p figgy-renderer --example manhattan_qq -- [out-dir] [--snps N]
//!
//! With `--snps N` (default 1,000,000) the example draws N SNPs and prints
//! the time of the first and of a later Manhattan export (no thinning: every
//! SNP is drawn).
use renderer::genomic::{GenomicAxis, GenomicSegment};
use renderer::line::LineStylePreset;
use renderer::theme::{ChartKind, ThemeFamily};
use renderer::{
    Annotation, AnnotationAxis, Chart, Color, ExportOptions, ExportSource, Renderer, SeriesConfig,
};
use std::path::{Path, PathBuf};
use std::time::Instant;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// GRCh38 lengths of chromosomes 1 to 22 and X, in base pairs.
const CHROMOSOMES: [(&str, f64); 23] = [
    ("1", 248_956_422.0),
    ("2", 242_193_529.0),
    ("3", 198_295_559.0),
    ("4", 190_214_555.0),
    ("5", 181_538_259.0),
    ("6", 170_805_979.0),
    ("7", 159_345_973.0),
    ("8", 145_138_636.0),
    ("9", 138_394_717.0),
    ("10", 133_797_422.0),
    ("11", 135_086_622.0),
    ("12", 133_275_309.0),
    ("13", 114_364_328.0),
    ("14", 107_043_718.0),
    ("15", 101_991_189.0),
    ("16", 90_338_345.0),
    ("17", 83_257_441.0),
    ("18", 80_373_285.0),
    ("19", 58_617_616.0),
    ("20", 64_444_167.0),
    ("21", 46_709_983.0),
    ("22", 50_818_468.0),
    ("X", 156_040_895.0),
];

/// Three association peaks: chromosome index, centre (bp), width (bp) and
/// the peak's −log10 p.
const PEAKS: [(usize, f64, f64, f64); 3] = [
    (1, 60.0e6, 0.12e6, 14.0),
    (5, 32.5e6, 0.08e6, 22.0),
    (15, 53.8e6, 0.1e6, 9.5),
];

/// The genome-wide and suggestive thresholds, as −log10 p.
fn thresholds() -> (f64, f64) {
    (-(5e-8f64).log10(), -(1e-5f64).log10())
}

/// A small deterministic generator (xorshift64*), so every run draws the
/// same study.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        // In (0, 1]: never 0, so −log10 stays finite.
        (bits as f64 + 1.0) / (1u64 << 53) as f64
    }
}

/// One study's SNPs, split by chromosome parity: `[odd, even]` (chromosome
/// 1 is odd), each as position, chromosome index and −log10 p columns; and
/// every SNP's −log10 p, for the QQ plot.
struct Study {
    halves: [(Vec<u32>, Vec<u32>, Vec<f32>); 2],
    all: Vec<f32>,
}

fn study(snps: usize) -> Study {
    let genome: f64 = CHROMOSOMES.iter().map(|c| c.1).sum();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut halves: [(Vec<u32>, Vec<u32>, Vec<f32>); 2] = Default::default();
    let mut all = Vec::with_capacity(snps);
    // SNPs evenly spread over the genome in order, with a little jitter:
    // chromosome by chromosome, as a GWAS summary file lists them.
    let step = genome / snps as f64;
    let mut chromosome = 0;
    let mut start = 0.0;
    for i in 0..snps {
        let g = (i as f64 + rng.unit()) * step;
        while chromosome + 1 < CHROMOSOMES.len() && g >= start + CHROMOSOMES[chromosome].1 {
            start += CHROMOSOMES[chromosome].1;
            chromosome += 1;
        }
        let position = (g - start).floor().clamp(1.0, CHROMOSOMES[chromosome].1);
        // Null: p uniform, so −log10 p is exponential.
        let mut value = -rng.unit().log10();
        for &(c, centre, width, height) in &PEAKS {
            if c == chromosome {
                let z = (position - centre) / width;
                let signal = height * (-0.5 * z * z).exp();
                // Linked SNPs near the lead SNP scatter below the peak.
                value = value.max(signal * (0.3 + 0.7 * rng.unit()));
            }
        }
        let half = &mut halves[chromosome % 2];
        half.0.push(position as u32);
        half.1.push(chromosome as u32);
        half.2.push(value as f32);
        all.push(value as f32);
    }
    Study { halves, all }
}

/// The QQ plot's columns: expected and observed −log10 p, both in
/// descending order.
fn quantiles(mut observed: Vec<f32>) -> (Vec<f32>, Vec<f32>) {
    observed.sort_by(|a, b| b.total_cmp(a));
    let n = observed.len() as f64;
    let expected = (0..observed.len())
        .map(|i| -((i as f64 + 0.5) / n).log10() as f32)
        .collect();
    (expected, observed)
}

fn genome_axis() -> GenomicAxis {
    GenomicAxis::new(
        CHROMOSOMES
            .iter()
            .map(|&(name, length)| GenomicSegment::new(name, length))
            .collect::<Vec<_>>(),
    )
    .with_gap_fraction(0.004)
}

/// Registers the study's columns and returns the Manhattan chart and series.
fn manhattan(r: &mut Renderer, study: &Study) -> Result<(Chart, Vec<SeriesConfig>)> {
    let mut series = Vec::new();
    for (k, (position, chromosome, value)) in study.halves.iter().enumerate() {
        r.add_column(format!("gwas.pos.{k}"), position)?;
        r.add_column(format!("gwas.chr.{k}"), chromosome)?;
        r.add_column(format!("gwas.p.{k}"), value)?;
        let name = if k == 0 {
            "Odd chromosomes"
        } else {
            "Even chromosomes"
        };
        series.push(
            SeriesConfig::scatter(name, format!("gwas.pos.{k}"), format!("gwas.p.{k}"))
                .with_x_segment_column(Some(format!("gwas.chr.{k}").into())),
        );
    }
    let mut chart = Chart::sized(1600, 600)
        .with_title("Genome-wide association")
        .with_x_title("Chromosome")
        .with_y_title(r"$-\log_{10} p$");
    let axis = genome_axis();
    let (min, max) = axis.full_range();
    let top = f64::from(study.all.iter().copied().fold(0.0, f32::max)).ceil() + 1.0;
    {
        let config = chart.config_mut();
        config.bottom_x.genomic = Some(axis);
        config.legend.visible = false;
        config.grid.show_major_x = false;
    }
    chart.set_x_range(min, max);
    chart.set_y_range(0.0, top);
    let mut theme = ThemeFamily::Gallery.theme(ChartKind::Scatter);
    theme.series.palette = vec![
        Color::from_rgb8(31, 78, 140),
        Color::from_rgb8(120, 160, 205),
    ];
    theme.series.lines.marker_size = 2.5;
    chart.apply_custom_theme(&theme, &mut series)?;
    let (genome_wide, suggestive) = thresholds();
    chart.config_mut().annotations.items = vec![
        Annotation::reference_line(
            AnnotationAxis::Y,
            genome_wide,
            Color::from_rgb8(200, 40, 40),
            1.5,
        ),
        Annotation::reference_line(
            AnnotationAxis::Y,
            suggestive,
            Color::from_rgb8(120, 120, 120),
            1.0,
        )
        .with_line_style(LineStylePreset::Dash),
    ];
    Ok((chart, series))
}

/// Registers the QQ columns and returns the QQ chart and series.
fn qq(r: &mut Renderer, study: &Study) -> Result<(Chart, Vec<SeriesConfig>)> {
    let (expected, observed) = quantiles(study.all.clone());
    let top_x = f64::from(expected.first().copied().unwrap_or(1.0)).ceil();
    let top_y = f64::from(observed.first().copied().unwrap_or(1.0)).ceil() + 1.0;
    r.add_column("qq.expected", &expected)?;
    r.add_column("qq.observed", &observed)?;
    let diagonal = [0.0, top_x];
    r.add_column("qq.diagonal", &diagonal.as_slice())?;
    let mut series = vec![
        SeriesConfig::scatter("SNPs", "qq.expected", "qq.observed"),
        SeriesConfig::line("y = x", "qq.diagonal", "qq.diagonal"),
    ];
    let mut chart = Chart::sized(700, 700)
        .with_title("QQ plot")
        .with_x_title(r"Expected $-\log_{10} p$")
        .with_y_title(r"Observed $-\log_{10} p$");
    chart.config_mut().legend.visible = false;
    chart.set_x_range(0.0, top_x);
    chart.set_y_range(0.0, top_y);
    let mut theme = ThemeFamily::Gallery.theme(ChartKind::Line);
    theme.series.palette = vec![Color::from_rgb8(31, 78, 140), Color::from_rgb8(200, 40, 40)];
    theme.series.lines.marker_size = 3.0;
    chart.apply_custom_theme(&theme, &mut series)?;
    Ok((chart, series))
}

fn save(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], path: &Path) -> Result<f64> {
    let started = Instant::now();
    let options = ExportOptions::panel(1.0).with_clear(Color::WHITE);
    r.save_blocking(ExportSource::chart(chart, series), options, path)?;
    let seconds = started.elapsed().as_secs_f64();
    println!("{}: {seconds:.3} s", path.display());
    Ok(seconds)
}

fn main() -> Result {
    let mut out = PathBuf::from(".");
    let mut snps = 1_000_000;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--snps" {
            snps = args.next().ok_or("--snps needs a count")?.parse()?;
        } else {
            out = PathBuf::from(arg);
        }
    }
    std::fs::create_dir_all(&out)?;
    let study = study(snps);
    // The Manhattan plot's three columns of every SNP, at up to 8 bytes a
    // value, with room to grow; the device may clamp it to what one
    // storage binding holds.
    let pool = (snps as u64 * 32).max(128 << 20);
    let mut r =
        Renderer::headless_blocking(renderer::HeadlessOptions::new().with_column_pool_bytes(pool))?;
    let (chart, series) = manhattan(&mut r, &study)?;
    let first = save(&mut r, &chart, &series, &out.join("gallery-manhattan.png"))?;
    let later = save(&mut r, &chart, &series, &out.join("gallery-manhattan.png"))?;
    println!("manhattan: {snps} SNPs, first export {first:.3} s, later export {later:.3} s");
    // The QQ plot reads its own two columns: the Manhattan columns leave
    // the pool first, so a large study fits a device that holds one plot's
    // columns at a time.
    for k in 0..2 {
        for column in ["pos", "chr", "p"] {
            r.remove_column(&format!("gwas.{column}.{k}"))?;
        }
    }
    let (chart, series) = qq(&mut r, &study)?;
    save(&mut r, &chart, &series, &out.join("gallery-qq.png"))?;
    Ok(())
}

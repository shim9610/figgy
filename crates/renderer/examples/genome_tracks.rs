//! Genome browser tracks on a genomic x axis (#665): a 400 kb window of
//! chromosome 7 with a gene track over an RNA-seq coverage track.
//!
//! - `gallery-genome-tracks.png`: gene models (exons as range bars, introns
//!   as a line across each gene, strand arrows as triangle markers), packed
//!   into lanes, above the read depth as a filled line in a subplot that
//!   follows the same x axis. The axis lies inside one chromosome, so it
//!   ticks base-pair positions in it (`chr7:55.00 Mb`, `55.10 Mb`, ...).
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! gene and exon intervals, the strand, the read depth per 50 bp bin and
//! the lane of each gene (a greedy pass over the genes sorted by start).
//! The renderer places them. The data is synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example genome_tracks -- [out-dir]
use renderer::data_config::{
    BarGroups, CategoryBarDirection, DataLineStyleConfig, DataRenderType, DataScatterStyleConfig,
    LineFill, RangeBarSeries, ScatterShape, XySeries,
};
use renderer::genomic::{GenomicAxis, GenomicSegment};
use renderer::{
    CellRef, Chart, Color, ExportOptions, ExportSource, Renderer, SeriesConfig, Subplot,
};
use std::path::PathBuf;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// GRCh38 lengths of chromosomes 1 to 22 and X, in base pairs.
const CHROMOSOMES: [(&str, f64); 23] = [
    ("chr1", 248_956_422.0),
    ("chr2", 242_193_529.0),
    ("chr3", 198_295_559.0),
    ("chr4", 190_214_555.0),
    ("chr5", 181_538_259.0),
    ("chr6", 170_805_979.0),
    ("chr7", 159_345_973.0),
    ("chr8", 145_138_636.0),
    ("chr9", 138_394_717.0),
    ("chr10", 133_797_422.0),
    ("chr11", 135_086_622.0),
    ("chr12", 133_275_309.0),
    ("chr13", 114_364_328.0),
    ("chr14", 107_043_718.0),
    ("chr15", 101_991_189.0),
    ("chr16", 90_338_345.0),
    ("chr17", 83_257_441.0),
    ("chr18", 80_373_285.0),
    ("chr19", 58_617_616.0),
    ("chr20", 64_444_167.0),
    ("chr21", 46_709_983.0),
    ("chr22", 50_818_468.0),
    ("chrX", 156_040_895.0),
];

/// Chromosome 7, the window's chromosome, as an index into the table.
const CHR7: u32 = 6;
/// The window, in base pairs on chromosome 7.
const WINDOW: (f64, f64) = (55.0e6, 55.4e6);
/// The read depth's bin, in base pairs.
const BIN: f64 = 50.0;

/// A small deterministic generator (xorshift64*), so every run draws the
/// same genes and reads.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        bits as f64 / (1u64 << 53) as f64
    }
}

/// One gene: its span, strand, exons and expression.
struct Gene {
    start: f64,
    end: f64,
    forward: bool,
    exons: Vec<(f64, f64)>,
    expression: f64,
}

fn genes() -> Vec<Gene> {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut genes: Vec<Gene> = (0..11)
        .map(|_| {
            let length = 18.0e3 + 110.0e3 * rng.unit();
            let start = WINDOW.0 + 5.0e3 + (WINDOW.1 - WINDOW.0 - length - 10.0e3) * rng.unit();
            let end = start + length;
            let count = 3 + (rng.unit() * 9.0) as usize;
            // Exons spread along the gene, the first and last at its ends.
            let exons = (0..count)
                .map(|k| {
                    let width = 1.2e3 + 3.0e3 * rng.unit();
                    let at = start + (length - width) * k as f64 / (count - 1) as f64;
                    (at, at + width)
                })
                .collect();
            Gene {
                start,
                end,
                forward: rng.unit() < 0.5,
                exons,
                expression: 5.0 + 60.0 * rng.unit() * rng.unit(),
            }
        })
        .collect();
    genes.sort_by(|a, b| a.start.total_cmp(&b.start));
    genes
}

/// The lane of each gene (genes sorted by start): the first lane whose
/// last gene ends 4 kb before this one starts. Host layout, so a host can
/// pin transcripts to lanes of its own.
fn lanes(genes: &[Gene]) -> (Vec<f64>, usize) {
    let mut ends: Vec<f64> = Vec::new();
    let lanes = genes
        .iter()
        .map(|gene| {
            let lane = match ends.iter().position(|&end| end + 4.0e3 < gene.start) {
                Some(lane) => lane,
                None => {
                    ends.push(f64::NEG_INFINITY);
                    ends.len() - 1
                }
            };
            ends[lane] = gene.end;
            lane as f64
        })
        .collect();
    (lanes, ends.len())
}

/// The gene track's columns: exons, introns and strand arrows, each with
/// its chromosome column. Returns the lane count.
fn register_genes(r: &mut Renderer, genes: &[Gene]) -> Result<usize> {
    let (lane_of, lane_count) = lanes(genes);
    // Lane 0 on top: the y axis counts lanes downward from `lane_count - 1`.
    let y = |gene: usize| (lane_count - 1) as f64 - lane_of[gene];
    let (mut exon_y, mut exon_start, mut exon_end) = (Vec::new(), Vec::new(), Vec::new());
    let (mut intron_x, mut intron_y) = (Vec::new(), Vec::new());
    let mut arrows: [(Vec<f64>, Vec<f64>); 2] = Default::default();
    for (i, gene) in genes.iter().enumerate() {
        for &(from, to) in &gene.exons {
            exon_y.push(y(i));
            exon_start.push(from);
            exon_end.push(to);
        }
        // One stroke per gene; a NaN row ends it.
        intron_x.extend([gene.start, gene.end, f64::NAN]);
        intron_y.extend([y(i), y(i), f64::NAN]);
        // An arrow every 6 kb along the gene, between its exons.
        let arrows = &mut arrows[usize::from(!gene.forward)];
        let mut at = gene.start + 3.0e3;
        while at < gene.end - 3.0e3 {
            if !gene
                .exons
                .iter()
                .any(|&(a, b)| at > a - 1.0e3 && at < b + 1.0e3)
            {
                arrows.0.push(at);
                arrows.1.push(y(i));
            }
            at += 6.0e3;
        }
    }
    let chr = |n: usize| vec![CHR7; n];
    r.add_column("exon.lane", &exon_y)?;
    r.add_column("exon.start", &exon_start)?;
    r.add_column("exon.end", &exon_end)?;
    r.add_column("exon.chr", &chr(exon_y.len()))?;
    r.add_column("intron.x", &intron_x)?;
    r.add_column("intron.y", &intron_y)?;
    r.add_column("intron.chr", &chr(intron_x.len()))?;
    for (k, (x, y)) in arrows.iter().enumerate() {
        r.add_column(format!("arrow.x.{k}"), x)?;
        r.add_column(format!("arrow.y.{k}"), y)?;
        r.add_column(format!("arrow.chr.{k}"), &chr(x.len()))?;
    }
    Ok(lane_count)
}

/// The read depth per bin: each gene's expression over its exons, a little
/// over its introns, and noise. Returns the highest depth.
fn register_coverage(r: &mut Renderer, genes: &[Gene]) -> Result<f64> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let bins = ((WINDOW.1 - WINDOW.0) / BIN) as usize;
    let mut position = Vec::with_capacity(bins);
    let mut depth = Vec::with_capacity(bins);
    for k in 0..bins {
        let at = WINDOW.0 + (k as f64 + 0.5) * BIN;
        let mut d = 0.6 * rng.unit();
        for gene in genes {
            if at >= gene.start && at <= gene.end {
                let exonic = gene.exons.iter().any(|&(a, b)| at >= a && at <= b);
                let level = if exonic {
                    gene.expression
                } else {
                    0.04 * gene.expression
                };
                d += level * (0.75 + 0.5 * rng.unit());
            }
        }
        position.push(at);
        depth.push(d);
    }
    let top = depth.iter().copied().fold(0.0, f64::max);
    r.add_column("cov.pos", &position)?;
    r.add_column("cov.depth", &depth)?;
    r.add_column("cov.chr", &vec![CHR7; bins])?;
    Ok(top)
}

fn genome_axis() -> GenomicAxis {
    GenomicAxis::new(
        CHROMOSOMES
            .iter()
            .map(|&(name, length)| GenomicSegment::new(name, length))
            .collect::<Vec<_>>(),
    )
}

/// The series: exons, introns, forward and reverse arrows, coverage.
fn series() -> Vec<SeriesConfig> {
    let gene = Color::from_rgb8(28, 60, 120);
    let exons = SeriesConfig::new(
        "exons",
        "exon.lane",
        "exon.end",
        DataRenderType::RangeBars(
            RangeBarSeries::new(gene, "exon.start").with_slot_width(Some(1.0)),
        ),
    );
    let introns = SeriesConfig::new(
        "introns",
        "intron.x",
        "intron.y",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(gene)
                .with_line_width(1.5),
        )),
    );
    let arrows = [
        ("forward", ScatterShape::TriangleRightFilled),
        ("reverse", ScatterShape::TriangleLeftFilled),
    ]
    .into_iter()
    .enumerate()
    .map(|(k, (id, shape))| {
        SeriesConfig::new(
            id,
            format!("arrow.x.{k}"),
            format!("arrow.y.{k}"),
            DataRenderType::Xy(XySeries::scatter(
                DataScatterStyleConfig::new()
                    .with_point_color(gene)
                    .with_point_shape(shape)
                    .with_point_size(7.0),
            )),
        )
        .with_x_segment_column(Some(format!("arrow.chr.{k}").into()))
    });
    let coverage = SeriesConfig::new(
        "coverage",
        "cov.pos",
        "cov.depth",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(150, 60, 40))
                .with_line_width(1.0)
                .with_fill(Some(LineFill::ToBaseline(0.0)))
                .with_fill_color(Some(Color::from_rgba8(200, 110, 80, 150))),
        )),
    )
    .with_x_segment_column(Some("cov.chr".into()));
    let mut all = vec![
        exons.with_x_segment_column(Some("exon.chr".into())),
        introns.with_x_segment_column(Some("intron.chr".into())),
    ];
    all.extend(arrows);
    all.push(coverage);
    all
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    let genes = genes();
    let lane_count = register_genes(&mut r, &genes)?;
    let top = register_coverage(&mut r, &genes)?;

    let axis = genome_axis();
    let from = axis.locate(CHR7, WINDOW.0).ok_or("chr7 is drawn")?;
    let to = axis.locate(CHR7, WINDOW.1).ok_or("chr7 is drawn")?;

    // The gene track: lanes on a hidden y axis, exons as horizontal bars
    // 0.55 of a lane tall.
    let mut genes_chart =
        Chart::placed(0, 0, 1400, 330).with_title("RNA-seq over chr7:55.0-55.4 Mb");
    {
        let config = genes_chart.config_mut();
        config.bottom_x.genomic = Some(axis.clone());
        config.bottom_x.label_style.visible = false;
        config.legend.visible = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_y = false;
        config.left_y.label_style.visible = false;
        config.left_y.tick = renderer::config::TickVisibility::None;
        config.set_bar_groups(Some(
            BarGroups::new()
                .with_direction(CategoryBarDirection::Horizontal)
                .with_group_width(0.55)
                .with_bar_gap(0.0),
        ));
    }
    genes_chart.set_x_range(from, to);
    genes_chart.set_y_range(-0.7, lane_count as f64 - 0.3);

    // The coverage track below, following the gene track's x.
    let mut coverage = Chart::placed(0, 330, 1400, 300)
        .with_x_title("Position")
        .with_y_title("Read depth");
    {
        let config = coverage.config_mut();
        config.bottom_x.genomic = Some(axis);
        config.legend.visible = false;
    }
    coverage.set_x_range(from, to);
    coverage.set_y_range(0.0, (top * 1.1).ceil());
    let mut track = Subplot::new(coverage.config().clone(), &["coverage"]);
    track.link_x = Some(CellRef::Parent);
    genes_chart.config_mut().subplots.push(track);
    genes_chart.fit_layout();

    let path = out.join("gallery-genome-tracks.png");
    r.save_blocking(
        ExportSource::chart(&genes_chart, &series()),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        &path,
    )?;
    println!("{}", path.display());
    Ok(())
}

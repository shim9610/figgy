//! Comparative genomics and splicing views built from existing series
//! (#668, #670): ribbons (#649) on genomic axes (#645).
//!
//! - `gallery-synteny-circos.png`: two genomes on one circular genomic
//!   axis, each chromosome a sector of the outer ring, syntenic blocks as
//!   ribbons through the centre. An inverted block's target end runs
//!   backwards, so its ribbon twists.
//! - `gallery-linear-synteny.png`: three genomes stacked as the rows of one
//!   genomic axis (`GenomicAxis::rows`, #668), each row its chromosomes
//!   end to end with their names, the blocks between neighbouring rows as
//!   ribbons.
//! - `gallery-genome-dot-plot.png`: the same blocks as a whole-genome dot plot,
//!   genome A along x and genome B along y, both genomic axes. Each block
//!   is a run of anchor points; inverted blocks run down.
//! - `gallery-sashimi.png`: RNA-seq coverage of one gene in two conditions,
//!   splice junctions as arcs whose width follows the junction's read
//!   count, over the gene's exons.
//! - `gallery-sashimi-compressed.png`: the same plot with the introns
//!   compressed (`GenomicAxis::compress`, #670): the exons at full scale,
//!   each intron narrow.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! blocks and their anchors, the coverage per bin, the junctions and their
//! counts, each arc's baseline (the coverage at its donor and acceptor).
//! The renderer places and shapes them. The data is synthetic: genome A
//! and genome B are made up, not real assemblies.
//!
//! cargo run --locked --release -p figgy-renderer --example comparative_genomics -- [out-dir]
use renderer::data_config::{
    BarGroups, CategoryBarDirection, DataLineStyleConfig, DataRenderType, DataScatterStyleConfig,
    LineFill, PointSizeMap, RangeBarSeries, ScatterShape, XySeries,
};
use renderer::genomic::{
    GenomicAxis, GenomicCompression, GenomicInterval, GenomicRow, GenomicSegment,
};
use renderer::{
    ArcSide, CellRef, Chart, Color, ExportOptions, ExportSource, PolarInterpolation, PolarOptions,
    Renderer, RibbonEnd, RibbonLane, RibbonMode, RibbonOutline, RibbonSeries, SeriesConfig,
    Subplot,
};
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Megabases to base pairs: the tables below are in megabases, the axes
/// and columns in base pairs.
const MB: f64 = 1.0e6;
/// Genome A's chromosomes, in megabases.
const GENOME_A: [(&str, f64); 8] = [
    ("A1", 212.0),
    ("A2", 188.0),
    ("A3", 166.0),
    ("A4", 151.0),
    ("A5", 133.0),
    ("A6", 118.0),
    ("A7", 97.0),
    ("A8", 74.0),
];
/// Genome B's chromosomes, in megabases.
const GENOME_B: [(&str, f64); 6] = [
    ("B1", 254.0),
    ("B2", 231.0),
    ("B3", 198.0),
    ("B4", 172.0),
    ("B5", 144.0),
    ("B6", 120.0),
];
/// Genome C's chromosomes, in megabases.
const GENOME_C: [(&str, f64); 7] = [
    ("C1", 236.0),
    ("C2", 205.0),
    ("C3", 180.0),
    ("C4", 160.0),
    ("C5", 141.0),
    ("C6", 112.0),
    ("C7", 90.0),
];
/// A colour per chromosome of genome A, the ribbons' source.
const PALETTE: [(u8, u8, u8); 8] = [
    (31, 119, 180),
    (255, 127, 14),
    (44, 160, 44),
    (214, 39, 40),
    (148, 103, 189),
    (140, 86, 75),
    (227, 119, 194),
    (23, 190, 207),
];

/// A small deterministic generator (xorshift64*), so every run draws the
/// same genomes and reads.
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

fn rgb((r, g, b): (u8, u8, u8), alpha: u8) -> Color {
    Color::from_rgba8(r, g, b, alpha)
}

/// One syntenic block: an interval on a chromosome of genome A and one on
/// a chromosome of genome B, in megabases; `inverted` when B runs
/// backwards.
struct Block {
    a: u32,
    a_from: f64,
    a_to: f64,
    b: u32,
    b_from: f64,
    b_to: f64,
    inverted: bool,
}

/// Blocks tiling each chromosome of genome A, each landing on a chromosome
/// of genome B: most chromosomes keep one partner for long runs, as
/// related genomes do, with rearrangements and inversions between runs.
fn blocks() -> Vec<Block> {
    blocks_between(&GENOME_A, &GENOME_B, 0x9E37_79B9_7F4A_7C15)
}

/// Blocks from each chromosome of `from` to chromosomes of `to`, as
/// [`blocks`] draws them between genome A and genome B.
fn blocks_between(from: &[(&str, f64)], to: &[(&str, f64)], seed: u64) -> Vec<Block> {
    let mut rng = Rng(seed);
    let mut blocks = Vec::new();
    for (a, &(_, length)) in from.iter().enumerate() {
        let mut partner = (a * to.len() / from.len()) as u32;
        let mut at = 2.0;
        while at < length - 6.0 {
            if rng.unit() < 0.18 {
                partner = (rng.unit() * to.len() as f64) as u32;
            }
            let size = (3.0 + 14.0 * rng.unit()).min(length - at);
            let b_length = to[partner as usize].1;
            let b_size = size * (0.7 + 0.6 * rng.unit());
            let b_from = (at / length) * (b_length - b_size) + 6.0 * (rng.unit() - 0.5);
            let b_from = b_from.clamp(0.0, b_length - b_size);
            blocks.push(Block {
                a: a as u32,
                a_from: at,
                a_to: at + size,
                b: partner,
                b_from,
                b_to: b_from + b_size,
                inverted: rng.unit() < 0.22,
            });
            at += size + 0.5 + 4.0 * rng.unit();
        }
    }
    blocks
}

/// Both genomes on one axis: genome A's chromosomes, then genome B's.
fn both_genomes() -> GenomicAxis {
    let segments: Vec<GenomicSegment> = GENOME_A
        .iter()
        .chain(GENOME_B.iter())
        .map(|&(name, length)| GenomicSegment::new(name, length * MB))
        .collect();
    GenomicAxis::new(segments).with_gap_fraction(0.2)
}

fn one_genome(genome: &[(&str, f64)]) -> GenomicAxis {
    GenomicAxis::new(
        genome
            .iter()
            .map(|&(name, length)| GenomicSegment::new(name, length * MB))
            .collect::<Vec<_>>(),
    )
    .with_gap_fraction(0.04)
}

/// The circular synteny plot: a ring of chromosome sectors and the blocks as
/// ribbons from genome A's sector to genome B's, one series per chromosome
/// of genome A.
fn synteny_circos(r: &mut Renderer, blocks: &[Block], out: &Path) -> Result {
    // The ring: a thick line along each chromosome, following the circle
    // (`PolarInterpolation::Arc`), genome A dark and genome B light; a NaN
    // row ends each chromosome's stroke.
    let count = GENOME_A.len() + GENOME_B.len();
    let lengths: Vec<f64> = GENOME_A
        .iter()
        .chain(GENOME_B.iter())
        .map(|&(_, l)| l * MB)
        .collect();
    let mut series = Vec::new();
    for (genome, rows, color) in [
        ("A", 0..GENOME_A.len(), Color::from_rgb8(70, 80, 100)),
        ("B", GENOME_A.len()..count, Color::from_rgb8(150, 155, 165)),
    ] {
        let id = format!("ring.{genome}");
        let (mut x, mut y, mut seg) = (Vec::new(), Vec::new(), Vec::new());
        for k in rows {
            x.extend([0.0, lengths[k], f64::NAN]);
            y.extend([97.0, 97.0, f64::NAN]);
            seg.extend([k as u32; 3]);
        }
        r.add_column(format!("{id}.x"), &x)?;
        r.add_column(format!("{id}.y"), &y)?;
        r.add_column(format!("{id}.seg"), &seg)?;
        series.push(
            SeriesConfig::new(
                format!("genome {genome}"),
                format!("{id}.x"),
                format!("{id}.y"),
                DataRenderType::Xy(XySeries::line(
                    DataLineStyleConfig::new()
                        .with_line_color(color)
                        .with_line_width(14.0),
                )),
            )
            .with_x_segment_column(Some(format!("{id}.seg").into())),
        );
    }
    // The blocks, one series per chromosome of genome A. Genome B's
    // segments follow genome A's on the axis.
    let offset = GENOME_A.len() as u32;
    for (a, &(name, _)) in GENOME_A.iter().enumerate() {
        let mine: Vec<&Block> = blocks.iter().filter(|b| b.a == a as u32).collect();
        let column =
            |f: &dyn Fn(&Block) -> f64| mine.iter().map(|b| f(b) * MB).collect::<Vec<f64>>();
        let id = format!("syn.{name}");
        r.add_column(format!("{id}.a0"), &column(&|b| b.a_from))?;
        r.add_column(format!("{id}.a1"), &column(&|b| b.a_to))?;
        r.add_column(format!("{id}.aseg"), &vec![a as u32; mine.len()])?;
        // An inverted block's target end runs from its far edge back.
        r.add_column(
            format!("{id}.b0"),
            &column(&|b| if b.inverted { b.b_to } else { b.b_from }),
        )?;
        r.add_column(
            format!("{id}.b1"),
            &column(&|b| if b.inverted { b.b_from } else { b.b_to }),
        )?;
        r.add_column(
            format!("{id}.bseg"),
            &mine.iter().map(|b| offset + b.b).collect::<Vec<u32>>(),
        )?;
        let end = |from: &str, to: &str, seg: &str| {
            RibbonEnd::new(
                format!("{id}.{from}"),
                Some(format!("{id}.{to}").into()),
                RibbonLane::Fixed(91.0),
            )
            .with_segment(Some(format!("{id}.{seg}").into()))
        };
        series.push(SeriesConfig::of_kind(
            name,
            "",
            "",
            DataRenderType::Ribbon(
                RibbonSeries::new(
                    end("a0", "a1", "aseg"),
                    end("b0", "b1", "bseg"),
                    RibbonMode::Band,
                    rgb(PALETTE[a], 150),
                )
                .with_outline(Some(RibbonOutline::new(rgb(PALETTE[a], 230), 0.5))),
            ),
        ));
    }

    let axis = both_genomes();
    let (from, to) = axis.full_range();
    let mut chart =
        Chart::placed(0, 0, 900, 900).with_title("Synteny between genome A and genome B");
    {
        let config = chart.config_mut();
        let mut polar = PolarOptions::default();
        polar.interpolation = PolarInterpolation::Arc { pieces: 64 };
        config.set_polar(Some(polar));
        config.bottom_x.genomic = Some(axis);
        config.legend.visible = false;
        config.grid.show_major_x = false;
        config.grid.show_minor_x = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_y = false;
        config.left_y.label_style.visible = false;
        config.left_y.tick = renderer::config::TickVisibility::None;
        config.left_y.line_visible = false;
    }
    chart.set_x_range(from, to);
    chart.set_y_range(0.0, 100.0);
    chart.fit_layout();
    save(r, &chart, &series, &out.join("gallery-synteny-circos.png"))
}

/// Three genomes stacked as the rows of one genomic axis (#668): genome A
/// on top, then B, then C, each row its own chromosomes; the blocks of A
/// on B and of B on C as ribbons between neighbouring rows, coloured by
/// the upper chromosome. The chromosomes are horizontal range bars, one
/// row per chromosome at its genome's row.
fn linear_synteny(r: &mut Renderer, out: &Path) -> Result {
    let genomes: [&[(&str, f64)]; 3] = [&GENOME_A, &GENOME_B, &GENOME_C];
    // The table: A's chromosomes, then B's, then C's.
    let segments: Vec<GenomicSegment> = genomes
        .iter()
        .flat_map(|genome| genome.iter())
        .map(|&(name, length)| GenomicSegment::new(name, length * MB))
        .collect();
    let mut first = [0u32; 3];
    for g in 1..3 {
        first[g] = first[g - 1] + genomes[g - 1].len() as u32;
    }
    // Row 0 is drawn at y = 0, the bottom: C, then B, then A on top.
    let row_of = |g: usize| (2 - g) as f64;
    let rows: Vec<GenomicRow> = [2usize, 1, 0]
        .iter()
        .map(|&g| {
            let indices: Vec<u32> = (0..genomes[g].len() as u32).map(|k| first[g] + k).collect();
            GenomicRow::new(["Genome A", "Genome B", "Genome C"][g], indices)
        })
        .collect();
    let axis = GenomicAxis::new(segments)
        .with_gap_fraction(0.25)
        .with_rows(Some(rows.into()));

    // The chromosomes: one bar each, from 0 to its length on its segment.
    let (mut lane, mut start, mut end, mut seg) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (g, genome) in genomes.iter().enumerate() {
        for (k, &(_, length)) in genome.iter().enumerate() {
            lane.push(row_of(g));
            start.push(0.0);
            end.push(length * MB);
            seg.push(first[g] + k as u32);
        }
    }
    r.add_column("chrom.lane", &lane)?;
    r.add_column("chrom.start", &start)?;
    r.add_column("chrom.end", &end)?;
    r.add_column("chrom.seg", &seg)?;
    let mut series = vec![
        SeriesConfig::new(
            "chromosomes",
            "chrom.lane",
            "chrom.end",
            DataRenderType::RangeBars(
                RangeBarSeries::new(Color::from_rgb8(70, 80, 100), "chrom.start")
                    .with_slot_width(Some(1.0)),
            ),
        )
        .with_x_segment_column(Some("chrom.seg".into())),
    ];
    // The blocks between each pair of neighbouring rows: from just under
    // the upper row's chromosome names to just over the lower row's bars.
    for (pair, (upper, lower, seed)) in [
        (0usize, 1usize, 0x9E37_79B9_7F4A_7C15u64),
        (1, 2, 0x5851_F42D_4C95_7F2D),
    ]
    .into_iter()
    .enumerate()
    {
        let blocks = blocks_between(genomes[upper], genomes[lower], seed);
        for (c, &(name, _)) in genomes[upper].iter().enumerate() {
            let mine: Vec<&Block> = blocks.iter().filter(|b| b.a == c as u32).collect();
            if mine.is_empty() {
                continue;
            }
            let column =
                |f: &dyn Fn(&Block) -> f64| mine.iter().map(|b| f(b) * MB).collect::<Vec<f64>>();
            let id = format!("lin{pair}.{name}");
            r.add_column(format!("{id}.a0"), &column(&|b| b.a_from))?;
            r.add_column(format!("{id}.a1"), &column(&|b| b.a_to))?;
            r.add_column(
                format!("{id}.aseg"),
                &vec![first[upper] + c as u32; mine.len()],
            )?;
            r.add_column(
                format!("{id}.b0"),
                &column(&|b| if b.inverted { b.b_to } else { b.b_from }),
            )?;
            r.add_column(
                format!("{id}.b1"),
                &column(&|b| if b.inverted { b.b_from } else { b.b_to }),
            )?;
            r.add_column(
                format!("{id}.bseg"),
                &mine
                    .iter()
                    .map(|b| first[lower] + b.b)
                    .collect::<Vec<u32>>(),
            )?;
            let end = |from: &str, to: &str, seg: &str, lane: f64| {
                RibbonEnd::new(
                    format!("{id}.{from}"),
                    Some(format!("{id}.{to}").into()),
                    RibbonLane::Fixed(lane),
                )
                .with_segment(Some(format!("{id}.{seg}").into()))
            };
            series.push(SeriesConfig::of_kind(
                id.clone(),
                "",
                "",
                DataRenderType::Ribbon(RibbonSeries::new(
                    end("a0", "a1", "aseg", row_of(upper) - 0.3),
                    end("b0", "b1", "bseg", row_of(lower) + 0.08),
                    RibbonMode::Band,
                    rgb(PALETTE[c % PALETTE.len()], 140),
                )),
            ));
        }
    }

    let (from, to) = axis.full_range();
    let mut chart =
        Chart::placed(0, 0, 1200, 640).with_title("Synteny between three genomes, stacked as rows");
    {
        let config = chart.config_mut();
        config.bottom_x.genomic = Some(axis);
        config.legend.visible = false;
        config.grid.show_major_x = false;
        config.grid.show_minor_x = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_y = false;
        config.left_y.line_visible = false;
        config.left_y.tick = renderer::config::TickVisibility::None;
        config.right_y.tick = renderer::config::TickVisibility::None;
        config.top_x.tick = renderer::config::TickVisibility::None;
        config.top_x.line_visible = false;
        config.right_y.line_visible = false;
        config.set_bar_groups(Some(
            BarGroups::new()
                .with_direction(CategoryBarDirection::Horizontal)
                .with_group_width(0.08)
                .with_bar_gap(0.0),
        ));
    }
    chart.set_x_range(from, to);
    chart.set_y_range(-0.45, 2.25);
    chart.fit_layout();
    save(r, &chart, &series, &out.join("gallery-linear-synteny.png"))
}

/// The dot plot: each block's anchors (one every 0.5 Mb along genome A),
/// genome A along x and genome B along y.
fn dot_plot(r: &mut Renderer, blocks: &[Block], out: &Path) -> Result {
    let (mut x, mut y, mut xs, mut ys) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for b in blocks {
        let steps = ((b.a_to - b.a_from) / 0.5).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            x.push((b.a_from + t * (b.a_to - b.a_from)) * MB);
            let t = if b.inverted { 1.0 - t } else { t };
            y.push((b.b_from + t * (b.b_to - b.b_from)) * MB);
            xs.push(b.a);
            ys.push(b.b);
        }
    }
    r.add_column("dot.x", &x)?;
    r.add_column("dot.y", &y)?;
    r.add_column("dot.xs", &xs)?;
    r.add_column("dot.ys", &ys)?;
    let dots = SeriesConfig::new(
        "anchors",
        "dot.x",
        "dot.y",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(Color::from_rgb8(28, 60, 120))
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(2.5),
        )),
    )
    .with_x_segment_column(Some("dot.xs".into()))
    .with_y_segment_column(Some("dot.ys".into()));

    let (a, b) = (one_genome(&GENOME_A), one_genome(&GENOME_B));
    let (x_range, y_range) = (a.full_range(), b.full_range());
    let mut chart = Chart::placed(0, 0, 900, 820)
        .with_title("Genome A against genome B")
        .with_x_title("Genome A")
        .with_y_title("Genome B");
    {
        let config = chart.config_mut();
        config.bottom_x.genomic = Some(a);
        config.left_y.genomic = Some(b);
        config.legend.visible = false;
    }
    chart.set_x_range(x_range.0, x_range.1);
    chart.set_y_range(y_range.0, y_range.1);
    chart.fit_layout();
    save(r, &chart, &[dots], &out.join("gallery-genome-dot-plot.png"))
}

/// The sashimi gene: exons on chromosome A3, in base pairs.
const EXONS: [(f64, f64); 7] = [
    (41_000_000.0, 41_001_600.0),
    (41_006_200.0, 41_007_100.0),
    (41_011_800.0, 41_012_600.0),
    (41_017_000.0, 41_018_100.0),
    (41_023_000.0, 41_023_600.0),
    (41_027_900.0, 41_029_000.0),
    (41_033_500.0, 41_036_000.0),
];
/// The margin drawn on each side of the gene, in base pairs.
const FLANK: f64 = 800.0;
/// A3, the gene's chromosome, as a segment of genome A's axis.
const GENE_CHR: u32 = 2;
/// The coverage bin, in base pairs.
const BIN: f64 = 10.0;

/// The junctions (donor exon, acceptor exon) and each condition's read
/// count: the knockdown skips exon 3 and exon 5 more often.
const JUNCTIONS: [(usize, usize, [f64; 2]); 8] = [
    (0, 1, [182.0, 175.0]),
    (1, 2, [160.0, 58.0]),
    (1, 3, [12.0, 96.0]),
    (2, 3, [151.0, 52.0]),
    (3, 4, [140.0, 61.0]),
    (3, 5, [9.0, 70.0]),
    (4, 5, [131.0, 58.0]),
    (5, 6, [166.0, 120.0]),
];

/// One condition's coverage over the gene and its junction arcs. Returns
/// the highest depth.
fn register_condition(r: &mut Renderer, k: usize, rng: &mut Rng) -> Result<f64> {
    let (from, to) = (EXONS[0].0 - FLANK, EXONS[6].1 + FLANK);
    let bins = ((to - from) / BIN) as usize;
    // Exon depth: the reads that enter and leave it, mean of both sides.
    let depth_of = |exon: usize| {
        let (mut sum, mut n) = (0.0, 0.0);
        for &(d, a, counts) in &JUNCTIONS {
            if d == exon || a == exon {
                sum += counts[k];
                n += 1.0;
            }
        }
        if n > 0.0 { sum / n } else { 0.0 }
    };
    let (mut position, mut depth) = (Vec::with_capacity(bins), Vec::with_capacity(bins));
    for b in 0..bins {
        let at = from + (b as f64 + 0.5) * BIN;
        let level = EXONS
            .iter()
            .position(|&(a, z)| at >= a && at <= z)
            .map_or(1.5, depth_of);
        position.push(at);
        depth.push(level * (0.88 + 0.24 * rng.unit()));
    }
    let top = depth.iter().copied().fold(0.0, f64::max);
    r.add_column(format!("cov{k}.pos"), &position)?;
    r.add_column(format!("cov{k}.depth"), &depth)?;
    r.add_column(format!("cov{k}.chr"), &vec![GENE_CHR; bins])?;
    // Each arc from the donor exon's end to the acceptor's start, rising
    // from the coverage there.
    let (mut donor, mut acceptor, mut count, mut base) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for &(d, a, counts) in &JUNCTIONS {
        donor.push(EXONS[d].1);
        acceptor.push(EXONS[a].0);
        count.push(counts[k]);
        base.push(depth_of(d).min(depth_of(a)) * 1.02);
    }
    r.add_column(format!("jx{k}.donor"), &donor)?;
    r.add_column(format!("jx{k}.acceptor"), &acceptor)?;
    r.add_column(format!("jx{k}.count"), &count)?;
    r.add_column(format!("jx{k}.base"), &base)?;
    r.add_column(format!("jx{k}.chr"), &vec![GENE_CHR; JUNCTIONS.len()])?;
    Ok(top)
}

fn condition_series(k: usize, color: (u8, u8, u8)) -> [SeriesConfig; 2] {
    let coverage = SeriesConfig::new(
        format!("coverage {k}"),
        format!("cov{k}.pos"),
        format!("cov{k}.depth"),
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(rgb(color, 255))
                .with_line_width(1.0)
                .with_fill(Some(LineFill::ToBaseline(0.0)))
                .with_fill_color(Some(rgb(color, 140))),
        )),
    )
    .with_x_segment_column(Some(format!("cov{k}.chr").into()));
    let end = |column: &str| {
        RibbonEnd::new(
            format!("jx{k}.{column}"),
            None,
            RibbonLane::Column(format!("jx{k}.base").into()),
        )
        .with_segment(Some(format!("jx{k}.chr").into()))
    };
    let arcs = SeriesConfig::of_kind(
        format!("junctions {k}"),
        "",
        "",
        DataRenderType::Ribbon(
            RibbonSeries::new(
                end("donor"),
                end("acceptor"),
                RibbonMode::Stroke,
                rgb(color, 230),
            )
            .with_arc_side(ArcSide::Positive)
            .with_curvature(Some(0.4))
            .with_weight(Some(format!("jx{k}.count").into()))
            .with_size_map(Some(PointSizeMap::new(
                format!("jx{k}.count"),
                0.0,
                200.0,
                0.5,
                7.0,
            ))),
        ),
    );
    [coverage, arcs]
}

/// The sashimi plot: a coverage panel per condition with its junction
/// arcs, over the gene's exons.
/// Register both conditions and the gene model once; returns the y axis'
/// top both sashimi views share.
fn register_sashimi(r: &mut Renderer) -> Result<f64> {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let tops = [
        register_condition(r, 0, &mut rng)?,
        register_condition(r, 1, &mut rng)?,
    ];
    r.add_column("gene.lane", &vec![0.0; EXONS.len()])?;
    r.add_column("gene.start", &EXONS.map(|e| e.0).to_vec())?;
    r.add_column("gene.end", &EXONS.map(|e| e.1).to_vec())?;
    r.add_column("gene.chr", &vec![GENE_CHR; EXONS.len()])?;
    r.add_column("intron.x", &[EXONS[0].0, EXONS[6].1].to_vec())?;
    r.add_column("intron.y", &[0.0f64, 0.0].to_vec())?;
    r.add_column("intron.chr", &[GENE_CHR, GENE_CHR].to_vec())?;
    Ok(tops[0].max(tops[1]) * 2.0)
}

/// The sashimi plot of the gene on A3; with `compress`, its introns
/// squeezed (#670): every exon keeps its base pairs at full scale and
/// every intron (and each flank) is drawn 3% of the exons' length wide.
/// The same columns draw both: compression is the axis' display.
fn sashimi(r: &mut Renderer, top: f64, compress: bool, out: &Path) -> Result {
    let colors = [(178, 34, 34), (30, 100, 170)];
    let mut axis = one_genome(&GENOME_A);
    if compress {
        let keep: Vec<GenomicInterval> = EXONS
            .iter()
            .map(|&(start, end)| GenomicInterval::new(GENE_CHR, start, end))
            .collect();
        axis = axis.with_compress(Some(
            GenomicCompression::new(keep).with_squeezed_fraction(0.03),
        ));
    }
    let from = axis
        .locate(GENE_CHR, EXONS[0].0 - FLANK)
        .ok_or("A3 is drawn")?;
    let to = axis
        .locate(GENE_CHR, EXONS[6].1 + FLANK)
        .ok_or("A3 is drawn")?;
    let panel = |y: u32, height: u32, title: &str| {
        let mut chart = Chart::placed(0, y, 1200, height).with_y_title(title);
        {
            let config = chart.config_mut();
            config.bottom_x.genomic = Some(axis.clone());
            config.bottom_x.label_style.visible = false;
            config.legend.visible = false;
            config.grid.show_major_x = false;
            config.grid.show_minor_x = false;
        }
        chart.set_x_range(from, to);
        chart.set_y_range(0.0, top);
        chart
    };
    let title = if compress {
        "Sashimi plot of a gene on A3, introns compressed"
    } else {
        "Sashimi plot of a gene on A3"
    };
    let mut chart = panel(0, 300, "Control").with_title(title);
    let mut series = Vec::new();
    series.extend(condition_series(0, colors[0]));
    let knockdown = panel(300, 300, "Knockdown");
    let mut track = Subplot::new(knockdown.config().clone(), &["coverage 1", "junctions 1"]);
    track.link_x = Some(CellRef::Parent);
    chart.config_mut().subplots.push(track);
    series.extend(condition_series(1, colors[1]));

    // The gene model: exons as bars, the introns as one line.
    let mut gene = panel(600, 130, "");
    {
        let config = gene.config_mut();
        config.bottom_x.label_style.visible = true;
        config.left_y.label_style.visible = false;
        config.left_y.tick = renderer::config::TickVisibility::None;
        config.grid.show_major_y = false;
        config.grid.show_minor_y = false;
        config.set_bar_groups(Some(
            BarGroups::new()
                .with_direction(CategoryBarDirection::Horizontal)
                .with_group_width(0.6)
                .with_bar_gap(0.0),
        ));
    }
    gene.set_y_range(-1.0, 1.0);
    let ink = Color::from_rgb8(40, 40, 40);
    series.push(
        SeriesConfig::new(
            "exons",
            "gene.lane",
            "gene.end",
            DataRenderType::RangeBars(
                RangeBarSeries::new(ink, "gene.start").with_slot_width(Some(1.0)),
            ),
        )
        .with_x_segment_column(Some("gene.chr".into())),
    );
    series.push(
        SeriesConfig::new(
            "introns",
            "intron.x",
            "intron.y",
            DataRenderType::Xy(XySeries::line(
                DataLineStyleConfig::new()
                    .with_line_color(ink)
                    .with_line_width(1.5),
            )),
        )
        .with_x_segment_column(Some("intron.chr".into())),
    );
    let mut track = Subplot::new(gene.config().clone(), &["exons", "introns"]);
    track.link_x = Some(CellRef::Parent);
    chart.config_mut().subplots.push(track);
    chart.fit_layout();
    let name = if compress {
        "gallery-sashimi-compressed.png"
    } else {
        "gallery-sashimi.png"
    };
    save(r, &chart, &series, &out.join(name))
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

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    let blocks = blocks();
    synteny_circos(&mut r, &blocks, &out)?;
    linear_synteny(&mut r, &out)?;
    dot_plot(&mut r, &blocks, &out)?;
    let top = register_sashimi(&mut r)?;
    sashimi(&mut r, top, false, &out)?;
    sashimi(&mut r, top, true, &out)?;
    Ok(())
}

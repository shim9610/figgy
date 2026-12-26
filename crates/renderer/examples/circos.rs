//! A Circos plot (#666): the human genome wound round a circle, with
//! concentric data rings and links between chromosomes in the middle.
//!
//! - `gallery-circos.png`, from the outside in: the chromosome ideogram,
//!   a copy-number ring (log2 ratio per 1 Mb bin as points coloured by
//!   value), a coverage ring (a filled line) and structural-variant links
//!   (ribbons between the two breakpoints' intervals; translocations red,
//!   others grey).
//!
//! Each ring is a polar subplot that shares the genome axis through
//! `link_x` and whose frame the host places so that its plot is an annulus
//! around the same centre (`inner_radius_fraction`). The host computes
//! every value read as data (CLAUDE.md rule 1): the bins, the ratios, the
//! coverage and the link intervals. The data is synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example circos -- [out-dir]
use renderer::data_config::{
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, LineFill, PointColorMap,
    ScatterShape, XySeries,
};
use renderer::genomic::{GenomicAxis, GenomicSegment};
use renderer::{
    CellRef, Chart, Color, Config, ExportOptions, ExportSource, PolarOptions, Renderer, RibbonEnd,
    RibbonLane, RibbonMode, RibbonSeries, SeriesConfig, Subplot,
};
use std::path::PathBuf;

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

/// The copy-number bin, in base pairs.
const BIN: f64 = 1.0e6;
/// The document's side and the circle's centre.
const SIDE: u32 = 1000;
const CENTRE: f32 = 500.0;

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

fn genome_axis() -> GenomicAxis {
    GenomicAxis::new(
        CHROMOSOMES
            .iter()
            .map(|&(name, length)| GenomicSegment::new(name, length))
            .collect::<Vec<_>>(),
    )
    .with_gap_fraction(0.12)
}

/// The ideogram: one band per chromosome from radius 0 to 1 of its ring,
/// alternating two colours (two series, rows split by a NaN).
fn register_ideogram(r: &mut Renderer) -> Result {
    for parity in 0..2 {
        let (mut x, mut y, mut chr) = (Vec::new(), Vec::new(), Vec::new());
        for (k, &(_, length)) in CHROMOSOMES.iter().enumerate() {
            if k % 2 != parity {
                continue;
            }
            // A sample every 2 Mb, so the band's edges follow the rings.
            let samples = (length / 2.0e6).ceil() as usize;
            for s in 0..=samples {
                x.push((s as f64 * 2.0e6).min(length));
                y.push(1.0);
                chr.push(k as u32);
            }
            x.push(f64::NAN);
            y.push(f64::NAN);
            chr.push(k as u32);
        }
        r.add_column(format!("ideo.x.{parity}"), &x)?;
        r.add_column(format!("ideo.y.{parity}"), &y)?;
        r.add_column(format!("ideo.chr.{parity}"), &chr)?;
    }
    Ok(())
}

/// Copy number: a log2 ratio per bin, with a few gained and lost arms;
/// coverage: a smooth depth per bin. One row per bin, NaN between
/// chromosomes so the coverage line breaks there.
fn register_bins(r: &mut Renderer) -> Result<usize> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut pos, mut chr, mut ratio, mut depth) = (vec![], vec![], vec![], vec![]);
    for (k, &(_, length)) in CHROMOSOMES.iter().enumerate() {
        let shift = match k {
            2 | 7 => 0.6,
            12 | 16 => -0.7,
            _ => 0.0,
        };
        let bins = (length / BIN) as usize;
        for b in 0..bins {
            let at = (b as f64 + 0.5) * BIN;
            let arm = if b > bins / 2 { shift } else { 0.0 };
            pos.push(at);
            chr.push(k as u32);
            ratio.push(arm + 0.25 * (rng.unit() + rng.unit() - 1.0));
            depth.push(30.0 + 8.0 * (at / 9.0e6 + k as f64).sin() + 5.0 * rng.unit() + 12.0 * arm);
        }
        pos.push(f64::NAN);
        chr.push(k as u32);
        ratio.push(f64::NAN);
        depth.push(f64::NAN);
    }
    let rows = pos.len();
    r.add_column("bin.pos", &pos)?;
    r.add_column("bin.chr", &chr)?;
    r.add_column("bin.ratio", &ratio)?;
    r.add_column("bin.depth", &depth)?;
    Ok(rows)
}

/// Structural variants: two breakpoint intervals each. Returns the
/// translocation count (written first).
fn register_links(r: &mut Renderer) -> Result {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut cols: [Vec<f64>; 4] = Default::default();
    let mut chrs: [Vec<u32>; 2] = Default::default();
    let mut kind = Vec::new();
    for n in 0..60 {
        let a = (rng.unit() * 23.0) as usize;
        let b = if n < 18 {
            (a + 1 + (rng.unit() * 21.0) as usize) % 23
        } else {
            a
        };
        for (end, chr) in [(0, a), (2, b)] {
            let length = CHROMOSOMES[chr].1;
            let width = 2.0e6 + 4.0e6 * rng.unit();
            let start = (length - width) * rng.unit();
            cols[end].push(start);
            cols[end + 1].push(start + width);
            chrs[end / 2].push(chr as u32);
        }
        kind.push(if n < 18 { 1.0 } else { 0.0 });
    }
    for (k, name) in ["sv.a0", "sv.a1", "sv.b0", "sv.b1"].iter().enumerate() {
        r.add_column(*name, &cols[k])?;
    }
    r.add_column("sv.achr", &chrs[0])?;
    r.add_column("sv.bchr", &chrs[1])?;
    r.add_column("sv.kind", &kind)?;
    Ok(())
}

/// A ring chart: polar, the genome round the angle, no decorations, its
/// radial axis `min..max`.
fn ring_config(axis: &GenomicAxis, min: f64, max: f64) -> Config {
    let mut chart = Chart::placed(0, 0, SIDE, SIDE);
    let config = chart.config_mut();
    config.set_polar(Some(
        PolarOptions::default()
            .with_zero_angle_degrees(90.0)
            .with_clockwise(true)
            // Samples joined along the rings, so a band's edges are arcs.
            .with_interpolation(renderer::PolarInterpolation::Arc { pieces: 64 }),
    ));
    config.bottom_x.genomic = Some(axis.clone());
    let (lo, hi) = axis.full_range();
    config.bottom_x.min = lo;
    config.bottom_x.max = hi;
    config.left_y.min = min;
    config.left_y.max = max;
    config.legend.visible = false;
    config.chart_title.visible = false;
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = renderer::config::TickVisibility::None;
        axis.title_option.visible = false;
        axis.major_tick_length = 0.0;
        axis.out_margin = 0.0;
    }
    config.right_y.out_margin = 0.0;
    config.top_x.out_margin = 0.0;
    config.grid.show_major_x = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.grid.show_major_y = false;
    config.clone()
}

/// Place `config`'s frame so that its plot is the annulus `inner..outer`
/// (logical pixels) round the document's centre: the host's ring layout.
fn place_ring(config: &mut Config, outer: f32, inner: f32) {
    let mut side = 2.0 * outer;
    for _ in 0..3 {
        let at = (CENTRE - side / 2.0).round() as u32;
        config.chart_area.0 = renderer::layout::Rect {
            x: at,
            y: at,
            width: side.round() as u32,
            height: side.round() as u32,
        };
        let radius = config.polar_geometry().map_or(outer, |g| g.radius);
        side += 2.0 * (outer - radius);
    }
    let polar = config.polar().cloned().unwrap_or_default();
    config.set_polar(Some(
        polar.with_inner_radius_fraction((inner / outer).min(0.9)),
    ));
}

fn series() -> Vec<SeriesConfig> {
    let ideogram = [
        Color::from_rgb8(70, 90, 130),
        Color::from_rgb8(150, 165, 190),
    ]
    .into_iter()
    .enumerate()
    .map(|(parity, color)| {
        SeriesConfig::new(
            format!("ideogram.{parity}"),
            format!("ideo.x.{parity}"),
            format!("ideo.y.{parity}"),
            DataRenderType::Xy(XySeries::line(
                DataLineStyleConfig::new()
                    .with_line_color(color)
                    .with_line_width(0.0)
                    .with_fill(Some(LineFill::ToBaseline(0.0)))
                    .with_fill_color(Some(color)),
            )),
        )
        .with_x_segment_column(Some(format!("ideo.chr.{parity}").into()))
    });
    let copy_number = SeriesConfig::new(
        "copy_number",
        "bin.pos",
        "bin.ratio",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(3.0)
                .with_point_color_map(Some(PointColorMap::new("bin.ratio"))),
        )),
    )
    .with_x_segment_column(Some("bin.chr".into()));
    let coverage = SeriesConfig::new(
        "coverage",
        "bin.pos",
        "bin.depth",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(40, 120, 90))
                .with_line_width(1.0)
                .with_fill(Some(LineFill::ToBaseline(0.0)))
                .with_fill_color(Some(Color::from_rgba8(80, 170, 130, 150))),
        )),
    )
    .with_x_segment_column(Some("bin.chr".into()));
    let end = |start: &str, end: &str, chr: &str| {
        RibbonEnd::new(start, Some(end.into()), RibbonLane::Fixed(1.0))
            .with_segment(Some(chr.into()))
    };
    let links = SeriesConfig::new(
        "links",
        "sv.a0",
        "sv.b0",
        DataRenderType::Ribbon(
            RibbonSeries::new(
                end("sv.a0", "sv.a1", "sv.achr"),
                end("sv.b0", "sv.b1", "sv.bchr"),
                RibbonMode::Band,
                Color::from_rgba8(120, 120, 120, 110),
            )
            .with_color_map(Some(PointColorMap::new("sv.kind"))),
        ),
    );
    let mut all: Vec<SeriesConfig> = ideogram.collect();
    all.extend([copy_number, coverage, links]);
    all
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    register_ideogram(&mut r)?;
    register_bins(&mut r)?;
    register_links(&mut r)?;
    let axis = genome_axis();

    // The ideogram: the parent, its chromosome names outside the ring.
    let mut parent = ring_config(&axis, 0.0, 1.0);
    parent.bottom_x.label_style.visible = true;
    parent.chart_area.0 = renderer::layout::Rect {
        x: 0,
        y: 0,
        width: SIDE,
        height: SIDE,
    };
    place_ring(&mut parent, 440.0, 410.0);
    // The rings inside it, each following the parent's genome axis.
    let rings: [(&[&str], f64, f64, f32, f32); 3] = [
        (&["copy_number"], -1.2, 1.2, 400.0, 330.0),
        (&["coverage"], 0.0, 60.0, 322.0, 262.0),
        (&["links"], 0.0, 1.0, 255.0, 0.0),
    ];
    for (series, min, max, outer, inner) in rings {
        let mut config = ring_config(&axis, min, max);
        // The colour maps' ranges: copy number blue (loss) to red (gain),
        // links grey (intrachromosomal) or red (translocation).
        let (stops, range) = match series[0] {
            "copy_number" => (
                vec![
                    Color::from_rgb8(33, 102, 172),
                    Color::from_rgb8(200, 200, 200),
                    Color::from_rgb8(178, 24, 43),
                ],
                (-0.8, 0.8),
            ),
            "links" => (
                vec![
                    Color::from_rgba8(130, 130, 130, 90),
                    Color::from_rgba8(200, 40, 40, 170),
                ],
                (0.0, 1.0),
            ),
            _ => (Vec::new(), (0.0, 1.0)),
        };
        if !stops.is_empty() {
            let mut bar = renderer::default::default_colorbar_options();
            bar.visible = false;
            bar.colormap = renderer::ColorMap::Custom { stops };
            bar.axis.min = range.0;
            bar.axis.max = range.1;
            config.colorbar = Some(bar);
        }
        place_ring(&mut config, outer, inner);
        let mut ring = Subplot::new(config, series);
        ring.link_x = Some(CellRef::Parent);
        parent.subplots.push(ring);
    }
    let chart = Chart::new(parent);
    let path = out.join("gallery-circos.png");
    r.save_blocking(
        ExportSource::chart(&chart, &series()),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        &path,
    )?;
    println!("{}", path.display());
    Ok(())
}

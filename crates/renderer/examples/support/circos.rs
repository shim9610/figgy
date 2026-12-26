//! The Circos plot of the `circos` example (#666), shared with
//! `tests/circos_render.rs`: the human genome wound round a circle, with
//! concentric data rings and links between chromosomes in the middle.
//!
//! From the outside in: the chromosome ideogram (cytobands as polar range
//! bars, coloured by stain), a copy-number ring (log2 ratio per 1 Mb bin as
//! points coloured by value), a heatmap ring (a 5 Mb bin's class as a polar
//! range bar), a coverage ring (a filled line) and structural-variant links
//! (ribbons between the two breakpoints' intervals; translocations red,
//! others grey).
//!
//! The ideogram is the parent chart; every other ring is a polar subplot
//! docked inside it (`DockSide::Inner`), which shares the genome axis
//! through `link_x` and whose annulus the dock derives from the parent's
//! ring. The host computes every value read as data (CLAUDE.md rule 1):
//! the bands, the bins, the ratios, the classes, the coverage and the link
//! intervals. The data is synthetic.
#![allow(dead_code)]
use renderer::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarMode, DataLineStyleConfig, DataRenderType,
    DataScatterStyleConfig, LineFill, PointColorMap, RangeColor, RangeStateStyle, ScatterShape,
    XySeries,
};
use renderer::genomic::{GenomicAxis, GenomicSegment};
use renderer::{
    CellRef, Chart, Color, Config, DockSide, PolarOptions, RangeBarSeries, Renderer, RibbonEnd,
    RibbonLane, RibbonMode, RibbonSeries, SeriesConfig, Subplot, TrackDock,
};

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// GRCh38 lengths of chromosomes 1 to 22 and X, in base pairs.
pub const CHROMOSOMES: [(&str, f64); 23] = [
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
/// The heatmap ring's bin, in base pairs.
const HEAT_BIN: f64 = 5.0e6;
/// The document's side.
pub const SIDE: u32 = 1000;

pub struct Rng(pub u64);

impl Rng {
    pub fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        bits as f64 / (1u64 << 53) as f64
    }
}

pub fn genome_axis() -> GenomicAxis {
    GenomicAxis::new(
        CHROMOSOMES
            .iter()
            .map(|&(name, length)| GenomicSegment::new(name, length))
            .collect::<Vec<_>>(),
    )
    .with_gap_fraction(0.12)
}

/// The cytoband stains, in state order: gneg, gpos25, gpos50, gpos75,
/// gpos100, acen (the centromere) and gvar.
pub const STAINS: [Color; 7] = [
    Color::from_rgb8(246, 246, 246),
    Color::from_rgb8(200, 200, 200),
    Color::from_rgb8(150, 150, 150),
    Color::from_rgb8(100, 100, 100),
    Color::from_rgb8(40, 40, 40),
    Color::from_rgb8(200, 60, 60),
    Color::from_rgb8(160, 175, 210),
];

/// The heatmap ring's classes, low to high (a diverging blue to red).
pub const CLASSES: [Color; 7] = [
    Color::from_rgb8(33, 102, 172),
    Color::from_rgb8(103, 169, 207),
    Color::from_rgb8(209, 229, 240),
    Color::from_rgb8(247, 247, 247),
    Color::from_rgb8(253, 219, 199),
    Color::from_rgb8(239, 138, 98),
    Color::from_rgb8(178, 24, 43),
];

/// Cytobands: every chromosome cut into bands of 4 to 14 Mb with a stain
/// each, and two centromere bands at 40% of its length. One row per band.
/// Returns the band count.
pub fn register_bands(r: &mut Renderer) -> Result<usize> {
    let mut rng = Rng(0x0BAD_5EED_1234_5678);
    let (mut start, mut end, mut chr, mut stain) = (vec![], vec![], vec![], vec![]);
    for (k, &(_, length)) in CHROMOSOMES.iter().enumerate() {
        let centre = (length * 0.4 / 1.0e6).round() * 1.0e6;
        let mut at = 0.0;
        while at < length {
            let mut next = (at + 4.0e6 + 10.0e6 * rng.unit()).min(length);
            let crosses = at < centre && next > centre;
            if crosses {
                next = centre - 1.5e6;
            }
            let class = if rng.unit() < 0.05 {
                6.0
            } else {
                (rng.unit() * 5.0).floor()
            };
            if next > at {
                start.push(at);
                end.push(next);
                chr.push(k as u32);
                stain.push(class);
            }
            at = next;
            if crosses {
                for half in 0..2 {
                    start.push(at);
                    end.push(at + 1.5e6);
                    chr.push(k as u32);
                    stain.push(5.0);
                    at += 1.5e6;
                    let _ = half;
                }
            }
        }
    }
    let rows = start.len();
    r.add_column("band.start", &start)?;
    r.add_column("band.end", &end)?;
    r.add_column("band.chr", &chr)?;
    r.add_column("band.stain", &stain)?;
    r.add_column("band.lane", &vec![0.5; rows])?;
    Ok(rows)
}

/// The heatmap ring: one row per 5 Mb bin with the class (0 to 6) of a
/// smooth score with noise, as a host would bin an expression or
/// methylation score. Returns the bin count.
pub fn register_heat(r: &mut Renderer) -> Result<usize> {
    let mut rng = Rng(0x5151_7A7A_0101_FEFE);
    let (mut start, mut end, mut chr, mut class) = (vec![], vec![], vec![], vec![]);
    for (k, &(_, length)) in CHROMOSOMES.iter().enumerate() {
        let bins = (length / HEAT_BIN).ceil() as usize;
        for b in 0..bins {
            let at = b as f64 * HEAT_BIN;
            let score = (at / 23.0e6 + k as f64 * 0.7).sin() + 0.6 * (rng.unit() - 0.5);
            start.push(at);
            end.push((at + HEAT_BIN).min(length));
            chr.push(k as u32);
            class.push(((score + 1.3) / 2.6 * 7.0).floor().clamp(0.0, 6.0));
        }
    }
    let rows = start.len();
    r.add_column("heat.start", &start)?;
    r.add_column("heat.end", &end)?;
    r.add_column("heat.chr", &chr)?;
    r.add_column("heat.class", &class)?;
    r.add_column("heat.lane", &vec![0.5; rows])?;
    Ok(rows)
}

/// Copy number: a log2 ratio per bin, with a few gained and lost arms;
/// coverage: a smooth depth per bin. One row per bin, NaN between
/// chromosomes so the coverage line breaks there.
pub fn register_bins(r: &mut Renderer) -> Result<usize> {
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

/// Structural variants: two breakpoint intervals each, the 18
/// translocations first.
pub fn register_links(r: &mut Renderer) -> Result {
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

/// Every column the plot reads.
pub fn register(r: &mut Renderer) -> Result {
    register_bands(r)?;
    register_bins(r)?;
    register_heat(r)?;
    register_links(r)?;
    Ok(())
}

/// A polar chart over the genome: zero angle at the top, clockwise, samples
/// joined along the rings, no decorations, its radial axis `min..max`.
pub fn ring_config(axis: &GenomicAxis, min: f64, max: f64) -> Config {
    let mut config = renderer::default::default_config();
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
    config
}

/// Horizontal range bars (#666): the intervals run along the angle, one
/// lane filling the ring.
fn interval_ring(config: &mut Config) {
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Grouped)
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.95)
            .with_bar_gap(0.0),
    ));
}

/// A hidden colour bar that gives a ring's colour map its range.
fn colour_map(config: &mut Config, stops: Vec<Color>, range: (f64, f64)) {
    let mut bar = renderer::default::default_colorbar_options();
    bar.visible = false;
    bar.colormap = renderer::ColorMap::Custom { stops };
    bar.axis.min = range.0;
    bar.axis.max = range.1;
    config.colorbar = Some(bar);
}

/// The rings inside the ideogram, from the outside in: their series, their
/// radial range, thickness and gap in logical pixels. The links fill the
/// rest of the hole.
pub const RINGS: [(&str, f64, f64, f32, f32); 4] = [
    ("copy_number", -1.2, 1.2, 64.0, 10.0),
    ("heat", 0.0, 1.0, 22.0, 8.0),
    ("coverage", 0.0, 60.0, 56.0, 8.0),
    ("links", 0.0, 1.0, 1000.0, 6.0),
];

/// The plot: the ideogram parent with its chromosome names outside, and
/// the rings docked inside it.
pub fn document() -> (Chart, Vec<SeriesConfig>) {
    let axis = genome_axis();
    let mut parent = ring_config(&axis, 0.0, 1.0);
    parent.bottom_x.label_style.visible = true;
    parent.chart_area.0 = renderer::layout::Rect {
        x: 0,
        y: 0,
        width: SIDE,
        height: SIDE,
    };
    if let Some(polar) = parent.polar().cloned() {
        parent.set_polar(Some(polar.with_inner_radius_fraction(0.9)));
    }
    interval_ring(&mut parent);
    for (series, min, max, thickness, gap) in RINGS {
        let mut config = ring_config(&axis, min, max);
        match series {
            "copy_number" => colour_map(
                &mut config,
                vec![
                    Color::from_rgb8(33, 102, 172),
                    Color::from_rgb8(200, 200, 200),
                    Color::from_rgb8(178, 24, 43),
                ],
                (-0.8, 0.8),
            ),
            "links" => colour_map(
                &mut config,
                vec![
                    Color::from_rgba8(130, 130, 130, 90),
                    Color::from_rgba8(200, 40, 40, 170),
                ],
                (0.0, 1.0),
            ),
            "heat" => interval_ring(&mut config),
            _ => {}
        }
        parent.subplots.push(
            Subplot::docked(config, CellRef::Parent, DockSide::Inner, thickness)
                .with_dock(Some(
                    TrackDock::new(CellRef::Parent, DockSide::Inner, thickness).with_gap(gap),
                ))
                .with_series(vec![series.into()]),
        );
    }
    (Chart::new(parent), series())
}

/// The series of the plot, the ideogram's first.
pub fn series() -> Vec<SeriesConfig> {
    let intervals = |id: &str, prefix: &str, state: &str, colors: &[Color]| {
        SeriesConfig::new(
            id,
            format!("{prefix}.lane"),
            format!("{prefix}.end"),
            DataRenderType::RangeBars(
                RangeBarSeries::new(colors[0], format!("{prefix}.start"))
                    .with_slot_width(Some(1.0))
                    .with_color_by(RangeColor::State {
                        column: format!("{prefix}.{state}").into(),
                        styles: colors.iter().map(|&c| RangeStateStyle::new(c)).collect(),
                    }),
            ),
        )
        .with_x_segment_column(Some(format!("{prefix}.chr").into()))
    };
    let ideogram = intervals("ideogram", "band", "stain", &STAINS);
    let heat = intervals("heat", "heat", "class", &CLASSES);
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
    // A ribbon reads the columns its ends name.
    let links = SeriesConfig::new(
        "links",
        "",
        "",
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
    vec![ideogram, copy_number, heat, coverage, links]
}

//! A mutation lollipop plot with protein domains (#656).
//!
//! - `gallery-mutation-lollipop.png`: the somatic mutations of a synthetic
//!   600-residue protein across a cohort. Each mutated position is a stem
//!   whose height is the number of samples mutated there, its head
//!   coloured by the position's most frequent mutation class; the hotspots
//!   are named by their protein change. A thin track under the plot, on
//!   the same x axis, draws the protein as a backbone with its domains as
//!   labelled bars.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! count per position, the class each head takes, which positions are
//! hotspots and the domain intervals. The renderer draws stems (one series
//! per class, #206), range bars and text annotations, all existing parts.
//! The data is synthetic.
//!
//! cargo run --locked --release -p figgy-renderer --example mutation_lollipop -- [out-dir]
use renderer::config::{LegendCorner, TickVisibility};
use renderer::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarLabels, DataLineStyleConfig, DataRenderType,
    DataScatterStyleConfig, RangeBarSeries, RangeColor, ScatterShape, Stem, XySeries,
};
use renderer::{
    Anchor, Annotation, CellRef, Chart, Color, ExportOptions, ExportSource, NoteAlign, Renderer,
    SeriesConfig, Subplot,
};
use std::path::PathBuf;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The protein's length in residues.
const LENGTH: f64 = 600.0;
/// A position mutated in at least this many samples is named.
const HOTSPOT: f64 = 12.0;

/// The mutation classes, in legend order, with their colours.
const CLASSES: [(&str, &str, [u8; 3]); 4] = [
    ("missense", "Missense", [46, 139, 87]),
    ("truncating", "Truncating", [30, 30, 30]),
    ("inframe", "In-frame", [153, 52, 4]),
    ("splice", "Splice", [230, 159, 0]),
];

/// The domains: name, first and last residue, colour.
const DOMAINS: [(&str, f64, f64, [u8; 3]); 4] = [
    ("Signal", 1.0, 24.0, [150, 150, 150]),
    ("Kinase", 82.0, 338.0, [86, 132, 196]),
    ("SH2", 384.0, 468.0, [214, 120, 64]),
    ("Coiled coil", 516.0, 572.0, [140, 98, 170]),
];

/// The hotspots: residue, reference and changed amino acid, samples and
/// class. Every other position draws from the background below.
const HOTSPOTS: [(u32, char, char, u32, usize); 6] = [
    (127, 'R', 'H', 31, 0),
    (176, 'G', 'S', 18, 0),
    (243, 'R', 'W', 44, 0),
    (251, 'E', '*', 14, 1),
    (290, 'Y', 'C', 22, 0),
    (412, 'R', '*', 16, 1),
];

/// A small deterministic generator (xorshift64*), so every run draws the
/// same cohort.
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

/// One mutated position: its residue, samples and the class most of them
/// carry.
struct Position {
    residue: f64,
    samples: f64,
    class: usize,
}

/// The cohort, summarised per position by the host: the hotspots, and
/// background mutations that fall more often inside the domains, with
/// truncating ones anywhere.
fn positions() -> Vec<Position> {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut counts = vec![[0u32; 4]; LENGTH as usize + 1];
    for _ in 0..320 {
        let residue = 1 + (rng.unit() * (LENGTH - 1.0)) as usize;
        let in_domain = DOMAINS
            .iter()
            .any(|d| residue as f64 >= d.1 && residue as f64 <= d.2);
        if !in_domain && rng.unit() < 0.55 {
            continue;
        }
        let roll = rng.unit();
        let class = if roll < 0.72 {
            0
        } else if roll < 0.9 {
            1
        } else if roll < 0.96 {
            2
        } else {
            3
        };
        counts[residue][class] += 1;
    }
    for &(residue, _, _, samples, class) in &HOTSPOTS {
        counts[residue as usize][class] += samples;
    }
    counts
        .iter()
        .enumerate()
        .filter_map(|(residue, by_class)| {
            let samples: u32 = by_class.iter().sum();
            // The class most samples at this position carry; ties go to
            // the earlier class.
            let class = (0..4).max_by_key(|&k| (by_class[k], 3 - k))?;
            (samples > 0).then_some(Position {
                residue: residue as f64,
                samples: f64::from(samples),
                class,
            })
        })
        .collect()
}

/// Registers each class's positions and the domain track's columns.
fn register(r: &mut Renderer, positions: &[Position]) -> Result {
    for (k, _) in CLASSES.iter().enumerate() {
        let members = || positions.iter().filter(|p| p.class == k);
        let residue: Vec<f64> = members().map(|p| p.residue).collect();
        let samples: Vec<f64> = members().map(|p| p.samples).collect();
        r.add_column(format!("residue.{k}"), &residue)?;
        r.add_column(format!("samples.{k}"), &samples)?;
    }
    let lane: &[f64] = &[0.0; DOMAINS.len()];
    let start: Vec<f64> = DOMAINS.iter().map(|d| d.1 - 0.5).collect();
    let end: Vec<f64> = DOMAINS.iter().map(|d| d.2 + 0.5).collect();
    r.add_column("domain.lane", &lane)?;
    r.add_column("domain.start", &start)?;
    r.add_column("domain.end", &end)?;
    let (x, y): (&[f64], &[f64]) = (&[0.5, LENGTH + 0.5], &[0.0, 0.0]);
    r.add_column("backbone.x", &x)?;
    r.add_column("backbone.y", &y)?;
    Ok(())
}

/// One lollipop series per class: a stem from zero to each count, a filled
/// circle at its head.
fn lollipops() -> Vec<SeriesConfig> {
    CLASSES
        .iter()
        .enumerate()
        .map(|(k, &(id, label, [r, g, b]))| {
            let color = Color::from_rgb8(r, g, b);
            SeriesConfig::new(
                id,
                format!("residue.{k}"),
                format!("samples.{k}"),
                DataRenderType::Xy(
                    XySeries::scatter(
                        DataScatterStyleConfig::new()
                            .with_point_color(color)
                            .with_point_shape(ScatterShape::CircleFilled)
                            .with_point_size(7.0),
                    )
                    .with_stem(Some(
                        Stem::new()
                            .with_color(Color::from_rgb8(160, 160, 160))
                            .with_width(1.0),
                    )),
                ),
            )
            .label(label)
        })
        .collect()
}

/// The domain track: the backbone as a thick grey line, the domains as
/// labelled bars over it.
fn track_series() -> Vec<SeriesConfig> {
    let backbone = SeriesConfig::new(
        "backbone",
        "backbone.x",
        "backbone.y",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(Color::from_rgb8(200, 200, 200))
                .with_line_width(6.0),
        )),
    );
    let mut bars = RangeBarSeries::new(Color::from_rgb8(86, 132, 196), "domain.start")
        .with_slot_width(Some(1.0))
        .with_color_by(RangeColor::ByRow {
            colors: DOMAINS
                .iter()
                .map(|d| Color::from_rgb8(d.3[0], d.3[1], d.3[2]))
                .collect(),
        });
    bars.labels.placement = CategoryBarLabels::InsideOrBeside;
    bars.labels.text = DOMAINS.iter().map(|d| d.0.to_string()).collect();
    bars.labels.contrast_ink = Some([Color::from_rgb8(30, 30, 30), Color::WHITE]);
    let domains = SeriesConfig::new(
        "domains",
        "domain.lane",
        "domain.end",
        DataRenderType::RangeBars(bars),
    );
    vec![backbone, domains]
}

/// The hotspots' names over their heads, placed by the host.
fn hotspot_labels(positions: &[Position], y_max: f64) -> Vec<Annotation> {
    let ink = Color::from_rgb8(40, 40, 40);
    positions
        .iter()
        .filter(|p| p.samples >= HOTSPOT)
        .filter_map(|p| {
            let &(_, from, to, _, _) = HOTSPOTS.iter().find(|h| f64::from(h.0) == p.residue)?;
            let name = format!("{from}{}{to}", p.residue);
            Some(
                Annotation::text(
                    Anchor::Data {
                        x: p.residue,
                        y: p.samples + y_max * 0.035,
                    },
                    &name,
                    ink,
                    12.0,
                )
                .with_align(NoteAlign::Center),
            )
        })
        .collect()
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let positions = positions();
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    register(&mut r, &positions)?;

    let top = positions.iter().map(|p| p.samples).fold(0.0, f64::max);
    let y_max = (top * 1.18).ceil();
    let mut chart = Chart::placed(0, 0, 1200, 520)
        .with_title("Somatic mutations across the protein")
        .with_y_title("Mutated samples");
    chart.set_x_range(0.0, LENGTH);
    chart.set_y_range(0.0, y_max);
    {
        let config = chart.config_mut();
        config.grid.show_major_x = false;
        config.grid.show_minor_x = false;
        // The track below carries the residue numbers.
        config.bottom_x.label_style.visible = false;
        config.annotations.items = hotspot_labels(&positions, y_max);
    }
    let lollipops = lollipops();
    let mut chart = chart.with_legend_from(&lollipops);
    chart.config_mut().legend.corner = LegendCorner::TopRight;

    // The domain track, following the lollipops' x.
    let mut track = Chart::placed(0, 520, 1200, 140).with_x_title("Residue");
    {
        let config = track.config_mut();
        config.legend.visible = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_y = false;
        config.grid.show_major_x = false;
        config.grid.show_minor_x = false;
        config.left_y.label_style.visible = false;
        config.left_y.tick = TickVisibility::None;
        config.left_y.line_visible = false;
        config.right_y.tick = TickVisibility::None;
        config.set_bar_groups(Some(
            BarGroups::new()
                .with_direction(CategoryBarDirection::Horizontal)
                .with_group_width(0.7)
                .with_bar_gap(0.0),
        ));
    }
    track.set_x_range(0.0, LENGTH);
    track.set_y_range(-0.6, 0.6);
    let mut subplot = Subplot::new(track.config().clone(), &["backbone", "domains"]);
    subplot.link_x = Some(CellRef::Parent);
    chart.config_mut().subplots.push(subplot);
    chart.fit_layout();

    let mut all = lollipops;
    all.extend(track_series());
    let path = out.join("gallery-mutation-lollipop.png");
    r.save_blocking(
        ExportSource::chart(&chart, &all),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        &path,
    )?;
    println!("{}", path.display());
    Ok(())
}

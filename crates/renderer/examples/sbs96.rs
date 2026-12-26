//! A mutational signature spectrum (SBS96, #673): the share of single base
//! substitutions in each of the 96 trinucleotide contexts, as category
//! bars grouped by the six substitution classes, each class in its own
//! colour under a coloured band that names it.
//!
//! - `gallery-sbs96.png`: one synthetic tumour's spectrum. The x axis holds
//!   the 96 contexts in the conventional order (class, then 5' base, then
//!   3' base), each label the context's three bases written top to bottom
//!   with the mutated base in the middle. The bars are one category bar
//!   series; per-bar overrides give each class its colour. A track docked above the plot (#647) draws
//!   the class bands as a one-row tile matrix (#648), and the x axis'
//!   `category_groups` name the classes under the context labels.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! counts and their shares. The renderer places and colours the bars. The
//! data is synthetic.
//!
//! cargo run --locked -p figgy-renderer --example sbs96 -- [out-dir]
use std::path::PathBuf;
use std::sync::Arc;

use renderer::config::{Category, CategoryGroup, CategoryGroups};
use renderer::data_config::{
    BarGroups, CategoryBarOverride, CategoryBarStyle, CategoryBarTarget, TileGlyph,
    TileMatrixSeries,
};
use renderer::text::{RichSegment, RichText};
use renderer::{
    CategoryBarSeries, CellRef, Chart, Color, DataRenderType, DockSide, ExportOptions,
    ExportSource, Material, Renderer, SeriesConfig, Subplot, TrackDock,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The six substitution classes (pyrimidine reference) and their
/// conventional colours.
const CLASSES: [(&str, [u8; 3]); 6] = [
    ("C>A", [3, 189, 239]),
    ("C>G", [1, 1, 1]),
    ("C>T", [228, 41, 38]),
    ("T>A", [203, 202, 202]),
    ("T>C", [162, 207, 99]),
    ("T>G", [236, 199, 196]),
];
const BASES: [char; 4] = ['A', 'C', 'G', 'T'];

/// A small deterministic generator (xorshift64*), so every run draws the
/// same data.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;

    // The 96 contexts: class k, 5' base a, 3' base b at 16k + 4a + b. The
    // host's counts: an ageing-like C>T at CpG peak and a smoking-like C>A
    // background, plus noise.
    let mut rng = Rng(0x5b5_96_5eed);
    let mut counts = [0f64; 96];
    for (k, (class, _)) in CLASSES.iter().enumerate() {
        for a in 0..4 {
            for b in 0..4 {
                let mut c = 4.0 + 10.0 * rng.unit();
                if *class == "C>T" && BASES[b] == 'G' {
                    c += 120.0 + 40.0 * rng.unit();
                }
                if *class == "C>A" {
                    c += 25.0 + 20.0 * rng.unit();
                }
                if *class == "T>C" && BASES[a] == 'A' {
                    c += 18.0;
                }
                counts[16 * k + 4 * a + b] = c;
            }
        }
    }
    let total: f64 = counts.iter().sum();
    let share: Vec<f32> = counts.iter().map(|c| (100.0 * c / total) as f32).collect();
    r.add_column(
        "sbs.context",
        &(0..96).map(|i| i as f32).collect::<Vec<_>>(),
    )?;
    r.add_column("sbs.share", &share)?;
    // The band: one cell per context, its glyph the class.
    r.add_column("sbs.band.context", &(0..96u32).collect::<Vec<_>>())?;
    r.add_column("sbs.band.row", &vec![0u32; 96])?;
    r.add_column(
        "sbs.band.class",
        &(0..96u32).map(|i| i / 16).collect::<Vec<_>>(),
    )?;

    let color = |k: usize| {
        let [r, g, b] = CLASSES[k].1;
        Color::from_rgb8(r, g, b)
    };
    // One bar series over the 96 contexts in the first class' colour; the
    // other classes' bars take theirs through per-bar overrides (SSOT
    // configuration, no column).
    let overrides = (16..96)
        .map(|i| {
            CategoryBarOverride::new(CategoryBarTarget::new(format!("c{i}"), "spectrum"))
                .with_color(Some(color(i / 16)))
        })
        .collect();
    let mut series = vec![SeriesConfig::new(
        "spectrum",
        "sbs.context",
        "sbs.share",
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(color(0))
                .with_style(
                    CategoryBarStyle::new()
                        .with_material(Material::Flat)
                        .with_corner_radius(0.0)
                        .with_outline(false),
                )
                .with_overrides(Some(overrides)),
        ),
    )];
    series.push(SeriesConfig::new(
        "classes",
        "sbs.band.context",
        "sbs.band.row",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(
                (0..CLASSES.len())
                    .map(|k| TileGlyph::new(CLASSES[k].0, color(k)))
                    .collect::<Vec<_>>(),
            )
            .with_glyph_column(Some("sbs.band.class".into()))
            .with_cell_gap([0.0, 0.0]),
        ),
    ));

    // Each context's label: its three bases top to bottom, the mutated
    // (middle) base the class' reference.
    let contexts: Arc<[Category]> = (0..96)
        .map(|i| {
            let (k, a, b) = (i / 16, (i / 4) % 4, i % 4);
            let reference = CLASSES[k].0.chars().next().unwrap_or('C');
            let mut category = Category::new(
                format!("c{i}"),
                format!("{}{reference}{}", BASES[a], BASES[b]),
            );
            let mut stacked = RichText::plain("", Color::BLACK, 10.0, "");
            for (n, base) in [BASES[a], reference, BASES[b]].into_iter().enumerate() {
                if n > 0 {
                    stacked.segments.push(RichSegment::plain('\n'));
                }
                stacked.segments.push(RichSegment::plain(base));
            }
            category.rich_label = Some(stacked);
            category
        })
        .collect::<Vec<_>>()
        .into();
    let groups = CategoryGroups::new(
        (0..CLASSES.len())
            .map(|k| {
                CategoryGroup::new(
                    RichText::plain(CLASSES[k].0, Color::BLACK, 15.0, ""),
                    format!("c{}", 16 * k),
                    format!("c{}", 16 * k + 15),
                )
            })
            .collect(),
    );
    let mut chart = Chart::sized(1400, 520)
        .with_title("Single base substitution spectrum (SBS96)")
        .with_y_title("Share of substitutions (%)");
    {
        let config = chart.config_mut();
        config.bottom_x.categories = Some(contexts);
        // The class names under the context labels.
        config.bottom_x.category_groups = Some(groups);
        config.bottom_x.tick = renderer::config::TickVisibility::None;
        config.bottom_x.label_style.font_size = 9.0;
        config.legend.visible = false;
        config.grid.show_major_x = false;
        config.grid.show_minor_x = false;
        config.grid.show_minor_y = false;
        config.left_y.minor_count = 0;
        config.set_bar_groups(Some(BarGroups::new().with_group_width(0.7)));
        // The band track: the contexts on its x (linked).
        let mut band = renderer::default::default_config();
        band.legend.visible = false;
        band.chart_title.visible = false;
        band.grid.show_major_x = false;
        band.grid.show_major_y = false;
        band.grid.show_minor_x = false;
        band.grid.show_minor_y = false;
        for axis in [
            &mut band.bottom_x,
            &mut band.top_x,
            &mut band.left_y,
            &mut band.right_y,
        ] {
            axis.out_margin = 0.0;
            axis.label_style.visible = false;
            axis.line_visible = false;
            axis.tick = renderer::config::TickVisibility::None;
        }
        band.left_y.categories = Some(vec![Category::new("band", "")].into());
        config.subplots.push(
            Subplot::docked(band, CellRef::Parent, DockSide::Top, 14.0)
                .with_dock(Some(
                    TrackDock::new(CellRef::Parent, DockSide::Top, 14.0).with_gap(6.0),
                ))
                .with_series(vec!["classes".into()]),
        );
    }
    // The value range, from the host's largest share up to a whole 2 %.
    let top = share.iter().copied().fold(0.0f32, f32::max);
    chart.set_y_range(0.0, (f64::from(top) / 2.0).ceil() * 2.0);
    chart.fit_layout();
    let path = out.join("gallery-sbs96.png");
    r.save_blocking(
        ExportSource::chart(&chart, &series),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        &path,
    )?;
    println!("{}", path.display());
    Ok(())
}

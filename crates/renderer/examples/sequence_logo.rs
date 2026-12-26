//! A sequence logo (#671): at each position of a binding motif, the four
//! bases stacked by size, each letter as tall as its share of the
//! position's information content in bits.
//!
//! - `gallery-sequence-logo.png`: a synthetic transcription factor motif of
//!   16 positions. Each base is one category bar series over the positions
//!   whose bars draw its letter (`CategoryBarSeries::letter`), and the
//!   group stacks each position's bars smallest first
//!   (`StackOrder::Ascending`), so the most frequent base stands on top.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the base
//! frequencies, each position's information content (2 bits minus the
//! entropy) and each letter's height. The renderer stacks and draws the
//! letters. The data is synthetic.
//!
//! cargo run --locked -p figgy-renderer --example sequence_logo -- [out-dir]
use std::path::PathBuf;

use renderer::config::Category;
use renderer::data_config::{BarGroups, CategoryBarMode, CategoryBarStyle, StackOrder};
use renderer::{
    CategoryBarSeries, Chart, Color, DataRenderType, ExportOptions, ExportSource, Material,
    Renderer, SeriesConfig,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The bases and their conventional colours.
const BASES: [(char, [u8; 3]); 4] = [
    ('A', [16, 150, 72]),
    ('C', [37, 92, 153]),
    ('G', [247, 179, 43]),
    ('T', [214, 40, 57]),
];

/// The motif's base frequencies per position (A, C, G, T), as a host
/// would count them from aligned binding sites.
const MOTIF: [[f64; 4]; 16] = [
    [0.30, 0.20, 0.30, 0.20],
    [0.25, 0.25, 0.20, 0.30],
    [0.10, 0.60, 0.10, 0.20],
    [0.05, 0.85, 0.05, 0.05],
    [0.70, 0.05, 0.20, 0.05],
    [0.05, 0.05, 0.85, 0.05],
    [0.40, 0.05, 0.50, 0.05],
    [0.05, 0.05, 0.05, 0.85],
    [0.02, 0.02, 0.94, 0.02],
    [0.05, 0.10, 0.80, 0.05],
    [0.20, 0.40, 0.10, 0.30],
    [0.05, 0.05, 0.85, 0.05],
    [0.60, 0.05, 0.30, 0.05],
    [0.10, 0.40, 0.40, 0.10],
    [0.25, 0.25, 0.25, 0.25],
    [0.35, 0.15, 0.30, 0.20],
];

fn main() -> Result {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;

    let positions = MOTIF.len();
    r.add_column(
        "logo.position",
        &(0..positions).map(|p| p as f32).collect::<Vec<_>>(),
    )?;
    // Each position's information content, and each base's height: its
    // frequency times that content.
    for (b, (base, _)) in BASES.iter().enumerate() {
        let heights: Vec<f32> = MOTIF
            .iter()
            .map(|f| {
                let entropy: f64 = f.iter().filter(|&&p| p > 0.0).map(|p| -p * p.log2()).sum();
                (f[b] * (2.0 - entropy)) as f32
            })
            .collect();
        r.add_column(&format!("logo.{base}"), &heights)?;
    }
    let series: Vec<SeriesConfig> = BASES
        .iter()
        .map(|&(base, [red, green, blue])| {
            SeriesConfig::new(
                base.to_string(),
                "logo.position",
                format!("logo.{base}"),
                DataRenderType::CategoryBars(
                    CategoryBarSeries::new(Color::from_rgb8(red, green, blue))
                        .with_style(
                            CategoryBarStyle::new()
                                .with_material(Material::Flat)
                                .with_corner_radius(0.0)
                                .with_outline(false),
                        )
                        .with_letter(Some(base)),
                ),
            )
        })
        .collect();

    let mut chart = Chart::sized(900, 360)
        .with_title("Binding motif of a transcription factor")
        .with_x_title("Position")
        .with_y_title("Information (bits)");
    {
        let config = chart.config_mut();
        config.bottom_x.categories = Some(
            (0..positions)
                .map(|p| Category::new(format!("p{p}"), (p + 1).to_string()))
                .collect::<Vec<_>>()
                .into(),
        );
        config.bottom_x.tick = renderer::config::TickVisibility::None;
        config.left_y.min = 0.0;
        config.left_y.max = 2.0;
        config.left_y.major_spacing = 0.5;
        config.left_y.minor_count = 0;
        config.grid.show_major_x = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_x = false;
        config.grid.show_minor_y = false;
        config.legend.visible = false;
        config.set_bar_groups(Some(
            BarGroups::new()
                .with_mode(CategoryBarMode::Stacked)
                .with_group_width(0.95)
                .with_stack_order(StackOrder::Ascending),
        ));
    }
    chart.fit_layout();
    let path = out.join("gallery-sequence-logo.png");
    r.save_blocking(
        ExportSource::chart(&chart, &series),
        ExportOptions::document(1.0).with_clear(Color::WHITE),
        &path,
    )?;
    println!("{}", path.display());
    Ok(())
}

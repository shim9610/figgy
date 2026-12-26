//! A time-scaled phylogeny with annotation tracks (#664), drawn from the
//! tree series of #646 and the docked tracks of #647.
//!
//! - `gallery-phylo-tracks.png`: 48 sampled genomes on a dated tree, the
//!   root at the left and each node at its date on a calendar axis. The tip
//!   names stand just past the deepest tip: the leaf categories on the
//!   right axis, whose line `cross_at` moves to that date, with dotted
//!   leaders from each tip (`TreeSeries::tip_leaders`). Beside them, two docked
//!   tracks share the leaf axis: a strip coloured by sampling region (a
//!   one-column tile matrix) and the count of mutations from the root (bars).
//!   Each branch takes its region's colour (`TreeSeries::node_colors`), and
//!   one clade is collapsed into a wedge in its colour.
//! - `gallery-phylo-circular.png`: the same tree as a circular tree on a
//!   polar chart, the dates along the radius and the tip names round the
//!   rim, the leaders running out to it.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! topology, each node's date, the tip order, each node's region and the
//! mutation counts. The renderer lays the tree out (leaf `r` of the pre-order input
//! in slot `r`) and draws it; the tracks line up because their rows follow
//! the same leaf order. The data is synthetic.
//!
//! cargo run --locked -p figgy-renderer --example phylo_tree -- [out-dir]
#[allow(dead_code)]
#[path = "support/gallery.rs"]
mod gallery;
#[allow(dead_code)]
#[path = "support/styled.rs"]
mod styled;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use renderer::config::{Category, TickVisibility};
use renderer::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarMode, LineInterpolation, TileGlyph,
    TileMatrixSeries,
};
use renderer::format::{CalendarStep, LabelFormat, TimestampLabelFormat, TimestampLabelMode};
use renderer::hierarchy::{TreeAxis, TreeColors, TreeSeries};
use renderer::{
    CategoryBarSeries, CellRef, Chart, Color, Config, DataLineStyleConfig, DataRenderType,
    DockSide, ExportOptions, ExportSource, Renderer, SeriesConfig, Subplot, TREE_ROOT, TreeSource,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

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

const DAY: f64 = 86_400.0;
/// 2021-01-01 00:00 UTC, the root's date.
const ROOT_DATE: f64 = 1_609_459_200.0;
const TIPS: usize = 48;
const REGIONS: [(&str, (u8, u8, u8)); 4] = [
    ("Africa", (230, 159, 0)),
    ("Asia", (86, 180, 233)),
    ("Europe", (0, 158, 115)),
    ("North America", (204, 121, 167)),
];

/// The host's tree: nodes in pre-order, each with its parent row, its date
/// and its mutation count from the root; the tips' regions in leaf order.
#[derive(Default)]
struct Phylogeny {
    parent: Vec<u32>,
    date: Vec<f64>,
    mutations: Vec<f64>,
    /// Each node's region code, for its branch colour.
    node_region: Vec<u32>,
    tip_region: Vec<u32>,
    tip_mutations: Vec<f64>,
    tip_names: Vec<String>,
    /// The first internal node with exactly `COLLAPSED_TIPS` tips.
    collapsed: Option<u32>,
}

const COLLAPSED_TIPS: usize = 4;

impl Phylogeny {
    /// A node over `tips` tips, below `parent`, in `region`.
    fn grow(&mut self, rng: &mut Rng, parent: u32, tips: usize, region: u32) {
        let row = self.parent.len() as u32;
        let (parent_date, parent_mutations) = if parent == TREE_ROOT {
            (ROOT_DATE - 30.0 * DAY, 0.0)
        } else {
            (self.date[parent as usize], self.mutations[parent as usize])
        };
        let days = if tips == 1 {
            40.0 + 260.0 * rng.unit()
        } else {
            15.0 + 80.0 * rng.unit()
        };
        // About one substitution every two weeks.
        let mutations = parent_mutations + (days / 14.0 * (0.5 + rng.unit())).round();
        self.parent.push(parent);
        self.date.push(parent_date + days * DAY);
        self.mutations.push(mutations);
        self.node_region.push(region);
        if tips == 1 {
            let index = self.tip_region.len();
            self.tip_region.push(region);
            self.tip_mutations.push(mutations);
            let short = &REGIONS[region as usize].0[..2];
            self.tip_names.push(format!(
                "{}/{:03}",
                short.to_uppercase(),
                101 + index * 7 % 900
            ));
            return;
        }
        if tips == COLLAPSED_TIPS && self.collapsed.is_none() {
            self.collapsed = Some(row);
        }
        let left = 1 + (rng.unit() * (tips - 1) as f64) as usize;
        for part in [left, tips - left] {
            // A lineage moves to another region now and then.
            let child = if rng.unit() < 0.18 {
                (rng.unit() * REGIONS.len() as f64) as u32
            } else {
                region
            };
            self.grow(rng, row, part, child);
        }
    }
}

fn phylogeny() -> Phylogeny {
    let mut tree = Phylogeny::default();
    tree.grow(&mut Rng(0x7ee5_0f11_fe00), TREE_ROOT, TIPS, 1);
    tree
}

fn categories(labels: &[String]) -> Arc<[Category]> {
    labels
        .iter()
        .enumerate()
        .map(|(i, label)| Category::new(format!("t{i}"), label.as_str()))
        .collect::<Vec<_>>()
        .into()
}

fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::from_rgb8(r, g, b)
}

const INK: Color = Color {
    r: 0.16,
    g: 0.17,
    b: 0.2,
    a: 1.0,
};

/// The dotted leaders from each tip to its name.
fn leaders() -> DataLineStyleConfig {
    edges()
        .with_line_style(renderer::line::LineStylePreset::Dot)
        .with_line_color(Color::from_rgb8(150, 152, 160))
        .with_line_width(1.0)
}

/// The tip names past the deepest tip, at `deepest` on the depth axis: the
/// leaf categories on the right axis, its line moved there by `cross_at`
/// and the labels drawn on the line's outer side. The left axis keeps the
/// categories for the tree and draws no names. The host writes `deepest`
/// again when the dates change.
fn names_at_tips(config: &mut Config, deepest: f64) {
    let names = config.left_y.categories.clone();
    config.left_y.label_style.label_visible = false;
    let axis = &mut config.right_y;
    axis.categories = names;
    axis.min = config.left_y.min;
    axis.max = config.left_y.max;
    tip_labels(axis);
    axis.label_style.visible = true;
    axis.label_style.label_visible = true;
    axis.line_visible = false;
    axis.cross_at = Some(deepest);
    axis.label_place = renderer::config::AxisPlace::Line;
}

fn edges() -> DataLineStyleConfig {
    DataLineStyleConfig::new()
        .with_line_style(renderer::line::LineStylePreset::Solid)
        .with_line_color(INK)
        .with_line_width(1.6)
        .with_fill(None)
        .with_interpolation(LineInterpolation::Linear)
}

fn quiet_grid(config: &mut Config) {
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
}

/// Calendar labels on the depth axis: one tick per `step`.
fn date_axis(config: &mut Config, axis_x: bool, step: CalendarStep) {
    let axis = if axis_x {
        &mut config.bottom_x
    } else {
        &mut config.left_y
    };
    axis.label_style.format = LabelFormat::Timestamp(
        TimestampLabelFormat::new()
            .with_label(TimestampLabelMode::Pattern("%b %Y".into()))
            .with_step(Some(step)),
    );
}

/// The tip names: small enough that one fits each slot.
fn tip_labels(axis: &mut renderer::config::AxisOptions) {
    axis.label_style.font_size = 11.0;
    axis.tick = TickVisibility::None;
}

/// No ticks on any of `config`'s axes.
fn no_ticks(config: &mut Config) {
    for axis in [
        &mut config.left_y,
        &mut config.right_y,
        &mut config.top_x,
        &mut config.bottom_x,
    ] {
        axis.tick = TickVisibility::None;
    }
}

/// Registers the tree, the tracks' columns and returns the rectangular
/// chart and its series.
fn rectangular(r: &mut Renderer, tree: &Phylogeny) -> Result<(Chart, Vec<SeriesConfig>)> {
    let names = categories(&tree.tip_names);
    let most_mutations = tree.tip_mutations.iter().copied().fold(0.0, f64::max);
    let last = tree.date.iter().copied().fold(f64::MIN, f64::max);
    let mut chart = Chart::sized(1100, 900)
        .with_title("Dated phylogeny of 48 sampled genomes")
        .with_x_title("Date");
    let config = chart.config_mut();
    config.left_y.categories = Some(names.clone());
    tip_labels(&mut config.left_y);
    config.legend.visible = false;
    quiet_grid(config);
    date_axis(config, true, CalendarStep::Quarter);
    // Room past the deepest tip for the names.
    chart.set_x_range(ROOT_DATE - 45.0 * DAY, last + 75.0 * DAY);

    // Track 1: one cell per tip coloured by region (a one-column tile
    // matrix in the dense layout, one entry per row in leaf order).
    let glyphs: Vec<TileGlyph> = REGIONS
        .iter()
        .map(|&(name, color)| TileGlyph::new(name, rgb(color)))
        .collect();
    let mut strip = Config::default();
    strip.legend.visible = false;
    quiet_grid(&mut strip);
    strip.grid.show_major_x = false;
    strip.bottom_x.categories = Some(categories(&["Region".to_string()]));
    strip.bottom_x.label_style.visible = false;
    strip.left_y.label_style.visible = false;
    no_ticks(&mut strip);
    for axis in [
        &mut strip.left_y,
        &mut strip.right_y,
        &mut strip.top_x,
        &mut strip.bottom_x,
    ] {
        axis.out_margin = 0.0;
    }
    strip.bottom_x.out_margin = 24.0;
    let mut region = Subplot::docked(strip, CellRef::Parent, DockSide::Right, 22.0)
        .with_series(vec!["region".into()]);
    if let Some(dock) = region.dock.as_mut() {
        dock.gap = 6.0;
    }

    // Track 2: the mutation count of each tip, as horizontal bars.
    let mut bars = Config::default();
    bars.legend.visible = false;
    quiet_grid(&mut bars);
    bars.left_y.label_style.visible = false;
    let count_ticks = bars.bottom_x.tick.clone();
    no_ticks(&mut bars);
    bars.bottom_x.tick = count_ticks;
    bars.bottom_x.min = 0.0;
    bars.bottom_x.max = (most_mutations / 20.0).ceil() * 20.0;
    bars.bottom_x.major_spacing = 20.0;
    bars.bottom_x.title_option.visible = true;
    bars.bottom_x.title_option.text = renderer::text::RichText::plain("Mutations", INK, 13.0, "");
    for axis in [&mut bars.left_y, &mut bars.right_y, &mut bars.top_x] {
        axis.out_margin = 0.0;
    }
    bars.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Grouped)
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.7),
    ));
    let mut counts = Subplot::docked(bars, CellRef::Parent, DockSide::Right, 110.0)
        .with_series(vec!["mutations".into()]);
    if let Some(dock) = counts.dock.as_mut() {
        dock.gap = 10.0;
    }
    let config = chart.config_mut();
    config.subplots.push(region);
    config.subplots.push(counts);
    config.right_y.out_margin = 200.0;
    config.right_y.tick = TickVisibility::None;
    names_at_tips(config, last);
    let mut chart = REGIONS.iter().fold(chart, |chart, &(name, color)| {
        chart.with_legend_swatch(name, rgb(color))
    });
    // Clear of the names, below the root.
    chart.config_mut().legend.corner = renderer::legend::LegendCorner::BottomLeft;

    let slots: Vec<f64> = (0..TIPS).map(|i| i as f64).collect();
    r.add_column("phylo.slot", &slots)?;
    r.add_column("phylo.region", &tree.tip_region)?;
    r.add_column("phylo.tip_mutations", &tree.tip_mutations)?;
    let collapsed = tree.collapsed.map(|row| Arc::from([row]));
    let region_colors: Arc<[Color]> = REGIONS.iter().map(|&(_, color)| rgb(color)).collect();
    let series = vec![
        SeriesConfig::new(
            "tree",
            "phylo.date",
            "phylo.tree",
            DataRenderType::Tree(
                TreeSeries::new(edges())
                    .with_collapsed(collapsed)
                    .with_node_colors(Some(TreeColors::new(region_colors, "phylo.node_region")))
                    .with_tip_leaders(Some(leaders())),
            ),
        ),
        SeriesConfig::new(
            "region",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(glyphs)
                    .with_glyph_column(Some("phylo.region".into()))
                    .with_dense_columns(Some(1))
                    .with_cell_gap([0.0, 1.0]),
            ),
        ),
        SeriesConfig::new(
            "mutations",
            "phylo.tip_mutations",
            "phylo.slot",
            DataRenderType::CategoryBars(CategoryBarSeries::new(rgb((120, 120, 132)))),
        ),
    ];
    chart.fit_layout();
    Ok((chart, series))
}

/// The same tree on a polar chart: dates along the radius, tips round the
/// rim.
fn circular(tree: &Phylogeny) -> (Chart, Vec<SeriesConfig>) {
    let last = tree.date.iter().copied().fold(f64::MIN, f64::max);
    let mut chart = Chart::sized(900, 900).with_title("The same tree, circular");
    let config = chart.config_mut();
    config.bottom_x.categories = Some(categories(&tree.tip_names));
    tip_labels(&mut config.bottom_x);
    config.bottom_x.min = 0.0;
    config.bottom_x.max = TIPS as f64;
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    date_axis(config, false, CalendarStep::Quarter);
    config.left_y.label_style.font_size = 10.0;
    config
        .set_polar(Some(renderer::PolarOptions::new().with_interpolation(
            renderer::PolarInterpolation::Arc { pieces: 16 },
        )));
    // The rim at the deepest tip, where the leaders end.
    chart.set_y_range(ROOT_DATE - 45.0 * DAY, last);
    let series = vec![SeriesConfig::new(
        "tree",
        "phylo.tree",
        "phylo.date",
        DataRenderType::Tree(
            TreeSeries::new(edges())
                .with_depth_axis(TreeAxis::Y)
                .with_node_colors(Some(TreeColors::new(
                    REGIONS
                        .iter()
                        .map(|&(_, color)| rgb(color))
                        .collect::<Arc<[Color]>>(),
                    "phylo.node_region",
                )))
                .with_tip_leaders(Some(leaders())),
        ),
    )];
    chart.fit_layout();
    (chart, series)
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
    let tree = phylogeny();
    r.upsert_tree(
        "phylo.tree",
        &TreeSource {
            parent: &tree.parent,
        },
    )?;
    r.add_column("phylo.date", &tree.date)?;
    r.add_column("phylo.node_region", &tree.node_region)?;
    let (chart, series) = rectangular(&mut r, &tree)?;
    save(
        &mut r,
        &chart,
        &series,
        &out.join("gallery-phylo-tracks.png"),
    )?;
    let (chart, series) = circular(&tree);
    save(
        &mut r,
        &chart,
        &series,
        &out.join("gallery-phylo-circular.png"),
    )?;
    Ok(())
}

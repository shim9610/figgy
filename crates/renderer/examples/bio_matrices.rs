//! Bio charts drawn by the tile matrix series (#648): an oncoprint and an
//! UpSet plot (#660) and a single-cell dot plot (#654).
//!
//! - `gallery-oncoprint.png`: 12 genes by 48 tumour samples, one glyph per
//!   alteration (amplification, deep deletion, missense, truncating,
//!   fusion), two alterations of one gene and sample drawn in one cell.
//!   The host orders the genes and the samples: the entries keep their
//!   gene and sample indices and the axes' `category_order` places them
//!   (no column is touched). Docked tracks draw each sample's count of
//!   altered genes above the matrix and each gene's share of altered
//!   samples to its right.
//! - `gallery-upset.png`: the overlap of four differential expression gene
//!   lists, the intersections sorted by size: the intersection sizes as
//!   category bars over the membership matrix, a dot per set and
//!   intersection and a connector between the members of each, and the set
//!   sizes as bars in a track left of the matrix.
//! - `gallery-dotplot.png`: 8 marker genes in 6 cell types, each dot sized
//!   by the fraction of cells expressing the gene and coloured by its mean
//!   expression, with a size key of four dots.
//! - `gallery-clustered-heatmap.png` (#659): the z-scores of 30 genes in 16
//!   samples as a dense tile matrix, the host's clusterings of the genes
//!   and the samples as dendrograms in docked tracks, and tissue and batch
//!   strips. Both axes' `category_order` is the trees' leaf order, so the
//!   value column stays in the host's gene-major order.
//! - `gallery-msa.png` (#672): 24 sequences of a protein family over 120
//!   alignment columns, a dense tile matrix whose glyph column is the
//!   residue code (a gap's code is past the glyph table, so it leaves the
//!   background cell), with the host's conservation in a docked track.
//!
//! The host computes every value read as data (CLAUDE.md rule 1): the
//! alterations, the gene frequencies in the gene labels, the sample order,
//! the intersection memberships and sizes, the fractions and the means, the
//! z-scores and the clusterings (topology, merge heights, leaf order), the
//! residues and the conservation scores. The
//! renderer places, sizes and colours the glyphs. The data is synthetic.
//! The marginal bars are category bars in tracks docked to the matrix
//! (#647); they keep their gene and sample indices and the order the
//! track shares with the matrix places them.
//!
//! cargo run --locked -p figgy-renderer --example bio_matrices -- [out-dir]
#[allow(dead_code)]
#[path = "support/gallery.rs"]
mod gallery;
#[allow(dead_code)]
#[path = "support/styled.rs"]
mod styled;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use renderer::config::Category;
use renderer::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarMode, CategoryBarStyle, PointColorMap,
    ScatterShape, TileGlyph, TileMatrixSeries, TileShape, TileSizeMap, XySeries,
};
use renderer::hierarchy::{TreeAxis, TreeSeries};
use renderer::legend::{SYMBOL_FIELD_EM, append_legend_entry_rich, scatter_shape_char};
use renderer::text::{RichSegment, RichText};
use renderer::{
    CategoryBarSeries, CellRef, Chart, Color, ColorMap, Config, DataLineStyleConfig,
    DataRenderType, DockSide, ExportOptions, ExportSource, Material, Renderer, SeriesConfig,
    Subplot, TrackDock,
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

/// Categories named by `labels`, in order.
fn categories<S: AsRef<str>>(labels: &[S]) -> Arc<[Category]> {
    labels
        .iter()
        .enumerate()
        .map(|(i, label)| Category::new(format!("c{i}"), label.as_ref()))
        .collect::<Vec<_>>()
        .into()
}

/// A legend entry whose symbol is `glyph`'s shape in its colour.
fn glyph_entry(content: &mut RichText, glyph: &TileGlyph) {
    let mark = match &glyph.shape {
        TileShape::Marker(shape) => scatter_shape_char(shape),
        _ => '■',
    };
    let symbol = vec![RichSegment::fielded(
        mark,
        SYMBOL_FIELD_EM,
        Some(glyph.color),
    )];
    append_legend_entry_rich(
        content,
        symbol,
        glyph.name.chars().map(RichSegment::plain).collect(),
    );
}

/// Category bars in one flat colour, without rounded corners or outlines.
fn flat_bars(id: &str, x: &str, y: &str, color: Color) -> SeriesConfig {
    SeriesConfig::new(
        id,
        x,
        y,
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(color).with_style(
                CategoryBarStyle::new()
                    .with_material(Material::Flat)
                    .with_corner_radius(0.0)
                    .with_outline(false),
            ),
        ),
    )
}

/// A track of category bars docked to `side` of `parent`'s plot (#647),
/// `thickness` logical pixels thick and `gap` pixels from it, values `0..max` across it, drawing
/// `series`. Bars stand on the shared axis (horizontal on the left and
/// right, vertical on the top and bottom); `inverted` grows them toward
/// the left or down. `title` names the value axis (empty for none). The shared axis is linked, so its categories come
/// from the parent; the value axis keeps its ticks and labels.
fn bar_track(
    parent: CellRef,
    side: DockSide,
    thickness: f32,
    gap: f32,
    max: f64,
    spacing: f64,
    inverted: bool,
    title: &str,
    series: &str,
) -> Subplot {
    let horizontal = matches!(side, DockSide::Left | DockSide::Right);
    let titled = Chart::new(renderer::default::default_config());
    let titled = if horizontal {
        titled.with_x_title(title)
    } else {
        titled.with_y_title(title)
    };
    let mut config: Config = titled.config().clone();
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    for axis in [
        &mut config.bottom_x,
        &mut config.top_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.minor_count = 0;
    }
    config.top_x.tick = renderer::config::TickVisibility::None;
    config.right_y.tick = renderer::config::TickVisibility::None;
    let (value, shared) = if horizontal {
        (&mut config.bottom_x, &mut config.left_y)
    } else {
        (&mut config.left_y, &mut config.bottom_x)
    };
    value.min = 0.0;
    value.max = max;
    value.inverted = inverted;
    value.major_spacing = spacing;
    value.minor_count = 0;
    value.label_style.font_size = 12.0;
    value.label_style.significant_digits = 1;
    shared.label_style.visible = false;
    shared.tick = renderer::config::TickVisibility::None;
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Grouped)
            .with_direction(if horizontal {
                CategoryBarDirection::Horizontal
            } else {
                CategoryBarDirection::Vertical
            })
            .with_group_width(0.7),
    ));
    Subplot::docked(config, parent, side, thickness)
        .with_dock(Some(TrackDock::new(parent, side, thickness).with_gap(gap)))
        .with_series(vec![series.into()])
}

const GENES: [(&str, f64); 12] = [
    ("TP53", 0.42),
    ("KRAS", 0.30),
    ("PIK3CA", 0.24),
    ("CDKN2A", 0.20),
    ("EGFR", 0.16),
    ("MYC", 0.14),
    ("PTEN", 0.12),
    ("ERBB2", 0.10),
    ("APC", 0.09),
    ("SMAD4", 0.08),
    ("BRAF", 0.06),
    ("ALK", 0.04),
];

/// Amplification, deep deletion, missense, truncating, fusion.
fn alteration_glyphs() -> Vec<TileGlyph> {
    vec![
        TileGlyph::new("Amplification", Color::from_rgb8(214, 39, 40)),
        TileGlyph::new("Deep deletion", Color::from_rgb8(31, 90, 180)),
        TileGlyph::new("Missense", Color::from_rgb8(44, 160, 44)).with_bounds([
            0.0,
            1.0 / 3.0,
            1.0,
            2.0 / 3.0,
        ]),
        TileGlyph::new("Truncating", Color::from_rgb8(20, 20, 20)).with_bounds([
            0.0,
            1.0 / 3.0,
            1.0,
            2.0 / 3.0,
        ]),
        TileGlyph::new("Fusion", Color::from_rgb8(148, 60, 170))
            .with_shape(TileShape::Marker(ScatterShape::TriangleFilled))
            .with_bounds([0.2, 0.2, 0.8, 0.8]),
    ]
}

/// The oncoprint's entries: sample, gene row and glyph of each alteration,
/// by gene index.
struct Alterations {
    sample: Vec<u32>,
    row: Vec<u32>,
    glyph: Vec<u32>,
    /// Each gene's share of altered samples, as the host counts it.
    frequency: [f64; 12],
    /// Each sample's count of altered genes, as the host counts it.
    altered: [u32; SAMPLES],
    /// The display order of the samples: `order[slot]` is the sample drawn
    /// in slot `slot`.
    order: Vec<u32>,
    /// The display order of the genes, bottom row first.
    genes: Vec<u32>,
}

const SAMPLES: usize = 48;

fn alterations() -> Alterations {
    let mut rng = Rng(0x0c0f_fee0_1234_5678);
    let (mut sample, mut row, mut glyph) = (Vec::new(), Vec::new(), Vec::new());
    let mut altered = [[false; SAMPLES]; 12];
    for s in 0..SAMPLES {
        for (g, &(name, rate)) in GENES.iter().enumerate() {
            if rng.unit() >= rate {
                continue;
            }
            // Copy-number genes are amplified or deleted; the others carry
            // point mutations, a few with a second alteration.
            let kind = match name {
                "MYC" | "ERBB2" | "EGFR" => 0,
                "CDKN2A" | "PTEN" | "SMAD4" => 1,
                "ALK" => 4,
                _ if rng.unit() < 0.3 => 3,
                _ => 2,
            };
            sample.push(s as u32);
            row.push(g as u32);
            glyph.push(kind);
            if (2..4).contains(&kind) && rng.unit() < 0.15 {
                sample.push(s as u32);
                row.push(g as u32);
                glyph.push(0);
            }
            altered[g][s] = true;
        }
    }
    let mut frequency = [0.0; 12];
    for (g, f) in frequency.iter_mut().enumerate() {
        *f = altered[g].iter().filter(|&&a| a).count() as f64 / SAMPLES as f64;
    }
    // The host's sorts. Genes by frequency, the most frequent on top: the
    // entries keep their gene index and the y axis' order places them.
    let mut per_sample = [0u32; SAMPLES];
    for (s, count) in per_sample.iter_mut().enumerate() {
        *count = altered.iter().filter(|gene| gene[s]).count() as u32;
    }
    let mut genes: Vec<u32> = (0..12).collect();
    genes.sort_by(|&a, &b| frequency[b as usize].total_cmp(&frequency[a as usize]));
    // Samples by their altered genes in that order (a memo sort), so the
    // alterations gather to the left.
    let mut order: Vec<u32> = (0..SAMPLES as u32).collect();
    order.sort_by_key(|&s| {
        std::cmp::Reverse(genes.iter().fold(0u32, |key, &g| {
            (key << 1) | u32::from(altered[g as usize][s as usize])
        }))
    });
    // Slot 0 is the bottom row.
    genes.reverse();
    Alterations {
        sample,
        row,
        glyph,
        frequency,
        altered: per_sample,
        order,
        genes,
    }
}

/// Registers the oncoprint's columns and returns its chart and series.
fn oncoprint(r: &mut Renderer) -> Result<(Chart, Vec<SeriesConfig>)> {
    let data = alterations();
    r.add_column("onco.sample", &data.sample)?;
    r.add_column("onco.gene", &data.row)?;
    r.add_column("onco.glyph", &data.glyph)?;
    // The marginal bars, as the host counts them: the altered genes of
    // each sample over the matrix and each gene's share of altered samples
    // beside it. A bar keeps its sample or gene index; the axis' order
    // places it with its column or row of cells.
    let sample_index: Vec<f32> = (0..SAMPLES).map(|s| s as f32).collect();
    let gene_index: Vec<f32> = (0..GENES.len()).map(|g| g as f32).collect();
    let per_sample: Vec<f32> = (0..SAMPLES).map(|s| data.altered[s] as f32).collect();
    let percent: Vec<f32> = data.frequency.iter().map(|f| (f * 100.0) as f32).collect();
    r.add_column("onco.sample.index", &sample_index)?;
    r.add_column("onco.sample.count", &per_sample)?;
    r.add_column("onco.gene.index", &gene_index)?;
    r.add_column("onco.gene.percent", &percent)?;
    let glyphs = alteration_glyphs();
    let bar_color = Color::from_rgb8(110, 110, 120);
    let alterations = SeriesConfig::new(
        "alterations",
        "onco.sample",
        "onco.gene",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(glyphs.clone())
                .with_glyph_column(Some("onco.glyph".into()))
                .with_background(Some(Color::from_rgb8(222, 222, 222)))
                .with_cell_gap([1.5, 3.0]),
        ),
    );
    let series = vec![
        alterations,
        flat_bars(
            "altered genes",
            "onco.sample.index",
            "onco.sample.count",
            bar_color,
        ),
        flat_bars(
            "altered samples",
            "onco.gene.percent",
            "onco.gene.index",
            bar_color,
        ),
    ];
    // Gene labels carry the host's frequencies, in gene index order.
    let genes: Vec<String> = GENES
        .iter()
        .zip(data.frequency)
        .map(|(&(name, _), f)| format!("{name}  {:.0}%", f * 100.0))
        .collect();
    let samples: Vec<String> = (0..SAMPLES).map(|s| format!("S{:02}", s + 1)).collect();
    let mut chart = Chart::sized(1200, 520)
        .with_title("Oncoprint of 48 tumours")
        .with_x_title("Samples");
    {
        let config = chart.config_mut();
        config.bottom_x.categories = Some(categories(&samples));
        config.bottom_x.category_order = Some(data.order.into());
        config.bottom_x.label_style.visible = false;
        config.bottom_x.tick = renderer::config::TickVisibility::None;
        config.left_y.categories = Some(categories(&genes));
        config.left_y.category_order = Some(data.genes.into());
        config.left_y.tick = renderer::config::TickVisibility::None;
        config.grid.show_major_x = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_x = false;
        config.grid.show_minor_y = false;
        config.legend.visible = true;
        config.legend.content = RichText::plain("", Color::BLACK, 13.0, "");
        for glyph in &glyphs {
            glyph_entry(&mut config.legend.content, glyph);
        }
    }
    let max_count = per_sample.iter().copied().fold(0.0f32, f32::max);
    let subplots = &mut chart.config_mut().subplots;
    subplots.push(bar_track(
        CellRef::Parent,
        DockSide::Top,
        70.0,
        4.0,
        f64::from(max_count.ceil()),
        2.0,
        false,
        "",
        "altered genes",
    ));
    subplots.push(bar_track(
        CellRef::Parent,
        DockSide::Right,
        110.0,
        6.0,
        50.0,
        25.0,
        false,
        "Altered (%)",
        "altered samples",
    ));
    styled::legend_row_under_x_title(&mut chart, 1.5);
    Ok((chart, series))
}

const SETS: [&str; 4] = ["Liver", "Kidney", "Heart", "Lung"];

/// Registers the UpSet plot's columns and returns its chart and series:
/// intersection sizes as bars on top, the membership matrix below.
fn upset(r: &mut Renderer) -> Result<(Chart, Vec<SeriesConfig>)> {
    // The host's intersections: membership bits (bit k = set k) and the
    // count of genes in exactly that combination, largest first.
    let mut intersections: Vec<(u32, u32)> = vec![
        (0b0001, 412),
        (0b0010, 268),
        (0b0100, 197),
        (0b1000, 155),
        (0b0011, 121),
        (0b1001, 64),
        (0b0101, 48),
        (0b1111, 37),
        (0b0110, 22),
        (0b1011, 15),
    ];
    intersections.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    let n = intersections.len();
    let positions: Vec<f32> = (0..n).map(|i| i as f32).collect();
    let sizes: Vec<f32> = intersections.iter().map(|&(_, n)| n as f32).collect();
    r.add_column("upset.position", &positions)?;
    r.add_column("upset.size", &sizes)?;
    // A dot in every cell: glyph 1 where the set is a member.
    let (mut column, mut row, mut member) = (Vec::new(), Vec::new(), Vec::new());
    // The connectors: one segment per intersection from its lowest member
    // to its highest, NaN between intersections.
    let (mut lx, mut ly) = (Vec::new(), Vec::new());
    for (i, &(bits, _)) in intersections.iter().enumerate() {
        for k in 0..SETS.len() {
            column.push(i as u32);
            row.push(k as u32);
            member.push(bits >> k & 1);
        }
        let low = bits.trailing_zeros();
        let high = 31 - bits.leading_zeros();
        if high > low {
            lx.extend([i as f32, i as f32, f32::NAN]);
            ly.extend([low as f32, high as f32, f32::NAN]);
        }
    }
    r.add_column("upset.column", &column)?;
    r.add_column("upset.set", &row)?;
    r.add_column("upset.member", &member)?;
    r.add_column("upset.link.x", &lx)?;
    r.add_column("upset.link.y", &ly)?;
    let ink = Color::from_rgb8(40, 40, 48);
    let dot = |name: &str, color| {
        TileGlyph::new(name, color)
            .with_shape(TileShape::Marker(ScatterShape::CircleFilled))
            .with_bounds([0.22, 0.22, 0.78, 0.78])
    };
    let series = vec![
        SeriesConfig::category_bars("intersections", "upset.position", "upset.size").color(ink),
        SeriesConfig::new(
            "membership",
            "upset.column",
            "upset.set",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![
                    dot("Not in set", Color::from_rgb8(215, 215, 215)),
                    dot("In set", ink),
                ])
                .with_glyph_column(Some("upset.member".into())),
            ),
        ),
        flat_bars("set sizes", "upset.set.size", "upset.set.row", ink),
        SeriesConfig::new(
            "connectors",
            "upset.link.x",
            "upset.link.y",
            DataRenderType::Xy(XySeries::line(
                DataLineStyleConfig::new()
                    .with_line_color(ink)
                    .with_line_width(3.0),
            )),
        ),
    ];
    let labels: Vec<String> = (0..n).map(|i| format!("{}", i + 1)).collect();
    let mut bars = Chart::placed(0, 0, 900, 360)
        .with_title("Shared differentially expressed genes")
        .with_y_title("Intersection size");
    {
        let config = bars.config_mut();
        config.bottom_x.categories = Some(categories(&labels));
        config.bottom_x.label_style.visible = false;
        config.legend.visible = false;
        config.grid.show_major_x = false;
        config.set_bar_groups(Some(BarGroups::new().with_group_width(0.6)));
    }
    bars.set_y_range(0.0, 450.0);
    // Set sizes as the host counts them, drawn as bars left of the matrix.
    let set_sizes: Vec<f32> = (0..SETS.len())
        .map(|k| {
            intersections
                .iter()
                .filter(|(bits, _)| bits >> k & 1 == 1)
                .map(|&(_, n)| n as f32)
                .sum()
        })
        .collect();
    let set_rows: Vec<f32> = (0..SETS.len()).map(|k| k as f32).collect();
    r.add_column("upset.set.size", &set_sizes)?;
    r.add_column("upset.set.row", &set_rows)?;
    let mut matrix = Chart::placed(0, 360, 900, 220).with_x_title("Intersection");
    {
        let config = matrix.config_mut();
        config.bottom_x.categories = Some(categories(&labels));
        config.left_y.categories = Some(categories(&SETS));
        config.left_y.tick = renderer::config::TickVisibility::None;
        config.bottom_x.tick = renderer::config::TickVisibility::None;
        config.legend.visible = false;
        config.grid.show_major_x = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_x = false;
        config.grid.show_minor_y = false;
    }
    let mut cell = Subplot::new(matrix.config().clone(), &["membership", "connectors"]);
    cell.link_x = Some(CellRef::Parent);
    bars.config_mut().subplots.push(cell);
    bars.config_mut().subplots.push(bar_track(
        CellRef::Subplot(0),
        DockSide::Left,
        150.0,
        8.0,
        600.0,
        300.0,
        true,
        "Set size",
        "set sizes",
    ));
    bars.fit_layout();
    Ok((bars, series))
}

const MARKERS: [&str; 8] = [
    "CD79A", "MS4A1", "CD3E", "IL7R", "CD8A", "NKG7", "LYZ", "FCER1A",
];
const CELL_TYPES: [&str; 6] = ["B", "CD4 T", "CD8 T", "NK", "Monocyte", "Dendritic"];

/// Registers the dot plot's columns and returns its chart and series: the
/// dot plot, and a size key of four dots in a subplot.
fn dot_plot(r: &mut Renderer) -> Result<(Chart, Vec<SeriesConfig>)> {
    // Each marker's home cell types, where most cells express it highly.
    let home: [&[usize]; 8] = [&[0], &[0], &[1, 2], &[1], &[2], &[3, 2], &[4, 5], &[5]];
    let mut rng = Rng(0x5eed_d07_9107);
    let (mut gene, mut cell, mut fraction, mut mean) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (g, homes) in home.iter().enumerate() {
        for c in 0..CELL_TYPES.len() {
            let at_home = homes.contains(&c);
            let f = if at_home {
                0.7 + 0.28 * rng.unit()
            } else {
                0.02 + 0.25 * rng.unit()
            };
            let m = if at_home {
                1.8 + 1.0 * rng.unit()
            } else {
                0.1 + 0.6 * rng.unit()
            };
            gene.push(g as u32);
            cell.push(c as u32);
            fraction.push(f as f32);
            mean.push(m as f32);
        }
    }
    r.add_column("dots.gene", &gene)?;
    r.add_column("dots.cell", &cell)?;
    r.add_column("dots.fraction", &fraction)?;
    r.add_column("dots.mean", &mean)?;
    // The key: four fractions, one per column.
    r.add_column("key.column", &vec![0u32, 1, 2, 3])?;
    r.add_column("key.row", &vec![0u32; 4])?;
    r.add_column("key.fraction", &vec![0.25f32, 0.5, 0.75, 1.0])?;
    let circle = |name: &str, color| {
        TileGlyph::new(name, color)
            .with_shape(TileShape::Marker(ScatterShape::CircleFilled))
            .with_bounds([0.06, 0.06, 0.94, 0.94])
    };
    let size = |column: &str| TileSizeMap::new(column, 0.0, 1.0, 0.08, 1.0);
    let series = vec![
        SeriesConfig::new(
            "expression",
            "dots.gene",
            "dots.cell",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![circle("Gene", Color::from_rgb8(90, 90, 90))])
                    .with_color_map(Some(PointColorMap::new("dots.mean")))
                    .with_size_map(Some(size("dots.fraction"))),
            ),
        ),
        SeriesConfig::new(
            "size key",
            "key.column",
            "key.row",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![circle("Fraction", Color::from_rgb8(90, 90, 90))])
                    .with_size_map(Some(size("key.fraction"))),
            ),
        ),
    ];
    let mut chart = Chart::placed(0, 0, 820, 470)
        .with_title("Marker genes by cell type")
        .with_x_title("Gene");
    {
        let config = chart.config_mut();
        config.bottom_x.categories = Some(categories(&MARKERS));
        config.left_y.categories = Some(categories(&CELL_TYPES));
        config.grid.show_minor_x = false;
        config.grid.show_minor_y = false;
        config.legend.visible = false;
        let mut bar = renderer::default::default_colorbar_options();
        bar.colormap = ColorMap::Viridis;
        bar.axis.min = 0.0;
        bar.axis.max = 3.0;
        config.colorbar = Some(bar);
    }
    let mut chart = chart.with_colorbar_title("Mean expression");
    let mut key = Chart::placed(500, 470, 320, 120).with_x_title("Fraction of cells expressing");
    {
        let config = key.config_mut();
        config.bottom_x.categories = Some(categories(&["25%", "50%", "75%", "100%"]));
        config.left_y.categories = Some(categories(&[""]));
        config.left_y.label_style.visible = false;
        config.left_y.tick = renderer::config::TickVisibility::None;
        config.bottom_x.tick = renderer::config::TickVisibility::None;
        config.grid.show_major_x = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_x = false;
        config.grid.show_minor_y = false;
        config.legend.visible = false;
    }
    chart
        .config_mut()
        .subplots
        .push(Subplot::new(key.config().clone(), &["size key"]));
    chart.fit_layout();
    Ok((chart, series))
}

/// A host's average-linkage (UPGMA) clustering of `n` items under the
/// distance `d`, as a tree in pre-order: each node's parent row
/// (`TREE_ROOT` for the root), its merge height (leaves 0) and the leaf
/// order, item indices in the order the tree's leaves are visited.
struct Clustering {
    parent: Vec<u32>,
    height: Vec<f32>,
    leaves: Vec<u32>,
}

fn cluster(n: usize, d: impl Fn(usize, usize) -> f64) -> Clustering {
    // Nodes 0..n are the items; each merge adds a node with two children.
    let mut children: Vec<Option<(usize, usize)>> = vec![None; n];
    let mut height = vec![0.0f64; n];
    let mut size = vec![1usize; n];
    let mut active: Vec<usize> = (0..n).collect();
    let mut dist: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| d(i, j)).collect()).collect();
    while active.len() > 1 {
        let (mut a, mut b, mut best) = (0, 1, f64::INFINITY);
        for i in 0..active.len() {
            for j in i + 1..active.len() {
                let v = dist[active[i]][active[j]];
                if v < best {
                    (a, b, best) = (i, j, v);
                }
            }
        }
        let (x, y) = (active[a], active[b]);
        let node = children.len();
        children.push(Some((x, y)));
        height.push(best / 2.0);
        size.push(size[x] + size[y]);
        let row: Vec<f64> = (0..node)
            .map(|k| {
                (dist[x][k] * size[x] as f64 + dist[y][k] * size[y] as f64)
                    / (size[x] + size[y]) as f64
            })
            .collect();
        for (k, v) in row.iter().enumerate() {
            dist[k].push(*v);
        }
        dist.push(row);
        dist[node].push(0.0);
        active.remove(b);
        active[a] = node;
    }
    // Pre-order: each node after its parent, the first child's subtree
    // before the second's.
    let mut out = Clustering {
        parent: Vec::new(),
        height: Vec::new(),
        leaves: Vec::new(),
    };
    let mut stack = vec![(active[0], renderer::TREE_ROOT)];
    while let Some((node, parent)) = stack.pop() {
        let row = out.parent.len() as u32;
        out.parent.push(parent);
        out.height.push(height[node] as f32);
        match children[node] {
            Some((first, second)) => {
                stack.push((second, row));
                stack.push((first, row));
            }
            None => out.leaves.push(node as u32),
        }
    }
    out
}

/// A dendrogram over the leaves of the axis it shares with the matrix,
/// its depth along the other axis.
fn dendrogram(id: &str, tree: &str, height: &str, depth: TreeAxis) -> SeriesConfig {
    let (x, y) = match depth {
        TreeAxis::X => (height, tree),
        _ => (tree, height),
    };
    SeriesConfig::new(
        id,
        x,
        y,
        DataRenderType::Tree(
            TreeSeries::new(
                DataLineStyleConfig::new()
                    .with_line_style(renderer::line::LineStylePreset::Solid)
                    .with_line_color(Color::from_rgb8(50, 50, 60))
                    .with_line_width(1.2)
                    .with_fill(None),
            )
            .with_depth_axis(depth),
        ),
    )
}

/// A docked track with no decorations of its own: its plot is the whole
/// frame, its value axis `0..max` (inverted when `inverted`).
fn bare_track(
    parent: CellRef,
    side: DockSide,
    thickness: f32,
    gap: f32,
    max: f64,
    inverted: bool,
    series: &str,
) -> Subplot {
    let mut config = renderer::default::default_config();
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    for axis in [
        &mut config.bottom_x,
        &mut config.top_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = renderer::config::TickVisibility::None;
        axis.minor_count = 0;
    }
    let value = if matches!(side, DockSide::Left | DockSide::Right) {
        &mut config.bottom_x
    } else {
        &mut config.left_y
    };
    value.min = 0.0;
    value.max = max;
    value.inverted = inverted;
    Subplot::docked(config, parent, side, thickness)
        .with_dock(Some(TrackDock::new(parent, side, thickness).with_gap(gap)))
        .with_series(vec![series.into()])
}

const HEAT_GENES: usize = 30;
const HEAT_SAMPLES: usize = 16;

/// Registers the clustered heatmap's columns and trees and returns its
/// chart and series: a dense tile matrix of z-scores, the host's gene and
/// sample clusterings as dendrograms in docked tracks, and the sample
/// groups as a strip under the sample tree.
fn clustered_heatmap(r: &mut Renderer) -> Result<(Chart, Vec<SeriesConfig>)> {
    let mut rng = Rng(0x00c1_a55e_d0_4ea7);
    // Samples 0..8 are tumours, 8..16 normal tissue; every other sample is
    // from batch B. Genes fall into three modules: up in tumours, down in
    // tumours, and up in batch B.
    let tumour = |s: usize| s < HEAT_SAMPLES / 2;
    let batch_b = |s: usize| s % 2 == 1;
    let mut z = vec![[0f64; HEAT_SAMPLES]; HEAT_GENES];
    for (g, row) in z.iter_mut().enumerate() {
        for (s, v) in row.iter_mut().enumerate() {
            let signal = match g % 3 {
                0 if tumour(s) => 1.6,
                1 if !tumour(s) => 1.4,
                2 if batch_b(s) => 1.0,
                _ => 0.0,
            };
            *v = signal + 0.8 * (rng.unit() - 0.5) * 2.0;
        }
        // The host's z-score per gene.
        let mean = row.iter().sum::<f64>() / HEAT_SAMPLES as f64;
        let sd = (row.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / HEAT_SAMPLES as f64)
            .sqrt()
            .max(1e-9);
        for v in row.iter_mut() {
            *v = (*v - mean) / sd;
        }
    }
    let euclid = |a: &[f64], b: &[f64]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).powi(2))
            .sum::<f64>()
            .sqrt()
    };
    let genes = cluster(HEAT_GENES, |i, j| euclid(&z[i], &z[j]));
    let columns: Vec<[f64; HEAT_GENES]> = (0..HEAT_SAMPLES)
        .map(|s| std::array::from_fn(|g| z[g][s]))
        .collect();
    let samples = cluster(HEAT_SAMPLES, |i, j| euclid(&columns[i], &columns[j]));
    // The matrix in gene-major order, as the host holds it: entry
    // `g * HEAT_SAMPLES + s` is gene `g` in sample `s`.
    let values: Vec<f32> = z.iter().flatten().map(|&v| v as f32).collect();
    r.add_column("heat.z", &values)?;
    r.upsert_tree(
        "heat.gene.tree",
        &renderer::TreeSource {
            parent: &genes.parent,
        },
    )?;
    r.add_column("heat.gene.height", &genes.height)?;
    r.upsert_tree(
        "heat.sample.tree",
        &renderer::TreeSource {
            parent: &samples.parent,
        },
    )?;
    r.add_column("heat.sample.height", &samples.height)?;
    let group: Vec<u32> = (0..HEAT_SAMPLES as u32).collect();
    let tissue: Vec<u32> = (0..HEAT_SAMPLES).map(|s| u32::from(!tumour(s))).collect();
    let batch: Vec<u32> = (0..HEAT_SAMPLES).map(|s| u32::from(batch_b(s))).collect();
    r.add_column("heat.strip.sample", &group)?;
    r.add_column("heat.strip.row", &vec![0u32; HEAT_SAMPLES])?;
    r.add_column("heat.strip.tissue", &tissue)?;
    r.add_column("heat.strip.batch", &batch)?;
    let strip = |id: &str, glyph: &str, colors: [(&str, Color); 2]| {
        SeriesConfig::new(
            id,
            "heat.strip.sample",
            "heat.strip.row",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(
                    colors
                        .iter()
                        .map(|&(name, color)| TileGlyph::new(name, color))
                        .collect::<Vec<_>>(),
                )
                .with_glyph_column(Some(glyph.into()))
                .with_cell_gap([1.0, 0.0]),
            ),
        )
    };
    let series = vec![
        SeriesConfig::new(
            "expression",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![TileGlyph::new(
                    "z-score",
                    Color::from_rgb8(90, 90, 90),
                )])
                .with_dense_columns(Some(HEAT_SAMPLES as u32))
                .with_color_map(Some(PointColorMap::new("heat.z"))),
            ),
        ),
        dendrogram(
            "gene tree",
            "heat.gene.tree",
            "heat.gene.height",
            TreeAxis::X,
        ),
        dendrogram(
            "sample tree",
            "heat.sample.tree",
            "heat.sample.height",
            TreeAxis::Y,
        ),
        strip(
            "tissue",
            "heat.strip.tissue",
            [
                ("Tumour", Color::from_rgb8(200, 80, 60)),
                ("Normal", Color::from_rgb8(90, 160, 110)),
            ],
        ),
        strip(
            "batch",
            "heat.strip.batch",
            [
                ("Batch A", Color::from_rgb8(120, 120, 200)),
                ("Batch B", Color::from_rgb8(230, 190, 80)),
            ],
        ),
    ];
    let gene_names: Vec<String> = (0..HEAT_GENES)
        .map(|g| format!("Gene {:02}", g + 1))
        .collect();
    let sample_names: Vec<String> = (0..HEAT_SAMPLES)
        .map(|s| {
            if tumour(s) {
                format!("T{}", s + 1)
            } else {
                format!("N{}", s + 1 - HEAT_SAMPLES / 2)
            }
        })
        .collect();
    let mut chart = Chart::sized(900, 860).with_title("Clustered expression of 30 genes");
    {
        let config = chart.config_mut();
        config.bottom_x.categories = Some(categories(&sample_names));
        // Each tree's leaves in slot order place the matrix's columns and
        // rows under and beside them (slot 0 is the left column and the
        // bottom row).
        config.bottom_x.category_order = Some(samples.leaves.clone().into());
        config.bottom_x.tick = renderer::config::TickVisibility::None;
        config.left_y.categories = Some(categories(&gene_names));
        config.left_y.category_order = Some(genes.leaves.clone().into());
        config.left_y.tick = renderer::config::TickVisibility::None;
        config.left_y.label_style.font_size = 12.0;
        // The tracks frame the matrix: no axis lines past them.
        for axis in [
            &mut config.bottom_x,
            &mut config.top_x,
            &mut config.left_y,
            &mut config.right_y,
        ] {
            axis.line_visible = false;
            axis.tick = renderer::config::TickVisibility::None;
        }
        config.bottom_x.label_style.font_size = 12.0;
        config.grid.show_major_x = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_x = false;
        config.grid.show_minor_y = false;
        config.legend.visible = true;
        config.legend.content = RichText::plain("", Color::BLACK, 13.0, "");
        for (name, color) in [
            ("Tumour", Color::from_rgb8(200, 80, 60)),
            ("Normal", Color::from_rgb8(90, 160, 110)),
            ("Batch A", Color::from_rgb8(120, 120, 200)),
            ("Batch B", Color::from_rgb8(230, 190, 80)),
        ] {
            glyph_entry(&mut config.legend.content, &TileGlyph::new(name, color));
        }
        let mut bar = renderer::default::default_colorbar_options();
        // Blue for low, red for high (ColorBrewer RdBu, from its blue end).
        bar.colormap = ColorMap::Custom {
            stops: vec![
                Color::from_rgb8(33, 102, 172),
                Color::from_rgb8(103, 169, 207),
                Color::from_rgb8(247, 247, 247),
                Color::from_rgb8(239, 138, 98),
                Color::from_rgb8(178, 24, 43),
            ],
        };
        bar.axis.min = -2.5;
        bar.axis.max = 2.5;
        config.colorbar = Some(bar);
        let gene_top = f64::from(genes.height[0]);
        let sample_top = f64::from(samples.height[0]);
        let subplots = &mut config.subplots;
        subplots.push(bare_track(
            CellRef::Parent,
            DockSide::Left,
            110.0,
            4.0,
            gene_top,
            true,
            "gene tree",
        ));
        subplots.push(bare_track(
            CellRef::Parent,
            DockSide::Top,
            14.0,
            3.0,
            1.0,
            false,
            "tissue",
        ));
        subplots.push(bare_track(
            CellRef::Parent,
            DockSide::Top,
            14.0,
            2.0,
            1.0,
            false,
            "batch",
        ));
        subplots.push(bare_track(
            CellRef::Parent,
            DockSide::Top,
            90.0,
            4.0,
            sample_top,
            false,
            "sample tree",
        ));
        for strip in [1, 2] {
            subplots[strip].config.left_y.categories = Some(categories(&[""]));
        }
    }
    let mut chart = chart.with_colorbar_title("z-score").with_x_title("Sample");
    styled::legend_row_under_x_title(&mut chart, 1.5);
    Ok((chart, series))
}

/// The 20 amino acids in one-letter code, coloured by property class in
/// the manner of the ClustalX scheme: hydrophobic blue, positive red,
/// negative magenta, polar green, glycine orange, proline yellow,
/// aromatic cyan, cysteine pink.
const RESIDUES: [(char, [u8; 3]); 20] = [
    ('A', [128, 160, 240]),
    ('I', [128, 160, 240]),
    ('L', [128, 160, 240]),
    ('M', [128, 160, 240]),
    ('V', [128, 160, 240]),
    ('F', [128, 160, 240]),
    ('W', [128, 160, 240]),
    ('K', [240, 21, 5]),
    ('R', [240, 21, 5]),
    ('D', [192, 72, 192]),
    ('E', [192, 72, 192]),
    ('N', [21, 192, 21]),
    ('Q', [21, 192, 21]),
    ('S', [21, 192, 21]),
    ('T', [21, 192, 21]),
    ('G', [240, 144, 72]),
    ('P', [192, 192, 0]),
    ('H', [21, 164, 164]),
    ('Y', [21, 164, 164]),
    ('C', [240, 128, 128]),
];

const MSA_ROWS: usize = 24;
const MSA_COLUMNS: usize = 120;

/// Registers the alignment's columns and returns its chart and series: a
/// dense tile matrix of residue codes, one glyph per amino acid and gaps
/// left empty, their letters over them, with the host's conservation score over it in a docked
/// track.
fn alignment(r: &mut Renderer) -> Result<(Chart, Vec<SeriesConfig>)> {
    let mut rng = Rng(0x0a11_9e0c_0de5);
    // A synthetic protein family: an ancestor, each sequence a copy with
    // substitutions (rarer in three conserved blocks) and a few gaps.
    let ancestor: Vec<u32> = (0..MSA_COLUMNS)
        .map(|_| (rng.unit() * 20.0) as u32 % 20)
        .collect();
    let conserved =
        |c: usize| (20..34).contains(&c) || (58..70).contains(&c) || (95..104).contains(&c);
    const GAP: u32 = RESIDUES.len() as u32;
    let mut codes = Vec::with_capacity(MSA_ROWS * MSA_COLUMNS);
    for row in 0..MSA_ROWS {
        // Each sequence's gaps: one run in a variable region, by row.
        let gap_start = 40 + (row * 7) % 14;
        let gap_len = if row % 3 == 0 { 3 + row % 4 } else { 0 };
        for (c, &residue) in ancestor.iter().enumerate() {
            let code = if (gap_start..gap_start + gap_len).contains(&c) || (c < 3 && row % 5 == 1) {
                GAP
            } else if rng.unit() < if conserved(c) { 0.05 } else { 0.45 } {
                (rng.unit() * 20.0) as u32 % 20
            } else {
                residue
            };
            codes.push(code);
        }
    }
    // The host's conservation: the share of non-gap residues that are the
    // column's most common one.
    let conservation: Vec<f32> = (0..MSA_COLUMNS)
        .map(|c| {
            let mut tally = [0u32; 20];
            for row in 0..MSA_ROWS {
                let code = codes[row * MSA_COLUMNS + c];
                if code < GAP {
                    tally[code as usize] += 1;
                }
            }
            let present: u32 = tally.iter().sum();
            let top = tally.iter().copied().max().unwrap_or(0);
            if present == 0 {
                0.0
            } else {
                top as f32 / present as f32
            }
        })
        .collect();
    r.add_column("msa.residue", &codes)?;
    r.add_column(
        "msa.position",
        &(0..MSA_COLUMNS).map(|c| c as f32).collect::<Vec<_>>(),
    )?;
    r.add_column("msa.conservation", &conservation)?;
    let ink = Color::from_rgb8(70, 70, 80);
    let series = vec![
        SeriesConfig::new(
            "alignment",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(
                    RESIDUES
                        .iter()
                        .map(|&(letter, [r, g, b])| {
                            TileGlyph::new(letter.to_string(), Color::from_rgb8(r, g, b))
                        })
                        .collect::<Vec<_>>(),
                )
                // A gap's code is past the table: it draws nothing.
                .with_glyph_column(Some("msa.residue".into()))
                .with_dense_columns(Some(MSA_COLUMNS as u32))
                .with_background(Some(Color::from_rgb8(245, 245, 245))),
            ),
        ),
        // The residue letters over the colours: a second view of the same
        // code column, so nothing is copied. Each letter is hidden where
        // its cell is too small to read.
        SeriesConfig::new(
            "residues",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(
                    RESIDUES
                        .iter()
                        .map(|&(letter, _)| {
                            TileGlyph::new(letter.to_string(), Color::from_rgb8(25, 25, 35))
                                .with_shape(TileShape::Letter(letter))
                                .with_bounds([0.15, 0.2, 0.85, 0.8])
                        })
                        .collect::<Vec<_>>(),
                )
                .with_glyph_column(Some("msa.residue".into()))
                .with_dense_columns(Some(MSA_COLUMNS as u32)),
            ),
        ),
        SeriesConfig::new(
            "conservation",
            "msa.position",
            "msa.conservation",
            DataRenderType::Xy(XySeries::line(
                DataLineStyleConfig::new()
                    .with_line_color(ink)
                    .with_line_width(1.0)
                    .with_interpolation(renderer::data_config::LineInterpolation::StepMid)
                    .with_fill(Some(renderer::data_config::LineFill::ToBaseline(0.0)))
                    .with_fill_color(Some(Color::from_rgb8(150, 150, 165))),
            )),
        ),
    ];
    let names: Vec<String> = (0..MSA_ROWS)
        .map(|row| format!("seq{:02}", row + 1))
        .collect();
    let mut chart = Chart::sized(1300, 620)
        .with_title("Alignment of 24 sequences of a protein family")
        .with_x_title("Alignment column");
    {
        let config = chart.config_mut();
        // Columns on a numeric axis (cell p spans p - 0.5..p + 0.5),
        // labelled from 1.
        config.bottom_x.min = -0.5;
        config.bottom_x.max = MSA_COLUMNS as f64 - 0.5;
        config.bottom_x.major_spacing = 10.0;
        config.bottom_x.minor_count = 0;
        config.bottom_x.unit = Some(renderer::config::AxisUnit::new(1.0, 1.0));
        // The first sequence on top: slot 0, the bottom row, holds the
        // last.
        config.left_y.categories = Some(categories(&names));
        config.left_y.category_order = Some((0..MSA_ROWS as u32).rev().collect::<Vec<_>>().into());
        config.left_y.tick = renderer::config::TickVisibility::None;
        config.left_y.label_style.font_size = 11.0;
        config.grid.show_major_x = false;
        config.grid.show_major_y = false;
        config.grid.show_minor_x = false;
        config.grid.show_minor_y = false;
        config.legend.visible = false;
        let mut track = bar_track(
            CellRef::Parent,
            DockSide::Top,
            70.0,
            6.0,
            1.0,
            0.5,
            false,
            "Cons.",
            "conservation",
        );
        track.config.set_bar_groups(None);
        config.subplots.push(track);
    }
    chart.fit_layout();
    Ok((chart, series))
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
    let (chart, series) = oncoprint(&mut r)?;
    save(&mut r, &chart, &series, &out.join("gallery-oncoprint.png"))?;
    let (chart, series) = upset(&mut r)?;
    save(&mut r, &chart, &series, &out.join("gallery-upset.png"))?;
    let (chart, series) = dot_plot(&mut r)?;
    save(&mut r, &chart, &series, &out.join("gallery-dotplot.png"))?;
    let (chart, series) = clustered_heatmap(&mut r)?;
    save(
        &mut r,
        &chart,
        &series,
        &out.join("gallery-clustered-heatmap.png"),
    )?;
    let (chart, series) = alignment(&mut r)?;
    save(&mut r, &chart, &series, &out.join("gallery-msa.png"))?;
    Ok(())
}

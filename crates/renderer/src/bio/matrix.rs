//! Charts of the tile matrix series (#648) and the parts docked to it: an
//! oncoprint, an UpSet plot (#660), a single-cell dot plot (#654), a
//! clustered heat map (#659) and a multiple sequence alignment (#672).
//!
//! Each builder names the host's columns: the entries' cells and codes,
//! the marginal counts, the clusterings and the scores are the host's
//! (rule 1). The builder chooses the axes, the glyphs, the tracks and the
//! legend. A sort or a dendrogram's leaf order is a category order on the
//! axis, so no column is touched or copied.

use std::sync::Arc;

#[cfg(feature = "hierarchy")]
use super::Class;
use super::{BioChart, INK, check, facts, finish};
use crate::SelectionGeometry;
use crate::config::{AxisScale, Category, TickVisibility};
use crate::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarMode, CategoryBarStyle, PointColorMap,
    ScatterShape, TileGlyph, TileMatrixSeries, TileShape, TileSizeMap, XySeries,
};
use crate::legend::{SYMBOL_FIELD_EM, append_legend_entry_rich, scatter_shape_char};
use crate::text::{RichSegment, RichText};
use crate::{
    CategoryBarSeries, CellRef, Chart, Color, ColorMap, ColumnId, Config, DataLineStyleConfig,
    DataRenderType, DockSide, Material, Renderer, Result, SeriesConfig, Subplot, TrackDock,
};

/// Categories named by `labels`, in order.
fn categories(labels: &[String]) -> Arc<[Category]> {
    labels
        .iter()
        .enumerate()
        .map(|(i, label)| Category::new(format!("c{i}"), label.as_str()))
        .collect::<Vec<_>>()
        .into()
}

/// The category order `order`, or none.
fn order(order: &Option<Vec<u32>>) -> Option<Arc<[u32]>> {
    order.as_deref().map(Arc::from)
}

/// A step of 1, 2 or 5 times a power of ten near `span / 2`, for a value
/// axis of a track.
fn step(span: f64) -> f64 {
    if !(span > 0.0) || !span.is_finite() {
        return 1.0;
    }
    let raw = span / 2.0;
    let power = 10f64.powf(raw.log10().floor());
    let m = raw / power;
    power
        * if m < 1.5 {
            1.0
        } else if m < 3.5 {
            2.0
        } else if m < 7.5 {
            5.0
        } else {
            10.0
        }
}

/// `max` rounded up to a whole number of `step`s, at least one.
fn rounded_max(max: f64, step: f64) -> f64 {
    ((max / step).ceil() * step).max(step)
}

/// The largest finite value of column `id`, 1 when it has none above 0.
fn max_of(r: &Renderer, id: &str) -> Result<f64> {
    Ok(facts(r, id)?
        .range
        .map_or(1.0, |(_, hi)| if hi > 0.0 { hi } else { 1.0 }))
}

/// A legend entry whose symbol is `glyph`'s shape in its colour.
fn glyph_entry(content: &mut RichText, glyph: &TileGlyph) {
    let mark = match &glyph.shape {
        TileShape::Marker(shape) => scatter_shape_char(shape),
        _ => '■',
    };
    append_legend_entry_rich(
        content,
        vec![RichSegment::fielded(
            mark,
            SYMBOL_FIELD_EM,
            Some(glyph.color),
        )],
        glyph.name.chars().map(RichSegment::plain).collect(),
    );
}

/// A legend of one entry per glyph of `glyphs`, in one row under the x
/// axis title.
fn glyph_legend<'a>(chart: &mut Chart, glyphs: impl IntoIterator<Item = &'a TileGlyph>) {
    let config = chart.config_mut();
    config.legend.visible = true;
    config.legend.content = RichText::plain("", Color::BLACK, 13.0, "");
    for glyph in glyphs {
        glyph_entry(&mut config.legend.content, glyph);
    }
    if config.legend.content.segments.is_empty() {
        config.legend.visible = false;
        return;
    }
    // One row: the entries' line breaks become gaps.
    for segment in &mut config.legend.content.segments {
        if segment.text == '\n' {
            *segment = RichSegment::fielded(' ', 1.5, None);
        }
    }
    config.legend.corner = crate::config::LegendCorner::BottomLeft;
    config.legend.offset_x = 0.0;
    config.legend.offset_y = 0.0;
    // Placed under the x axis title, centred on the plot.
    chart.fit_layout();
    let measure = crate::CpuTextMeasure::for_style(&chart.config().draw_style);
    let config = chart.config();
    let title = crate::AxisTitleElement {
        side: crate::layout::Side::Bottom,
    }
    .bounds(config, &measure);
    let boxed = crate::LegendElement.bounds(config, &measure);
    if let (Ok(plot), Some(boxed)) = (config.data_area(), boxed) {
        let below = title.map_or(plot.y as f32 + plot.height as f32 + 30.0, |t| {
            t.y + t.height
        });
        let offset_x = plot.x as f32 + (plot.width as f32 - boxed.width) * 0.5 - boxed.x;
        let offset_y = below + 10.0 - boxed.y;
        let legend = &mut chart.config_mut().legend;
        legend.offset_x = offset_x.round();
        legend.offset_y = offset_y.round();
    }
}

/// The gaps between cells, `[x, y]` pixels: `wanted`, or a quarter of
/// the cell where `count` cells leave less than four times it, so a dense
/// matrix keeps its cells (`count` is `[columns, rows]`). Read from the
/// plot after a layout fit; the gap is appearance only.
fn cell_gap(chart: &mut Chart, count: [usize; 2], wanted: [f32; 2]) -> [f32; 2] {
    chart.fit_layout();
    let Ok(plot) = chart.config().data_area() else {
        return [0.0, 0.0];
    };
    let fit = |extent: f64, n: usize, want: f32| {
        let pitch = (extent / n.max(1) as f64) as f32;
        want.min(pitch * 0.25)
    };
    [
        fit(plot.width as f64, count[0], wanted[0]),
        fit(plot.height as f64, count[1], wanted[1]),
    ]
}

/// A track's thickness: `design` pixels, or `fraction` of the chart's
/// `extent` where that is less (at least 16), so a small chart keeps room
/// for its plot.
fn thick(extent: u32, design: f32, fraction: f32) -> f32 {
    design.min((extent as f32 * fraction).max(16.0))
}

/// A frame with no grid, no ticks on the categorical axes and no legend.
fn bare(config: &mut Config) {
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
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

/// A track of category bars docked to `side` of `parent` (#647),
/// `thickness` pixels thick and `gap` from it, values `0..max` in steps of
/// `spacing` across it, drawing `series`. The shared axis is linked, so
/// its categories and order come from the parent.
#[allow(clippy::too_many_arguments)]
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
    let titled = Chart::new(crate::default::default_config());
    let titled = if horizontal {
        titled.with_x_title(title)
    } else {
        titled.with_y_title(title)
    };
    let mut config: Config = titled.config().clone();
    bare(&mut config);
    config.chart_title.visible = false;
    for axis in [
        &mut config.bottom_x,
        &mut config.top_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.minor_count = 0;
    }
    config.top_x.tick = TickVisibility::None;
    config.right_y.tick = TickVisibility::None;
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
    shared.tick = TickVisibility::None;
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

/// A docked track with no decorations of its own: its plot is the whole
/// frame, its value axis `0..max` (inverted when `inverted`).
#[cfg(feature = "hierarchy")]
fn bare_track(
    parent: CellRef,
    side: DockSide,
    thickness: f32,
    gap: f32,
    max: f64,
    inverted: bool,
    series: &str,
) -> Subplot {
    let mut config = crate::default::default_config();
    bare(&mut config);
    config.chart_title.visible = false;
    for axis in [
        &mut config.bottom_x,
        &mut config.top_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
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

/// A strip of one cell per category, docked along a matrix's shared axis,
/// with its `name` (none when empty) beside it, on the side the matrix
/// names its rows: right of a strip over or under the matrix.
#[cfg(feature = "hierarchy")]
fn strip_track(parent: CellRef, side: DockSide, gap: f32, series: &str, name: &str) -> Subplot {
    let mut config = crate::default::default_config();
    bare(&mut config);
    config.chart_title.visible = false;
    for axis in [
        &mut config.bottom_x,
        &mut config.top_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
        axis.minor_count = 0;
    }
    // The strip's own axis has one category, the row the cells stand in.
    let own = if matches!(side, DockSide::Left | DockSide::Right) {
        &mut config.bottom_x
    } else {
        &mut config.left_y
    };
    own.categories = Some(categories(&[String::new()]));
    if !name.is_empty() {
        let named = if matches!(side, DockSide::Left | DockSide::Right) {
            &mut config.top_x
        } else {
            &mut config.right_y
        };
        named.categories = Some(categories(&[name.to_owned()]));
        named.label_style.visible = true;
        named.label_style.label_visible = true;
        named.label_style.font_size = 12.0;
    }
    Subplot::docked(config, parent, side, 14.0)
        .with_dock(Some(TrackDock::new(parent, side, 14.0).with_gap(gap)))
        .with_series(vec![series.into()])
}

/// Bars beside a matrix: each bar's category index along the matrix's
/// shared axis and its value, both the host's.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct MarginBars {
    /// The category index of each bar (a sample, a gene, a set).
    pub position: ColumnId,
    /// Each bar's value, such as altered genes per sample.
    pub value: ColumnId,
    /// The title of the bars' value axis; empty for none.
    pub title: String,
}

impl MarginBars {
    pub fn new(position: impl Into<ColumnId>, value: impl Into<ColumnId>) -> Self {
        Self {
            position: position.into(),
            value: value.into(),
            title: String::new(),
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
}

/// A track of `bars` docked to `side` of `parent`, its value range the
/// bars' own.
fn margin(
    r: &Renderer,
    bars: &MarginBars,
    id: &str,
    parent: CellRef,
    side: DockSide,
    thickness: f32,
    inverted: bool,
) -> Result<(Subplot, SeriesConfig)> {
    check(r, [bars.position.as_str()])?;
    let max = max_of(r, &bars.value)?;
    let spacing = step(max);
    let (x, y) = if matches!(side, DockSide::Left | DockSide::Right) {
        (bars.value.as_str(), bars.position.as_str())
    } else {
        (bars.position.as_str(), bars.value.as_str())
    };
    let gray = Color::from_rgb8(110, 110, 120);
    Ok((
        bar_track(
            parent,
            side,
            thickness,
            6.0,
            rounded_max(max, spacing),
            spacing,
            inverted,
            &bars.title,
            id,
        ),
        flat_bars(id, x, y, gray),
    ))
}

/// Amplification, deep deletion, missense, truncating and fusion, codes 0
/// to 4 of an oncoprint's alteration column.
pub fn alteration_glyphs() -> Vec<TileGlyph> {
    let middle = [0.0, 1.0 / 3.0, 1.0, 2.0 / 3.0];
    vec![
        TileGlyph::new("Amplification", Color::from_rgb8(214, 39, 40)),
        TileGlyph::new("Deep deletion", Color::from_rgb8(31, 90, 180)),
        TileGlyph::new("Missense", Color::from_rgb8(44, 160, 44)).with_bounds(middle),
        TileGlyph::new("Truncating", Color::from_rgb8(20, 20, 20)).with_bounds(middle),
        TileGlyph::new("Fusion", Color::from_rgb8(148, 60, 170))
            .with_shape(TileShape::Marker(ScatterShape::TriangleFilled))
            .with_bounds([0.2, 0.2, 0.8, 0.8]),
    ]
}

/// An oncoprint: one cell per gene and sample, a glyph per alteration
/// (two alterations of one gene in one sample draw in one cell), the
/// host's counts as bars over the matrix and beside it.
///
/// The host's sorts are category orders: an entry keeps its sample and
/// gene index, and `sample_order` / `gene_order` place them (slot 0 is the
/// left column and the bottom row), so a new sort re-uploads nothing.
///
/// ```no_run
/// # fn f(r: &mut renderer::Renderer) -> renderer::Result<()> {
/// # let (sample, gene, code) = (vec![0u32], vec![0u32], vec![2u32]);
/// r.add_column("sample", &sample)?;
/// r.add_column("gene", &gene)?;
/// r.add_column("alteration", &code)?; // 0 amplification ... 4 fusion
/// let (chart, series) = renderer::bio::Oncoprint::new(
///     "sample",
///     "gene",
///     "alteration",
///     vec!["S1".into()],
///     vec!["TP53".into()],
/// )
/// .build(r, 1200, 520)?;
/// # Ok(()) }
/// ```
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Oncoprint {
    /// The sample index of each alteration.
    pub sample: ColumnId,
    /// The gene index of each alteration.
    pub gene: ColumnId,
    /// The alteration code of each entry, an index into `alterations`.
    pub alteration: ColumnId,
    /// The samples' names, by index.
    pub samples: Vec<String>,
    /// The genes' names, by index, such as `TP53  42%`.
    pub genes: Vec<String>,
    /// The host's sample sort: slot `s` (from the left) draws sample
    /// `sample_order[s]`. `None` keeps index order.
    pub sample_order: Option<Vec<u32>>,
    /// The host's gene sort: slot `s` (from the bottom) draws gene
    /// `gene_order[s]`. `None` keeps index order.
    pub gene_order: Option<Vec<u32>>,
    /// The glyph of each alteration code; [`alteration_glyphs`] by default.
    pub alterations: Vec<TileGlyph>,
    /// Bars over the matrix, by sample (such as altered genes).
    pub sample_bars: Option<MarginBars>,
    /// Bars right of the matrix, by gene (such as altered samples, %).
    pub gene_bars: Option<MarginBars>,
    /// Whether the sample names are drawn under the matrix.
    pub sample_labels: bool,
    pub title: String,
}

impl Default for Oncoprint {
    fn default() -> Self {
        Self::new("", "", "", Vec::new(), Vec::new())
    }
}

impl Oncoprint {
    pub fn new(
        sample: impl Into<ColumnId>,
        gene: impl Into<ColumnId>,
        alteration: impl Into<ColumnId>,
        samples: Vec<String>,
        genes: Vec<String>,
    ) -> Self {
        Self {
            sample: sample.into(),
            gene: gene.into(),
            alteration: alteration.into(),
            samples,
            genes,
            sample_order: None,
            gene_order: None,
            alterations: alteration_glyphs(),
            sample_bars: None,
            gene_bars: None,
            sample_labels: false,
            title: "Oncoprint".into(),
        }
    }

    pub fn with_orders(mut self, samples: Option<Vec<u32>>, genes: Option<Vec<u32>>) -> Self {
        self.sample_order = samples;
        self.gene_order = genes;
        self
    }

    pub fn with_alterations(mut self, alterations: Vec<TileGlyph>) -> Self {
        self.alterations = alterations;
        self
    }

    pub fn with_bars(mut self, samples: Option<MarginBars>, genes: Option<MarginBars>) -> Self {
        self.sample_bars = samples;
        self.gene_bars = genes;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        check(
            r,
            [
                self.sample.as_str(),
                self.gene.as_str(),
                self.alteration.as_str(),
            ],
        )?;
        let mut series = Vec::with_capacity(3);
        let mut chart = Chart::sized(width, height)
            .with_title(&self.title)
            .with_x_title("Samples");
        {
            let config = chart.config_mut();
            bare(config);
            config.bottom_x.categories = Some(categories(&self.samples));
            config.bottom_x.category_order = order(&self.sample_order);
            config.bottom_x.label_style.visible = self.sample_labels;
            config.bottom_x.tick = TickVisibility::None;
            config.left_y.categories = Some(categories(&self.genes));
            config.left_y.category_order = order(&self.gene_order);
            config.left_y.tick = TickVisibility::None;
        }
        if let Some(bars) = &self.sample_bars {
            let (track, bars) = margin(
                r,
                bars,
                "sample bars",
                CellRef::Parent,
                DockSide::Top,
                thick(height, 70.0, 0.14),
                false,
            )?;
            chart.config_mut().subplots.push(track);
            series.push(bars);
        }
        if let Some(bars) = &self.gene_bars {
            let (track, bars) = margin(
                r,
                bars,
                "gene bars",
                CellRef::Parent,
                DockSide::Right,
                thick(width, 110.0, 0.11),
                false,
            )?;
            chart.config_mut().subplots.push(track);
            series.push(bars);
        }
        glyph_legend(&mut chart, &self.alterations);
        let gap = cell_gap(
            &mut chart,
            [self.samples.len(), self.genes.len()],
            [1.5, 3.0],
        );
        series.insert(
            0,
            SeriesConfig::new(
                "alterations",
                self.sample.as_str(),
                self.gene.as_str(),
                DataRenderType::TileMatrix(
                    TileMatrixSeries::new(self.alterations.clone())
                        .with_glyph_column(Some(self.alteration.clone()))
                        .with_background(Some(Color::from_rgb8(222, 222, 222)))
                        .with_cell_gap(gap),
                ),
            ),
        );
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// An UpSet plot: the size of each set intersection as bars over the
/// membership matrix (a dot per set and intersection, filled where the set
/// is a member), a connector joining each intersection's members, and the
/// set sizes as bars left of the matrix.
///
/// The host counts the intersections and sorts them: `position` and
/// `size` give each intersection's column and size, `column`, `set` and
/// `member` one dot per set and intersection (member 1 where the set is
/// in it).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct UpSet {
    /// Each intersection's column index.
    pub position: ColumnId,
    /// Each intersection's size.
    pub size: ColumnId,
    /// The column index of each dot.
    pub column: ColumnId,
    /// The set index of each dot.
    pub set: ColumnId,
    /// 1 where the set is a member of the intersection, 0 elsewhere.
    pub member: ColumnId,
    /// The sets' names, by index (slot 0 is the bottom row).
    pub sets: Vec<String>,
    /// The connectors: x and y of each segment's ends, NaN between
    /// segments (the host joins each intersection's lowest and highest
    /// member).
    pub connectors: Option<(ColumnId, ColumnId)>,
    /// The set sizes, by set index.
    pub set_sizes: Option<MarginBars>,
    pub title: String,
}

impl UpSet {
    pub fn new(
        position: impl Into<ColumnId>,
        size: impl Into<ColumnId>,
        column: impl Into<ColumnId>,
        set: impl Into<ColumnId>,
        member: impl Into<ColumnId>,
        sets: Vec<String>,
    ) -> Self {
        Self {
            position: position.into(),
            size: size.into(),
            column: column.into(),
            set: set.into(),
            member: member.into(),
            sets,
            connectors: None,
            set_sizes: None,
            title: "Intersections".into(),
        }
    }

    pub fn with_connectors(mut self, x: impl Into<ColumnId>, y: impl Into<ColumnId>) -> Self {
        self.connectors = Some((x.into(), y.into()));
        self
    }

    pub fn with_set_sizes(mut self, bars: Option<MarginBars>) -> Self {
        self.set_sizes = bars;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        check(
            r,
            [
                self.position.as_str(),
                self.column.as_str(),
                self.set.as_str(),
                self.member.as_str(),
            ],
        )?;
        let count = facts(r, &self.position)?.len;
        let max = max_of(r, &self.size)?;
        let ink = Color::from_rgb8(40, 40, 48);
        let dot = |name: &str, color| {
            TileGlyph::new(name, color)
                .with_shape(TileShape::Marker(ScatterShape::CircleFilled))
                .with_bounds([0.22, 0.22, 0.78, 0.78])
        };
        let mut series = vec![
            SeriesConfig::category_bars(
                "intersections",
                self.position.as_str(),
                self.size.as_str(),
            )
            .color(ink),
            SeriesConfig::new(
                "membership",
                self.column.as_str(),
                self.set.as_str(),
                DataRenderType::TileMatrix(
                    TileMatrixSeries::new(vec![
                        dot("Not in set", Color::from_rgb8(215, 215, 215)),
                        dot("In set", ink),
                    ])
                    .with_glyph_column(Some(self.member.clone())),
                ),
            ),
        ];
        let mut matrix_series = vec!["membership"];
        if let Some((x, y)) = &self.connectors {
            check(r, [x.as_str(), y.as_str()])?;
            series.push(SeriesConfig::new(
                "connectors",
                x.as_str(),
                y.as_str(),
                DataRenderType::Xy(XySeries::line(
                    DataLineStyleConfig::new()
                        .with_line_color(ink)
                        .with_line_width(3.0),
                )),
            ));
            matrix_series.push("connectors");
        }
        // The intersections are numbered from 1, in the host's order.
        let labels: Vec<String> = (1..=count).map(|i| i.to_string()).collect();
        // The matrix gets 38% of the height, and at least a row per set
        // and its labels while the bars keep 40%.
        let rows = self.sets.len() as f64 * 14.0 + 70.0;
        let lower = (f64::from(height) * 0.38)
            .max(rows)
            .min(f64::from(height) * 0.6);
        let top = height.saturating_sub(lower.round() as u32);
        let spacing = step(max);
        let mut chart = Chart::placed(0, 0, width, top)
            .with_title(&self.title)
            .with_y_title("Intersection size");
        {
            let config = chart.config_mut();
            config.bottom_x.categories = Some(categories(&labels));
            config.bottom_x.label_style.visible = false;
            config.legend.visible = false;
            config.grid.show_major_x = false;
            config.grid.show_minor_x = false;
            config.grid.show_minor_y = false;
            config.set_bar_groups(Some(BarGroups::new().with_group_width(0.6)));
        }
        chart.set_y_range(0.0, rounded_max(max * 1.05, spacing));
        chart.config_mut().left_y.major_spacing = spacing;
        let mut matrix =
            Chart::placed(0, top, width, height.saturating_sub(top)).with_x_title("Intersection");
        {
            let config = matrix.config_mut();
            bare(config);
            config.bottom_x.categories = Some(categories(&labels));
            config.left_y.categories = Some(categories(&self.sets));
            config.left_y.tick = TickVisibility::None;
            config.bottom_x.tick = TickVisibility::None;
        }
        let mut cell = Subplot::new(matrix.config().clone(), &matrix_series);
        cell.link_x = Some(CellRef::Parent);
        cell.text_scale = crate::SubplotTextScale::Fixed;
        chart.config_mut().subplots.push(cell);
        if let Some(bars) = &self.set_sizes {
            let (track, bars) = margin(
                r,
                bars,
                "set sizes",
                CellRef::Subplot(0),
                DockSide::Left,
                thick(width, 150.0, 0.16),
                true,
            )?;
            chart.config_mut().subplots.push(track);
            series.push(bars);
        }
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// A dot plot of marker genes in cell groups: a dot per gene and group,
/// sized by the fraction of cells expressing the gene and coloured by its
/// mean expression, both the host's, with the colour bar and an optional
/// size key.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct DotPlot {
    /// The gene index of each dot.
    pub gene: ColumnId,
    /// The group (cell type, cluster) index of each dot.
    pub group: ColumnId,
    /// The fraction of the group's cells expressing the gene, 0..1.
    pub fraction: ColumnId,
    /// The mean expression of the gene in the group.
    pub mean: ColumnId,
    /// The genes' names, by index.
    pub genes: Vec<String>,
    /// The groups' names, by index.
    pub groups: Vec<String>,
    /// A key of dots of known fractions, one per column of a strip under
    /// the plot: `fraction` holds each key dot's fraction and `labels`
    /// names them. The host registers it (its values are data).
    pub key: Option<SizeKey>,
    pub title: String,
}

/// The dots of a dot plot's size key: their column index and fraction.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct SizeKey {
    pub column: ColumnId,
    /// A column of zeros as long as `column`: the key's one row.
    pub row: ColumnId,
    pub fraction: ColumnId,
    /// The key's column names, such as `25%`.
    pub labels: Vec<String>,
}

impl DotPlot {
    pub fn new(
        gene: impl Into<ColumnId>,
        group: impl Into<ColumnId>,
        fraction: impl Into<ColumnId>,
        mean: impl Into<ColumnId>,
        genes: Vec<String>,
        groups: Vec<String>,
    ) -> Self {
        Self {
            gene: gene.into(),
            group: group.into(),
            fraction: fraction.into(),
            mean: mean.into(),
            genes,
            groups,
            key: None,
            title: "Marker genes".into(),
        }
    }

    pub fn with_key(mut self, key: Option<SizeKey>) -> Self {
        self.key = key;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        check(
            r,
            [
                self.gene.as_str(),
                self.group.as_str(),
                self.fraction.as_str(),
            ],
        )?;
        let (lo, hi) = facts(r, &self.mean)?.range.unwrap_or((0.0, 1.0));
        let (lo, hi) = (lo.min(0.0), if hi > lo { hi } else { lo + 1.0 });
        let circle = |name: &str| {
            TileGlyph::new(name, Color::from_rgb8(90, 90, 90))
                .with_shape(TileShape::Marker(ScatterShape::CircleFilled))
                .with_bounds([0.06, 0.06, 0.94, 0.94])
        };
        let size = |column: &str| TileSizeMap::new(column, 0.0, 1.0, 0.08, 1.0);
        let mut series = vec![SeriesConfig::new(
            "expression",
            self.gene.as_str(),
            self.group.as_str(),
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![circle("Gene")])
                    .with_color_map(Some(PointColorMap::new(self.mean.as_str())))
                    .with_size_map(Some(size(&self.fraction))),
            ),
        )];
        // The key takes a fifth of the height, at least room for its dots,
        // labels and title.
        let main = if self.key.is_some() {
            let key = (f64::from(height) * 0.2)
                .max(110.0)
                .min(f64::from(height) * 0.45);
            height.saturating_sub(key.round() as u32)
        } else {
            height
        };
        let mut chart = Chart::placed(0, 0, width, main)
            .with_title(&self.title)
            .with_x_title("Gene");
        {
            let config = chart.config_mut();
            bare(config);
            config.bottom_x.categories = Some(categories(&self.genes));
            config.left_y.categories = Some(categories(&self.groups));
            let mut bar = crate::default::default_colorbar_options();
            bar.colormap = ColorMap::Viridis;
            crate::chart::apply_colorbar_range(&mut bar.axis, lo, hi, &AxisScale::Linear);
            config.colorbar = Some(bar);
        }
        let mut chart = chart.with_colorbar_title("Mean expression");
        if let Some(key) = &self.key {
            check(
                r,
                [key.column.as_str(), key.row.as_str(), key.fraction.as_str()],
            )?;
            series.push(SeriesConfig::new(
                "size key",
                key.column.as_str(),
                key.row.as_str(),
                DataRenderType::TileMatrix(
                    TileMatrixSeries::new(vec![circle("Fraction")])
                        .with_size_map(Some(size(&key.fraction))),
                ),
            ));
            let key_width = (width / 3).max(200).min(width);
            let mut panel = Chart::placed(
                width - key_width,
                main,
                key_width,
                height.saturating_sub(main),
            )
            .with_x_title("Fraction of cells expressing");
            {
                let config = panel.config_mut();
                bare(config);
                config.bottom_x.categories = Some(categories(&key.labels));
                config.left_y.categories = Some(categories(&[String::new()]));
                config.left_y.label_style.visible = false;
                config.left_y.tick = TickVisibility::None;
                config.bottom_x.tick = TickVisibility::None;
            }
            let mut cell = Subplot::new(panel.config().clone(), &["size key"]);
            cell.text_scale = crate::SubplotTextScale::Fixed;
            chart.config_mut().subplots.push(cell);
        }
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// A host's clustering along one axis of a heat map: a tree column
/// (`Renderer::upsert_tree`), each node's merge height, and the leaf order
/// the tree visits (category indices, slot 0 first: the left column or the
/// bottom row). The builder checks the height column; the tree is checked
/// where every tree series is, when the chart is registered or exported.
#[cfg(feature = "hierarchy")]
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Clustering {
    pub tree: ColumnId,
    pub height: ColumnId,
    pub leaves: Vec<u32>,
}

/// A strip of one cell per sample over a heat map, coloured by the host's
/// class of each sample (tissue, batch).
#[cfg(feature = "hierarchy")]
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct SampleStrip {
    /// The sample index of each cell.
    pub sample: ColumnId,
    /// A column of zeros as long as `sample`: the strip's one row.
    pub row: ColumnId,
    /// The class code of each cell, an index into `classes`.
    pub class: ColumnId,
    pub classes: Vec<Class>,
    /// The strip's name (such as "Tissue" or "Batch"), drawn beside it on
    /// the side of the row names; empty for none.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "String::is_empty"))]
    pub name: String,
}

/// A clustered heat map: the host's values (such as z-scores) as a dense
/// tile matrix, the host's clusterings of the rows and the columns as
/// dendrograms beside and over it, and sample strips. The matrix stays in
/// the host's row-major order: the trees' leaf orders place its rows and
/// columns.
#[cfg(feature = "hierarchy")]
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct ClusteredHeatmap {
    /// The values, row-major: entry `row * columns.len() + column`.
    pub values: ColumnId,
    /// The rows' names (genes), by index.
    pub rows: Vec<String>,
    /// The columns' names (samples), by index.
    pub columns: Vec<String>,
    /// The rows' clustering, drawn left of the matrix.
    pub row_tree: Option<Clustering>,
    /// The columns' clustering, drawn over the matrix.
    pub column_tree: Option<Clustering>,
    /// Class strips over the matrix, under the column tree.
    pub strips: Vec<SampleStrip>,
    /// The colour bar's title, such as `z-score`.
    pub value_title: String,
    pub title: String,
}

#[cfg(feature = "hierarchy")]
impl ClusteredHeatmap {
    pub fn new(values: impl Into<ColumnId>, rows: Vec<String>, columns: Vec<String>) -> Self {
        Self {
            values: values.into(),
            rows,
            columns,
            row_tree: None,
            column_tree: None,
            strips: Vec::new(),
            value_title: "z-score".into(),
            title: "Clustered heat map".into(),
        }
    }

    pub fn with_trees(mut self, rows: Option<Clustering>, columns: Option<Clustering>) -> Self {
        self.row_tree = rows;
        self.column_tree = columns;
        self
    }

    pub fn with_strips(mut self, strips: Vec<SampleStrip>) -> Self {
        self.strips = strips;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let values = facts(r, &self.values)?;
        let columns = u32::try_from(self.columns.len()).unwrap_or(u32::MAX);
        // Symmetric around 0, so 0 is the map's middle colour.
        let reach = values
            .range
            .map_or(1.0, |(lo, hi)| lo.abs().max(hi.abs()))
            .max(f64::MIN_POSITIVE);
        let mut series = vec![SeriesConfig::new(
            "values",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![TileGlyph::new(
                    self.value_title.as_str(),
                    Color::from_rgb8(90, 90, 90),
                )])
                .with_dense_columns(Some(columns))
                .with_color_map(Some(PointColorMap::new(self.values.as_str()))),
            ),
        )];
        let mut chart = Chart::sized(width, height).with_title(&self.title);
        let mut strip_glyphs: Vec<TileGlyph> = Vec::new();
        let strip_gap = cell_gap(&mut chart, [self.columns.len(), 1], [1.0, 0.0]);
        {
            let config = chart.config_mut();
            bare(config);
            config.bottom_x.categories = Some(categories(&self.columns));
            config.left_y.categories = Some(categories(&self.rows));
            config.bottom_x.category_order = self
                .column_tree
                .as_ref()
                .map(|t| Arc::from(t.leaves.as_slice()));
            config.left_y.category_order = self
                .row_tree
                .as_ref()
                .map(|t| Arc::from(t.leaves.as_slice()));
            // The row names stand right of their rows, on the side the row
            // tree leaves free (the tree is docked left, between the plot
            // and the left axis' labels): the right axis names the same
            // rows in the same order.
            config.right_y.categories = config.left_y.categories.clone();
            config.right_y.category_order = config.left_y.category_order.clone();
            config.right_y.label_style.label_visible = true;
            config.left_y.label_style.label_visible = false;
            for axis in [
                &mut config.bottom_x,
                &mut config.top_x,
                &mut config.left_y,
                &mut config.right_y,
            ] {
                axis.line_visible = false;
                axis.tick = TickVisibility::None;
            }
            config.right_y.label_style.font_size = 12.0;
            config.bottom_x.label_style.font_size = 12.0;
            let mut bar = crate::default::default_colorbar_options();
            // Blue for low, red for high (ColorBrewer RdBu, from its blue
            // end).
            bar.colormap = ColorMap::Custom {
                stops: vec![
                    Color::from_rgb8(33, 102, 172),
                    Color::from_rgb8(103, 169, 207),
                    Color::from_rgb8(247, 247, 247),
                    Color::from_rgb8(239, 138, 98),
                    Color::from_rgb8(178, 24, 43),
                ],
            };
            crate::chart::apply_colorbar_range(&mut bar.axis, -reach, reach, &AxisScale::Linear);
            config.colorbar = Some(bar);
        }
        let tree = |id: &str, tree: &str, height: &str, depth| {
            SeriesConfig::new(
                id,
                if matches!(depth, crate::hierarchy::TreeAxis::X) {
                    height
                } else {
                    tree
                },
                if matches!(depth, crate::hierarchy::TreeAxis::X) {
                    tree
                } else {
                    height
                },
                DataRenderType::Tree(
                    crate::hierarchy::TreeSeries::new(
                        DataLineStyleConfig::new()
                            .with_line_color(Color::from_rgb8(50, 50, 60))
                            .with_line_width(1.2)
                            .with_fill(None),
                    )
                    .with_depth_axis(depth),
                ),
            )
        };
        if let Some(clustering) = &self.row_tree {
            let top = max_of(r, &clustering.height)?;
            series.push(tree(
                "row tree",
                &clustering.tree,
                &clustering.height,
                crate::hierarchy::TreeAxis::X,
            ));
            chart.config_mut().subplots.push(bare_track(
                CellRef::Parent,
                DockSide::Left,
                thick(width, 110.0, 0.14),
                4.0,
                top,
                true,
                "row tree",
            ));
        }
        for (i, strip) in self.strips.iter().enumerate() {
            check(
                r,
                [
                    strip.sample.as_str(),
                    strip.row.as_str(),
                    strip.class.as_str(),
                ],
            )?;
            let id = format!("strip {}", i + 1);
            let glyphs: Vec<TileGlyph> = strip
                .classes
                .iter()
                .map(|c| TileGlyph::new(c.label.as_str(), c.color))
                .collect();
            strip_glyphs.extend(glyphs.iter().cloned());
            series.push(SeriesConfig::new(
                id.as_str(),
                strip.sample.as_str(),
                strip.row.as_str(),
                DataRenderType::TileMatrix(
                    TileMatrixSeries::new(glyphs)
                        .with_glyph_column(Some(strip.class.clone()))
                        .with_cell_gap(strip_gap),
                ),
            ));
            chart.config_mut().subplots.push(strip_track(
                CellRef::Parent,
                DockSide::Top,
                if i == 0 { 3.0 } else { 2.0 },
                &id,
                &strip.name,
            ));
        }
        if let Some(clustering) = &self.column_tree {
            let top = max_of(r, &clustering.height)?;
            series.push(tree(
                "column tree",
                &clustering.tree,
                &clustering.height,
                crate::hierarchy::TreeAxis::Y,
            ));
            chart.config_mut().subplots.push(bare_track(
                CellRef::Parent,
                DockSide::Top,
                thick(height, 90.0, 0.12),
                4.0,
                top,
                false,
                "column tree",
            ));
        }
        let mut chart = chart.with_colorbar_title(&self.value_title);
        if strip_glyphs.is_empty() {
            chart.config_mut().legend.visible = false;
        } else {
            glyph_legend(&mut chart, &strip_glyphs);
        }
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// A residue of a sequence alignment's alphabet: its letter and colour.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Residue {
    pub letter: char,
    pub color: Color,
}

/// The 20 amino acids, coloured by property class after the ClustalX
/// scheme: hydrophobic blue, positive red, negative magenta, polar green,
/// glycine orange, proline yellow, aromatic cyan, cysteine pink. Code `k`
/// of a residue column is the `k`-th letter of `AILMVFWKRDENQSTGPHYC`.
pub fn amino_acids() -> Vec<Residue> {
    const TABLE: [(char, [u8; 3]); 20] = [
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
    TABLE
        .iter()
        .map(|&(letter, [r, g, b])| Residue {
            letter,
            color: Color::from_rgb8(r, g, b),
        })
        .collect()
}

/// A multiple sequence alignment: one row per sequence, one column per
/// alignment position, each cell coloured by its residue with the letter
/// over it (hidden where the cell is too small to read), gaps left empty
/// (a gap's code is past the alphabet), and the host's conservation score
/// over it in a docked track.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Msa {
    /// The residue codes, row-major: entry `row * positions + column`.
    pub residues: ColumnId,
    /// The sequences' names, the first drawn on top.
    pub names: Vec<String>,
    /// The alphabet the codes index; [`amino_acids`] by default.
    pub alphabet: Vec<Residue>,
    /// The conservation score per position: each position's index (from
    /// 0) and its score, the host's.
    pub conservation: Option<(ColumnId, ColumnId)>,
    pub title: String,
}

impl Default for Msa {
    fn default() -> Self {
        Self::new("", Vec::new())
    }
}

impl Msa {
    pub fn new(residues: impl Into<ColumnId>, names: Vec<String>) -> Self {
        Self {
            residues: residues.into(),
            names,
            alphabet: amino_acids(),
            conservation: None,
            title: "Sequence alignment".into(),
        }
    }

    pub fn with_alphabet(mut self, alphabet: Vec<Residue>) -> Self {
        self.alphabet = alphabet;
        self
    }

    pub fn with_conservation(
        mut self,
        position: impl Into<ColumnId>,
        score: impl Into<ColumnId>,
    ) -> Self {
        self.conservation = Some((position.into(), score.into()));
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let len = facts(r, &self.residues)?.len;
        let rows = self.names.len().max(1) as u64;
        let positions = len.div_ceil(rows);
        let dense = u32::try_from(positions.max(1)).unwrap_or(u32::MAX);
        let fill: Vec<TileGlyph> = self
            .alphabet
            .iter()
            .map(|residue| TileGlyph::new(residue.letter.to_string(), residue.color))
            .collect();
        let letters: Vec<TileGlyph> = self
            .alphabet
            .iter()
            .map(|residue| {
                TileGlyph::new(residue.letter.to_string(), Color::from_rgb8(25, 25, 35))
                    .with_shape(TileShape::Letter(residue.letter))
                    .with_bounds([0.15, 0.2, 0.85, 0.8])
            })
            .collect();
        let mut series = vec![
            SeriesConfig::new(
                "alignment",
                "",
                "",
                DataRenderType::TileMatrix(
                    TileMatrixSeries::new(fill)
                        .with_glyph_column(Some(self.residues.clone()))
                        .with_dense_columns(Some(dense))
                        .with_background(Some(Color::from_rgb8(245, 245, 245))),
                ),
            ),
            // The letters over the colours: a second view of the same code
            // column, so nothing is copied.
            SeriesConfig::new(
                "residues",
                "",
                "",
                DataRenderType::TileMatrix(
                    TileMatrixSeries::new(letters)
                        .with_glyph_column(Some(self.residues.clone()))
                        .with_dense_columns(Some(dense)),
                ),
            ),
        ];
        let mut chart = Chart::sized(width, height)
            .with_title(&self.title)
            .with_x_title("Alignment column");
        {
            let config = chart.config_mut();
            bare(config);
            // Columns on a numeric axis (cell p spans p - 0.5..p + 0.5),
            // labelled from 1.
            config.bottom_x.min = -0.5;
            config.bottom_x.max = positions as f64 - 0.5;
            config.bottom_x.major_spacing = step(positions as f64 * 0.2);
            config.bottom_x.minor_count = 0;
            config.bottom_x.unit = Some(crate::config::AxisUnit::new(1.0, 1.0));
            // The first sequence on top: slot 0, the bottom row, holds the
            // last.
            config.left_y.categories = Some(categories(&self.names));
            config.left_y.category_order = Some(
                (0..self.names.len() as u32)
                    .rev()
                    .collect::<Vec<_>>()
                    .into(),
            );
            config.left_y.tick = TickVisibility::None;
            config.left_y.label_style.font_size = 11.0;
        }
        if let Some((position, score)) = &self.conservation {
            check(r, [position.as_str()])?;
            let max = max_of(r, score)?;
            series.push(SeriesConfig::new(
                "conservation",
                position.as_str(),
                score.as_str(),
                DataRenderType::Xy(XySeries::line(
                    DataLineStyleConfig::new()
                        .with_line_color(INK)
                        .with_line_width(1.0)
                        .with_interpolation(crate::data_config::LineInterpolation::StepMid)
                        .with_fill(Some(crate::data_config::LineFill::ToBaseline(0.0)))
                        .with_fill_color(Some(Color::from_rgb8(150, 150, 165))),
                )),
            ));
            let spacing = step(max);
            let mut track = bar_track(
                CellRef::Parent,
                DockSide::Top,
                thick(height, 70.0, 0.18),
                6.0,
                rounded_max(max, spacing),
                spacing,
                false,
                "Cons.",
                "conservation",
            );
            track.config.set_bar_groups(None);
            chart.config_mut().subplots.push(track);
        }
        finish(&mut chart);
        Ok((chart, series))
    }
}

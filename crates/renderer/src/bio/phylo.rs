//! A phylogeny with annotation tracks (#664): the host's tree at its
//! nodes' depths (a date or a branch length), the tip names past the
//! deepest tip with dotted leaders, a strip coloured by each tip's class
//! and bars of a value per tip docked beside it; or the same tree on a
//! polar chart, the tips round the rim.
//!
//! The host computes every value read as data: the topology, each node's
//! depth, the tip order, the classes and the values. The renderer lays the
//! tree out (leaf `r` of the pre-order input in slot `r`), so the tracks
//! line up through the leaf order they share.

use std::sync::Arc;

use super::{BioChart, Class, check, facts, finish};
use crate::config::{Category, TickVisibility};
use crate::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarMode, DataLineStyleConfig, LineInterpolation,
    TileGlyph, TileMatrixSeries,
};
use crate::format::{LabelFormat, TimestampLabelFormat, TimestampLabelMode};
use crate::hierarchy::{TreeAxis, TreeColors, TreeSeries};
use crate::{
    CategoryBarSeries, CellRef, Chart, Color, ColumnId, Config, DataRenderType, DockSide, Renderer,
    Result, SeriesConfig, Subplot,
};

/// A value per tip as bars beside the tree: the tip's slot (`0..tips`)
/// and its value.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct TipBars {
    pub slot: ColumnId,
    pub value: ColumnId,
    pub title: String,
}

/// A phylogeny.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Phylogeny {
    /// The tree (`Renderer::upsert_tree`).
    pub tree: ColumnId,
    /// Each node's depth: a date (seconds since 1970 with `dates`) or a
    /// distance from the root.
    pub depth: ColumnId,
    /// The tip names, in leaf order; drawn only where each gets 5 px.
    pub tips: Vec<String>,
    /// Each node's class code, colouring its branch through `classes`.
    pub node_class: Option<ColumnId>,
    /// Each tip's class code, as a strip beside the tips.
    pub tip_class: Option<ColumnId>,
    pub classes: Vec<Class>,
    pub bars: Option<TipBars>,
    /// Nodes whose clades draw as wedges.
    pub collapsed: Vec<u32>,
    /// Label the depth axis with calendar dates.
    pub dates: bool,
    /// Round a polar chart, the depth along the radius.
    pub circular: bool,
    pub depth_title: String,
    pub title: String,
}

impl Phylogeny {
    pub fn new(tree: impl Into<ColumnId>, depth: impl Into<ColumnId>, tips: Vec<String>) -> Self {
        Self {
            tree: tree.into(),
            depth: depth.into(),
            tips,
            ..Self::default()
        }
    }

    pub fn with_classes(
        mut self,
        node_class: Option<ColumnId>,
        tip_class: Option<ColumnId>,
        classes: Vec<Class>,
    ) -> Self {
        self.node_class = node_class;
        self.tip_class = tip_class;
        self.classes = classes;
        self
    }

    pub fn with_bars(mut self, bars: Option<TipBars>) -> Self {
        self.bars = bars;
        self
    }

    pub fn with_collapsed(mut self, collapsed: Vec<u32>) -> Self {
        self.collapsed = collapsed;
        self
    }

    pub fn with_dates(mut self, dates: bool) -> Self {
        self.dates = dates;
        self
    }

    pub fn with_circular(mut self, circular: bool) -> Self {
        self.circular = circular;
        self
    }

    pub fn with_titles(mut self, title: impl Into<String>, depth: impl Into<String>) -> Self {
        self.title = title.into();
        self.depth_title = depth.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let (lo, hi) = facts(r, &self.depth)?.range.unwrap_or((0.0, 1.0));
        let span = if hi > lo { hi - lo } else { 1.0 };
        let names: Arc<[Category]> = self
            .tips
            .iter()
            .enumerate()
            .map(|(i, label)| Category::new(format!("t{i}"), label.as_str()))
            .collect();
        let colors: Option<TreeColors> = match &self.node_class {
            Some(column) if !self.classes.is_empty() => {
                check(r, [column.as_str()])?;
                let table: Arc<[Color]> = self.classes.iter().map(|c| c.color).collect();
                Some(TreeColors::new(table, column.clone()))
            }
            _ => None,
        };
        let collapsed = (!self.collapsed.is_empty()).then(|| Arc::from(self.collapsed.as_slice()));
        let edges = DataLineStyleConfig::new()
            .with_line_color(super::INK)
            .with_line_width(1.6)
            .with_fill(None)
            .with_interpolation(LineInterpolation::Linear);
        let leaders = edges
            .clone()
            .with_line_style(crate::line::LineStylePreset::Dot)
            .with_line_color(Color::from_rgb8(150, 152, 160))
            .with_line_width(1.0);
        let mut tree = TreeSeries::new(edges)
            .with_collapsed(collapsed)
            .with_node_colors(colors)
            .with_tip_leaders(Some(leaders));
        let mut chart = Chart::sized(width, height).with_title(&self.title);
        // Tip names small enough that one fits each slot.
        // Names are drawn only when each gets at least 5 px: denser trees
        // would pile them over one another and the tracks.
        let around = if self.circular {
            std::f64::consts::PI * f64::from(width.min(height)) * 0.7
        } else {
            f64::from(height) * 0.8
        };
        let slot_px = around / self.tips.len().max(1) as f64;
        let font = (slot_px * 0.85).clamp(6.0, 12.0) as f32;
        let names_fit = slot_px >= 5.0;
        let mut series = Vec::new();
        if self.circular {
            tree = tree.with_depth_axis(TreeAxis::Y);
            {
                let config = chart.config_mut();
                config.bottom_x.categories = Some(names);
                config.bottom_x.label_style.font_size = font;
                config.bottom_x.label_style.label_visible = names_fit;
                config.bottom_x.tick = TickVisibility::None;
                config.bottom_x.min = 0.0;
                config.bottom_x.max = self.tips.len() as f64;
                config.grid.show_major_x = false;
                config.grid.show_minor_x = false;
                config.grid.show_minor_y = false;
                config.set_polar(Some(
                    crate::PolarOptions::new()
                        .with_interpolation(crate::PolarInterpolation::Arc { pieces: 16 }),
                ));
                if self.dates {
                    date_labels(&mut config.left_y);
                }
                config.left_y.label_style.font_size = 10.0;
            }
            chart.set_y_range(lo - span * 0.04, hi);
            series.push(SeriesConfig::new(
                "tree",
                self.tree.as_str(),
                self.depth.as_str(),
                DataRenderType::Tree(tree),
            ));
        } else {
            chart = chart.with_x_title(&self.depth_title);
            // Room past the deepest tip for the names.
            chart.set_x_range(lo - span * 0.04, hi + span * 0.12);
            {
                let config = chart.config_mut();
                config.left_y.categories = Some(names.clone());
                config.left_y.label_style.label_visible = false;
                config.left_y.tick = TickVisibility::None;
                config.grid.show_major_y = false;
                config.grid.show_minor_x = false;
                config.grid.show_minor_y = false;
                if self.dates {
                    date_labels(&mut config.bottom_x);
                }
                // The names on the right axis, its line moved to the
                // deepest tip.
                let (min, max) = (config.left_y.min, config.left_y.max);
                let axis = &mut config.right_y;
                axis.categories = Some(names);
                axis.min = min;
                axis.max = max;
                axis.label_style.font_size = font;
                axis.tick = TickVisibility::None;
                axis.label_style.visible = true;
                axis.label_style.label_visible = names_fit;
                axis.line_visible = false;
                axis.cross_at = Some(hi);
                axis.label_place = crate::config::AxisPlace::Line;
            }
            series.push(SeriesConfig::new(
                "tree",
                self.depth.as_str(),
                self.tree.as_str(),
                DataRenderType::Tree(tree),
            ));
            let scale = (f64::from(width) / 1100.0).clamp(0.3, 1.5) as f32;
            if let Some(class) = &self.tip_class {
                check(r, [class.as_str()])?;
                let glyphs: Vec<TileGlyph> = self
                    .classes
                    .iter()
                    .map(|c| TileGlyph::new(c.label.as_str(), c.color))
                    .collect();
                let mut strip = bare();
                strip.bottom_x.categories = Some(Arc::from([Category::new("class", "")]));
                strip.bottom_x.label_style.visible = false;
                let mut cell =
                    Subplot::docked(strip, CellRef::Parent, DockSide::Right, thick(22.0 * scale))
                        .with_series(vec!["tip class".into()]);
                if let Some(dock) = cell.dock.as_mut() {
                    dock.gap = 6.0 * scale;
                }
                cell.text_scale = crate::SubplotTextScale::Fixed;
                chart.config_mut().subplots.push(cell);
                series.push(SeriesConfig::new(
                    "tip class",
                    "",
                    "",
                    DataRenderType::TileMatrix(
                        TileMatrixSeries::new(glyphs)
                            .with_glyph_column(Some(class.clone()))
                            .with_dense_columns(Some(1))
                            // A 1 px gap between tips while a tip's row is at
                            // least 4 px; denser rows would be all gap.
                            .with_cell_gap([0.0, if slot_px >= 4.0 { 1.0 } else { 0.0 }]),
                    ),
                ));
            }
            if let Some(bars) = &self.bars {
                check(r, [bars.slot.as_str()])?;
                let most = facts(r, &bars.value)?
                    .range
                    .map_or(1.0, |(_, hi)| hi.max(0.0));
                let mut config = bare();
                config.bottom_x.tick = crate::default::default_config().bottom_x.tick;
                config.bottom_x.min = 0.0;
                config.bottom_x.max = if most > 0.0 { most * 1.05 } else { 1.0 };
                config.bottom_x.label_style.visible = true;
                config.bottom_x.out_margin = 24.0;
                config.set_bar_groups(Some(
                    BarGroups::new()
                        .with_mode(CategoryBarMode::Grouped)
                        .with_direction(CategoryBarDirection::Horizontal)
                        .with_group_width(0.7),
                ));
                let mut sub = Chart::new(config);
                if !bars.title.is_empty() {
                    sub = sub.with_x_title(&bars.title);
                }
                let mut cell = Subplot::docked(
                    sub.config().clone(),
                    CellRef::Parent,
                    DockSide::Right,
                    thick(110.0 * scale),
                )
                .with_series(vec!["tip bars".into()]);
                if let Some(dock) = cell.dock.as_mut() {
                    dock.gap = 10.0 * scale;
                }
                cell.text_scale = crate::SubplotTextScale::Fixed;
                chart.config_mut().subplots.push(cell);
                series.push(SeriesConfig::new(
                    "tip bars",
                    bars.value.as_str(),
                    bars.slot.as_str(),
                    DataRenderType::CategoryBars(CategoryBarSeries::new(Color::from_rgb8(
                        120, 120, 132,
                    ))),
                ));
            }
        }
        // The circular layout draws no tip strip, so tip classes alone
        // give it no legend.
        let legend = self.node_class.is_some() || (self.tip_class.is_some() && !self.circular);
        if legend {
            for class in &self.classes {
                chart = chart.with_legend_swatch(&class.label, class.color);
            }
            chart.config_mut().legend.corner = crate::legend::LegendCorner::BottomLeft;
        }
        chart.config_mut().legend.visible = legend && !self.classes.is_empty();
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// A track thickness of at least 16 px, as the matrix builders keep: twice
/// `TrackDock::MIN_THICKNESS`, so a document drawn at half its size (a
/// display scale down to 0.5) still holds a valid track.
fn thick(px: f32) -> f32 {
    px.max(2.0 * crate::TrackDock::MIN_THICKNESS)
}

/// Calendar labels on `axis`.
fn date_labels(axis: &mut crate::config::AxisOptions) {
    axis.label_style.format = LabelFormat::Timestamp(
        TimestampLabelFormat::new().with_label(TimestampLabelMode::Pattern("%b %Y".into())),
    );
}

/// A track frame: no grid, ticks, legend or bands but what it adds.
fn bare() -> Config {
    let mut config = crate::default::default_config();
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.left_y.label_style.visible = false;
    for axis in [
        &mut config.left_y,
        &mut config.right_y,
        &mut config.top_x,
        &mut config.bottom_x,
    ] {
        axis.tick = TickVisibility::None;
        axis.out_margin = 0.0;
    }
    config
}

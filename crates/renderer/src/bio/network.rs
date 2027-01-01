//! A pathway or interaction network (#669): the host's node layout as a
//! scatter series, coloured and sized by host columns, and its
//! interactions as edge series that name it, so each edge reads its two
//! end points from the node columns by row and is cut at their markers.
//!
//! The host computes every value read as data: the layout, the values
//! that colour and size the nodes and the edge rows.

use super::{BioChart, NamedPoint, check, facts, finish, padded};
use crate::data_config::ScatterShape;
use crate::{
    Anchor, Annotation, Chart, Color, ColorMap, ColumnId, DataRenderType, EdgeHead, EdgeSeries,
    NoteAlign, Renderer, Result, SeriesConfig,
};

/// One kind of interaction: its edges' source and target node rows, how
/// they end, and their colour and width.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct EdgeGroup {
    pub label: String,
    pub source: ColumnId,
    pub target: ColumnId,
    pub head: EdgeHead,
    pub color: Color,
    pub width: f32,
}

impl Default for EdgeGroup {
    fn default() -> Self {
        Self::new("", "", "", EdgeHead::None)
    }
}

impl EdgeGroup {
    pub fn new(
        label: impl Into<String>,
        source: impl Into<ColumnId>,
        target: impl Into<ColumnId>,
        head: EdgeHead,
    ) -> Self {
        Self {
            label: label.into(),
            source: source.into(),
            target: target.into(),
            head,
            color: Color::from_rgb8(40, 40, 48),
            width: 1.6,
        }
    }

    pub fn with_style(mut self, color: Color, width: f32) -> Self {
        self.color = color;
        self.width = width;
        self
    }
}

/// A network: nodes at the host's layout, edges between them by kind.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct PathwayNetwork {
    pub x: ColumnId,
    pub y: ColumnId,
    /// Colours each node through a blue-white-red scale symmetric about 0,
    /// such as a fold change, titled `color_title`.
    pub color: Option<ColumnId>,
    pub color_title: String,
    /// Sizes each node, such as by its partner count.
    pub size: Option<ColumnId>,
    pub edges: Vec<EdgeGroup>,
    /// Names placed just above their nodes.
    pub names: Vec<NamedPoint>,
    pub title: String,
}

impl PathwayNetwork {
    pub fn new(x: impl Into<ColumnId>, y: impl Into<ColumnId>, edges: Vec<EdgeGroup>) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
            edges,
            ..Self::default()
        }
    }

    pub fn with_color(mut self, color: Option<ColumnId>, title: impl Into<String>) -> Self {
        self.color = color;
        self.color_title = title.into();
        self
    }

    pub fn with_size(mut self, size: Option<ColumnId>) -> Self {
        self.size = size;
        self
    }

    pub fn with_names(mut self, names: Vec<NamedPoint>) -> Self {
        self.names = names;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let x = padded(facts(r, &self.x)?.range, 0.05, (0.0, 1.0));
        let y = padded(facts(r, &self.y)?.range, 0.08, (0.0, 1.0));
        let nodes = facts(r, &self.x)?.len;
        let mut series = Vec::with_capacity(self.edges.len() + 1);
        for (k, group) in self.edges.iter().enumerate() {
            check(r, [group.source.as_str(), group.target.as_str()])?;
            let mut style = EdgeSeries::new("nodes", group.color, group.width)
                .with_head(group.head)
                .with_gap_px(2.0);
            if group.head == EdgeHead::Bar {
                style = style.with_head_size(3.0, 11.0);
            }
            series.push(
                SeriesConfig::new(
                    format!("edges {k}"),
                    group.source.as_str(),
                    group.target.as_str(),
                    DataRenderType::Edges(style),
                )
                .label(group.label.as_str()),
            );
        }
        // Smaller markers as the network grows, so a large one stays legible.
        let base = (14.0 - (nodes.max(1) as f32).log10() * 3.0).clamp(2.0, 10.0);
        let mut node = SeriesConfig::scatter("nodes", self.x.as_str(), self.y.as_str())
            .marker(ScatterShape::CircleFilled, base)
            .label("nodes");
        let mut chart = Chart::sized(width, height).with_title(&self.title);
        if let Some(color) = &self.color {
            let reach = facts(r, color)?
                .range
                .map_or(1.0, |(lo, hi)| lo.abs().max(hi.abs()))
                .max(f64::MIN_POSITIVE);
            node = node.color_by(color.as_str());
            let mut bar = crate::default::default_colorbar_options();
            bar.colormap = ColorMap::Custom {
                stops: vec![
                    Color::from_rgb8(33, 102, 172),
                    Color::from_rgb8(247, 247, 247),
                    Color::from_rgb8(178, 24, 43),
                ],
            };
            crate::chart::apply_colorbar_range(
                &mut bar.axis,
                -reach,
                reach,
                &crate::config::AxisScale::Linear,
            );
            chart.config_mut().colorbar = Some(bar);
            chart = chart.with_colorbar_title(&self.color_title);
        }
        if let Some(size) = &self.size {
            let (lo, hi) = facts(r, size)?.range.unwrap_or((0.0, 1.0));
            let hi = if hi > lo { hi } else { lo + 1.0 };
            node = node.size_by(size.as_str(), [lo, hi], [base * 0.9, base * 1.9]);
        }
        series.push(node);
        chart.set_x_range(x.0, x.1);
        chart.set_y_range(y.0, y.1);
        let lift = (y.1 - y.0) * 0.045;
        let ink = Color::from_rgb8(25, 25, 30);
        {
            let config = chart.config_mut();
            config.legend.visible = false;
            config.grid.show_major_x = false;
            config.grid.show_major_y = false;
            config.grid.show_minor_x = false;
            config.grid.show_minor_y = false;
            for axis in [
                &mut config.bottom_x,
                &mut config.left_y,
                &mut config.top_x,
                &mut config.right_y,
            ] {
                axis.label_style.visible = false;
                axis.tick = crate::config::TickVisibility::None;
                axis.line_visible = false;
            }
            config.annotations.items = self
                .names
                .iter()
                .map(|n| {
                    Annotation::text(
                        Anchor::Data {
                            x: n.x,
                            y: n.y + lift,
                        },
                        &n.name,
                        ink,
                        12.0,
                    )
                    .with_align(NoteAlign::Center)
                })
                .collect();
        }
        finish(&mut chart);
        Ok((chart, series))
    }
}

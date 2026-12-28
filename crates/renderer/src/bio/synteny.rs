//! Comparative genomics on genomic axes (#668): genomes stacked as the
//! rows of one axis with syntenic blocks as ribbons between them, and a
//! whole-genome dot plot of the blocks' anchors.
//!
//! The host computes every value read as data: the blocks, their
//! intervals and anchors, which row each end lies on and each block's
//! class. The builders place them; the axes are the host's.

use super::{BioChart, Class, check, facts, finish};
use crate::config::TickVisibility;
use crate::data_config::{
    BarGroups, CategoryBarDirection, DataRenderType, DataScatterStyleConfig, PointColorMap,
    RangeBarSeries, RangeColor, RangeStateStyle, ScatterShape, XySeries,
};
use crate::genomic::GenomicAxis;
use crate::{
    Chart, Color, ColorMap, ColumnId, Renderer, Result, RibbonEnd, RibbonLane, RibbonMode,
    RibbonOutline, RibbonSeries, SeriesConfig,
};

/// Intervals on a genomic axis, one row each: its start and end inside its
/// segment, the lane it is drawn in (a row of a stacked axis, a ring of a
/// Circos plot) and optionally a class code picking its colour.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Intervals {
    pub start: ColumnId,
    pub end: ColumnId,
    pub segment: ColumnId,
    /// The lane of each interval: `0, 1, ...`; one lane fills the track.
    pub lane: ColumnId,
    /// The class code of each interval, `0..classes.len()`; none draws
    /// every interval in the first class's colour.
    pub class: Option<ColumnId>,
    pub classes: Vec<Class>,
}

impl Intervals {
    pub fn new(
        start: impl Into<ColumnId>,
        end: impl Into<ColumnId>,
        segment: impl Into<ColumnId>,
        lane: impl Into<ColumnId>,
    ) -> Self {
        Self {
            start: start.into(),
            end: end.into(),
            segment: segment.into(),
            lane: lane.into(),
            class: None,
            classes: Vec::new(),
        }
    }

    pub fn with_classes(mut self, class: Option<ColumnId>, classes: Vec<Class>) -> Self {
        self.class = class;
        self.classes = classes;
        self
    }

    pub(crate) fn check(&self, r: &Renderer) -> Result<f64> {
        check(
            r,
            [
                self.start.as_str(),
                self.end.as_str(),
                self.segment.as_str(),
            ],
        )?;
        if let Some(class) = &self.class {
            check(r, [class.as_str()])?;
        }
        Ok(facts(r, &self.lane)?
            .range
            .map_or(0.0, |(_, hi)| hi.max(0.0)))
    }

    /// Horizontal range bars, a lane each, by class.
    pub(crate) fn series(&self, id: &str) -> SeriesConfig {
        let first = self.classes.first().map_or(super::INK, |c| c.color);
        let mut bars = RangeBarSeries::new(first, self.start.as_str()).with_slot_width(Some(1.0));
        if let Some(class) = &self.class {
            bars = bars.with_color_by(RangeColor::State {
                column: class.clone(),
                styles: self
                    .classes
                    .iter()
                    .map(|c| RangeStateStyle::new(c.color))
                    .collect(),
            });
        }
        SeriesConfig::new(
            id,
            self.lane.as_str(),
            self.end.as_str(),
            DataRenderType::RangeBars(bars),
        )
        .with_x_segment_column(Some(self.segment.clone()))
    }
}

/// Bars along x, one per lane, `group_width` of a lane thick.
pub(crate) fn interval_bars(group_width: f32) -> BarGroups {
    BarGroups::new()
        .with_direction(CategoryBarDirection::Horizontal)
        .with_group_width(group_width)
        .with_bar_gap(0.0)
}

/// One end of each link: an interval in a segment, and the lane it sits
/// on (none: the track's edge).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct LinkEnd {
    pub start: ColumnId,
    pub end: ColumnId,
    pub segment: ColumnId,
    pub lane: Option<ColumnId>,
}

impl LinkEnd {
    pub fn new(
        start: impl Into<ColumnId>,
        end: impl Into<ColumnId>,
        segment: impl Into<ColumnId>,
    ) -> Self {
        Self {
            start: start.into(),
            end: end.into(),
            segment: segment.into(),
            lane: None,
        }
    }

    pub fn with_lane(mut self, lane: Option<ColumnId>) -> Self {
        self.lane = lane;
        self
    }

    fn ribbon_end(&self, fixed: f64) -> RibbonEnd {
        let lane = match &self.lane {
            Some(lane) => RibbonLane::Column(lane.clone()),
            None => RibbonLane::Fixed(fixed),
        };
        RibbonEnd::new(self.start.clone(), Some(self.end.clone()), lane)
            .with_segment(Some(self.segment.clone()))
    }
}

/// Links between pairs of intervals, such as syntenic blocks or
/// structural variants: a band from each source interval to its target
/// (an inverted block names its target end first), coloured by an
/// optional class code.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Links {
    pub source: LinkEnd,
    pub target: LinkEnd,
    /// The class code of each link, `0..classes.len()`.
    pub class: Option<ColumnId>,
    pub classes: Vec<Class>,
    /// The colour of every link without a class column.
    pub color: Color,
}

impl Default for Links {
    fn default() -> Self {
        Self::new(LinkEnd::default(), LinkEnd::default())
    }
}

impl Links {
    pub fn new(source: LinkEnd, target: LinkEnd) -> Self {
        Self {
            source,
            target,
            class: None,
            classes: Vec::new(),
            color: Color::from_rgba8(120, 120, 120, 120),
        }
    }

    pub fn with_classes(mut self, class: Option<ColumnId>, classes: Vec<Class>) -> Self {
        self.class = class;
        self.classes = classes;
        self
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub(crate) fn check(&self, r: &Renderer) -> Result<()> {
        for end in [&self.source, &self.target] {
            check(
                r,
                [end.start.as_str(), end.end.as_str(), end.segment.as_str()],
            )?;
            if let Some(lane) = &end.lane {
                check(r, [lane.as_str()])?;
            }
        }
        if let Some(class) = &self.class {
            check(r, [class.as_str()])?;
        }
        Ok(())
    }

    /// The ribbon series, its ends on lane `fixed` where they name none,
    /// and the colour bar (hidden) that colours its classes: class `k` maps
    /// to stop `k` exactly.
    pub(crate) fn series(&self, id: &str, fixed: [f64; 2]) -> (SeriesConfig, Option<ColorMap>) {
        let mut ribbon = RibbonSeries::new(
            self.source.ribbon_end(fixed[0]),
            self.target.ribbon_end(fixed[1]),
            RibbonMode::Band,
            self.color,
        )
        .with_outline(Some(RibbonOutline::new(
            Color::new(self.color.r, self.color.g, self.color.b, 0.9),
            0.5,
        )));
        let mut map = None;
        if let (Some(class), false) = (&self.class, self.classes.is_empty()) {
            ribbon = ribbon.with_color_map(Some(PointColorMap::new(class.as_str())));
            let mut stops: Vec<Color> = self.classes.iter().map(|c| c.color).collect();
            if stops.len() == 1 {
                stops.push(stops[0]);
            }
            map = Some(ColorMap::Custom { stops });
        }
        (
            SeriesConfig::of_kind(id, "", "", DataRenderType::Ribbon(ribbon)),
            map,
        )
    }

    /// The colour bar range of [`Self::series`]'s map.
    pub(crate) fn class_range(&self) -> (f64, f64) {
        (0.0, (self.classes.len().max(2) - 1) as f64)
    }
}

/// A hidden colour bar over `range` with `map`.
pub(crate) fn hidden_colorbar(map: ColorMap, range: (f64, f64)) -> crate::config::ColorBarOptions {
    let mut bar = crate::default::default_colorbar_options();
    bar.visible = false;
    bar.colormap = map;
    bar.axis.min = range.0;
    bar.axis.max = range.1;
    bar
}

/// Genomes stacked as the rows of one genomic axis
/// ([`GenomicAxis::with_rows`]): each chromosome a bar in its row, the
/// links between rows as ribbons from one row's bars to another's.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct LinearSynteny {
    /// The host's axis, its rows the genomes (row 0 at the bottom).
    pub genome: GenomicAxis,
    /// The chromosomes: an interval per chromosome, its lane its row.
    pub chromosomes: Intervals,
    /// The blocks; each end names its row as its lane.
    pub links: Links,
    pub title: String,
}

impl Default for LinearSynteny {
    fn default() -> Self {
        Self::new(
            GenomicAxis::new(Vec::new()),
            Intervals::default(),
            Links::default(),
        )
    }
}

impl LinearSynteny {
    pub fn new(genome: GenomicAxis, chromosomes: Intervals, links: Links) -> Self {
        Self {
            genome,
            chromosomes,
            links,
            title: String::new(),
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let rows = self.chromosomes.check(r)?;
        self.links.check(r)?;
        let (from, to) = self.genome.full_range();
        let mut chart = Chart::sized(width, height).with_title(&self.title);
        // The ribbons under the bars, so each block meets its chromosome.
        let (links, map) = self.links.series("blocks", [0.0, 0.0]);
        let series = vec![links, self.chromosomes.series("chromosomes")];
        {
            let config = chart.config_mut();
            config.bottom_x.genomic = Some(self.genome.clone());
            config.legend.visible = false;
            config.grid.show_major_x = false;
            config.grid.show_minor_x = false;
            config.grid.show_major_y = false;
            config.grid.show_minor_y = false;
            for axis in [&mut config.left_y, &mut config.right_y, &mut config.top_x] {
                axis.line_visible = false;
                axis.tick = TickVisibility::None;
            }
            config.set_bar_groups(Some(interval_bars(0.1)));
            // The rows carry their own names: the band under the plot
            // starts thin and the fit widens it to what it holds.
            config.bottom_x.out_margin = 6.0;
            if let Some(map) = map {
                config.colorbar = Some(hidden_colorbar(map, self.links.class_range()));
            }
        }
        chart.set_x_range(from, to);
        chart.set_y_range(-0.45, rows + 0.25);
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// A whole-genome dot plot: one genome along x and another along y, both
/// the host's genomic axes, each anchor of each block a dot.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct GenomeDotPlot {
    pub x_genome: GenomicAxis,
    pub y_genome: GenomicAxis,
    pub x: ColumnId,
    pub y: ColumnId,
    pub x_segment: ColumnId,
    pub y_segment: ColumnId,
    pub color: Color,
    pub x_title: String,
    pub y_title: String,
    pub title: String,
}

impl Default for GenomeDotPlot {
    fn default() -> Self {
        Self::new(
            GenomicAxis::new(Vec::new()),
            GenomicAxis::new(Vec::new()),
            "",
            "",
            "",
            "",
        )
    }
}

impl GenomeDotPlot {
    pub fn new(
        x_genome: GenomicAxis,
        y_genome: GenomicAxis,
        x: impl Into<ColumnId>,
        y: impl Into<ColumnId>,
        x_segment: impl Into<ColumnId>,
        y_segment: impl Into<ColumnId>,
    ) -> Self {
        Self {
            x_genome,
            y_genome,
            x: x.into(),
            y: y.into(),
            x_segment: x_segment.into(),
            y_segment: y_segment.into(),
            color: Color::from_rgb8(28, 60, 120),
            x_title: String::new(),
            y_title: String::new(),
            title: String::new(),
        }
    }

    pub fn with_titles(
        mut self,
        title: impl Into<String>,
        x_title: impl Into<String>,
        y_title: impl Into<String>,
    ) -> Self {
        self.title = title.into();
        self.x_title = x_title.into();
        self.y_title = y_title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        check(
            r,
            [
                self.x.as_str(),
                self.y.as_str(),
                self.x_segment.as_str(),
                self.y_segment.as_str(),
            ],
        )?;
        let mut chart = super::titled(width, height, &self.title, &self.x_title, &self.y_title);
        {
            let config = chart.config_mut();
            config.bottom_x.genomic = Some(self.x_genome.clone());
            config.left_y.genomic = Some(self.y_genome.clone());
            config.legend.visible = false;
        }
        let (x0, x1) = self.x_genome.full_range();
        let (y0, y1) = self.y_genome.full_range();
        chart.set_x_range(x0, x1);
        chart.set_y_range(y0, y1);
        let series = vec![
            SeriesConfig::new(
                "anchors",
                self.x.as_str(),
                self.y.as_str(),
                DataRenderType::Xy(XySeries::scatter(
                    DataScatterStyleConfig::new()
                        .with_point_color(self.color)
                        .with_point_shape(ScatterShape::CircleFilled)
                        .with_point_size(2.5),
                )),
            )
            .with_x_segment_column(Some(self.x_segment.clone()))
            .with_y_segment_column(Some(self.y_segment.clone())),
        ];
        finish(&mut chart);
        Ok((chart, series))
    }
}

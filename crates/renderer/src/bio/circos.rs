//! A Circos plot (#666): a genome wound round a circle, the chromosome
//! ideogram outside with the chromosome names, concentric data rings
//! inside it and links between intervals through the middle. With the
//! chromosomes of two genomes as the ideogram and syntenic blocks as the
//! links, it is a circular synteny plot (#668).
//!
//! The ideogram is the parent chart; every ring is a polar subplot docked
//! inside it, sharing the genome axis. The host computes every value read
//! as data: the bands, the bins, the values, the classes and the links.

use super::synteny::{Intervals, Links, hidden_colorbar, interval_bars};
use super::{BioChart, check, facts, finish};
use crate::config::TickVisibility;
use crate::data_config::{
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, LineFill, PointColorMap,
    ScatterShape, XySeries,
};
use crate::genomic::GenomicAxis;
use crate::{
    CellRef, Chart, Color, ColorMap, ColumnId, Config, DockSide, PolarInterpolation, PolarOptions,
    Renderer, Result, SeriesConfig, Subplot, TrackDock,
};

/// What a ring draws.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RingKind {
    /// Intervals in lanes, by class: a heat map ring.
    Intervals(Intervals),
    /// A value per position as dots, coloured through `stops` over the
    /// ring's range (none: `color`).
    Points {
        position: ColumnId,
        value: ColumnId,
        segment: ColumnId,
        color: Color,
        stops: Option<Vec<Color>>,
    },
    /// A value per position as a line filled to the ring's floor.
    Line {
        position: ColumnId,
        value: ColumnId,
        segment: ColumnId,
        color: Color,
    },
}

/// One data ring inside the ideogram: what it draws, its value range
/// (none: the data's own), and its thickness and the gap outside it in
/// logical pixels.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct CircosRing {
    pub kind: RingKind,
    pub range: Option<(f64, f64)>,
    pub thickness: f32,
    pub gap: f32,
}

impl Default for CircosRing {
    fn default() -> Self {
        Self::new(RingKind::Intervals(Intervals::default()))
    }
}

impl CircosRing {
    pub fn new(kind: RingKind) -> Self {
        Self {
            kind,
            range: None,
            thickness: 48.0,
            gap: 8.0,
        }
    }

    pub fn with_range(mut self, range: Option<(f64, f64)>) -> Self {
        self.range = range;
        self
    }

    pub fn with_thickness(mut self, thickness: f32, gap: f32) -> Self {
        self.thickness = thickness;
        self.gap = gap;
        self
    }
}

/// A Circos plot over the host's genome axis.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Circos {
    pub genome: GenomicAxis,
    /// The outer ring: cytobands by stain, or each chromosome whole.
    pub ideogram: Intervals,
    /// The rings inside the ideogram, from the outside in.
    pub rings: Vec<CircosRing>,
    /// The links through the middle; an end without a lane meets the
    /// innermost ring.
    pub links: Option<Links>,
    pub title: String,
}

impl Default for Circos {
    fn default() -> Self {
        Self::new(GenomicAxis::new(Vec::new()), Intervals::default())
    }
}

impl Circos {
    pub fn new(genome: GenomicAxis, ideogram: Intervals) -> Self {
        Self {
            genome,
            ideogram,
            rings: Vec::new(),
            links: None,
            title: String::new(),
        }
    }

    pub fn with_rings(mut self, rings: Vec<CircosRing>) -> Self {
        self.rings = rings;
        self
    }

    pub fn with_links(mut self, links: Option<Links>) -> Self {
        self.links = links;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let lanes = self.ideogram.check(r)?;
        // The rings' thickness follows the chart: their design sizes are
        // for a plot about 900 px across.
        let side = f64::from(width.min(height));
        let scale = (side / 900.0).clamp(0.2, 2.0) as f32;
        let mut parent = ring_config(&self.genome, -0.5, lanes + 0.5);
        parent.chart_area.0 = crate::layout::Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        parent.bottom_x.label_style.visible = true;
        if let Some(polar) = parent.polar().cloned() {
            parent.set_polar(Some(polar.with_inner_radius_fraction(0.9)));
        }
        parent.set_bar_groups(Some(interval_bars(0.95)));
        let mut series = vec![self.ideogram.series("ideogram")];
        for (k, ring) in self.rings.iter().enumerate() {
            let id = format!("ring {k}");
            let (range, item, map) = ring_series(r, ring, &id)?;
            let mut config = ring_config(&self.genome, range.0, range.1);
            if let RingKind::Intervals(_) = ring.kind {
                config.set_bar_groups(Some(interval_bars(0.95)));
            }
            if let Some(map) = map {
                config.colorbar = Some(hidden_colorbar(map, range));
            }
            series.push(item);
            parent.subplots.push(docked(
                config,
                ring.thickness * scale,
                ring.gap * scale,
                &id,
            ));
        }
        if let Some(links) = &self.links {
            links.check(r)?;
            let (item, map) = links.series("links", [1.0, 1.0]);
            let mut config = ring_config(&self.genome, 0.0, 1.0);
            if let Some(map) = map {
                config.colorbar = Some(hidden_colorbar(map, links.class_range()));
            }
            series.push(item);
            // The links fill the hole: a ring thicker than any radius.
            parent
                .subplots
                .push(docked(config, side as f32, 6.0 * scale, "links"));
        }
        let mut chart = Chart::new(parent);
        if !self.title.is_empty() {
            chart = chart.with_title(&self.title);
            chart.config_mut().chart_title.visible = true;
        }
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// A ring's value range, series and colour map.
fn ring_series(
    r: &Renderer,
    ring: &CircosRing,
    id: &str,
) -> Result<((f64, f64), SeriesConfig, Option<ColorMap>)> {
    // The value column is checked whether or not the host gave a range.
    let own = |value: &ColumnId| -> Result<(f64, f64)> {
        let found = facts(r, value)?.range;
        Ok(match ring.range {
            Some(range) => range,
            None => super::padded(found, 0.05, (0.0, 1.0)),
        })
    };
    Ok(match &ring.kind {
        RingKind::Intervals(intervals) => {
            let lanes = intervals.check(r)?;
            let range = ring.range.unwrap_or((-0.5, lanes + 0.5));
            (range, intervals.series(id), None)
        }
        RingKind::Points {
            position,
            value,
            segment,
            color,
            stops,
        } => {
            check(r, [position.as_str(), segment.as_str()])?;
            let range = own(value)?;
            let mut style = DataScatterStyleConfig::new()
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(3.0)
                .with_point_color(*color);
            let mut map = None;
            if let Some(stops) = stops {
                style = style.with_point_color_map(Some(PointColorMap::new(value.as_str())));
                map = Some(ColorMap::Custom {
                    stops: stops.clone(),
                });
            }
            let item = SeriesConfig::new(
                id,
                position.as_str(),
                value.as_str(),
                DataRenderType::Xy(XySeries::scatter(style)),
            )
            .with_x_segment_column(Some(segment.clone()));
            (range, item, map)
        }
        RingKind::Line {
            position,
            value,
            segment,
            color,
        } => {
            check(r, [position.as_str(), segment.as_str()])?;
            let range = own(value)?;
            let fill = Color::new(color.r, color.g, color.b, 0.55);
            let item = SeriesConfig::new(
                id,
                position.as_str(),
                value.as_str(),
                DataRenderType::Xy(XySeries::line(
                    DataLineStyleConfig::new()
                        .with_line_color(*color)
                        .with_line_width(1.0)
                        .with_fill(Some(LineFill::ToBaseline(range.0)))
                        .with_fill_color(Some(fill)),
                )),
            )
            .with_x_segment_column(Some(segment.clone()));
            (range, item, None)
        }
    })
}

/// A ring docked inside the parent's ring.
fn docked(config: Config, thickness: f32, gap: f32, series: &str) -> Subplot {
    let mut cell = Subplot::docked(config, CellRef::Parent, DockSide::Inner, thickness)
        .with_dock(Some(
            TrackDock::new(CellRef::Parent, DockSide::Inner, thickness).with_gap(gap),
        ))
        .with_series(vec![series.into()]);
    cell.text_scale = crate::SubplotTextScale::Fixed;
    cell
}

/// A polar chart over the genome: zero angle at the top, clockwise,
/// samples joined along the rings, no decorations, its radial axis
/// `min..max`.
fn ring_config(axis: &GenomicAxis, min: f64, max: f64) -> Config {
    let mut config = crate::default::default_config();
    config.set_polar(Some(
        PolarOptions::default()
            .with_zero_angle_degrees(90.0)
            .with_clockwise(true)
            .with_interpolation(PolarInterpolation::Arc { pieces: 64 }),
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
        axis.tick = TickVisibility::None;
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

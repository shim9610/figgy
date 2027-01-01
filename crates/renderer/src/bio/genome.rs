//! Genome browser views on a genomic x axis (#645): gene models over read
//! coverage (#665), and with splice junctions as arcs, a sashimi plot
//! (#670).
//!
//! The host computes every value read as data: the gene and exon
//! intervals and their lanes, the strand marks, the coverage per bin, the
//! junctions with their read counts and each arc's baseline. A compressed
//! view (introns squeezed) is the host's `GenomicAxis::compress`, so the
//! same columns draw both.

use super::{BioChart, check, facts, finish};
use crate::data_config::{
    BarGroups, CategoryBarDirection, DataLineStyleConfig, DataScatterStyleConfig, LineFill,
    PointSizeMap, RangeBarSeries, ScatterShape, XySeries,
};
use crate::genomic::GenomicAxis;
use crate::{
    ArcSide, CellRef, Chart, Color, ColumnId, DataRenderType, Renderer, Result, RibbonEnd,
    RibbonLane, RibbonMode, RibbonSeries, SeriesConfig, Subplot,
};

/// A line or a set of marks in a genomic window: x positions, y values
/// and the segment code of each row.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct GenomicXy {
    pub x: ColumnId,
    pub y: ColumnId,
    pub segment: ColumnId,
}

impl GenomicXy {
    pub fn new(
        x: impl Into<ColumnId>,
        y: impl Into<ColumnId>,
        segment: impl Into<ColumnId>,
    ) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
            segment: segment.into(),
        }
    }
}

/// Gene models: exons as bars in lanes (lane 0 at the bottom), and
/// optionally the introns as a line across each gene (a NaN row between
/// genes) and strand marks as arrows.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct GeneModels {
    /// The lane of each exon.
    pub lane: ColumnId,
    pub start: ColumnId,
    pub end: ColumnId,
    /// The segment code of each exon.
    pub segment: ColumnId,
    pub introns: Option<GenomicXy>,
    /// Arrows on forward strand genes, pointing right.
    pub forward: Option<GenomicXy>,
    /// Arrows on reverse strand genes, pointing left.
    pub reverse: Option<GenomicXy>,
    pub color: Color,
}

impl Default for GeneModels {
    fn default() -> Self {
        Self::new("", "", "", "")
    }
}

impl GeneModels {
    pub fn new(
        lane: impl Into<ColumnId>,
        start: impl Into<ColumnId>,
        end: impl Into<ColumnId>,
        segment: impl Into<ColumnId>,
    ) -> Self {
        Self {
            lane: lane.into(),
            start: start.into(),
            end: end.into(),
            segment: segment.into(),
            introns: None,
            forward: None,
            reverse: None,
            color: Color::from_rgb8(28, 60, 120),
        }
    }

    pub fn with_introns(mut self, introns: Option<GenomicXy>) -> Self {
        self.introns = introns;
        self
    }

    pub fn with_strands(mut self, forward: Option<GenomicXy>, reverse: Option<GenomicXy>) -> Self {
        self.forward = forward;
        self.reverse = reverse;
        self
    }
}

/// Splice junctions over a coverage track: each from its donor to its
/// acceptor position, rising from the host's baseline (such as the
/// coverage there), as wide as its read count.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Junctions {
    pub donor: ColumnId,
    pub acceptor: ColumnId,
    pub count: ColumnId,
    pub base: ColumnId,
    pub segment: ColumnId,
}

/// One coverage track: the depth per bin, filled to 0, with its label as
/// the y title and optional junction arcs.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct CoverageTrack {
    pub label: String,
    pub color: Color,
    pub position: ColumnId,
    pub depth: ColumnId,
    pub segment: ColumnId,
    pub junctions: Option<Junctions>,
}

impl Default for CoverageTrack {
    fn default() -> Self {
        Self::new("", Color::from_rgb8(150, 60, 40), "", "", "")
    }
}

impl CoverageTrack {
    pub fn new(
        label: impl Into<String>,
        color: Color,
        position: impl Into<ColumnId>,
        depth: impl Into<ColumnId>,
        segment: impl Into<ColumnId>,
    ) -> Self {
        Self {
            label: label.into(),
            color,
            position: position.into(),
            depth: depth.into(),
            segment: segment.into(),
            junctions: None,
        }
    }

    pub fn with_junctions(mut self, junctions: Option<Junctions>) -> Self {
        self.junctions = junctions;
        self
    }
}

/// Genome browser tracks over one window of a genomic axis: gene models
/// and coverage tracks stacked on one shared x, the bottom panel labelled.
/// With junctions on the coverage tracks and the genes below, it is a
/// sashimi plot; with the host's compression on `genome`, its introns are
/// squeezed.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct GenomeTracks {
    pub genome: GenomicAxis,
    /// The window: segment code and its start and end inside it.
    pub segment: u32,
    pub start: f64,
    pub end: f64,
    pub genes: Option<GeneModels>,
    pub coverage: Vec<CoverageTrack>,
    /// Whether the gene models go under the coverage (a sashimi plot)
    /// rather than over it (a genome browser).
    pub genes_below: bool,
    pub title: String,
}

impl Default for GenomeTracks {
    fn default() -> Self {
        Self::new(GenomicAxis::new(Vec::new()), 0, 0.0, 1.0)
    }
}

impl GenomeTracks {
    pub fn new(genome: GenomicAxis, segment: u32, start: f64, end: f64) -> Self {
        Self {
            genome,
            segment,
            start,
            end,
            genes: None,
            coverage: Vec::new(),
            genes_below: false,
            title: String::new(),
        }
    }

    pub fn with_genes(mut self, genes: Option<GeneModels>) -> Self {
        self.genes = genes;
        self
    }

    pub fn with_coverage(mut self, coverage: Vec<CoverageTrack>) -> Self {
        self.coverage = coverage;
        self
    }

    pub fn with_genes_below(mut self, below: bool) -> Self {
        self.genes_below = below;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let from = self.genome.locate(self.segment, self.start);
        let to = self.genome.locate(self.segment, self.end);
        let (Some(from), Some(to)) = (from, to) else {
            return Err(crate::FiggyError::InvalidConfig {
                field: "bio.window",
                kind: crate::RuleKind::BioChartWindow,
            });
        };
        let mut series = Vec::new();
        // The panels in drawing order, top first: (series ids, kind).
        enum Panel<'a> {
            Genes(&'a GeneModels, f64),
            Coverage(&'a CoverageTrack, f64),
        }
        let mut panels: Vec<Panel> = Vec::with_capacity(self.coverage.len() + 1);
        let genes = match &self.genes {
            Some(genes) => {
                check(
                    r,
                    [
                        genes.start.as_str(),
                        genes.end.as_str(),
                        genes.segment.as_str(),
                    ],
                )?;
                let lanes = facts(r, &genes.lane)?
                    .range
                    .map_or(0.0, |(_, hi)| hi.max(0.0));
                Some(Panel::Genes(genes, lanes))
            }
            None => None,
        };
        if !self.genes_below {
            panels.extend(genes);
            for track in &self.coverage {
                panels.push(Panel::Coverage(track, coverage_top(r, track)?));
            }
        } else {
            for track in &self.coverage {
                panels.push(Panel::Coverage(track, coverage_top(r, track)?));
            }
            panels.extend(genes);
        }
        if panels.is_empty() {
            return Err(crate::FiggyError::InvalidConfig {
                field: "bio.genome_tracks",
                kind: crate::RuleKind::BioChartWindow,
            });
        }
        // Heights: the gene panel by its lanes, the coverage panels share
        // the rest equally; the title goes to the first panel.
        let lanes = panels.iter().find_map(|p| match p {
            Panel::Genes(_, lanes) => Some(*lanes),
            _ => None,
        });
        // Each panel's height is its plot plus its frame: a few px, the
        // title on the first and the x labels on the last. The gene plot
        // fits its lanes, up to a third of the plot room; the coverage
        // plots share the rest.
        let h = f64::from(height);
        let titled = if self.title.is_empty() { 0.0 } else { 50.0 };
        let frame = |i: usize| {
            let mut px = 28.0;
            if i == 0 {
                px += titled;
            }
            if i == panels.len() - 1 {
                px += 46.0;
            }
            px
        };
        let room = (h - (0..panels.len()).map(frame).sum::<f64>()).max(0.0);
        let coverage_count = self.coverage.len() as f64;
        let gene_plot = lanes.map_or(0.0, |lanes| {
            if coverage_count == 0.0 {
                room
            } else {
                ((lanes + 1.0) * 24.0).min(room / 3.0)
            }
        });
        let coverage_plot = if coverage_count > 0.0 {
            (room - gene_plot) / coverage_count
        } else {
            0.0
        };
        // Too many panels for the height leave a plot with no room: refuse
        // it rather than draw empty panels. The host gives a taller chart
        // or fewer tracks.
        let short = |plot: f64| plot < 8.0;
        if (coverage_count > 0.0 && short(coverage_plot)) || (lanes.is_some() && short(gene_plot)) {
            return Err(crate::FiggyError::InvalidConfig {
                field: "bio.genome_tracks",
                kind: crate::RuleKind::BioChartWindow,
            });
        }
        let last = panels.len() - 1;
        let mut top = 0.0f64;
        let mut main: Option<Chart> = None;
        for (i, panel) in panels.iter().enumerate() {
            let panel_height = frame(i)
                + match panel {
                    Panel::Genes(..) => gene_plot,
                    Panel::Coverage(..) => coverage_plot,
                };
            let y = top.round() as u32;
            let bottom = (top + panel_height).round() as u32;
            top += panel_height;
            let mut chart = Chart::placed(0, y, width, bottom.saturating_sub(y));
            if i == 0 && !self.title.is_empty() {
                chart = chart.with_title(&self.title);
            }
            if i == last {
                chart = chart.with_x_title("Position");
            }
            {
                let config = chart.config_mut();
                config.bottom_x.genomic = Some(self.genome.clone());
                config.bottom_x.label_style.visible = i == last;
                // Start from thin bands: the fit widens them to what the
                // labels and titles need, but it can only measure a panel
                // whose default bands leave it a plot.
                config.bottom_x.out_margin = 6.0;
                config.top_x.out_margin = 6.0;
                config.legend.visible = false;
                config.grid.show_major_x = false;
                config.grid.show_minor_x = false;
            }
            chart.set_x_range(from, to);
            let ids: Vec<String> = match panel {
                Panel::Genes(genes, lanes) => {
                    {
                        let config = chart.config_mut();
                        config.grid.show_major_y = false;
                        config.grid.show_minor_y = false;
                        config.left_y.label_style.visible = false;
                        config.left_y.tick = crate::config::TickVisibility::None;
                        config.set_bar_groups(Some(
                            BarGroups::new()
                                .with_direction(CategoryBarDirection::Horizontal)
                                .with_group_width(0.55)
                                .with_bar_gap(0.0),
                        ));
                    }
                    chart.set_y_range(-0.7, lanes + 0.7);
                    gene_series(r, genes, &mut series)?
                }
                Panel::Coverage(track, max) => {
                    chart = chart.with_y_title(&track.label);
                    chart.set_y_range(0.0, *max);
                    coverage_series(r, track, i, &mut series)?
                }
            };
            match main.as_mut() {
                None => {
                    main = Some(chart);
                    // The first panel's series are the document's own.
                }
                Some(parent) => {
                    let names: Vec<&str> = ids.iter().map(String::as_str).collect();
                    let mut cell = Subplot::new(chart.config().clone(), &names);
                    cell.link_x = Some(CellRef::Parent);
                    cell.text_scale = crate::SubplotTextScale::Fixed;
                    parent.config_mut().subplots.push(cell);
                }
            }
        }
        let Some(mut chart) = main else {
            return Err(crate::FiggyError::InvalidConfig {
                field: "bio.genome_tracks",
                kind: crate::RuleKind::BioChartWindow,
            });
        };
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// The y top of a coverage track: its deepest bin, with room for the
/// junction arcs above when it has them.
fn coverage_top(r: &Renderer, track: &CoverageTrack) -> Result<f64> {
    check(r, [track.position.as_str(), track.segment.as_str()])?;
    let depth = facts(r, &track.depth)?
        .range
        .map_or(1.0, |(_, hi)| if hi > 0.0 { hi } else { 1.0 });
    Ok(match &track.junctions {
        Some(j) => {
            let base = facts(r, &j.base)?.range.map_or(0.0, |(_, hi)| hi);
            depth.max(base) * 1.9
        }
        None => depth * 1.1,
    })
}

/// The gene panel's series; returns their ids.
fn gene_series(
    r: &Renderer,
    genes: &GeneModels,
    series: &mut Vec<SeriesConfig>,
) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    if let Some(line) = &genes.introns {
        check(r, [line.x.as_str(), line.y.as_str(), line.segment.as_str()])?;
        ids.push("introns".into());
        series.push(
            SeriesConfig::new(
                "introns",
                line.x.as_str(),
                line.y.as_str(),
                DataRenderType::Xy(XySeries::line(
                    DataLineStyleConfig::new()
                        .with_line_color(genes.color)
                        .with_line_width(1.5),
                )),
            )
            .with_x_segment_column(Some(line.segment.clone())),
        );
    }
    ids.push("exons".to_string());
    series.push(
        SeriesConfig::new(
            "exons",
            genes.lane.as_str(),
            genes.end.as_str(),
            DataRenderType::RangeBars(
                RangeBarSeries::new(genes.color, genes.start.as_str()).with_slot_width(Some(1.0)),
            ),
        )
        .with_x_segment_column(Some(genes.segment.clone())),
    );
    for (id, marks, shape) in [
        ("forward", &genes.forward, ScatterShape::TriangleRightFilled),
        ("reverse", &genes.reverse, ScatterShape::TriangleLeftFilled),
    ] {
        let Some(marks) = marks else { continue };
        check(
            r,
            [marks.x.as_str(), marks.y.as_str(), marks.segment.as_str()],
        )?;
        ids.push(id.into());
        series.push(
            SeriesConfig::new(
                id,
                marks.x.as_str(),
                marks.y.as_str(),
                DataRenderType::Xy(XySeries::scatter(
                    DataScatterStyleConfig::new()
                        .with_point_color(genes.color)
                        .with_point_shape(shape)
                        .with_point_size(7.0),
                )),
            )
            .with_x_segment_column(Some(marks.segment.clone())),
        );
    }
    Ok(ids)
}

/// A coverage panel's series; returns their ids.
fn coverage_series(
    r: &Renderer,
    track: &CoverageTrack,
    panel: usize,
    series: &mut Vec<SeriesConfig>,
) -> Result<Vec<String>> {
    let fill = Color::new(track.color.r, track.color.g, track.color.b, 0.55);
    let id = format!("coverage {panel}");
    series.push(
        SeriesConfig::new(
            id.as_str(),
            track.position.as_str(),
            track.depth.as_str(),
            DataRenderType::Xy(XySeries::line(
                DataLineStyleConfig::new()
                    .with_line_color(track.color)
                    .with_line_width(1.0)
                    .with_fill(Some(LineFill::ToBaseline(0.0)))
                    .with_fill_color(Some(fill)),
            )),
        )
        .with_x_segment_column(Some(track.segment.clone())),
    );
    let mut ids = vec![id];
    if let Some(j) = &track.junctions {
        check(
            r,
            [j.donor.as_str(), j.acceptor.as_str(), j.segment.as_str()],
        )?;
        let most = facts(r, &j.count)?
            .range
            .map_or(1.0, |(_, hi)| if hi > 0.0 { hi } else { 1.0 });
        let end = |column: &ColumnId| {
            RibbonEnd::new(column.clone(), None, RibbonLane::Column(j.base.clone()))
                .with_segment(Some(j.segment.clone()))
        };
        let arcs = format!("junctions {panel}");
        series.push(SeriesConfig::of_kind(
            arcs.as_str(),
            "",
            "",
            DataRenderType::Ribbon(
                RibbonSeries::new(
                    end(&j.donor),
                    end(&j.acceptor),
                    RibbonMode::Stroke,
                    Color::new(track.color.r, track.color.g, track.color.b, 0.9),
                )
                .with_arc_side(ArcSide::Positive)
                .with_curvature(Some(0.3))
                .with_weight(Some(j.count.clone()))
                .with_size_map(Some(PointSizeMap::new(
                    j.count.as_str(),
                    0.0,
                    most,
                    0.5,
                    7.0,
                ))),
            ),
        ));
        ids.push(arcs);
    }
    Ok(ids)
}

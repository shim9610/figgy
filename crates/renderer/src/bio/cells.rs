//! Cell images and cell-level views: a multichannel fluorescence image
//! (#662), a spatial omics section (#661), a single-cell trajectory and
//! gene trends along pseudotime (#680).
//!
//! The host computes every value read as data: the photon counts, the
//! tissue image, the cell boundaries and their clusters, the transcripts,
//! the embedding, the pseudotime, the trajectory curves and the smoothed
//! trends. The builders map codes and values to colours and lay out the
//! chart.

use super::{BioChart, Class, NamedPoint, check, facts, finish, padded, titled};
use crate::config::LegendCorner;
#[cfg(feature = "polygon")]
use crate::data_config::DataScatterPointStyleConfig;
use crate::data_config::{
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, ImageChannel, MatrixRef,
    PointColorMap, ScatterShape, Shading, XySeries,
};
use crate::{
    Anchor, Annotation, AnnotationKind, AnnotationLineStyle, ArrowStyle, BoxStyle, Chart, Color,
    ColorMap, ColumnId, NoteAlign, Renderer, Result, SeriesConfig,
};

/// The range of `column` with half a pixel on each side: an image's pixel
/// centres to its edges.
fn pixel_extent(r: &Renderer, column: &str) -> Result<(f64, f64)> {
    let facts = facts(r, column)?;
    let (lo, hi) = facts.range.unwrap_or((0.0, 1.0));
    let half = if facts.len > 1 {
        0.5 * (hi - lo) / (facts.len - 1) as f64
    } else {
        0.5
    };
    Ok((lo - half, hi + half))
}

/// No grid lines.
fn without_grid(chart: &mut Chart) {
    let grid = &mut chart.config_mut().grid;
    grid.show_major_x = false;
    grid.show_major_y = false;
    grid.show_minor_x = false;
    grid.show_minor_y = false;
}

/// A multichannel fluorescence image: one grayscale matrix per dye, each
/// shown in its colour through its contrast window and added, on black,
/// rows running down; the legend names the drawn channels.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct FluorescenceImage {
    /// The pixel centres along x and down y.
    pub x: ColumnId,
    pub y: ColumnId,
    pub channels: Vec<ImageChannel>,
    /// Blend each channel between pixel centres, as a viewer zoomed in.
    pub interpolated: bool,
    /// The unit of both axes ("µm").
    pub unit: String,
    pub title: String,
}

impl Default for FluorescenceImage {
    fn default() -> Self {
        Self::new("", "", Vec::new())
    }
}

impl FluorescenceImage {
    pub fn new(
        x: impl Into<ColumnId>,
        y: impl Into<ColumnId>,
        channels: Vec<ImageChannel>,
    ) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
            channels,
            interpolated: true,
            unit: "µm".into(),
            title: String::new(),
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let (x0, x1) = pixel_extent(r, &self.x)?;
        let (y0, y1) = pixel_extent(r, &self.y)?;
        for channel in &self.channels {
            check(r, channel.matrix.columns.iter().map(String::as_str))?;
        }
        let mut chart = titled(
            width,
            height,
            &self.title,
            &format!("x ({})", self.unit),
            &format!("y ({})", self.unit),
        );
        without_grid(&mut chart);
        chart.set_x_range(x0, x1);
        chart.set_y_range(y0, y1);
        {
            let config = chart.config_mut();
            config.left_y.inverted = true;
            config.plot_background = Some(Color::BLACK);
            config.colorbar = None;
        }
        for channel in self.channels.iter().filter(|c| c.visible) {
            chart = chart.with_legend_swatch(&channel.name, channel.color);
        }
        let mut series = SeriesConfig::channel_image(
            "channels",
            self.x.as_str(),
            self.y.as_str(),
            self.channels.clone(),
        );
        if self.interpolated {
            series = series.shading(Shading::Interpolated);
        }
        finish(&mut chart);
        Ok((chart, vec![series]))
    }
}

/// An RGB image on a lattice: the pixel centres and one matrix per
/// channel.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RgbImage {
    pub x: ColumnId,
    pub y: ColumnId,
    pub red: MatrixRef,
    pub green: MatrixRef,
    pub blue: MatrixRef,
}

/// Points coloured by a class code through a style table, such as
/// transcripts by gene.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct ClassPoints {
    pub x: ColumnId,
    pub y: ColumnId,
    pub class: ColumnId,
    pub classes: Vec<Class>,
}

/// A spatial omics section: the stained tissue image, the segmented cells
/// filled by cluster (or outlined only) and the decoded transcripts by
/// gene, in a window the host picks or over everything given. The legend
/// names the clusters, then the genes.
#[cfg(feature = "polygon")]
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct SpatialOmics {
    pub image: Option<RgbImage>,
    /// The cells: x a ragged column (one group per cell), y and a cluster
    /// code per cell.
    pub cells: Option<super::ClassPolygons>,
    /// The cells' fill opacity, 0 for outlines only (0.85 by default).
    pub cell_fill: Option<f32>,
    pub transcripts: Option<ClassPoints>,
    /// The window `((x0, x1), (y0, y1))`; none: everything given.
    pub window: Option<((f64, f64), (f64, f64))>,
    pub unit: String,
    pub title: String,
}

#[cfg(feature = "polygon")]
impl SpatialOmics {
    pub fn new() -> Self {
        Self {
            unit: "µm".into(),
            ..Self::default()
        }
    }

    pub fn with_image(mut self, image: Option<RgbImage>) -> Self {
        self.image = image;
        self
    }

    pub fn with_cells(mut self, cells: Option<super::ClassPolygons>, fill: Option<f32>) -> Self {
        self.cells = cells;
        self.cell_fill = fill;
        self
    }

    pub fn with_transcripts(mut self, transcripts: Option<ClassPoints>) -> Self {
        self.transcripts = transcripts;
        self
    }

    pub fn with_window(mut self, window: Option<((f64, f64), (f64, f64))>) -> Self {
        self.window = window;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let mut x = None::<(f64, f64)>;
        let mut y = None::<(f64, f64)>;
        let grow = |range: &mut Option<(f64, f64)>, more: Option<(f64, f64)>| {
            if let Some((lo, hi)) = more {
                *range = Some(match *range {
                    Some((a, b)) => (a.min(lo), b.max(hi)),
                    None => (lo, hi),
                });
            }
        };
        let mut series = Vec::new();
        if let Some(image) = &self.image {
            for matrix in [&image.red, &image.green, &image.blue] {
                check(r, matrix.columns.iter().map(String::as_str))?;
            }
            grow(&mut x, Some(pixel_extent(r, &image.x)?));
            grow(&mut y, Some(pixel_extent(r, &image.y)?));
            series.push(
                SeriesConfig::rgb_image(
                    "tissue",
                    image.x.as_str(),
                    image.y.as_str(),
                    image.red.clone(),
                    image.green.clone(),
                    image.blue.clone(),
                )
                .shading(Shading::Interpolated),
            );
        }
        if let Some(cells) = &self.cells {
            check(r, [cells.class.as_str()])?;
            grow(&mut y, facts(r, &cells.y)?.range);
            // A ragged column's statistics, where the pool keeps them.
            grow(&mut x, facts(r, &cells.x).ok().and_then(|f| f.range));
            let fill = self.cell_fill.unwrap_or(0.85);
            let mut item = super::karyotype::classed("cells", cells);
            if let DataRenderType::Polygons(polygons) = &mut item.render_type {
                polygons.fill_opacity = fill;
                polygons.outline = Some(crate::PolygonOutline::new(if fill > 0.0 {
                    0.5
                } else {
                    1.0
                }));
            }
            series.push(item);
        }
        if let Some(points) = &self.transcripts {
            check(r, [points.class.as_str()])?;
            grow(&mut x, facts(r, &points.x)?.range);
            grow(&mut y, facts(r, &points.y)?.range);
            let table = points
                .classes
                .iter()
                .map(|c| DataScatterPointStyleConfig::new().with_point_color(Some(c.color)))
                .collect();
            series.push(SeriesConfig::new(
                "transcripts",
                points.x.as_str(),
                points.y.as_str(),
                DataRenderType::Xy(XySeries::scatter(
                    DataScatterStyleConfig::new()
                        .with_point_color(super::INK)
                        .with_point_shape(ScatterShape::CircleFilled)
                        .with_point_size(3.0)
                        .with_point_style_table(Some(table))
                        .with_point_style_index_column(Some(points.class.clone())),
                )),
            ));
        }
        let (x, y) = match self.window {
            Some(window) => window,
            // The cells' x is ragged: its statistics are the image's and
            // the transcripts' when given, else the y span.
            None => {
                let y = y.unwrap_or((0.0, 1.0));
                (x.unwrap_or(y), y)
            }
        };
        let mut chart = titled(
            width,
            height,
            &self.title,
            &format!("x ({})", self.unit),
            &format!("y ({})", self.unit),
        );
        without_grid(&mut chart);
        chart.set_x_range(x.0, x.1);
        chart.set_y_range(y.0, y.1);
        let mut any = false;
        for classes in [
            self.cells.as_ref().map(|c| &c.classes),
            self.transcripts.as_ref().map(|t| &t.classes),
        ]
        .into_iter()
        .flatten()
        {
            for class in classes {
                chart = chart.with_legend_swatch(&class.label, class.color);
                any = true;
            }
        }
        chart.config_mut().legend.visible = any;
        chart.config_mut().legend.corner = LegendCorner::TopRight;
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// An arrowhead along a curve: the host's two points of its direction.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Arrowhead {
    pub from: (f64, f64),
    pub to: (f64, f64),
}

/// A single-cell trajectory: every cell in a 2D embedding coloured by its
/// pseudotime, the host's trajectory curves over them (one line, a NaN row
/// between curves) with arrowheads the way time runs, and the host's
/// named nodes (root, branch points, fates).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Trajectory {
    pub x: ColumnId,
    pub y: ColumnId,
    pub time: ColumnId,
    /// The curves: x and y columns.
    pub curves: Option<(ColumnId, ColumnId)>,
    pub arrows: Vec<Arrowhead>,
    pub nodes: Vec<NamedPoint>,
    pub x_title: String,
    pub y_title: String,
    pub title: String,
}

impl Trajectory {
    pub fn new(x: impl Into<ColumnId>, y: impl Into<ColumnId>, time: impl Into<ColumnId>) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
            time: time.into(),
            x_title: "UMAP 1".into(),
            y_title: "UMAP 2".into(),
            ..Self::default()
        }
    }

    pub fn with_curves(
        mut self,
        curves: Option<(ColumnId, ColumnId)>,
        arrows: Vec<Arrowhead>,
    ) -> Self {
        self.curves = curves;
        self.arrows = arrows;
        self
    }

    pub fn with_nodes(mut self, nodes: Vec<NamedPoint>) -> Self {
        self.nodes = nodes;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let x = padded(facts(r, &self.x)?.range, 0.04, (0.0, 1.0));
        let y = padded(facts(r, &self.y)?.range, 0.04, (0.0, 1.0));
        let time = facts(r, &self.time)?.range.unwrap_or((0.0, 1.0));
        let mut chart = titled(width, height, &self.title, &self.x_title, &self.y_title);
        without_grid(&mut chart);
        chart.set_x_range(x.0, x.1);
        chart.set_y_range(y.0, y.1);
        let ink = Color::from_rgb8(25, 25, 25);
        let mut series = vec![SeriesConfig::new(
            "cells",
            self.x.as_str(),
            self.y.as_str(),
            DataRenderType::Xy(XySeries::scatter(
                DataScatterStyleConfig::new()
                    .with_point_color(Color::from_rgba8(120, 120, 120, 200))
                    .with_point_shape(ScatterShape::CircleFilled)
                    .with_point_size(2.6)
                    .with_point_color_map(Some(PointColorMap::new(self.time.as_str()))),
            )),
        )];
        if let Some((cx, cy)) = &self.curves {
            check(r, [cx.as_str(), cy.as_str()])?;
            series.push(SeriesConfig::new(
                "trajectory",
                cx.as_str(),
                cy.as_str(),
                DataRenderType::Xy(XySeries::line(
                    DataLineStyleConfig::new()
                        .with_line_color(ink)
                        .with_line_width(3.5),
                )),
            ));
        }
        let mut notes: Vec<Annotation> = self
            .arrows
            .iter()
            .map(|a| {
                Annotation::new(AnnotationKind::Arrow {
                    from: Anchor::Data {
                        x: a.from.0,
                        y: a.from.1,
                    },
                    to: Anchor::Data {
                        x: a.to.0,
                        y: a.to.1,
                    },
                    style: ArrowStyle::new()
                        .with_line(AnnotationLineStyle::new().with_color(ink).with_width(3.5))
                        .with_head_length(16.0)
                        .with_head_width(14.0),
                    text: None,
                })
            })
            .collect();
        // Each node a white dot ringed in black, its name above it.
        let lift = (y.1 - y.0) * 0.035;
        for node in &self.nodes {
            let at = Anchor::Data {
                x: node.x,
                y: node.y,
            };
            notes.push(Annotation::text(at.clone(), "●", ink, 22.0).with_align(NoteAlign::Center));
            notes.push(Annotation::text(at, "●", Color::WHITE, 13.0).with_align(NoteAlign::Center));
            // On a light box, so the name reads over dense cells.
            let mut name = Annotation::text(
                Anchor::Data {
                    x: node.x,
                    y: node.y + lift,
                },
                &node.name,
                ink,
                15.0,
            )
            .with_align(NoteAlign::Center);
            if let AnnotationKind::Text { box_style, .. } = &mut name.kind {
                *box_style = Some(
                    BoxStyle::new()
                        .with_fill(Color::from_rgba(1.0, 1.0, 1.0, 0.75))
                        .with_border_width(0.0)
                        .with_padding(2.0),
                );
            }
            notes.push(name);
        }
        {
            let config = chart.config_mut();
            config.legend.visible = false;
            config.annotations.items = notes;
            let mut bar = crate::default::default_colorbar_options();
            bar.colormap = ColorMap::Viridis;
            bar.axis.min = time.0;
            bar.axis.max = if time.1 > time.0 {
                time.1
            } else {
                time.0 + 1.0
            };
            config.colorbar = Some(bar);
        }
        let mut chart = chart.with_colorbar_title("Pseudotime");
        finish(&mut chart);
        Ok((chart, series))
    }
}

/// One gene along pseudotime: every cell's expression (drawn faint) and
/// the host's smoothed trend.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct GeneTrend {
    pub label: String,
    pub color: Color,
    /// The cells: pseudotime and expression.
    pub time: Option<ColumnId>,
    pub expression: Option<ColumnId>,
    /// The trend: its pseudotime grid and values.
    pub trend_time: ColumnId,
    pub trend: ColumnId,
}

impl Default for GeneTrend {
    fn default() -> Self {
        Self::new("", super::INK, "", "")
    }
}

impl GeneTrend {
    pub fn new(
        label: impl Into<String>,
        color: Color,
        trend_time: impl Into<ColumnId>,
        trend: impl Into<ColumnId>,
    ) -> Self {
        Self {
            label: label.into(),
            color,
            time: None,
            expression: None,
            trend_time: trend_time.into(),
            trend: trend.into(),
        }
    }

    pub fn with_cells(
        mut self,
        time: impl Into<ColumnId>,
        expression: impl Into<ColumnId>,
    ) -> Self {
        self.time = Some(time.into());
        self.expression = Some(expression.into());
        self
    }
}

/// Gene expression along pseudotime: each gene's cells faint and its
/// trend over them, with optional dashed lines at the host's branch
/// points.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct PseudotimeTrends {
    pub genes: Vec<GeneTrend>,
    pub branches: Vec<NamedPoint>,
    pub y_title: String,
    pub title: String,
}

impl PseudotimeTrends {
    pub fn new(genes: Vec<GeneTrend>) -> Self {
        Self {
            genes,
            y_title: "Expression (log)".into(),
            ..Self::default()
        }
    }

    /// Dashed lines at each branch's x, named at its y.
    pub fn with_branches(mut self, branches: Vec<NamedPoint>) -> Self {
        self.branches = branches;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let (mut t, mut v) = (None::<(f64, f64)>, None::<(f64, f64)>);
        let grow = |range: &mut Option<(f64, f64)>, more: Option<(f64, f64)>| {
            if let Some((lo, hi)) = more {
                *range = Some(match *range {
                    Some((a, b)) => (a.min(lo), b.max(hi)),
                    None => (lo, hi),
                });
            }
        };
        let mut cells = Vec::new();
        let mut lines = Vec::new();
        for (k, gene) in self.genes.iter().enumerate() {
            grow(&mut t, facts(r, &gene.trend_time)?.range);
            grow(&mut v, facts(r, &gene.trend)?.range);
            if let (Some(time), Some(expression)) = (&gene.time, &gene.expression) {
                grow(&mut t, facts(r, time)?.range);
                grow(&mut v, facts(r, expression)?.range);
                cells.push(SeriesConfig::new(
                    format!("cells {k}"),
                    time.as_str(),
                    expression.as_str(),
                    DataRenderType::Xy(XySeries::scatter(
                        DataScatterStyleConfig::new()
                            .with_point_color(Color::new(
                                gene.color.r,
                                gene.color.g,
                                gene.color.b,
                                0.09,
                            ))
                            .with_point_shape(ScatterShape::CircleFilled)
                            .with_point_size(2.4),
                    )),
                ));
            }
            lines.push(
                SeriesConfig::new(
                    format!("trend {k}"),
                    gene.trend_time.as_str(),
                    gene.trend.as_str(),
                    DataRenderType::Xy(XySeries::line(
                        DataLineStyleConfig::new()
                            .with_line_color(gene.color)
                            .with_line_width(3.5),
                    )),
                )
                .label(gene.label.as_str()),
            );
        }
        let t = t.unwrap_or((0.0, 1.0));
        let (lo, hi) = v.unwrap_or((0.0, 1.0));
        let v = (lo.min(0.0), hi + (hi - lo.min(0.0)) * 0.08);
        let mut chart = titled(width, height, &self.title, "Pseudotime", &self.y_title);
        chart.set_x_range(t.0, t.1);
        chart.set_y_range(v.0, v.1);
        chart.config_mut().grid.show_major_x = false;
        let grey = Color::from_rgb8(110, 110, 110);
        chart.config_mut().annotations.items = self
            .branches
            .iter()
            .flat_map(|b| {
                [
                    Annotation::reference_line(crate::AnnotationAxis::X, b.x, grey, 1.2)
                        .with_line_style(crate::line::LineStylePreset::Dash),
                    Annotation::text(
                        Anchor::Data {
                            x: b.x + (t.1 - t.0) * 0.01,
                            y: b.y,
                        },
                        &b.name,
                        Color::from_rgb8(60, 60, 60),
                        13.0,
                    )
                    .with_align(NoteAlign::Left),
                ]
            })
            .collect();
        let mut chart = chart.with_legend_from(&lines);
        chart.config_mut().legend.corner = LegendCorner::TopRight;
        cells.extend(lines);
        finish(&mut chart);
        Ok((chart, cells))
    }
}

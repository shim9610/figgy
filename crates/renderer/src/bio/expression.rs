//! Expression charts (#653, #681, #682): a single-cell embedding, ridgeline
//! densities and a PCA biplot.

use super::volcano::{class_legend, classed_scatter};
use super::{BioChart, Class, INK, NamedPoint, facts, padded, range_of, titled};
use crate::config::{LegendCorner, TickVisibility};
use crate::data_config::{DataLineStyleConfig, DataScatterStyleConfig, LineFill, XySeries};
use crate::{
    Anchor, Annotation, AnnotationAxis, Color, ColorMap, ColumnId, DataRenderType, NoteAlign,
    Renderer, Result, ScatterShape, SeriesConfig,
};

// ───── Embedding ─────────────────────────────────────────────────────────────

/// How an [`Embedding`] colours its cells.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum EmbeddingColor {
    /// One colour.
    Plain(Color),
    /// By the host's cluster code, an index into the classes.
    Clusters {
        column: ColumnId,
        classes: Vec<Class>,
    },
    /// By a value per cell, through a colourbar over `min..max`.
    Value {
        column: ColumnId,
        map: ColorMap,
        min: f64,
        max: f64,
        title: String,
    },
}

/// A single-cell embedding (UMAP, t-SNE): every cell at its two
/// coordinates in one scatter series, coloured by its cluster or by a
/// value such as a gene's expression, with names the host places (at its
/// clusters' medians, say).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Embedding {
    pub x: ColumnId,
    pub y: ColumnId,
    pub color: EmbeddingColor,
    #[cfg_attr(feature = "serde", serde(default))]
    pub names: Vec<NamedPoint>,
    /// The marker size; by default it shrinks as the cells grow in number.
    #[cfg_attr(feature = "serde", serde(default))]
    pub point_size: Option<f32>,
}

impl Embedding {
    pub fn new(x: impl Into<ColumnId>, y: impl Into<ColumnId>) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
            color: EmbeddingColor::Plain(Color::from_rgba8(120, 120, 120, 180)),
            names: Vec::new(),
            point_size: None,
        }
    }

    pub fn with_clusters(mut self, column: impl Into<ColumnId>, classes: Vec<Class>) -> Self {
        self.color = EmbeddingColor::Clusters {
            column: column.into(),
            classes,
        };
        self
    }

    /// Colours each cell by its value in `column`, through `map` over
    /// `min..max`; the colourbar is titled `title`.
    pub fn with_value(
        mut self,
        column: impl Into<ColumnId>,
        map: ColorMap,
        min: f64,
        max: f64,
        title: impl Into<String>,
    ) -> Self {
        self.color = EmbeddingColor::Value {
            column: column.into(),
            map,
            min,
            max,
            title: title.into(),
        };
        self
    }

    pub fn with_names(mut self, names: Vec<NamedPoint>) -> Self {
        self.names = names;
        self
    }

    pub fn with_point_size(mut self, size: Option<f32>) -> Self {
        self.point_size = size;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let x = facts(r, &self.x)?;
        let y = facts(r, &self.y)?;
        let size = self.point_size.unwrap_or(match x.len {
            n if n > 200_000 => 1.5,
            n if n > 20_000 => 2.5,
            _ => 4.0,
        });
        let (x_lo, x_hi) = padded(x.range, 0.04, (-1.0, 1.0));
        let (y_lo, y_hi) = padded(y.range, 0.04, (-1.0, 1.0));
        let mut chart = titled(width, height, "Embedding", "UMAP 1", "UMAP 2");
        chart.set_x_range(x_lo, x_hi);
        chart.set_y_range(y_lo, y_hi);
        chart.config_mut().grid.show_major_x = false;
        chart.config_mut().grid.show_major_y = false;
        chart.config_mut().annotations.items = self
            .names
            .iter()
            .map(|n| {
                Annotation::text(Anchor::Data { x: n.x, y: n.y }, &n.name, INK, 14.0)
                    .with_align(NoteAlign::Center)
            })
            .collect();
        let (series, mut chart) = match &self.color {
            EmbeddingColor::Plain(color) => {
                let series = classed_scatter("cells", &self.x, &self.y, None, &[], *color, size);
                chart.config_mut().legend.visible = false;
                (series, chart)
            }
            EmbeddingColor::Clusters { column, classes } => {
                facts(r, column)?;
                let series = classed_scatter(
                    "cells",
                    &self.x,
                    &self.y,
                    Some(column),
                    classes,
                    Color::from_rgba8(120, 120, 120, 180),
                    size,
                );
                // Names on the plot replace the legend.
                let chart = if self.names.is_empty() {
                    class_legend(chart, Some(column), classes, LegendCorner::TopRight)
                } else {
                    chart.config_mut().legend.visible = false;
                    chart
                };
                (series, chart)
            }
            EmbeddingColor::Value {
                column,
                map,
                min,
                max,
                title,
            } => {
                facts(r, column)?;
                let series = SeriesConfig::new(
                    "cells",
                    self.x.as_str(),
                    self.y.as_str(),
                    DataRenderType::Xy(XySeries::scatter(
                        DataScatterStyleConfig::new()
                            .with_point_shape(ScatterShape::CircleFilled)
                            .with_point_size(size)
                            .with_point_color_map(Some(crate::data_config::PointColorMap::new(
                                column.as_str(),
                            ))),
                    )),
                );
                chart.config_mut().legend.visible = false;
                let mut bar = crate::default::default_colorbar_options();
                bar.colormap = map.clone();
                bar.axis.min = *min;
                bar.axis.max = *max;
                chart.config_mut().colorbar = Some(bar);
                (series, chart.with_colorbar_title(title))
            }
        };
        super::finish(&mut chart);
        Ok((chart, vec![series]))
    }
}

// ───── Ridgeline ─────────────────────────────────────────────────────────────

/// One ridge of a [`RidgelinePlot`]: a density over a grid, both the
/// host's.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Ridge {
    pub label: String,
    pub color: Color,
    pub x: ColumnId,
    pub density: ColumnId,
}

impl Ridge {
    pub fn new(
        label: impl Into<String>,
        color: Color,
        x: impl Into<ColumnId>,
        density: impl Into<ColumnId>,
    ) -> Self {
        Self {
            label: label.into(),
            color,
            x: x.into(),
            density: density.into(),
        }
    }
}

/// A ridgeline plot: each group's density as a filled line, stacked one
/// step apart by the chart's line offsets, the first at the top, each named
/// at its baseline. The step is a display choice from the densities'
/// largest value: the tallest ridge spans `overlap` steps.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RidgelinePlot {
    pub ridges: Vec<Ridge>,
    #[cfg_attr(feature = "serde", serde(default = "ridge_overlap"))]
    pub overlap: f64,
}

fn ridge_overlap() -> f64 {
    1.3
}

impl Default for RidgelinePlot {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl RidgelinePlot {
    pub fn new(ridges: Vec<Ridge>) -> Self {
        Self {
            ridges,
            overlap: ridge_overlap(),
        }
    }

    pub fn with_overlap(mut self, overlap: f64) -> Self {
        self.overlap = overlap;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        use crate::data_config::LineOffsets;
        let (x_lo, x_hi) =
            range_of(r, self.ridges.iter().map(|g| g.x.as_str()))?.unwrap_or((0.0, 1.0));
        let top = range_of(r, self.ridges.iter().map(|g| g.density.as_str()))?
            .map_or(1.0, |(_, hi)| hi)
            .max(f64::MIN_POSITIVE);
        let step = top / self.overlap.max(f64::MIN_POSITIVE);
        let n = self.ridges.len().max(1) as f64;
        let series: Vec<SeriesConfig> = self
            .ridges
            .iter()
            .enumerate()
            .map(|(k, g)| {
                SeriesConfig::new(
                    format!("ridge.{k}"),
                    g.x.as_str(),
                    g.density.as_str(),
                    DataRenderType::Xy(XySeries::line(
                        DataLineStyleConfig::new()
                            .with_line_color(Color::from_rgb8(40, 40, 40))
                            .with_line_width(1.2)
                            .with_fill(Some(LineFill::ToBaseline(0.0)))
                            .with_fill_color(Some(g.color)),
                    )),
                )
                .label(&g.label)
            })
            .collect();
        let mut chart = titled(width, height, "Densities", "Value", "");
        chart.set_x_range(x_lo, x_hi);
        chart.set_y_range(-step * (n - 1.0) - 0.16 * step, top + 0.15 * step);
        {
            let config = chart.config_mut();
            config.line_offsets = Some(
                LineOffsets::new()
                    .with_series(series.iter().map(|s| s.series_id.clone().into()).collect())
                    .with_step_y(-step),
            );
            config.legend.visible = false;
            config.grid.show_major_y = false;
            config.grid.show_minor_y = false;
            config.left_y.label_style.visible = false;
            config.left_y.tick = TickVisibility::None;
            // Each name above its baseline, at the right edge.
            config.annotations.items = self
                .ridges
                .iter()
                .enumerate()
                .map(|(k, g)| {
                    Annotation::text(
                        Anchor::Data {
                            x: x_hi - 0.01 * (x_hi - x_lo),
                            y: -step * k as f64 + 0.26 * step,
                        },
                        &g.label,
                        INK,
                        14.0,
                    )
                    .with_align(NoteAlign::Right)
                })
                .collect();
        }
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

// ───── Biplot ────────────────────────────────────────────────────────────────

/// One group of samples of a [`Biplot`]: their scores on two components.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScoreGroup {
    pub label: String,
    pub color: Color,
    pub x: ColumnId,
    pub y: ColumnId,
}

impl ScoreGroup {
    pub fn new(
        label: impl Into<String>,
        color: Color,
        x: impl Into<ColumnId>,
        y: impl Into<ColumnId>,
    ) -> Self {
        Self {
            label: label.into(),
            color,
            x: x.into(),
            y: y.into(),
        }
    }
}

/// A PCA biplot: the samples' scores in their groups and the variables'
/// loadings as arrows from the origin, named at their tips. The host
/// computes the components and scales the loadings to score units; the
/// tips' columns are the arrows' anchors and components, so a pick answers
/// the variable whose tip is nearest.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Biplot {
    pub groups: Vec<ScoreGroup>,
    /// The loadings' tips, x and y columns.
    #[cfg_attr(feature = "serde", serde(default))]
    pub loadings: Option<(ColumnId, ColumnId)>,
    /// The variables' names at their tips.
    #[cfg_attr(feature = "serde", serde(default))]
    pub loading_names: Vec<NamedPoint>,
    /// The explained variance of the two components, in percent, for the
    /// axis titles.
    #[cfg_attr(feature = "serde", serde(default))]
    pub explained: Option<(f64, f64)>,
}

impl Biplot {
    pub fn new(groups: Vec<ScoreGroup>) -> Self {
        Self {
            groups,
            ..Self::default()
        }
    }

    pub fn with_loadings(
        mut self,
        x: impl Into<ColumnId>,
        y: impl Into<ColumnId>,
        names: Vec<NamedPoint>,
    ) -> Self {
        self.loadings = Some((x.into(), y.into()));
        self.loading_names = names;
        self
    }

    pub fn with_explained(mut self, pc1: f64, pc2: f64) -> Self {
        self.explained = Some((pc1, pc2));
        self
    }

    #[cfg(feature = "vector")]
    fn loading_series(x: &str, y: &str) -> SeriesConfig {
        use crate::data_config::{VectorPivot, VectorScale};
        SeriesConfig::vectors("loadings", x, y, x, y)
            .pivot(VectorPivot::Tip)
            .style_vectors(|style| {
                style.color = Color::from_rgb8(40, 40, 40);
                style.width_px = 1.6;
                style.scale = VectorScale::Data { factor: 1.0 };
                style.head_length_px = 10.0;
                style.head_width_px = 8.0;
            })
    }

    #[cfg(not(feature = "vector"))]
    fn loading_series(_: &str, _: &str) -> SeriesConfig {
        unreachable!("loadings are refused without the vector feature")
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        if self.loadings.is_some() && !cfg!(feature = "vector") {
            return Err(crate::FiggyError::InvalidConfig {
                field: "loadings",
                kind: crate::RuleKind::FeatureDisabled {
                    feature: "vector".into(),
                },
            });
        }
        let reach =
            |range: Option<(f64, f64)>| range.map_or(1.0, |(lo, hi)| lo.abs().max(hi.abs()));
        let x_reach = reach(range_of(
            r,
            self.groups
                .iter()
                .map(|g| g.x.as_str())
                .chain(self.loadings.iter().map(|(x, _)| x.as_str())),
        )?);
        let y_reach = reach(range_of(
            r,
            self.groups
                .iter()
                .map(|g| g.y.as_str())
                .chain(self.loadings.iter().map(|(_, y)| y.as_str())),
        )?);
        let mut series: Vec<SeriesConfig> = self
            .groups
            .iter()
            .enumerate()
            .map(|(k, g)| {
                SeriesConfig::new(
                    format!("scores.{k}"),
                    g.x.as_str(),
                    g.y.as_str(),
                    DataRenderType::Xy(XySeries::scatter(
                        DataScatterStyleConfig::new()
                            .with_point_color(g.color)
                            .with_point_shape(ScatterShape::CircleFilled)
                            .with_point_size(8.0),
                    )),
                )
                .label(&g.label)
            })
            .collect();
        if let Some((x, y)) = &self.loadings {
            series.push(Self::loading_series(x, y));
        }
        let (x_title, y_title) = match self.explained {
            Some((a, b)) => (format!("PC1 ({a:.1} %)"), format!("PC2 ({b:.1} %)")),
            None => ("PC1".to_string(), "PC2".to_string()),
        };
        let mut chart = titled(width, height, "Principal components", &x_title, &y_title);
        // Room past the tips for the loadings' names.
        let room = if self.loading_names.is_empty() {
            1.2
        } else {
            1.4
        };
        let (x_max, y_max) = (x_reach * room, y_reach * room);
        chart.set_x_range(-x_max, x_max);
        chart.set_y_range(-y_max, y_max);
        let axis = Color::from_rgb8(150, 150, 150);
        let mut notes = Vec::with_capacity(2 + self.loading_names.len());
        notes.push(Annotation::reference_line(
            AnnotationAxis::X,
            0.0,
            axis,
            1.0,
        ));
        notes.push(Annotation::reference_line(
            AnnotationAxis::Y,
            0.0,
            axis,
            1.0,
        ));
        // Each name just past its tip, on the side it points to.
        notes.extend(self.loading_names.iter().map(|n| {
            Annotation::text(
                Anchor::Data {
                    x: n.x * 1.12,
                    y: n.y * 1.12,
                },
                &n.name,
                INK,
                13.0,
            )
            .with_align(if n.x < 0.0 {
                NoteAlign::Right
            } else {
                NoteAlign::Left
            })
        }));
        chart.config_mut().annotations.items = notes;
        let mut chart = chart.with_legend_from(&series);
        chart.config_mut().legend.corner = LegendCorner::BottomLeft;
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

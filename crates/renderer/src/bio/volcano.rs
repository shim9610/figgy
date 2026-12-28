//! Volcano and MA plots of a differential expression study (#652).

use super::{BioChart, Class, NamedPoint, facts, leader_names, padded, reference, titled};
use crate::config::LegendCorner;
use crate::data_config::{DataScatterPointStyleConfig, DataScatterStyleConfig, XySeries};
use crate::{
    AnnotationAxis, Chart, Color, ColumnId, DataRenderType, Renderer, Result, ScatterShape,
    SeriesConfig,
};

/// The classes of a differential expression study, codes 0, 1 and 2 of a
/// class column: up, down, not significant.
fn expression_classes() -> Vec<Class> {
    vec![
        Class::new("Up", Color::from_rgba8(200, 50, 50, 200)),
        Class::new("Down", Color::from_rgba8(40, 90, 180, 200)),
        Class::new("Not significant", Color::from_rgba8(175, 175, 175, 200)),
    ]
}

/// One scatter series of every row of `x` against `y`, coloured by
/// `class` through a style table of `classes` when given, in `color`
/// otherwise. The rows are drawn in the host's order, each once.
pub(crate) fn classed_scatter(
    id: &str,
    x: &str,
    y: &str,
    class: Option<&str>,
    classes: &[Class],
    color: Color,
    size: f32,
) -> SeriesConfig {
    let mut style = DataScatterStyleConfig::new()
        .with_point_color(color)
        .with_point_shape(ScatterShape::CircleFilled)
        .with_point_size(size);
    if let Some(column) = class {
        style = style
            .with_point_style_table(Some(
                classes
                    .iter()
                    .map(|c| DataScatterPointStyleConfig::new().with_point_color(Some(c.color)))
                    .collect(),
            ))
            .with_point_style_index_column(Some(column.into()));
    }
    SeriesConfig::new(id, x, y, DataRenderType::Xy(XySeries::scatter(style)))
}

/// A legend of one swatch per class, or none.
pub(crate) fn class_legend(
    mut chart: Chart,
    class: Option<&str>,
    classes: &[Class],
    corner: LegendCorner,
) -> Chart {
    if class.is_none() || classes.is_empty() {
        chart.config_mut().legend.visible = false;
        return chart;
    }
    for c in classes {
        chart = chart.with_legend_swatch(&c.label, c.color);
    }
    chart.config_mut().legend.corner = corner;
    chart
}

/// A volcano plot: each gene's log2 fold change (x) against its −log10 p
/// (y), coloured by the host's class column, with the fold change and p
/// thresholds as dashed reference lines and the host's chosen genes named.
///
/// ```no_run
/// # fn f(r: &mut renderer::Renderer) -> renderer::Result<()> {
/// # let (fold, logp, class) = (vec![0.0f64], vec![0.0f64], vec![2.0f32]);
/// r.add_column("fold", &fold)?;
/// r.add_column("logp", &logp)?; // −log10 p, the host's
/// r.add_column("class", &class)?; // 0 up, 1 down, 2 not significant
/// let (chart, series) = renderer::bio::Volcano::new("fold", "logp")
///     .with_class("class")
///     .build(r, 1000, 800)?;
/// # Ok(()) }
/// ```
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Volcano {
    /// log2 fold change per gene.
    pub fold: ColumnId,
    /// −log10 p per gene.
    pub log_p: ColumnId,
    /// The class code per gene (0, 1, 2, ...), an index into `classes`.
    pub class: Option<ColumnId>,
    /// The classes' names and colours; Up, Down and Not significant by
    /// default.
    pub classes: Vec<Class>,
    /// The fold change threshold, drawn at ± its value.
    pub fold_threshold: Option<f64>,
    /// The p threshold, drawn at its −log10.
    pub p_threshold: Option<f64>,
    /// The genes to name, at their (fold, −log10 p).
    pub names: Vec<NamedPoint>,
}

impl Default for Volcano {
    fn default() -> Self {
        Self::new("", "")
    }
}

impl Volcano {
    pub fn new(fold: impl Into<ColumnId>, log_p: impl Into<ColumnId>) -> Self {
        Self {
            fold: fold.into(),
            log_p: log_p.into(),
            class: None,
            classes: expression_classes(),
            fold_threshold: Some(1.0),
            p_threshold: Some(0.05),
            names: Vec::new(),
        }
    }

    /// Colours each gene by its code in `column`.
    pub fn with_class(mut self, column: impl Into<ColumnId>) -> Self {
        self.class = Some(column.into());
        self
    }

    /// The classes the codes of the class column name.
    pub fn with_classes(mut self, classes: Vec<Class>) -> Self {
        self.classes = classes;
        self
    }

    /// The thresholds drawn as reference lines; `None` draws none.
    pub fn with_thresholds(mut self, fold: Option<f64>, p: Option<f64>) -> Self {
        self.fold_threshold = fold;
        self.p_threshold = p;
        self
    }

    /// Names these genes, each beside its point with a leader.
    pub fn with_names(mut self, names: Vec<NamedPoint>) -> Self {
        self.names = names;
        self
    }

    /// The chart and its one series, `width` × `height` logical pixels.
    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let fold = facts(r, &self.fold)?;
        let log_p = facts(r, &self.log_p)?;
        if let Some(class) = &self.class {
            facts(r, class)?;
        }
        let reach = fold
            .range
            .map_or(1.0, |(lo, hi)| lo.abs().max(hi.abs()))
            .max(self.fold_threshold.unwrap_or(0.0));
        let x_max = (reach + 1.0).ceil();
        let top = log_p
            .range
            .map_or(1.0, |(_, hi)| hi)
            .max(self.p_threshold.map_or(0.0, |p| -p.log10()));
        let y_max = (top * 1.12).ceil().max(1.0);
        let mut chart = titled(
            width,
            height,
            "Differential expression",
            r"$\log_2$ fold change",
            r"$-\log_{10} p$",
        );
        chart.set_x_range(-x_max, x_max);
        chart.set_y_range(0.0, y_max);
        let mut notes = Vec::new();
        if let Some(fold) = self.fold_threshold {
            notes.push(reference(AnnotationAxis::X, -fold, true));
            notes.push(reference(AnnotationAxis::X, fold, true));
        }
        if let Some(p) = self.p_threshold {
            notes.push(reference(AnnotationAxis::Y, -p.log10(), true));
        }
        notes.extend(leader_names(&self.names, 0.0, 0.06 * x_max, 0.045 * y_max));
        chart.config_mut().annotations.items = notes;
        let series = vec![classed_scatter(
            "genes",
            &self.fold,
            &self.log_p,
            self.class.as_deref(),
            &self.classes,
            Color::from_rgba8(120, 120, 120, 200),
            4.0,
        )];
        // The named genes sit in the upper corners.
        let mut chart = class_legend(
            chart,
            self.class.as_deref(),
            &self.classes,
            LegendCorner::BottomRight,
        );
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

/// An MA plot: each gene's mean log2 expression (x) against its log2 fold
/// change (y), coloured by the host's class column, with zero and the fold
/// change threshold as reference lines. It names the same columns as a
/// [`Volcano`] of the study, so the two draw one copy of the data.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct MaPlot {
    /// Mean log2 expression per gene.
    pub mean: ColumnId,
    /// log2 fold change per gene.
    pub fold: ColumnId,
    pub class: Option<ColumnId>,
    pub classes: Vec<Class>,
    pub fold_threshold: Option<f64>,
    pub names: Vec<NamedPoint>,
}

impl Default for MaPlot {
    fn default() -> Self {
        Self::new("", "")
    }
}

impl MaPlot {
    pub fn new(mean: impl Into<ColumnId>, fold: impl Into<ColumnId>) -> Self {
        Self {
            mean: mean.into(),
            fold: fold.into(),
            class: None,
            classes: expression_classes(),
            fold_threshold: Some(1.0),
            names: Vec::new(),
        }
    }

    pub fn with_class(mut self, column: impl Into<ColumnId>) -> Self {
        self.class = Some(column.into());
        self
    }

    pub fn with_classes(mut self, classes: Vec<Class>) -> Self {
        self.classes = classes;
        self
    }

    pub fn with_fold_threshold(mut self, fold: Option<f64>) -> Self {
        self.fold_threshold = fold;
        self
    }

    pub fn with_names(mut self, names: Vec<NamedPoint>) -> Self {
        self.names = names;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let mean = facts(r, &self.mean)?;
        let fold = facts(r, &self.fold)?;
        if let Some(class) = &self.class {
            facts(r, class)?;
        }
        let reach = fold
            .range
            .map_or(1.0, |(lo, hi)| lo.abs().max(hi.abs()))
            .max(self.fold_threshold.unwrap_or(0.0));
        let y_max = (reach + 1.0).ceil();
        // Room past the highest mean for the legend.
        let (x_min, x_max) = padded(mean.range, 0.12, (0.0, 1.0));
        let mut chart = titled(
            width,
            height,
            "MA plot",
            r"Mean $\log_2$ expression",
            r"$\log_2$ fold change",
        );
        chart.set_x_range(x_min.floor(), x_max.ceil());
        chart.set_y_range(-y_max, y_max);
        let mut notes = vec![Annotation::reference_line(
            AnnotationAxis::Y,
            0.0,
            Color::from_rgb8(60, 60, 60),
            1.2,
        )];
        if let Some(fold) = self.fold_threshold {
            notes.push(reference(AnnotationAxis::Y, -fold, true));
            notes.push(reference(AnnotationAxis::Y, fold, true));
        }
        let centre = 0.5 * (x_min + x_max);
        notes.extend(leader_names(
            &self.names,
            centre,
            0.03 * (x_max - x_min),
            0.04 * y_max,
        ));
        chart.config_mut().annotations.items = notes;
        let series = vec![classed_scatter(
            "genes",
            &self.mean,
            &self.fold,
            self.class.as_deref(),
            &self.classes,
            Color::from_rgba8(120, 120, 120, 200),
            4.0,
        )];
        let mut chart = class_legend(
            chart,
            self.class.as_deref(),
            &self.classes,
            LegendCorner::TopRight,
        );
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

use crate::Annotation;

//! Manhattan and QQ plots of a genome-wide association study (#658).

use super::{BioChart, facts, segment, titled};
use crate::{Color, ColumnId, Renderer, Result, SeriesConfig};

/// A Manhattan plot: each variant's −log10 p along the genome, on a genomic
/// x axis (#645) of the host's segments, the segments in alternating
/// colours, with the genome-wide and suggestive thresholds as lines.
///
/// The colour of a variant follows its segment code: the series' style
/// table has one entry per segment and reads the host's segment column as
/// its index, so no column is split or added.
#[cfg(feature = "genomic")]
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Manhattan {
    /// The segment (chromosome) code per variant, an index into
    /// `genome.segments`.
    pub segment: ColumnId,
    /// The position per variant inside its segment.
    pub position: ColumnId,
    /// −log10 p per variant.
    pub log_p: ColumnId,
    /// The genome: its segments and their lengths.
    pub genome: crate::genomic::GenomicAxis,
    /// Colours the segments take in turn.
    #[cfg_attr(feature = "serde", serde(default = "manhattan_colors"))]
    pub colors: Vec<Color>,
    /// The genome-wide significance threshold, as a p value (`5e-8`).
    #[cfg_attr(feature = "serde", serde(default))]
    pub genome_wide: Option<f64>,
    /// The suggestive threshold, as a p value (`1e-5`).
    #[cfg_attr(feature = "serde", serde(default))]
    pub suggestive: Option<f64>,
}

#[cfg(feature = "genomic")]
fn manhattan_colors() -> Vec<Color> {
    vec![
        Color::from_rgb8(31, 78, 140),
        Color::from_rgb8(120, 160, 205),
    ]
}

#[cfg(feature = "genomic")]
impl Manhattan {
    pub fn new(
        segment: impl Into<ColumnId>,
        position: impl Into<ColumnId>,
        log_p: impl Into<ColumnId>,
        genome: crate::genomic::GenomicAxis,
    ) -> Self {
        Self {
            segment: segment.into(),
            position: position.into(),
            log_p: log_p.into(),
            genome,
            colors: manhattan_colors(),
            genome_wide: Some(5e-8),
            suggestive: Some(1e-5),
        }
    }

    /// The colours the segments take in turn.
    pub fn with_colors(mut self, colors: Vec<Color>) -> Self {
        self.colors = colors;
        self
    }

    /// The thresholds drawn, as p values; `None` draws none.
    pub fn with_thresholds(mut self, genome_wide: Option<f64>, suggestive: Option<f64>) -> Self {
        self.genome_wide = genome_wide;
        self.suggestive = suggestive;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        use crate::data_config::{DataScatterPointStyleConfig, DataScatterStyleConfig, XySeries};
        use crate::{Annotation, AnnotationAxis, DataRenderType, ScatterShape};
        facts(r, &self.segment)?;
        facts(r, &self.position)?;
        let log_p = facts(r, &self.log_p)?;
        let threshold = |p: Option<f64>| p.map(|p| -p.log10());
        let top = log_p
            .range
            .map_or(1.0, |(_, hi)| hi)
            .max(threshold(self.genome_wide).unwrap_or(0.0))
            .max(threshold(self.suggestive).unwrap_or(0.0));
        let mut chart = titled(
            width,
            height,
            "Genome-wide association",
            "Chromosome",
            r"$-\log_{10} p$",
        );
        let (min, max) = self.genome.full_range();
        {
            let config = chart.config_mut();
            config.bottom_x.genomic = Some(self.genome.clone());
            config.legend.visible = false;
            config.grid.show_major_x = false;
        }
        chart.set_x_range(min, max);
        chart.set_y_range(0.0, top.ceil() + 1.0);
        let mut notes = Vec::new();
        if let Some(y) = threshold(self.genome_wide) {
            notes.push(Annotation::reference_line(
                AnnotationAxis::Y,
                y,
                Color::from_rgb8(200, 40, 40),
                1.5,
            ));
        }
        if let Some(y) = threshold(self.suggestive) {
            notes.push(super::reference(AnnotationAxis::Y, y, true));
        }
        chart.config_mut().annotations.items = notes;
        let ink = self.colors.first().copied().unwrap_or(Color::BLACK);
        let mut style = DataScatterStyleConfig::new()
            .with_point_color(ink)
            .with_point_shape(ScatterShape::CircleFilled)
            .with_point_size(2.5);
        if !self.colors.is_empty() {
            style = style
                .with_point_style_table(Some(
                    (0..self.genome.segments.len())
                        .map(|k| {
                            DataScatterPointStyleConfig::new()
                                .with_point_color(Some(self.colors[k % self.colors.len()]))
                        })
                        .collect(),
                ))
                .with_point_style_index_column(Some(self.segment.clone()));
        }
        let series = vec![
            SeriesConfig::new(
                "variants",
                self.position.as_str(),
                self.log_p.as_str(),
                DataRenderType::Xy(XySeries::scatter(style)),
            )
            .with_x_segment_column(Some(self.segment.clone())),
        ];
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

/// A QQ plot: observed against expected −log10 p, which the host sorts and
/// computes, with the line y = x.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct QqPlot {
    /// Expected −log10 p per variant.
    pub expected: ColumnId,
    /// Observed −log10 p per variant, in the same order.
    pub observed: ColumnId,
}

impl QqPlot {
    pub fn new(expected: impl Into<ColumnId>, observed: impl Into<ColumnId>) -> Self {
        Self {
            expected: expected.into(),
            observed: observed.into(),
        }
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let expected = facts(r, &self.expected)?;
        let observed = facts(r, &self.observed)?;
        let top_x = expected.range.map_or(1.0, |(_, hi)| hi).ceil().max(1.0);
        let top_y = (observed.range.map_or(1.0, |(_, hi)| hi).ceil() + 1.0).max(top_x);
        let mut chart = titled(
            width,
            height,
            "QQ plot",
            r"Expected $-\log_{10} p$",
            r"Observed $-\log_{10} p$",
        );
        chart.config_mut().legend.visible = false;
        chart.set_x_range(0.0, top_x);
        chart.set_y_range(0.0, top_y);
        chart.config_mut().annotations.items = vec![segment(
            (0.0, 0.0),
            (top_x, top_x),
            Color::from_rgb8(200, 40, 40),
            1.5,
        )];
        let series = vec![
            SeriesConfig::scatter("variants", self.expected.as_str(), self.observed.as_str())
                .color(Color::from_rgb8(31, 78, 140))
                .marker(crate::ScatterShape::CircleFilled, 3.0),
        ];
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

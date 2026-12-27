//! Clinical charts (#655, #676, #675, #683): Kaplan–Meier survival, forest,
//! swimmer and spider plots.

#[cfg(feature = "bar")]
use super::Class;
use super::{BioChart, INK, facts, padded, range_of, reference, titled};
use crate::config::LegendCorner;
use crate::data_config::{
    DataLineStyleConfig, DataScatterStyleConfig, LineInterpolation, XySeries,
};
use crate::{
    Annotation, AnnotationAxis, AnnotationKind, Color, ColumnId, DataRenderType, DockSide,
    Renderer, Result, ScatterShape, SeriesConfig, TableAnnotation, TableLine, TableStyle,
};

/// A row label of a table or a categorical axis, in the chart's ink.
fn table_title(text: &str) -> crate::text::RichText {
    crate::text::RichText::plain(text, INK, 15.0, "")
}

// ───── Kaplan–Meier ──────────────────────────────────────────────────────────

/// One arm of a [`KaplanMeier`] plot: its survival estimate as steps (the
/// host's), its censored patients as marks, and its number at risk.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct KaplanMeierArm {
    pub label: String,
    pub color: Color,
    /// The times of the estimate's steps, from 0.
    pub time: ColumnId,
    /// The survival after each step.
    pub survival: ColumnId,
    /// The censored patients' times and the survival there, for the marks.
    #[cfg_attr(feature = "serde", serde(default))]
    pub censored: Option<(ColumnId, ColumnId)>,
    /// The number at risk at each of [`KaplanMeier::at_risk_times`], as the
    /// table shows it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub at_risk: Vec<String>,
}

impl KaplanMeierArm {
    pub fn new(
        label: impl Into<String>,
        color: Color,
        time: impl Into<ColumnId>,
        survival: impl Into<ColumnId>,
    ) -> Self {
        Self {
            label: label.into(),
            color,
            time: time.into(),
            survival: survival.into(),
            censored: None,
            at_risk: Vec::new(),
        }
    }

    pub fn with_censored(
        mut self,
        time: impl Into<ColumnId>,
        survival: impl Into<ColumnId>,
    ) -> Self {
        self.censored = Some((time.into(), survival.into()));
        self
    }

    pub fn with_at_risk(mut self, at_risk: Vec<String>) -> Self {
        self.at_risk = at_risk;
        self
    }
}

/// Kaplan–Meier survival curves: each arm's estimate as a step line, its
/// censored patients as crosses in the arm's colour, and the number at
/// risk as a table under the x axis. The estimates are the host's.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct KaplanMeier {
    pub arms: Vec<KaplanMeierArm>,
    /// The times of the at-risk table's columns; empty draws no table.
    #[cfg_attr(feature = "serde", serde(default))]
    pub at_risk_times: Vec<f64>,
}

impl KaplanMeier {
    pub fn new(arms: Vec<KaplanMeierArm>) -> Self {
        Self {
            arms,
            at_risk_times: Vec::new(),
        }
    }

    pub fn with_at_risk_times(mut self, times: Vec<f64>) -> Self {
        self.at_risk_times = times;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let mut series = Vec::with_capacity(self.arms.len() * 2);
        let mut steps = Vec::with_capacity(self.arms.len());
        // Time from 0, or from the earliest time the host gives.
        let (mut start, mut end): (f64, f64) = (0.0, 0.0);
        for (k, arm) in self.arms.iter().enumerate() {
            if let Some((lo, hi)) = facts(r, &arm.time)?.range {
                start = start.min(lo);
                end = end.max(hi);
            }
            facts(r, &arm.survival)?;
            let line =
                SeriesConfig::line(format!("arm.{k}"), arm.time.as_str(), arm.survival.as_str())
                    .label(&arm.label)
                    .color(arm.color)
                    .width(2.5)
                    .interpolation(LineInterpolation::StepPost);
            steps.push(line.clone());
            series.push(line);
            if let Some((time, survival)) = &arm.censored {
                if let Some((lo, hi)) = facts(r, time)?.range {
                    start = start.min(lo);
                    end = end.max(hi);
                }
                facts(r, survival)?;
                series.push(
                    SeriesConfig::scatter(
                        format!("arm.{k}.censored"),
                        time.as_str(),
                        survival.as_str(),
                    )
                    .color(arm.color)
                    .marker(ScatterShape::Plus, 9.0),
                );
            }
        }
        let end = self
            .at_risk_times
            .iter()
            .copied()
            .fold(end, f64::max)
            .max(f64::MIN_POSITIVE);
        let mut chart = titled(
            width,
            height,
            "Overall survival",
            "Time",
            "Survival probability",
        );
        chart.set_x_range(start, end);
        chart.set_y_range(0.0, 1.05);
        if !self.at_risk_times.is_empty() {
            let lines = self
                .arms
                .iter()
                .map(|arm| TableLine::new(arm.label.clone(), arm.at_risk.clone()))
                .collect();
            let table = TableAnnotation::new(
                AnnotationAxis::X,
                DockSide::Bottom,
                // Past the tick labels and the axis title.
                76.0,
                self.at_risk_times.clone(),
                lines,
            )
            .with_title(Some(table_title("Number at risk")))
            .with_style(TableStyle::new().with_font_size(15.0).with_line_gap(8.0));
            chart.config_mut().annotations.items =
                vec![Annotation::new(AnnotationKind::Table(table))];
        }
        // The legend names the arms; the censor marks share their colour.
        let mut chart = chart.with_legend_from(&steps);
        chart.config_mut().legend.corner = LegendCorner::TopRight;
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

// ───── Forest ────────────────────────────────────────────────────────────────

/// The pooled estimate of a [`ForestPlot`], drawn as a diamond over its
/// interval on its row.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ForestRow {
    /// The row it sits on: an index into [`ForestPlot::names`].
    pub row: f64,
    pub estimate: f64,
    pub low: f64,
    pub high: f64,
}

/// A forest plot: each study's estimate as a square and its interval as a
/// bar, on a categorical y axis of the host's row names, the null value as
/// a line, a pooled estimate as a diamond, and value columns as a table
/// right of the plot. The estimates, intervals and pooled estimate are the
/// host's.
///
/// Row `k` of the `row` column sits at `names[k]`, row 0 at the bottom; a
/// pooled estimate takes a row of its own, named in `names`, which the
/// columns leave out.
#[cfg(feature = "bar")]
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ForestPlot {
    pub names: Vec<String>,
    /// The row per study, an index into `names`.
    pub row: ColumnId,
    pub estimate: ColumnId,
    pub low: ColumnId,
    pub high: ColumnId,
    #[cfg_attr(feature = "serde", serde(default))]
    pub pooled: Option<ForestRow>,
    /// The table's columns, one cell per name, in the order of `names`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub columns: Vec<TableLine>,
    /// A logarithmic x axis, for ratios.
    #[cfg_attr(feature = "serde", serde(default))]
    pub log_scale: bool,
    /// The value of no effect, drawn as a line (1 for a ratio).
    #[cfg_attr(feature = "serde", serde(default))]
    pub null_value: Option<f64>,
}

#[cfg(feature = "bar")]
impl ForestPlot {
    pub fn new(
        names: Vec<String>,
        row: impl Into<ColumnId>,
        estimate: impl Into<ColumnId>,
        low: impl Into<ColumnId>,
        high: impl Into<ColumnId>,
    ) -> Self {
        Self {
            names,
            row: row.into(),
            estimate: estimate.into(),
            low: low.into(),
            high: high.into(),
            pooled: None,
            columns: Vec::new(),
            log_scale: false,
            null_value: None,
        }
    }

    /// Ratios on a logarithmic axis, with the line at 1.
    pub fn ratios(mut self) -> Self {
        self.log_scale = true;
        self.null_value = Some(1.0);
        self
    }

    pub fn with_pooled(mut self, pooled: Option<ForestRow>) -> Self {
        self.pooled = pooled;
        self
    }

    pub fn with_columns(mut self, columns: Vec<TableLine>) -> Self {
        self.columns = columns;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        use crate::config::{AxisScale, TickVisibility};
        use crate::data_config::{BarGroups, CategoryBarDirection};
        use crate::{Anchor, Category, RangeBarSeries, ShapeStyle};
        facts(r, &self.row)?;
        facts(r, &self.estimate)?;
        let mut span = range_of(r, [self.low.as_str(), self.high.as_str()])?;
        if let Some(p) = self.pooled {
            span = Some(span.map_or((p.low, p.high), |(lo, hi)| (lo.min(p.low), hi.max(p.high))));
        }
        let (lo, hi) = if self.log_scale {
            let (lo, hi) = span.unwrap_or((0.5, 2.0));
            let lo = lo.max(f64::MIN_POSITIVE);
            (lo / 1.15, hi * 1.15)
        } else {
            padded(span, 0.08, (-1.0, 1.0))
        };
        let blue = Color::from_rgb8(36, 110, 190);
        let mut intervals = RangeBarSeries::new(Color::from_rgb8(40, 52, 70), self.low.as_str());
        intervals.style.texture_strength = 0.0;
        intervals.style.gloss = 0.0;
        let series = vec![
            SeriesConfig::new(
                "intervals",
                self.row.as_str(),
                self.high.as_str(),
                DataRenderType::RangeBars(intervals),
            ),
            SeriesConfig::scatter("estimates", self.estimate.as_str(), self.row.as_str())
                .color(blue)
                .marker(ScatterShape::SquareFilled, 11.0),
        ];
        let mut chart = titled(width, height, "Forest plot", "Estimate", "");
        {
            let config = chart.config_mut();
            if self.log_scale {
                config.bottom_x.scale = AxisScale::Logarithmic;
            }
            config.grid.show_major_y = false;
            config.grid.show_minor_x = false;
            config.grid.show_minor_y = false;
            config.legend.visible = false;
            config.left_y.categories = Some(
                self.names
                    .iter()
                    .enumerate()
                    .map(|(k, name)| Category::new(format!("row{k}"), name.as_str()))
                    .collect::<Vec<_>>()
                    .into(),
            );
            config.left_y.tick = TickVisibility::None;
            // The intervals are thin bars across the rows.
            config.set_bar_groups(Some(
                BarGroups::new()
                    .with_direction(CategoryBarDirection::Horizontal)
                    .with_group_width(0.1)
                    .with_bar_gap(0.0),
            ));
        }
        chart.set_x_range(lo, hi);
        if self.log_scale {
            // Labelled ticks at the ratios a reader looks for; the one at 1
            // replaces the axis' own decade label.
            const RATIOS: [f64; 13] = [
                0.05, 0.1, 0.2, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 4.0, 5.0, 10.0, 20.0,
            ];
            chart.config_mut().bottom_x.extra_ticks =
                RATIOS
                    .iter()
                    .filter(|&&v| v >= lo && v <= hi)
                    .map(|&v| {
                        crate::config::ExtraTick::new(v).with_text(Some(
                            crate::text::RichText::plain(&format!("{v}"), INK, 16.0, ""),
                        ))
                    })
                    .collect();
        }
        let mut notes = Vec::new();
        if let Some(value) = self.null_value {
            notes.push(Annotation::reference_line(
                AnnotationAxis::X,
                value,
                Color::from_rgb8(90, 90, 90),
                1.2,
            ));
        }
        if let Some(p) = self.pooled {
            let corner = |x: f64, y: f64| Anchor::Data { x, y };
            notes.push(Annotation::new(AnnotationKind::Polygon {
                vertices: vec![
                    corner(p.low, p.row),
                    corner(p.estimate, p.row + 0.32),
                    corner(p.high, p.row),
                    corner(p.estimate, p.row - 0.32),
                ],
                style: ShapeStyle::new().with_fill(Some(Color::from_rgb8(200, 60, 45))),
            }));
        }
        if !self.columns.is_empty() {
            let table = TableAnnotation::new(
                AnnotationAxis::Y,
                DockSide::Right,
                24.0,
                (0..self.names.len()).map(|k| k as f64).collect(),
                self.columns.clone(),
            )
            .with_style(TableStyle::new().with_font_size(15.0).with_line_gap(28.0));
            notes.push(Annotation::new(AnnotationKind::Table(table)));
        }
        chart.config_mut().annotations.items = notes;
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

// ───── Swimmer ───────────────────────────────────────────────────────────────

/// One kind of event on a [`SwimmerPlot`]: a marker at each of the host's
/// (time, row) pairs.
#[cfg(feature = "bar")]
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SwimmerEvent {
    pub label: String,
    pub shape: ScatterShape,
    pub color: Color,
    pub time: ColumnId,
    pub row: ColumnId,
}

#[cfg(feature = "bar")]
impl SwimmerEvent {
    pub fn new(
        label: impl Into<String>,
        shape: ScatterShape,
        color: Color,
        time: impl Into<ColumnId>,
        row: impl Into<ColumnId>,
    ) -> Self {
        Self {
            label: label.into(),
            shape,
            color,
            time: time.into(),
            row: row.into(),
        }
    }
}

/// A swimmer plot: each patient's time on treatment as a horizontal bar on
/// a categorical axis of their names, coloured by the host's response
/// code, with event markers on the patients' rows.
///
/// Row `k` of the columns sits at `names[k]`, row 0 at the bottom.
#[cfg(feature = "bar")]
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SwimmerPlot {
    pub names: Vec<String>,
    pub row: ColumnId,
    pub start: ColumnId,
    pub end: ColumnId,
    /// The response code per patient, an index into `responses`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub response: Option<ColumnId>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub responses: Vec<Class>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub events: Vec<SwimmerEvent>,
}

#[cfg(feature = "bar")]
impl SwimmerPlot {
    pub fn new(
        names: Vec<String>,
        row: impl Into<ColumnId>,
        start: impl Into<ColumnId>,
        end: impl Into<ColumnId>,
    ) -> Self {
        Self {
            names,
            row: row.into(),
            start: start.into(),
            end: end.into(),
            response: None,
            responses: Vec::new(),
            events: Vec::new(),
        }
    }

    pub fn with_response(mut self, column: impl Into<ColumnId>, responses: Vec<Class>) -> Self {
        self.response = Some(column.into());
        self.responses = responses;
        self
    }

    pub fn with_events(mut self, events: Vec<SwimmerEvent>) -> Self {
        self.events = events;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        use crate::config::TickVisibility;
        use crate::data_config::{BarGroups, CategoryBarDirection, RangeColor, RangeStateStyle};
        use crate::{Category, RangeBarSeries};
        facts(r, &self.row)?;
        // From 0, or from the earliest start or event the host gives.
        let (mut start, mut end) = range_of(r, [self.start.as_str(), self.end.as_str()])?
            .map_or((0.0, 1.0), |(lo, hi)| (lo.min(0.0), hi));
        let mut bars = RangeBarSeries::new(Color::from_rgb8(120, 120, 120), self.start.as_str());
        if let Some(column) = &self.response {
            facts(r, column)?;
            bars.color_by = RangeColor::State {
                column: column.clone(),
                styles: self
                    .responses
                    .iter()
                    .map(|c| RangeStateStyle::new(c.color))
                    .collect(),
            };
        }
        let mut series = Vec::with_capacity(1 + self.events.len());
        series.push(SeriesConfig::new(
            "bars",
            self.row.as_str(),
            self.end.as_str(),
            DataRenderType::RangeBars(bars),
        ));
        for (k, event) in self.events.iter().enumerate() {
            if let Some((lo, hi)) = facts(r, &event.time)?.range {
                start = start.min(lo);
                end = end.max(hi);
            }
            facts(r, &event.row)?;
            series.push(
                SeriesConfig::new(
                    format!("events.{k}"),
                    event.time.as_str(),
                    event.row.as_str(),
                    DataRenderType::Xy(XySeries::scatter(
                        DataScatterStyleConfig::new()
                            .with_point_color(event.color)
                            .with_point_shape(event.shape.clone())
                            .with_point_size(10.0),
                    )),
                )
                .label(&event.label),
            );
        }
        let mut chart = titled(width, height, "Time on treatment", "Time", "Patient");
        let pad = (end - start) * 0.04;
        chart.set_x_range(
            if start < 0.0 { start - pad } else { 0.0 },
            (end + pad).max(start + f64::MIN_POSITIVE),
        );
        {
            let config = chart.config_mut();
            config.left_y.categories = Some(
                self.names
                    .iter()
                    .enumerate()
                    .map(|(k, name)| Category::new(format!("row{k}"), name.as_str()))
                    .collect::<Vec<_>>()
                    .into(),
            );
            config.left_y.tick = TickVisibility::None;
            config.grid.show_major_y = false;
            config.set_bar_groups(Some(
                BarGroups::new()
                    .with_direction(CategoryBarDirection::Horizontal)
                    .with_group_width(0.62)
                    .with_bar_gap(0.0),
            ));
        }
        if self.response.is_some() {
            for c in &self.responses {
                chart = chart.with_legend_swatch(&c.label, c.color);
            }
        }
        let mut chart = chart.with_legend_from(&series);
        chart.config_mut().legend.corner = LegendCorner::BottomRight;
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

// ───── Spider ────────────────────────────────────────────────────────────────

/// One group of a [`SpiderPlot`]: its patients' lines, one after another
/// in the same columns, broken by NaN between patients.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpiderGroup {
    pub label: String,
    pub color: Color,
    pub time: ColumnId,
    pub change: ColumnId,
}

impl SpiderGroup {
    pub fn new(
        label: impl Into<String>,
        color: Color,
        time: impl Into<ColumnId>,
        change: impl Into<ColumnId>,
    ) -> Self {
        Self {
            label: label.into(),
            color,
            time: time.into(),
            change: change.into(),
        }
    }
}

/// A spider plot: each patient's change from baseline at each scan, one
/// line series per group, over zero and the response thresholds (+20 % and
/// −30 % by default).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpiderPlot {
    pub groups: Vec<SpiderGroup>,
    #[cfg_attr(feature = "serde", serde(default = "spider_thresholds"))]
    pub thresholds: Vec<f64>,
}

fn spider_thresholds() -> Vec<f64> {
    vec![20.0, -30.0]
}

impl Default for SpiderPlot {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl SpiderPlot {
    pub fn new(groups: Vec<SpiderGroup>) -> Self {
        Self {
            groups,
            thresholds: spider_thresholds(),
        }
    }

    pub fn with_thresholds(mut self, thresholds: Vec<f64>) -> Self {
        self.thresholds = thresholds;
        self
    }

    pub fn build(&self, r: &Renderer, width: u32, height: u32) -> Result<BioChart> {
        let time = range_of(r, self.groups.iter().map(|g| g.time.as_str()))?;
        let mut change = range_of(r, self.groups.iter().map(|g| g.change.as_str()))?;
        for &t in &self.thresholds {
            change = Some(change.map_or((t, t), |(lo, hi)| (lo.min(t), hi.max(t))));
        }
        let (y_lo, y_hi) = padded(change, 0.08, (-100.0, 100.0));
        // From 0, or from the earliest time the host gives (screening).
        let (t_lo, t_hi) = time.map_or((0.0, 1.0), |(lo, hi)| (lo.min(0.0), hi.max(0.0)));
        let pad = (t_hi - t_lo) * 0.04;
        let x_lo = if t_lo < 0.0 { t_lo - pad } else { 0.0 };
        let x_hi = (t_hi + pad).max(x_lo + f64::MIN_POSITIVE);
        let series: Vec<SeriesConfig> = self
            .groups
            .iter()
            .enumerate()
            .map(|(k, g)| {
                SeriesConfig::new(
                    format!("group.{k}"),
                    g.time.as_str(),
                    g.change.as_str(),
                    DataRenderType::Xy(XySeries::new(
                        Some(
                            DataScatterStyleConfig::new()
                                .with_point_color(g.color)
                                .with_point_shape(ScatterShape::CircleFilled)
                                .with_point_size(5.0),
                        ),
                        Some(
                            DataLineStyleConfig::new()
                                .with_line_color(g.color)
                                .with_line_width(1.6),
                        ),
                    )),
                )
                .label(&g.label)
            })
            .collect();
        let mut chart = titled(
            width,
            height,
            "Change in target lesions",
            "Time",
            "Change from baseline (%)",
        );
        chart.set_x_range(x_lo, x_hi);
        chart.set_y_range(y_lo, y_hi);
        let mut notes = Vec::with_capacity(1 + self.thresholds.len());
        notes.push(Annotation::reference_line(
            AnnotationAxis::Y,
            0.0,
            Color::from_rgb8(60, 60, 60),
            1.2,
        ));
        notes.extend(
            self.thresholds
                .iter()
                .map(|&t| reference(AnnotationAxis::Y, t, true)),
        );
        chart.config_mut().annotations.items = notes;
        let mut chart = chart.with_legend_from(&series);
        chart.config_mut().legend.corner = LegendCorner::TopRight;
        super::finish(&mut chart);
        Ok((chart, series))
    }
}

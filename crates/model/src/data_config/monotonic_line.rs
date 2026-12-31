//! The monotonic-x line series (#271): one channel of a monotonic group,
//! drawn as a line through the group's M4 envelope.

use super::*;

/// One channel of a monotonic group (#271), drawn as a line.
///
/// A monotonic group is evenly spaced data, `x = start + i * interval`,
/// that the host lends to the renderer through a
/// [`MonotonicSource`](crate::monotonic::MonotonicSource) on every call
/// (`set_monotonic`, `append_monotonic`); the document never holds it. The
/// renderer reduces each pixel column to its M4 points (first, lowest,
/// highest, last) on the CPU and keeps only that envelope, sized by the plot
/// width, never by the sample count. See `MONOTONIC.md` in this crate.
///
/// The series names its group and the channel of the group it draws. Its
/// `x_column` and `y_column` are the ids of the two pool columns the
/// renderer keeps the drawn envelope in, written by every call and read by
/// the line pipeline like any line's columns. They are renderer-owned: the
/// host never uploads them, and one pair belongs to one series of one chart
/// (the helper `SeriesConfig::monotonic_line` names them after the series
/// id, [`SeriesConfig::monotonic_column_ids`]).
///
/// The line is linear: `line.interpolation` must be `Linear`. It may fill
/// to a baseline (`line.fill` is `None` or `LineFill::ToBaseline`, #532),
/// drawn under the envelope by the ordinary line fill; a fill to another
/// series (`LineFill::ToSeries`) is refused. The chart's x axis must be linear,
/// numeric and unbroken (#271); the series is refused on polar, ternary,
/// parallel and 3D charts.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct MonotonicLineSeries {
    /// The group the series reads: the name its calls supply the source
    /// under.
    pub group: String,
    /// The channel of the group's source this series draws, `0`-based.
    pub channel: usize,
    /// The line the envelope is drawn with.
    pub line: DataLineStyleConfig,
    /// Whether the group follows its newest samples (#587): set by a full
    /// call with a trailing range, cleared by a full call with any other
    /// range. While it is set, every append slides the window by the new
    /// samples' span, so the x range keeps showing the last `span` data
    /// units. Every series of a group follows alike. A document saved
    /// while following reopens following: its x range is the last window.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub follow: Option<MonotonicFollow>,
    /// Whether the y range follows the view: after every call that moves
    /// the group's x-to-pixel mapping (`set_monotonic` with any range,
    /// `append_monotonic`, `resize`, `fit_layout`) and when it is turned on,
    /// each y axis the group draws on is fitted, padded by 5 % on each
    /// side, to the lowest and highest value every monotonic series on that
    /// axis keeps in the plot, as `MonotonicRange::Autoscale` fits it. The
    /// envelope keeps every column's true extremes, so the fit is the exact
    /// range of the samples in view. Every series of a group fits alike.
    /// `false` (the default, absent in JSON) leaves the y range to the host.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "crate::annotation::is_false")
    )]
    pub fit_y: bool,
}

/// How a monotonic group follows its newest samples (#587): the x range is
/// the last `span` data units, `[newest − span, newest]`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct MonotonicFollow {
    /// The width of the window, in x data units: finite and positive.
    pub span: f64,
}

impl MonotonicFollow {
    /// A window of the last `span` data units.
    pub fn new(span: f64) -> Self {
        Self { span }
    }
}

impl MonotonicLineSeries {
    /// Channel `channel` of the monotonic group `group`, drawn with `line`.
    pub fn new(group: impl Into<String>, channel: usize, line: DataLineStyleConfig) -> Self {
        Self {
            group: group.into(),
            channel,
            line,
            follow: None,
            fit_y: false,
        }
    }

    /// Sets [`Self::group`], for chained construction.
    pub fn with_group(mut self, group: String) -> Self {
        self.group = group;
        self
    }

    /// Sets [`Self::channel`], for chained construction.
    pub fn with_channel(mut self, channel: usize) -> Self {
        self.channel = channel;
        self
    }

    /// Sets [`Self::line`], for chained construction.
    pub fn with_line(mut self, line: DataLineStyleConfig) -> Self {
        self.line = line;
        self
    }

    /// Sets [`Self::follow`], for chained construction.
    pub fn with_follow(mut self, follow: Option<MonotonicFollow>) -> Self {
        self.follow = follow;
        self
    }

    /// Sets [`Self::fit_y`], for chained construction.
    pub fn with_fit_y(mut self, fit_y: bool) -> Self {
        self.fit_y = fit_y;
        self
    }
}

impl MonotonicLineSeries {
    /// The rules one monotonic series is held to on its own: a named group,
    /// a linear line with no fill or a fill to a baseline, and two distinct, named envelope
    /// columns. The chart rules (the x axis, the chart kind) are checked
    /// with the chart (`crate::config::Config::validate_monotonic_series`).
    pub fn validate(&self, series: &SeriesConfig) -> Result<(), crate::ConfigError> {
        self.validate_rule(series)
            .map_err(|kind| crate::ConfigError::series(&series.series_id, "render_type", kind))
    }

    /// The rule behind [`Self::validate`], as a bare [`crate::RuleKind`].
    pub(crate) fn validate_rule(&self, series: &SeriesConfig) -> Result<(), crate::RuleKind> {
        if self.group.is_empty() {
            return Err(crate::RuleKind::MonotonicGroupEmpty);
        }
        if !self.line.interpolation.is_linear() {
            return Err(crate::RuleKind::MonotonicInterpolation);
        }
        // A fill to a baseline is drawn under the envelope (#532). A fill to
        // another series would pair two envelopes row by row, and their kept
        // points need not share x.
        if matches!(self.line.fill, Some(LineFill::ToSeries(_))) {
            return Err(crate::RuleKind::MonotonicFill);
        }
        self.line.validate_fill_pattern_rule()?;
        if series.x_column.is_empty()
            || series.y_column.is_empty()
            || series.x_column == series.y_column
        {
            return Err(crate::RuleKind::MonotonicColumns);
        }
        if self
            .follow
            .is_some_and(|follow| !(follow.span.is_finite() && follow.span > 0.0))
        {
            return Err(crate::RuleKind::MonotonicFollowSpan);
        }
        Ok(())
    }
}

impl DataRenderType {
    /// The monotonic line series' fields (#271), `None` for every other
    /// kind.
    pub fn monotonic_line(&self) -> Option<&MonotonicLineSeries> {
        match self {
            DataRenderType::MonotonicLine(series) => Some(series),
            _ => None,
        }
    }
}

impl SeriesConfig {
    /// The monotonic line series' fields (#271), `None` for every other
    /// kind.
    pub fn monotonic(&self) -> Option<&MonotonicLineSeries> {
        self.render_type.monotonic_line()
    }

    /// The pool column ids the helper `SeriesConfig::monotonic_line` gives
    /// the envelope of series `series_id`: `<series_id>.monotonic.x` and
    /// `<series_id>.monotonic.y`.
    pub fn monotonic_column_ids(series_id: &str) -> (String, String) {
        (
            format!("{series_id}.monotonic.x"),
            format!("{series_id}.monotonic.y"),
        )
    }
}

impl crate::config::Config {
    /// The chart rules of monotonic series (#271): each series' own rules
    /// ([`MonotonicLineSeries::validate`]), envelope columns no other
    /// series of the chart reads, and an x axis the source can be drawn on:
    /// linear, numeric (not categorical) and unbroken, on a rectangular 2D
    /// chart (not ternary, parallel or 3D; polar is refused by
    /// [`Self::validate_series_on_polar`]). A subplot's series is checked
    /// against the subplot's x axis.
    pub(crate) fn validate_monotonic_series(
        &self,
        series: &[SeriesConfig],
    ) -> Result<(), crate::RuleKind> {
        for (index, item) in series.iter().enumerate() {
            let Some(monotonic) = item.monotonic() else {
                continue;
            };
            // A build without the `monotonic` feature reduces and draws no
            // monotonic series, so it refuses them by name (#620).
            if cfg!(not(feature = "monotonic")) {
                return Err(crate::RuleKind::FeatureDisabled {
                    feature: "monotonic".into(),
                });
            }
            monotonic.validate_rule(item)?;
            // A group follows as one (#587): its appends slide together.
            if series.iter().any(|other| {
                other
                    .monotonic()
                    .is_some_and(|m| m.group == monotonic.group && m.follow != monotonic.follow)
            }) {
                return Err(crate::RuleKind::MonotonicFollowMixed);
            }
            // A group fits its y range as one: its series share every call.
            if series.iter().any(|other| {
                other
                    .monotonic()
                    .is_some_and(|m| m.group == monotonic.group && m.fit_y != monotonic.fit_y)
            }) {
                return Err(crate::RuleKind::MonotonicFitYMixed);
            }
            let shared = series.iter().enumerate().any(|(other, s)| {
                let mut reads = false;
                if other != index {
                    s.visit_columns(&mut |id| {
                        reads |= id == item.x_column || id == item.y_column;
                    });
                }
                reads
            });
            if shared {
                return Err(crate::RuleKind::MonotonicColumnsShared);
            }
            if self.ternary().is_some() || self.parallel().is_some() || self.view_3d().is_some() {
                return Err(crate::RuleKind::MonotonicChartKind);
            }
            // The x axis the series is drawn against: its subplot's, and
            // within that chart its overlay's own while `link_x` is off.
            let (chart, overlay) = match self.layer_of_series(&item.series_id) {
                crate::layer::LayerRef::Subplot(i) => {
                    (self.subplots.get(i).map(|subplot| &subplot.config), None)
                }
                crate::layer::LayerRef::SubplotOverlay(i, j) => {
                    (self.subplots.get(i).map(|subplot| &subplot.config), Some(j))
                }
                crate::layer::LayerRef::Overlay(j) => (None, Some(j)),
                _ => (None, None),
            };
            let (x_axis, _) = chart.unwrap_or(self).scaling_axes(overlay);
            if x_axis.scale != crate::config::AxisScale::Linear
                || x_axis.categories.is_some()
                || x_axis
                    .breaks
                    .as_ref()
                    .is_some_and(|breaks| !breaks.ranges.is_empty())
            {
                return Err(crate::RuleKind::MonotonicXAxis);
            }
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "helpers", feature = "monotonic"))]
mod tests {
    use super::*;
    use crate::RuleKind;

    fn series() -> SeriesConfig {
        SeriesConfig::monotonic_line("a", "daq", 1)
    }

    fn with(edit: impl FnOnce(&mut MonotonicLineSeries)) -> SeriesConfig {
        let mut item = series();
        if let DataRenderType::MonotonicLine(monotonic) = &mut item.render_type {
            edit(monotonic);
        }
        item
    }

    #[test]
    fn the_helper_names_the_group_channel_and_envelope_columns() {
        let item = series();
        let monotonic = item.monotonic().expect("monotonic");
        assert_eq!((monotonic.group.as_str(), monotonic.channel), ("daq", 1));
        assert_eq!(
            (item.x_column.to_string(), item.y_column.to_string()),
            SeriesConfig::monotonic_column_ids("a")
        );
        assert_eq!(monotonic.validate_rule(&item), Ok(()));
        assert!(SeriesConfig::line("b", "x", "y").monotonic().is_none());
    }

    #[test]
    fn a_series_is_refused_without_a_group_a_linear_line_or_its_columns() {
        let empty = with(|m| m.group.clear());
        let step = with(|m| m.line.interpolation = LineInterpolation::StepPre);
        let fill = with(|m| m.line.fill = Some(LineFill::ToSeries("b".into())));
        let check = |item: &SeriesConfig| item.monotonic().expect("monotonic").validate_rule(item);
        assert_eq!(check(&empty), Err(RuleKind::MonotonicGroupEmpty));
        assert_eq!(check(&step), Err(RuleKind::MonotonicInterpolation));
        assert_eq!(check(&fill), Err(RuleKind::MonotonicFill));
        let mut same = series();
        same.y_column = same.x_column.clone();
        assert_eq!(check(&same), Err(RuleKind::MonotonicColumns));
    }

    /// A fill to a baseline is accepted (#532), below, inside or above the
    /// data; a fill to another series is still refused.
    #[test]
    fn a_fill_to_a_baseline_is_accepted_and_to_a_series_refused() {
        let check = |item: &SeriesConfig| item.monotonic().expect("monotonic").validate_rule(item);
        for baseline in [-1e9, 0.0, 2.5] {
            let item = with(|m| m.line.fill = Some(LineFill::ToBaseline(baseline)));
            assert_eq!(check(&item), Ok(()));
            let config = crate::default::default_config();
            assert_eq!(config.validate_monotonic_series(&[item]), Ok(()));
        }
        let to_series = with(|m| m.line.fill = Some(LineFill::ToSeries("b".into())));
        assert_eq!(check(&to_series), Err(RuleKind::MonotonicFill));
        let error = to_series
            .monotonic()
            .expect("monotonic")
            .validate(&to_series);
        assert_eq!(error.expect_err("to series").kind, RuleKind::MonotonicFill);
    }

    #[test]
    fn the_chart_refuses_shared_columns_and_an_unsupported_x_axis() {
        let config = crate::default::default_config();
        assert_eq!(config.validate_monotonic_series(&[series()]), Ok(()));
        let item = series();
        let reader = SeriesConfig::line("b", item.x_column.clone(), "y");
        assert_eq!(
            config.validate_monotonic_series(&[item, reader]),
            Err(RuleKind::MonotonicColumnsShared)
        );
        let mut log = config.clone();
        log.bottom_x.scale = crate::config::AxisScale::Logarithmic;
        assert_eq!(
            log.validate_monotonic_series(&[series()]),
            Err(RuleKind::MonotonicXAxis)
        );
        let error = log.validate_series(&[series()]).expect_err("log x");
        assert_eq!(error.kind, RuleKind::MonotonicXAxis);
        assert_eq!(error.field, "monotonic");
    }

    /// The kind round-trips byte-identically, and a document without a
    /// monotonic series serializes as before (the variant is additive).
    #[cfg(feature = "serde")]
    #[test]
    fn the_series_round_trips_byte_identically() {
        let item = series().width(2.0);
        let json = serde_json::to_string(&item).expect("serialize");
        assert!(json.contains("MonotonicLine"), "{json}");
        assert!(json.contains("\"group\":\"daq\""), "{json}");
        let back: SeriesConfig = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, item);
        assert_eq!(serde_json::to_string(&back).expect("serialize"), json);
        // A fill to a baseline (#532) round-trips in the line's own form.
        let filled = series()
            .fill_to(-0.5)
            .fill_color(Color::new(0.2, 0.4, 0.6, 0.3));
        let json = serde_json::to_string(&filled).expect("serialize");
        assert!(json.contains("\"ToBaseline\":-0.5"), "{json}");
        let back: SeriesConfig = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, filled);
        assert_eq!(serde_json::to_string(&back).expect("serialize"), json);
    }
}

/// Without the `monotonic` feature a monotonic line series is refused by
/// name (#620).
#[cfg(all(test, feature = "helpers", not(feature = "monotonic")))]
#[test]
fn a_monotonic_series_is_refused_without_the_feature() {
    let config = crate::defaults::config();
    let series = vec![SeriesConfig::monotonic_line("a", "daq", 1)];
    let error = config.validate_series(&series).unwrap_err();
    assert_eq!(
        error.kind,
        crate::RuleKind::FeatureDisabled {
            feature: "monotonic".into()
        }
    );
}

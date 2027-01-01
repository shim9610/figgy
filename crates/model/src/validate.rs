//! One place for every rule a chart's configuration and its series list are
//! held to before a renderer accepts them (#160).
//!
//! [`Config::validate_chart`] checks the chart alone: its target, its axes,
//! overlays, subplots, layout, texts, annotations and line offset layout.
//! [`Config::validate_series`] checks a series list against the chart: every
//! chart-wide series rule (category bars, box plots, range bars, radar,
//! ternary, parallel, 3D, hexagonal grids, line offsets, polar axes) and the
//! series ids. Both return a [`ConfigError`] that names the field and, for a
//! series rule, the series it is about. The renderer adds only what needs
//! its column pool (registered columns, lengths, GPU limits).

use crate::config::{AxisOptions, AxisScale, Config};
use crate::data_config::{DataRenderType, SeriesConfig};

/// Why a chart's configuration or series list is refused: the series it is
/// about, the field and the rule ([`ConfigError::kind`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConfigError {
    /// The series the rule refused, `None` for a rule on the chart itself.
    pub series_id: Option<String>,
    /// The config field or rule family that failed, such as `"bottom_x"`,
    /// `"layout"` or `"category_bars"`.
    pub field: &'static str,
    /// Which rule failed; its `Display` is the sentence (#215).
    pub kind: crate::RuleKind,
}

impl ConfigError {
    /// A rule on the chart itself, or on a part that names no series.
    pub(crate) fn chart(field: &'static str, kind: crate::RuleKind) -> Self {
        Self {
            series_id: None,
            field,
            kind,
        }
    }

    /// A rule on the series `series_id`.
    pub(crate) fn series(series_id: &str, field: &'static str, kind: crate::RuleKind) -> Self {
        Self {
            series_id: Some(series_id.to_owned()),
            field,
            kind,
        }
    }

    /// The series the rule refused, `None` for a rule on the chart itself.
    pub fn series_id(&self) -> Option<&str> {
        self.series_id.as_deref()
    }

    /// The config field or rule family that failed, such as `"bottom_x"`,
    /// `"layout"` or `"category_bars"`.
    pub fn field(&self) -> &'static str {
        self.field
    }

    /// Which rule failed; its `Display` is the sentence, its
    /// [`RuleKind::code`](crate::RuleKind::code) the stable code.
    pub fn kind(&self) -> &crate::RuleKind {
        &self.kind
    }

    /// The rule, by value.
    pub fn into_kind(self) -> crate::RuleKind {
        self.kind
    }

    /// The rule's sentence, for a host that only wants text.
    pub fn reason(&self) -> String {
        self.kind.to_string()
    }
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.series_id {
            Some(id) => write!(f, "series {id:?} ({}): {}", self.field, self.kind),
            None => write!(f, "{}: {}", self.field, self.kind),
        }
    }
}

impl std::error::Error for ConfigError {}

/// An axis range's own rules: categories well formed, a finite crossing, a
/// category band fill with channels in `0..=1`, and for a value axis finite, increasing bounds that are positive on a
/// logarithmic scale.
fn validate_axis_range(field: &'static str, axis: &AxisOptions) -> Result<(), ConfigError> {
    let fail = |reason| Err(ConfigError::chart(field, reason));
    if let Err(reason) = axis.validate_categories_rule() {
        return fail(reason);
    }
    if let Err(reason) = axis.validate_breaks_rule() {
        return fail(reason);
    }
    if let Err(reason) = axis.validate_unit_rule() {
        return fail(reason);
    }
    if axis.cross_at.is_some_and(|v| !v.is_finite()) {
        return fail(crate::RuleKind::AxisCrossAt);
    }
    if let Some(genomic) = &axis.genomic {
        // Without the `genomic` feature the renderer draws no genomic
        // axis, so it refuses one by name (#620, #645).
        if cfg!(not(feature = "genomic")) {
            return fail(crate::RuleKind::FeatureDisabled {
                feature: "genomic".into(),
            });
        }
        if let Err(error) = genomic.validate() {
            return fail(match error {
                crate::genomic::GenomicAxisError::Empty => crate::RuleKind::GenomicAxisEmpty,
                crate::genomic::GenomicAxisError::SegmentLength => {
                    crate::RuleKind::GenomicSegmentLength
                }
                crate::genomic::GenomicAxisError::Order => crate::RuleKind::GenomicOrder,
                crate::genomic::GenomicAxisError::GapFraction => {
                    crate::RuleKind::GenomicGapFraction
                }
                crate::genomic::GenomicAxisError::Rows => crate::RuleKind::GenomicRows,
                crate::genomic::GenomicAxisError::Compress => crate::RuleKind::GenomicCompress,
            });
        }
        // A genomic axis is linear in the drawn genome coordinate (#645).
        if !matches!(axis.scale, AxisScale::Linear)
            || axis.categories.is_some()
            || axis.breaks.is_some()
            || axis.unit.is_some()
        {
            return fail(crate::RuleKind::GenomicAxisScale);
        }
    }
    if let Err(reason) = axis.validate_extra_ticks_rule() {
        return fail(reason);
    }
    if let crate::format::LabelFormat::Timestamp(format) = &axis.label_style.format
        && let Err(reason) = format.validate_rule()
    {
        return fail(reason);
    }
    if axis.category_bands.is_some_and(|bands| {
        let c = bands.fill;
        ![c.r, c.g, c.b, c.a]
            .into_iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(&v))
    }) {
        return fail(crate::RuleKind::CategoryBandsFill);
    }
    // A categorical axis maps its category range; `min` / `max` are ignored
    // there.
    if axis.categories.is_some() {
        return match axis.category_window {
            Some([from, to]) if !(from.is_finite() && to.is_finite() && from < to) => {
                fail(crate::RuleKind::CategoryWindow)
            }
            _ => Ok(()),
        };
    }
    if !axis.min.is_finite() || !axis.max.is_finite() {
        return fail(crate::RuleKind::AxisBoundsNotFinite);
    }
    if axis.max <= axis.min {
        return fail(crate::RuleKind::AxisBoundsOrder);
    }
    if matches!(axis.scale, AxisScale::Logarithmic) && axis.min <= 0.0 {
        return fail(crate::RuleKind::LogAxisBounds);
    }
    if matches!(axis.scale, AxisScale::Probability(_)) && !(axis.min > 0.0 && axis.max < 1.0) {
        return fail(crate::RuleKind::ProbabilityAxisBounds);
    }
    if matches!(axis.scale, AxisScale::WebMercator)
        && !(axis.min >= -AxisScale::MERCATOR_MAX_LATITUDE
            && axis.max <= AxisScale::MERCATOR_MAX_LATITUDE)
    {
        return fail(crate::RuleKind::WebMercatorAxisBounds);
    }
    Ok(())
}

impl crate::config::ColorBarOptions {
    /// The rules a colour bar's z axis keeps wherever the bar stands, as
    /// [`Config::validate_chart`] holds `Config::colorbar` to them: never
    /// categorical, probability or Web Mercator, no breaks, extra ticks,
    /// genomic segments or category groups, and a value range of its own
    /// (finite, increasing, positive on a log scale). The map chart's bar
    /// (#1041) is checked here.
    #[cfg(feature = "map")]
    pub(crate) fn validate_bar_rule(&self) -> Result<(), crate::RuleKind> {
        let axis = &self.axis;
        if axis.categories.is_some() {
            return Err(crate::RuleKind::ColorbarCategorical);
        }
        if matches!(axis.scale, AxisScale::Probability(_)) {
            return Err(crate::RuleKind::ColorbarProbabilityAxis);
        }
        validate_axis_range("colorbar.axis", axis).map_err(ConfigError::into_kind)?;
        if matches!(axis.scale, AxisScale::WebMercator) {
            return Err(crate::RuleKind::WebMercatorAxis);
        }
        if axis.genomic.is_some() {
            return Err(crate::RuleKind::GenomicAxisPlacement);
        }
        if axis.category_groups.is_some() {
            return Err(crate::RuleKind::CategoryGroupsAxis);
        }
        if axis.breaks.is_some() {
            return Err(crate::RuleKind::BreaksAxis);
        }
        if !axis.extra_ticks.is_empty() {
            return Err(crate::RuleKind::ExtraTicksAxis);
        }
        Ok(())
    }
}

impl Config {
    /// Every rule on the chart itself, in a fixed order: a non-empty target,
    /// the four axes and the colourbar's (finite, increasing, positive on a
    /// log scale, a colourbar axis never categorical), the overlay axes and
    /// layer membership, the subplot rules, the parallel axis count, the
    /// layout (a non-empty data area), the math, line height and swatches
    /// of every title and legend (#825),
    /// the annotations, the line offset layout, the overlay expansion, and
    /// each subplot held to the same rules with its links applied.
    pub fn validate_chart(&self) -> Result<(), ConfigError> {
        // The dimmed selection look draws the rest of a series at an
        // opacity (#1040).
        if let Some(opacity) = self
            .picked_data
            .as_ref()
            .and_then(|picked| picked.rows_look.dim_opacity())
            && !(opacity.is_finite() && (0.0..=1.0).contains(&opacity))
        {
            return Err(ConfigError::chart(
                "picked_data",
                crate::RuleKind::RowsLookOpacity,
            ));
        }
        if self
            .picked_data
            .as_ref()
            .is_some_and(|picked| !picked.rows_look.is_ring())
            && !self.draw_style.is_precise()
        {
            return Err(ConfigError::chart(
                "picked_data",
                crate::RuleKind::RowsLookDrawStyle,
            ));
        }
        // Without the `three_d` feature the renderer draws no 3D chart, so
        // it refuses one by name (#620).
        if cfg!(not(feature = "three_d"))
            && matches!(self.coordinates, crate::coordinates::Coordinates::View3d(_))
        {
            return Err(ConfigError::chart(
                "view_3d",
                crate::RuleKind::FeatureDisabled {
                    feature: "three_d".into(),
                },
            ));
        }
        // Without the `parallel` feature the renderer draws no parallel
        // coordinates chart, so it refuses one by name (#620).
        if cfg!(not(feature = "parallel"))
            && matches!(
                self.coordinates,
                crate::coordinates::Coordinates::Parallel(_)
            )
        {
            return Err(ConfigError::chart(
                "parallel",
                crate::RuleKind::FeatureDisabled {
                    feature: "parallel".into(),
                },
            ));
        }
        // Without the `ternary` feature the renderer draws no ternary
        // chart, so it refuses one by name (#620).
        if cfg!(not(feature = "ternary"))
            && matches!(
                self.coordinates,
                crate::coordinates::Coordinates::Ternary(_)
            )
        {
            return Err(ConfigError::chart(
                "ternary",
                crate::RuleKind::FeatureDisabled {
                    feature: "ternary".into(),
                },
            ));
        }
        let area = &self.chart_area.0;
        if area.width == 0 || area.height == 0 {
            return Err(ConfigError::chart(
                "chart_area",
                crate::RuleKind::ChartAreaEmpty,
            ));
        }
        // The colourbar's z axis is held to the four chart axes' rules: its
        // range means the same thing. A log colourbar with a non-positive
        // lower bound has no `t` for its lowest colour.
        let colorbar_axis = self.colorbar.as_ref().map(|bar| &bar.axis);
        if colorbar_axis.is_some_and(|axis| axis.categories.is_some()) {
            return Err(ConfigError::chart(
                "colorbar.axis",
                crate::RuleKind::ColorbarCategorical,
            ));
        }
        if colorbar_axis.is_some_and(|axis| matches!(axis.scale, AxisScale::Probability(_))) {
            return Err(ConfigError::chart(
                "colorbar.axis",
                crate::RuleKind::ColorbarProbabilityAxis,
            ));
        }
        // The size legend holds its own display rules (#798); the series it
        // names is read where it is drawn and may be missing.
        if let Some(legend) = &self.size_legend {
            legend
                .validate_rule()
                .map_err(|kind| ConfigError::chart("size_legend", kind))?;
        }
        let axes = [
            ("top_x", &self.top_x),
            ("bottom_x", &self.bottom_x),
            ("left_y", &self.left_y),
            ("right_y", &self.right_y),
        ];
        for (field, axis) in axes
            .into_iter()
            .chain(colorbar_axis.map(|axis| ("colorbar.axis", axis)))
        {
            validate_axis_range(field, axis)?;
            // Web Mercator places latitude (#699): a y axis of a
            // rectangular chart only.
            if matches!(axis.scale, AxisScale::WebMercator)
                && (matches!(field, "top_x" | "bottom_x" | "colorbar.axis")
                    || !matches!(self.coordinates, crate::coordinates::Coordinates::Cartesian))
            {
                return Err(ConfigError::chart(field, crate::RuleKind::WebMercatorAxis));
            }
            // A genomic axis (#645) places series data: the x and y of a
            // rectangular chart, or the angle axis of a polar one.
            if axis.genomic.is_some() {
                let placed = match self.coordinates {
                    crate::coordinates::Coordinates::Cartesian => {
                        matches!(field, "bottom_x" | "left_y")
                    }
                    crate::coordinates::Coordinates::Polar(_) => field == "bottom_x",
                    _ => false,
                };
                if !placed {
                    return Err(ConfigError::chart(
                        field,
                        crate::RuleKind::GenomicAxisPlacement,
                    ));
                }
                // Stacked rows (#668) run along the x axis of a
                // rectangular chart, one at each y value.
                if axis.genomic.as_ref().is_some_and(|g| g.rows.is_some())
                    && (field != "bottom_x"
                        || !matches!(self.coordinates, crate::coordinates::Coordinates::Cartesian))
                {
                    return Err(ConfigError::chart(field, crate::RuleKind::GenomicRows));
                }
                // The stylized draw styles have no genomic entries.
                if !matches!(self.draw_style, crate::config::DrawStyle::Precise) {
                    return Err(ConfigError::chart(
                        "draw_style",
                        crate::RuleKind::GenomicDrawStyle,
                    ));
                }
            }
            // Group headers (#203) run along a categorical x axis.
            if axis.category_groups.is_some()
                && (axis.categories.is_none() || !matches!(field, "top_x" | "bottom_x"))
            {
                return Err(ConfigError::chart(
                    field,
                    crate::RuleKind::CategoryGroupsAxis,
                ));
            }
        }
        // Breaks (#200) cut the data axes of a rectangular chart: the x and
        // y the data is placed on, and an overlay's own x and y. The secondary
        // axes and the colourbar draw no data of their own to cut, and the
        // other coordinate systems have no straight value axis.
        for (field, axis) in [("top_x", &self.top_x), ("right_y", &self.right_y)]
            .into_iter()
            .chain(colorbar_axis.map(|axis| ("colorbar.axis", axis)))
        {
            if axis.breaks.is_some() {
                return Err(ConfigError::chart(field, crate::RuleKind::BreaksAxis));
            }
        }
        // Extra ticks (#772) are drawn on the value axes of a rectangular
        // chart; the colourbar and the other coordinate systems draw their
        // ticks by their own rules.
        if colorbar_axis.is_some_and(|axis| !axis.extra_ticks.is_empty()) {
            return Err(ConfigError::chart(
                "colorbar.axis",
                crate::RuleKind::ExtraTicksAxis,
            ));
        }
        if !matches!(self.coordinates, crate::coordinates::Coordinates::Cartesian)
            && let Some((field, _)) = axes
                .into_iter()
                .chain(self.overlays.iter().flat_map(|o| {
                    [
                        ("overlays.y_axis", &o.y_axis),
                        ("overlays.x_axis", &o.x_axis),
                    ]
                }))
                .find(|(_, axis)| !axis.extra_ticks.is_empty())
        {
            return Err(ConfigError::chart(field, crate::RuleKind::ExtraTicksAxis));
        }
        // Text angles (#819) are finite and within -90..=90 degrees. Tick
        // labels and axis titles turn on a rectangular chart and on the
        // colourbar; the other coordinate systems place their labels by
        // their own geometry.
        let cartesian = matches!(self.coordinates, crate::coordinates::Coordinates::Cartesian);
        for (field, axis, plain) in axes
            .into_iter()
            .map(|(field, axis)| (field, axis, cartesian))
            .chain(colorbar_axis.map(|axis| ("colorbar.axis", axis, true)))
            .chain(self.overlays.iter().flat_map(|o| {
                [
                    ("overlays.y_axis", &o.y_axis, cartesian),
                    ("overlays.x_axis", &o.x_axis, cartesian),
                ]
            }))
        {
            let angles = [
                axis.label_style.angle_degrees,
                axis.title_option.angle_degrees,
            ];
            if angles
                .into_iter()
                .flatten()
                .any(|a| !text_angle_in_range(a))
            {
                return Err(ConfigError::chart(field, crate::RuleKind::TextAngle));
            }
            // The colourbar's title keeps its side's angle: its place past
            // the labels is measured on the level block.
            let title_turned = field == "colorbar.axis" && angles[1].is_some();
            if (!plain || title_turned) && angles.iter().any(Option::is_some) {
                return Err(ConfigError::chart(field, crate::RuleKind::TextAngleChart));
            }
        }
        // Markers drawn whole past the plot edge (#895) are placed by a
        // rectangular chart's data area and its pieces; the other
        // coordinate systems clip by their own geometry.
        if !self.clips_markers() && !cartesian {
            return Err(ConfigError::chart(
                "clip_markers",
                crate::RuleKind::WholeMarkersChart,
            ));
        }
        let broken = self.bottom_x.breaks.is_some()
            || self.left_y.breaks.is_some()
            || self
                .overlays
                .iter()
                .any(|o| o.y_axis.breaks.is_some() || o.x_axis.breaks.is_some());
        if broken && !matches!(self.coordinates, crate::coordinates::Coordinates::Cartesian) {
            return Err(ConfigError::chart(
                "coordinates",
                crate::RuleKind::BreaksChart,
            ));
        }
        // Overlay axes are ranges of the same kind, linked or not (a later
        // edit may unlink them), and the layer membership must be
        // unambiguous before a series is drawn on a panel. Group headers are
        // drawn by the parent's x axes only.
        for overlay in &self.overlays {
            for (field, axis) in [
                ("overlays.y_axis", &overlay.y_axis),
                ("overlays.x_axis", &overlay.x_axis),
            ] {
                validate_axis_range(field, axis)?;
                if matches!(axis.scale, AxisScale::WebMercator) && field == "overlays.x_axis" {
                    return Err(ConfigError::chart(field, crate::RuleKind::WebMercatorAxis));
                }
                // An overlay's own axes are secondary sides; a linked overlay
                // follows the parent's genomic axis (#645).
                if axis.genomic.is_some() {
                    return Err(ConfigError::chart(
                        field,
                        crate::RuleKind::GenomicAxisPlacement,
                    ));
                }
                if axis.category_groups.is_some() {
                    return Err(ConfigError::chart(
                        field,
                        crate::RuleKind::CategoryGroupsAxis,
                    ));
                }
            }
        }
        self.validate_overlays()
            .map_err(|_| ConfigError::chart("overlays", crate::RuleKind::SeriesInManyOverlays))?;
        // The subplot rules come before the layout check, which also expands
        // each subplot, so a broken link or nesting reports as what it is.
        self.validate_subplots()
            .map_err(|reason| ConfigError::chart("subplots", reason))?;
        // The parallel axis count is checked with the chart, so a series
        // checked against it sees at least two axes.
        if let Some(parallel) = self.parallel() {
            parallel
                .validate_axis_count_rule()
                .map_err(|reason| ConfigError::chart("parallel", reason))?;
        }
        self.validate()
            .map_err(|_| ConfigError::chart("layout", crate::RuleKind::LayoutDataAreaEmpty))?;
        // A malformed math segment tree in a title, axis title or legend is
        // refused like any other field (a JSON document already fails to
        // parse); annotation texts are checked with the annotations.
        let texts = [
            ("chart_title", &self.chart_title.text),
            ("legend", &self.legend.content),
        ]
        .into_iter()
        .chain(axes.map(|(field, axis)| (field, &axis.title_option.text)))
        .chain(colorbar_axis.map(|axis| ("colorbar.axis", &axis.title_option.text)))
        .chain(self.overlays.iter().flat_map(|overlay| {
            [
                ("overlays.y_axis", &overlay.y_axis.title_option.text),
                ("overlays.x_axis", &overlay.x_axis.title_option.text),
            ]
            .into_iter()
            .chain(
                overlay
                    .legend
                    .as_ref()
                    .map(|legend| ("overlays.legend", &legend.content)),
            )
        }));
        for (field, text) in texts {
            text.validate_math().map_err(|error| {
                ConfigError::chart(field, crate::RuleKind::InvalidMath { error })
            })?;
            if !text.spacing_and_swatches_valid() {
                return Err(ConfigError::chart(field, crate::RuleKind::TextLineSpacing));
            }
        }
        // Malformed annotation styles are refused like any other field;
        // non-finite values and anchors are not malformed, the raster skips
        // them.
        self.annotations
            .validate_rule()
            .map_err(|reason| ConfigError::chart("annotations", reason))?;
        self.validate_line_offset_layout_rule()
            .map_err(|reason| ConfigError::chart("line_offsets", reason))?;
        if !self.overlays.is_empty() {
            self.expand()
                .map_err(|_| ConfigError::chart("overlays", crate::RuleKind::OverlayDataArea))?;
        }
        // Every subplot is a chart of its own, held to the same rules with
        // its links applied.
        for index in 0..self.subplots.len() {
            self.subplot_config(index)
                .ok_or(ConfigError::chart(
                    "subplots",
                    crate::RuleKind::SubplotIndex,
                ))?
                .validate_chart()?;
        }
        Ok(())
    }

    /// Every rule on a series list drawn on this chart, in a fixed order:
    /// the series ids (non-empty, unique), the category bar, box plot, range
    /// bar, radar, ternary, parallel, energy-level, 3D, hexagonal grid and
    /// image rules, the line
    /// offset group, and each series against polar axes. A chart-wide rule
    /// names the first series whose addition to the list breaks it; a rule
    /// the empty list already breaks names none.
    pub fn validate_series(&self, series: &[SeriesConfig]) -> Result<(), ConfigError> {
        for (index, item) in series.iter().enumerate() {
            let fail = |reason| ConfigError {
                series_id: Some(item.series_id.clone()),
                field: "series_id",
                kind: reason,
            };
            if item.series_id.is_empty() {
                return Err(fail(crate::RuleKind::SeriesIdEmpty));
            }
            if series[..index]
                .iter()
                .any(|earlier| earlier.series_id == item.series_id)
            {
                return Err(fail(crate::RuleKind::SeriesIdDuplicate));
            }
            // Energy levels and Feynman diagrams are drawn on the CPU from
            // the configuration; a row set lives only in the GPU pool, so
            // they refuse highlighted rows by name (#651).
            if item.highlight_rows.is_some()
                && matches!(
                    item.render_type,
                    crate::DataRenderType::EnergyLevels(_) | crate::DataRenderType::Feynman(_)
                )
            {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "highlight_rows",
                    kind: crate::RuleKind::HighlightRowsNotDrawn,
                });
            }
            // A draw order orders the markers of an xy or ternary series that
            // draws markers only, on a flat, polar, ternary or genomic chart,
            // drawn precisely (#1040). A line, error bar, stem or region is
            // drawn and picked in row order; a 3D chart decides what is in
            // front by depth, and a stylized draw seeds its artwork by
            // instance.
            if item.draw_order.is_some() {
                let draws_markers = match &item.render_type {
                    crate::DataRenderType::Xy(xy) => {
                        xy.scatter.is_some()
                            && xy.line.is_none()
                            && xy.errors.is_none()
                            && xy.stem.is_none()
                    }
                    crate::DataRenderType::Ternary(ternary) => {
                        ternary.scatter.is_some()
                            && ternary.line.is_none()
                            && ternary.region.is_none()
                    }
                    _ => false,
                };
                let kind = if !draws_markers
                    || matches!(
                        self.coordinates,
                        crate::coordinates::Coordinates::View3d(_)
                            | crate::coordinates::Coordinates::Parallel(_)
                    ) {
                    Some(crate::RuleKind::DrawOrderNotDrawn)
                } else if !self.draw_style.is_precise() {
                    Some(crate::RuleKind::DrawOrderDrawStyle)
                } else {
                    None
                };
                if let Some(kind) = kind {
                    return Err(ConfigError {
                        series_id: Some(item.series_id.clone()),
                        field: "draw_order",
                        kind,
                    });
                }
            }
            // A build without the `bar` feature draws no histogram, category
            // bar, box plot, violin, range bar or range link, so it refuses
            // them by name (#620).
            if cfg!(not(feature = "bar")) && item.render_type.is_bar_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "bar".into(),
                    },
                });
            }
            // Without the `field` feature the renderer draws no field or RGB
            // image, so it refuses them by name (#620).
            if cfg!(not(feature = "field")) && item.render_type.is_field_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "field".into(),
                    },
                });
            }
            // Without the `radial` feature the renderer draws no radar
            // polygon, so it refuses them by name (#620).
            if cfg!(not(feature = "radial")) && item.render_type.is_radial_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "radial".into(),
                    },
                });
            }
            // Without the `molecule` feature the renderer draws no molecule
            // or cartoon, so it refuses them by name (#620).
            if cfg!(not(feature = "molecule")) && item.render_type.is_molecule_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "molecule".into(),
                    },
                });
            }
            // Without the `vector` feature the renderer draws no vector
            // field or streamlines, so it refuses them by name (#620).
            if cfg!(not(feature = "vector")) && item.render_type.is_vector_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "vector".into(),
                    },
                });
            }
            // Without the `errorbar` feature the renderer draws no error bar,
            // so it refuses a series with them by name (#620).
            if cfg!(not(feature = "errorbar")) && item.render_type.draws_error_bars() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "errorbar".into(),
                    },
                });
            }
            // Without the `parallel` feature the renderer draws no parallel
            // coordinates, so it refuses such a series by name (#620).
            if cfg!(not(feature = "parallel")) && item.render_type.is_parallel_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "parallel".into(),
                    },
                });
            }
            // Without the `ternary` feature the renderer draws no ternary
            // series, so it refuses one by name (#620).
            if cfg!(not(feature = "ternary")) && item.render_type.is_ternary_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "ternary".into(),
                    },
                });
            }
            // Without the `hierarchy` feature the renderer draws no tree, so
            // it refuses one by name (#620, #646).
            if cfg!(not(feature = "hierarchy")) && item.render_type.is_hierarchy_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "hierarchy".into(),
                    },
                });
            }
            // Without the `tile_matrix` feature the renderer draws no tile
            // matrix, so it refuses one by name (#620, #648).
            if cfg!(not(feature = "tile_matrix")) && item.render_type.is_tile_matrix_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "tile_matrix".into(),
                    },
                });
            }
            // Without the `network` feature the renderer draws no edge
            // series, so it refuses one by name (#669).
            if cfg!(not(feature = "network")) && item.render_type.is_network_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "network".into(),
                    },
                });
            }
            // Without the `polygon` feature the renderer draws no polygon
            // series, so it refuses one by name (#650).
            if cfg!(not(feature = "polygon")) && item.render_type.is_polygon_kind() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "polygon".into(),
                    },
                });
            }
            // Without the `ribbon` feature the renderer draws no ribbon, so
            // it refuses one by name (#649).
            if cfg!(not(feature = "ribbon")) && item.render_type.ribbon().is_some() {
                return Err(ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "render_type",
                    kind: crate::RuleKind::FeatureDisabled {
                        feature: "ribbon".into(),
                    },
                });
            }
            // A composed kind draws only the combinations it has a form for.
            let composition = match &item.render_type {
                DataRenderType::Xy(xy) => xy.validate_rule(),
                DataRenderType::Field(field) if cfg!(feature = "field") => field.validate_rule(),
                _ => Ok(()),
            };
            composition.map_err(|reason| ConfigError {
                series_id: Some(item.series_id.clone()),
                field: "render_type",
                kind: reason,
            })?;
        }
        type Rule = fn(&Config, &[SeriesConfig]) -> Result<(), crate::RuleKind>;
        let rules: [(&'static str, Rule); 26] = [
            ("category_bars", Config::validate_category_bars),
            ("box_plots", Config::validate_box_plots),
            ("range_bars", Config::validate_range_bars),
            ("range_links", Config::validate_range_links),
            ("radar", Config::validate_radar),
            ("ternary", Config::validate_ternary_series),
            ("parallel", Config::validate_parallel_series),
            ("tree", Config::validate_tree_series),
            ("energy_levels", Config::validate_energy_levels),
            ("tri_mesh", Config::validate_tri_mesh_series),
            ("polygons", Config::validate_polygon_series),
            ("fish", Config::validate_fish_series),
            ("edges", Config::validate_edge_series),
            ("molecule", Config::validate_molecule_series),
            ("cartoon", Config::validate_cartoon_series),
            ("feynman", Config::validate_feynman),
            ("view_3d", Config::validate_view3d_series),
            ("hexagonal", Config::validate_hexagonal_series),
            ("diagonal", Config::validate_diagonal_series),
            ("rgb_image", Config::validate_rgb_image_series),
            ("line_offsets", Config::validate_line_offsets),
            ("pixel_offset", Config::validate_pixel_offsets),
            ("monotonic", Config::validate_monotonic_series),
            ("ribbon", Config::validate_ribbon_series),
            ("tile_matrix", Config::validate_tile_matrix_series),
            ("category_order", Config::validate_category_order_series),
        ];
        for (field, rule) in rules {
            if let Err(reason) = rule(self, series) {
                return Err(ConfigError {
                    series_id: self.first_breaking(series, rule),
                    field,
                    kind: reason,
                });
            }
        }
        for item in series {
            self.validate_series_on_polar(item)
                .map_err(|reason| ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field: "polar",
                    kind: reason,
                })?;
            self.validate_series_on_genomic(item)
                .map_err(|(field, reason)| ConfigError {
                    series_id: Some(item.series_id.clone()),
                    field,
                    kind: reason,
                })?;
        }
        Ok(())
    }

    /// Whether `item`'s x and y are placed on a genomic axis (#645): the
    /// parent's `bottom_x` and `left_y`, which an overlay's series follow
    /// while the overlay links that axis. An overlay's own axes are never
    /// genomic (validation refuses them).
    pub fn genomic_axes_of(
        &self,
        item: &SeriesConfig,
    ) -> [Option<&crate::genomic::GenomicAxis>; 2] {
        let overlay = self
            .overlays
            .iter()
            .find(|overlay| overlay.series.iter().any(|id| *id == item.series_id));
        let (link_x, link_y) = overlay.map_or((true, true), |o| (o.link_x, o.link_y));
        [
            self.bottom_x.genomic.as_ref().filter(|_| link_x),
            self.left_y.genomic.as_ref().filter(|_| link_y),
        ]
    }

    /// Whether `item` can be drawn on this chart's genomic axes; always
    /// `Ok` on a chart without one. A genomic axis needs the series'
    /// segment column for it, and any other axis refuses one. Markers,
    /// lines and their fills are drawn on a genomic axis, a line or fill on
    /// one genomic axis only (its stroke has vertex slots for one segment
    /// column). Range bars run along a genomic value axis, from the row's
    /// start to its end in the row's segment, on a position axis that is
    /// not genomic, without value labels. Every other kind is refused by
    /// name.
    pub(crate) fn validate_series_on_genomic(
        &self,
        item: &SeriesConfig,
    ) -> Result<(), (&'static str, crate::RuleKind)> {
        if let Some(ribbon) = item.render_type.ribbon() {
            return self.validate_ribbon_on_genomic(item, ribbon);
        }
        let [x, y] = self.genomic_axes_of(item);
        for (field, axis, column) in [
            ("x_segment_column", x, &item.x_segment_column),
            ("y_segment_column", y, &item.y_segment_column),
        ] {
            match (axis, column) {
                (Some(_), None) => {
                    return Err((field, crate::RuleKind::GenomicSegmentColumnMissing));
                }
                (None, Some(_)) => {
                    return Err((field, crate::RuleKind::GenomicSegmentColumnUnused));
                }
                _ => {}
            }
        }
        if x.is_none() && y.is_none() {
            return Ok(());
        }
        if let DataRenderType::RangeBars(bars) = &item.render_type {
            // A gene model or a band: the values run along the genomic axis
            // in the row's segment; the bars' position axis is a track.
            let layer = self.layer_of_series(&item.series_id);
            let horizontal = self.bar_groups_of(layer).direction
                == crate::data_config::CategoryBarDirection::Horizontal;
            let position = if horizontal { y } else { x };
            if position.is_some() {
                return Err(("render_type", crate::RuleKind::GenomicRangeBarPosition));
            }
            if !bars.labels.text.is_empty() {
                return Err(("labels", crate::RuleKind::GenomicRangeBarLabels));
            }
            return Ok(());
        }
        let DataRenderType::Xy(xy) = &item.render_type else {
            return Err(("render_type", crate::RuleKind::GenomicSeriesKind));
        };
        if xy.errors.is_some() || xy.stem.is_some() {
            return Err(("render_type", crate::RuleKind::GenomicSeriesKind));
        }
        if xy.line.is_some() && x.is_some() && y.is_some() {
            return Err(("render_type", crate::RuleKind::GenomicLineTwoAxes));
        }
        // A line on stacked rows would join rows (#668).
        if xy.line.is_some() && x.is_some_and(|x| x.rows.is_some()) {
            return Err(("render_type", crate::RuleKind::GenomicRowLine));
        }
        Ok(())
    }

    /// The series whose addition to the list first breaks `rule`: the
    /// shortest failing prefix ends with it. `None` when the empty list
    /// already breaks it (a rule on the chart's own fields).
    fn first_breaking(
        &self,
        series: &[SeriesConfig],
        rule: fn(&Config, &[SeriesConfig]) -> Result<(), crate::RuleKind>,
    ) -> Option<String> {
        (0..=series.len())
            .find(|&end| rule(self, &series[..end]).is_err())
            .and_then(|end| end.checked_sub(1))
            .map(|last| series[last].series_id.clone())
    }

    /// Whether `item` can be drawn on this chart's polar axes; always `Ok`
    /// on a chart without them. Points, lines, radar series, category
    /// bars (as a rose, #133) and range bars (as annular sectors, #666) are;
    /// a polar arc interpolation needs a
    /// linearly interpolated line, since a step draws chords.
    pub(crate) fn validate_series_on_polar(
        &self,
        item: &SeriesConfig,
    ) -> Result<(), crate::RuleKind> {
        let Some(polar) = self.polar() else {
            return Ok(());
        };
        let line = match &item.render_type {
            DataRenderType::Xy(xy) if xy.errors.is_some() => {
                return Err(crate::RuleKind::PolarErrorBars);
            }
            DataRenderType::Xy(xy) if xy.stem.is_some() => {
                return Err(crate::RuleKind::PolarStems);
            }
            DataRenderType::Xy(xy) => xy.line.as_ref().map(|line| line.interpolation.is_linear()),
            DataRenderType::CategoryBars(_) => None,
            DataRenderType::Radar(_) => item
                .render_type
                .radar()
                .map(|radar| radar.line_style().interpolation.is_linear()),
            DataRenderType::Histogram(_) => {
                return Err(crate::RuleKind::PolarHistogram);
            }
            // A polar heatmap (#208): cells are annular sectors between angle
            // and radius boundaries, so the lattice must be rectangular in
            // (angle, radius) and the rings circles.
            DataRenderType::Field(field) => {
                if field.matrix.grid_layout == crate::data_config::GridLayout::Hexagonal {
                    return Err(crate::RuleKind::PolarHexagonalGrid);
                }
                if polar.grid_shape() == crate::polar::GridShape::Polygon {
                    return Err(crate::RuleKind::PolarHeatmapPolygonGrid);
                }
                None
            }
            DataRenderType::RgbImage(_) | DataRenderType::ChannelImage(_) => {
                return Err(crate::RuleKind::PolarImage);
            }
            DataRenderType::Vector(_) => {
                return Err(crate::RuleKind::PolarVector);
            }
            DataRenderType::BoxPlot(_) => {
                return Err(crate::RuleKind::PolarBoxPlot);
            }
            // Annular sectors (#666): the body only. A whisker, a
            // connector, a progress split or a label has no polar form.
            DataRenderType::RangeBars(bars) => {
                if bars.errors.is_some() {
                    return Err(crate::RuleKind::BarErrorsPolar);
                }
                if bars.whiskers.is_some()
                    || bars.connector.is_some()
                    || bars.progress.is_some()
                    || (bars.labels.placement != crate::data_config::CategoryBarLabels::None
                        && !bars.labels.text.is_empty())
                {
                    return Err(crate::RuleKind::PolarRangeBars);
                }
                None
            }
            DataRenderType::RangeLinks(_) => {
                return Err(crate::RuleKind::PolarRangeLinks);
            }
            DataRenderType::Streamlines(_) => {
                return Err(crate::RuleKind::PolarStreamlines);
            }
            DataRenderType::Parallel(_) => {
                return Err(crate::RuleKind::PolarParallel);
            }
            // A circular tree (#646): its rules are `validate_tree_series`'.
            DataRenderType::Tree(_) => None,
            DataRenderType::EnergyLevels(_) => {
                return Err(crate::RuleKind::PolarEnergyLevels);
            }
            DataRenderType::TriMesh(_) => {
                return Err(crate::RuleKind::PolarTriMesh);
            }
            DataRenderType::Polygons(_) => {
                return Err(crate::RuleKind::PolarPolygons);
            }
            DataRenderType::Fish(_) => {
                return Err(crate::RuleKind::FishCoordinates);
            }
            DataRenderType::Edges(_) => {
                return Err(crate::RuleKind::EdgeCoordinates);
            }
            DataRenderType::Molecule(_) => {
                return Err(crate::RuleKind::MoleculeNeedsView3d);
            }
            DataRenderType::Cartoon(_) => {
                return Err(crate::RuleKind::CartoonNeedsView3d);
            }
            DataRenderType::Feynman(_) => {
                return Err(crate::RuleKind::PolarFeynman);
            }
            DataRenderType::MonotonicLine(_) => {
                return Err(crate::RuleKind::PolarMonotonic);
            }
            DataRenderType::Ternary(_) => {
                return Err(crate::RuleKind::PolarTernary);
            }
            // Ribbons along the angle axis (#649), checked with the
            // ribbon rules.
            DataRenderType::Ribbon(_) => None,
            DataRenderType::TileMatrix(_) => {
                return Err(crate::RuleKind::TileMatrixChart);
            }
        };
        if line == Some(false)
            && matches!(
                polar.interpolation,
                crate::polar::PolarInterpolation::Arc { .. }
            )
        {
            return Err(crate::RuleKind::PolarArcStepLine);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::data_config::{DataScatterStyleConfig, ScatterShape, StreamlineSeries};
    #[cfg(feature = "serde")]
    use crate::polar::PolarOptions;

    fn scatter(id: &str) -> SeriesConfig {
        SeriesConfig {
            series_id: id.into(),
            source_id: None,
            label: None,
            x_column: "x".into(),
            y_column: "y".into(),
            z_column: None,
            x_segment_column: None,
            y_segment_column: None,
            highlight_rows: None,
            draw_order: None,
            pixel_offset: [0.0, 0.0],
            render_type: DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(DataScatterStyleConfig {
                    outline_color: None,
                    outline_width: None,
                    ground: None,
                    point_color: Color::BLACK,
                    point_shape: ScatterShape::CircleFilled,
                    point_size: 3.0,
                    point_style_table: None,
                    point_style_index_column: None,
                    point_style_overrides: None,
                    point_color_map: None,
                    point_size_map: None,
                }),
                line: None,
                errors: None,
                stem: None,
            }),
        }
    }

    // An overlay's own X axis is held to the rules of its Y axis, linked or
    // not: a bad range, a group-header row or a malformed title is refused
    // and named `overlays.x_axis`; breaks are allowed on it, as on the Y.
    #[test]
    fn an_overlay_x_axis_is_validated_like_its_y_axis() {
        let base = || {
            let mut config = crate::defaults::config();
            config.overlays.push(crate::defaults::overlay_layer());
            config
        };
        assert_eq!(base().validate_chart(), Ok(()));
        for link_x in [true, false] {
            let mut config = base();
            config.overlays[0].link_x = link_x;
            config.overlays[0].x_axis.scale = AxisScale::Logarithmic;
            config.overlays[0].x_axis.min = -1.0;
            assert_eq!(
                config.validate_chart().map_err(|e| e.field),
                Err("overlays.x_axis")
            );
        }
        let mut config = base();
        config.overlays[0].link_x = false;
        config.overlays[0].x_axis.categories =
            Some(vec![crate::config::Category::new("a", "A")].into());
        config.overlays[0].x_axis.category_groups = Some(crate::config::CategoryGroups {
            groups: Vec::new(),
            offset: [0.0, 0.0],
        });
        let error = config.validate_chart().unwrap_err();
        assert_eq!(
            (error.field, error.kind),
            ("overlays.x_axis", crate::RuleKind::CategoryGroupsAxis)
        );
        let mut config = base();
        config.overlays[0].link_x = false;
        config.overlays[0].x_axis.min = 0.0;
        config.overlays[0].x_axis.max = 10.0;
        config.overlays[0].x_axis.breaks = Some(crate::config::AxisBreaks {
            ranges: vec![crate::config::AxisBreak::new(2.0, 4.0)],
            ..crate::defaults::axis_breaks()
        });
        assert_eq!(config.validate_chart(), Ok(()));
    }

    #[test]
    fn series_ids_are_named_by_the_series_that_breaks_them() {
        let config = crate::defaults::config();
        assert_eq!(
            config.validate_series(&[scatter("a"), scatter("b")]),
            Ok(())
        );
        let error = config
            .validate_series(&[scatter("a"), scatter("b"), scatter("a")])
            .unwrap_err();
        assert_eq!(error.series_id.as_deref(), Some("a"));
        assert_eq!(error.field, "series_id");
        let error = config.validate_series(&[scatter("")]).unwrap_err();
        assert_eq!(error.series_id.as_deref(), Some(""));
    }

    /// A stem needs markers, a finite baseline and a finite width of at
    /// least 0, and it is refused on polar and 3D charts (#206). The colour
    /// cycle recolours it with the rest of the series.
    #[test]
    fn stem_rules_are_checked() {
        use crate::data_config::{CategoryBarDirection, Stem, XySeries};
        let stem = Stem {
            baseline: 0.0,
            direction: CategoryBarDirection::Vertical,
            color: Color::BLACK,
            width: 1.0,
            line_style: crate::line::LineStylePreset::Solid,
        };
        let with = |stem: Stem| {
            let mut series = scatter("s");
            if let DataRenderType::Xy(xy) = &mut series.render_type {
                xy.stem = Some(stem);
            }
            series
        };
        let config = crate::defaults::config();
        assert_eq!(config.validate_series(&[with(stem.clone())]), Ok(()));
        let reason = |series: SeriesConfig| config.validate_series(&[series]).unwrap_err().kind;
        assert_eq!(
            reason(with(Stem {
                baseline: f64::NAN,
                ..stem.clone()
            })),
            crate::RuleKind::StemBaseline
        );
        for width in [-1.0, f32::INFINITY, f32::NAN] {
            assert_eq!(
                reason(with(Stem {
                    width,
                    ..stem.clone()
                })),
                crate::RuleKind::StemWidth
            );
        }
        let mut bare = with(stem.clone());
        if let DataRenderType::Xy(XySeries { scatter, line, .. }) = &mut bare.render_type {
            *scatter = None;
            *line = Some(crate::defaults::data_line_style_config());
        }
        assert_eq!(reason(bare), crate::RuleKind::StemsWithoutMarkers);

        let mut polar = crate::defaults::config();
        polar.bottom_x.min = 0.0;
        polar.bottom_x.max = 360.0;
        polar.set_polar(Some(crate::defaults::polar_options()));
        assert_eq!(
            polar.validate_series_on_polar(&with(stem.clone())),
            Err(crate::RuleKind::PolarStems)
        );
        let mut three_d = crate::defaults::config();
        three_d.set_view_3d(Some(crate::defaults::view3d()));
        let mut tall = with(stem.clone());
        tall.z_column = Some("z".into());
        assert_eq!(
            three_d.validate_view3d_series(&[tall]),
            Err(crate::RuleKind::View3dStem)
        );

        let mut cycled = with(stem);
        crate::preset::ColorCycle::Balanced.apply_to_series(&mut cycled, 3);
        let DataRenderType::Xy(XySeries {
            stem: Some(stem), ..
        }) = &cycled.render_type
        else {
            panic!("the stem stays");
        };
        assert_eq!(stem.color, crate::preset::ColorCycle::Balanced.color(3));
    }

    #[test]
    fn a_polar_chart_names_the_series_it_does_not_draw() {
        let mut config = crate::defaults::config();
        config.bottom_x.min = 0.0;
        config.bottom_x.max = 360.0;
        config.set_polar(Some(crate::defaults::polar_options()));
        let mut vector = scatter("v");
        vector.render_type = DataRenderType::Streamlines(StreamlineSeries {
            line: crate::defaults::data_line_style_config(),
            arrows: None,
            color_map: None,
        });
        let error = config.validate_series(&[scatter("a"), vector]);
        let error = error.unwrap_err();
        assert_eq!(error.series_id.as_deref(), Some("v"));
        assert_eq!(error.field, "polar");
        assert_eq!(
            crate::defaults::config().validate_series_on_polar(&scatter("a")),
            Ok(())
        );
    }

    fn polar_field(layout: crate::data_config::GridLayout, contour: bool) -> SeriesConfig {
        use crate::data_config::{
            ContourConfig, FieldFillConfig, FieldSeries, FillMode, MatrixOrientation, MatrixRef,
            Shading,
        };
        let mut series = scatter("f");
        series.render_type = DataRenderType::Field(FieldSeries {
            matrix: MatrixRef {
                columns: vec!["z0".into(), "z1".into()],
                orientation: MatrixOrientation::ColumnsAreX,
                grid_layout: layout,
            },
            fill: Some(FieldFillConfig {
                mode: FillMode::Continuous,
                shading: Shading::Flat,
                opacity: 1.0,
                cell_border: None,
                cell_gaps: None,
                outlined_cells: None,
            }),
            contour: contour.then(|| ContourConfig {
                levels: vec![0.5],
                line: crate::defaults::data_line_style_config(),
                per_level_color: None,
                labels: None,
            }),
            surface: None,
            projection: crate::data_config::FieldProjection::Grid,
        });
        series
    }

    /// A polar heatmap (#208): fills and contours draw on circular rings; a
    /// hexagonal lattice and a polygon grid are refused with their reasons.
    #[test]
    fn a_polar_heatmap_is_held_to_its_rules() {
        use crate::data_config::GridLayout;
        let mut config = crate::defaults::config();
        config.set_polar(Some(crate::defaults::polar_options()));
        for layout in [GridLayout::Edges, GridLayout::Centers] {
            for contour in [false, true] {
                assert_eq!(
                    config.validate_series_on_polar(&polar_field(layout.clone(), contour)),
                    Ok(())
                );
            }
        }
        assert_eq!(
            config.validate_series_on_polar(&polar_field(GridLayout::Hexagonal, false)),
            Err(crate::RuleKind::PolarHexagonalGrid)
        );
        config.polar_mut().unwrap().grid_shape = Some(crate::polar::GridShape::Polygon);
        assert_eq!(
            config.validate_series_on_polar(&polar_field(GridLayout::Edges, false)),
            Err(crate::RuleKind::PolarHeatmapPolygonGrid)
        );
    }

    fn genomic() -> crate::genomic::GenomicAxis {
        crate::genomic::GenomicAxis::new(vec![
            crate::genomic::GenomicSegment::new("chr1", 248_956_422.0),
            crate::genomic::GenomicSegment::new("chr2", 242_193_529.0),
        ])
        .with_gap_fraction(0.02)
    }

    fn on_genomic_x(id: &str) -> SeriesConfig {
        scatter(id).with_x_segment_column(Some("chrom".into()))
    }

    /// #645: a genomic axis is a linear `bottom_x` or `left_y` of a
    /// rectangular chart, or a polar chart's angle axis, and its table is
    /// checked.
    #[test]
    fn a_genomic_axis_is_held_to_its_rules() {
        let with = |edit: &dyn Fn(&mut Config)| {
            let mut config = crate::defaults::config();
            edit(&mut config);
            config.validate_chart().map_err(|e| (e.field, e.kind))
        };
        assert_eq!(with(&|c| c.bottom_x.genomic = Some(genomic())), Ok(()));
        assert_eq!(with(&|c| c.left_y.genomic = Some(genomic())), Ok(()));
        assert_eq!(
            with(&|c| c.top_x.genomic = Some(genomic())),
            Err(("top_x", crate::RuleKind::GenomicAxisPlacement))
        );
        assert_eq!(
            with(&|c| {
                c.overlays.push(crate::defaults::overlay_layer());
                c.overlays[0].y_axis.genomic = Some(genomic());
            }),
            Err(("overlays.y_axis", crate::RuleKind::GenomicAxisPlacement))
        );
        assert_eq!(
            with(&|c| {
                c.bottom_x.genomic = Some(genomic());
                c.bottom_x.scale = AxisScale::Logarithmic;
            }),
            Err(("bottom_x", crate::RuleKind::GenomicAxisScale))
        );
        assert_eq!(
            with(&|c| c.bottom_x.genomic = Some(genomic().with_gap_fraction(1.5))),
            Err(("bottom_x", crate::RuleKind::GenomicGapFraction))
        );
        assert_eq!(
            with(&|c| c.bottom_x.genomic = Some(genomic().with_order(Some(vec![0, 0].into())))),
            Err(("bottom_x", crate::RuleKind::GenomicOrder))
        );
        // The stylized draw styles have no genomic entries.
        assert_eq!(
            with(&|c| {
                c.bottom_x.genomic = Some(genomic());
                c.draw_style = crate::config::DrawStyle::Sketch(crate::defaults::sketch_options());
            }),
            Err(("draw_style", crate::RuleKind::GenomicDrawStyle))
        );
        // The angle axis of a polar chart winds the genome; its radius
        // axis cannot.
        assert_eq!(
            with(&|c| {
                c.bottom_x.genomic = Some(genomic());
                c.set_polar(Some(crate::defaults::polar_options()));
            }),
            Ok(())
        );
        assert_eq!(
            with(&|c| {
                c.left_y.genomic = Some(genomic());
                c.set_polar(Some(crate::defaults::polar_options()));
            }),
            Err(("left_y", crate::RuleKind::GenomicAxisPlacement))
        );
        // Stacked rows (#668): bottom_x of a rectangular chart only.
        let rows = || {
            let row = crate::genomic::GenomicRow::new("A", vec![0]);
            genomic().with_rows(Some(vec![row].into()))
        };
        assert_eq!(with(&|c| c.bottom_x.genomic = Some(rows())), Ok(()));
        assert_eq!(
            with(&|c| c.left_y.genomic = Some(rows())),
            Err(("left_y", crate::RuleKind::GenomicRows))
        );
        assert_eq!(
            with(&|c| {
                c.bottom_x.genomic = Some(rows());
                c.set_polar(Some(crate::defaults::polar_options()));
            }),
            Err(("bottom_x", crate::RuleKind::GenomicRows))
        );
    }

    /// #645: a series names a segment column exactly for each genomic axis
    /// it is placed on, and only the kinds drawn there are accepted.
    #[test]
    fn a_series_names_a_segment_column_for_each_genomic_axis() {
        let mut config = crate::defaults::config();
        config.bottom_x.genomic = Some(genomic());
        assert_eq!(config.validate_series(&[on_genomic_x("a")]), Ok(()));
        let error = config.validate_series(&[scatter("a")]).unwrap_err();
        assert_eq!(
            (error.field, error.kind),
            (
                "x_segment_column",
                crate::RuleKind::GenomicSegmentColumnMissing
            )
        );
        let stray = on_genomic_x("a").with_y_segment_column(Some("c".into()));
        let error = config.validate_series(&[stray]).unwrap_err();
        assert_eq!(
            (error.field, error.kind),
            (
                "y_segment_column",
                crate::RuleKind::GenomicSegmentColumnUnused
            )
        );
        // An overlay that does not link x places its series on its own x.
        config.overlays.push(crate::defaults::overlay_layer());
        config.overlays[0].link_x = false;
        config.overlays[0].series = vec!["b".into()];
        assert_eq!(
            config.validate_series(&[on_genomic_x("a"), scatter("b")]),
            Ok(())
        );
        // A line is drawn on one genomic axis, not on two: its stroke has
        // vertex slots for one segment column.
        let mut line = on_genomic_x("l");
        if let DataRenderType::Xy(xy) = &mut line.render_type {
            xy.line = Some(crate::defaults::data_line_style_config());
        }
        assert_eq!(config.validate_series(std::slice::from_ref(&line)), Ok(()));
        let mut two = config.clone();
        two.left_y.genomic = two.bottom_x.genomic.clone();
        let line = line.with_y_segment_column(Some("c".into()));
        let error = two.validate_series(&[line]).unwrap_err();
        assert_eq!(
            (error.field, error.kind),
            ("render_type", crate::RuleKind::GenomicLineTwoAxes)
        );
        let mut vector = on_genomic_x("v");
        vector.render_type = DataRenderType::Streamlines(StreamlineSeries {
            line: crate::defaults::data_line_style_config(),
            arrows: None,
            color_map: None,
        });
        let error = config.validate_series(&[vector]).unwrap_err();
        assert_eq!(
            (error.field, error.kind),
            ("render_type", crate::RuleKind::GenomicSeriesKind)
        );
    }

    /// #645: range bars run along a genomic value axis (vertical bars on a
    /// genomic y, horizontal ones on a genomic x), never across one, and
    /// draw no value labels there.
    #[cfg(feature = "bar")]
    #[test]
    fn range_bars_run_along_a_genomic_axis() {
        use crate::data_config::{BarGroups, CategoryBarDirection, RangeBarSeries};
        let bars = |id: &str| {
            let mut s = scatter(id);
            let mut b = RangeBarSeries::new(crate::color::Color::rgb(0.2, 0.4, 0.8), "start");
            // A numeric track axis: one track per slot.
            b.slot_width = Some(1.0);
            s.render_type = DataRenderType::RangeBars(b);
            s
        };
        let mut config = crate::defaults::config();
        config.left_y.genomic = Some(genomic());
        let vertical = bars("v").with_y_segment_column(Some("chrom".into()));
        assert_eq!(
            config.validate_series(std::slice::from_ref(&vertical)),
            Ok(())
        );
        let mut labelled = vertical.clone();
        if let DataRenderType::RangeBars(b) = &mut labelled.render_type {
            b.labels.text = vec!["BRCA1".into()];
        }
        let error = config.validate_series(&[labelled]).unwrap_err();
        assert_eq!(
            (error.field, error.kind),
            ("labels", crate::RuleKind::GenomicRangeBarLabels)
        );
        // Horizontal bars on a genomic y: the position axis is genomic.
        let mut across = config.clone();
        across.bar_groups = Some(BarGroups {
            direction: CategoryBarDirection::Horizontal,
            ..crate::defaults::bar_groups()
        });
        let error = across.validate_series(&[vertical]).unwrap_err();
        assert_eq!(
            (error.field, error.kind),
            ("render_type", crate::RuleKind::GenomicRangeBarPosition)
        );
        across.left_y.genomic = None;
        across.bottom_x.genomic = Some(genomic());
        let horizontal = bars("h").with_x_segment_column(Some("chrom".into()));
        assert_eq!(across.validate_series(&[horizontal]), Ok(()));
    }

    /// #645: the segment table and the segment columns round-trip, and a
    /// document without them writes neither.
    #[cfg(feature = "serde")]
    #[test]
    fn a_genomic_document_round_trips() {
        let mut config = crate::defaults::config();
        let plain = serde_json::to_string(&config).unwrap();
        assert!(!plain.contains("genomic"));
        assert!(
            !serde_json::to_string(&scatter("a"))
                .unwrap()
                .contains("segment")
        );
        config.bottom_x.genomic = Some(genomic().with_order(Some(vec![1, 0].into())));
        let series = vec![on_genomic_x("a")];
        let config_json = serde_json::to_string(&config).unwrap();
        let series_json = serde_json::to_string(&series).unwrap();
        let config_back: Config = serde_json::from_str(&config_json).unwrap();
        let series_back: Vec<SeriesConfig> = serde_json::from_str(&series_json).unwrap();
        assert_eq!(config_back, config);
        assert_eq!(series_back, series);
        assert_eq!(serde_json::to_string(&config_back).unwrap(), config_json);
        assert_eq!(serde_json::to_string(&series_back).unwrap(), series_json);
    }

    /// A polar heatmap document has no new key: it parses and re-serializes
    /// byte-identically.
    #[cfg(feature = "serde")]
    #[test]
    fn a_polar_heatmap_document_round_trips() {
        use crate::data_config::GridLayout;
        let mut config = crate::defaults::config();
        config.set_polar(Some(PolarOptions {
            inner_radius_fraction: 0.1,
            clockwise: true,
            ..crate::defaults::polar_options()
        }));
        let series = vec![polar_field(GridLayout::Edges, true)];
        let config_json = serde_json::to_string(&config).unwrap();
        let series_json = serde_json::to_string(&series).unwrap();
        let config_back: crate::config::Config = serde_json::from_str(&config_json).unwrap();
        let series_back: Vec<SeriesConfig> = serde_json::from_str(&series_json).unwrap();
        assert_eq!(config_back, config);
        assert_eq!(series_back, series);
        assert_eq!(serde_json::to_string(&config_back).unwrap(), config_json);
        assert_eq!(serde_json::to_string(&series_back).unwrap(), series_json);
        assert_eq!(config_back.validate_series(&series_back), Ok(()));
    }

    #[test]
    fn the_chart_rules_name_the_field() {
        let mut config = crate::defaults::config();
        assert_eq!(config.validate_chart(), Ok(()));
        config.bottom_x.max = config.bottom_x.min;
        let error = config.validate_chart().unwrap_err();
        assert_eq!((error.series_id, error.field), (None, "bottom_x"));
    }
}

#[cfg(test)]
mod error_tests {
    use super::ConfigError;
    use crate::RuleKind;

    /// Energy levels and Feynman diagrams are drawn from the configuration,
    /// so they refuse a row set to highlight by name (#651).
    #[test]
    #[cfg(all(feature = "helpers", feature = "energy_levels", feature = "feynman"))]
    fn cpu_drawn_series_refuse_highlighted_rows() {
        let config = crate::Config::new();
        for series in [
            crate::SeriesConfig::energy_levels("e", crate::defaults::energy_level_series()),
            crate::SeriesConfig::feynman("d", crate::defaults::feynman_series()),
        ] {
            let linked = series.with_highlight_rows(Some("rows".into()));
            let error = config
                .validate_series(&[linked])
                .expect_err("highlighted rows are refused");
            assert_eq!(error.field(), "highlight_rows");
            assert_eq!(error.kind(), &RuleKind::HighlightRowsNotDrawn);
        }
    }

    /// The dimmed look's opacity lies in `[0, 1]` and it draws precisely
    /// (#1040).
    #[test]
    fn the_dimmed_look_checks_its_opacity_and_draw_style() {
        use crate::config::{DataSelectionsConfig, RowsLook};
        let with = |opacity: f32| {
            let mut config = crate::Config::new();
            config.picked_data =
                Some(DataSelectionsConfig::new().with_rows_look(RowsLook::Dim { opacity }));
            config
        };
        for opacity in [0.0, 0.5, 1.0] {
            with(opacity)
                .validate_chart()
                .expect("an opacity in [0, 1]");
        }
        for opacity in [-0.1, 1.5, f32::NAN, f32::INFINITY] {
            let error = with(opacity).validate_chart().expect_err("outside [0, 1]");
            assert_eq!(error.field(), "picked_data");
            assert_eq!(error.kind(), &RuleKind::RowsLookOpacity);
        }
        let mut sketch = with(0.3);
        sketch.draw_style = crate::config::DrawStyle::Sketch(crate::config::SketchOptions::new());
        let error = sketch.validate_chart().expect_err("a stylized draw");
        assert_eq!(error.kind(), &RuleKind::RowsLookDrawStyle);
        // The ring is every draw style's.
        let mut ring = crate::Config::new();
        ring.draw_style = crate::config::DrawStyle::Sketch(crate::config::SketchOptions::new());
        ring.picked_data = Some(DataSelectionsConfig::new());
        ring.validate_chart().expect("the ring look");
    }

    /// A draw order orders the markers of a series that draws markers only,
    /// on a flat chart, drawn precisely (#1040).
    #[test]
    #[cfg(feature = "three_d")]
    fn a_draw_order_needs_a_markers_only_series() {
        use crate::data_config::{
            DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, XySeries,
        };
        let series = |xy: XySeries| {
            crate::SeriesConfig::new("s", "x", "y", DataRenderType::Xy(xy))
                .with_draw_order(Some("order".into()))
        };
        let config = crate::Config::new();
        config
            .validate_series(&[series(XySeries::scatter(DataScatterStyleConfig::default()))])
            .expect("markers only");
        for refused in [
            XySeries::line(DataLineStyleConfig::default()),
            XySeries::new(
                Some(DataScatterStyleConfig::default()),
                Some(DataLineStyleConfig::default()),
            ),
        ] {
            let error = config
                .validate_series(&[series(refused)])
                .expect_err("a line keeps the row order");
            assert_eq!(error.field(), "draw_order");
            assert_eq!(error.kind(), &RuleKind::DrawOrderNotDrawn);
        }
        let mut sketch = crate::Config::new();
        sketch.draw_style = crate::config::DrawStyle::Sketch(crate::config::SketchOptions::new());
        let error = sketch
            .validate_series(&[series(XySeries::scatter(DataScatterStyleConfig::default()))])
            .expect_err("a stylized draw");
        assert_eq!(error.kind(), &RuleKind::DrawOrderDrawStyle);
        let mut view = crate::Config::new();
        view.set_view_3d(Some(crate::view3d::View3d::new()));
        let error = view
            .validate_series(&[series(XySeries::scatter(DataScatterStyleConfig::default()))])
            .expect_err("a 3D chart draws by depth");
        assert_eq!(error.kind(), &RuleKind::DrawOrderNotDrawn);
    }

    /// Both fields are omitted from JSON when unset, so older documents
    /// read and save unchanged, and round-trip when set (#1040).
    #[test]
    #[cfg(feature = "serde")]
    fn the_look_and_the_order_round_trip_and_stay_out_of_json_unset() {
        use crate::config::{DataSelectionsConfig, RowsLook};
        use crate::data_config::{DataRenderType, DataScatterStyleConfig, XySeries};
        let plain = DataSelectionsConfig::new();
        let text = serde_json::to_string(&plain).unwrap();
        assert!(!text.contains("rows_look"), "{text}");
        let dim = DataSelectionsConfig::new().with_rows_look(RowsLook::Dim { opacity: 0.25 });
        let text = serde_json::to_string(&dim).unwrap();
        assert!(
            text.contains(r#""rows_look":{"kind":"dim","opacity":0.25}"#),
            "{text}"
        );
        assert_eq!(
            serde_json::from_str::<DataSelectionsConfig>(&text).unwrap(),
            dim
        );
        let series = crate::SeriesConfig::new(
            "s",
            "x",
            "y",
            DataRenderType::Xy(XySeries::scatter(DataScatterStyleConfig::default())),
        );
        let text = serde_json::to_string(&series).unwrap();
        assert!(!text.contains("draw_order"), "{text}");
        let ordered = series.with_draw_order(Some("order".into()));
        let text = serde_json::to_string(&ordered).unwrap();
        assert!(text.contains(r#""draw_order":"order""#), "{text}");
        assert_eq!(
            serde_json::from_str::<crate::SeriesConfig>(&text).unwrap(),
            ordered
        );
    }

    #[test]
    fn a_public_validator_names_its_field_and_keeps_the_rule() {
        let mut groups = crate::defaults::bar_groups();
        groups.group_width = 2.0;
        let rule = groups
            .validate_rule()
            .expect_err("a group wider than its slot");
        let error = groups
            .validate()
            .expect_err("the public validator refuses it too");
        assert_eq!(error.field(), "bar_groups");
        assert_eq!(error.series_id(), None);
        assert_eq!(error.kind(), &rule);
        assert_eq!(error.clone().into_kind(), rule);
        assert_eq!(error.reason(), rule.to_string());
    }

    #[test]
    fn a_series_validator_names_the_series() {
        let error = ConfigError::series("s", "render_type", RuleKind::SeriesIdEmpty);
        assert_eq!(error.series_id(), Some("s"));
        assert_eq!(error.field(), "render_type");
        assert!(
            error
                .to_string()
                .starts_with("series \"s\" (render_type): ")
        );
    }

    #[test]
    fn layout_and_tick_errors_are_errors() {
        let errors: [Box<dyn std::error::Error>; 4] = [
            Box::new(crate::layout::LayoutError::EmptyDataArea),
            Box::new(crate::layout::LayoutError::OverflowHorizontal {
                required: 120.5,
                available: 100,
            }),
            Box::new(crate::layout::LayoutError::InsetHostWithoutDataArea {
                subplot: 0,
                inset: 1,
            }),
            Box::new(crate::tick::TickError::NonPositiveLog),
        ];
        for error in errors {
            assert!(!error.to_string().is_empty());
        }
        assert_eq!(
            crate::layout::LayoutError::OverflowHorizontal {
                required: 120.5,
                available: 100
            }
            .to_string(),
            "the layout needs 120.5 px across but the chart area has 100 px"
        );
    }
}

/// Whether `degrees` is a text angle a chart draws (#819): finite and
/// within `-90..=90`.
pub(crate) fn text_angle_in_range(degrees: f32) -> bool {
    degrees.is_finite() && (-90.0..=90.0).contains(&degrees)
}

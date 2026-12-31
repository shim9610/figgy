//! Typed data selections: PickedDataRef, the highlight policy and the wire form.

use super::*;

/// A renderer-independent reference to one selected data primitive.
///
/// These records carry provenance only. Coordinates, bin edges, matrix
/// values, and contour values remain in the caller's registered source
/// columns / series configuration; read them from there.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "kind", rename_all = "snake_case"))]
#[non_exhaustive]
pub enum PickedDataRef {
    Point {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        point_index: usize,
    },
    HistogramBin {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        bin_index: usize,
        /// The half of a split violin (`ViolinSide::Low` or `High`) at the
        /// category `bin_index`; `None` for every other bin, a box, or a
        /// symmetric violin.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        half: Option<crate::data_config::ViolinSide>,
    },
    MatrixCell {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        /// Canonical x-axis cell/quad index, independent of matrix storage
        /// orientation.
        x_index: usize,
        /// Canonical y-axis cell/quad index, independent of matrix storage
        /// orientation.
        y_index: usize,
    },
    ContourLevel {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        /// Index into `ContourConfig.levels`; the level value itself stays in
        /// the chart configuration SSoT.
        level_index: usize,
        /// Canonical x/y sample-cell indices containing the hit. They identify
        /// the local piece without copying a reconstructed coordinate.
        x_index: usize,
        y_index: usize,
    },
    /// The value label of one category of a category bar, box plot or
    /// radar series: its `labels.text[category_index]`, drawn at the bar
    /// end, above the box or outside the vertex. A selected label is
    /// outlined by its frame and is what a drag moves
    /// (`SeriesConfig::drag_value_label`); `step_selection` does not step
    /// it.
    ValueLabel {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        /// The category, in axis order: the index into `labels.text`. On an
        /// energy-level series, the row in the list `part` names.
        category_index: usize,
        /// On an energy-level series, the list the label belongs to (#203);
        /// `None` for every other series.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        part: Option<crate::energy_levels::LabelPart>,
    },
    /// One triangle of a triangle mesh series (#210): its row in the
    /// triangle index column, in triangle order. The vertex nearest the
    /// cursor is a hover answer and is not stored.
    MeshTriangle {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        triangle_index: usize,
    },
    /// One polygon of a polygon series (#650): its group in the series'
    /// ragged vertex column, in polygon order.
    Polygon {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        polygon_index: usize,
    },
    /// One edge of an edge series (#669): its row in the source and target
    /// columns.
    Edge {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        edge_index: usize,
    },
    /// One bond of a molecule series (#560): its row in the bond columns.
    /// An atom is a [`Self::Point`] whose `point_index` is its atom row.
    MoleculeBond {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        bond_index: usize,
    },
    /// A vertex of a Feynman series (#234): its row in `vertices`. A drag
    /// moves it (`FeynmanSeries::drag_vertex`).
    FeynmanVertex {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        vertex_index: usize,
    },
    /// A propagator of a Feynman series (#234): its row in `propagators`.
    /// A drag bends it (`FeynmanSeries::drag_bend`).
    FeynmanPropagator {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        propagator_index: usize,
    },
    /// A label of a Feynman series (#234): the row `index` of the list
    /// `part` names. A drag moves it (`FeynmanSeries::drag_label`);
    /// `step_selection` does not step it.
    FeynmanLabel {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        source_id: Option<String>,
        series_id: String,
        part: crate::feynman::FeynmanLabelPart,
        index: usize,
    },
}

impl PickedDataRef {
    pub fn source_id(&self) -> Option<&str> {
        match self {
            Self::Point { source_id, .. }
            | Self::HistogramBin { source_id, .. }
            | Self::MatrixCell { source_id, .. }
            | Self::ContourLevel { source_id, .. }
            | Self::ValueLabel { source_id, .. }
            | Self::MeshTriangle { source_id, .. }
            | Self::Polygon { source_id, .. }
            | Self::Edge { source_id, .. }
            | Self::MoleculeBond { source_id, .. }
            | Self::FeynmanVertex { source_id, .. }
            | Self::FeynmanPropagator { source_id, .. }
            | Self::FeynmanLabel { source_id, .. } => source_id.as_deref(),
        }
    }

    pub fn series_id(&self) -> &str {
        match self {
            Self::Point { series_id, .. }
            | Self::HistogramBin { series_id, .. }
            | Self::MatrixCell { series_id, .. }
            | Self::ContourLevel { series_id, .. }
            | Self::ValueLabel { series_id, .. }
            | Self::MeshTriangle { series_id, .. }
            | Self::Polygon { series_id, .. }
            | Self::Edge { series_id, .. }
            | Self::MoleculeBond { series_id, .. }
            | Self::FeynmanVertex { series_id, .. }
            | Self::FeynmanPropagator { series_id, .. }
            | Self::FeynmanLabel { series_id, .. } => series_id,
        }
    }
}

/// Visual policy for typed data selections.
///
/// The selected records are small stable identities. Every overlay resolves
/// its geometry from the same current `Config` and `ColumnPool` used by the
/// normal draw, so an axis/range update cannot leave a stored CPU rectangle or
/// contour segment behind.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default = "crate::defaults::data_selections_config")
)]
#[non_exhaustive]
pub struct DataSelectionsConfig {
    pub visible: bool,
    pub refs: Vec<PickedDataRef>,
    pub highlight_color: Color,
    pub outline_width_px: f32,
    pub point_radius_extra_px: f32,
    pub contour_width_extra_px: f32,
    /// How a series draws the rows of its row set
    /// ([`SeriesConfig::highlight_rows`](crate::data_config::SeriesConfig::highlight_rows), #1040):
    /// ringed in [`Self::highlight_color`] ([`RowsLook::Ring`], the
    /// default, omitted from JSON), or drawn again in their own style over
    /// the rest of the series, which fades ([`RowsLook::Dim`]).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "RowsLook::is_ring")
    )]
    pub rows_look: RowsLook,
}

/// How a series draws the rows it highlights
/// ([`DataSelectionsConfig::rows_look`], #1040). A clicked datum
/// ([`DataSelectionsConfig::refs`]) keeps its ring either way.
/// `#[non_exhaustive]`: looks may be added in patch releases.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "kind", rename_all = "snake_case"))]
#[non_exhaustive]
pub enum RowsLook {
    /// Each highlighted row in the selection look: a point's ring, a bar's
    /// outline, a stroke in [`DataSelectionsConfig::highlight_color`]. A
    /// large selection of dense points fills in as one shape.
    #[default]
    Ring,
    /// The rest of the series fades: a series whose row set holds at least
    /// one row draws its fills, lines, markers, bars, error bars, stems and
    /// edges at `opacity`, then the highlighted rows again over them in
    /// their own style (colour, size and shape, mapped ones included) with
    /// no ring. An empty row set fades nothing. `opacity` lies in `[0, 1]`:
    /// 0 hides the rest, 1 only brings the rows to the top.
    Dim { opacity: f32 },
}

impl RowsLook {
    /// One value of every variant, in declaration order, with placeholder
    /// payloads (#551). Not a host API.
    #[doc(hidden)]
    pub const ALL: &'static [Self] = &[Self::Ring, Self::Dim { opacity: 0.2 }];

    /// Whether this is [`Self::Ring`], the default: the wire form omits it.
    pub fn is_ring(&self) -> bool {
        matches!(self, Self::Ring)
    }

    /// The opacity the rest of a series that highlights rows is drawn at:
    /// `Some` for [`Self::Dim`].
    pub fn dim_opacity(&self) -> Option<f32> {
        match self {
            Self::Dim { opacity } => Some(*opacity),
            Self::Ring => None,
        }
    }
}

/// [`RowsLook::ALL`] lists every variant once, in declaration order (#551).
#[cfg(test)]
#[test]
fn rows_look_all_lists_every_variant() {
    const ARMS: usize = 2;
    let position = |value: &RowsLook| match value {
        RowsLook::Ring => 0,
        RowsLook::Dim { .. } => 1,
    };
    let positions: Vec<usize> = RowsLook::ALL.iter().map(position).collect();
    assert_eq!(positions, (0..ARMS).collect::<Vec<_>>());
}

impl DataSelectionsConfig {
    /// The documented default, built without the `helpers` feature: the
    /// value `DataSelectionsConfig::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::data_selections_config()
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::refs`], for chained construction.
    pub fn with_refs(mut self, refs: Vec<PickedDataRef>) -> Self {
        self.refs = refs;
        self
    }

    /// Sets [`Self::highlight_color`], for chained construction.
    pub fn with_highlight_color(mut self, highlight_color: Color) -> Self {
        self.highlight_color = highlight_color;
        self
    }

    /// Sets [`Self::outline_width_px`], for chained construction.
    pub fn with_outline_width_px(mut self, outline_width_px: f32) -> Self {
        self.outline_width_px = outline_width_px;
        self
    }

    /// Sets [`Self::point_radius_extra_px`], for chained construction.
    pub fn with_point_radius_extra_px(mut self, point_radius_extra_px: f32) -> Self {
        self.point_radius_extra_px = point_radius_extra_px;
        self
    }

    /// Sets [`Self::contour_width_extra_px`], for chained construction.
    pub fn with_contour_width_extra_px(mut self, contour_width_extra_px: f32) -> Self {
        self.contour_width_extra_px = contour_width_extra_px;
        self
    }

    /// Sets [`Self::rows_look`], for chained construction.
    pub fn with_rows_look(mut self, rows_look: RowsLook) -> Self {
        self.rows_look = rows_look;
        self
    }
}

impl DataSelectionsConfig {
    /// No selection, with the default highlight look (#266).
    pub fn empty() -> Self {
        crate::defaults::data_selections_config()
    }
}

/// The document form of [`Config::picked_data`]: the `picked_data` key, and
/// on reading also the `picked_points` key documents wrote before 0.19.
#[cfg(feature = "serde")]
pub(super) mod picked_data_wire {
    use super::{Color, DataSelectionsConfig, PickedDataRef};

    /// The point selection documents wrote before 0.19, read only to be
    /// folded into `picked_data`.
    #[derive(serde::Deserialize)]
    #[serde(default)]
    struct LegacyPickedPoints {
        visible: bool,
        refs: Vec<LegacyPointRef>,
        ring_color: Color,
        ring_width_px: f32,
        radius_extra_px: f32,
    }

    impl Default for LegacyPickedPoints {
        fn default() -> Self {
            let highlight = DataSelectionsConfig::empty();
            Self {
                visible: highlight.visible,
                refs: Vec::new(),
                ring_color: highlight.highlight_color,
                ring_width_px: highlight.outline_width_px,
                radius_extra_px: highlight.point_radius_extra_px,
            }
        }
    }

    #[derive(serde::Deserialize)]
    struct LegacyPointRef {
        #[serde(default)]
        source_id: Option<String>,
        series_id: String,
        point_index: usize,
    }

    #[derive(serde::Deserialize)]
    struct Wire {
        #[serde(default)]
        picked_points: Option<LegacyPickedPoints>,
        #[serde(default)]
        picked_data: Option<DataSelectionsConfig>,
    }

    #[derive(serde::Serialize)]
    struct WireRef<'a> {
        #[serde(skip_serializing_if = "Option::is_none")]
        picked_data: Option<&'a DataSelectionsConfig>,
    }

    pub(in crate::config) fn serialize<S: serde::Serializer>(
        picked_data: &Option<DataSelectionsConfig>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(
            &WireRef {
                picked_data: picked_data.as_ref(),
            },
            serializer,
        )
    }

    pub(in crate::config) fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<DataSelectionsConfig>, D::Error> {
        let Wire {
            picked_points,
            picked_data,
        } = <Wire as serde::Deserialize>::deserialize(deserializer)?;
        let Some(legacy) = picked_points else {
            return Ok(picked_data);
        };
        let points = legacy.refs.into_iter().map(|point| PickedDataRef::Point {
            source_id: point.source_id,
            series_id: point.series_id,
            point_index: point.point_index,
        });
        Ok(Some(match picked_data {
            // The typed selection keeps its own look; the points join it
            // when they were shown.
            Some(mut selection) => {
                if legacy.visible {
                    selection.refs.extend(points);
                }
                selection
            }
            None => DataSelectionsConfig {
                visible: legacy.visible,
                refs: points.collect(),
                highlight_color: legacy.ring_color,
                outline_width_px: legacy.ring_width_px,
                point_radius_extra_px: legacy.radius_extra_px,
                // The legacy points had no contour to widen.
                contour_width_extra_px: DataSelectionsConfig::empty().contour_width_extra_px,
                rows_look: super::RowsLook::Ring,
            },
        }))
    }
}

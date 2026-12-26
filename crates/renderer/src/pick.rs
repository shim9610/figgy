//! Pick results, and the CPU twins of the draw shaders' coverage as test
//! support.
//!
//! [`PickedPoint`] and [`PickedData`] are what `crate::ChartMut::pick` and
//! `pick_chart_data` resolve to. The CPU picker (`pick_nearest_point` and the
//! twins of the shader functions it mirrors) is test support only: it
//! compiles under the `test-internals` feature, which the crate's own tests enable
//! through a dev-dependency on the crate itself, as `pick::cpu_twin`, from
//! `tests/support/cpu_twin.rs`. A packaged crate builds its tests without
//! the feature, so every test that needs the twins is gated on it.

/// The CPU picker and the shader twins, test support compiled only under
/// the `test-internals` feature: public so the crate's integration tests reach it.
#[cfg(feature = "test-internals")]
#[doc(hidden)]
#[path = "../tests/support/cpu_twin.rs"]
pub mod cpu_twin;

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PickedPoint {
    pub source_id: Option<String>,
    pub series_id: String,
    pub point_index: usize,
    pub distance_px: f32,
}

/// A registered chart's resolved pick (#381): the hit, the series that owns
/// the ink at the cursor, and every series' datum nearest to the cursor.
///
/// `owner` is the topmost series drawn at the inked texel nearest to the
/// cursor within the request's `max_distance_px` (an exact tie goes to the
/// active layer, then to the series drawn later), and `None` when no drawn
/// ink is in reach (a miss). `hit` is the owner's nearest datum when the
/// owner has point data (a line, scatter, vector, ternary region or box
/// plot points series), and `None` for a body or fill owner (bars, cells,
/// bins, boxes), whose typed hit the data pick answers. `nearest` holds
/// each pickable series' nearest datum (in drawing order, with its layer
/// and screen distance) whether or not the cursor hits, so a host can
/// apply a rule of its own. A series the draw places nothing of has no
/// entry.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct PickResult {
    pub hit: Option<PickedPoint>,
    pub nearest: Vec<crate::gpu_pick::NearestDatum>,
    pub owner: Option<crate::InkOwner>,
}

impl PickedPoint {
    /// The point `point_index` of series `series_id` (read from source
    /// `source_id`), `distance_px` canvas pixels from the cursor.
    pub fn new(
        source_id: Option<String>,
        series_id: String,
        point_index: usize,
        distance_px: f32,
    ) -> Self {
        Self {
            source_id,
            series_id,
            point_index,
            distance_px,
        }
    }
}

impl From<crate::gpu_pick::NearestDatum> for PickedPoint {
    fn from(datum: crate::gpu_pick::NearestDatum) -> Self {
        Self {
            source_id: datum.source_id,
            series_id: datum.series_id,
            point_index: datum.point_index,
            distance_px: datum.distance_px,
        }
    }
}

/// One exact data-primitive hit.
///
/// The result contains only source identity and stable indices. Data values,
/// coordinates, bar bounds, and reconstructed contour endpoints remain in the
/// registered columns / chart configuration and are never mirrored onto the
/// CPU by the GPU picker.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PickedData {
    Point {
        source_id: Option<String>,
        series_id: String,
        point_index: usize,
        distance_px: f32,
    },
    HistogramBin {
        source_id: Option<String>,
        series_id: String,
        bin_index: usize,
        /// The half of a split violin under the cursor; `None` for every
        /// other bin, a box or a symmetric violin.
        half: Option<crate::data_config::ViolinSide>,
        /// A drawn length along the value axis in display pixels, for the
        /// hit of a range bar (the bar's) or a range link (its
        /// predecessor's, which a link exit drag divides its pixels by to
        /// move the stored fraction); `None` for every other bin. A display
        /// parameter read from the drawn bar, not data
        /// (`RangeLinkSeries::drag_link_exit`).
        extent_px: Option<f32>,
        distance_px: f32,
    },
    MatrixCell {
        source_id: Option<String>,
        series_id: String,
        x_index: usize,
        y_index: usize,
        distance_px: f32,
    },
    ContourLevel {
        source_id: Option<String>,
        series_id: String,
        level_index: usize,
        x_index: usize,
        y_index: usize,
        distance_px: f32,
    },
    /// The value label of category `category_index` of a category bar, box
    /// plot or radar series: its `labels.text[category_index]` as drawn.
    /// `distance_px` is the distance to its selection box, 0 inside it.
    ValueLabel {
        source_id: Option<String>,
        series_id: String,
        category_index: usize,
        /// On an energy-level series, the list the label belongs to (#203);
        /// `category_index` is then its row there. `None` otherwise.
        part: Option<crate::LabelPart>,
        distance_px: f32,
    },
    /// One triangle of a triangle mesh series (#210): its row in the
    /// triangle index column. `vertex_index` is the triangle's vertex
    /// nearest the cursor, a hover answer that the stored selection
    /// ([`PickedDataRef::MeshTriangle`](crate::config::PickedDataRef::MeshTriangle))
    /// does not keep. `distance_px` is 0 inside the triangle.
    MeshTriangle {
        source_id: Option<String>,
        series_id: String,
        triangle_index: usize,
        vertex_index: usize,
        distance_px: f32,
    },
    /// One polygon of a polygon series (#650): its group in the ragged
    /// vertex column. `distance_px` is 0 inside its fill, otherwise the
    /// distance to its outline's ink.
    Polygon {
        source_id: Option<String>,
        series_id: String,
        polygon_index: usize,
        distance_px: f32,
    },
    /// One edge of an edge series (#669): its row in the edge columns.
    /// `distance_px` is the distance to its drawn shaft or head, 0 on it.
    Edge {
        source_id: Option<String>,
        series_id: String,
        edge_index: usize,
        distance_px: f32,
    },
    /// A vertex of a Feynman series (#234): its row in `vertices`.
    /// `distance_px` is the distance to its marker, 0 on it.
    /// One bond of a molecule series (#560): its row in the bond columns.
    /// An atom answers as [`Self::Point`] with its atom row.
    MoleculeBond {
        source_id: Option<String>,
        series_id: String,
        bond_index: usize,
        distance_px: f32,
    },
    FeynmanVertex {
        source_id: Option<String>,
        series_id: String,
        vertex_index: usize,
        distance_px: f32,
    },
    /// A propagator of a Feynman series (#234): its row in `propagators`.
    /// `distance_px` is the distance to its ink, 0 on it.
    FeynmanPropagator {
        source_id: Option<String>,
        series_id: String,
        propagator_index: usize,
        distance_px: f32,
    },
    /// A label of a Feynman series (#234): row `index` of the list `part`
    /// names. `distance_px` is the distance to its box, 0 inside it.
    FeynmanLabel {
        source_id: Option<String>,
        series_id: String,
        part: crate::FeynmanLabelPart,
        index: usize,
        distance_px: f32,
    },
}

impl PickedData {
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

    pub fn distance_px(&self) -> f32 {
        match self {
            Self::Point { distance_px, .. }
            | Self::HistogramBin { distance_px, .. }
            | Self::MatrixCell { distance_px, .. }
            | Self::ContourLevel { distance_px, .. }
            | Self::ValueLabel { distance_px, .. }
            | Self::MeshTriangle { distance_px, .. }
            | Self::Polygon { distance_px, .. }
            | Self::Edge { distance_px, .. }
            | Self::MoleculeBond { distance_px, .. }
            | Self::FeynmanVertex { distance_px, .. }
            | Self::FeynmanPropagator { distance_px, .. }
            | Self::FeynmanLabel { distance_px, .. } => *distance_px,
        }
    }

    pub fn to_ref(&self) -> crate::config::PickedDataRef {
        match self {
            Self::Point {
                source_id,
                series_id,
                point_index,
                ..
            } => crate::config::PickedDataRef::Point {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                point_index: *point_index,
            },
            Self::HistogramBin {
                source_id,
                series_id,
                bin_index,
                half,
                ..
            } => crate::config::PickedDataRef::HistogramBin {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                bin_index: *bin_index,
                half: *half,
            },
            Self::MatrixCell {
                source_id,
                series_id,
                x_index,
                y_index,
                ..
            } => crate::config::PickedDataRef::MatrixCell {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                x_index: *x_index,
                y_index: *y_index,
            },
            Self::ContourLevel {
                source_id,
                series_id,
                level_index,
                x_index,
                y_index,
                ..
            } => crate::config::PickedDataRef::ContourLevel {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                level_index: *level_index,
                x_index: *x_index,
                y_index: *y_index,
            },
            Self::MoleculeBond {
                source_id,
                series_id,
                bond_index,
                ..
            } => crate::config::PickedDataRef::MoleculeBond {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                bond_index: *bond_index,
            },
            Self::ValueLabel {
                source_id,
                series_id,
                category_index,
                part,
                ..
            } => crate::config::PickedDataRef::ValueLabel {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                category_index: *category_index,
                part: *part,
            },
            Self::MeshTriangle {
                source_id,
                series_id,
                triangle_index,
                ..
            } => crate::config::PickedDataRef::MeshTriangle {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                triangle_index: *triangle_index,
            },
            Self::Polygon {
                source_id,
                series_id,
                polygon_index,
                ..
            } => crate::config::PickedDataRef::Polygon {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                polygon_index: *polygon_index,
            },
            Self::Edge {
                source_id,
                series_id,
                edge_index,
                ..
            } => crate::config::PickedDataRef::Edge {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                edge_index: *edge_index,
            },
            Self::FeynmanVertex {
                source_id,
                series_id,
                vertex_index,
                ..
            } => crate::config::PickedDataRef::FeynmanVertex {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                vertex_index: *vertex_index,
            },
            Self::FeynmanPropagator {
                source_id,
                series_id,
                propagator_index,
                ..
            } => crate::config::PickedDataRef::FeynmanPropagator {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                propagator_index: *propagator_index,
            },
            Self::FeynmanLabel {
                source_id,
                series_id,
                part,
                index,
                ..
            } => crate::config::PickedDataRef::FeynmanLabel {
                source_id: source_id.clone(),
                series_id: series_id.clone(),
                part: *part,
                index: *index,
            },
        }
    }
}

impl From<PickedPoint> for PickedData {
    fn from(point: PickedPoint) -> Self {
        Self::Point {
            source_id: point.source_id,
            series_id: point.series_id,
            point_index: point.point_index,
            distance_px: point.distance_px,
        }
    }
}

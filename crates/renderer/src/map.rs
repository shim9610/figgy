//! The map chart (#699): vector tiles drawn straight from their FGM
//! payloads. The host lends a [`MapSource`] to each call that reads tiles;
//! the renderer copies a tile's payload once into its GPU tile arena and
//! keeps, on the CPU, only the resident-tile table (G1, G3). The camera
//! picks the level and the visible tiles; the draws pull vertices from the
//! arena (`map.wgsl`). `crates/model/MAP.md` describes the format.

#[cfg(feature = "map")]
pub use model::map::{
    MapCamera, MapConfig, MapConfigError, MapFeature, MapHighlight, MapLabelOffset, MapLabelStyle,
    MapLayerStyle, MapLegend, MapScaleBar, MapSource, TileId, TileReply,
};

/// The assembled map module: fills, lines and points over the tile arena,
/// in each style's fixed colours and radii.
#[cfg(any(test, feature = "test-internals", feature = "map"))]
pub(crate) const MAP_SHADER: crate::shader_assembly::Assembled = crate::shader_assembly::assembled!(
    "data_render/common/map_tile.wgsl",
    "data_render/common/map_values_off.wgsl",
    "map.wgsl",
);

/// The map module of the value pipelines (#1041): the same draws, coloured
/// and sized by feature values read from the column pool.
#[cfg(any(test, feature = "test-internals", feature = "map"))]
pub(crate) const MAP_VALUES_SHADER: crate::shader_assembly::Assembled = crate::shader_assembly::assembled!(
    "data_render/common/map_tile.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/common/map_values.wgsl",
    "map.wgsl",
);

#[cfg(any(test, feature = "test-internals", feature = "map"))]
/// The map label draws (#699 phase 5): the tile reads, the label records
/// and the draw of the kept labels.
pub(crate) const MAP_LABEL_SHADER: crate::shader_assembly::Assembled = crate::shader_assembly::assembled!(
    "data_render/common/map_tile.wgsl",
    "data_render/common/map_values_off.wgsl",
    "data_render/common/map_label_types.wgsl",
    "map_label.wgsl",
);

#[cfg(any(test, feature = "test-internals", feature = "map"))]
/// The map label draws of the value pipelines (#1041): the label marker
/// coloured and sized by its feature's values.
pub(crate) const MAP_LABEL_VALUES_SHADER: crate::shader_assembly::Assembled = crate::shader_assembly::assembled!(
    "data_render/common/map_tile.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/common/map_values.wgsl",
    "data_render/common/map_label_types.wgsl",
    "map_label.wgsl",
);

#[cfg(any(test, feature = "test-internals", feature = "map"))]
/// The map label placement (#699 phase 5): gather, sort and place.
pub(crate) const MAP_LABEL_PLACE_SHADER: crate::shader_assembly::Assembled = crate::shader_assembly::assembled!(
    "data_render/common/map_tile.wgsl",
    "data_render/common/map_label_types.wgsl",
    "map_label_place.wgsl",
);

#[cfg(feature = "map")]
mod arena;
#[cfg(feature = "map")]
mod create;
#[cfg(feature = "map")]
pub(crate) mod decorate;
#[cfg(feature = "map")]
mod frame;
#[cfg(feature = "map")]
mod labels;
#[cfg(feature = "map")]
mod pick;
#[cfg(feature = "map")]
pub(crate) mod placement;
#[cfg(feature = "map")]
mod prepare;
#[cfg(feature = "map")]
mod render;
#[cfg(all(test, feature = "map"))]
pub(crate) mod tests;

#[cfg(feature = "map")]
pub(crate) use arena::MapArena;
#[cfg(all(test, feature = "map"))]
pub(crate) use create::LabelPipelines;
#[cfg(feature = "map")]
pub(crate) use create::MapPipelines;
#[cfg(feature = "map")]
pub use frame::MapFrame;
#[cfg(feature = "map")]
pub use pick::{MapPick, MapPickTicket};
#[cfg(feature = "map")]
pub(crate) use prepare::MapCache;
#[cfg(feature = "map")]
pub(crate) use render::MapTicket;

#[cfg(feature = "map")]
/// Why a map chart call failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum MapError {
    /// The document was refused ([`MapConfig::validate`]).
    Invalid(MapConfigError),
    /// The target format is not RGBA8 or BGRA8, linear or sRGB.
    TargetFormat,
    /// A size below one pixel, a scale below 0.5 or not finite, or an
    /// export larger than the device allows.
    Size,
    /// A payload the source returned is not a valid FGM tile.
    Tile {
        id: TileId,
        error: model::map::FgmError,
    },
    /// The GPU memory budget does not hold the tiles the view needs.
    Budget { needed: u64, limit: u64 },
    /// The visible tiles need a tile arena larger than the device's largest
    /// storage binding.
    ArenaLimit { needed: u64, limit: u64 },
    /// A GPU operation failed.
    Gpu(String),
    /// A map link was refused, or could not keep its two sides together
    /// (`Renderer::link_map`, #699 phase 4).
    Link(MapLinkError),
}

#[cfg(feature = "map")]
/// Why a map link ([`crate::Renderer::link_map`]) was refused, or could not
/// keep its two sides together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MapLinkError {
    /// The layer is not the chart's base, one of its overlays or one of its
    /// subplots, or the chart no longer has it.
    Layer,
    /// The layer's x axis is not linear, its y axis not Web Mercator, or
    /// one of them is inverted.
    Axes,
    /// The subplot's x or y axis follows another cell
    /// ([`crate::Subplot::link_x`]): it takes its range from there.
    FollowsCell,
    /// The layer's plot (the chart's base with its overlays, or one
    /// subplot) already follows a map: it has one set of ranges.
    Taken,
    /// The chart's view is wider than the world (a zoom below 0) or deeper
    /// than the deepest zoom, or one of its ranges is empty.
    View,
    /// The follower's data area cannot be placed where the owner's is:
    /// the chart's margins cannot place it, or it leaves the chart's area.
    DataArea,
    /// The link is not one of this renderer's live links.
    Unknown,
}

#[cfg(feature = "map")]
impl std::fmt::Display for MapLinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Layer => "a map link joins a chart's base, an overlay or a subplot",
            Self::Axes => {
                "a map link needs a linear x axis and a Web Mercator y axis, neither inverted"
            }
            Self::FollowsCell => "the subplot's axis follows another cell",
            Self::Taken => "the plot already follows a map",
            Self::View => "the view is wider than the world, too deep, or empty",
            Self::DataArea => "the data area cannot be placed where the other side's is",
            Self::Unknown => "unknown map link",
        })
    }
}

#[cfg(feature = "map")]
impl std::fmt::Display for MapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(e) => write!(f, "{e}"),
            Self::TargetFormat => f.write_str("a map chart draws into RGBA8 or BGRA8 targets"),
            Self::Size => f.write_str(
                "map size must be at least 1 px at a finite scale of at least 0.5, within the \
                 device's limits",
            ),
            Self::Tile { id, error } => write!(f, "tile {}/{}/{}: {error}", id.z, id.x, id.y),
            Self::Budget { needed, limit } => {
                write!(f, "map GPU budget: {needed} bytes needed, limit {limit}")
            }
            Self::ArenaLimit { needed, limit } => write!(
                f,
                "the visible tiles need a {needed}-byte tile arena; the device binds at most \
                 {limit} bytes"
            ),
            Self::Gpu(s) => f.write_str(s),
            Self::Link(error) => write!(f, "map link: {error}"),
        }
    }
}

#[cfg(feature = "map")]
impl std::error::Error for MapError {}

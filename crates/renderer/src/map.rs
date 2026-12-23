//! The map chart (#699): vector tiles drawn straight from their FGM
//! payloads. The host lends a [`MapSource`] to each call that reads tiles;
//! the renderer copies a tile's payload once into its GPU tile arena and
//! keeps, on the CPU, only the resident-tile table (G1, G3). The camera
//! picks the level and the visible tiles; the draws pull vertices from the
//! arena (`map.wgsl`). `crates/model/MAP.md` describes the format.

#[cfg(feature = "map")]
pub use model::map::{
    MapCamera, MapConfig, MapConfigError, MapFeature, MapHighlight, MapLayerStyle, MapLegend,
    MapScaleBar, MapSource, TileId, TileReply,
};

/// The assembled map module: fills, lines and points over the tile arena.
#[cfg(any(test, feature = "test-internals", feature = "map"))]
pub(crate) const MAP_SHADER: crate::shader_assembly::Assembled =
    crate::shader_assembly::assembled!("data_render/common/map_tile.wgsl", "map.wgsl",);

#[cfg(feature = "map")]
mod arena;
#[cfg(feature = "map")]
mod create;
#[cfg(feature = "map")]
mod decorate;
#[cfg(feature = "map")]
mod frame;
#[cfg(feature = "map")]
mod pick;
#[cfg(feature = "map")]
mod prepare;
#[cfg(feature = "map")]
mod render;
#[cfg(all(test, feature = "map"))]
pub(crate) mod tests;

#[cfg(feature = "map")]
pub(crate) use arena::MapArena;
#[cfg(feature = "map")]
pub(crate) use create::MapPipelines;
#[cfg(feature = "map")]
pub use frame::MapFrame;
#[cfg(feature = "map")]
pub use pick::MapPickTicket;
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
        }
    }
}

#[cfg(feature = "map")]
impl std::error::Error for MapError {}

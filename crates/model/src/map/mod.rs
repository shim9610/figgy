//! Map tiles (#699): the tile pyramid's addressing, the Web Mercator
//! projection and the FGM tile payload.
//!
//! A map is a quadtree pyramid of tiles. Each tile carries an FGM payload:
//! GPU-ready, little-endian sections of tile-local `u16` vertices,
//! pre-tessellated triangle indices, polyline runs, points and per-item
//! feature ids. `figgy-geo` writes these payloads (projection,
//! simplification per level, triangulation and quantization are host work,
//! rule G2); the renderer validates one with [`fgm::TileView::parse`] and
//! copies its bytes unchanged into its tile arena (rule G3).
//!
//! The format is specified in `crates/model/MAP.md`. This module is its
//! single source of truth: the writer and the reader share these constants
//! and this parser.

pub mod config;
pub mod fgm;
pub mod mercator;
pub mod source;
pub mod tile;

pub use config::{
    MapCamera, MapConfig, MapConfigError, MapFeature, MapHighlight, MapLabelOffset, MapLabelStyle,
    MapLayerStyle, MapLegend, MapScaleBar,
};
pub use fgm::{FgmError, SectionKind, SectionView, TileView};
pub use source::{MapSource, TileReply};
pub use tile::TileId;

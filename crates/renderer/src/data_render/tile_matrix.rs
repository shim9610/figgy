//! Tile matrix series (#648): the assembled module and the lane table
//! layout its draw, highlight and pick read.
//!
//! A letter glyph's coverage is the exact area coverage of its outline
//! (`area_coverage.wgsl`), whose segments follow the lane table's header.
//!
//! A tile matrix draws over the category bar pipeline layout (transform,
//! style, the bar style map as its glyph table, the category bar data group
//! as its pool, params and lane table), through its own module, which a
//! renderer compiles only when it draws a tile matrix. SHADER_COMMON.md
//! §5.32 describes the tables.

/// The assembled tile matrix module: the projection, the column lanes, the
/// ramp and the marker shapes, then the tile input and its entries.
pub(crate) const TILE_MATRIX_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/marker.wgsl",
    "data_render/common/size_map.wgsl",
    "data_render/common/area_coverage.wgsl",
    "data_render/tile_matrix/tile_input.wgsl",
    "data_render/tile_matrix/tile_entry.wgsl",
);
/// The full assembly of [`TILE_MATRIX_SHADER_BY_SET`].
#[cfg(any(test, feature = "test-internals"))]
pub(crate) const TILE_MATRIX_SHADER: crate::shader_assembly::Assembled =
    TILE_MATRIX_SHADER_BY_SET.mercator;

/// The tile matrix module, assembled for `set`.
pub(crate) fn shader_module(
    device: &wgpu::Device,
    set: crate::shader_assembly::AssemblySet,
) -> wgpu::ShaderModule {
    crate::gpu_compile::shader_module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some("figgy tile matrix shader"),
            source: wgpu::ShaderSource::Wgsl(TILE_MATRIX_SHADER_BY_SET.of(set).source().into()),
        },
    )
}

/// Vertices per instance: one quad. Must match `tile_entry.wgsl`'s
/// `TILE_VERTICES`.
pub const TILE_MATRIX_VERTICES: u32 = 6;

// The lane table header (`tile_input.wgsl`'s `TILE_LANE_*`): lane bases of
// the columns, counts, flags and the scalars of the maps, as u32 words (f32
// bits where a scalar is a float, `(hi, lo)` pairs taking two words).
pub(crate) const TILE_LANE_X: usize = 0;
pub(crate) const TILE_LANE_Y: usize = 1;
pub(crate) const TILE_LANE_GLYPH: usize = 2;
pub(crate) const TILE_LANE_COLOR: usize = 3;
pub(crate) const TILE_LANE_SIZE: usize = 4;
pub(crate) const TILE_LANE_GLYPHS: usize = 5;
pub(crate) const TILE_LANE_STOPS: usize = 6;
pub(crate) const TILE_LANE_FLAGS: usize = 7;
pub(crate) const TILE_LANE_DENSE: usize = 8;
pub(crate) const TILE_LANE_BACKGROUND: usize = 9;
pub(crate) const TILE_LANE_X_CATEGORIES: usize = 10;
pub(crate) const TILE_LANE_Y_CATEGORIES: usize = 11;
pub(crate) const TILE_LANE_X_ORDER: usize = 12;
pub(crate) const TILE_LANE_Y_ORDER: usize = 13;
pub(crate) const TILE_LANE_GAP: usize = 14;
pub(crate) const TILE_LANE_Z_MIN: usize = 16;
pub(crate) const TILE_LANE_Z_MAX: usize = 18;
pub(crate) const TILE_LANE_SIZE_MIN: usize = 20;
pub(crate) const TILE_LANE_SIZE_MAX: usize = 22;
pub(crate) const TILE_LANE_SIZE_FRACTIONS: usize = 24;
pub(crate) const TILE_LANE_NAN: usize = 26;
pub(crate) const TILE_LANE_BACKGROUND_COLOR: usize = 30;
pub(crate) const TILE_LANE_X_CELLS: usize = 34;
pub(crate) const TILE_LANE_Y_CELLS: usize = 35;
/// f32 bits: the smallest glyph box height in render pixels at which a
/// letter glyph draws (#672).
pub(crate) const TILE_LANE_LETTER_MIN: usize = 36;
/// Words of the header: the whole lane table. The order words hold the pool
/// lane bases of the axes' shared inverse order tables (#647).
pub(crate) const TILE_HEADER: usize = 37;

/// A lane or order table that is not there.
pub(crate) const TILE_ABSENT: u32 = u32::MAX;

pub(crate) const TILE_FLAG_COLOR: u32 = 1;
pub(crate) const TILE_FLAG_LOG_Z: u32 = 2;
pub(crate) const TILE_FLAG_SIZE: u32 = 4;
pub(crate) const TILE_FLAG_SIZE_AREA: u32 = 8;
pub(crate) const TILE_FLAG_DENSE: u32 = 16;

/// `TileGlyphSlot.params.w` of a box glyph.
pub(crate) const TILE_KIND_RECT: f32 = 0.0;
/// `TileGlyphSlot.params.w` of a marker glyph.
pub(crate) const TILE_KIND_MARKER: f32 = 1.0;
/// `TileGlyphSlot.params.w` of a letter glyph (#672): `params.y` is the
/// lane table word its outline starts at, `params.z` its segment count,
/// `unused.x` its ink aspect.
#[cfg(any(test, feature = "sequence"))]
pub(crate) const TILE_KIND_LETTER: f32 = 2.0;

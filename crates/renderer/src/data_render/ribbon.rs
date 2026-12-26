//! Ribbon series (#649): the ribbon module, its lane table layout and its
//! vertex counts.
//!
//! A ribbon draws through the category bar data layout (group 3: the pool,
//! the params uniform and the series' lane table), so it adds no binding.
//! Its module is its own and compiled lazily (`ShaderModules::ribbon`), so
//! a renderer that draws no ribbon never compiles it. Nothing per link is
//! stored: the lane table holds the series' column lane bases and look,
//! and every vertex rebuilds its link from the columns
//! (`common/ribbon.wgsl`, whose header comment is the geometry).

/// The ribbon module: its fragment (`common/ribbon.wgsl`), the plain value
/// placement (`common/ribbon_place.wgsl`), its entries
/// (`common/ribbon_entry.wgsl`) and the pick plumbing it shares with the
/// bar module (`bar_columnar.wgsl`, whose reduction folds its workgroup
/// partials).
pub(crate) const RIBBON_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/material.wgsl",
    "data_render/common/bounded_shading.wgsl",
    "data_render/common/radial_sector.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/category_bars.wgsl",
    "data_render/common/selection_rows.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/category_jitter.wgsl",
    "data_render/common/errorbar_segment.wgsl",
    "data_render/common/arc_pair.wgsl",
    "data_render/common/line_stroke.wgsl",
    "data_render/common/ribbon.wgsl",
    "data_render/common/ribbon_place.wgsl",
    "data_render/common/ribbon_entry.wgsl",
    "data_render/bar_columnar.wgsl",
);

/// The genomic ribbon module (#645): the ribbon module with the genomic
/// value placement (`common/ribbon_place_genomic.wgsl`) and the start
/// table beside the transform at group 0 binding 1
/// (`genomic_draw_binding.wgsl`).
#[cfg(feature = "genomic")]
pub(crate) const RIBBON_GENOMIC_SHADER_BY_SET: crate::shader_assembly::AssembledBySet = crate::shader_assembly::assembled_by_set!(
    "data_render/common/transform.wgsl",
    "data_render/common/style.wgsl",
    set,
    "data_render/common/projection.wgsl",
    "data_render/common/data_pick.wgsl",
    "data_render/common/material.wgsl",
    "data_render/common/bounded_shading.wgsl",
    "data_render/common/radial_sector.wgsl",
    "data_render/common/column_lanes.wgsl",
    "data_render/common/category_bars.wgsl",
    "data_render/common/selection_rows.wgsl",
    "data_render/common/ramp.wgsl",
    "data_render/common/sketch_noise.wgsl",
    "data_render/common/category_jitter.wgsl",
    "data_render/common/errorbar_segment.wgsl",
    "data_render/common/arc_pair.wgsl",
    "data_render/common/line_stroke.wgsl",
    "data_render/common/ribbon.wgsl",
    "data_render/common/genomic.wgsl",
    "data_render/common/genomic_draw_binding.wgsl",
    "data_render/common/ribbon_place_genomic.wgsl",
    "data_render/common/ribbon_entry.wgsl",
    "data_render/bar_columnar.wgsl",
);

/// Lane table entries (`common/ribbon.wgsl`'s `RIBBON_LANE_*`).
pub(crate) const RIBBON_LANE_SOURCE: usize = 0;
pub(crate) const RIBBON_LANE_TARGET: usize = 4;
pub(crate) const RIBBON_END_START: usize = 0;
pub(crate) const RIBBON_END_END: usize = 1;
pub(crate) const RIBBON_END_SEGMENT: usize = 2;
pub(crate) const RIBBON_END_LANE: usize = 3;
pub(crate) const RIBBON_LANE_COLOR: usize = 8;
pub(crate) const RIBBON_LANE_SIZE: usize = 9;
pub(crate) const RIBBON_LANE_FLAGS: usize = 10;
pub(crate) const RIBBON_LANE_PIECES: usize = 11;
pub(crate) const RIBBON_LANE_CURVATURE: usize = 12;
pub(crate) const RIBBON_LANE_FIXED: usize = 13;
pub(crate) const RIBBON_LANE_WIDTH: usize = 17;
pub(crate) const RIBBON_LANE_OUTLINE_WIDTH: usize = 18;
pub(crate) const RIBBON_LANE_OUTLINE_COLOR: usize = 19;
pub(crate) const RIBBON_LANE_Z_MIN: usize = 23;
pub(crate) const RIBBON_LANE_Z_MAX: usize = 25;
pub(crate) const RIBBON_LANE_NAN_COLOR: usize = 27;
pub(crate) const RIBBON_LANE_SIZE_MIN: usize = 31;
pub(crate) const RIBBON_LANE_SIZE_MAX: usize = 33;
pub(crate) const RIBBON_LANE_SIZE_PX: usize = 35;
pub(crate) const RIBBON_LANE_STOP_COUNT: usize = 37;
/// Entries before the colour map's stops: the fixed part of the table.
pub(crate) const RIBBON_LANES: usize = 38;
/// A lane base for an absent column.
pub(crate) const RIBBON_LANE_ABSENT: u32 = u32::MAX;

pub(crate) const RIBBON_FLAG_STROKE: u32 = 1;
pub(crate) const RIBBON_FLAG_ALONG_Y: u32 = 2;
pub(crate) const RIBBON_FLAG_ARC_NEGATIVE: u32 = 4;
pub(crate) const RIBBON_FLAG_COLOR_MAP: u32 = 8;
pub(crate) const RIBBON_FLAG_SIZE_MAP: u32 = 16;
pub(crate) const RIBBON_FLAG_OUTLINE: u32 = 32;
pub(crate) const RIBBON_FLAG_SIZE_AREA: u32 = 64;
pub(crate) const RIBBON_FLAG_LOG_Z: u32 = 128;
pub(crate) const RIBBON_FLAG_POLAR: u32 = 256;

/// The fewest and the most pieces a curve is tessellated into.
pub(crate) const RIBBON_MIN_PIECES: u32 = 32;
pub(crate) const RIBBON_MAX_PIECES: u32 = 256;
/// Render pixels of the plot's diagonal per piece.
const RIBBON_PIECE_PX: f32 = 16.0;
/// A polar cap's pieces per curve piece (`RIBBON_CAP_DIVISOR`).
pub(crate) const RIBBON_CAP_DIVISOR: u32 = 4;

/// Pieces per curve for a plot `width` by `height` render pixels: one per
/// 16 pixels of its diagonal, 32 to 256, a multiple of four. A display
/// parameter (rule 1): how finely the drawn curve is cut, never a count of
/// data.
pub(crate) fn ribbon_pieces(width: f32, height: f32) -> u32 {
    let diagonal = (width * width + height * height).sqrt();
    let pieces = if diagonal.is_finite() {
        (diagonal / RIBBON_PIECE_PX).ceil()
    } else {
        0.0
    };
    // `as` saturates: a NaN or a negative diagonal gives the minimum.
    let pieces = (pieces as u32).clamp(RIBBON_MIN_PIECES, RIBBON_MAX_PIECES);
    pieces.next_multiple_of(RIBBON_CAP_DIVISOR)
}

/// Vertices per link: six per quad, `pieces` quads, and on a polar band
/// two caps of `pieces / 4` quads (`ribbon_vertices` in the shader).
pub(crate) fn ribbon_vertices(pieces: u32, polar_band: bool) -> u32 {
    let caps = if polar_band {
        2 * (pieces / RIBBON_CAP_DIVISOR)
    } else {
        0
    };
    6 * (pieces + caps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_follow_the_plot_diagonal_within_their_bounds() {
        assert_eq!(ribbon_pieces(0.0, 0.0), RIBBON_MIN_PIECES);
        assert_eq!(ribbon_pieces(f32::NAN, 10.0), RIBBON_MIN_PIECES);
        assert_eq!(ribbon_pieces(800.0, 600.0), 64);
        assert_eq!(ribbon_pieces(1.0e6, 1.0e6), RIBBON_MAX_PIECES);
        assert_eq!(ribbon_pieces(530.0, 530.0) % RIBBON_CAP_DIVISOR, 0);
        assert_eq!(ribbon_vertices(64, false), 384);
        assert_eq!(ribbon_vertices(64, true), 6 * (64 + 32));
    }
}

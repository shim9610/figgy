struct Style {
    color_premul: vec4<f32>,
    line_width_px: f32,
    point_radius_px: f32,
    cap_half_px: f32,
    cap_width_px: f32,
    shape_id: u32,
    dash_len: u32,
    // Per-series decorrelation salt (FNV-1a of series_id). Styled entries
    // (sketch/milkyway/constellation) XOR it into their hash seeds so two series never
    // share a star/wobble pattern; precise entries never read it.
    series_salt: u32,
    // Primitive-specific feature bits. Errorbar uses bit 0 for Y and bit 1
    // for X. Line entries read bits 2-3 as the step interpolation mode
    // (0 linear, 1 step-pre, 2 step-post, 3 step-mid) and the area entry
    // also reads bit 4 (fill to a series instead of a baseline); every
    // other primitive ignores this field.
    primitive_flags: u32,
    dash: array<vec4<f32>, 2>,
};

/// The `shape_id` of a highlight's style (#651, SHADER_COMMON.md §5.39):
/// a selection entry draws its instances at the rows of a row set,
/// `cap_half_px` holding (as bits) the set's `u32` lane base in the pool.
/// No marker shape takes it (`style.rs::SELECTION_ROWS_SHAPE`).
const SELECTION_ROWS_SHAPE: u32 = 0xfffffffeu;

/// The `primitive_flags` bit of a lit highlight's style (#1040): a
/// highlight entry that reads it draws the rows as the series' body draws
/// them, at full opacity over a dimmed series, instead of outlining them
/// (`style.rs::SELECTION_LIT`).
const SELECTION_LIT: u32 = 0x80000000u;

@group(1) @binding(0) var<uniform> style: Style;

// ── Map feature values, off (SHADER_COMMON.md §5.42, #1041) ─────────────────
//
// The plain map and map label modules splice this in place of
// `map_values.wgsl`: every feature takes its style's fixed colour and
// radius. A map without value mappings draws with these modules, so the
// value code (`ramp.wgsl`, `size_map.wgsl`, the pool reads) costs it no
// compile time. Same functions and constants as `map_values.wgsl`.

const MAP_KIND_FILL: u32 = 0u;
const MAP_KIND_LINE: u32 = 1u;
const MAP_KIND_POINT: u32 = 2u;

// The style's fixed colour: nothing maps a value.
fn map_mapped_color(kind: u32, style: u32, f: u32, fixed: vec4<f32>) -> vec4<f32> {
    return fixed;
}

// The style's fixed radius: nothing maps a size.
fn map_point_radius(style: u32, f: u32, fixed: f32) -> f32 {
    return fixed;
}

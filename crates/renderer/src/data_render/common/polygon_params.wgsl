// ── Polygon params, colour and selection (#650, SHADER_COMMON.md §5.35) ────
//
// Group 2 of the polygon and fish modules (#674): the pool, the params,
// the colour map and its colours, the data selection uniform, and the
// colour and selection width every polygon or clone takes. Spliced by
// `polygon.wgsl` and `fish.wgsl`.
//
// CPU twin: `data_render/polygon.rs::PolygonParamsGpu` (`#[repr(C)]`, 80 B).
struct PolygonParams {
    /// The series colour, premultiplied: every polygon's under a single
    /// colouring, and the fallback of a category without an entry.
    series_premul: vec4<f32>,
    /// The outline colour, straight; a negative alpha strokes each polygon
    /// in its own colour.
    outline_color: vec4<f32>,
    /// x: f32-lane base of the ragged x values, y: of the y column, z: of
    /// the ragged offsets, w: polygons (the ragged column's groups).
    bases: vec4<u32>,
    /// x: lane base of the value or category column, y: the colouring
    /// (`POLYGON_COLOR_*`), z: vertices the ragged values and the y column
    /// both hold, w: rows the value or category column holds.
    color: vec4<u32>,
    /// x: fill opacity, y: outline half width in render pixels (0 for none),
    /// z: outline opacity, w: a fish series' layout (`FISH_LAYOUT_*`,
    /// #674), unused by the polygon entries.
    look: vec4<f32>,
};

const POLYGON_COLOR_SINGLE: u32 = 0u;
const POLYGON_COLOR_VALUE: u32 = 1u;
const POLYGON_COLOR_CATEGORY: u32 = 2u;
/// `DataSelection.indices.x` of a picked polygon (`DATA_SELECTION_KIND_POLYGON`).
const DATA_SELECTION_KIND_POLYGON: u32 = 6u;
/// `DataSelection.indices.x` of a highlighted row set's polygons or clones
/// (#651, SHADER_COMMON.md §5.39): `indices.y` is the set's `u32` lane base
/// in the pool; the rows are read in place.
const DATA_SELECTION_KIND_POLYGON_ROWS: u32 = 9u;
/// `DataPickCandidate.kind` of a picked polygon (`DATA_PICK_KIND_POLYGON`).
const DATA_PICK_KIND_POLYGON: u32 = 6u;

@group(2) @binding(0) var<storage, read> polygon_pool: array<f32>;
@group(2) @binding(1) var<uniform> polygon: PolygonParams;

/// The colouring's parameters and its colours: the colourbar's ramp stops
/// under a value colouring, the category colours (straight RGBA) under a
/// category colouring (`value_map.rs::PointValueMapParamsGpu`).
struct PolygonColorMap {
    z_min: vec2<f32>,
    z_max: vec2<f32>,
    size_domain_min: vec2<f32>,
    size_domain_max: vec2<f32>,
    size_px: vec2<f32>,
    flags: u32,
    stop_count: u32,
    nan_color_premul: vec4<f32>,
};

const POLYGON_VALUE_MAP_LOG_Z: u32 = 4u;

@group(2) @binding(2) var<uniform> polygon_color_map: PolygonColorMap;
@group(2) @binding(3) var<storage, read> polygon_color_stops: array<vec4<f32>>;

@group(1) @binding(4) var<uniform> data_selection: DataSelection;

fn polygon_pair(base: u32, i: u32) -> vec2<f32> {
    let lanes = bitcast<u32>(polygon_pool[column_header_word(base)]);
    let j = column_value_word(base, lanes, i);
    return column_value(lanes, polygon_pool[j], polygon_pool[j + 1u]);
}

/// Polygon `p`'s colour, premultiplied.
fn polygon_color(p: u32) -> vec4<f32> {
    let mode = polygon.color.y;
    if (mode == POLYGON_COLOR_SINGLE) {
        return polygon.series_premul;
    }
    // A polygon past the colour column's rows (a later, shorter upload)
    // takes what a value that cannot be placed takes.
    if (p >= polygon.color.w) {
        if (mode == POLYGON_COLOR_VALUE) {
            return polygon_color_map.nan_color_premul;
        }
        return polygon.series_premul;
    }
    let value = polygon_pair(polygon.color.x, p);
    if (mode == POLYGON_COLOR_VALUE) {
        let t = ramp_t(
            value,
            polygon_color_map.z_min,
            polygon_color_map.z_max,
            (polygon_color_map.flags & POLYGON_VALUE_MAP_LOG_Z) != 0u,
        );
        let n = polygon_color_map.stop_count;
        if (t < 0.0 || n == 0u) {
            return polygon_color_map.nan_color_premul;
        }
        var c = polygon_color_stops[0];
        if (n >= 2u) {
            let segment = ramp_segment(t, n);
            let index = u32(segment.x);
            c = ramp_blend(polygon_color_stops[index], polygon_color_stops[index + 1u], segment.y);
        }
        return vec4<f32>(c.rgb * c.a, c.a);
    }
    // A category: the index rounded; none, NaN or past the table takes the
    // series colour.
    let k = value.x + value.y;
    if (!sample_finite(k) || k < -0.5 || k >= f32(polygon_color_map.stop_count) - 0.5) {
        return polygon.series_premul;
    }
    let c = polygon_color_stops[u32(round(k))];
    return vec4<f32>(c.rgb * c.a, c.a);
}

const POLYGON_HIDDEN: vec4<f32> = vec4<f32>(2.0, 2.0, 0.0, 1.0);

/// The selection's stroke width over the outline's, in render pixels.
fn polygon_selection_half() -> f32 {
    let width = data_selection.metrics.x;
    if (!sample_finite(width) || width <= 0.0) {
        return 0.0;
    }
    return polygon.look.y + width * 0.5;
}

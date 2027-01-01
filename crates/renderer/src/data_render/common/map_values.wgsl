// ── Map feature values (SHADER_COMMON.md §5.44, #1041) ──────────────────────
//
// A map layer style may colour its fills, lines or points, or size its
// points, by one value per feature, read from the column pool by the
// feature id a vertex finds (`map_feature`). The values are the host's
// pool columns, read in place: nothing per feature is stored. The map
// draws and the label markers read these; only the value modules splice
// this (the plain ones take `map_values_off.wgsl`). Needs `map_tile.wgsl`,
// `column_lanes.wgsl`, `ramp.wgsl` and `size_map.wgsl`. CPU twin of the
// record: `map/frame.rs::ValueStyleGpu`.

struct MapValueStyle {
    // Lane bases of the fill, line and point colour columns and of the
    // size column (`column_lanes.wgsl`); 0 where the style reads none.
    bases: vec4<u32>,
    // The rows each column holds: a feature at or past them has no value.
    rows: vec4<u32>,
    // x, y, z: the fill, line and point colouring (`MAP_BY_*`); w: the
    // size map (`MAP_SIZE_*`).
    modes: vec4<u32>,
    // x, y, z: the word of `map_values` where the fill's, line's and
    // point's category colours start; w: unused.
    tables: vec4<u32>,
    // x, y, z: how many category colours each has.
    counts: vec4<u32>,
    // The size map's domain as hi/lo pairs: x, y its lower end, z, w its
    // upper end.
    size_domain: vec4<f32>,
    // x, y: the radii at the domain's ends, physical pixels.
    size_px: vec4<f32>,
}

const MAP_BY_SINGLE: u32 = 0u;
const MAP_BY_VALUE: u32 = 1u;
const MAP_BY_CATEGORY: u32 = 2u;
const MAP_SIZE_NONE: u32 = 0u;
const MAP_SIZE_AREA: u32 = 2u;
// `MapGlobals::ramp_info.y`.
const MAP_RAMP_LOG: u32 = 1u;
const MAP_TARGET_SRGB: u32 = 2u;
// Which colouring of `MapValueStyle` a draw reads.
const MAP_KIND_FILL: u32 = 0u;
const MAP_KIND_LINE: u32 = 1u;
const MAP_KIND_POINT: u32 = 2u;
const MAP_KIND_SIZE: u32 = 3u;

@group(0) @binding(4) var<storage, read> map_pool: array<u32>;
// One buffer, so the label draw's vertex stage stays within WebGPU's eight
// storage buffers: each style's `MapValueStyle` as seven words, then the
// colour bar's ramp stops (from `MapGlobals::ramp_info.z`), then each
// style's category colours; colours straight alpha, sRGB-encoded as the
// document gives them, as f32 bits.
@group(0) @binding(5) var<storage, read> map_values: array<vec4<u32>>;

const MAP_VALUE_STYLE_WORDS: u32 = 7u;

// Style `style`'s record.
fn map_value_style(style: u32) -> MapValueStyle {
    let b = style * MAP_VALUE_STYLE_WORDS;
    return MapValueStyle(
        map_values[b],
        map_values[b + 1u],
        map_values[b + 2u],
        map_values[b + 3u],
        map_values[b + 4u],
        bitcast<vec4<f32>>(map_values[b + 5u]),
        bitcast<vec4<f32>>(map_values[b + 6u]),
    );
}

// The colour at word `i` of `map_values`.
fn map_stop(i: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(map_values[i]);
}

// Value `f` of the column at lane base `base`, as the `(hi, lo)` pair
// every reader takes. The caller checks `f` against the column's rows: a
// feature past them has no value.
fn map_value(base: u32, f: u32) -> vec2<f32> {
    let lanes = map_pool[column_header_word(base)];
    let j = column_value_word(base, lanes, f);
    return column_value(lanes, bitcast<f32>(map_pool[j]), bitcast<f32>(map_pool[j + 1u]));
}

// A straight, sRGB-encoded colour premultiplied in the target's encoding,
// as the CPU encodes the fixed colours (`map::prepare::color`).
fn map_encode(c: vec4<f32>) -> vec4<f32> {
    var rgb = c.rgb;
    if (map_globals.ramp_info.y & MAP_TARGET_SRGB) != 0u {
        let low = rgb / 12.92;
        let high = pow((rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
        rgb = select(high, low, rgb <= vec3<f32>(0.04045));
    }
    return vec4<f32>(rgb * c.a, c.a);
}

// The colour of feature `f` under style `style` for colouring `kind`
// (`MAP_KIND_FILL`, `_LINE`, `_POINT`): the style's fixed colour `fixed`
// unless the style colours that kind by a column. By value: the colour
// bar's ramp at the feature's value, its `nan_color` without one. By
// category: the colour of the feature's index (rounded), `fixed` without
// an entry.
fn map_mapped_color(kind: u32, style: u32, f: u32, fixed: vec4<f32>) -> vec4<f32> {
    let v = map_value_style(style);
    let mode = v.modes[kind];
    if mode == MAP_BY_SINGLE {
        return fixed;
    }
    let present = f < v.rows[kind];
    let value = map_value(v.bases[kind], min(f, max(v.rows[kind], 1u) - 1u));
    if mode == MAP_BY_VALUE {
        let t = ramp_t(
            value,
            map_globals.ramp_range.xy,
            map_globals.ramp_range.zw,
            (map_globals.ramp_info.y & MAP_RAMP_LOG) != 0u,
        );
        let n = map_globals.ramp_info.x;
        if !present || t < 0.0 || n == 0u {
            return map_globals.nan_color;
        }
        let first = map_globals.ramp_info.z;
        var c = map_stop(first);
        if n >= 2u {
            let segment = ramp_segment(t, n);
            let index = first + u32(segment.x);
            c = ramp_blend(map_stop(index), map_stop(index + 1u), segment.y);
        }
        return map_encode(c);
    }
    let k = value.x + value.y;
    if !present || !ramp_finite(k) || k < -0.5 || k >= f32(v.counts[kind]) - 0.5 {
        return fixed;
    }
    return map_encode(map_stop(v.tables[kind] + u32(round(k))));
}

// The radius of feature `f`'s point under style `style`, physical
// pixels: the style's `fixed`, or the feature's value through the size
// map; negative (the point is not drawn) for a feature without a value.
fn map_point_radius(style: u32, f: u32, fixed: f32) -> f32 {
    let v = map_value_style(style);
    let mode = v.modes.w;
    if mode == MAP_SIZE_NONE {
        return fixed;
    }
    if f >= v.rows.w {
        return -1.0;
    }
    let value = map_value(v.bases.w, f);
    return size_map_radius(
        value,
        v.size_domain.xy,
        v.size_domain.zw,
        v.size_px.x,
        v.size_px.y,
        mode == MAP_SIZE_AREA,
    );
}

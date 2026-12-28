// Cartoon input (#562): the series' group 2 and what a residue reads. No
// vertex buffers: the column pool is bound whole as storage, as the
// molecule's is, and every position, frame, cross-section and colour is
// computed here on every draw from the host's columns; nothing per residue
// or vertex is stored anywhere else.
//
// The trace atoms are rows of the series' x, y and z columns, placed in box
// space through `project_3d.wgsl`. Two consecutive residues are joined by
// the trace when both are placed and, with a chain column, both name the
// same finite chain id (`cartoon_entry.wgsl`).
//
// CPU twin: `data_render/cartoon.rs::CartoonParamsGpu` (`#[repr(C)]`,
// 192 B).
struct CartoonParams {
    x_base: u32,
    y_base: u32,
    z_base: u32,
    structure_base: u32,
    chain_base: u32,
    residue_base: u32,
    value_base: u32,
    residue_count: u32,
    flags: u32,
    color_mode: u32,
    stop_count: u32,
    /// `CARTOON_HELIX_RIBBON` or `CARTOON_HELIX_CYLINDER`.
    helix: u32,
    /// Box-space units per data unit (on `bottom_x`).
    radius_to_box: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
    /// The colourbar's range as `(hi, lo)` pairs, log10 under
    /// `CARTOON_FLAG_LOG_Z`.
    z_min: vec2<f32>,
    z_max: vec2<f32>,
    /// `CartoonColor::Uniform`, premultiplied.
    uniform_color: vec4<f32>,
    /// The colourbar's colour for a value it cannot place, premultiplied.
    nan_color: vec4<f32>,
    /// The eye in box space; `w` is 1 for a perspective camera.
    eye_pos: vec4<f32>,
    /// (tube radius, ribbon half width, ribbon half thickness, arrowhead
    /// half width), data units.
    sizes: vec4<f32>,
    /// (helix cylinder radius, nucleic tube radius, emphasis brightness, 0);
    /// the radii in data units.
    sizes2: vec4<f32>,
    material: Material,
};

const CARTOON_FLAG_CHAIN: u32 = 1u;
const CARTOON_FLAG_RESIDUE: u32 = 2u;
const CARTOON_FLAG_VALUE: u32 = 4u;
const CARTOON_FLAG_LOG_Z: u32 = 8u;
/// The thin level of detail (`cartoon_entry.wgsl`).
const CARTOON_FLAG_THIN: u32 = 16u;

const CARTOON_COLOR_STRUCTURE: u32 = 0u;
const CARTOON_COLOR_CHAIN: u32 = 1u;
const CARTOON_COLOR_RESIDUE: u32 = 2u;
const CARTOON_COLOR_VALUE: u32 = 3u;
const CARTOON_COLOR_UNIFORM: u32 = 4u;

const CARTOON_HELIX_CYLINDER: u32 = 1u;

/// The secondary-structure codes (`model::cartoon::SecondaryStructure`).
const CARTOON_COIL: u32 = 0u;
const CARTOON_HELIX: u32 = 1u;
const CARTOON_STRAND: u32 = 2u;
const CARTOON_NUCLEIC: u32 = 3u;

@group(2) @binding(0) var<storage, read> cartoon_pool: array<f32>;
@group(2) @binding(1) var<storage, read> cartoon_stops: array<vec4<f32>>;
@group(2) @binding(2) var<uniform> cartoon: CartoonParams;

fn cartoon_flag(bit: u32) -> bool {
    return (cartoon.flags & bit) != 0u;
}

fn cartoon_pair(base: u32, i: u32) -> vec2<f32> {
    let lanes = bitcast<u32>(cartoon_pool[column_header_word(base)]);
    let j = column_value_word(base, lanes, i);
    return column_value(lanes, cartoon_pool[j], cartoon_pool[j + 1u]);
}

fn cartoon_pair_finite(v: vec2<f32>) -> bool {
    return sample_finite(v.x) & sample_finite(v.y) & sample_finite(v.x + v.y);
}

/// The secondary-structure code of residue `i`: one of the four codes, any
/// other value coil.
fn cartoon_code(i: u32) -> u32 {
    let v = cartoon_pair(cartoon.structure_base, i);
    let c = v.x + v.y;
    if !cartoon_pair_finite(v) | (c != round(c)) | (c < 0.0) | (c > 3.0) {
        return CARTOON_COIL;
    }
    return u32(c);
}

/// Residue `j` of the trace (`j` may be out of range): its box point, and
/// in `w` 1 when the draw places it.
fn cartoon_point(j: i32) -> vec4<f32> {
    if (j < 0) | (j >= i32(cartoon.residue_count)) {
        return vec4<f32>(0.0);
    }
    let i = u32(j);
    let tf = transform;
    let x = cartoon_pair(cartoon.x_base, i);
    let y = cartoon_pair(cartoon.y_base, i);
    let z = cartoon_pair(cartoon.z_base, i);
    // `view3d_point_valid`'s rules with the box point placed once (the
    // cartoon's box axes are linear, `CartoonAxisScale`).
    let t = view3d_point_t(x, y, z);
    let valid = sample_valid(tf, x, y) & sample_finite(z.x) & sample_finite(z.y) & sample_finite(z.x + z.y) & box_visible(t);
    return select(vec4<f32>(0.0), vec4<f32>(box_space_point(t), 1.0), valid);
}

fn cartoon_ramp(t: f32) -> vec4<f32> {
    let n = cartoon.stop_count;
    if n == 0u {
        return vec4<f32>(0.0);
    }
    if n == 1u {
        return cartoon_stops[0];
    }
    let segment = ramp_segment(t, n);
    let index = u32(segment.x);
    return ramp_blend(cartoon_stops[index], cartoon_stops[index + 1u], segment.y);
}

/// The premultiplied colour of residue `i` in the series' colour mode.
fn cartoon_color(i: u32) -> vec4<f32> {
    switch cartoon.color_mode {
        case CARTOON_COLOR_CHAIN: {
            return vec4<f32>(molecule_id_color(cartoon_pair(cartoon.chain_base, i)), 1.0);
        }
        case CARTOON_COLOR_RESIDUE: {
            return vec4<f32>(molecule_id_color(cartoon_pair(cartoon.residue_base, i)), 1.0);
        }
        case CARTOON_COLOR_VALUE: {
            let t = ramp_t(cartoon_pair(cartoon.value_base, i), cartoon.z_min, cartoon.z_max, cartoon_flag(CARTOON_FLAG_LOG_Z));
            if t < 0.0 {
                return cartoon.nan_color;
            }
            let c = cartoon_ramp(t);
            return vec4<f32>(c.rgb * c.a, c.a);
        }
        case CARTOON_COLOR_UNIFORM: {
            return cartoon.uniform_color;
        }
        default: {
            switch cartoon_code(i) {
                case CARTOON_HELIX: {
                    return vec4<f32>(0.902, 0.251, 0.322, 1.0);
                }
                case CARTOON_STRAND: {
                    return vec4<f32>(0.976, 0.800, 0.204, 1.0);
                }
                case CARTOON_NUCLEIC: {
                    return vec4<f32>(0.949, 0.553, 0.200, 1.0);
                }
                default: {
                    return vec4<f32>(0.851, 0.851, 0.851, 1.0);
                }
            }
        }
    }
}

/// The unit direction from box point `p` towards the eye.
fn cartoon_to_eye(p: vec3<f32>) -> vec3<f32> {
    if cartoon.eye_pos.w > 0.5 {
        let d = cartoon.eye_pos.xyz - p;
        let len = length(d);
        if len > 1e-6 {
            return d / len;
        }
    }
    return view3d.eye.xyz;
}

/// The lit colour of a surface point of normal `n` seen along `view`,
/// straight: the material's lighting of the base colour at the texture's
/// mean, as the molecule impostors light theirs (#560).
fn cartoon_shade(color: vec3<f32>, n: vec3<f32>, view: vec3<f32>, tangent: vec3<f32>) -> vec3<f32> {
    let m = cartoon.material;
    return material_light(m, color * material_texture_mean(m), n, view, view3d.light.xyz, tangent);
}

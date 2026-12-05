// Molecule input (#560): the series' group 2 and what an atom or a bond
// reads. No vertex buffers: the column pool is bound whole as storage, as
// the vector and field shaders bind it, and every colour and radius is
// computed here on every draw from the host's columns; nothing per atom or
// bond is stored anywhere else.
//
// The atom centres are rows of the series' x, y and z columns, placed in
// box space through `project_3d.wgsl`. A bond endpoint is an atom row
// read from a plain pool column as the integer `hi + lo` (exact over the
// whole `u32` range when the source writes the split); a non-finite,
// non-integral or out-of-range endpoint skips the bond.
//
// CPU twin: `data_render/molecule.rs::MoleculeParamsGpu` (`#[repr(C)]`,
// 224 B).
struct MoleculeParams {
    x_base: u32,
    y_base: u32,
    z_base: u32,
    element_base: u32,
    radius_base: u32,
    chain_base: u32,
    residue_base: u32,
    value_base: u32,
    from_base: u32,
    to_base: u32,
    order_base: u32,
    atom_count: u32,
    bond_count: u32,
    flags: u32,
    color_mode: u32,
    stop_count: u32,
    /// The fraction of an atom's radius a ball-and-stick sphere is drawn at.
    atom_scale: f32,
    /// The bond radius in data units.
    bond_radius: f32,
    /// Box-space units per data unit (on `bottom_x`).
    radius_to_box: f32,
    /// Bond slots per bond: 3 with an order column, else 1.
    bond_slots: u32,
    /// The colourbar's range as `(hi, lo)` pairs, log10 under
    /// `MOLECULE_FLAG_LOG_Z`.
    z_min: vec2<f32>,
    z_max: vec2<f32>,
    /// `MoleculeColor::Uniform`, premultiplied.
    uniform_color: vec4<f32>,
    /// The colourbar's colour for a value it cannot place, premultiplied.
    nan_color: vec4<f32>,
    /// The eye in box space; `w` is 1 for a perspective camera.
    eye_pos: vec4<f32>,
    /// The screen's right and up directions in box space.
    right: vec4<f32>,
    up: vec4<f32>,
    /// (representation, emphasis brightness, 0, 0).
    look: vec4<f32>,
    material: Material,
};

const MOLECULE_FLAG_RADIUS: u32 = 1u;
const MOLECULE_FLAG_CHAIN: u32 = 2u;
const MOLECULE_FLAG_RESIDUE: u32 = 4u;
const MOLECULE_FLAG_VALUE: u32 = 8u;
const MOLECULE_FLAG_ORDER: u32 = 16u;
const MOLECULE_FLAG_LOG_Z: u32 = 32u;

const MOLECULE_COLOR_ELEMENT: u32 = 0u;
const MOLECULE_COLOR_CHAIN: u32 = 1u;
const MOLECULE_COLOR_RESIDUE: u32 = 2u;
const MOLECULE_COLOR_VALUE: u32 = 3u;
const MOLECULE_COLOR_UNIFORM: u32 = 4u;

const MOLECULE_SPACEFILL: u32 = 1u;
const MOLECULE_LICORICE: u32 = 2u;

@group(2) @binding(0) var<storage, read> molecule_pool: array<f32>;
@group(2) @binding(1) var<storage, read> molecule_stops: array<vec4<f32>>;
@group(2) @binding(2) var<uniform> molecule: MoleculeParams;

fn molecule_flag(bit: u32) -> bool {
    return (molecule.flags & bit) != 0u;
}

fn molecule_pair(base: u32, i: u32) -> vec2<f32> {
    let j = base + i * 2u;
    return vec2<f32>(molecule_pool[j], molecule_pool[j + 1u]);
}

fn molecule_pair_finite(v: vec2<f32>) -> bool {
    return sample_finite(v.x) & sample_finite(v.y) & sample_finite(v.x + v.y);
}

/// The atom row an index pair names, or `0xffffffff` when it names none:
/// a non-finite or non-integral value, or one outside `0..atom_count`.
/// Both halves are integers when the value is (the high half is the
/// value rounded to f32, the low half the exact remainder).
fn molecule_index(v: vec2<f32>) -> u32 {
    let none = 0xffffffffu;
    // Non-short-circuit `|` on pure operands (#363).
    if !molecule_pair_finite(v) | (v.x < 0.0) | (v.x >= 4294967296.0) | (floor(v.x) != v.x) | (floor(v.y) != v.y) {
        return none;
    }
    let index = u32(v.x) + bitcast<u32>(i32(v.y));
    return select(none, index, index < molecule.atom_count);
}

/// Box point and validity of atom `i`.
struct MoleculeAtom {
    centre: vec3<f32>,
    valid: bool,
};

fn molecule_atom(i: u32) -> MoleculeAtom {
    let tf = transform;
    let x = molecule_pair(molecule.x_base, i);
    let y = molecule_pair(molecule.y_base, i);
    let z = molecule_pair(molecule.z_base, i);
    let valid = (i < molecule.atom_count) & view3d_point_valid(tf, x, y, z);
    return MoleculeAtom(box_space_point(view3d_point_t(x, y, z)), valid);
}

/// The atomic number of atom `i`, 0 when it is not a positive integer.
fn molecule_element(i: u32) -> u32 {
    let v = molecule_pair(molecule.element_base, i);
    let z = v.x + v.y;
    if !molecule_pair_finite(v) | (z < 1.0) | (z > 255.0) {
        return 0u;
    }
    return u32(round(z));
}

/// A colour per integer id, spread around the hue circle by the golden
/// angle so neighbouring ids differ.
fn molecule_id_color(v: vec2<f32>) -> vec3<f32> {
    if !molecule_pair_finite(v) {
        return vec3<f32>(0.6);
    }
    let h = fract(round(v.x + v.y) * 0.6180339887 + 0.07);
    let k = clamp(abs(fract(vec3<f32>(h) + vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
    return 0.9 * mix(vec3<f32>(1.0), k, 0.6);
}

fn molecule_ramp(t: f32) -> vec4<f32> {
    let n = molecule.stop_count;
    if n == 0u {
        return vec4<f32>(0.0);
    }
    if n == 1u {
        return molecule_stops[0];
    }
    let segment = ramp_segment(t, n);
    let index = u32(segment.x);
    return ramp_blend(molecule_stops[index], molecule_stops[index + 1u], segment.y);
}

/// The premultiplied colour of atom `i` in the series' colour mode, from
/// its element's look `element` (rgb) when the mode is `Element`.
fn molecule_atom_color(i: u32, element: vec4<f32>) -> vec4<f32> {
    switch molecule.color_mode {
        case MOLECULE_COLOR_CHAIN: {
            return vec4<f32>(molecule_id_color(molecule_pair(molecule.chain_base, i)), 1.0);
        }
        case MOLECULE_COLOR_RESIDUE: {
            return vec4<f32>(molecule_id_color(molecule_pair(molecule.residue_base, i)), 1.0);
        }
        case MOLECULE_COLOR_VALUE: {
            let t = ramp_t(molecule_pair(molecule.value_base, i), molecule.z_min, molecule.z_max, molecule_flag(MOLECULE_FLAG_LOG_Z));
            if t < 0.0 {
                return molecule.nan_color;
            }
            let c = molecule_ramp(t);
            return vec4<f32>(c.rgb * c.a, c.a);
        }
        case MOLECULE_COLOR_UNIFORM: {
            return molecule.uniform_color;
        }
        default: {
            return vec4<f32>(element.rgb, 1.0);
        }
    }
}

/// The drawn radius of atom `i` in box units, from its element's look
/// `element` (its van der Waals radius in `a`): the radius column's value
/// when given and positive, else the element's, scaled by the
/// representation.
fn molecule_atom_radius(i: u32, element: vec4<f32>) -> f32 {
    let bond = molecule.bond_radius * molecule.radius_to_box;
    let representation = u32(molecule.look.x);
    if representation == MOLECULE_LICORICE {
        return bond;
    }
    var r = element.a;
    if molecule_flag(MOLECULE_FLAG_RADIUS) {
        let v = molecule_pair(molecule.radius_base, i);
        let given = v.x + v.y;
        if molecule_pair_finite(v) & (given > 0.0) {
            r = given;
        }
    }
    let scale = select(molecule.atom_scale, 1.0, representation == MOLECULE_SPACEFILL);
    return r * scale * molecule.radius_to_box;
}

/// Atom `i`'s colour and drawn radius, its element looked up once: each
/// entry has one call site of the element table and of the colour modes
/// (a compiler that inlines every call compiles each call site again,
/// #363).
struct MoleculeLook {
    color: vec4<f32>,
    radius: f32,
};

fn molecule_atom_look(i: u32) -> MoleculeLook {
    let element = molecule_element_look(molecule_element(i));
    return MoleculeLook(molecule_atom_color(i, element), molecule_atom_radius(i, element));
}

/// Clip position of box point `p` on the composite (`live` false) or the
/// live highlight target.
fn molecule_clip(p: vec3<f32>, live: bool) -> vec4<f32> {
    let t = p / (2.0 * view3d.half_extents.xyz) + vec3<f32>(0.5);
    if live {
        return project_box_live(t);
    }
    return project_box(t);
}

/// The depth a fragment at box point `p` writes on the composite.
fn molecule_depth(p: vec3<f32>) -> f32 {
    let clip = molecule_clip(p, false);
    return clamp(clip.z / clip.w, 0.0, 1.0);
}

/// The unit direction from box point `p` towards the eye.
fn molecule_to_eye(p: vec3<f32>) -> vec3<f32> {
    if molecule.eye_pos.w > 0.5 {
        let d = molecule.eye_pos.xyz - p;
        let len = length(d);
        if len > 1e-6 {
            return d / len;
        }
    }
    return view3d.eye.xyz;
}

/// The eye ray through box point `p` on an impostor's quad: its origin
/// and its unit direction away from the eye.
struct MoleculeRay {
    origin: vec3<f32>,
    dir: vec3<f32>,
};

fn molecule_ray(p: vec3<f32>) -> MoleculeRay {
    if molecule.eye_pos.w > 0.5 {
        return MoleculeRay(molecule.eye_pos.xyz, -molecule_to_eye(p));
    }
    return MoleculeRay(p, -view3d.eye.xyz);
}

/// Box units per output pixel (the antialiasing width).
fn molecule_pixel() -> f32 {
    return 1.0 / max(view3d.flags.z, 1.0);
}

/// The lit colour of a surface point of normal `n` seen along `-view`,
/// straight (not premultiplied): the material's lighting
/// (`material_light`, the light, diffuse and specular rules of every
/// material) of the base colour at the texture's mean, without the texture
/// itself. An atom or a bond is a few pixels to a few dozen across, where
/// the texture is a small variation of the base colour; leaving it out
/// keeps the texture noise out of the impostors' pipeline (#560). `tangent` is the brush direction of the metals.
fn molecule_shade(color: vec3<f32>, n: vec3<f32>, view: vec3<f32>, tangent: vec3<f32>) -> vec3<f32> {
    let m = molecule.material;
    return material_light(m, color * material_texture_mean(m), n, view, view3d.light.xyz, tangent);
}

/// A colour brightened by the emphasis of the picked highlight.
fn molecule_emphasis(c: vec3<f32>) -> vec3<f32> {
    return min(c + vec3<f32>(molecule.look.y), vec3<f32>(1.0));
}

/// The outline colour of a highlight over a colour: dark over a light
/// one, light over a dark one.
fn molecule_outline(c: vec3<f32>) -> vec3<f32> {
    let luminance = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return select(vec3<f32>(1.0), vec3<f32>(0.0), luminance > 0.5);
}

/// A vertex that draws nothing: outside every clip volume.
fn molecule_culled() -> vec4<f32> {
    return vec4<f32>(0.0, 0.0, 2.0, 1.0);
}

/// The quad corner (one of the four `(±1, ±1)`) of vertex `vertex` of a
/// six-vertex quad.
fn molecule_corner(vertex: u32) -> vec2<f32> {
    let k = vertex % 6u;
    let x = select(-1.0, 1.0, (k == 1u) | (k == 2u) | (k == 4u));
    let y = select(-1.0, 1.0, (k == 2u) | (k == 4u) | (k == 5u));
    return vec2<f32>(x, y);
}

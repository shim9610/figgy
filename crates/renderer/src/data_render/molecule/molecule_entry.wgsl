// The atoms and bonds of a molecule (#560) in one draw of quads, six
// vertices each: quad `q` below `atom_count` is atom `q`, a sphere
// impostor; the quads after it are the bond slots, cylinder impostors
// (`(q - atom_count) / bond_slots` is the bond, the remainder its order
// slot). A bond's two halves take the colours of the atoms at their ends.
// The draw is not instanced: a software rasterizer pays a fixed cost per
// instance, so quad `q` is vertex `6 q` on (`vertex / 6`), and a draw
// longer than `MOLECULE_DRAW_QUADS` quads is split into draws whose
// instance index is the chunk the quads lie in.
//
// The vertex stage places each quad facing the eye in front of its sphere
// or cylinder; the fragment stage casts the eye ray through the pixel,
// intersects the sphere or the cylinder, shades the hit with the shared
// material's lighting (`material_light`) and writes the hit's depth, so
// atoms, bonds and the other 3D series cut through each other exactly. The
// ray's distance to the surface antialiases the silhouette.
//
// Each entry has one call site of the element table, the colour modes, the
// atom placement, the material and the depth (#363): a vertex reads its
// one or two atoms in a loop, and the branches only choose the geometry.
// A cylinder is open: the atom spheres (as large as the bond in licorice,
// larger in ball-and-stick) cap it, and a bond's quad spans only the length
// between the spheres, so the hidden length inside them is not shaded.
//
// With an order column every bond has three slots and slot `k` draws when
// `k < order`; a double or triple bond is two or three thinner cylinders
// side by side across the view. `vs_molecule` / `fs_molecule` draw into the
// panel composite with the depth test; `vs_molecule_live` /
// `fs_molecule_live` draw the picked atom's instance or the picked bond's
// slots into the live highlight slot without depth, brightened and ringed.

struct MoleculeVertex {
    @builtin(position) position: vec4<f32>,
    /// The box point on the quad this fragment covers.
    @location(0) p: vec3<f32>,
    /// The sphere's centre, or the bond's end at its first atom.
    @location(1) @interpolate(flat) a: vec3<f32>,
    /// The bond's end at its second atom (the centre again for an atom).
    @location(2) @interpolate(flat) b: vec3<f32>,
    @location(3) @interpolate(flat) radius: f32,
    /// The atom's colour, or that of the bond's half at `a`.
    @location(4) @interpolate(flat) color: vec4<f32>,
    /// The colour of the bond's half at `b` (the atom's colour again).
    @location(5) @interpolate(flat) color_b: vec4<f32>,
    /// `MOLECULE_KIND_ATOM` or `MOLECULE_KIND_BOND`.
    @location(6) @interpolate(flat) kind: u32,
};

const MOLECULE_KIND_ATOM: u32 = 0u;
const MOLECULE_KIND_BOND: u32 = 1u;

/// Margin of the highlight's outline, in pixels.
const MOLECULE_OUTLINE_PX: f32 = 2.0;

/// Quads per draw: quad `q` is drawn by draw `q / MOLECULE_DRAW_QUADS`
/// (its instance index) at vertex `6 (q % MOLECULE_DRAW_QUADS)`, so a
/// vertex index stays below 2^32. Twin: `data_render/molecule.rs`.
const MOLECULE_DRAW_QUADS: u32 = 268435456u;

/// The quad's margin beyond the silhouette, in pixels: a pixel whose
/// centre lies up to half a pixel outside still takes coverage.
const MOLECULE_MARGIN_PX: f32 = 1.0;

/// The order of bond `bond`: its order column's value in `1..=3`, else 1.
fn bond_order(bond: u32) -> u32 {
    if !molecule_flag(MOLECULE_FLAG_ORDER) {
        return 1u;
    }
    let v = molecule_pair(molecule.order_base, bond);
    let order = v.x + v.y;
    if !molecule_pair_finite(v) | (order < 1.0) | (order > 3.0) {
        return 1u;
    }
    return u32(round(order));
}

fn molecule_vertex(index: u32, chunk: u32, live: bool) -> MoleculeVertex {
    return molecule_quad_vertex(chunk * MOLECULE_DRAW_QUADS + index / 6u, index % 6u, live);
}

/// Vertex `vertex` of quad `instance`: an atom's, or a bond slot's.
fn molecule_quad_vertex(instance: u32, vertex: u32, live: bool) -> MoleculeVertex {
    var out: MoleculeVertex;
    out.position = molecule_culled();
    let is_atom = instance < molecule.atom_count;
    // The atom rows of the ends: the atom itself, or the bond's two.
    var first = instance;
    var second = instance;
    var order = 1u;
    var slot = 0u;
    if !is_atom {
        let slots = max(molecule.bond_slots, 1u);
        let bond = (instance - molecule.atom_count) / slots;
        slot = (instance - molecule.atom_count) % slots;
        if bond >= molecule.bond_count {
            return out;
        }
        order = bond_order(bond);
        first = molecule_index(molecule_pair(molecule.from_base, bond));
        second = molecule_index(molecule_pair(molecule.to_base, bond));
    }
    if (slot >= order) | (first == 0xffffffffu) | (second == 0xffffffffu) {
        return out;
    }
    // Each end's centre, colour and drawn radius, one call site each.
    var centre_a = vec3<f32>(0.0);
    var centre_b = vec3<f32>(0.0);
    var look_a = MoleculeLook(vec4<f32>(0.0), 0.0);
    var look_b = MoleculeLook(vec4<f32>(0.0), 0.0);
    var valid = true;
    let ends = select(2u, 1u, is_atom);
    for (var end = 0u; end < ends; end++) {
        let row = select(first, second, end == 1u);
        let atom = molecule_atom(row);
        let look = molecule_atom_look(row);
        valid = valid & atom.valid;
        if end == 0u {
            centre_a = atom.centre;
            look_a = look;
        } else {
            centre_b = atom.centre;
            look_b = look;
        }
    }
    if !valid {
        return out;
    }
    let margin = molecule_pixel() * select(MOLECULE_MARGIN_PX, MOLECULE_MARGIN_PX + MOLECULE_OUTLINE_PX, live);
    let corner = molecule_corner(vertex);
    out.color = look_a.color;
    if is_atom {
        let r = look_a.radius;
        if !(r > 0.0) {
            return out;
        }
        let toward = molecule_to_eye(centre_a);
        // A quad facing the eye at the sphere's front, one radius out,
        // covers the sphere's silhouette for an orthographic and a
        // perspective eye.
        let right = normalize(cross(molecule.up.xyz, toward) + vec3<f32>(1e-7, 0.0, 0.0));
        let up = cross(toward, right);
        let p = centre_a + toward * r + (right * corner.x + up * corner.y) * (r + margin);
        out.position = molecule_clip(p, live);
        out.p = p;
        out.a = centre_a;
        out.b = centre_a;
        out.radius = r;
        out.color_b = look_a.color;
        out.kind = MOLECULE_KIND_ATOM;
        return out;
    }
    let full = molecule.bond_radius * molecule.radius_to_box;
    let r = full * select(1.0, select(0.4, 0.5, order == 2u), order > 1u);
    let mid = 0.5 * (centre_a + centre_b);
    let toward = molecule_to_eye(mid);
    let axis = centre_b - centre_a;
    // Across the bond on screen: perpendicular to the bond and the view.
    var side = cross(axis, toward);
    if dot(side, side) < 1e-12 {
        side = cross(molecule.up.xyz, toward);
    }
    side = normalize(side + vec3<f32>(1e-7, 0.0, 0.0));
    let along = cross(toward, side);
    let shift = (f32(slot) - 0.5 * f32(order - 1u)) * 2.6 * r;
    let a = centre_a + side * shift;
    let b = centre_b + side * shift;
    // The quad spans the bond between where it leaves its two atoms'
    // spheres: the length hidden inside them is not covered.
    let length_ab = max(length(b - a), 1e-9);
    let dir = (b - a) / length_ab;
    let reach = abs(shift) + r;
    let hidden_a = sqrt(max(look_a.radius * look_a.radius - reach * reach, 0.0));
    let hidden_b = sqrt(max(look_b.radius * look_b.radius - reach * reach, 0.0));
    let start = a + dir * min(hidden_a, 0.5 * length_ab);
    let stop = b - dir * min(hidden_b, 0.5 * length_ab);
    let half_len = 0.5 * abs(dot(stop - start, along)) + r + margin;
    let p = 0.5 * (start + stop) + toward * r + along * (corner.x * half_len) + side * (corner.y * (r + margin));
    out.position = molecule_clip(p, live);
    out.p = p;
    out.a = a;
    out.b = b;
    out.radius = r;
    out.color_b = look_b.color;
    out.kind = MOLECULE_KIND_BOND;
    return out;
}

/// Where the eye ray through a fragment meets its sphere or cylinder: the
/// hit (or, past the silhouette, the ray's nearest point), the normal
/// there, the metals' brush direction, the fragment's coverage of the
/// silhouette, whether the hit lies on the sphere or between the bond's
/// ends, and the colour there (a bond's half takes the colour of the atom
/// at its end).
struct MoleculeHit {
    p: vec3<f32>,
    n: vec3<f32>,
    view: vec3<f32>,
    tangent: vec3<f32>,
    coverage: f32,
    /// How far past the silhouette the ray passes, in pixels.
    outside_px: f32,
    on_part: bool,
    color: vec4<f32>,
};

fn molecule_hit(in: MoleculeVertex) -> MoleculeHit {
    let ray = molecule_ray(in.p);
    // A sphere is a cylinder of no length: the axis terms vanish and the
    // same quadratic gives the sphere's hit.
    let ab = in.b - in.a;
    let len = length(ab);
    let is_atom = in.kind == MOLECULE_KIND_ATOM;
    let axis = select(ab / max(len, 1e-9), vec3<f32>(0.0), is_atom);
    let oc = ray.origin - in.a;
    let d_perp = ray.dir - axis * dot(ray.dir, axis);
    let o_perp = oc - axis * dot(oc, axis);
    let qa = max(dot(d_perp, d_perp), 1e-12);
    let qb = dot(d_perp, o_perp);
    let qc = dot(o_perp, o_perp) - in.radius * in.radius;
    let disc = qb * qb - qa * qc;
    let s_near = -qb / qa;
    let distance = length(o_perp + d_perp * s_near);
    let outside_px = (distance - in.radius) / molecule_pixel();
    let coverage = clamp(0.5 - outside_px, 0.0, 1.0);
    var s = s_near;
    if disc > 0.0 {
        s = (-qb - sqrt(disc)) / qa;
    }
    let p = ray.origin + ray.dir * s;
    let along = dot(p - in.a, axis) / max(len, 1e-9);
    let radial = (p - in.a) - axis * dot(p - in.a, axis);
    let n = normalize(radial + vec3<f32>(0.0, 0.0, 1e-9));
    // A bond excludes its ends (the atoms cap them).
    let on_part = is_atom | ((along >= 0.0) & (along <= 1.0));
    let color = select(in.color_b, in.color, along < 0.5);
    let atom_tangent = normalize(cross(vec3<f32>(0.0, 0.0, 1.0), n) + vec3<f32>(1e-6, 0.0, 0.0));
    let tangent = select(axis, atom_tangent, is_atom);
    return MoleculeHit(p, n, -ray.dir, tangent, coverage, outside_px, on_part, color);
}

fn molecule_hit_shade(hit: MoleculeHit) -> vec3<f32> {
    let straight = hit.color.rgb / max(hit.color.a, 1e-6);
    return molecule_shade(straight, hit.n, hit.view, hit.tangent);
}

@vertex
fn vs_molecule(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> MoleculeVertex {
    return molecule_vertex(vertex, i, false);
}

struct MoleculeFragment {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_molecule(in: MoleculeVertex) -> MoleculeFragment {
    let hit = molecule_hit(in);
    if (hit.coverage <= 0.0) | !hit.on_part {
        discard;
    }
    let a = hit.color.a * hit.coverage;
    let depth = molecule_depth(hit.p);
    return MoleculeFragment(faded(depth_cue(vec4<f32>(molecule_hit_shade(hit) * a, a), depth)), depth);
}

/// The live highlight's quads: the picked atom's or bond's, or for a
/// highlight's style (`SELECTION_ROWS_SHAPE`, #651) the atom of row
/// `rows[q]` for quad `q`, the row set read in place at the lane base the
/// style's `cap_half_px` holds. The molecule reads no other style lane.
@vertex
fn vs_molecule_live(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> MoleculeVertex {
    // One call of the quad's vertex for both, so the compiler inlines the
    // atom and bond geometry once.
    var instance = i * MOLECULE_DRAW_QUADS + vertex / 6u;
    var culled = false;
    if (style.shape_id == SELECTION_ROWS_SHAPE) {
        let atom = bitcast<u32>(molecule_pool[bitcast<u32>(style.cap_half_px) + instance]);
        culled = atom >= molecule.atom_count;
        instance = select(atom, 0u, culled);
    }
    var out = molecule_quad_vertex(instance, vertex % 6u, true);
    if (culled) {
        out.position = molecule_culled();
    }
    return out;
}

@fragment
fn fs_molecule_live(in: MoleculeVertex) -> @location(0) vec4<f32> {
    let hit = molecule_hit(in);
    // The body brightened, ringed by an outline of the opposite lightness.
    let ring = clamp(MOLECULE_OUTLINE_PX + 0.5 - hit.outside_px, 0.0, 1.0);
    if (ring <= 0.0) | !hit.on_part {
        discard;
    }
    let shaded = molecule_hit_shade(hit);
    let body = hit.coverage;
    let color = mix(molecule_outline(shaded), molecule_emphasis(shaded), body);
    let a = max(body * hit.color.a, ring);
    return vec4<f32>(color * a, a);
}

// The bonds of a molecule (#560): one cylinder impostor per bond and
// order slot, drawn as two halves (twelve vertices), each coloured by the
// atom at its end. The vertex stage reads the bond's two atom rows and
// places a quad over the projected half in front of the cylinder; the
// fragment stage intersects the eye ray with the cylinder between the two
// atom centres, keeps the hits on its half, shades them with the shared
// material and writes their depth. A vertex computes one atom's colour, so
// the colour modes have one call site per entry (#363). The cylinder is open: the atom spheres (as large as
// the bond in licorice, larger in ball-and-stick) cap it.
//
// With an order column every bond has three slots and slot `k` draws when
// `k < order`; a double or triple bond is two or three thinner cylinders
// side by side across the view. `vs_bond` / `fs_bond` draw into the panel
// composite with the depth test; `vs_bond_live` / `fs_bond_live` draw the
// picked bond's slots into the live highlight slot without depth.

struct BondVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) p: vec3<f32>,
    @location(1) @interpolate(flat) a: vec3<f32>,
    @location(2) @interpolate(flat) b: vec3<f32>,
    @location(3) @interpolate(flat) radius: f32,
    @location(4) @interpolate(flat) color: vec4<f32>,
    /// 0 for the half at `a`, 1 for the half at `b`.
    @location(5) @interpolate(flat) half: u32,
};

/// Vertices per bond slot: two quads, one per half.
const MOLECULE_BOND_VERTICES: u32 = 12u;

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

fn bond_vertex(vertex: u32, instance: u32, live: bool) -> BondVertex {
    var out: BondVertex;
    let slots = max(molecule.bond_slots, 1u);
    let bond = instance / slots;
    // `vertex` is one of the two halves' twelve.
    let slot = instance % slots;
    let order = bond_order(bond);
    out.position = molecule_culled();
    if (bond >= molecule.bond_count) | (slot >= order) {
        return out;
    }
    let index_a = molecule_index(molecule_pair(molecule.from_base, bond));
    let index_b = molecule_index(molecule_pair(molecule.to_base, bond));
    if (index_a == 0xffffffffu) | (index_b == 0xffffffffu) {
        return out;
    }
    let atom_a = molecule_atom(index_a);
    let atom_b = molecule_atom(index_b);
    if !(atom_a.valid & atom_b.valid) {
        return out;
    }
    let centre_a = atom_a.centre;
    let centre_b = atom_b.centre;
    let half = vertex / 6u;
    let end_atom = select(index_a, index_b, half == 1u);
    let color = molecule_atom_color(end_atom, molecule_element_look(molecule_element(end_atom)));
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
    let margin = molecule_pixel() * select(1.5, 3.5, live);
    // This half's quad: from its end to the bond's middle.
    let half_start = select(a, 0.5 * (a + b), half == 1u);
    let half_stop = select(0.5 * (a + b), b, half == 1u);
    let half_len = 0.5 * abs(dot(half_stop - half_start, along)) + r + margin;
    let corner = molecule_corner(vertex);
    let p = 0.5 * (half_start + half_stop) + toward * r + along * (corner.x * half_len) + side * (corner.y * (r + margin));
    out.position = molecule_clip(p, live);
    out.p = p;
    out.a = a;
    out.b = b;
    out.radius = r;
    out.color = color;
    out.half = half;
    return out;
}

/// Where the eye ray meets the cylinder: the hit, the normal, the place
/// along the bond (0 at `a`, 1 at `b`) and the silhouette coverage.
struct BondHit {
    p: vec3<f32>,
    n: vec3<f32>,
    view: vec3<f32>,
    along: f32,
    axis: vec3<f32>,
    coverage: f32,
    outside_px: f32,
};

fn bond_hit(in: BondVertex) -> BondHit {
    let ray = molecule_ray(in.p);
    let ab = in.b - in.a;
    let len = max(length(ab), 1e-9);
    let axis = ab / len;
    let oc = ray.origin - in.a;
    let d_perp = ray.dir - axis * dot(ray.dir, axis);
    let o_perp = oc - axis * dot(oc, axis);
    let qa = max(dot(d_perp, d_perp), 1e-12);
    let qb = dot(d_perp, o_perp);
    let qc = dot(o_perp, o_perp) - in.radius * in.radius;
    let disc = qb * qb - qa * qc;
    let s_near = -qb / qa;
    let distance = length(o_perp + d_perp * s_near);
    let px = molecule_pixel();
    let outside_px = (distance - in.radius) / px;
    let coverage = clamp(0.5 - outside_px, 0.0, 1.0);
    var s = s_near;
    if disc > 0.0 {
        s = (-qb - sqrt(disc)) / qa;
    }
    let p = ray.origin + ray.dir * s;
    let along = dot(p - in.a, axis) / len;
    let radial = (p - in.a) - axis * dot(p - in.a, axis);
    let n = normalize(radial + vec3<f32>(0.0, 0.0, 1e-9));
    return BondHit(p, n, -ray.dir, along, axis, coverage, outside_px);
}

/// Whether a hit lies on the fragment's half of the bond, the ends
/// excluded (the atoms cap them).
fn bond_on_half(in: BondVertex, hit: BondHit) -> bool {
    let first = (hit.along >= 0.0) & (hit.along < 0.5);
    let second = (hit.along >= 0.5) & (hit.along <= 1.0);
    return select(first, second, in.half == 1u);
}

fn bond_shade(in: BondVertex, hit: BondHit, color: vec4<f32>) -> vec3<f32> {
    let straight = color.rgb / max(color.a, 1e-6);
    return molecule_shade(straight, hit.p * 3.0 / max(in.radius, 1e-6) * 0.1, hit.n, hit.view, hit.axis, in.radius / molecule_pixel());
}

@vertex
fn vs_bond(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> BondVertex {
    return bond_vertex(vertex, i, false);
}

struct BondFragment {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_bond(in: BondVertex) -> BondFragment {
    let hit = bond_hit(in);
    if (hit.coverage <= 0.0) | !bond_on_half(in, hit) {
        discard;
    }
    let color = in.color;
    let a = color.a * hit.coverage;
    return BondFragment(vec4<f32>(bond_shade(in, hit, color) * a, a), molecule_depth(hit.p));
}

@vertex
fn vs_bond_live(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> BondVertex {
    return bond_vertex(vertex, i, true);
}

@fragment
fn fs_bond_live(in: BondVertex) -> @location(0) vec4<f32> {
    let hit = bond_hit(in);
    let ring = clamp(2.5 - hit.outside_px, 0.0, 1.0);
    if (ring <= 0.0) | !bond_on_half(in, hit) {
        discard;
    }
    let color = in.color;
    let shaded = bond_shade(in, hit, color);
    let body = hit.coverage;
    let lit = mix(molecule_outline(shaded), molecule_emphasis(shaded), body);
    let a = max(body * color.a, ring);
    return vec4<f32>(lit * a, a);
}

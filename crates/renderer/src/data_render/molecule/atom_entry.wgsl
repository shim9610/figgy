// The atoms of a molecule (#560): one sphere impostor per atom. The vertex
// stage places a quad facing the eye in front of the sphere; the fragment
// stage casts the eye ray through the pixel, intersects the sphere, shades
// the hit with the shared material and writes the hit's depth, so spheres
// cut through each other, the bonds and the other 3D series exactly. The
// ray's distance to the centre antialiases the silhouette.
//
// `vs_atom` / `fs_atom` draw every atom into the panel composite with the
// depth test; `vs_atom_live` / `fs_atom_live` draw one atom, the picked one
// (its instance), into the frame's live highlight slot without depth.

struct AtomVertex {
    @builtin(position) position: vec4<f32>,
    /// The box point on the quad this fragment covers.
    @location(0) p: vec3<f32>,
    @location(1) @interpolate(flat) centre: vec3<f32>,
    @location(2) @interpolate(flat) radius: f32,
    @location(3) @interpolate(flat) color: vec4<f32>,
};

/// Margin of the highlight's outline, in pixels.
const MOLECULE_OUTLINE_PX: f32 = 2.0;

fn atom_vertex(vertex: u32, i: u32, live: bool) -> AtomVertex {
    var out: AtomVertex;
    let atom = molecule_atom(i);
    let look = molecule_atom_look(i);
    let r = look.radius;
    if !atom.valid | !(r > 0.0) {
        out.position = molecule_culled();
        return out;
    }
    let toward = molecule_to_eye(atom.centre);
    // A quad facing the eye at the sphere's front, one radius out, covers
    // the sphere's silhouette for an orthographic and a perspective eye.
    let right = normalize(cross(molecule.up.xyz, toward) + vec3<f32>(1e-7, 0.0, 0.0));
    let up = cross(toward, right);
    let margin = molecule_pixel() * select(1.5, 1.5 + MOLECULE_OUTLINE_PX, live);
    let corner = molecule_corner(vertex);
    let p = atom.centre + toward * r + (right * corner.x + up * corner.y) * (r + margin);
    out.position = molecule_clip(p, live);
    out.p = p;
    out.centre = atom.centre;
    out.radius = r;
    out.color = look.color;
    return out;
}

/// Where the eye ray through a fragment meets its sphere: the hit (or,
/// past the silhouette, the ray's nearest point to the centre), the
/// normal there and the fragment's coverage of the silhouette.
struct AtomHit {
    p: vec3<f32>,
    n: vec3<f32>,
    view: vec3<f32>,
    coverage: f32,
    /// How far past the silhouette the ray passes, in pixels.
    outside_px: f32,
};

fn atom_hit(in: AtomVertex) -> AtomHit {
    let ray = molecule_ray(in.p);
    let oc = ray.origin - in.centre;
    let b = dot(oc, ray.dir);
    let c = dot(oc, oc) - in.radius * in.radius;
    let disc = b * b - c;
    let nearest = ray.origin + ray.dir * (-b);
    let distance = length(nearest - in.centre);
    let px = molecule_pixel();
    let outside_px = (distance - in.radius) / px;
    let coverage = clamp(0.5 - outside_px, 0.0, 1.0);
    var p = nearest;
    if disc > 0.0 {
        p = ray.origin + ray.dir * (-b - sqrt(disc));
    }
    let n = normalize(p - in.centre + vec3<f32>(0.0, 0.0, 1e-9));
    return AtomHit(p, n, -ray.dir, coverage, outside_px);
}

fn atom_shade(in: AtomVertex, hit: AtomHit) -> vec3<f32> {
    let straight = in.color.rgb / max(in.color.a, 1e-6);
    let tangent = normalize(cross(vec3<f32>(0.0, 0.0, 1.0), hit.n) + vec3<f32>(1e-6, 0.0, 0.0));
    return molecule_shade(straight, hit.n * 3.0, hit.n, hit.view, tangent, in.radius / molecule_pixel());
}

@vertex
fn vs_atom(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> AtomVertex {
    return atom_vertex(vertex, i, false);
}

struct AtomFragment {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_atom(in: AtomVertex) -> AtomFragment {
    let hit = atom_hit(in);
    if hit.coverage <= 0.0 {
        discard;
    }
    let a = in.color.a * hit.coverage;
    return AtomFragment(vec4<f32>(atom_shade(in, hit) * a, a), molecule_depth(hit.p));
}

@vertex
fn vs_atom_live(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> AtomVertex {
    return atom_vertex(vertex, i, true);
}

@fragment
fn fs_atom_live(in: AtomVertex) -> @location(0) vec4<f32> {
    let hit = atom_hit(in);
    let shaded = atom_shade(in, hit);
    // The body brightened, ringed by an outline of the opposite lightness.
    let ring = clamp(MOLECULE_OUTLINE_PX + 0.5 - hit.outside_px, 0.0, 1.0);
    if ring <= 0.0 {
        discard;
    }
    let body = hit.coverage;
    let color = mix(molecule_outline(shaded), molecule_emphasis(shaded), body);
    let a = max(body * in.color.a, ring);
    return vec4<f32>(color * a, a);
}

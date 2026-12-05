// The nearest-datum pick's placement of a molecule's bonds (#560): bond
// `i` is the part of the segment between its two atom centres that lies
// outside the balls the draw places there, each end placed through the
// panel's camera with the draw's shared 3D projection
// (`common/project_3d.wgsl`), and its offset from the cursor is the
// cursor's offset from the nearest point of that projected segment (the
// segment distance the line kind measures). A cursor over a ball is
// therefore nearer its atom than the bonds that leave it.
//
// The bond's atom rows are read from its endpoint columns at `data.y` and
// `data.z` as the integer `hi + lo`, as the draw reads them; the atoms' x
// and y columns are at `vector.x` and `vector.y`, their heights at
// `size_map.z`, `vector.z` is the atom count and `vector.w` the element
// column. An atom's drawn radius in box units is `vector_px.y` when
// positive (licorice), else its radius (the radius column when there is
// one and it holds a positive
// value, else its element's) times `vector_px.x`, all times `vector_px.z`;
// the radius column's lane base plus one is in `line.w` (0 for none).
// A bond whose endpoint names no atom, or whose atom the draw does not
// place, or whose balls overlap, is no candidate.
//
// A cartoon's trace slot (#562) uses the same kernel in its trace mode
// (`vector_px.w` 1): datum `i` is residue `i`, the piece of the trace
// from the midpoint with residue `i - 1` through its trace atom to the
// midpoint with residue `i + 1`, a half left out where the neighbour is
// not placed or, with a chain column (lane base plus one in `vector.w`, 0
// for none), names another chain. The trace atoms are read as the atoms
// are (`vector.x`, `vector.y`, the heights at `size_map.z`, the count in
// `vector.z`); the radii are unused.
//
// The camera is the draw's premultiplied by the map from the cursor's
// pixel onto clip space, as the atoms' (`nearest_project_3d.wgsl`): the
// cursor's pixel spans clip -1..1, so a clip offset is two pixels per unit.

var<private> transform: Transform;

/// The atom row an endpoint pair names, or `0xffffffff` for none.
fn pick_bond_atom(v: vec2<f32>) -> u32 {
    let none = 0xffffffffu;
    // Non-short-circuit `|` on pure operands (#363).
    if !pick_pair_is_valid(v) | (v.x < 0.0) | (v.x >= 4294967296.0) | (floor(v.x) != v.x) | (floor(v.y) != v.y) {
        return none;
    }
    let index = u32(v.x) + bitcast<u32>(i32(v.y));
    return select(none, index, index < pick_query_params.vector.z);
}

/// The drawn radius of atom `a` in box units.
fn pick_bond_radius(a: u32) -> f32 {
    let p = pick_query_params.vector_px;
    if p.y > 0.0 {
        return p.y * p.z;
    }
    let e = pick_read_pair(pick_query_params.vector.w, a);
    let z = e.x + e.y;
    var element = 0u;
    if pick_pair_is_valid(e) & (z >= 1.0) & (z <= 255.0) {
        element = u32(round(z));
    }
    var r = molecule_element_look(element).a;
    let radius_base = pick_query_params.line.w;
    if radius_base != 0u {
        let given = pick_read_pair(radius_base - 1u, a);
        let value = given.x + given.y;
        if pick_pair_is_valid(given) & (value > 0.0) {
            r = value;
        }
    }
    return r * p.x * p.z;
}

/// Atom `a`'s centre in box space (`xyz`) and whether the draw places it
/// (`w` 1).
fn pick_bond_centre(a: u32) -> vec4<f32> {
    let x = pick_read_pair(pick_query_params.vector.x, a);
    let y = pick_read_pair(pick_query_params.vector.y, a);
    let z = pick_read_pair(pick_query_params.size_map.z, a);
    if !view3d_point_valid(transform, x, y, z) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(box_space_point(view3d_point_t(x, y, z)), 1.0);
}

/// The cursor's offset to box point `p` in pixels (`xy`) and whether it is
/// in front of the eye (`z` 1).
fn pick_bond_offset(p: vec3<f32>) -> vec3<f32> {
    let clip = project_box(p / (2.0 * view3d.half_extents.xyz) + vec3<f32>(0.5));
    if !(clip.w > 0.0) {
        return vec3<f32>(0.0);
    }
    return vec3<f32>(-clip.xy / clip.w * 0.5, 1.0);
}

/// Whether residues `a` and `a + 1` of a trace slot are in one chain.
fn pick_trace_same_chain(a: u32) -> bool {
    let chain = pick_query_params.vector.w;
    if chain == 0u {
        return true;
    }
    let u = pick_read_pair(chain - 1u, a);
    let v = pick_read_pair(chain - 1u, a + 1u);
    return pick_pair_is_valid(u) & pick_pair_is_valid(v) & ((u.x + u.y) == (v.x + v.y));
}

/// The cursor's offset to the nearest point of residue `i`'s piece of the
/// trace (the module notes).
fn pick_trace_offset(i: u32) -> vec4<f32> {
    let count = pick_query_params.vector.z;
    if i >= count {
        return vec4<f32>(0.0);
    }
    let c = pick_bond_centre(i);
    if c.w == 0.0 {
        return vec4<f32>(0.0);
    }
    let pc = pick_bond_offset(c.xyz);
    if pc.z == 0.0 {
        return vec4<f32>(0.0);
    }
    var best = pc.xy;
    for (var side = 0u; side < 2u; side++) {
        // The neighbour (`i - 1`, then `i + 1`) and the lower row of the pair.
        let j = select(i + 1u, i - 1u, side == 0u);
        let low = select(i, i - 1u, side == 0u);
        if ((side == 0u) & (i == 0u)) | ((side == 1u) & (i + 1u >= count)) {
            continue;
        }
        if !pick_trace_same_chain(low) {
            continue;
        }
        let n = pick_bond_centre(j);
        if n.w == 0.0 {
            continue;
        }
        let pm = pick_bond_offset(0.5 * (c.xyz + n.xyz));
        if pm.z == 0.0 {
            continue;
        }
        let d = pm.xy - pc.xy;
        let t = clamp(-dot(pc.xy, d) / max(dot(d, d), 1e-12), 0.0, 1.0);
        let q = pc.xy + d * t;
        if dot(q, q) < dot(best, best) {
            best = q;
        }
    }
    return vec4<f32>(best, 1.0, 0.0);
}

fn pick_nearest_offset(i: u32) -> vec4<f32> {
    transform = pick_query_params.transform;
    if pick_query_params.vector_px.w > 0.5 {
        return pick_trace_offset(i);
    }
    if i >= pick_query_params.data.x {
        return vec4<f32>(0.0);
    }
    let a = pick_bond_atom(pick_read_pair(pick_query_params.data.y, i));
    let b = pick_bond_atom(pick_read_pair(pick_query_params.data.z, i));
    if (a == 0xffffffffu) | (b == 0xffffffffu) {
        return vec4<f32>(0.0);
    }
    let ca = pick_bond_centre(a);
    let cb = pick_bond_centre(b);
    if (ca.w == 0.0) | (cb.w == 0.0) {
        return vec4<f32>(0.0);
    }
    let along = cb.xyz - ca.xyz;
    let length = sqrt(dot(along, along));
    let ra = pick_bond_radius(a);
    let rb = pick_bond_radius(b);
    if !(length > ra + rb) {
        return vec4<f32>(0.0);
    }
    let dir = along / length;
    let pa = pick_bond_offset(ca.xyz + dir * ra);
    let pb = pick_bond_offset(cb.xyz - dir * rb);
    if (pa.z == 0.0) | (pb.z == 0.0) {
        return vec4<f32>(0.0);
    }
    let d = pb.xy - pa.xy;
    let t = clamp(-dot(pa.xy, d) / max(dot(d, d), 1e-12), 0.0, 1.0);
    return vec4<f32>(pa.xy + d * t, 1.0, 0.0);
}

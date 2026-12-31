// The cartoon of a residue trace (#562) in indexed draws of synthetic
// vertices: no vertex buffer and no instancing (a software rasterizer pays
// a fixed cost per instance, #560). Residue `r` is
// `CARTOON_RESIDUE_VERTICES` (156) vertices: `CARTOON_SEGMENTS + 5` (13)
// ring slots of `CARTOON_RING` (12) vertices around. Vertex `v` of the
// draw whose instance index is `k` is residue
// `k * CARTOON_DRAW_RESIDUES + v / 156`, ring slot `(v % 156) / 12` and
// vertex `v % 12` around. The index buffer is the grid's fixed topology
// (`data_render/cartoon.rs::cartoon_index`, the same for every trace):
// `CARTOON_BANDS` (10) bands of 12 quads per residue, each quad two
// triangles between two slots, so each vertex is shaded once and its 4 to
// 6 triangles reuse it.
//
// The slots are cross-sections of the trace's spline at `t` in residue
// units (`t = 0` at the residue's trace atom, `±1/2` at the midpoints with
// its neighbours):
//
// - slot 0: the previous residue's last section, computed with that
//   residue's convention, so the two meet exactly; at a chain start, a
//   point (the cap);
// - slots 1 to S + 3: the residue's own `S + 1` sections (`S` is
//   `CARTOON_SEGMENTS`, 8) from `t = -1/2` to `+1/2` (from 0 at a chain
//   start, to 0 at a chain end), the first and the last twice: slots 1 and
//   S + 3 belong to the joining and closing bands (their normal is the
//   trace's tangent), slots 2 and S + 2 to the residue's own bands;
// - slot S + 4: the last section again, or a point at a chain end (the
//   cap).
//
// The joining band joins the previous residue's section to this one's in
// one plane: the base of a strand's arrowhead, the end of a helix ribbon, a
// cap. Where the section does not change it would be empty or inside the
// section, and its vertices are culled (`cartoon_band_needed`).
//
// Each vertex reads the seven trace rows `i - 3 ..= i + 3`, their codes
// and chain ids in one loop (one call site each, #363), its own row first
// (a residue the draw does not place stops there), and nothing else;
// there is no sequential state. The spline is Catmull-Rom through the
// segment's four rows; a row across a chain change or not placed is
// replaced by the reflection of its neighbour, so the trace never joins two
// chains. The frame's reference normal at a row is its discrete curvature
// `P(j-1) + P(j+1) - 2 P(j)`: the pleat normal on a strand, the normal
// towards the axis on a helix. On a helix the two segment rows'
// curvatures are blended as they are, so a ribbon's broad face stays turned
// out from the axis along the whole helix. Elsewhere, within residue `i`
// the half `t < 0` blends the previous row's normal, its sign turned to
// agree with residue `i`'s, into residue `i`'s; the half `t > 0` blends
// residue `i`'s into the next row's, turned the same way (a strand's
// alternating pleat, with no sequential state). Where two residues' signs
// disagree, their meeting sections are the same point-symmetric section
// half a turn apart in one plane.
//
// The cross-section is an ellipse, chosen by a branch on the residue's
// code: a round tube for coil and nucleic acids, a flat ribbon on a helix
// (wide along `T x N`, its face turned out from the axis), a cylinder about
// the local helix axis, a flat strand whose last residue narrows from the
// arrowhead's width to the tube's. The spline's control points are the
// rows moved along their curvature by their own code: a strand row by
// `c(j) / 4`, which smooths its pleat out, a helix row drawn as a cylinder
// by `0.426 c(j)`, the axis of an ideal alpha-helix.
//
// The thin level (`CARTOON_FLAG_THIN`, set when the widest section is
// under `CARTOON_THIN_PX` output pixels, `data_render/cartoon.rs`) draws
// each residue as two quads of a band across the view along the same
// spline, through its first, middle and last own sections (six vertices,
// the index buffer's second part): at that size the section's shape covers no more pixels
// than the band does. Its normal faces the eye.
//
// `vs_cartoon` / `fs_cartoon` draw into the panel composite with the depth
// test; `vs_cartoon_live` / `fs_cartoon_live` draw the picked residue's
// vertices into the live highlight slot without depth, brightened with a
// rim outline, their back faces discarded.

struct CartoonVertex {
    @builtin(position) position: vec4<f32>,
    /// The box point this fragment covers.
    @location(0) p: vec3<f32>,
    /// The surface normal (box space).
    @location(1) n: vec3<f32>,
    /// The trace's tangent: the metals' brush direction.
    @location(2) tangent: vec3<f32>,
    /// The residue's colour, premultiplied.
    @location(3) @interpolate(flat) color: vec4<f32>,
};

/// Vertices around a ring, bands per residue, and vertices (ring slots
/// times the ring) per residue. Twins: `data_render/cartoon.rs`.
const CARTOON_RING: u32 = 12u;
/// The residue's own segments: `CARTOON_SEGMENTS + 1` own rings.
const CARTOON_SEGMENTS: u32 = 8u;
const CARTOON_BANDS: u32 = 10u;
const CARTOON_RESIDUE_VERTICES: u32 = 156u;

/// Residues per draw: residue `r` is drawn by draw
/// `r / CARTOON_DRAW_RESIDUES` (its instance index), so a vertex index fits
/// the index buffer's 16 bits. Twin: `data_render/cartoon.rs`.
const CARTOON_DRAW_RESIDUES: u32 = 420u;

/// The thin level's smallest band width, in output pixels.
const CARTOON_THIN_MIN_PX: f32 = 1.0;

/// The offset of an ideal alpha-helix's axis from a trace atom along its
/// curvature vector `c`: `1 / (2 (1 - cos 100°))`.
const CARTOON_HELIX_AXIS: f32 = 0.426;

/// Catmull-Rom position (`xyz`) through `a, b, c, d` at `u` between `b`
/// and `c`.
fn cartoon_spline(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, d: vec3<f32>, u: f32) -> vec3<f32> {
    let u2 = u * u;
    let u3 = u2 * u;
    return 0.5 * (2.0 * b + (c - a) * u + (2.0 * a - 5.0 * b + 4.0 * c - d) * u2 + (3.0 * b - a - 3.0 * c + d) * u3);
}

/// Its derivative in `u`.
fn cartoon_spline_tangent(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, d: vec3<f32>, u: f32) -> vec3<f32> {
    return 0.5 * ((c - a) + 2.0 * (2.0 * a - 5.0 * b + 4.0 * c - d) * u + 3.0 * (3.0 * b - a - 3.0 * c + d) * u * u);
}

/// `v` with its sign turned to agree with `reference`.
fn cartoon_align(v: vec3<f32>, reference: vec3<f32>) -> vec3<f32> {
    return select(v, -v, dot(v, reference) < 0.0);
}

/// A unit vector perpendicular to the unit vector `t`.
fn cartoon_any_normal(t: vec3<f32>) -> vec3<f32> {
    let axis = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(t.z) > 0.9);
    return normalize(cross(t, axis));
}

/// How far a row of code `code` is moved along its curvature vector `c`
/// to make the spline's control point: a strand's pleat is smoothed out
/// (`c / 4` cancels the zigzag), a helix drawn as a cylinder runs along its
/// axis, every other row stays on its trace atom.
fn cartoon_smoothing(code: u32) -> f32 {
    if code == CARTOON_STRAND {
        return 0.25;
    }
    return select(0.0, CARTOON_HELIX_AXIS, (code == CARTOON_HELIX) & (cartoon.helix == CARTOON_HELIX_CYLINDER));
}

/// Whether rows `a` and `b` (placement in `w`, chain id and finiteness)
/// are joined by the trace.
fn cartoon_joined(a: vec4<f32>, b: vec4<f32>, chain_a: vec2<f32>, chain_b: vec2<f32>) -> bool {
    return (a.w > 0.5) & (b.w > 0.5) & (chain_a.y > 0.5) & (chain_b.y > 0.5) & (chain_a.x == chain_b.x);
}

/// Whether residue `b`'s joining band (`joining`) or closing band is drawn,
/// from rows `a`, `b`, `c` (the residue and its neighbours). The joining
/// band is drawn where the section changes at the residue's start: a chain
/// start (its cap), a change of code (a helix's or a strand's end), the
/// base of a strand's arrowhead. Elsewhere the previous residue's last ring
/// and this one's first are the same section (half a turn apart at most:
/// every section is point-symmetric), so the band would be empty or inside
/// the section. The closing band is drawn at a chain end (its cap) only.
fn cartoon_band_needed(joining: bool, a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, chain_a: vec2<f32>, chain_b: vec2<f32>, chain_c: vec2<f32>, code_a: u32, code_b: u32, code_c: u32) -> bool {
    let before = cartoon_joined(a, b, chain_a, chain_b);
    let after = cartoon_joined(b, c, chain_b, chain_c);
    if !joining {
        return !after;
    }
    let arrowhead = (code_b == CARTOON_STRAND) & !(after & (code_c == CARTOON_STRAND));
    return !before | (code_a != code_b) | arrowhead;
}

fn cartoon_vertex(index: u32, chunk: u32, live: bool) -> CartoonVertex {
    let i = chunk * CARTOON_DRAW_RESIDUES + index / CARTOON_RESIDUE_VERTICES;
    return cartoon_residue_vertex(i, index % CARTOON_RESIDUE_VERTICES, live);
}

/// Vertex `w` of residue `i`'s piece of the ribbon.
fn cartoon_residue_vertex(i: u32, w: u32, live: bool) -> CartoonVertex {
    var out: CartoonVertex;
    out.position = molecule_culled();
    if i >= cartoon.residue_count {
        return out;
    }
    let thin = cartoon_flag(CARTOON_FLAG_THIN);
    var slot = w / CARTOON_RING;
    var around = w % CARTOON_RING;
    if thin {
        // The thin level's vertex `w` (0..6) is the residue's first, middle
        // or last own ring, left or right.
        slot = 2u + (w / 2u) * (CARTOON_SEGMENTS / 2u);
        around = w % 2u;
    }
    // Slot 0 is the previous residue's last ring; slots 1 ..= S + 3 are the
    // residue's own rings `own = 0 ..= S` (the first and the last twice:
    // slots 1 and S + 3 belong to the joining and closing bands); slot
    // S + 4 is the end ring, a point at a chain end.
    let own = min(max(slot, 2u) - 2u, CARTOON_SEGMENTS);
    let last_slot = CARTOON_SEGMENTS + 4u;
    // The joining band's slots face back along the trace, the closing
    // band's ahead.
    let joining = slot <= 1u;
    let closing = slot >= CARTOON_SEGMENTS + 3u;

    // Rows i-3 ..= i+3: placement, code and chain id, one read each.
    var p0 = vec4<f32>(0.0);
    var p1 = vec4<f32>(0.0);
    var p2 = vec4<f32>(0.0);
    var p3 = vec4<f32>(0.0);
    var p4 = vec4<f32>(0.0);
    var p5 = vec4<f32>(0.0);
    var p6 = vec4<f32>(0.0);
    var code1 = CARTOON_COIL;
    var code2 = CARTOON_COIL;
    var code3 = CARTOON_COIL;
    var code4 = CARTOON_COIL;
    var code5 = CARTOON_COIL;
    // `chain_k`: (id, 1 when finite); without a chain column every row is
    // chain 0.
    var chain0 = vec2<f32>(0.0);
    var chain1 = vec2<f32>(0.0);
    var chain2 = vec2<f32>(0.0);
    var chain3 = vec2<f32>(0.0);
    var chain4 = vec2<f32>(0.0);
    var chain5 = vec2<f32>(0.0);
    var chain6 = vec2<f32>(0.0);
    // The residue's own row first (one the draw does not place draws
    // nothing, and costs one read), then outwards: rows i-1 and i+1 decide
    // whether the joining and closing bands are needed before the rest is
    // read.
    for (var step = 0; step < 7; step++) {
        let d = (step + 1) / 2;
        let k = select(3 + d, 3 - d, (step & 1) == 1);
        let j = i32(i) - 3 + k;
        let point = cartoon_point(j);
        if (k == 3) & (point.w < 0.5) {
            return out;
        }
        var code = CARTOON_COIL;
        var chain = vec2<f32>(0.0, 1.0);
        if point.w > 0.5 {
            code = cartoon_code(u32(j));
            if cartoon_flag(CARTOON_FLAG_CHAIN) {
                let v = cartoon_pair(cartoon.chain_base, u32(j));
                chain = vec2<f32>(v.x + v.y, select(0.0, 1.0, cartoon_pair_finite(v)));
            }
        }
        switch k {
            case 0: { p0 = point; chain0 = chain; }
            case 1: { p1 = point; chain1 = chain; code1 = code; }
            case 2: { p2 = point; chain2 = chain; code2 = code; }
            case 3: { p3 = point; chain3 = chain; code3 = code; }
            case 4: { p4 = point; chain4 = chain; code4 = code; }
            case 5: { p5 = point; chain5 = chain; code5 = code; }
            default: { p6 = point; chain6 = chain; }
        }
        if (step == 2) & (joining | closing) & !cartoon_band_needed(joining, p2, p3, p4, chain2, chain3, chain4, code2, code3, code4) {
            return out;
        }
    }
    // `link_k`: rows k and k+1 of the seven are joined.
    let link0 = cartoon_joined(p0, p1, chain0, chain1);
    let link1 = cartoon_joined(p1, p2, chain1, chain2);
    let link2 = cartoon_joined(p2, p3, chain2, chain3);
    let link3 = cartoon_joined(p3, p4, chain3, chain4);
    let link4 = cartoon_joined(p4, p5, chain4, chain5);
    let link5 = cartoon_joined(p5, p6, chain5, chain6);
    // A residue joined to neither neighbour draws nothing.
    if !(link2 | link3) {
        return out;
    }

    // Which residue's section this ring is (the owner: this residue, or the
    // previous one for ring 0), at which `t`, and at what scale.
    var previous_owner = false;
    var t = 0.0;
    var scale = 1.0;
    if slot == 0u {
        previous_owner = link2;
        t = select(0.0, 0.5, link2);
        scale = select(0.0, 1.0, link2);
    } else {
        let lo = select(0.0, -0.5, link2);
        let hi = select(0.0, 0.5, link3);
        if own == CARTOON_SEGMENTS {
            t = hi;
            scale = select(1.0, select(0.0, 1.0, link3), slot == last_slot);
        } else {
            t = mix(lo, hi, f32(own) / f32(CARTOON_SEGMENTS));
        }
    }
    // The owner's neighbours' links and codes.
    let owner_prev = select(link2, link1, previous_owner);
    let owner_next = select(link3, link2, previous_owner);
    let owner_code = select(code3, code2, previous_owner);
    let next_code = select(code4, code3, previous_owner);
    // The segment: from the owner's row towards the next (t >= 0), or from
    // the row before it (t < 0); `back` shifts the window one row back.
    let back = previous_owner | (t < 0.0);
    let u = select(t, 1.0 + t, t < 0.0);
    // The window: rows s-2 ..= s+3 of segment s (rows s and s+1).
    var q0 = select(p1, p0, back).xyz;
    var q1 = select(p2, p1, back).xyz;
    let q2 = select(p3, p2, back).xyz;
    var q3 = select(p4, p3, back).xyz;
    var q4 = select(p5, p4, back).xyz;
    var q5 = select(p6, p5, back).xyz;
    let l0 = select(link1, link0, back);
    let l1 = select(link2, link1, back);
    let l2 = select(link3, link2, back);
    let l3 = select(link4, link3, back);
    let l4 = select(link5, link4, back);
    // A row the segment's two rows are not joined to is the reflection of
    // the row on the other side (only one side can be missing: a residue
    // joined to neither neighbour returned above).
    let has1 = l1;
    let has3 = l2;
    if !has1 {
        q1 = 2.0 * q2 - q3;
    }
    if !has3 {
        q3 = 2.0 * q2 - q1;
    }
    if !(has1 & l0) {
        q0 = 2.0 * q1 - q2;
    }
    if !(has3 & l3) {
        q4 = 2.0 * q3 - q2;
    }
    if !(has3 & l3 & l4) {
        q5 = 2.0 * q4 - q3;
    }
    // The discrete curvature at rows s-1 ..= s+2.
    let c1 = q0 + q2 - 2.0 * q1;
    let c2 = q1 + q3 - 2.0 * q2;
    let c3 = q2 + q4 - 2.0 * q3;
    let c4 = q3 + q5 - 2.0 * q4;
    let cylinder = (owner_code == CARTOON_HELIX) & (cartoon.helix == CARTOON_HELIX_CYLINDER);
    // The spline's control points: each row moved along its curvature by
    // its own code's smoothing (`cartoon_smoothing`), the same for every
    // residue that reads the row.
    let a = q1 + c1 * cartoon_smoothing(select(code2, code1, back));
    let b = q2 + c2 * cartoon_smoothing(select(code3, code2, back));
    let c = q3 + c3 * cartoon_smoothing(select(code4, code3, back));
    let d = q4 + c4 * cartoon_smoothing(select(code5, code4, back));
    let centre = cartoon_spline(a, b, c, d, u);
    var tangent = cartoon_spline_tangent(a, b, c, d, u);
    if dot(tangent, tangent) < 1e-14 {
        tangent = q3 - q2;
    }
    tangent = normalize(tangent + vec3<f32>(1e-9, 0.0, 0.0));
    // The reference normal: the owner's row's curvature, the other row's
    // turned to agree with it, blended along the segment.
    let owner_at_end = !previous_owner & (t < 0.0);
    let nb = select(c2, cartoon_align(c2, c3), owner_at_end);
    let nc = select(cartoon_align(c3, c2), c3, owner_at_end);
    var reference = mix(nb, nc, u);
    reference = reference - tangent * dot(reference, tangent);
    // A helix ribbon keeps its broad face turned out from the helix axis
    // along the whole helix. On a helix every row's curvature points to the
    // axis, so the two rows' curvatures are blended as they are, with no
    // sign turned (consecutive rows are 100 degrees apart, and turning one
    // would swing the face edge-on between them); towards a row that is not
    // a helix, or one whose curvature vanished at a chain end, the helix
    // row's curvature alone.
    if (owner_code == CARTOON_HELIX) & !cylinder {
        let code_b = select(code3, code2, back);
        let code_c = select(code4, code3, back);
        let both = (code_b == CARTOON_HELIX) & (code_c == CARTOON_HELIX) & (dot(c2, c2) > 1e-12) & (dot(c3, c3) > 1e-12);
        var radial = select(c2, c3, owner_at_end | (dot(c2, c2) <= 1e-12));
        if both {
            radial = mix(normalize(c2), normalize(c3), u);
        }
        reference = radial - tangent * dot(radial, tangent);
    }
    var normal_axis = cartoon_any_normal(tangent);
    if dot(reference, reference) > 1e-14 {
        normal_axis = normalize(reference);
    }
    let binormal = cross(tangent, normal_axis);

    // The owner's section: half width along the binormal, half thickness
    // along the normal, in data units.
    let tube = cartoon.sizes.x;
    var half = vec2<f32>(tube);
    switch owner_code {
        case CARTOON_HELIX: {
            half = select(cartoon.sizes.yz, vec2<f32>(cartoon.sizes2.x), cylinder);
        }
        case CARTOON_STRAND: {
            half = cartoon.sizes.yz;
            if !(owner_next & (next_code == CARTOON_STRAND)) {
                // The arrowhead: from its full width at the residue's start
                // to the tube's at its end.
                let lo = select(0.0, -0.5, owner_prev);
                let hi = select(0.0, 0.5, owner_next);
                let f = select(0.0, (t - lo) / max(hi - lo, 1e-6), hi > lo);
                half.x = mix(cartoon.sizes.w, tube, f);
            }
        }
        case CARTOON_NUCLEIC: {
            half = vec2<f32>(cartoon.sizes2.y);
        }
        default: {}
    }
    half = half * (cartoon.radius_to_box * scale);
    let angle = f32(around) * (6.283185307 / f32(CARTOON_RING));
    let cs = cos(angle);
    let sn = sin(angle);
    var p = centre + binormal * (half.x * cs) + normal_axis * (half.y * sn);
    var n = binormal * (half.y * cs) + normal_axis * (half.x * sn);
    if dot(n, n) < 1e-20 {
        n = binormal * cs + normal_axis * sn;
    }
    n = normalize(n);
    if joining {
        n = -tangent;
    } else if closing {
        n = tangent;
    }
    if thin {
        // A band across the view, as wide as the section's widest extent
        // and at least `CARTOON_THIN_MIN_PX` pixels, facing the eye.
        let toward = cartoon_to_eye(centre);
        var across = cross(tangent, toward);
        if dot(across, across) < 1e-12 {
            across = cartoon_any_normal(tangent);
        }
        across = normalize(across);
        let reach = max(max(half.x, half.y), CARTOON_THIN_MIN_PX * 0.5 / max(view3d.flags.z, 1.0));
        p = centre + across * (select(-reach, reach, around == 1u) * scale);
        n = toward;
    }
    out.position = molecule_clip(p, live);
    out.p = p;
    out.n = n;
    out.tangent = tangent;
    out.color = cartoon_color(i);
    return out;
}

fn cartoon_fragment_shade(in: CartoonVertex) -> vec4<f32> {
    let view = cartoon_to_eye(in.p);
    var n = normalize(in.n + vec3<f32>(0.0, 0.0, 1e-9));
    n = select(n, -n, dot(n, view) < 0.0);
    let straight = in.color.rgb / max(in.color.a, 1e-6);
    let tangent = normalize(in.tangent + vec3<f32>(1e-9, 0.0, 0.0));
    return vec4<f32>(cartoon_shade(straight, n, view, tangent), dot(normalize(in.n + vec3<f32>(0.0, 0.0, 1e-9)), view));
}

@vertex
fn vs_cartoon(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> CartoonVertex {
    return cartoon_vertex(vertex, i, false);
}

@fragment
fn fs_cartoon(in: CartoonVertex) -> @location(0) vec4<f32> {
    let shaded = cartoon_fragment_shade(in);
    let a = in.color.a;
    return faded(depth_cue(vec4<f32>(shaded.rgb * a, a), in.position.z));
}

/// The live highlight's residues: the picked one's, or for a highlight's
/// style (`SELECTION_ROWS_SHAPE`, #651) residue `rows[q]` for piece `q`,
/// the row set read in place at the lane base the style's `cap_half_px`
/// holds. The cartoon reads no other style lane.
@vertex
fn vs_cartoon_live(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> CartoonVertex {
    // One call of the residue's vertex for both, so the compiler inlines
    // the ribbon once.
    var residue = i * CARTOON_DRAW_RESIDUES + vertex / CARTOON_RESIDUE_VERTICES;
    if (style.shape_id == SELECTION_ROWS_SHAPE) {
        residue = bitcast<u32>(cartoon_pool[bitcast<u32>(style.cap_half_px) + residue]);
    }
    return cartoon_residue_vertex(residue, vertex % CARTOON_RESIDUE_VERTICES, true);
}

@fragment
fn fs_cartoon_live(in: CartoonVertex) -> @location(0) vec4<f32> {
    let shaded = cartoon_fragment_shade(in);
    // Drawn without depth: the back faces would cover the front.
    if shaded.w < 0.0 {
        discard;
    }
    let lit = min(shaded.rgb + vec3<f32>(cartoon.sizes2.z), vec3<f32>(1.0));
    let rim = smoothstep(0.55, 0.8, 1.0 - shaded.w);
    let color = mix(lit, molecule_outline(lit), rim);
    return vec4<f32>(color, 1.0);
}

// ── Polygon series (#650, SHADER_COMMON.md §5.35) ───────────────────────────
//
// Many filled polygons from columns. Polygon `p` is group `p` of a ragged
// column whose values are every vertex's x (its offsets are `u32` index
// lanes, §5.14); the y column holds every vertex's y, index-aligned with the
// ragged values. Inside a group a vertex that cannot be placed (NaN, or
// outside a logarithmic or probability axis' domain) ends a ring and the next
// vertex starts another; every ring closes from its last vertex to its first.
//
// One instance per polygon draws one quad over the polygon's box in the
// draw's pixel frame (`data_to_px`), grown by the stroke half width and one
// pixel of antialiasing fringe. The vertex stage walks the polygon to find
// the box; the fragment walks its edges once and gets, from that one loop,
// the exact area coverage of its pixel by every ring (`edge_cover`, §5.34),
// folded by the even-odd rule, and its distance to the nearest edge, which
// draws the outline with round joins. Nothing is written anywhere: the
// pixel positions, the box, the coverage and the colour are computed on
// every draw (CLAUDE.md rules 1 and 2). Instances draw in polygon order, so
// overlapping and nested polygons compose in painter's order.
//
// A fragment's cost is the polygon's edge count; the draw's cost is the
// sum over the visible polygons of their box pixels times their edges, the
// host's to budget (rule 10). The params, the colour and the selection
// width are `common/polygon_params.wgsl`'s, the pick fold
// `common/polygon_pick.wgsl`'s, shared with the fish module (#674).

/// Offset `i` of the ragged column: a `u32` index lane.
fn polygon_offset(i: u32) -> u32 {
    let base = polygon.bases.z;
    let lanes = bitcast<u32>(polygon_pool[column_header_word(base)]);
    return bitcast<u32>(polygon_pool[column_value_word(base, lanes, i)]);
}

/// The vertices of polygon `p`: `[start, end)`, cut to the vertices both
/// columns hold.
fn polygon_range(p: u32) -> vec2<u32> {
    let end = min(polygon_offset(p + 1u), polygon.color.z);
    let start = min(polygon_offset(p), end);
    return vec2<u32>(start, end);
}

/// Vertex `i` in the draw's pixel frame, or a NaN-free flag that it cannot
/// be placed: `w` is 1 for a placed vertex.
fn polygon_vertex_px(t: Transform, i: u32) -> vec3<f32> {
    let xv = polygon_pair(polygon.bases.x, i);
    let yv = polygon_pair(polygon.bases.y, i);
    if (!sample_valid(t, xv, yv)) {
        return vec3<f32>(0.0);
    }
    let p = data_to_px(t, xv, yv);
    if (!sample_finite(p.x) || !sample_finite(p.y)) {
        return vec3<f32>(0.0);
    }
    return vec3<f32>(p, 1.0);
}

/// The coverage the edges of polygon `p` give the pixel whose centre is
/// `centre`, and the distance from `centre` to the nearest edge: `x` is
/// the summed signed area (the winding integrated over the pixel), `y`
/// the distance in pixels, `z` the placed vertices.
fn polygon_shade(t: Transform, p: u32, centre: vec2<f32>) -> vec3<f32> {
    let range = polygon_range(p);
    let corner = centre - vec2<f32>(0.5);
    var winding = 0.0;
    var nearest = 3.0e38;
    var placed = 0u;
    var first = vec2<f32>(0.0);
    var prev = vec2<f32>(0.0);
    var ring = 0u;
    for (var i = range.x; i <= range.y; i = i + 1u) {
        var v = vec3<f32>(0.0);
        if (i < range.y) {
            v = polygon_vertex_px(t, i);
        }
        if (v.z == 0.0) {
            // The ring ends: close it from its last vertex to its first.
            if (ring >= 2u) {
                winding = winding + edge_cover(vec4<f32>(prev, first), corner);
                nearest = min(nearest, polygon_segment_distance(centre, prev, first));
            }
            ring = 0u;
            continue;
        }
        let q = v.xy;
        placed = placed + 1u;
        if (ring == 0u) {
            first = q;
        } else {
            winding = winding + edge_cover(vec4<f32>(prev, q), corner);
            nearest = min(nearest, polygon_segment_distance(centre, prev, q));
        }
        prev = q;
        ring = ring + 1u;
    }
    return vec3<f32>(winding, nearest, f32(placed));
}

fn polygon_segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let len2 = dot(ab, ab);
    var h = 0.0;
    if (len2 > 0.0) {
        h = clamp(dot(p - a, ab) / len2, 0.0, 1.0);
    }
    return length(p - (a + ab * h));
}

/// The even-odd coverage of a summed winding: 1 inside an odd number of
/// rings, 0 inside an even number, the fraction in between along an edge.
fn polygon_even_odd(winding: f32) -> f32 {
    let w = abs(winding);
    let f = w - 2.0 * floor(w * 0.5);
    return clamp(1.0 - abs(1.0 - f), 0.0, 1.0);
}

struct PolygonOut {
    @builtin(position) pos: vec4<f32>,
    /// The fragment's position in the draw's pixel frame.
    @location(0) px: vec2<f32>,
    @location(1) @interpolate(flat) polygon: u32,
};

/// One quad over polygon `p`'s box grown by `pad` pixels, or a hidden
/// vertex when fewer than three of its vertices can be placed.
fn polygon_quad(p: u32, vertex: u32, pad: f32) -> PolygonOut {
    var out: PolygonOut;
    out.polygon = p;
    out.px = vec2<f32>(0.0);
    out.pos = POLYGON_HIDDEN;
    if (p >= polygon.bases.w) {
        return out;
    }
    let tf = transform;
    let range = polygon_range(p);
    var lo = vec2<f32>(3.0e38);
    var hi = vec2<f32>(-3.0e38);
    var placed = 0u;
    for (var i = range.x; i < range.y; i = i + 1u) {
        let v = polygon_vertex_px(tf, i);
        if (v.z != 0.0) {
            lo = min(lo, v.xy);
            hi = max(hi, v.xy);
            placed = placed + 1u;
        }
    }
    if (placed < 3u) {
        return out;
    }
    lo = lo - vec2<f32>(pad);
    hi = hi + vec2<f32>(pad);
    // Two triangles: (0, 1, 2) and (2, 1, 3) over the box's corners.
    var corner = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let px = mix(lo, hi, corner[vertex % 6u]);
    out.px = px;
    out.pos = vec4<f32>(px * tf.pixel_to_ndc, 0.0, 1.0);
    return out;
}

@vertex
fn vs_polygon(@builtin(instance_index) p: u32, @builtin(vertex_index) vertex: u32) -> PolygonOut {
    return polygon_quad(p, vertex, polygon.look.y + 1.0);
}

/// The fill and the outline of the fragment's polygon, premultiplied.
@fragment
fn fs_polygon(in: PolygonOut) -> @location(0) vec4<f32> {
    let tf = transform;
    let shade = polygon_shade(tf, in.polygon, in.px);
    if (shade.z < 3.0) {
        return vec4<f32>(0.0);
    }
    let own = polygon_color(in.polygon);
    let fill = own * (polygon_even_odd(shade.x) * clamp(polygon.look.x, 0.0, 1.0));
    let half = polygon.look.y;
    if (half <= 0.0) {
        return fill;
    }
    var stroke = own;
    if (polygon.outline_color.a >= 0.0) {
        let c = polygon.outline_color;
        stroke = vec4<f32>(c.rgb * c.a, c.a);
    }
    let cover = clamp(half + 0.5 - shade.y, 0.0, 1.0) * clamp(polygon.look.z, 0.0, 1.0);
    let s = stroke * cover;
    return s + fill * (1.0 - s.a);
}

@vertex
fn vs_polygon_selection(@builtin(instance_index) p: u32, @builtin(vertex_index) vertex: u32) -> PolygonOut {
    return polygon_quad(p, vertex, polygon_selection_half() + 1.0);
}

/// The picked polygon's highlight: a stroke along every ring in the
/// selection's colour, as wide as the outline plus the selection's outline
/// width.
@fragment
fn fs_polygon_selection(in: PolygonOut) -> @location(0) vec4<f32> {
    let half = polygon_selection_half();
    if (data_selection.indices.x != DATA_SELECTION_KIND_POLYGON || half <= 0.0) {
        return vec4<f32>(0.0);
    }
    let tf = transform;
    let shade = polygon_shade(tf, in.polygon, in.px);
    if (shade.z < 3.0) {
        return vec4<f32>(0.0);
    }
    let cover = clamp(half + 0.5 - shade.y, 0.0, 1.0);
    return data_selection.color_premul * cover;
}

// ───── Typed data pick (compute entry) ──────────────────────────────────────
//
// `pick_polygon` answers the polygon under the cursor: one invocation per
// polygon tests the cursor in the draw's pixel frame, shading the
// one-pixel square around it as the fragment shades its pixel. A polygon with a fill answers where its
// even-odd coverage there is above one half (distance 0); its edges answer
// within the pick distance of the drawn outline's edge, or of the fill's
// boundary, with the distance past it. Of the answers the nearest wins, and on a tie the higher
// polygon, as it is drawn later and on top. Each workgroup folds its lanes
// into one partial; `pick_reduce_polygon` folds the partials.

fn polygon_pick_candidate(p: u32, cursor: vec2<f32>) -> DataPickCandidate {
    let tf = transform;
    let shade = polygon_shade(tf, p, cursor);
    if (shade.z < 3.0) {
        return polygon_pick_invalid();
    }
    var distance = 3.0e38;
    if (polygon.look.x > 0.0 && polygon_even_odd(shade.x) > 0.5) {
        distance = 0.0;
    }
    // The edges answer within the pick reach of the drawn outline, or of
    // the fill's boundary: the distance past the stroke's edge.
    var half = 0.0;
    if (polygon.look.y > 0.0 && polygon.look.z > 0.0) {
        half = polygon.look.y;
    }
    let reach = max(data_pick_query.limits.x, 0.0);
    if ((half > 0.0 || polygon.look.x > 0.0) && shade.y <= half + reach) {
        distance = min(distance, max(shade.y - half, 0.0));
    }
    if (distance > 1.0e38) {
        return polygon_pick_invalid();
    }
    return DataPickCandidate(1u, data_pick_query.data.y, DATA_PICK_KIND_POLYGON, p, 0u, 0u, distance, p);
}

@compute @workgroup_size(64)
fn pick_polygon(
    @builtin(local_invocation_index) local_index: u32,
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    figgy_zero_workgroup(local_index);
    let group = workgroup_id.x + workgroup_id.y * groups.x;
    let p = group * POLYGON_PICK_WORKGROUP_SIZE + local_index;
    var best = polygon_pick_invalid();
    if (p < polygon.bases.w) {
        let tf = transform;
        best = polygon_pick_candidate(p, polygon_pick_cursor(tf));
    }
    let folded = polygon_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_partials[group] = folded;
    }
}

@compute @workgroup_size(64)
fn pick_reduce_polygon(@builtin(local_invocation_index) local_index: u32) {
    figgy_zero_workgroup(local_index);
    polygon_pick_reduce(local_index);
}

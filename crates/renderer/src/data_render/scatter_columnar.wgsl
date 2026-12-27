// Columnar SDF scatter shader.
//
// slot 0: unit quad (per-vertex, ±1 NDC).
// slot 1: X column (per-instance, f32 hi/lo pair).
// slot 2: Y column (per-instance, f32 hi/lo pair).
//
// Marker shapes — style.shape_id is the stable code from data_render/style.rs::shape_id().
// Existing ids 0..8 are kept compatible; newer scientific-plot symbols append
// after them. Shape decoding below maps those ids to compact SDF base shapes
// plus an open/filled flag.

struct VsIn {
    @location(0) quad_pos: vec2<f32>,
    @location(1) x: vec2<f32>,
    @location(2) y: vec2<f32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) polar_px: vec2<f32>,
    @location(2) @interpolate(flat) polar_limits: vec4<f32>,
    @location(3) @interpolate(flat) polar_sector: vec4<f32>,
};

// Quad half-extent in pixels = shape-specific axis extent + QUAD_MARGIN_PX.
// `point_radius_px` is the circle reference radius; non-circular shapes are
// normalized below so the same marker size has a similar visual weight.
// Outline
// strokes are centered on the shape contour, so they reach up to the
// stroke's half-width plus the AA feather (~1 px) beyond the radius; the
// margin is `marker_quad_margin` of that half-width, so the quad edge never
// clips them. fs_main must reconstruct pixel coordinates with this same
// expanded scale.
//
// The precise marker's paint (#821, #822) is in `Style`'s lanes a marker
// does not otherwise read: `cap_width_px` the stroke's half-width in
// pixels at the render scale, `dash[0]` the outline colour and `dash[1]` the
// ground (premultiplied), `primitive_flags` the `MARKER_*` bits.

// A ternary chart's markers (`Config.ternary`): the third component at
// slot 3, the marker placed at `ternary_ndc`.
struct VsTernaryIn {
    @location(0) quad_pos: vec2<f32>,
    @location(1) x: vec2<f32>,
    @location(2) y: vec2<f32>,
    @location(3) c: vec2<f32>,
};

// Whether a marker centred at `center_ndc` is drawn (#895): inside the
// transform's `marker_window` (x0, y0, x1, y1 in the panel's NDC: the data
// area or the piece the transform draws, when the chart draws markers
// whole past the plot edge), or anywhere when the window is empty (x1 <=
// x0: the scissor clips the markers). Non-short-circuit `&` / `|` (#363).
fn marker_kept(t: Transform, center_ndc: vec2<f32>) -> bool {
    let w = t.marker_window;
    let inside = (center_ndc.x >= w.x) & (center_ndc.x <= w.z)
        & (center_ndc.y >= w.y) & (center_ndc.y <= w.w);
    return (w.z <= w.x) | inside;
}

// The precise marker's vertex at `center_ndc`, placed by its entry; a
// sample that is not `valid` is not drawn.
fn scatter_vertex(in: VsIn, valid: bool, center_ndc: vec2<f32>) -> VsOut {
    return scatter_vertex_clip(in, valid, vec4<f32>(center_ndc, 0.0, 1.0));
}

// The precise marker's quad around the clip position `clip`: `w` is 1 on a
// flat chart and the perspective divisor on a 3D one, so the quad is
// `point_radius_px` on screen either way, at the point's depth.
fn scatter_vertex_clip(in: VsIn, valid: bool, clip: vec4<f32>) -> VsOut {
    let tf = transform;
    // A marker centred outside the marker window is not drawn (#895).
    if (!valid || !marker_kept(tf, clip.xy / clip.w)) {
        var masked: VsOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let half_px = visual_shape_radius(base_shape_id(style.shape_id), style.point_radius_px)
        + marker_quad_margin(style.cap_width_px);
    let world = clip.xy + in.quad_pos * (half_px * transform.pixel_to_ndc) * clip.w;

    var out: VsOut;
    out.pos = vec4<f32>(world, clip.z, clip.w);
    out.polar_px = polar_clip_offset(tf, world / clip.w);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.local_pos = in.quad_pos;
    return out;
}

/// The precise marker's paint: the series' colour, outline, ground and
/// stroke (#821, #822), from `Style`'s marker lanes.
fn style_marker_paint() -> MarkerPaint {
    return MarkerPaint(style.color_premul, style.dash[0], style.dash[1], style.cap_width_px, style.primitive_flags);
}

// The precise marker's coverage at `local_pos` (the quad's -1..1 frame):
// the marker shape of `Style` as an analytic distance, antialiased, out to
// its outline. The 3D pick's half-coverage test.
fn precise_marker_alpha(local_pos: vec2<f32>) -> f32 {
    let r = style.point_radius_px;
    let filled = shape_is_filled(style.shape_id);
    let base = base_shape_id(style.shape_id);
    let visual_r = visual_shape_radius(base, r);
    // Pixel-space position — same expanded scale as the vs_main quad, so
    // one unit here is one screen pixel.
    let p = local_pos * (visual_r + marker_quad_margin(style.cap_width_px));

    let d = shape_distance(base, p, visual_r, filled);
    let aa = max(fwidth(d), MARKER_AA_MIN_PX);
    let outlined = (style.primitive_flags & MARKER_OUTLINED) != 0u;
    return 1.0 - smoothstep(-aa, aa, marker_hit_edge(d, filled, outlined, style.cap_width_px));
}

/// A marker's fragment: `fs_main`, and `fs_3d` before the depth cue.
fn marker_fragment(in: VsOut) -> vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let paint = style_marker_paint();
    let filled = shape_is_filled(style.shape_id);
    let base = base_shape_id(style.shape_id);
    let visual_r = visual_shape_radius(base, style.point_radius_px);
    let p = in.local_pos * (visual_r + marker_quad_margin(paint.half));
    let d = shape_distance(base, p, visual_r, filled);
    let aa = max(fwidth(d), MARKER_AA_MIN_PX);
    let color = marker_paint(d, aa, base, filled, paint);
    if (color.a <= 0.0) {
        discard;
    }
    return color;
}

// ──────────────── 3D chart entries (#132) ────────────────
// A 3D chart's markers (`Config.view_3d`): the height column at slot 3
// (precise) or 6 (mapped), the marker a camera-facing quad at the projected
// box point through `project_box`, at the point's depth, `point_radius_px`
// on screen under either projection. `fs_main` / `fs_mapped` paint it in
// the panel composite with the depth test; `fs_3d_pick` /
// `fs_3d_mapped_pick` write the point's index for the 1×1 ID pick
// (`view3d_pick_id`, kind 1); `vs_pick_ring_3d*` place the picked ring in
// the live slot through `project_box_live`.

struct VsZIn {
    @location(0) quad_pos: vec2<f32>,
    @location(1) x: vec2<f32>,
    @location(2) y: vec2<f32>,
    @location(3) z: vec2<f32>,
};

fn point_3d_vertex(in: VsZIn) -> VsOut {
    let base = VsIn(in.quad_pos, in.x, in.y);
    let t = view3d_point_t(in.x, in.y, in.z);
    return scatter_vertex_clip(
        base,
        view3d_point_valid(transform, in.x, in.y, in.z),
        clip_at_depth(project_box(t), project_box_front(t, style.point_radius_px)),
    );
}

struct VsPickOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) @interpolate(flat) index: u32,
};

// ──────────────── sketch mode ────────────────
// Hand-drawn entry points selected as a separate pipeline variant. The precise
// entries above never read the sketch Transform fields.

// Per-point style mapping. The default precise
// path above remains the three-slot fast path; this entry is selected only for
// scatter series with a style table, style-index column, or sparse overrides.
struct VsMappedIn {
    @location(0) quad_pos: vec2<f32>,
    @location(1) x: vec2<f32>,
    @location(2) y: vec2<f32>,
    @location(3) style_index: f32,
    // Value columns of the continuous maps (`point_color_map` /
    // `point_size_map`), per-instance hi/lo pairs read straight from the
    // column pool. A series without the map binds its X column here as inert
    // filler; the flags in `point_value_map` say which of them are real.
    @location(4) color_value: vec2<f32>,
    @location(5) size_value: vec2<f32>,
};

// `params` is (radius px, shape id, mask bits, outline half-width px);
// `outline_premul` and `ground_premul` are the outline's and the ground's
// colours (#821), each under its mask bit.
struct ScatterStyleSlot {
    color_premul: vec4<f32>,
    params: vec4<f32>,
    outline_premul: vec4<f32>,
    ground_premul: vec4<f32>,
};

struct ScatterStyleOverride {
    point_index: u32,
    // Keep this layout byte-for-byte with Rust's ScatterStyleOverrideGpu:
    // u32 + three scalar u32 pads, then two vec4<f32> fields (48 bytes).
    // A WGSL vec3<u32> would align to 16 bytes and shift color_premul.
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
    color_premul: vec4<f32>,
    params: vec4<f32>,
    outline_premul: vec4<f32>,
    ground_premul: vec4<f32>,
};

struct ScatterStyleMapMeta {
    style_count: u32,
    override_count: u32,
    has_index: u32,
    _pad: u32,
};

@group(2) @binding(5) var<storage, read> scatter_style_slots: array<ScatterStyleSlot>;
@group(2) @binding(6) var<storage, read> scatter_style_overrides: array<ScatterStyleOverride>;
@group(2) @binding(7) var<uniform> scatter_style_meta: ScatterStyleMapMeta;

// Continuous value maps (group 3). The colour
// side mirrors the field shader: the colourbar's bounds (already log10 when
// `VALUE_MAP_LOG_Z` is set), its `nan_color` and its ramp control points, so a
// colour-mapped point and a heatmap cell with the same z draw the same colour.
// The size side is `PointSizeMap`: value domain as hi/lo pairs and the pixel
// range already multiplied by the export scale. CPU twin:
// `data_render/value_map.rs::PointValueMapParamsGpu`, 64 B.
struct PointValueMapParams {
    z_min: vec2<f32>,
    z_max: vec2<f32>,
    size_domain_min: vec2<f32>,
    size_domain_max: vec2<f32>,
    // (min_px, max_px)
    size_px: vec2<f32>,
    flags: u32,
    stop_count: u32,
    nan_color_premul: vec4<f32>,
};

const VALUE_MAP_COLOR: u32 = 1u;
const VALUE_MAP_SIZE: u32 = 2u;
const VALUE_MAP_LOG_Z: u32 = 4u;
const VALUE_MAP_SIZE_AREA: u32 = 8u;

@group(3) @binding(0) var<uniform> point_value_map: PointValueMapParams;
@group(3) @binding(1) var<storage, read> point_value_stops: array<vec4<f32>>;

fn value_map_flag(bit: u32) -> bool {
    return (point_value_map.flags & bit) != 0u;
}


/// The colour-map value as a ramp position, or a negative number when it
/// cannot be placed.
fn value_ramp_t(zv: vec2<f32>) -> f32 {
    return ramp_t(zv, point_value_map.z_min, point_value_map.z_max, value_map_flag(VALUE_MAP_LOG_Z));
}

/// The colourbar's ramp at `t`, through the shared `ramp_segment` /
/// `ramp_blend`; only the stop lookup is this shader's.
fn value_ramp(t: f32) -> vec4<f32> {
    let n = point_value_map.stop_count;
    if (n == 0u) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    if (n == 1u) {
        return point_value_stops[0];
    }
    let segment = ramp_segment(t, n);
    let index = u32(segment.x);
    return ramp_blend(point_value_stops[index], point_value_stops[index + 1u], segment.y);
}

/// Premultiplied colour for a colour-map value; `nan_color` when unplaceable.
fn value_map_color(zv: vec2<f32>) -> vec4<f32> {
    let t = value_ramp_t(zv);
    if (t < 0.0) {
        return point_value_map.nan_color_premul;
    }
    let c = value_ramp(t);
    return vec4<f32>(c.rgb * c.a, c.a);
}

/// Marker radius for a size-map value, in pixels; negative hides the point.
fn value_map_radius(sv: vec2<f32>) -> f32 {
    return size_map_radius(
        sv,
        point_value_map.size_domain_min,
        point_value_map.size_domain_max,
        point_value_map.size_px.x,
        point_value_map.size_px.y,
        value_map_flag(VALUE_MAP_SIZE_AREA),
    );
}

struct ResolvedMappedStyle {
    color_premul: vec4<f32>,
    radius_px: f32,
    shape_id: u32,
    // The marker's outline and ground (#821), as `MarkerPaint`'s.
    outline_premul: vec4<f32>,
    ground_premul: vec4<f32>,
    half: f32,
    flags: u32,
};

struct VsMappedOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) color_premul: vec4<f32>,
    @location(2) radius_px: f32,
    @location(3) @interpolate(flat) shape_id: u32,
    @location(4) polar_px: vec2<f32>,
    @location(5) @interpolate(flat) polar_limits: vec4<f32>,
    @location(6) @interpolate(flat) polar_sector: vec4<f32>,
    @location(7) @interpolate(flat) outline_premul: vec4<f32>,
    @location(8) @interpolate(flat) ground_premul: vec4<f32>,
    @location(9) @interpolate(flat) half: f32,
    @location(10) @interpolate(flat) paint_flags: u32,
};

const STYLE_MASK_COLOR: u32 = 1u;
const STYLE_MASK_RADIUS: u32 = 2u;
const STYLE_MASK_SHAPE: u32 = 4u;
// The slot sets the outline colour, the outline width, the ground (#821).
const STYLE_MASK_OUTLINE_COLOR: u32 = 8u;
const STYLE_MASK_OUTLINE_WIDTH: u32 = 16u;
const STYLE_MASK_GROUND: u32 = 32u;

fn valid_style_index(v: f32) -> bool {
    return v >= 0.0 && v <= 16777216.0 && abs(v - round(v)) <= 0.001;
}

fn apply_style_slot(base: ResolvedMappedStyle, slot: ScatterStyleSlot) -> ResolvedMappedStyle {
    let mask = u32(slot.params.z);
    var out = base;
    if ((mask & STYLE_MASK_COLOR) != 0u) {
        out.color_premul = slot.color_premul;
    }
    if ((mask & STYLE_MASK_RADIUS) != 0u) {
        out.radius_px = max(slot.params.x, 0.0);
    }
    if ((mask & STYLE_MASK_SHAPE) != 0u) {
        out.shape_id = u32(max(slot.params.y, 0.0));
    }
    if ((mask & STYLE_MASK_OUTLINE_COLOR) != 0u) {
        out.outline_premul = slot.outline_premul;
        out.flags = out.flags | MARKER_OUTLINED | MARKER_OUTLINE_COLOR;
    }
    if ((mask & STYLE_MASK_OUTLINE_WIDTH) != 0u) {
        out.half = max(slot.params.w, 0.0);
        out.flags = out.flags | MARKER_OUTLINED;
    }
    if ((mask & STYLE_MASK_GROUND) != 0u) {
        out.ground_premul = slot.ground_premul;
    }
    return out;
}

// Precedence per channel: sparse override > continuous value map > style
// table slot > series base. A hidden point (non-finite size value) carries a
// negative radius; an override that sets the radius makes it visible again.
fn resolve_mapped_style(
    style_index: f32,
    inst: u32,
    color_value: vec2<f32>,
    size_value: vec2<f32>,
) -> ResolvedMappedStyle {
    var out = ResolvedMappedStyle(
        style.color_premul,
        style.point_radius_px,
        style.shape_id,
        style.dash[0],
        style.dash[1],
        style.cap_width_px,
        style.primitive_flags,
    );
    let point_index = inst + scatter_style_meta._pad;

    if (scatter_style_meta.has_index != 0u && valid_style_index(style_index)) {
        let idx = u32(round(style_index));
        if (idx < scatter_style_meta.style_count) {
            out = apply_style_slot(out, scatter_style_slots[idx]);
        }
    }

    if (value_map_flag(VALUE_MAP_COLOR)) {
        out.color_premul = value_map_color(color_value);
    }
    if (value_map_flag(VALUE_MAP_SIZE)) {
        out.radius_px = value_map_radius(size_value);
    }

    for (var i = 0u; i < scatter_style_meta.override_count; i = i + 1u) {
        let ov = scatter_style_overrides[i];
        if (ov.point_index == point_index) {
            out = apply_style_slot(out, ScatterStyleSlot(ov.color_premul, ov.params, ov.outline_premul, ov.ground_premul));
        }
    }
    return out;
}

// A ternary chart's mapped markers: the third component at slot 6.
struct VsTernaryMappedIn {
    @location(0) quad_pos: vec2<f32>,
    @location(1) x: vec2<f32>,
    @location(2) y: vec2<f32>,
    @location(3) style_index: f32,
    @location(4) color_value: vec2<f32>,
    @location(5) size_value: vec2<f32>,
    @location(6) c: vec2<f32>,
};

fn ternary_mapped_in(in: VsTernaryMappedIn) -> VsMappedIn {
    return VsMappedIn(in.quad_pos, in.x, in.y, in.style_index, in.color_value, in.size_value);
}

// The mapped marker's vertex at `center_ndc`, placed by its entry.
fn mapped_vertex(in: VsMappedIn, inst: u32, valid: bool, center_ndc: vec2<f32>) -> VsMappedOut {
    return mapped_vertex_clip(in, inst, valid, vec4<f32>(center_ndc, 0.0, 1.0));
}

// The mapped marker's quad around the clip position `clip` (`w` 1 on a flat
// chart, the perspective divisor on a 3D one; see `scatter_vertex_clip`).
fn mapped_vertex_clip(in: VsMappedIn, inst: u32, valid: bool, clip: vec4<f32>) -> VsMappedOut {
    let tf = transform;
    if (!valid || !marker_kept(tf, clip.xy / clip.w)) {
        var masked: VsMappedOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let resolved = resolve_mapped_style(in.style_index, inst, in.color_value, in.size_value);
    if (resolved.radius_px < 0.0) {
        var hidden: VsMappedOut;
        hidden.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return hidden;
    }
    let half_px = visual_shape_radius(base_shape_id(resolved.shape_id), resolved.radius_px)
        + marker_quad_margin(resolved.half);
    let world = clip.xy + in.quad_pos * (half_px * transform.pixel_to_ndc) * clip.w;

    var out: VsMappedOut;
    out.pos = vec4<f32>(world, clip.z, clip.w);
    out.polar_px = polar_clip_offset(tf, world / clip.w);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.local_pos = in.quad_pos;
    out.color_premul = resolved.color_premul;
    out.radius_px = resolved.radius_px;
    out.shape_id = resolved.shape_id;
    out.outline_premul = resolved.outline_premul;
    out.ground_premul = resolved.ground_premul;
    out.half = resolved.half;
    out.paint_flags = resolved.flags;
    return out;
}

// The mapped marker's coverage at `local_pos` for its resolved radius,
// shape and stroke, antialiased, out to its outline. The 3D pick's
// half-coverage test.
fn mapped_marker_alpha(local_pos: vec2<f32>, radius_px: f32, shape_id: u32, half: f32, flags: u32) -> f32 {
    let filled = shape_is_filled(shape_id);
    let base = base_shape_id(shape_id);
    let visual_r = visual_shape_radius(base, radius_px);
    let p = local_pos * (visual_r + marker_quad_margin(half));

    let d = shape_distance(base, p, visual_r, filled);
    let aa = max(fwidth(d), MARKER_AA_MIN_PX);
    let outlined = (flags & MARKER_OUTLINED) != 0u;
    return 1.0 - smoothstep(-aa, aa, marker_hit_edge(d, filled, outlined, half));
}

/// A mapped marker's fragment: `fs_mapped`, and `fs_3d_mapped` before the
/// depth cue.
fn mapped_marker_fragment(in: VsMappedOut) -> vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let paint = MarkerPaint(in.color_premul, in.outline_premul, in.ground_premul, in.half, in.paint_flags);
    let filled = shape_is_filled(in.shape_id);
    let base = base_shape_id(in.shape_id);
    let visual_r = visual_shape_radius(base, in.radius_px);
    let p = in.local_pos * (visual_r + marker_quad_margin(in.half));
    let d = shape_distance(base, p, visual_r, filled);
    let aa = max(fwidth(d), MARKER_AA_MIN_PX);
    let color = marker_paint(d, aa, base, filled, paint);
    if (color.a <= 0.0) {
        discard;
    }
    return color;
}

// A 3D chart's mapped markers (#132): the height at slot 6.
struct VsZMappedIn {
    @location(0) quad_pos: vec2<f32>,
    @location(1) x: vec2<f32>,
    @location(2) y: vec2<f32>,
    @location(3) style_index: f32,
    @location(4) color_value: vec2<f32>,
    @location(5) size_value: vec2<f32>,
    @location(6) z: vec2<f32>,
};

fn z_mapped_in(in: VsZMappedIn) -> VsMappedIn {
    return VsMappedIn(in.quad_pos, in.x, in.y, in.style_index, in.color_value, in.size_value);
}

fn mapped_point_3d_vertex(in: VsZMappedIn, inst: u32) -> VsMappedOut {
    let t = view3d_point_t(in.x, in.y, in.z);
    let resolved = resolve_mapped_style(in.style_index, inst, in.color_value, in.size_value);
    return mapped_vertex_clip(
        z_mapped_in(in),
        inst,
        view3d_point_valid(transform, in.x, in.y, in.z),
        clip_at_depth(project_box(t), project_box_front(t, max(resolved.radius_px, 0.0))),
    );
}

struct VsMappedPickOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) radius_px: f32,
    @location(2) @interpolate(flat) shape_id: u32,
    @location(3) @interpolate(flat) index: u32,
    // The marker's stroke half-width and `MARKER_*` flags (#821, #822).
    @location(4) @interpolate(flat) half: f32,
    @location(5) @interpolate(flat) paint_flags: u32,
};

// The picked ring's marker mode (`Style.primitive_flags` of the ring entry):
// the draw style whose marker it surrounds, numbered like the pick shader's
// `PICK_MARKER_*` (`gpu_pick/types.rs::GpuPickDrawStyle`).
const RING_MARKER_PRECISE: u32 = 0u;
const RING_MARKER_SKETCH: u32 = 1u;
const RING_MARKER_PLANET: u32 = 2u;
const RING_MARKER_STAR: u32 = 3u;
// The ring's `Style.primitive_flags` bit: the series outlines its filled
// markers (#821), so the ring reaches past the outline.
const RING_OUTLINED: u32 = 4u;

/// The farthest a precise marker of `shape_id` and radius `r` covers from its
/// centre: the circumradius of its contour (`shape_distance` at the visual
/// radius, sized like `visual_shape_radius`), plus the stroke half-width for
/// an outline, an open plus, cross or tick, or a filled shape `outlined`
/// (#821). `marker_hit_edge <= 0` lies within it.
fn marker_extent_px(shape_id: u32, r: f32, half: f32, outlined: bool) -> f32 {
    let filled = shape_is_filled(shape_id);
    let base = base_shape_id(shape_id);
    let rv = visual_shape_radius(base, max(r, 0.0));
    var extent = rv;
    switch base {
        case 1u: { extent = rv * sqrt(2.0); } // square corner
        case 4u: { // cross: the diagonal strokes, or the rotated filled plus
            if (filled) {
                let arm = max(rv * 0.32, STROKE_HALF_PX);
                extent = sqrt(rv * rv + arm * arm);
            } else {
                extent = rv * sqrt(2.0);
            }
        }
        case 8u: { // plus: the arm ends, or the filled arms' corners
            if (filled) {
                let arm = max(rv * 0.32, STROKE_HALF_PX);
                extent = sqrt(rv * rv + arm * arm);
            }
        }
        default: {} // circle, triangles, diamond, polygons, star: vertices on rv
    }
    return extent + select(half, 0.0, filled && !outlined);
}

/// How far the marker the chart's draw style paints at instance `inst`
/// reaches from its centre, on the envelope the picker picks (SHADER_COMMON.md
/// §5.7): the precise contour, grown by the sketch wobble; a Milkyway
/// planet's disc, rim glow and ring band; a Constellation star's sprite disc.
fn ring_marker_extent_px(shape_id: u32, r: f32, half: f32, outlined: bool, inst: u32) -> f32 {
    let mode = style.primitive_flags & 3u;
    if (mode == RING_MARKER_STAR) {
        let star = constellation_star_radius(r, styled_point_index(inst), style.series_salt);
        return star * 4.0 + QUAD_MARGIN_PX;
    }
    if (mode == RING_MARKER_PLANET) {
        // In the planet's own frame (`fs_planet` scales the quad to
        // `r_planet`): the ring band's major axis, or the rim glow's reach
        // above `PLANET_ALPHA_FLOOR`, inside the quad's corner.
        let r_planet = max(r, 1.0);
        let rim_gain = clamp(transform.style_params[1].w, 0.0, 2.0);
        var reach = r_planet * RING_OUTER;
        if (rim_gain > PLANET_ALPHA_FLOOR) {
            reach = max(reach, r_planet + max(r_planet * 0.10, 1.0) * log(rim_gain / PLANET_ALPHA_FLOOR));
        }
        let quad = r * PLANET_QUAD_EXTENT + QUAD_MARGIN_PX;
        let screen = reach * quad / (r_planet * PLANET_QUAD_EXTENT + QUAD_MARGIN_PX);
        return min(screen, quad * sqrt(2.0));
    }
    let extent = marker_extent_px(shape_id, r, half, outlined);
    if (mode == RING_MARKER_SKETCH) {
        return extent + sketch_marker_wobble_px(transform.style_params[0].x, r);
    }
    return extent;
}

struct VsPickRingOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) radius_px: f32,
    @location(2) polar_px: vec2<f32>,
    @location(3) @interpolate(flat) polar_limits: vec4<f32>,
    @location(4) @interpolate(flat) polar_sector: vec4<f32>,
};

// The picked ring: a circle `radius_extra_px` (`Style.cap_half_px`) outside
// the marker the chart draws at that point (`ring_marker_extent_px` of the
// marker radius `Style.point_radius_px`, shape `Style.shape_id` and stroke
// half-width `Style.cap_width_px`, all at the render scale, and whether a
// filled marker is outlined, `RING_OUTLINED` of `Style.primitive_flags`).

// The ring's vertex around the marker at `center_ndc`.
fn ring_vertex(in: VsIn, inst: u32, valid: bool, center_ndc: vec2<f32>) -> VsPickRingOut {
    let tf = transform;
    if (!valid || !marker_kept(tf, center_ndc)) {
        var masked: VsPickRingOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let outlined = (style.primitive_flags & RING_OUTLINED) != 0u;
    let radius = max(ring_marker_extent_px(style.shape_id, style.point_radius_px, style.cap_width_px, outlined, inst) + style.cap_half_px, 0.0);
    let half_px = radius + max(style.line_width_px, 0.0) * 0.5 + QUAD_MARGIN_PX;
    let world = center_ndc + in.quad_pos * (half_px * transform.pixel_to_ndc);

    var out: VsPickRingOut;
    out.pos = vec4<f32>(world, 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.local_pos = in.quad_pos;
    out.radius_px = radius;
    return out;
}

// A 3D chart's picked ring (#132): around the marker's projected position
// in the frame target, over anything in front of it (the live slot has no
// depth, #49 D4).

// The mapped ring's vertex around the marker at `center_ndc`.
fn mapped_ring_vertex(in: VsMappedIn, inst: u32, valid: bool, center_ndc: vec2<f32>) -> VsPickRingOut {
    let tf = transform;
    if (!valid || !marker_kept(tf, center_ndc)) {
        var masked: VsPickRingOut;
        masked.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return masked;
    }
    let resolved = resolve_mapped_style(in.style_index, inst, in.color_value, in.size_value);
    if (resolved.radius_px < 0.0) {
        var hidden: VsPickRingOut;
        hidden.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return hidden;
    }
    // The ring entries use style.cap_half_px as radius_extra_px. The
    // errorbar shader is not involved in this pipeline, so the slot is local
    // to this decoration entry.
    // The mapped marker's own stroke: a slot may widen it or outline a
    // filled shape; otherwise the ring style's.
    let outlined = (resolved.flags & MARKER_OUTLINED) != 0u || (style.primitive_flags & RING_OUTLINED) != 0u;
    let radius = max(ring_marker_extent_px(resolved.shape_id, resolved.radius_px, resolved.half, outlined, inst) + style.cap_half_px, 0.0);
    let half_px = radius + max(style.line_width_px, 0.0) * 0.5 + QUAD_MARGIN_PX;
    let world = center_ndc + in.quad_pos * (half_px * transform.pixel_to_ndc);

    var out: VsPickRingOut;
    out.pos = vec4<f32>(world, 0.0, 1.0);
    out.polar_px = polar_clip_offset(tf, out.pos.xy);
    out.polar_limits = polar_clip_limits(tf);
    out.polar_sector = polar_clip_sector(tf);
    out.local_pos = in.quad_pos;
    out.radius_px = radius;
    return out;
}

// The picked point ring's coverage of the stroke around the marker, in the
// ring's colour; outside the polar clip and off the stroke it discards.
fn pick_ring_fragment(in: VsPickRingOut) -> vec4<f32> {
    if (!polar_fragment_visible(in.polar_px, in.polar_limits, in.polar_sector)) {
        discard;
    }
    let radius = max(in.radius_px, 0.0);
    let stroke = max(style.line_width_px, 0.5);
    let half_px = radius + stroke * 0.5 + QUAD_MARGIN_PX;
    let d = abs(length(in.local_pos * half_px) - radius) - stroke * 0.5;
    let aa = max(fwidth(d), 0.5);
    let alpha = 1.0 - smoothstep(-aa, aa, d);
    if (alpha <= 0.0) {
        discard;
    }
    return style.color_premul * alpha;
}

// Sketch varyings. The fragment stage must not read `transform` (the shared
// transform bind group is vertex-only), so the vertex stage forwards the
// resolved per-marker seed and the clamped wobble amplitude as flat values.
struct VsSketchOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    // Global sketch seed + instance index — per-point shape variation.
    @location(1) @interpolate(flat) seed_inst: u32,
    // Contour wobble amplitude in px: min(amplitude·0.5, radius·0.35).
    @location(2) @interpolate(flat) wobble_px: f32,
    @location(3) polar_px: vec2<f32>,
    @location(4) @interpolate(flat) polar_limits: vec4<f32>,
    @location(5) @interpolate(flat) polar_sector: vec4<f32>,
};

// Same data→NDC placement as vs_main, with the quad grown by the wobble
// amplitude so the perturbed contour (and its stroke + AA feather) never
// clips at the quad edge. fs_sketch reconstructs pixel coordinates with the
// same expanded scale.

// The sketch marker's contour is `sketch_marker_distance`'s: the precise
// shape perturbed by angle-parameterized noise, seeded per marker.

// ────────────── constellation mode ───────────
//   - The ring's POSITION ANGLE encodes the series: the existing
//     ScatterShape SSoT maps to a tilt (see cons_ring_angle) — no new
//     per-series fields.
//   - The planet surface samples a baked procedural atlas (2×2 archetypes,
//     picked per point); shading is sphere lambert + limb darkening.
//   - The series point_color appears ONLY as a thin atmospheric rim glow,
//     like the line ribbon: bodies stay physical, identity stays visible.
// Blending is premultiplied alpha (planets occlude the star field), unlike
// the additive line passes.

@group(2) @binding(0) var cons_psf_tex: texture_2d<f32>; // R=core, G=halo
@group(2) @binding(1) var cons_lut_tex: texture_2d<f32>; // 256x1 blackbody
@group(2) @binding(2) var cons_samp: sampler;
@group(2) @binding(3) var cons_planet_atlas: texture_2d<f32>;
@group(2) @binding(4) var cons_ring_tex: texture_2d<f32>;

struct VsConstellationStarOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec3<f32>,
    @location(2) brightness: f32,
    @location(3) polar_px: vec2<f32>,
    @location(4) @interpolate(flat) polar_limits: vec4<f32>,
    @location(5) @interpolate(flat) polar_sector: vec4<f32>,
};

struct VsPlanetOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) @interpolate(flat) seed_inst: u32,
    // Atmospheric rim-glow strength (MilkywayOptions.planet_rim) —
    // forwarded by the vertex stage; the transform group is vertex-only.
    @location(2) @interpolate(flat) rim_gain: f32,
    @location(3) polar_px: vec2<f32>,
    @location(4) @interpolate(flat) polar_limits: vec4<f32>,
    @location(5) @interpolate(flat) polar_sector: vec4<f32>,
};

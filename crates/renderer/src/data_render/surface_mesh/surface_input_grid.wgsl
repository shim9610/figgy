// ── Surface input: the heatmap grid as a mesh (group 2 and group 3) ─────────
//
// A heatmap on a 3D chart draws as a surface over its sample lattice: one
// instance per quad between four neighbouring samples, six vertices, no
// vertex buffers. Each vertex reads its sample's x, y and height from the
// pool through the field group 2 (`field_grid.wgsl`), the same table the
// flat heatmap reads, so the surface and the heatmap of one grid sample the
// same values. Nothing is stored per sample: positions, colours and, for a
// lit material, normals are computed here on every draw (rule 1, rule 2).
//
// The surface's look is `SurfaceParams` (`surface_params.wgsl`); the entries
// are `surface_entry.wgsl`'s, over the hooks defined at the end of this
// fragment.

/// The lattice size: samples along x and along y.
fn surface_samples() -> vec2<u32> {
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    return vec2<u32>(
        select(field.cols, field.rows, columns_are_y),
        select(field.rows, field.cols, columns_are_y),
    );
}

/// Quads along x and y between the samples.
fn surface_quads() -> vec2<u32> {
    let n = surface_samples();
    return vec2<u32>(max(n.x, 1u) - 1u, max(n.y, 1u) - 1u);
}

/// The grid address `(c, r)` of the sample `(i, j)` along x and y.
fn surface_cell(ij: vec2<u32>) -> vec2<u32> {
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    return vec2<u32>(select(ij.x, ij.y, columns_are_y), select(ij.y, ij.x, columns_are_y));
}

/// The height sample at `(i, j)`.
fn surface_height(ij: vec2<u32>) -> GridValue {
    let cr = surface_cell(ij);
    return grid_value(cr.x, cr.y);
}

/// The colour sample at `(i, j)`: the colour grid's when the series has
/// one, else the height.
fn surface_color_value(ij: vec2<u32>) -> GridValue {
    if (!surface_flag(SURFACE_COLOR_GRID)) {
        return surface_height(ij);
    }
    let cr = surface_cell(ij);
    var out: GridValue;
    out.pair = vec2<f32>(0.0, 0.0);
    out.valid = false;
    if (cr.x >= field.cols) {
        return out;
    }
    let column = grid[surface.color_base + cr.x];
    if (cr.y >= column.len) {
        return out;
    }
    out.pair = pool_pair(column.base, cr.y);
    out.valid = true;
    return out;
}

/// Box point of sample `(i, j)` and whether it can be placed: its x, y
/// and height finite.
struct SurfacePoint {
    t: vec3<f32>,
    valid: bool,
};

fn surface_point(ij: vec2<u32>) -> SurfacePoint {
    var out: SurfacePoint;
    let n = surface_samples();
    let x = view3d_axis_t(sample_point_pair(field.x_base, field_pool_lanes(field.x_base), field.x_len, ij.x), 0u);
    let y = view3d_axis_t(sample_point_pair(field.y_base, field_pool_lanes(field.y_base), field.y_len, ij.y), 1u);
    let h = surface_height(ij);
    let z = view3d_z_t(h.pair);
    out.t = vec3<f32>(x, y, z);
    out.valid = ij.x < n.x && ij.y < n.y && h.valid && vec2_f32_is_finite(h.pair)
        && f32_is_finite(x) && f32_is_finite(y) && f32_is_finite(z);
    return out;
}

/// The box-space normal at sample `(i, j)` from central differences of its
/// neighbours (one-sided at the lattice's edges): a shading value computed
/// on every draw, never stored.
fn surface_normal(ij: vec2<u32>) -> vec3<f32> {
    let n = surface_samples();
    let i0 = max(ij.x, 1u) - 1u;
    let i1 = min(ij.x + 1u, n.x - 1u);
    let j0 = max(ij.y, 1u) - 1u;
    let j1 = min(ij.y + 1u, n.y - 1u);
    let a = surface_point(vec2<u32>(i0, ij.y));
    let b = surface_point(vec2<u32>(i1, ij.y));
    let c = surface_point(vec2<u32>(ij.x, j0));
    let d = surface_point(vec2<u32>(ij.x, j1));
    if (!a.valid || !b.valid || !c.valid || !d.valid) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }
    let du = box_space_point(b.t) - box_space_point(a.t);
    let dv = box_space_point(d.t) - box_space_point(c.t);
    let nrm = cross(du, dv);
    let len = length(nrm);
    if (len <= 0.0 || !f32_is_finite(len)) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }
    return nrm / len;
}

/// The six corners of a quad as sample offsets: two triangles.
fn surface_corner(vertex: u32) -> vec2<u32> {
    var corners = array<vec2<u32>, 6>(
        vec2<u32>(0u, 0u),
        vec2<u32>(1u, 0u),
        vec2<u32>(0u, 1u),
        vec2<u32>(1u, 0u),
        vec2<u32>(1u, 1u),
        vec2<u32>(0u, 1u),
    );
    return corners[vertex];
}

/// One vertex of the mesh: its quad, its corner as the in-quad position
/// `frac` (`(x, y, 0)`, each 0 or 1), its box point and normal. `valid` is
/// false when any of the quad's four samples cannot be placed: the quad's
/// two triangles are dropped, as a NaN breaks a line.
struct SurfaceVertex {
    quad: vec2<u32>,
    frac: vec3<f32>,
    t: vec3<f32>,
    normal: vec3<f32>,
    valid: bool,
    /// The picked patch's sample, which `vs_selected` passes on.
    picked: vec2<u32>,
};

fn surface_vertex(quad_index: u32, vertex: u32) -> SurfaceVertex {
    var out: SurfaceVertex;
    let q = surface_quads();
    out.valid = false;
    if (q.x == 0u || q.y == 0u) {
        return out;
    }
    out.quad = vec2<u32>(quad_index % q.x, quad_index / q.x);
    let corner = surface_corner(vertex);
    out.frac = vec3<f32>(vec2<f32>(corner), 0.0);
    if (out.quad.y >= q.y) {
        return out;
    }
    let base = out.quad;
    let p00 = surface_point(base);
    let p10 = surface_point(base + vec2<u32>(1u, 0u));
    let p01 = surface_point(base + vec2<u32>(0u, 1u));
    let p11 = surface_point(base + vec2<u32>(1u, 1u));
    if (!p00.valid || !p10.valid || !p01.valid || !p11.valid) {
        return out;
    }
    let here = surface_point(base + corner);
    out.t = here.t;
    out.normal = vec3<f32>(0.0, 0.0, 1.0);
    if (surface_flag(SURFACE_LIT)) {
        out.normal = surface_normal(base + corner);
    }
    out.valid = true;
    return out;
}

/// The premultiplied fill colour at in-quad position `frac` (`(x, y, 0)`)
/// of `quad`: the heatmap's own `field_fill_color`, bilinear for
/// interpolated shading and the quad's mean for flat shading (matplotlib's
/// `plot_surface`).
fn surface_fill_color(quad: vec2<u32>, frac: vec3<f32>) -> vec4<f32> {
    let f = clamp(frac.xy, vec2<f32>(0.0), vec2<f32>(1.0));
    let z00 = surface_color_value(quad);
    let z10 = surface_color_value(quad + vec2<u32>(1u, 0u));
    let z01 = surface_color_value(quad + vec2<u32>(0u, 1u));
    let z11 = surface_color_value(quad + vec2<u32>(1u, 1u));
    if (field_flag(FIELD_INTERPOLATED)) {
        return field_fill_color(z00, z10, z01, z11, f.x, f.y, style.color_premul);
    }
    var mean: GridValue;
    mean.valid = z00.valid && z10.valid && z01.valid && z11.valid;
    mean.pair = scale_grid_pair(
        add_grid_pairs(add_grid_pairs(z00.pair, z10.pair), add_grid_pairs(z01.pair, z11.pair)),
        0.25,
    );
    return field_fill_color(mean, mean, mean, mean, 0.0, 0.0, style.color_premul);
}

// ── The entries' hooks for a grid ───────────────────────────────────────────

/// Distance in pixels from the fragment to the nearest edge of its quad:
/// constant wireframe width on screen at every scale.
fn surface_edge_px(in: SurfaceOut) -> f32 {
    let fw = max(fwidth(in.frac.xy), vec2<f32>(1e-6));
    return min(
        min(in.frac.x, 1.0 - in.frac.x) / fw.x,
        min(in.frac.y, 1.0 - in.frac.y) / fw.y,
    );
}

/// The ID pick: the series, kind 0 and the grid sample nearest the fragment
/// inside its quad, the sample whose patch the pixel shows.
fn surface_pick_ids(in: SurfaceOut) -> vec4<u32> {
    let near = in.quad + vec2<u32>(round(clamp(in.frac.xy, vec2<f32>(0.0), vec2<f32>(1.0))));
    let cr = surface_cell(near);
    return vec4<u32>(surface.pick_id, 0u, cr.x, cr.y);
}

/// The picked sample's address in lattice (i, j) order.
fn surface_picked_ij() -> vec2<u32> {
    let picked = vec2<u32>(surface.picked_c, surface.picked_r);
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    return vec2<u32>(select(picked.x, picked.y, columns_are_y), select(picked.y, picked.x, columns_are_y));
}

/// The picked sample's patch: the halves of the up to four quads around it
/// nearest the sample, instance `k` the quad at offset `(k % 2, k / 2)` left
/// and below of it. A highlight (#651, the style marked
/// `SELECTION_ROWS_SHAPE`) draws the patch of row `rows[k / 4]` of its row
/// set, at `(row % x_cells, row / x_cells)` (`x_cells` in `style.dash_len`),
/// with instance `k % 4` of it.
fn surface_selected_vertex(k: u32, vertex: u32) -> SurfaceVertex {
    var none: SurfaceVertex;
    none.valid = false;
    var ij = vec2<u32>(0u);
    var part = k;
    if (style.shape_id == SELECTION_ROWS_SHAPE) {
        let x_cells = style.dash_len;
        if (x_cells == 0u) {
            return none;
        }
        let row = bitcast<u32>(field_pool[bitcast<u32>(style.cap_half_px) + k / 4u]);
        ij = vec2<u32>(row % x_cells, row / x_cells);
        part = k % 4u;
    } else {
        if (surface.picked_c == SURFACE_NO_PICK) {
            return none;
        }
        ij = surface_picked_ij();
    }
    let offset = vec2<u32>(part % 2u, part / 2u);
    if (ij.x + offset.x == 0u || ij.y + offset.y == 0u) {
        return none;
    }
    let quad = ij + offset - vec2<u32>(1u);
    let q = surface_quads();
    if (quad.x >= q.x || quad.y >= q.y) {
        return none;
    }
    var v = surface_vertex(quad.x + quad.y * q.x, vertex);
    v.picked = ij;
    return v;
}

/// Whether the fragment lies in the patch (the half of its quad nearest the
/// picked sample, in quad fractions) and its distance in pixels to the
/// patch's border.
fn surface_patch(in: SurfaceOut) -> SurfacePatch {
    var out: SurfacePatch;
    let corner = vec2<f32>(in.picked) - vec2<f32>(in.quad);
    let d = abs(in.frac.xy - corner);
    let fw = max(fwidth(in.frac.xy), vec2<f32>(1e-6));
    out.inside = d.x <= 0.5 && d.y <= 0.5;
    out.edge_px = min((0.5 - d.x) / fw.x, (0.5 - d.y) / fw.y);
    return out;
}

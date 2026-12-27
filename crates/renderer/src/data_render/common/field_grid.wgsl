// ── Field grid sampling (group 2) ───────────────────────────────────────────
//
// No textures and no vertex buffers: everything is read from storage. The pool
// is bound whole, with the coordinate columns located by `FieldParams` lane
// bases, exactly as the constellation star pass does it.

/// One constituent grid column: where it starts in the pool (as an f32 lane
/// index) and how many logical values it holds.
struct GridColumn {
    base: u32,
    len: u32,
};

/// Bit flags in `FieldParams.flags`.
const FIELD_COLUMNS_ARE_Y: u32 = 1u;
const FIELD_CENTERS: u32 = 2u;
const FIELD_INTERPOLATED: u32 = 4u;
const FIELD_BANDS: u32 = 8u;
const FIELD_LOG_Z: u32 = 16u;
const FIELD_HEXAGONAL: u32 = 32u;
const FIELD_RGB: u32 = 64u;
/// A triangle mesh (#210, SHADER_COMMON.md §5.25): `x_base` / `y_base` are
/// the vertex coordinate columns, `rows` the triangle count, and the grid
/// table holds the value column (entry 0) and the triangle index column
/// (entry 1, `u32` lanes).
const FIELD_MESH: u32 = 128u;
/// With `FIELD_MESH`: the values are one per triangle, painted flat.
const FIELD_FACE_VALUES: u32 = 256u;
/// The cells are turned 45° (#663): `field_lookup` maps a chart point
/// `(x, d)` to `(x − d/2, x + d/2)` and both lookup coordinates are read on
/// the x axis (`field_y_axis`).
const FIELD_DIAGONAL: u32 = 512u;
/// The heat map draws cell borders, gaps or outlined cells (#827):
/// `FieldParams.cell` and `cell_px` describe them (`field_cell_style`).
const FIELD_CELL_STYLE: u32 = 1024u;

/// Everything the field needs that is not already in `Transform` / `Style`.
///
/// `z_min` / `z_max` arrive **already log-transformed** when `FIELD_LOG_Z` is
/// set: the colourbar's bounds are f64 on the host, so taking their logarithm
/// there keeps the precision that doing it here would lose. Both are `(hi, lo)`
/// f32 pairs, the pool's own representation.
///
/// CPU twin: `data_render/field.rs::FieldParamsGpu` (`#[repr(C)]`, 80 B).
struct FieldParams {
    x_base: u32,
    y_base: u32,
    x_len: u32,
    y_len: u32,
    cols: u32,
    rows: u32,
    level_count: u32,
    stop_count: u32,
    flags: u32,
    opacity: f32,
    /// Contour stroke width in pixels, already multiplied by the render scale.
    /// Read by `fs_contour`; the fill ignores it.
    line_width_px: f32,
    /// Entries in `level_colors`. A level past the end takes the last one.
    level_color_count: u32,
    z_min: vec2<f32>,
    z_max: vec2<f32>,
    /// An image's (`FIELD_RGB`, #139, #662) channel layout: channel `k`'s
    /// table is `k · image.x` entries into `grid`, `image.z` channels are
    /// drawn, and `image.w` is 1 where every channel must have a value (an
    /// RGB image) and 0 where a missing value adds nothing (a channel
    /// image). Their windows are in `levels`, their colours and gammas in
    /// `level_colors` (`field_image_color`).
    /// `image.y` of a hexagonal grid (#692): the lattice check's verdict,
    /// written on the GPU before the grid is drawn (`hex_lattice_check.wgsl`):
    /// 0 for uniform coordinate columns, non-zero for a lattice that draws
    /// and picks nothing.
    image: vec4<u32>,
    /// With `FIELD_CELL_STYLE` (#827): `(first, gaps along x, gaps along y,
    /// outlined cells)`. The grid table holds, from entry `first`, the gap
    /// indices along x, then along y (each in `base`, its own width in
    /// render pixels as f32 bits in `len`, #922), then the outlined cells
    /// (`base` = x index, `len` = y index); each list strictly increasing,
    /// so a fragment binary-searches it.
    cell: vec4<u32>,
    /// `(border width, widest gap, outline width, 0)` in render pixels.
    cell_px: vec4<f32>,
    /// The border's and the outline's colours, premultiplied.
    border_color: vec4<f32>,
    outline_color: vec4<f32>,
};

@group(2) @binding(0) var<storage, read> field_pool: array<f32>;
@group(2) @binding(1) var<storage, read> grid: array<GridColumn>;
@group(2) @binding(2) var<storage, read> levels: array<f32>;
/// The first `max(field.stop_count, 1)` entries are colourmap stops or the
/// required empty-table padding. The remaining entries preserve one record per
/// declared contour level. Each 32-record block starts with its finite keys,
/// sorted by x; y is the original declaration index as a normal numeric f32.
/// Non-finite slots are zero padding and binding 6 carries the searchable prefix
/// length. Binding 2 remains the positional SSoT.
@group(2) @binding(3) var<storage, read> stops: array<vec4<f32>>;
@group(2) @binding(4) var<uniform> field: FieldParams;
/// Per-level contour stroke colour, **premultiplied**. One entry per level; the
/// fill never reads it.
@group(2) @binding(5) var<storage, read> level_colors: array<vec4<f32>>;

fn field_flag(bit: u32) -> bool {
    return (field.flags & bit) != 0u;
}

/// The axis the y coordinate column is read on: y (1), or x (0) for a
/// diagonal field, whose two coordinate columns are positions on x (#663).
fn field_y_axis() -> u32 {
    return select(1u, 0u, field_flag(FIELD_DIAGONAL));
}

/// Value `i` of the column at lane base `base`, in the layout its header
/// names (`column_lanes.wgsl`, #630).
fn pool_pair(base: u32, i: u32) -> vec2<f32> {
    return pool_pair_in(base, field_pool_lanes(base), i);
}

/// `pool_pair` with the column's lane words already read, so a caller that
/// reads many values of one column reads its header once.
fn pool_pair_in(base: u32, lanes: u32, i: u32) -> vec2<f32> {
    let j = column_value_word(base, lanes, i);
    return column_value(lanes, field_pool[j], field_pool[j + 1u]);
}

/// The lane words of the column at lane base `base`, from its header.
fn field_pool_lanes(base: u32) -> u32 {
    return bitcast<u32>(field_pool[column_header_word(base)]);
}

/// `axis_pair_to_t` for whichever axis: 0 = x, 1 = y.
///
/// One call site of `axis_pair_to_t`, its arguments chosen per axis, so a
/// compiler that inlines it (Chromium's SwiftShader, lavapipe) does so once
/// per `axis_t` rather than once per axis (#465): the full set's scale and
/// cut code is the largest part of every field entry.
fn axis_t(pair: vec2<f32>, axis: u32) -> f32 {
    let on_x = axis == 0u;
    // The axis picks its log flag by a branch: a log flag never passes
    // through `select` (SHADER_COMMON §3.1).
    var is_log = transform.scale_log.y;
    if (on_x) {
        is_log = transform.scale_log.x;
    }
    return axis_pair_to_t(
        pair,
        select(transform.data_min.y, transform.data_min.x, on_x),
        select(transform.data_max.y, transform.data_max.x, on_x),
        select(transform.data_min_lo.y, transform.data_min_lo.x, on_x),
        select(transform.data_max_lo.y, transform.data_max_lo.x, on_x),
        is_log,
        select(transform.scale_prob.y, transform.scale_prob.x, on_x),
        select(transform.data_to_panel_scale.y, transform.data_to_panel_scale.x, on_x),
        select(transform.data_to_panel_offset.y, transform.data_to_panel_offset.x, on_x),
        cuts_of(transform.breaks, transform.break_info, axis),
    );
}

/// Cell boundary `k` along one axis, in pool `(hi, lo)` pair form.
///
/// `Edges`: boundary k *is* coordinate k. `Centers`: boundary k is the midpoint
/// of coordinates k-1 and k, with the two outer boundaries mirrored out by the
/// adjacent half-cell. With one coordinate every boundary collapses onto it.
fn cell_edge_pair(base: u32, lanes: u32, n: u32, k: u32) -> vec2<f32> {
    if (!field_flag(FIELD_CENTERS)) {
        return pool_pair_in(base, lanes, k);
    }
    if (k == 0u) {
        let c0 = pool_pair_in(base, lanes, 0u);
        let c1 = pool_pair_in(base, lanes, min(1u, n - 1u));
        return add_grid_pairs(c0, scale_grid_pair(subtract_grid_pairs(c0, c1), 0.5));
    }
    if (k >= n) {
        let last = pool_pair_in(base, lanes, n - 1u);
        let prev = pool_pair_in(base, lanes, max(n, 2u) - 2u);
        return add_grid_pairs(last, scale_grid_pair(subtract_grid_pairs(last, prev), 0.5));
    }
    return midpoint_grid_pair(pool_pair_in(base, lanes, k - 1u), pool_pair_in(base, lanes, k));
}

/// Sample point `i` along one axis — where a z value sits, as opposed to where
/// its cell ends. `Centers` samples are the coordinates themselves; `Edges`
/// samples sit at the middle of each cell.
fn sample_point_pair(base: u32, lanes: u32, n: u32, i: u32) -> vec2<f32> {
    if (field_flag(FIELD_CENTERS)) {
        return pool_pair_in(base, lanes, i);
    }
    return midpoint_grid_pair(pool_pair_in(base, lanes, i), pool_pair_in(base, lanes, min(i + 1u, n - 1u)));
}

/// Which lattice a lookup walks.
///
/// Two different questions share one binary search. The **fill** asks about the
/// quads it draws, which follow `Shading`: cell-to-cell when flat, point-to-point
/// when interpolated. A **contour** always asks about the sample points, because
/// that is where z lives — an isoline does not move because the fill decided to
/// draw flat cells.
const LATTICE_QUADS: u32 = 0u;
const LATTICE_SAMPLES: u32 = 1u;

fn lattice_is_samples(lattice: u32) -> bool {
    return lattice == LATTICE_SAMPLES || field_flag(FIELD_INTERPOLATED);
}

/// Boundary `k` of one lattice along one axis. The lattice picks the pair
/// and one `axis_t` places it, for the reason `axis_t` gives (#465).
fn boundary_t(base: u32, lanes: u32, n: u32, k: u32, axis: u32, lattice: u32) -> f32 {
    var pair: vec2<f32>;
    if (lattice_is_samples(lattice)) {
        pair = sample_point_pair(base, lanes, n, k);
    } else {
        pair = cell_edge_pair(base, lanes, n, k);
    }
    return axis_t(pair, axis);
}

/// Quads along one axis: one per cell on the quad lattice, one per gap between
/// sample points on the sample lattice.
fn quad_count(cells: u32, lattice: u32) -> u32 {
    if (lattice_is_samples(lattice)) {
        return max(cells, 1u) - 1u;
    }
    return cells;
}

/// Where a fragment landed along one axis.
struct CellHit {
    /// Quad index along this axis. Meaningless unless `hit`.
    index: u32,
    /// Position inside that quad, 0 at its low boundary, 1 at its high one.
    frac: f32,
    hit: bool,
    /// The quad's boundaries in axis `t`, `boundary_t` of `index` and of
    /// `index + 1`, so a caller that needs the quad's span reads them here
    /// instead of transforming both boundaries again.
    lo_t: f32,
    hi_t: f32,
};

/// Which quad along one axis contains `t`, and where inside it.
///
/// Boundaries are monotone in `t` but may descend (inverted axis), so the
/// direction is read off the two ends rather than assumed. The loop is
/// `O(log count)` — it stops as soon as the bracket is one wide. The
/// bracket's two boundaries are kept as it shrinks, so each boundary is
/// transformed once: a software GPU compiler pays for every inlined
/// `boundary_t`.
///
/// The search is `locate_begin`, `locate_step` and `locate_end`. A caller
/// that already loops (the polar foot-point walk, `contour_foot_advance`)
/// takes one `locate_step` per iteration of its own loop instead of calling
/// this: a loop nested in a loop made Chromium's SwiftShader compile the
/// contour entries for seconds to minutes.
fn locate(base: u32, n: u32, count: u32, axis: u32, t: f32, lattice: u32) -> CellHit {
    var search = locate_begin(base, n, count, axis, t, lattice);
    // Each step strictly shrinks the unsigned bracket, so a u32 count takes
    // at most 32 halvings. Keep the loop dynamic: nested fixed-trip searches
    // can make software GPU compilers expand contour projection excessively.
    while (locate_searching(search)) {
        search = locate_step(base, n, axis, lattice, search);
    }
    return locate_end(search);
}

/// A binary search for `t` along one axis, between `locate_begin` and
/// `locate_end`.
struct CellSearch {
    lo: u32,
    hi: u32,
    /// `boundary_t` at `lo` and at `hi`.
    a: f32,
    b: f32,
    t: f32,
    /// The searched column's lane words, read from its header once in
    /// `locate_begin` (#630).
    lanes: u32,
    ascending: bool,
    /// False once the search has missed: `t` outside the axis, or a
    /// boundary that is not finite. `locate_end` then reports no hit.
    valid: bool,
};

/// The whole axis as the bracket, or a miss.
fn locate_begin(base: u32, n: u32, count: u32, axis: u32, t: f32, lattice: u32) -> CellSearch {
    var out: CellSearch;
    out.lo = 0u;
    out.hi = 0u;
    out.a = 0.0;
    out.b = 0.0;
    out.t = t;
    out.lanes = 0u;
    out.ascending = true;
    out.valid = false;
    if (count == 0u || n == 0u || !f32_is_finite(t)) {
        return out;
    }
    let lanes = field_pool_lanes(base);
    out.lanes = lanes;
    let first = boundary_t(base, lanes, n, 0u, axis, lattice);
    let last = boundary_t(base, lanes, n, count, axis, lattice);
    if (!f32_is_finite(first) || !f32_is_finite(last)) {
        return out;
    }
    if (t < min(first, last) || t > max(first, last)) {
        return out;
    }
    out.ascending = last >= first;
    out.hi = count;
    out.a = first;
    out.b = last;
    out.valid = true;
    return out;
}

/// Whether `locate_step` has a halving left to take.
fn locate_searching(search: CellSearch) -> bool {
    return search.valid && search.hi - search.lo > 1u;
}

/// One halving of the bracket.
fn locate_step(base: u32, n: u32, axis: u32, lattice: u32, search: CellSearch) -> CellSearch {
    var out = search;
    let mid = search.lo + (search.hi - search.lo) / 2u;
    let tm = boundary_t(base, search.lanes, n, mid, axis, lattice);
    if (!f32_is_finite(tm)) {
        out.valid = false;
        return out;
    }
    let before = select(tm > search.t, tm <= search.t, search.ascending);
    if (before) {
        out.lo = mid;
        out.a = tm;
    } else {
        out.hi = mid;
        out.b = tm;
    }
    return out;
}

/// The quad a finished search found, and where inside it `t` is.
fn locate_end(search: CellSearch) -> CellHit {
    var out: CellHit;
    out.index = 0u;
    out.frac = 0.0;
    out.hit = false;
    out.lo_t = 0.0;
    out.hi_t = 0.0;
    if (!search.valid) {
        return out;
    }
    // The bracket is one wide: `hi` is `lo + 1`.
    let a = search.a;
    let b = search.b;
    let span = grid_rounded_subtract(b, a);
    if (!f32_is_finite(a) || !f32_is_finite(b) || !f32_is_finite(span)) {
        return out;
    }
    out.index = search.lo;
    out.lo_t = a;
    out.hi_t = b;
    // A zero-width quad (a lone centre) has no inside; treat it as its start.
    var frac = 0.0;
    if (span != 0.0) {
        frac = grid_rounded_subtract(search.t, a) / span;
        if (!f32_is_finite(frac)) {
            return out;
        }
    }
    out.frac = clamp(frac, 0.0, 1.0);
    out.hit = true;
    return out;
}

// ── Hexagonal lattice (FIELD_HEXAGONAL, #134) ───────────────────────────────
//
// `GridLayout::Hexagonal`: `n` columns by `m` rows of flat-topped hexagons,
// the cell of column `c`, row `r` centred at `(x[c], y[r] + (c & 1) · py / 2)`
// with the uniform pitches `px = x[1] − x[0]`, `py = y[1] − y[0]` (checked
// on the GPU when the grid is prepared, `field.image.y` holding the verdict:
// a non-uniform lattice paints and picks nothing). A hexagon is the Voronoi
// cell of its centre in the lattice's own metric: the regular hexagon scaled to the two pitches, the
// metric hexbin binning uses (#259). On a lattice regular in data units
// (`px = √3 / 2 · py`) it is the data metric up to a uniform scale, so the
// cell is the host's bin whatever the axes' pixel scales; on any other
// lattice the cells are stretched hexagons, never slabs: a fragment
// belongs to the nearest centre among the column nearest its x, the row
// nearest its y in that column, and that cell's six neighbours. The
// candidates past the lattice's edge are kept as rivals and never answer,
// so a border cell is a whole hexagon and outside it nothing is painted.
// Nothing per cell is stored: the fill, the cell pick and the selection
// outline all call `hex_cell`.

/// Where a fragment landed on the hexagonal lattice: the column and row
/// (as signed indices so a rival past the edge can be named) and whether
/// they are inside the grid.
struct HexHit {
    column: i32,
    row: i32,
    hit: bool,
};

/// The lattice's origin and pitches in axis fractions: `(x[0], y[0], px, py)`.
fn hex_lattice() -> vec4<f32> {
    let x_lanes = field_pool_lanes(field.x_base);
    let y_lanes = field_pool_lanes(field.y_base);
    let x0 = axis_t(pool_pair_in(field.x_base, x_lanes, 0u), 0u);
    let x1 = axis_t(pool_pair_in(field.x_base, x_lanes, min(1u, max(field.x_len, 1u) - 1u)), 0u);
    let y0 = axis_t(pool_pair_in(field.y_base, y_lanes, 0u), 1u);
    let y1 = axis_t(pool_pair_in(field.y_base, y_lanes, min(1u, max(field.y_len, 1u) - 1u)), 1u);
    return vec4<f32>(x0, y0, x1 - x0, y1 - y0);
}

/// The centre of column `c`, row `r` in axis fractions: the odd columns are
/// raised by half the row pitch.
fn hex_center_t(l: vec4<f32>, c: i32, r: i32) -> vec2<f32> {
    return vec2<f32>(l.x + f32(c) * l.z, l.y + f32(r) * l.w + f32(c & 1) * l.w * 0.5);
}

/// Lattice units per axis fraction: the column pitch is 1.5 and the row
/// pitch √3, the pitches of the regular hexagon of unit side, so distances
/// in these units choose the nearest centre of a regular lattice.
fn hex_metric(l: vec4<f32>) -> vec2<f32> {
    return vec2<f32>(1.5 / l.z, 1.7320508 / l.w);
}

/// The lattice-metric offset from `a` to `b`, both axis fractions.
fn hex_lattice_offset(l: vec4<f32>, a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return (b - a) * hex_metric(l);
}

/// The six neighbours of column `c`, row `r` on the flat-topped lattice
/// (`k` in 0..6): above and below in the column, and the two cells of each
/// adjacent column that meet it, which sit one row lower when this column
/// is even and level or one higher when it is raised.
fn hex_neighbor(c: i32, r: i32, k: u32) -> vec2<i32> {
    let raised = c & 1;
    switch k {
        case 0u: { return vec2<i32>(c, r - 1); }
        case 1u: { return vec2<i32>(c, r + 1); }
        case 2u: { return vec2<i32>(c - 1, r - 1 + raised); }
        case 3u: { return vec2<i32>(c - 1, r + raised); }
        case 4u: { return vec2<i32>(c + 1, r - 1 + raised); }
        default: { return vec2<i32>(c + 1, r + raised); }
    }
}

/// The hexagonal cell under axis fraction `t`: the nearest centre.
fn hex_cell(t: vec2<f32>) -> HexHit {
    var out: HexHit;
    out.column = 0;
    out.row = 0;
    out.hit = false;
    let l = hex_lattice();
    if (field.image.y != 0u || !vec2_f32_is_finite(l.xy) || !vec2_f32_is_finite(l.zw)
        || l.z == 0.0 || l.w == 0.0 || !vec2_f32_is_finite(t)) {
        return out;
    }
    let c0 = i32(round((t.x - l.x) / l.z));
    let r0 = i32(round((t.y - l.y - f32(c0 & 1) * l.w * 0.5) / l.w));
    var best = vec2<i32>(c0, r0);
    var best_d = hex_lattice_offset(l, t, hex_center_t(l, c0, r0));
    var best_d2 = dot(best_d, best_d);
    for (var k = 0u; k < 6u; k = k + 1u) {
        let n = hex_neighbor(c0, r0, k);
        let d = hex_lattice_offset(l, t, hex_center_t(l, n.x, n.y));
        let d2 = dot(d, d);
        if (d2 < best_d2) {
            best = n;
            best_d2 = d2;
        }
    }
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    let along_x = i32(select(field.cols, field.rows, columns_are_y));
    let along_y = i32(select(field.rows, field.cols, columns_are_y));
    out.column = best.x;
    out.row = best.y;
    out.hit = best.x >= 0 && best.x < along_x && best.y >= 0 && best.y < along_y;
    return out;
}

/// The chart-pixel distance from `t` inside hexagon (`c`, `r`) to its
/// nearest edge: the nearest of the six bisectors with its neighbours. A
/// bisector in the lattice metric runs through the two centres' midpoint
/// normal to their offset there; in axis fractions its normal is that
/// offset scaled by the squared metric, and in pixels by the fractions per
/// pixel again, so an axis drawn wide or narrow keeps the stroke
/// `width_px` across.
fn hex_edge_distance_px(t: vec2<f32>, c: i32, r: i32) -> f32 {
    let l = hex_lattice();
    let a = hex_center_t(l, c, r);
    let pixel_t = transform.pixel_to_ndc * 0.5;
    let k = hex_metric(l);
    var edge = 3.4e38;
    for (var i = 0u; i < 6u; i = i + 1u) {
        let n = hex_neighbor(c, r, i);
        let b = hex_center_t(l, n.x, n.y);
        let normal_px = (b - a) * k * k * pixel_t;
        let len = length(normal_px);
        if (len > 0.0) {
            let m = (a + b) * 0.5;
            edge = min(edge, dot((m - t) / pixel_t, normal_px) / len);
        }
    }
    return edge;
}

struct GridValue {
    pair: vec2<f32>,
    valid: bool,
};

/// The grid's z at constituent column `c`, value `r`, as a pool pair plus
/// explicit bounds validity. The pair remains zero when the address is invalid.
fn grid_value(c: u32, r: u32) -> GridValue {
    return grid_value_in(c, r, 0u);
}

/// `grid_value` read from the table `offset` entries on: an image's green
/// or blue channel (#139). The cell bounds are the lattice's, the table
/// entry the channel's.
///
/// Read directly, each value with its column's header, rather than through
/// `grid_column_in` and `grid_column_value`: the contour pick inlines its
/// cell sample in every step of its walks, and Chromium's SwiftShader took
/// about ten times as long (86 s against 9 s) to compile the full set's
/// contour pick when that sample built the two `GridColumnRef` structs.
fn grid_value_in(c: u32, r: u32, offset: u32) -> GridValue {
    var out: GridValue;
    out.pair = vec2<f32>(0.0, 0.0);
    out.valid = false;
    if (c >= field.cols) {
        return out;
    }
    let column = grid[c + offset];
    if (r >= column.len) {
        return out;
    }
    out.pair = pool_pair(column.base, r);
    out.valid = true;
    return out;
}

/// One constituent column of the grid, its header read once (#630): a
/// caller reading several values of the column, such as the two corners of
/// a bilinear cell, reads them through `grid_column_value`.
struct GridColumnRef {
    base: u32,
    len: u32,
    lanes: u32,
    valid: bool,
};

/// Constituent column `c` of the table `offset` entries on, as
/// `grid_value_in` addresses it.
fn grid_column_in(c: u32, offset: u32) -> GridColumnRef {
    var out: GridColumnRef;
    out.base = 0u;
    out.len = 0u;
    out.lanes = 0u;
    out.valid = false;
    if (c >= field.cols) {
        return out;
    }
    let column = grid[c + offset];
    out.base = column.base;
    out.len = column.len;
    out.lanes = field_pool_lanes(column.base);
    out.valid = true;
    return out;
}

/// Value `r` of `column`, as `grid_value_in` reads it.
fn grid_column_value(column: GridColumnRef, r: u32) -> GridValue {
    var out: GridValue;
    out.pair = vec2<f32>(0.0, 0.0);
    out.valid = false;
    if (!column.valid || r >= column.len) {
        return out;
    }
    out.pair = pool_pair_in(column.base, column.lanes, r);
    out.valid = true;
    return out;
}

/// Whether `v` is finite, decided from its bits.
///
/// WGSL does not guarantee IEEE NaN semantics, so `v != v` is not a NaN test —
/// a backend may lower it to an *ordered* comparison, which answers `false` for
/// NaN and lets a missing value be painted as the ramp's low end. The exponent
/// field is unambiguous: all ones means NaN or an infinity, and both are
/// unplaceable.
fn f32_is_finite(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}

fn vec2_f32_is_finite(v: vec2<f32>) -> bool {
    return f32_is_finite(v.x) && f32_is_finite(v.y);
}

/// z and its gradient at an axis-`t` point, on the **sample** lattice.
///
/// The one place a contour's geometry comes from. There is no segment list and
/// no marching-squares case table: z is a bilinear function inside each cell, so
/// its gradient is available in closed form and the isoline is `z == level`
/// exactly. A saddle is a hyperbola and needs no tie-break rule.
///
/// `dpdx`/`dpdy` are deliberately not used. Those are 2x2 quad finite
/// differences, so a quad straddling a cell boundary reports a gradient that
/// belongs to neither cell — one quad of wrong stroke width along every
/// boundary. The analytic derivative is exact within the cell.
struct ContourSample {
    hit: bool,
    z: f32,
    /// dz/dt in axis-`t` units, i.e. per unit of chart area.
    dz: vec2<f32>,
    /// The only non-zero second derivative a bilinear cell has: the cross term
    /// `d2z/dtx dty`. Both pure second derivatives are identically zero, so this
    /// one number *is* the Hessian, exactly — no finite difference involved.
    d2: f32,
    /// The cell's z range. A bilinear surface attains its extremes at the
    /// corners, so this bounds z over the whole cell and lets a level be
    /// rejected without evaluating anything.
    z_lo: f32,
    z_hi: f32,
};

fn contour_sample(t: vec2<f32>) -> ContourSample {
    let cells = locate_sample_cells(t);
    return contour_sample_cells(cells.x, cells.y);
}

/// The sample-lattice cells of chart-area `t` on both axes.
struct SampleCells {
    x: CellHit,
    y: CellHit,
};

/// `locate` on the sample lattice along x and then along y, in one flat
/// loop: an iteration begins an axis's search, halves it or ends it. One
/// call site of each search function, as the polar foot-point walk takes
/// them (`contour_foot_advance`), so a compiler that inlines them
/// (Chromium's SwiftShader, lavapipe) compiles one search, not one per axis
/// (#465). The same searches in the same order as two `locate` calls, so
/// the same cells.
fn locate_sample_cells(t: vec2<f32>) -> SampleCells {
    var out: SampleCells;
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    var axis = 0u;
    var begun = false;
    var search: CellSearch;
    loop {
        if (axis >= 2u) {
            break;
        }
        let on_x = axis == 0u;
        let base = select(field.y_base, field.x_base, on_x);
        let len = select(field.y_len, field.x_len, on_x);
        if (!begun) {
            let cells = select(select(field.rows, field.cols, columns_are_y),
                select(field.cols, field.rows, columns_are_y), on_x);
            search = locate_begin(base, len, quad_count(cells, LATTICE_SAMPLES), axis,
                select(t.y, t.x, on_x), LATTICE_SAMPLES);
            begun = true;
            continue;
        }
        if (locate_searching(search)) {
            search = locate_step(base, len, axis, LATTICE_SAMPLES, search);
            continue;
        }
        let hit = locate_end(search);
        if (on_x) {
            out.x = hit;
        } else {
            out.y = hit;
        }
        axis = axis + 1u;
        begun = false;
    }
    return out;
}

/// `contour_sample` at the sample-lattice cells `x` and `y` already
/// located: the polar foot-point walk locates them one halving at a time.
fn contour_sample_cells(x: CellHit, y: CellHit) -> ContourSample {
    var out: ContourSample;
    out.hit = false;
    out.z = 0.0;
    out.dz = vec2<f32>(0.0, 0.0);
    out.d2 = 0.0;
    out.z_lo = 0.0;
    out.z_hi = 0.0;
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    if (!x.hit || !y.hit) {
        return out;
    }
    let c = select(x.index, y.index, columns_are_y);
    let r = select(y.index, x.index, columns_are_y);
    // Four direct reads, not two `GridColumnRef`s (see `grid_value_in`).
    let p00 = grid_value(c, r);
    let p10 = grid_value(c + 1u, r);
    let p01 = grid_value(c, r + 1u);
    let p11 = grid_value(c + 1u, r + 1u);
    // One missing corner makes the whole cell unplaceable — a contour through
    // invented data is worse than a gap.
    if (!p00.valid || !p10.valid || !p01.valid || !p11.valid) {
        return out;
    }
    // Bounds validity and stored-value finiteness are separate facts. Inspect
    // both pair lanes by bits before arithmetic so actual NaN/Infinity remains
    // a contour gap on backends that do not preserve IEEE NaN comparisons.
    if (!vec2_f32_is_finite(p00.pair) || !vec2_f32_is_finite(p10.pair)
        || !vec2_f32_is_finite(p01.pair) || !vec2_f32_is_finite(p11.pair)) {
        return out;
    }
    let z00 = p00.pair.x + p00.pair.y;
    let z10 = p10.pair.x + p10.pair.y;
    let z01 = p01.pair.x + p01.pair.y;
    let z11 = p11.pair.x + p11.pair.y;
    if (!f32_is_finite(z00) || !f32_is_finite(z10)
        || !f32_is_finite(z01) || !f32_is_finite(z11)) {
        return out;
    }
    let z_lo = min(min(z00, z10), min(z01, z11));
    let z_hi = max(max(z00, z10), max(z01, z11));
    // `u` runs along the constituent axis (the one the columns are laid out on),
    // `v` within a column — the same convention `grid_value(c, r)` uses.
    let u = select(x.frac, y.frac, columns_are_y);
    let v = select(y.frac, x.frac, columns_are_y);
    if (!f32_is_finite(u) || !f32_is_finite(v)) {
        return out;
    }
    let du0 = z10 - z00;
    let du1 = z11 - z01;
    let dv0 = z01 - z00;
    let dv1 = z11 - z10;
    if (!f32_is_finite(du0) || !f32_is_finite(du1)
        || !f32_is_finite(dv0) || !f32_is_finite(dv1)) {
        return out;
    }
    let low = z00 + du0 * u;
    let high = z01 + du1 * u;
    if (!f32_is_finite(low) || !f32_is_finite(high)) {
        return out;
    }
    let z_delta = high - low;
    let z = low + z_delta * v;
    let dz_du = du0 * (1.0 - v) + du1 * v;
    let dz_dv = dv0 * (1.0 - u) + dv1 * u;
    let d2_num = du1 - du0;
    if (!f32_is_finite(z_delta) || !f32_is_finite(z)
        || !f32_is_finite(dz_du) || !f32_is_finite(dz_dv)
        || !f32_is_finite(d2_num)) {
        return out;
    }
    // (u, v) are cell fractions; the chain rule needs the cell's span in axis
    // `t`. The span may be negative on an inverted axis, which flips the
    // gradient's sign exactly as it should.
    let x_span = x.hi_t - x.lo_t;
    let y_span = y.hi_t - y.lo_t;
    let u_span = select(x_span, y_span, columns_are_y);
    let v_span = select(y_span, x_span, columns_are_y);
    if (!f32_is_finite(u_span) || !f32_is_finite(v_span)
        || u_span == 0.0 || v_span == 0.0) {
        // A zero-width cell (a lone coordinate) has no interior to place a
        // contour in, the same answer the fill gives it.
        return out;
    }
    let dz_dtu = dz_du / u_span;
    let dz_dtv = dz_dv / v_span;
    // The cross term is symmetric in the two axes, so it needs no orientation
    // select: swapping u and v leaves it unchanged.
    let span_product = u_span * v_span;
    if (!f32_is_finite(span_product) || span_product == 0.0) {
        return out;
    }
    let d2 = d2_num / span_product;
    let dz = select(
        vec2<f32>(dz_dtu, dz_dtv),
        vec2<f32>(dz_dtv, dz_dtu),
        columns_are_y,
    );
    if (!vec2_f32_is_finite(dz) || !f32_is_finite(d2)) {
        return out;
    }
    out.z = z;
    out.dz = dz;
    out.d2 = d2;
    out.z_lo = z_lo;
    out.z_hi = z_hi;
    out.hit = true;
    return out;
}

/// An axis-`t` gradient in **pixels**: z units per pixel on each screen axis.
///
/// `t` spans the chart area, NDC spans 2 across it, and `pixel_to_ndc` is one
/// pixel in NDC — so one pixel is `pixel_to_ndc / 2` of `t`.
fn grad_px(dz: vec2<f32>) -> vec2<f32> {
    return dz * transform.pixel_to_ndc * 0.5;
}

// ── Polar lookup (#208) ────────────────────────────────────────────────────
//
// The polar half is `field_polar_lookup`, in `field_polar.wgsl` (and its basic
// twin, #299), which splices with `polar.wgsl` (`polar_unproject`) and
// `sample_validity.wgsl` (the polar clip). The field draw, its pick and the
// contour label anchor pass all locate cells through it.

/// Where a fragment's (or a cursor's) chart-area `t` lands in the field's
/// lookup space, with the lookup `t`'s derivatives per pixel (`jac_x` is
/// `d t.x / d px`, `jac_y` is `d t.y / d px`, in the draw's pixel frame).
struct FieldLookup {
    hit: bool,
    t: vec2<f32>,
    jac_x: vec2<f32>,
    jac_y: vec2<f32>,
};

/// The cell lookup's `t` at chart-area `t` (#208). On a rectangular chart it
/// is `t` itself, one pixel being `pixel_to_ndc / 2` of it. On a polar chart
/// the point is unprojected (`polar_unproject`): outside the outer ring, in
/// the hole or outside the sector it is a miss (`polar_fragment_visible`, the
/// lines' and markers' cut); otherwise its angle value is wrapped into the
/// turn that starts at the grid's low angle boundary on `lattice` and turned
/// into axis `t`, and its radius is the radius axis `t`. So a grid no wider
/// than one turn draws each cell once, where a marker at the same angle
/// draws. The fill, the cell pick, the highlight and the contours all call
/// it, so they agree.
fn field_lookup(t: vec2<f32>, lattice: u32) -> FieldLookup {
    var out: FieldLookup;
    out.hit = true;
    out.t = t;
    out.jac_x = vec2<f32>(transform.pixel_to_ndc.x * 0.5, 0.0);
    out.jac_y = vec2<f32>(0.0, transform.pixel_to_ndc.y * 0.5);
    if (field_flag(FIELD_DIAGONAL)) {
        return field_diagonal_lookup(t, out);
    }
    if (transform.polar_angle.x < 0.5) {
        return out;
    }
    return field_polar_lookup(t, lattice, out);
}

/// The diagonal lookup (#663). The chart point's x is a position `p` and
/// its y a distance `d`, both linear (`Config::validate_diagonal_series`);
/// the cell under it is the one at x `p − d/2` and y `p + d/2`, each as x
/// axis `t`. On a linear axis that is the point's own x `t` moved by
/// `d/2` of the x range in panel units, so only `d` is unprojected. A
/// negative distance (the mirror half) is a miss. Inverted axes need no
/// case: their swapped bounds make the ranges negative.
fn field_diagonal_lookup(t: vec2<f32>, base: FieldLookup) -> FieldLookup {
    var out = base;
    let range_x = (transform.data_max.x - transform.data_min.x)
        + (transform.data_max_lo.x - transform.data_min_lo.x);
    let range_y = (transform.data_max.y - transform.data_min.y)
        + (transform.data_max_lo.y - transform.data_min_lo.y);
    let data_t = (t.y - transform.data_to_panel_offset.y) / transform.data_to_panel_scale.y;
    let d = (transform.data_min.y + transform.data_min_lo.y) + data_t * range_y;
    // `t` per unit of distance, half on each side.
    let k = 0.5 * transform.data_to_panel_scale.x / range_x;
    let half = d * k;
    out.t = vec2<f32>(t.x - half, t.x + half);
    out.hit = d >= 0.0 && f32_is_finite(out.t.x) && f32_is_finite(out.t.y);
    // One pixel along x moves both coordinates alike; along y it moves them
    // apart by the distance it adds.
    let dy = base.jac_y.y / transform.data_to_panel_scale.y * range_y * k;
    out.jac_x = vec2<f32>(base.jac_x.x, base.jac_x.x);
    out.jac_y = vec2<f32>(-dy, dy);
    return out;
}

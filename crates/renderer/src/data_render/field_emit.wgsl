// ── Field emit: heat map cells as vector marks (#792) ──────────────────────
//
// One thread per cell of a flat rectangular heat map, after the field
// module's own functions: the cell's boundaries are `boundary_t`, the ones
// the fill's lookup searches, and its colour is `field_continuous_color` of
// its own value, as `fs_main` shades a continuous fill. Interpolated
// shading, a banded fill (its lookup table is not compute-visible),
// hexagonal and polar lattices, meshes and images are refused before a
// dispatch (`vector_export/marks.rs::check_marks_series`).
//
// Cells run along x first: cell `i` of the dispatch is column `i % nx`,
// row `i / nx` in axis order, whichever axis the grid's constituents run
// along. Each record (`ChunkKind::Cells`) is the cell's rectangle in NDC
// `(x0, y0, x1, y1)`, its premultiplied colour, and `(xi, yi, nx, ny)`, so
// the writer can join equal neighbours in a row and close the seams between
// rows. A cell outside the grid's finite extent writes a zero colour.

@compute @workgroup_size(64)
fn vector_emit_field_cells(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count) {
        return;
    }
    let cell = emit_params.first + id.x;
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    let along_cells = select(field.cols, field.rows, columns_are_y);
    let across_cells = select(field.rows, field.cols, columns_are_y);
    let nx = quad_count(along_cells, LATTICE_QUADS);
    let ny = quad_count(across_cells, LATTICE_QUADS);
    let at = emit_record_vec4(id.x);
    emit_out[at + 2u] = vec4<u32>(0u, 0u, nx, ny);
    if (nx == 0u || ny == 0u || cell >= nx * ny) {
        emit_out[at] = vec4<u32>(0u);
        emit_out[at + 1u] = vec4<u32>(0u);
        return;
    }
    let xi = cell % nx;
    let yi = cell / nx;
    emit_out[at + 2u] = vec4<u32>(xi, yi, nx, ny);
    let x_lanes = field_pool_lanes(field.x_base);
    let y_lanes = field_pool_lanes(field.y_base);
    let x0 = boundary_t(field.x_base, x_lanes, field.x_len, xi, 0u, LATTICE_QUADS);
    let x1 = boundary_t(field.x_base, x_lanes, field.x_len, xi + 1u, 0u, LATTICE_QUADS);
    let y0 = boundary_t(field.y_base, y_lanes, field.y_len, yi, 1u, LATTICE_QUADS);
    let y1 = boundary_t(field.y_base, y_lanes, field.y_len, yi + 1u, 1u, LATTICE_QUADS);
    let c = select(xi, yi, columns_are_y);
    let r = select(yi, xi, columns_are_y);
    let z = grid_column_value(grid_column_in(c, 0u), r);
    var color = field_continuous_color(field_fill_value(z, z, z, z, 0.0, 0.0), style.color_premul);
    let rect = vec4<f32>(x0, y0, x1, y1) * 2.0 - vec4<f32>(1.0);
    if (!f32_is_finite(rect.x) || !f32_is_finite(rect.y)
        || !f32_is_finite(rect.z) || !f32_is_finite(rect.w)) {
        color = vec4<f32>(0.0);
    }
    emit_out[at] = bitcast<vec4<u32>>(rect);
    emit_out[at + 1u] = bitcast<vec4<u32>>(color);
}

// The picked cell's outline (#792), or each cell a row set highlights
// (#651): the selection the field's highlight draw binds (`DataSelection`,
// kind matrix cell or cell rows), at group 3 binding 12.
// `fs_data_selection` paints `width - distance + 0.5` from the cell's
// edges, so the outline is the band `width` pixels inside the cell: four
// quads, one record each (`ChunkKind::Quads`), top, bottom, left, right.
@group(3) @binding(12) var<uniform> emit_cell_selection: DataSelection;

@compute @workgroup_size(64)
fn vector_emit_field_selection(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= emit_params.count * emit_params.per) {
        return;
    }
    // Record `r`, side `side` of the instance's outline.
    let r = id.x;
    let side = id.x % max(emit_params.per, 1u);
    let columns_are_y = field_flag(FIELD_COLUMNS_ARE_Y);
    let along_cells = select(field.cols, field.rows, columns_are_y);
    let across_cells = select(field.rows, field.cols, columns_are_y);
    var xi = emit_cell_selection.indices.z;
    var yi = emit_cell_selection.indices.w;
    // A highlighted row set's cell (#651): instance `i` outlines cell
    // `rows[i]`, as `y · x_cells + x` (`vs_field_selection`); a row past
    // the matrix, or a matrix without cells, writes nothing.
    if (emit_cell_selection.indices.x == DATA_SELECTION_KIND_CELL_ROWS) {
        let x_cells = emit_cell_selection.indices.z;
        let i = emit_params.first + id.x / max(emit_params.per, 1u);
        let row = bitcast<u32>(field_pool[emit_cell_selection.indices.y + i]);
        xi = select(0xffffffffu, row % max(x_cells, 1u), x_cells != 0u);
        yi = select(0xffffffffu, row / max(x_cells, 1u), x_cells != 0u);
    }
    let width_px = emit_cell_selection.metrics.x;
    let none = vec2<f32>(0.0);
    if (xi >= quad_count(along_cells, LATTICE_QUADS) || yi >= quad_count(across_cells, LATTICE_QUADS)
        || !f32_is_finite(width_px) || width_px <= 0.0) {
        emit_quad(r, none, none, none, none, vec4<f32>(0.0));
        return;
    }
    let x_lanes = field_pool_lanes(field.x_base);
    let y_lanes = field_pool_lanes(field.y_base);
    let tx0 = boundary_t(field.x_base, x_lanes, field.x_len, xi, 0u, LATTICE_QUADS);
    let tx1 = boundary_t(field.x_base, x_lanes, field.x_len, xi + 1u, 0u, LATTICE_QUADS);
    let ty0 = boundary_t(field.y_base, y_lanes, field.y_len, yi, 1u, LATTICE_QUADS);
    let ty1 = boundary_t(field.y_base, y_lanes, field.y_len, yi + 1u, 1u, LATTICE_QUADS);
    // The cell in NDC, lower corner first, and the band's width in NDC.
    let lo = vec2<f32>(min(tx0, tx1), min(ty0, ty1)) * 2.0 - vec2<f32>(1.0);
    let hi = vec2<f32>(max(tx0, tx1), max(ty0, ty1)) * 2.0 - vec2<f32>(1.0);
    let w = min(width_px * transform.pixel_to_ndc, (hi - lo) * 0.5);
    if (!vec2_f32_is_finite(lo) || !vec2_f32_is_finite(hi) || !vec2_f32_is_finite(w)) {
        emit_quad(r, none, none, none, none, vec4<f32>(0.0));
        return;
    }
    var a = lo;
    var b = hi;
    if (side == 0u) {
        a.y = hi.y - w.y;
    } else if (side == 1u) {
        b.y = lo.y + w.y;
    } else if (side == 2u) {
        a.y = lo.y + w.y;
        b.y = hi.y - w.y;
        b.x = lo.x + w.x;
    } else {
        a.y = lo.y + w.y;
        b.y = hi.y - w.y;
        a.x = hi.x - w.x;
    }
    // Strip order, as the other quad emits write them.
    emit_quad(r, a, vec2<f32>(b.x, a.y), vec2<f32>(a.x, b.y), b, emit_cell_selection.color_premul);
}

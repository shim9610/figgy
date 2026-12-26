// The field draw's, pick's and streaming's entry points (#792), spliced
// after `field_columnar.wgsl` into the field module only, so the vector
// export's field emit module (`field_emit.wgsl`) carries none of them.

/// One full-clip-space quad. `Transform` already maps the data range onto
/// NDC +/-1 across the chart area, and the caller's scissor trims it to the
/// data area, so the quad needs no data-dependent extent — the fragment stage
/// reports a miss wherever the field is not.
@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> FieldOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let ndc = corners[vid];
    var out: FieldOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.axis_t = (ndc + vec2<f32>(1.0, 1.0)) * 0.5;
    return out;
}

@fragment
fn fs_main(in: FieldOut) -> @location(0) vec4<f32> {
    let lookup = field_lookup(field_fragment_center_t(in.axis_t), LATTICE_QUADS);
    if (!lookup.hit) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let s = field_cell_sample(lookup.t);
    if (!s.hit) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    // An image (#139): its three channels are its colour.
    if (field_flag(FIELD_RGB)) {
        return field_image_color(s.c, s.r, s.fc, s.fr);
    }
    return field_fill_color(s.z00, s.z10, s.z01, s.z11, s.fc, s.fr, style.color_premul);
}

@vertex
fn vs_floor(@builtin(vertex_index) vid: u32) -> FieldOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let t = corners[vid];
    var out: FieldOut;
    out.pos = project_box(vec3<f32>(t, 0.0));
    out.axis_t = t * transform.data_to_panel_scale + transform.data_to_panel_offset;
    return out;
}

/// The floor contours: the flat contour fragment with the strokes measured
/// on screen (`contour_floor_width_scale`).
@fragment
fn fs_floor_contour(in: FieldOut) -> @location(0) vec4<f32> {
    floor_contour_on_screen = true;
    floor_dt_dx = dpdx(in.axis_t);
    floor_dt_dy = dpdy(in.axis_t);
    return contour_color(in);
}

/// The floor contours' ID pick: the series (`view3d.flags.w`, its pick
/// slot plus one, with the top bit marking a floor contour), the topmost
/// level painted at the pixel and the sample-lattice cell it lies in, as
/// the flat contour pick names it.
@fragment
fn fs_floor_contour_pick(in: FieldOut) -> @location(0) vec4<u32> {
    floor_contour_on_screen = true;
    floor_dt_dx = dpdx(in.axis_t);
    floor_dt_dy = dpdy(in.axis_t);
    let paint = contour_paint(in);
    if (paint.level == 0xffffffffu) {
        discard;
    }
    let cells = locate_sample_cells(in.axis_t);
    return vec4<u32>(u32(view3d.flags.w) | 0x80000000u, paint.level, cells.x.index,
        cells.y.index);
}

@fragment
fn fs_contour(in: FieldOut) -> @location(0) vec4<f32> {
    return contour_color(in);
}

@fragment
fn fs_contour_labelled(in: FieldOut) -> @location(0) vec4<f32> {
    let color = contour_color(in);
    // The anchor scan is paid only on pixels where a contour actually has
    // coverage, not across the field's whole rectangle.
    if (color.a > 0.0 && contour_label_gap_contains(in.axis_t)) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return color;
}

// A field series picks in two dispatches of one pass, this entry and then
// `pick_field_cell`, with the same bind groups (`gpu_data_pick.rs`). On
// Windows WARP, one entry holding both overflowed the 1 MiB default stack of
// a thread WARP creates; each half fits (#222).
//
// Contours paint over their fill. A contour within the configured pick
// tolerance therefore wins before the containing heatmap cell. A label gap
// (`fs_contour_labelled`'s test; group 3 holds the series' label placement,
// or none) paints no contour, so it picks none.
@compute @workgroup_size(1)
fn pick_field_contour() {
    let t = data_pick_query.cursor_ndc_t.zw;
    if ((data_pick_query.data.x & DATA_PICK_FLAG_CONTOUR) != 0u) {
        let contour = field_pick_contour(t);
        if (contour.valid != 0u && !contour_label_gap_contains(t)) {
            data_pick_output = contour;
            return;
        }
    }
    data_pick_output = field_pick_invalid();
}

// The second dispatch: the cell under the cursor, unless the contour entry
// already wrote a candidate.
@compute @workgroup_size(1)
fn pick_field_cell() {
    if (data_pick_output.valid != 0u) {
        return;
    }
    if ((data_pick_query.data.x & DATA_PICK_FLAG_FILL) != 0u) {
        data_pick_output = field_pick_cell(data_pick_query.cursor_ndc_t.zw);
    }
}

/// The selection overlay's vertices. A picked cell or level covers the
/// chart area with `vs_main`'s quad, instance 0. A highlighted row set
/// draws one quad per row over that row's cell, two pixels wider on every
/// side so each sample the full quad covered there is still covered; a
/// polar or diagonal cell keeps the full quad, so its cost grows with the
/// plot area times the rows.
@vertex
fn vs_field_selection(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) instance: u32,
) -> FieldSelectionOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vid];
    var out: FieldSelectionOut;
    out.pos = vec4<f32>(corner, 0.0, 1.0);
    out.axis_t = (corner + vec2<f32>(1.0, 1.0)) * 0.5;
    out.cell = data_selection.indices.zw;
    if (data_selection.indices.x != DATA_SELECTION_KIND_CELL_ROWS) {
        return out;
    }
    let x_cells = data_selection.indices.z;
    let row = bitcast<u32>(field_pool[data_selection.indices.y + instance]);
    // Outside the clip volume: a row past the matrix draws nothing.
    let hidden = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    if (x_cells == 0u) {
        out.pos = hidden;
        return out;
    }
    out.cell = vec2<u32>(row % x_cells, row / x_cells);
    // A polar cell and a diagonal one (#663) keep the full quad: neither is
    // its grid bounds on screen.
    if (transform.polar_angle.x > 0.5 || field_flag(FIELD_DIAGONAL)) {
        return out;
    }
    var bounds = vec4<f32>(0.0);
    if (field_flag(FIELD_HEXAGONAL)) {
        let l = hex_lattice();
        let c = hex_center_t(l, i32(out.cell.x), i32(out.cell.y));
        // A unit-side hexagon is 2 lattice units wide and √3 tall.
        let half = vec2<f32>(abs(l.z) / 1.5, abs(l.w) * 0.5);
        bounds = vec4<f32>(c.x - half.x, c.x + half.x, c.y - half.y, c.y + half.y);
    } else {
        // The cell's four boundaries in one loop body, so the compiler
        // inlines the boundary read once rather than four times.
        var edge = array<f32, 4>(0.0, 0.0, 0.0, 0.0);
        for (var k = 0u; k < 4u; k = k + 1u) {
            let axis = k / 2u;
            let base = select(field.x_base, field.y_base, axis == 1u);
            let len = select(field.x_len, field.y_len, axis == 1u);
            edge[k] = boundary_t(base, field_pool_lanes(base), len, out.cell[axis] + k % 2u, axis, LATTICE_QUADS);
        }
        bounds = vec4<f32>(min(edge[0], edge[1]), max(edge[0], edge[1]), min(edge[2], edge[3]), max(edge[2], edge[3]));
    }
    let margin = abs(transform.pixel_to_ndc) * 0.5 * 2.0;
    if (!vec4_f32_is_finite(bounds) || !vec2_f32_is_finite(margin)) {
        out.pos = hidden;
        return out;
    }
    let lo = vec2<f32>(bounds.x, bounds.z) - margin;
    let hi = vec2<f32>(bounds.y, bounds.w) + margin;
    let t = mix(lo, hi, (corner + vec2<f32>(1.0, 1.0)) * 0.5);
    out.pos = vec4<f32>(t * 2.0 - vec2<f32>(1.0, 1.0), 0.0, 1.0);
    out.axis_t = t;
    return out;
}

/// Cell outlines and whole-level contour highlights from the same grid,
/// lattice and implicit-contour functions as the normal field draw.
@fragment
fn fs_data_selection(in: FieldSelectionOut) -> @location(0) vec4<f32> {
    return data_selection_color(in);
}

/// `fs_data_selection` for a labelled contour: the selected level's highlight
/// leaves the label gaps `fs_contour_labelled` leaves, with the same test.
@fragment
fn fs_data_selection_labelled(in: FieldSelectionOut) -> @location(0) vec4<f32> {
    let color = data_selection_color(in);
    if (color.a > 0.0 && data_selection.indices.x == DATA_PICK_KIND_CONTOUR_LEVEL
        && contour_label_gap_contains(in.axis_t)) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return color;
}

@compute @workgroup_size(1)
fn cs_stream_field_pick_init() {
    var s: StreamFieldPixel;
    let cy = field_flag(FIELD_COLUMNS_ARE_Y);
    let t = data_pick_query.cursor_ndc_t.zw;
    s.x = stream_field_fresh_axis(t.x, quad_count(select(field.cols, field.rows, cy), LATTICE_QUADS));
    s.y = stream_field_fresh_axis(t.y, quad_count(select(field.rows, field.cols, cy), LATTICE_QUADS));
    stream_field_pixels[0] = s;
}

@compute @workgroup_size(1)
fn cs_stream_field_pick_final() {
    let s = stream_field_pixels[0];
    var hit = field_pick_invalid();
    if (s.x.hit != 0u && s.y.hit != 0u) {
        hit = DataPickCandidate(1u, data_pick_query.data.y, DATA_PICK_KIND_MATRIX_CELL,
            s.x.index, s.y.index, 0u, 0.0, 0u);
    }
    data_pick_output = hit;
}

@compute @workgroup_size(8, 8, 1)
fn cs_stream_field_init(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= stream_field_tile.extent) || id.z >= stream_field_tile.samples) { return; }
    let viewport = stream_field_tile.viewport;
    let pixel = vec2<f32>(id.xy + stream_field_tile.origin) + vec2<f32>(0.5);
    let screen = (pixel - viewport.xy) / viewport.zw;
    let t = field_pixel_center_t(vec2<f32>(screen.x, 1.0 - screen.y),
        vec2<f32>(stream_field_tile.chart_width, stream_field_tile.chart_height));
    var s: StreamFieldPixel;
    let cy = field_flag(FIELD_COLUMNS_ARE_Y);
    s.x = stream_field_fresh_axis(t.x, quad_count(select(field.cols, field.rows, cy), LATTICE_QUADS));
    s.y = stream_field_fresh_axis(t.y, quad_count(select(field.rows, field.cols, cy), LATTICE_QUADS));
    s.sample_marker = id.z + 1u;
    stream_field_pixels[stream_field_key(id.xy, id.z)] = s;
}

@compute @workgroup_size(8, 8, 1)
fn cs_stream_field_axis(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= stream_field_tile.extent) || id.z >= stream_field_tile.samples) { return; }
    let p = stream_field_key(id.xy, id.z);
    var s = stream_field_pixels[p];
    if (stream_field_ticket.axis == 0u) { s.x = stream_field_advance_axis(s.x); }
    else { s.y = stream_field_advance_axis(s.y); }
    stream_field_pixels[p] = s;
}

@compute @workgroup_size(8, 8, 1)
fn cs_stream_field_z(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= stream_field_tile.extent) || id.z >= stream_field_tile.samples) { return; }
    let p = stream_field_key(id.xy, id.z);
    var s = stream_field_pixels[p];
    if (s.x.hit == 0u || s.y.hit == 0u) { return; }
    let cy = field_flag(FIELD_COLUMNS_ARE_Y);
    let c = select(s.x.index, s.y.index, cy);
    let r = select(s.y.index, s.x.index, cy);
    let need = select(1u, 4u, field_flag(FIELD_INTERPOLATED));
    for (var slot = 0u; slot < need; slot = slot + 1u) {
        let dc = slot & 1u;
        let dr = slot >> 1u;
        let row = r + dr;
        if (c + dc != stream_field_ticket.column || !stream_field_has(row)) { continue; }
        s.z[slot] = stream_field_pair(row);
        s.valid_mask = s.valid_mask | (1u << slot);
    }
    stream_field_pixels[p] = s;
}

@fragment fn fs_stream_field_final(in: FieldOut) -> @location(0) vec4<f32> {
    // MSAA scissor fringes can invoke this shader outside the tile. Check
    // before unsigned subtraction: wrapping x = origin.x - 1 into u32::MAX
    // can otherwise alias the last pixel of the preceding row in storage.
    let pixel = vec2<u32>(in.pos.xy);
    if (any(pixel < stream_field_tile.origin)
        || any(pixel - stream_field_tile.origin >= stream_field_tile.extent)) { discard; }
    let s = stream_field_pixels[stream_field_fragment_key(in.pos, 0u)];
    if (s.x.phase != 5u || s.y.phase != 5u || s.x.hit == 0u || s.y.hit == 0u
        || s.sample_marker != 1u) { return vec4<f32>(0.0); }
    let cy = field_flag(FIELD_COLUMNS_ARE_Y);
    let fc = select(s.x.frac, s.y.frac, cy);
    let fr = select(s.y.frac, s.x.frac, cy);
    return field_fill_color(
        GridValue(s.z[0], (s.valid_mask & 1u) != 0u),
        GridValue(s.z[1], (s.valid_mask & 2u) != 0u),
        GridValue(s.z[2], (s.valid_mask & 4u) != 0u),
        GridValue(s.z[3], (s.valid_mask & 8u) != 0u), fc, fr, style.color_premul);
}

// The genomic line entries (#645): the stroke and the area fill of a series
// on one genomic axis, its segment column at slots 6 and 7 (row and row + 1,
// as a ternary line reads its third component there). Each entry places
// both ends at their drawn genome coordinate (`genomic.wgsl`) on that axis
// and then runs the plain entry's own vertex and fragment functions, so a
// genomic line is stepped, dashed, clipped and filled exactly as a plain
// one. A fill to a second series places that series' ends with the same
// segment on a genomic y. The `_x` entries read the segment for x, the `_y`
// entries for y; a line is drawn on one genomic axis only (validation
// refuses two). The module holds the line functions without the plain
// entries (`line_entry.wgsl`), assembled into its own module
// (`LINE_GENOMIC_SHADER_BY_SET`) and compiled only once a genomic chart
// draws a line.

struct VsGenomicSegment {
    @location(6) seg_a: vec2<f32>,
    @location(7) seg_b: vec2<f32>,
};

// `in` with both ends placed on axis `axis` (0 = x, 1 = y).
fn genomic_line_in(in: VsIn, seg: VsGenomicSegment, axis: u32) -> VsIn {
    var placed = in;
    if (axis == 0u) {
        placed.x_a = genomic_axis_value(0u, seg.seg_a, in.x_a);
        placed.x_b = genomic_axis_value(0u, seg.seg_b, in.x_b);
    } else {
        placed.y_a = genomic_axis_value(1u, seg.seg_a, in.y_a);
        placed.y_b = genomic_axis_value(1u, seg.seg_b, in.y_b);
    }
    return placed;
}

// A fill's second series on a genomic y, placed with the row's segment; a
// baseline fill's filler and a genomic x leave it as it is.
fn genomic_area_base(base: VsAreaBase, seg: VsGenomicSegment, axis: u32) -> VsAreaBase {
    var placed = base;
    if (axis == 1u && (style.primitive_flags & AREA_FILL_TO_SERIES) != 0u) {
        placed.base_a = genomic_axis_value(1u, seg.seg_a, base.base_a);
        placed.base_b = genomic_axis_value(1u, seg.seg_b, base.base_b);
    }
    return placed;
}

@vertex
fn vs_line_genomic_x(in: VsIn, arc: VsArc, seg: VsGenomicSegment, @builtin(vertex_index) vid: u32) -> VsOut {
    return line_vertex(genomic_line_in(in, seg, 0u), arc, vid);
}

@vertex
fn vs_line_genomic_y(in: VsIn, arc: VsArc, seg: VsGenomicSegment, @builtin(vertex_index) vid: u32) -> VsOut {
    return line_vertex(genomic_line_in(in, seg, 1u), arc, vid);
}

@fragment
fn fs_line_genomic(in: VsOut) -> @location(0) vec4<f32> {
    return faded(line_fragment(in));
}

@vertex
fn vs_area_genomic_x(in: VsIn, base: VsAreaBase, seg: VsGenomicSegment, @builtin(vertex_index) vid: u32) -> AreaOut {
    return area_vertex(genomic_line_in(in, seg, 0u), genomic_area_base(base, seg, 0u), vid);
}

@vertex
fn vs_area_genomic_y(in: VsIn, base: VsAreaBase, seg: VsGenomicSegment, @builtin(vertex_index) vid: u32) -> AreaOut {
    return area_vertex(genomic_line_in(in, seg, 1u), genomic_area_base(base, seg, 1u), vid);
}

@fragment
fn fs_area_genomic(in: AreaOut) -> @location(0) vec4<f32> {
    return faded(area_fragment(in));
}

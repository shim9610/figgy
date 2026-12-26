// The region selection (#684): which rows of one series lie inside a
// region of the canvas, a lasso (a closed polygon, even-odd rule) or a box
// (the same polygon with four vertices). One compute kernel over the
// series' resident columns, spliced after the nearest-datum pick's 2D
// placement (`nearest_project_2d.wgsl`: `pick_nearest_offset`), so each
// datum is tested exactly where the draw places it. A datum the draw does
// not place, or places outside the panel's data area (the draw clips it
// there), is never inside.
//
// It runs in the point picker's registry slot of the series, on the exact
// pass's layout: the query uniform and the pool as the picks bind them,
// the mask in group 0 binding 1 (where the gate masks sit) and the region
// in group 2 binding 0 (where the arc pairs sit; the flat nearest kernel
// binds a placeholder there):
//
//   pick_arc[0]       the minimum of the region's bounding box clipped to
//                     the panel's data area, canvas pixels
//   pick_arc[1]       its maximum
//   pick_arc[2 + k]   vertex k, canvas pixels (f32 bits)
//
// One invocation owns one 64-row word of the mask (`.x` rows 0-31, `.y`
// rows 32-63, bit r for row `64 * word + r`) and writes it whole: no
// atomics. `series.x` is the word count, `series.w` the dispatch's X width.

const REGION_WORD_ROWS: u32 = 64u;

fn region_point(k: u32) -> vec2<f32> {
    return bitcast<vec2<f32>>(pick_arc[k]);
}

// Even-odd crossing test of canvas point `p` against the region's polygon,
// edges half-open in y so a vertex on the ray counts once.
fn region_contains(p: vec2<f32>) -> bool {
    let lo = region_point(0u);
    let hi = region_point(1u);
    if (p.x < lo.x) | (p.y < lo.y) | (p.x > hi.x) | (p.y > hi.y) {
        return false;
    }
    let count = arrayLength(&pick_arc) - 2u;
    var inside = false;
    var previous = region_point(count + 1u);
    for (var k = 0u; k < count; k = k + 1u) {
        let current = region_point(k + 2u);
        if (current.y > p.y) != (previous.y > p.y) {
            let t = (p.y - current.y) / (previous.y - current.y);
            if p.x < current.x + t * (previous.x - current.x) {
                inside = !inside;
            }
        }
        previous = current;
    }
    return inside;
}

// Whether datum `i` is drawn inside the panel's chart rectangle and the
// region, whose bounds were clipped to the data area.
fn region_datum_inside(i: u32) -> bool {
    let offset = pick_nearest_offset(i);
    if offset.z == 0.0 {
        return false;
    }
    let canvas = pick_ndc_to_canvas(
        (pick_cursor_px() - offset.xy) * pick_query_params.transform.pixel_to_ndc,
    );
    if !pick_is_finite(canvas.x) || !pick_is_finite(canvas.y) {
        return false;
    }
    let origin = pick_query_params.cursor_chart.zw;
    let extent = origin + pick_query_params.chart_limits.xy;
    if (canvas.x < origin.x) | (canvas.y < origin.y) | (canvas.x > extent.x)
        | (canvas.y > extent.y) {
        return false;
    }
    return region_contains(canvas);
}

@compute @workgroup_size(PICK_WORKGROUP_SIZE)
fn pick_select_region(
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(local_invocation_index) local_index: u32,
) {
    figgy_zero_workgroup(local_index);
    let word = pick_linear_workgroup_id(workgroup_id) * PICK_WORKGROUP_SIZE + local_index;
    if word >= pick_query_params.series.x {
        return;
    }
    let first = word * REGION_WORD_ROWS;
    let count = pick_query_params.data.x;
    var bits = vec2<u32>(0u);
    for (var bit = 0u; bit < REGION_WORD_ROWS; bit = bit + 1u) {
        let i = first + bit;
        if i >= count {
            break;
        }
        if region_datum_inside(i) {
            if bit < 32u {
                bits.x = bits.x | (1u << bit);
            } else {
                bits.y = bits.y | (1u << (bit - 32u));
            }
        }
    }
    pick_gate_masks[word] = bits;
}

// ── Polygon and fish typed data pick plumbing (#650, #674, §5.35) ────────
//
// The bindings, the workgroup fold and the second pass that `pick_polygon`
// and `pick_fish` share: of the candidates the nearest wins, and on a tie
// the higher polygon or clone, as it is drawn later and on top.

const POLYGON_PICK_WORKGROUP_SIZE: u32 = 64u;

@group(1) @binding(1) var<uniform> data_pick_query: DataPickQuery;
@group(1) @binding(3) var<storage, read_write> data_pick_partials: array<DataPickCandidate>;
@group(1) @binding(8) var<storage, read_write> data_pick_output: DataPickCandidate;

var<workgroup> polygon_pick_shared: array<DataPickCandidate, POLYGON_PICK_WORKGROUP_SIZE>;

// Windows DX12: bounded per-invocation zeroing avoids aggregate DXIL stores.
// Keep this override paired with gpu_compile::workgroup_options.
override FIGGY_EXPLICIT_WORKGROUP_ZERO: bool = false;

fn figgy_zero_workgroup(local_index: u32) {
    if FIGGY_EXPLICIT_WORKGROUP_ZERO {
        polygon_pick_shared[local_index] = DataPickCandidate();
        workgroupBarrier();
    }
}

fn polygon_pick_invalid() -> DataPickCandidate {
    return DataPickCandidate(0u, data_pick_query.data.y, 0u, 0u, 0u, 0u, 0.0, 0u);
}

/// The cursor in the draw's pixel frame.
fn polygon_pick_cursor(t: Transform) -> vec2<f32> {
    return data_pick_query.cursor_ndc_t.xy / t.pixel_to_ndc;
}

fn polygon_pick_better(candidate: DataPickCandidate, incumbent: DataPickCandidate) -> bool {
    if (candidate.valid == 0u) {
        return false;
    }
    if (incumbent.valid == 0u) {
        return true;
    }
    if (candidate.distance_px != incumbent.distance_px) {
        return candidate.distance_px < incumbent.distance_px;
    }
    return candidate.index0 > incumbent.index0;
}

fn polygon_pick_fold(local_index: u32, best: DataPickCandidate) -> DataPickCandidate {
    polygon_pick_shared[local_index] = best;
    workgroupBarrier();
    for (var stride = POLYGON_PICK_WORKGROUP_SIZE / 2u; stride > 0u; stride = stride / 2u) {
        if (local_index < stride) {
            let candidate = polygon_pick_shared[local_index + stride];
            if (polygon_pick_better(candidate, polygon_pick_shared[local_index])) {
                polygon_pick_shared[local_index] = candidate;
            }
        }
        workgroupBarrier();
    }
    return polygon_pick_shared[0];
}

/// The second pass of a polygon or fish pick: folds the workgroups'
/// partials into the answer. Its entry zeroes the workgroup first.
fn polygon_pick_reduce(local_index: u32) {
    let count = arrayLength(&data_pick_partials);
    var best = polygon_pick_invalid();
    var index = local_index;
    while (index < count) {
        let candidate = data_pick_partials[index];
        if (polygon_pick_better(candidate, best)) {
            best = candidate;
        }
        index = index + POLYGON_PICK_WORKGROUP_SIZE;
    }
    let folded = polygon_pick_fold(local_index, best);
    if (local_index == 0u) {
        data_pick_output = folded;
    }
}

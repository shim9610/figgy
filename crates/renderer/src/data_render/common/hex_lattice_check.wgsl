// Hexagonal lattice check (#134, #692).
//
// A hexagonal grid's coordinate columns must be uniform: the shader walks
// the lattice `x[0] + c · (x[1] − x[0])`, `y[0] + r · (y[1] − y[0])`, so
// columns that are not would draw hexagons the data does not describe. The
// upload no longer measures this for every column; this pass checks the
// two coordinate columns of a hexagonal series when the series is
// prepared, reading them in the pool.
//
// A column is uniform when it holds at least two values, every value is
// finite, the first step `x[1] − x[0]` is finite and non-zero, and every
// consecutive difference is within 1e-6 relative of it. A difference is
// taken lane by lane, `(hi_k − hi_{k−1}) + (lo_k − lo_{k−1})`, so nearby
// coordinates keep their small step.
//
// `lattice` is the field's params uniform, whose first four words are the
// x and y columns' pool lane bases and lengths (`FieldParamsGpu`). The
// result's word 0 gathers 1 for a non-uniform x column and 2 for y (0 is a
// uniform lattice), and words 1–8 are the raw `(hi, lo)` lanes of x[0],
// x[1], y[0], y[1] (zero where the column is shorter), from which the host
// reads the steps in f64. The dispatch is a 2D grid of 64-wide workgroups
// whose invocations stride over `x_len + y_len`, so any length fits; it is
// at least one workgroup, whose first invocation checks the lengths.

struct Lattice {
    x_base: u32,
    y_base: u32,
    x_len: u32,
    y_len: u32,
};

@group(0) @binding(0) var<storage, read> lattice_pool: array<u32>;
@group(0) @binding(1) var<uniform> lattice: Lattice;
@group(0) @binding(2) var<storage, read_write> lattice_result: array<atomic<u32>>;

// Value `i`'s lane bits, its lane words read from the column's header
// (#630, `column_lanes.wgsl`): a single lane's second word is 0.
fn lattice_lanes(base: u32, i: u32) -> vec2<u32> {
    let lanes = lattice_pool[column_header_word(base)];
    let j = column_value_word(base, lanes, i);
    return vec2<u32>(lattice_pool[j], select(0u, lattice_pool[j + 1u], lanes == 2u));
}

fn lattice_finite(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}

/// The difference `b − a` of two pool values, lane by lane.
fn lattice_difference(a: vec2<u32>, b: vec2<u32>) -> f32 {
    let fa = bitcast<vec2<f32>>(a);
    let fb = bitcast<vec2<f32>>(b);
    return (fb.x - fa.x) + (fb.y - fa.y);
}

/// Whether value `k` of the column at `base` keeps the lattice uniform;
/// values 0 and 1 also report their lanes at `report`.
fn lattice_value_ok(base: u32, k: u32, report: u32) -> bool {
    let v = lattice_lanes(base, k);
    if (k < 2u) {
        atomicStore(&lattice_result[report + 2u * k], v.x);
        atomicStore(&lattice_result[report + 2u * k + 1u], v.y);
    }
    if (!lattice_finite(bitcast<f32>(v.x))) {
        return false;
    }
    if (k == 0u) {
        return true;
    }
    let step = lattice_difference(lattice_lanes(base, 0u), lattice_lanes(base, 1u));
    if (!lattice_finite(step) || step == 0.0) {
        return false;
    }
    let d = lattice_difference(lattice_lanes(base, k - 1u), v);
    return lattice_finite(d) && abs(d - step) <= 1e-6 * abs(step);
}

@compute @workgroup_size(64)
fn check_lattice(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(num_workgroups) grid: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
) {
    let first = (group.y * grid.x + group.x) * 64u + local;
    let stride = grid.x * grid.y * 64u;
    if (first == 0u) {
        var short = 0u;
        if (lattice.x_len < 2u) {
            short = short | 1u;
        }
        if (lattice.y_len < 2u) {
            short = short | 2u;
        }
        if (short != 0u) {
            atomicOr(&lattice_result[0], short);
        }
    }
    let total = lattice.x_len + lattice.y_len;
    var bad = 0u;
    for (var i = first; i < total; i = i + stride) {
        if (i < lattice.x_len) {
            if (!lattice_value_ok(lattice.x_base, i, 1u)) {
                bad = bad | 1u;
            }
        } else {
            if (!lattice_value_ok(lattice.y_base, i - lattice.x_len, 5u)) {
                bad = bad | 2u;
            }
        }
    }
    if (bad != 0u) {
        atomicOr(&lattice_result[0], bad);
    }
}

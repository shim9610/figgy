// Map label placement (#699 phase 5), once per prepared frame: gather
// measures each candidate (`map_label_types.wgsl`), a bitonic sort orders
// them by style rank, priority and candidate index, and one invocation
// keeps, in that order, each label whose box covers no cell of the
// collision grid an earlier one took. The CPU knows only the counts.

@group(1) @binding(0) var<uniform> label_globals: MapLabelGlobals;
@group(1) @binding(1) var<storage, read> label_cells: array<MapLabelCell>;
// The label styles (four entries each), then the dragged offsets: x the
// feature (`bitcast<u32>`), yz the offset in physical pixels, sorted by
// feature within each style.
@group(1) @binding(2) var<storage, read> map_label_styles: array<vec4<f32>>;
@group(1) @binding(3) var<storage, read_write> label_candidates: array<MapLabelCandidate>;
// Sort keys: style rank, priority, candidate index (rejected: rank max).
@group(1) @binding(4) var<storage, read_write> label_keys: array<vec4<u32>>;
// One bit per grid cell, row by row.
@group(1) @binding(5) var<storage, read_write> label_grid: array<u32>;
@group(1) @binding(6) var<storage, read_write> label_placed: MapLabelPlaced;
// The bitonic step of one sort dispatch: x the block, y the distance.
@group(2) @binding(0) var<uniform> label_step: vec4<u32>;

const MAP_LABEL_REJECTED: u32 = 0xffffffffu;
const MAP_LABEL_TAU: f32 = 6.283185307179586;
// Vertices of a kept label: its marker quad, then its text quad.
const MAP_LABEL_VERTICES: u32 = 12u;

// The invocation's index over a dispatch of 64-wide workgroups laid out
// in rows (`num_workgroups.x` per row), so no count is capped by the
// per-dimension dispatch limit.
fn map_label_index(gid: vec3<u32>, groups: vec3<u32>) -> u32 {
    return gid.y * groups.x * 64u + gid.x;
}

// The label record holding candidate `c`: the last whose first candidate
// (`MapDraw::starts`) is at most `c`.
fn map_label_record(c: u32) -> u32 {
    var lo = label_globals.counts.x;
    var hi = lo + label_globals.counts.y;
    loop {
        if hi - lo <= 1u {
            break;
        }
        let mid = (lo + hi) / 2u;
        if map_draws[mid].starts <= c {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    return lo;
}

// The dragged offset of `feature` under `style`, physical pixels, in xy;
// z is 1 when the label was dragged, 0 otherwise.
fn map_label_offset(style: MapLabelStyle, feature: u32) -> vec3<f32> {
    var lo = style.info.y;
    var hi = lo + style.info.z;
    loop {
        if lo >= hi {
            break;
        }
        let mid = (lo + hi) / 2u;
        let o = map_label_styles[mid];
        let f = bitcast<u32>(o.x);
        if f == feature {
            return vec3<f32>(o.yz, 1.0);
        }
        if f < feature {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return vec3<f32>(0.0, 0.0, 0.0);
}

// Measures candidate `c` into `label_candidates`; returns its sort key,
// rank `MAP_LABEL_REJECTED` when it has no cell, does not fit its line's
// straight run or leaves the data area.
fn map_label_measure(c: u32) -> vec4<u32> {
    let rejected = vec4<u32>(MAP_LABEL_REJECTED, 0u, c, 1u);
    let r = map_label_record(c);
    let d = map_draws[r];
    let s = map_section(d);
    let k = c - d.starts;
    let cell_index = map_arena[d.items + k];
    if cell_index == MAP_LABEL_NO_CELL {
        return rejected;
    }
    let cell = label_cells[cell_index];
    let style = map_label_style(d.style);
    // Label parameters (`crates/model/MAP.md`): priority and placement,
    // angle and straight run, text.
    let w0 = map_arena[d.indices + 3u * k];
    let w1 = map_arena[d.indices + 3u * k + 1u];
    let priority = w0 & 0xffffu;
    let placement = (w0 >> 16u) & 0xffu;
    let anchor = map_vertex(d, s, k);
    let feature = map_arena[d.features + k];
    let size = cell.text * (style.sizes.x / label_globals.constants.y);
    let half = size * 0.5;
    let offset = map_label_offset(style, feature);
    let shift = offset.xy;
    let dragged = offset.z > 0.0;
    var dir = vec2<f32>(1.0, 0.0);
    var center = anchor + shift;
    var lo = center - half;
    var hi = center + half;
    var flags = 0u;
    let marker = style.sizes.z;
    if placement == 1u {
        // Beside its point: the text starts past the marker.
        center = vec2<f32>(anchor.x + marker + style.sizes.w + half.x, anchor.y) + shift;
        lo = center - half;
        hi = center + half;
        if marker > 0.0 {
            lo = min(lo, anchor - vec2<f32>(marker, marker));
            hi = max(hi, anchor + vec2<f32>(marker, marker));
        }
        flags = style.info.x & MAP_LABEL_MARKER;
    } else if placement == 3u {
        // Along its line, upright, when the line stays straight under the
        // whole text.
        let run = f32(w1 >> 16u) * d.size / label_globals.constants.z;
        if size.x > run {
            return rejected;
        }
        let a = f32(w1 & 0xffffu) / 65536.0 * MAP_LABEL_TAU;
        dir = normalize(vec2<f32>(cos(a), sin(a) * map_globals.widen.z));
        if dir.x < -1e-6 || (abs(dir.x) <= 1e-6 && dir.y < 0.0) {
            dir = -dir;
        }
        let ext = vec2<f32>(
            abs(dir.x) * half.x + abs(dir.y) * half.y,
            abs(dir.y) * half.x + abs(dir.x) * half.y,
        );
        lo = center - ext;
        hi = center + ext;
    }
    let area = label_globals.area;
    if dragged {
        // A dragged text stays inside the data area: moved back in at the
        // edge it crossed. Its marker stays on its point.
        let ext = select(
            half,
            vec2<f32>(
                abs(dir.x) * half.x + abs(dir.y) * half.y,
                abs(dir.y) * half.x + abs(dir.x) * half.y,
            ),
            placement == 3u,
        );
        let back = max(area.xy - (center - ext), vec2<f32>(0.0)) + min(area.zw - (center + ext), vec2<f32>(0.0));
        center += back;
        lo = center - ext;
        hi = center + ext;
        if placement == 1u && marker > 0.0 {
            lo = min(lo, anchor - vec2<f32>(marker, marker));
            hi = max(hi, anchor + vec2<f32>(marker, marker));
        }
    }
    if any(lo < area.xy) || any(hi > area.zw) {
        return rejected;
    }
    var out: MapLabelCandidate;
    out.box = vec4<f32>(lo, hi);
    out.anchor = anchor;
    out.center = center;
    out.dir = dir;
    out.cell = cell_index;
    out.record = r;
    out.k = k;
    out.flags = flags;
    label_candidates[c] = out;
    // Dragged labels place before every other: w is 0 for them.
    return vec4<u32>(style.info.w, priority, c, select(1u, 0u, dragged));
}

// One invocation per sorted slot: a candidate's key, or a rejected key
// for the slots past the candidates.
@compute @workgroup_size(64)
fn cs_label_gather(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let c = map_label_index(gid, groups);
    if c >= label_globals.counts.w {
        return;
    }
    var key = vec4<u32>(MAP_LABEL_REJECTED, 0u, c, 1u);
    if c < label_globals.counts.z {
        key = map_label_measure(c);
    }
    label_keys[c] = key;
}

// Whether key `a` sorts before key `b`.
fn map_label_before(a: vec4<u32>, b: vec4<u32>) -> bool {
    if a.w != b.w {
        return a.w < b.w;
    }
    if a.x != b.x {
        return a.x < b.x;
    }
    if a.y != b.y {
        return a.y < b.y;
    }
    return a.z < b.z;
}

// One step of the bitonic sort (`label_step`): slot `i` and its partner
// swap when they are out of order for their block's direction.
@compute @workgroup_size(64)
fn cs_label_sort(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let i = map_label_index(gid, groups);
    if i >= label_globals.counts.w {
        return;
    }
    let l = i ^ label_step.y;
    if l <= i {
        return;
    }
    let a = label_keys[i];
    let b = label_keys[l];
    let up = (i & label_step.x) == 0u;
    if select(map_label_before(a, b), map_label_before(b, a), up) {
        label_keys[i] = b;
        label_keys[l] = a;
    }
}

// The bits of a grid word from bit `a` to bit `b`, inclusive.
fn map_label_bits(a: u32, b: u32) -> u32 {
    return (0xffffffffu >> (31u - (b - a))) << a;
}

// Whether the cells `lo` to `hi` (inclusive) are free; with `take`, takes
// them instead.
fn map_label_cells(lo: vec2<u32>, hi: vec2<u32>, take: bool) -> bool {
    let row = label_globals.grid.z;
    for (var y = lo.y; y <= hi.y; y++) {
        for (var w = lo.x / 32u; w <= hi.x / 32u; w++) {
            let a = max(lo.x, w * 32u) - w * 32u;
            let b = min(hi.x, w * 32u + 31u) - w * 32u;
            let mask = map_label_bits(a, b);
            let at = y * row + w;
            if take {
                label_grid[at] = label_grid[at] | mask;
            } else if (label_grid[at] & mask) != 0u {
                return false;
            }
        }
    }
    return true;
}

// The greedy placement, in sorted order: a label whose cells are free
// takes them and is kept.
@compute @workgroup_size(1)
fn cs_label_place() {
    var count = 0u;
    let area = label_globals.area;
    let edge = label_globals.constants.x;
    let last = vec2<f32>(f32(label_globals.grid.x - 1u), f32(label_globals.grid.y - 1u));
    for (var i = 0u; i < label_globals.counts.w; i++) {
        let key = label_keys[i];
        if key.x == MAP_LABEL_REJECTED {
            break;
        }
        let c = label_candidates[key.z];
        let lo = vec2<u32>(clamp(floor((c.box.xy - area.xy) / edge), vec2<f32>(0.0), last));
        let hi = vec2<u32>(clamp(floor((c.box.zw - area.xy) / edge), vec2<f32>(0.0), last));
        if map_label_cells(lo, hi, false) {
            _ = map_label_cells(lo, hi, true);
            label_placed.items[count] = c;
            count += 1u;
        }
    }
    label_placed.args = vec4<u32>(MAP_LABEL_VERTICES, count, 0u, 0u);
}

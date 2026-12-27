"""Throwaway WARP probe: apply one shader variant before the build (never merged)."""
import sys
from pathlib import Path

C = Path("crates/renderer/src/data_render/common")


def sub(path, old, new):
    text = path.read_text(encoding="utf-8")
    if old not in text:
        raise SystemExit(f"{path}: pattern not found: {old[:60]!r}")
    path.write_text(text.replace(old, new), encoding="utf-8")


variant = sys.argv[1]
if variant == "none":
    pass
elif variant == "fixed-search":
    sub(C / "arc_walk.wgsl",
        """    var lo = 0u;
    var hi = n - 1u;
    loop {
        if (hi - lo <= 1u) { break; }
        let mid = (lo + hi) >> 1u;
        if (!arc_less(arc_here, star_arc[mid])) { lo = mid; } else { hi = mid; }
    }
    return lo;""",
        """    var lo = 0u;
    var hi = n - 1u;
    for (var step = 0u; step < 32u; step = step + 1u) {
        let open = hi - lo > 1u;
        let mid = (lo + hi) >> 1u;
        let up = !arc_less(arc_here, star_arc[min(mid, n - 1u)]);
        lo = select(lo, select(lo, mid, up), open);
        hi = select(hi, select(mid, hi, up), open);
    }
    return lo;""")
elif variant == "no-fma":
    for name in ("axis_scale.wgsl", "axis_scale_basic.wgsl"):
        sub(C / name, "fma(1.0, max_hi - min_hi, max_lo - min_lo)", "((max_hi - min_hi) + (max_lo - min_lo))")
        sub(C / name, "fma(1.0, v.x - min_hi, v.y - min_lo)", "((v.x - min_hi) + (v.y - min_lo))")
elif variant == "select-log":
    for name in ("axis_scale.wgsl", "axis_scale_basic.wgsl"):
        sub(C / name,
            """    if is_log > 0.5 {
        return log_num / range;
    }
    return mix(linear_num / range, log_num / range, is_log);""",
            """    return select(mix(linear_num / range, log_num / range, is_log), log_num / range, is_log > 0.5);""")
    sub(C / "projection.wgsl",
        """    if is_log > 0.5 {
        return lv;
    }
    return mix(v, lv, is_log);""",
        """    return select(mix(v, lv, is_log), lv, is_log > 0.5);""")
elif variant == "stars-direct":
    sub(Path("crates/renderer/src/data_render/composite.rs"),
        "pass.draw_indirect(s.indirect, 0);",
        "pass.draw(0..6, 0..400_000);")
else:
    raise SystemExit(f"unknown variant {variant}")
print(f"applied {variant}")

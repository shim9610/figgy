#!/usr/bin/env python3
"""One command for the monotonic zoom benchmark: a billion-sample monotonic
line (one channel) drawn at views of fewer and fewer samples, natively and
in the browser.

    python3 ci/monotonic_zoom_bench.py                 # native + browser, i16 (+ f32 if RAM allows)
    python3 ci/monotonic_zoom_bench.py --native-only
    python3 ci/monotonic_zoom_bench.py --web-only --samples 1e8
    python3 ci/monotonic_zoom_bench.py --native-only --threads 1   # native reduction on one thread

Native: `monotonic_bench zoom` (crates/renderer/examples/monotonic_bench.rs)
in a fresh process per run, offscreen 1280x720 Bgra8Unorm, one sample, no
MSAA, presentation or vsync. A frame is `set_monotonic` (the CPU reduction,
on up to `--threads` threads, the renderer's default without it, #962),
`prepare_monotonic`, record and submit, and the wait
for the GPU, one after another.

Browser: crates/web/monotonic-zoom-bench.html on a FiggyPage, driven by
ci/monotonic_zoom_browser.cjs with Playwright in the installed Chrome
(headed, deviceScaleFactor 1, a 1280x720 canvas). "serial" frames wait for
the GPU like the native ones; "raf" frames are one call and draw per
animation frame, the rate on screen (vsync bound).

Memory: the peak resident memory of the native process (measured by the OS
from outside), figgy's GPU ledger and the wgpu allocator report where the
backend has one; in the browser the wasm memory, figgy's GPU status and the
peak resident memory of the browser's processes (sampled once a second).

Results go to target/monotonic-zoom/<host>-<time>/ as results.json and
results.md, and the tables are printed.
"""

import argparse
import datetime as dt
import functools
import http.server
import json
import os
import platform
import re
import shutil
import socket
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WEB = ROOT / "crates" / "web"
VIEWS = "1e9,3e8,1e8,5e7,3e7,1e7,1e6,96"
PLAYWRIGHT = "playwright@1.62.1"
WASM_PACK = "wasm-pack@0.15.0"
WINDOWS = sys.platform == "win32"


def run(cmd, **kw):
    print("+", " ".join(str(c) for c in cmd), flush=True)
    return subprocess.run(cmd, check=True, **kw)


def tool(name):
    """`name` on PATH (npx.cmd and node.exe on Windows)."""
    found = shutil.which(name) or (WINDOWS and shutil.which(name + ".cmd"))
    if not found:
        sys.exit(f"{name} is not on PATH")
    return found


# ----------------------------------------------------------------------
# Machine facts
# ----------------------------------------------------------------------

def total_ram():
    try:
        if sys.platform == "darwin":
            return int(subprocess.check_output(["sysctl", "-n", "hw.memsize"]).strip())
        if WINDOWS:
            import ctypes

            class Status(ctypes.Structure):
                _fields_ = [("dwLength", ctypes.c_ulong), ("dwMemoryLoad", ctypes.c_ulong),
                            ("ullTotalPhys", ctypes.c_ulonglong), ("ullAvailPhys", ctypes.c_ulonglong),
                            ("ullTotalPageFile", ctypes.c_ulonglong), ("ullAvailPageFile", ctypes.c_ulonglong),
                            ("ullTotalVirtual", ctypes.c_ulonglong), ("ullAvailVirtual", ctypes.c_ulonglong),
                            ("ullAvailExtendedVirtual", ctypes.c_ulonglong)]
            s = Status()
            s.dwLength = ctypes.sizeof(Status)
            ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(s))
            return s.ullTotalPhys
        with open("/proc/meminfo") as f:
            return int(re.search(r"MemTotal:\s+(\d+)", f.read()).group(1)) * 1024
    except Exception:
        return None


def cpu_name():
    try:
        if sys.platform == "darwin":
            return subprocess.check_output(["sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip()
        if WINDOWS:
            out = subprocess.check_output(
                ["powershell", "-NoProfile", "-Command", "(Get-CimInstance Win32_Processor).Name"], text=True)
            return out.strip().splitlines()[0]
        with open("/proc/cpuinfo") as f:
            return re.search(r"model name\s*:\s*(.+)", f.read()).group(1).strip()
    except Exception:
        return platform.processor()


def machine():
    return {
        "host": platform.node(),
        "os": f"{platform.system()} {platform.release()} ({platform.machine()})",
        "cpu": cpu_name(),
        "cores": os.cpu_count(),
        "ram_bytes": total_ram(),
        "commit": subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT,
                                 capture_output=True, text=True).stdout.strip(),
    }


# ----------------------------------------------------------------------
# Process memory, measured from outside
# ----------------------------------------------------------------------

def process_table():
    """{pid: (ppid, resident bytes)} of every process."""
    table = {}
    if WINDOWS:
        out = subprocess.run(
            ["powershell", "-NoProfile", "-Command",
             "Get-CimInstance Win32_Process | ForEach-Object { \"$($_.ProcessId) $($_.ParentProcessId) $($_.WorkingSetSize)\" }"],
            capture_output=True, text=True).stdout
        scale = 1
    else:
        out = subprocess.run(["ps", "-axo", "pid=,ppid=,rss="], capture_output=True, text=True).stdout
        scale = 1024
    for line in out.splitlines():
        parts = line.split()
        if len(parts) == 3 and all(p.isdigit() for p in parts):
            table[int(parts[0])] = (int(parts[1]), int(parts[2]) * scale)
    return table


class TreeWatcher:
    """Samples the resident memory of `pid` and its descendants about once
    a second: the peak of their sum and of the largest one."""

    def __init__(self, pid):
        self.pid, self.peak_sum, self.peak_one = pid, 0, 0
        self.stop = threading.Event()
        self.thread = threading.Thread(target=self.loop, daemon=True)
        self.thread.start()

    def loop(self):
        while not self.stop.is_set():
            table = process_table()
            tree, frontier = set(), {self.pid}
            while frontier:
                tree |= frontier
                frontier = {p for p, (pp, _) in table.items() if pp in frontier and p not in tree}
            sizes = [table[p][1] for p in tree if p in table]
            if sizes:
                self.peak_sum = max(self.peak_sum, sum(sizes))
                self.peak_one = max(self.peak_one, max(sizes))
            self.stop.wait(1.0)

    def finish(self):
        self.stop.set()
        self.thread.join()
        return {"peak_tree_rss_bytes": self.peak_sum, "peak_largest_process_rss_bytes": self.peak_one}


def windows_peak_working_set(handle):
    import ctypes
    from ctypes import wintypes

    class Counters(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
                    ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
                    ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t), ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                    ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t)]
    c = Counters()
    c.cb = ctypes.sizeof(Counters)
    if ctypes.windll.psapi.GetProcessMemoryInfo(int(handle), ctypes.byref(c), c.cb):
        return c.PeakWorkingSetSize
    return None


def run_measured(cmd, env=None, tree=False):
    """Runs `cmd`, echoing its output; returns (output lines, memory)."""
    print("+", " ".join(str(c) for c in cmd), flush=True)
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                            env=env, cwd=ROOT, bufsize=1)
    watcher = TreeWatcher(proc.pid) if tree else None
    peak_win = [None]
    if WINDOWS and not tree:
        def poll():
            while proc.poll() is None:
                peak_win[0] = windows_peak_working_set(proc._handle) or peak_win[0]
                time.sleep(0.2)
        threading.Thread(target=poll, daemon=True).start()
    lines = []
    for line in proc.stdout:
        print("  " + line.rstrip(), flush=True)
        lines.append(line.rstrip())
    memory = {}
    if WINDOWS or tree:
        proc.wait()
        if WINDOWS and not tree:
            memory["peak_rss_bytes"] = peak_win[0]
    else:
        _, status, usage = os.wait4(proc.pid, 0)
        proc.returncode = os.waitstatus_to_exitcode(status)
        # ru_maxrss is bytes on macOS, KiB on Linux.
        memory["peak_rss_bytes"] = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
    if watcher:
        memory.update(watcher.finish())
    if proc.returncode != 0:
        raise RuntimeError(f"{cmd[0]} exited with {proc.returncode}")
    return lines, memory


def tagged(lines, tag):
    return [json.loads(l.split(" ", 1)[1]) for l in lines if l.startswith(tag + " ")]


# ----------------------------------------------------------------------
# Native
# ----------------------------------------------------------------------

def native(args, kinds, report):
    run(["cargo", "build", "--locked", "--release", "-p", "figgy-renderer", "--example", "monotonic_bench"], cwd=ROOT)
    exe = ROOT / "target" / "release" / "examples" / ("monotonic_bench.exe" if WINDOWS else "monotonic_bench")
    for kind in kinds:
        runs = []
        for r in range(args.runs):
            print(f"\n== native {kind}, run {r + 1} of {args.runs}", flush=True)
            lines, memory = run_measured([str(exe), "zoom", "--samples", str(args.samples), "--type", kind,
                                          "--frames", str(args.frames), "--views", args.views]
                                         + (["--threads", str(args.threads)] if args.threads is not None else []))
            threads = next((int(l.split(": ", 1)[1]) for l in lines if l.startswith("monotonic threads: ")), None)
            adapter = next((l.split(": ", 1)[1] for l in lines if l.startswith("adapter: ")), None)
            runs.append({"adapter": adapter, "threads": threads, "first": tagged(lines, "FIRST")[0], "views": tagged(lines, "ZOOM"),
                         "memory": {**tagged(lines, "MEMORY")[0], **memory}})
        report["native"][kind] = runs


def native_table(kind, runs):
    def med(view, key):
        vals = [v[key] for run in runs for v in run["views"] if v["view"] == view]
        return statistics.median(vals), min(vals), max(vals)

    out = [f"### Native, {kind} ({runs[0]['adapter']}), median of {len(runs)} runs",
           "",
           "| Samples in view | set_monotonic p50 (CPU) | draw p50 (prepare+record+GPU) | GPU wait p50 | frame p50 | frame p95 | frames/s |",
           "| ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for view in [v["view"] for v in runs[0]["views"]]:
        draw = statistics.median(
            [v["prepare_p50_ms"] + v["record_p50_ms"] + v["gpu_p50_ms"]
             for run in runs for v in run["views"] if v["view"] == view])
        f50, lo, hi = med(view, "frame_p50_ms")
        out.append(f"| {view:,} | {med(view, 'set_p50_ms')[0]:.2f} ms | {draw:.2f} ms | {med(view, 'gpu_p50_ms')[0]:.2f} ms "
                   f"| {f50:.2f} ms ({lo:.2f}–{hi:.2f}) | {med(view, 'frame_p95_ms')[0]:.2f} ms | {med(view, 'fps')[0]:.1f} |")
    firsts = [r["first"]["total_ms"] for r in runs]
    mem = runs[0]["memory"]
    gib = lambda b: "n/a" if b is None else f"{b / 2**30:.2f} GiB"
    mib = lambda b: "n/a" if b is None else f"{b / 2**20:.1f} MiB"
    out += ["",
            f"First full view (first call of the process, pipelines included): "
            f"{statistics.median(firsts):.0f} ms ({min(firsts):.0f}–{max(firsts):.0f}).",
            f"Memory: samples {gib(mem['data_bytes'])}, process peak "
            f"{gib(max((r['memory'].get('peak_rss_bytes') or 0) for r in runs) or None)}, figgy GPU {mib(mem['figgy_gpu_bytes'])} "
            f"(peak {mib(mem['figgy_gpu_peak_bytes'])}, pool {mib(mem['figgy_pool_bytes'])}), "
            f"wgpu allocator reserved {mib(mem['allocator_reserved_bytes'])}.", ""]
    return "\n".join(out)


# ----------------------------------------------------------------------
# Browser
# ----------------------------------------------------------------------

class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map,
                      ".wasm": "application/wasm", ".js": "text/javascript", ".mjs": "text/javascript"}

    def log_message(self, *a):
        pass


def browser_tools(args):
    """The node_modules directory that holds Playwright; None when node
    already finds one."""
    found = subprocess.run([tool("node"), "-e", "require.resolve('playwright')"], cwd=args.tools_probe,
                           capture_output=True).returncode == 0
    if found:
        return None
    tools = Path(args.tools)
    modules = tools / "node_modules"
    if not (modules / "playwright").exists():
        run([tool("npm"), "install", "--prefix", str(tools), "--no-save", "--package-lock=false", PLAYWRIGHT])
    if args.channel == "chromium":
        run([str(modules / ".bin" / ("playwright.cmd" if WINDOWS else "playwright")), "install", "chromium"])
    return modules


def web(args, kinds, report):
    if not args.skip_build:
        run([tool("npx"), "--yes", WASM_PACK, "build", "crates/web", "--release", "--target", "web", "--locked"],
            cwd=ROOT)
    modules = browser_tools(args)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Handler, directory=str(WEB)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    env = {**os.environ, "BENCH_BROWSER_CHANNEL": args.channel}
    if modules:
        env["NODE_PATH"] = str(modules)
    try:
        for kind in kinds:
            runs = []
            for r in range(args.runs):
                print(f"\n== browser {kind}, run {r + 1} of {args.runs}", flush=True)
                url = (f"http://127.0.0.1:{server.server_address[1]}/monotonic-zoom-bench.html?samples={args.samples}"
                       f"&type={kind}&frames={args.frames}&views={args.views}&raf_ms={args.raf_ms}")
                lines, memory = run_measured([tool("node"), str(ROOT / "ci" / "monotonic_zoom_browser.cjs"), url],
                                             env=env, tree=True)
                result = tagged(lines, "RESULT")[0]
                result["process_memory"] = memory
                runs.append(result)
                if result.get("error"):
                    report["web"][kind] = runs
                    raise RuntimeError(f"the {kind} page failed: {result['error']}")
            report["web"][kind] = runs
    finally:
        server.shutdown()


def web_table(kind, runs):
    good = [r for r in runs if r.get("views") and not r.get("error")]
    failed = [r["error"] for r in runs if r.get("error")]
    if not good:
        return f"### Browser, {kind}\n\nFailed: {'; '.join(failed)}\n"
    adapter = good[0].get("adapter") or {}

    def med(view, key):
        vals = [v[key] for r in good for v in r["views"] if v["view"] == view]
        return statistics.median(vals)

    out = [f"### Browser, {kind} ({good[0]['browser']}; {adapter.get('vendor', '?')} "
           f"{adapter.get('architecture', '')} {adapter.get('description', '')}), median of {len(good)} runs",
           "",
           "| Samples in view | setMonotonic p50 (copy + CPU) | frame() p50 | GPU wait p50 | serial frame p50 | p95 | serial frames/s | on-screen frames/s (rAF) | rAF p95 |",
           "| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for view in [v["view"] for v in good[0]["views"]]:
        out.append(f"| {view:,} | {med(view, 'set_p50_ms'):.2f} ms | {med(view, 'frame_call_p50_ms'):.2f} ms "
                   f"| {med(view, 'gpu_p50_ms'):.2f} ms | {med(view, 'frame_p50_ms'):.2f} ms | {med(view, 'frame_p95_ms'):.2f} ms "
                   f"| {med(view, 'fps'):.1f} | {med(view, 'raf_fps'):.1f} | {med(view, 'raf_p95_ms'):.1f} ms |")
    first = [r["first"]["drawn_ms"] for r in good]
    mem = good[0]["memory"]
    gpu = mem["gpu"] or {}
    pool = (gpu.get("pool") or {}).get("capacity_bytes", 0)
    pm = max(r["process_memory"]["peak_tree_rss_bytes"] for r in good)
    one = max(r["process_memory"]["peak_largest_process_rss_bytes"] for r in good)
    out += ["",
            f"First full view drawn (first call of the page until the series is on screen): "
            f"{statistics.median(first):.0f} ms ({min(first):.0f}–{max(first):.0f}); "
            f"samples generated in JS in {good[0]['generate_ms'] / 1e3:.1f} s.",
            f"Memory: samples {mem['data_bytes'] / 2**30:.2f} GiB (JS typed array), wasm memory "
            f"{mem['wasm_memory_bytes'] / 2**20:.1f} MiB, figgy GPU {gpu.get('total_bytes', 0) / 2**20:.1f} MiB "
            f"(pool {pool / 2**20:.1f} MiB); "
            f"browser processes peak {pm / 2**30:.2f} GiB in all, largest one {one / 2**30:.2f} GiB.", ""]
    out += [f"A run failed and is left out: {e}" for e in failed]
    return "\n".join(out)


# ----------------------------------------------------------------------

def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--samples", type=float, default=1e9)
    p.add_argument("--types", default="auto",
                   help="comma separated i16,f32; auto = i16, and f32 when the RAM holds it twice over")
    p.add_argument("--views", default=VIEWS)
    p.add_argument("--frames", type=int, default=20, help="timed frames per view (one more warms up)")
    p.add_argument("--threads", type=int, default=None,
                   help="native: the renderer's monotonic threads (default: its own, the machine's threads up to 4)")
    p.add_argument("--runs", type=int, default=3, help="fresh processes per type")
    p.add_argument("--raf-ms", type=int, default=2000, help="browser: on-screen frames per view, in ms")
    p.add_argument("--native-only", action="store_true")
    p.add_argument("--web-only", action="store_true")
    p.add_argument("--skip-build", action="store_true", help="browser: reuse crates/web/pkg")
    p.add_argument("--channel", default="chrome", help="browser: chrome (installed Chrome) or chromium")
    p.add_argument("--tools", default=str(Path(os.environ.get("TMPDIR") or os.environ.get("TEMP") or "/tmp")
                                          / "figgy-bench-tools"))
    p.add_argument("--out", default=None)
    args = p.parse_args()
    args.samples = int(args.samples)
    args.tools_probe = str(Path(args.tools).parent)

    info = machine()
    if args.types == "auto":
        kinds = ["i16"]
        if info["ram_bytes"] and info["ram_bytes"] >= 2 * args.samples * 4 + 4 * 2**30:
            kinds.append("f32")
    else:
        kinds = [k.strip() for k in args.types.split(",")]
    out = Path(args.out or ROOT / "target" / "monotonic-zoom" /
               f"{re.sub(r'[^A-Za-z0-9_.-]', '_', info['host'])}-{dt.datetime.now():%Y%m%d-%H%M%S}")
    out.mkdir(parents=True, exist_ok=True)
    report = {"machine": info, "samples": args.samples, "views": args.views, "frames": args.frames,
              "threads": args.threads,
              "runs": args.runs, "native": {}, "web": {}}
    print(json.dumps(info), flush=True)
    failures = []
    for name, fn, skip in (("native", native, args.web_only), ("web", web, args.native_only)):
        if skip:
            continue
        try:
            fn(args, kinds, report)
        except Exception as e:
            failures.append(f"{name}: {e}")
            print(f"!! {name} failed: {e}", flush=True)
        (out / "results.json").write_text(json.dumps(report, indent=2))

    ram = f"{info['ram_bytes'] / 2**30:.0f} GiB" if info["ram_bytes"] else "?"
    md = [f"## Monotonic zoom bench on {info['host']}", "",
          f"{info['cpu']}, {info['cores']} cores, {ram} RAM, {info['os']}, commit {info['commit']}. "
          f"{args.samples:,} samples, one channel, 1280x720 px, {args.frames} timed frames per view, "
          f"{args.runs} fresh processes per type."
          + "".join(f" Native {k} reduced on up to {r[0].get('threads')} threads."
                    for k, r in report["native"].items() if r), ""]
    md += [native_table(k, r) for k, r in report["native"].items() if r]
    md += [web_table(k, r) for k, r in report["web"].items() if r]
    md += [f"Failed: {f}" for f in failures]
    (out / "results.md").write_text("\n".join(md) + "\n", encoding="utf-8")
    print("\n" + "\n".join(md))
    print(f"\nresults: {out}")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()

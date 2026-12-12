"""TEMPORARY: compile naga's HLSL per entry with the pinned DXC and report DXIL size."""
import hashlib, io, os, re, subprocess, sys, time, zipfile, urllib.request
from pathlib import Path
here = Path(__file__).parent
tools = Path(os.environ.get("RUNNER_TEMP", ".")) / "dxc-diag"
url = "https://github.com/microsoft/DirectXShaderCompiler/releases/download/v1.9.2602.24/dxc_2026_05_27.zip"
data = urllib.request.urlopen(url, timeout=120).read()
assert hashlib.sha256(data).hexdigest() == "cf658aacf070d3045e31b8f1f8a696c2945f37c1095019481ef7c513368db3b4"
with zipfile.ZipFile(io.BytesIO(data)) as z:
    for m in ["bin/x64/dxc.exe", "bin/x64/dxcompiler.dll", "bin/x64/dxil.dll"]:
        tools.mkdir(parents=True, exist_ok=True)
        (tools / Path(m).name).write_bytes(z.read(m))
dxc = str(tools / "dxc.exe")
jobs = []
for f in sorted((here / "hlsl").glob("*.hlsl")):
    name = f.stem
    if name.startswith("line_"):
        jobs.append((f, "vs_main", "vs_6_0"))
    else:
        jobs.append((f, "vs_value_label", "vs_6_0"))
        jobs.append((f, "pick_value_labels", "cs_6_0"))
        if name.startswith("base_"):
            jobs.append((f, "vs_category_bars", "vs_6_0"))
            jobs.append((f, "pick_category_bar", "cs_6_0"))
print("| file | entry | DXC ms (median of 3) | DXIL instructions | basic blocks | loops | allocas | calls | DXIL container bytes |")
print("|---|---|---:|---:|---:|---:|---:|---:|---:|")
for f, entry, target in jobs:
    times = []
    for _ in range(3):
        out = tools / "o.dxil"
        lst = tools / "o.ll"
        t = time.perf_counter()
        r = subprocess.run([dxc, "-T", target, "-E", entry, "-HV", "2021", "-Wno-parentheses-equality", "-Fo", str(out), "-Fc", str(lst), str(f)], capture_output=True, text=True)
        times.append((time.perf_counter() - t) * 1e3)
        if r.returncode:
            print(f"| {f.stem} | {entry} | FAILED | {[l for l in r.stderr.splitlines() if 'error' in l][:3]!r} |")
            break
    else:
        text = lst.read_text(errors="replace")
        body = text[text.find("define void @"):]
        body = body[:body.find("\n}\n")]
        ins = [l for l in body.splitlines() if l.startswith("  ") and not l.strip().startswith(";")]
        blocks = len(re.findall(r"^\d+:|^; <label>", body, re.M)) + 1
        loops = len(set(re.findall(r"!llvm\.loop !(\d+)", body)))
        allocas = sum(1 for l in ins if " alloca " in l)
        calls = sum(1 for l in ins if " call " in l)
        times.sort()
        print(f"| {f.stem} | {entry} | {times[1]:.0f} | {len(ins)} | {blocks} | {loops} | {allocas} | {calls} | {out.stat().st_size} |")
    sys.stdout.flush()

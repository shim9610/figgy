# Web bench

A repeatable browser bench for the web package: column upload time
(f32 and f64), wasm and JS heap memory, the first frame and pan/zoom
frames, for one or more builds side by side.

```sh
# Build the revisions to compare (needs the wasm32-unknown-unknown target
# and the wasm-bindgen CLI of Cargo.lock).
node ci/web_bench/build.cjs before=origin/integration/0.20 after=HEAD
# Run them in the installed Chrome on the machine's GPU.
BENCH_CHANNEL=chrome node ci/web_bench/run.cjs --sizes 1e6,1e7,5e7 --reps 3
```

`run.cjs` prints a Markdown table (medians of the reps) and writes every
rep to `target/web-bench/results.json`. Each case runs in a fresh browser,
and the reps alternate the builds. Options: `--variants`, `--pages`,
`--sizes`, `--dtypes`, `--reps`, `--frames` (pan/zoom frames, default 40)
and `--draw 0` (upload only, for a software adapter). Environment:
`BENCH_CHANNEL` (`chrome`, `msedge`; Playwright's Chromium when unset),
`BENCH_HEADLESS=0`, `BENCH_ARGS` (extra Chromium flags; in a container
without a GPU: `--enable-unsafe-swiftshader --ignore-gpu-blocklist` under
`xvfb-run -a` with `BENCH_HEADLESS=0`), `BENCH_VERBOSE=1` (page console).

Comparison pages: `node ci/web_bench/fetch_libs.cjs` fetches the latest
Plotly.js (`plotly.js-dist-min`) and ChartGPU (`chartgpu`) from npm into
`target/web-bench/lib` (or pass `name@version`), then
`run.cjs --pages figgy,chartgpu,plotly`. Plotly draws a `scattergl` line
trace and ChartGPU a line series from column typed arrays with its default
sampling and LOD, each as its own docs recommend for large data; compare
the "upload to first frame" column, which counts what a library defers
from the handoff to its first drawn frame.

On every range change the figgy page also writes the axis's `major_spacing`
(the 1, 2, 5 x 10^k step figgy's own range helpers write), as the other
libraries pick their ticks automatically. `setConfig` keeps the spacing a
host leaves unchanged, so a page that edits only `min` and `max` keeps the
default 0.2 and draws up to 1,000 major and 4,000 minor grid lines at some
zoom levels: those were the fixed-step CPU spikes of the first comparison.

Start-up is outside every timer: the figgy page waits for the compiles
its renderer queues at create and draws a two-point line once, as the
ChartGPU page draws an empty line series, and both report it as
`startup_ms`. Before this, the figgy upload and first frame carried about
200 ms of start-up compiles whatever the data size. `--settle <ms>`
(figgy page) idles before each pan frame, outside its timer, to tell CPU
cost from waits on the browser's GPU process.
`--quiet 1` (figgy page) waits, outside every timer, for the background
compiles of the rest of the renderer's shader set (#299) before the pans;
without it those compiles run during the first pans.
`--canvas WxH` sizes every page's chart (default 1200x700 CSS px at device
pixel ratio 1): a frame whose GPU time follows the area is fragment-bound.
Every page reports `frames`, each pan frame in order (the figgy page adds
its split), so libraries compare at the same zoom step.

A case is `pages/<page>.html?n=&dtype=&variant=&frames=&draw=`. The data
(`makeData`), the pan/zoom path (`viewAt`) and the result keys come from
`pages/common.js`, so a page for another library (Plotly.js, ChartGPU)
draws the same data, reports through `report`, and lands in the same
table.

Sizes the device cannot hold are reported as errors, not skipped: an f64
column takes 8 bytes per value in the pool and again in its staging
buffer while it uploads.

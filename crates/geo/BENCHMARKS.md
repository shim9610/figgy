# Map benchmarks

Published benchmarks of the figgy map pipeline (#699, section 10 and phase 6)
against MapLibre on the same data. They were measured in the cloud container
on lavapipe and on Chromium with SwiftShader, which are CPU renderers. The
maintainer's Mac (Metal) run is listed separately; it is the one to read for
GPU behaviour.

## What is measured

Every run flies the same scripted path: 240 steps natively, 60 in the browser,
panning and zooming between two cameras. It then draws four views next to the
flight's end, 1.2 screens away diagonally. No frame has drawn these views yet,
so each is drawn twice:

| Column | Meaning |
| --- | --- |
| first frame | Engine start to the first view drawn: figgy registers the chart, creates pipelines and uploads the first tiles; MapLibre loads the style and the first tiles. |
| frame median, p99 | One flight step: camera change to a finished frame, GPU work included. figgy waits for its submitted work; MapLibre Native's `render` includes its readback, and in the browser MapLibre GL JS waits for `idle` and a 1-pixel `readPixels`. |
| cold, warm | The new view drawn the first time (its tiles loaded) and the second time (resident). |
| tile load | Cold minus warm per view, median: the cost of making a view's new tiles drawable. figgy copies FGM payloads unchanged into its GPU arena; MapLibre decodes MVT, builds buckets and uploads them. |
| RSS | Peak resident memory: the process natively, every Chromium process summed in the browser. |

Every figure is the median of three runs, and the range of the three is in brackets. The engines were run alternately, so a slow phase of the machine affects both.

## Data

| Set | Source | figgy archive | MVT directory |
| --- | --- | --- | --- |
| Natural Earth countries | `ne_10m_admin_0_countries` (13.3 MB GeoJSON) | levels 0–7, 11 370 tiles, 19 MB | 53 MB |
| Natural Earth roads | `ne_10m_roads` (50.5 MB) | levels 0–7, 3 710 tiles, 18 MB | 51 MB |
| Natural Earth places | `ne_10m_populated_places_simple` (4.9 MB) | levels 0–7, 3 801 tiles, 1.6 MB | 8.7 MB |
| Seoul (OSM) | BBBike extract `Seoul.osm.pbf` (53 MB): buildings, roads, named POIs (196 MB GeoJSON) | levels 0–14, 1 201 tiles, 121 MB | 171 MB |

- figgy: `cargo run --release -p figgy-geo --example import -- --max-zoom 7` (Natural Earth) or `--max-zoom 14` (Seoul).
- MapLibre: `tippecanoe -z7 -r1 --no-tile-compression -e DIR` (Natural Earth), and `tippecanoe -z14 -Z0 -r1 --no-tile-size-limit --no-feature-limit --no-tile-compression -e DIR -L buildings:… -L roads:… -L pois:…` (Seoul).
- Natural Earth flight: (−20°, 20°) at zoom 1 to (10°, 48°) at zoom 7.
- Seoul flight: (126.98°, 37.56°) at zoom 10 to (127.03°, 37.50°) at zoom 15, so the last steps overzoom the deepest level.
- The same style everywhere: fills (no antialiasing for MapLibre), 1 px outlines and lines, 2.5 px points, on a 1920 × 1080 target.

## Results: lavapipe (native)

Mesa 25.2.8 lavapipe, 4 vCPU Xeon @ 2.3 GHz, figgy `map_bench` against MapLibre Native 6.4.1 (`xvfb-run`, llvmpipe GL).

| Set | Engine | First frame | Frame median | Frame p99 | Cold | Warm | Tile load | RSS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Empty | figgy | 0.105 s | 2.08 ms | 2.62 ms | 2.22 ms | 2.14 ms | 0.15 ms | 134 MiB |
| | MapLibre | 0.043 s | 4.56 ms | 7.37 ms | 4.66 ms | 3.58 ms | 0.71 ms | 250 MiB |
| Countries | figgy | 0.160 s | 28.1 ms (26.1–29.0) | 61.8 ms | 9.93 ms | 8.36 ms | **0.88 ms** | **204 MiB** |
| | MapLibre | 0.159 s | 23.5 ms (21.0–24.4) | 58.7 ms | 15.2 ms | 9.69 ms | 4.66 ms | 367 MiB |
| Roads | figgy | 0.319 s | 50.5 ms (46.8–50.5) | 197 ms | 17.7 ms | 17.4 ms | **0.50 ms** | **278 MiB** |
| | MapLibre | 0.290 s | 38.4 ms (33.3–38.6) | 123 ms | 14.7 ms | 9.36 ms | 4.38 ms | 488 MiB |
| Places | figgy | 0.130 s | **3.83 ms** (3.60–4.79) | 27.5 ms | 2.51 ms | 2.21 ms | **0.26 ms** | **157 MiB** |
| | MapLibre | 0.070 s | 5.85 ms (5.08–6.27) | 13.8 ms | 5.42 ms | 4.24 ms | 1.35 ms | 275 MiB |
| Seoul | figgy | **0.809 s** | 669 ms (658–678) | 1013 ms | 51.4 ms | 51.2 ms | **1.06 ms** | **434 MiB** |
| | MapLibre | 1.34 s | 338 ms (336–384) | 729 ms | 34.5 ms | 23.9 ms | 13.4 ms | 1401 MiB |

Seoul at a fixed zoom, one run each, frame median: at zoom 11 figgy takes 993 ms and MapLibre 702 ms (1.4×); at zoom 13, 566 ms and 211 ms (2.7×).

## Results: Chromium with SwiftShader (browser)

Chromium 158 (Playwright) with SwiftShader, 60 flight steps. figgy runs on WebGPU through `FiggyPage` (web `map` feature, archive read from memory through `fetchRange`); MapLibre GL JS 5.24.2 runs on WebGL and reads tiles from a loopback HTTP server. Both pages ran in the same browser build.

| Set | Engine | First frame | Frame median | Frame p99 | Cold | Warm | Tile load | Browser RSS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Countries | figgy | 1.39 s | 175 ms (160–189) | 430 ms | 157 ms | 72 ms | 88 ms | 1241 MiB |
| | MapLibre | 1.18 s | 102 ms (80–108) | 466 ms | 156 ms | 65 ms | 98 ms | 1268 MiB |
| Roads | figgy | 1.47 s | 238 ms (225–239) | 671 ms | 189 ms | 70 ms | 103 ms | 1325 MiB |
| | MapLibre | 1.54 s | 135 ms (134–139) | 822 ms | 153 ms | 70 ms | 95 ms | 1438 MiB |
| Places | figgy | 1.08 s | 69 ms (68–70) | 164 ms | 76 ms | 42 ms | **33 ms** | 1224 MiB |
| | MapLibre | 0.61 s | 51 ms (46–53) | 202 ms | 146 ms | 49 ms | 100 ms | 1195 MiB |
| Seoul | figgy | **3.07 s** | 1198 ms (1135–1210) | **3897 ms** | 324 ms | 134 ms | 204 ms | **1428 MiB** |
| | MapLibre | 4.84 s | 913 ms (829–1012) | 5518 ms | 251 ms | 77 ms | 181 ms | 2034 MiB |

## Reading the numbers

- **Memory and tile loads are figgy's lead, on every set.** Natively, figgy uses 1.7–3.2× less memory and makes new tiles drawable 4–13× faster, because a tile is one unchanged copy into the GPU arena with no decoding. In the browser, Seoul uses 0.6 GB less than MapLibre GL JS.
- **On CPU rasterizers, figgy's frames are slower once the data is dense.**
  - Natively, figgy's frames are 1.2–1.3× slower for Natural Earth countries and roads. Places are faster than MapLibre.
  - Seoul is 2× slower over the flight and 2.7× slower at zoom 13.
  - figgy's deepest level keeps every vertex up to the quantization grid (section 3 of #699), and the level above it simplifies at half a pixel, where tippecanoe also snaps to its 4096 grid. So at zooms 13–15 figgy sends more geometry, and on lavapipe and SwiftShader every vertex and covered pixel is CPU work.
  - On a real GPU this cost does not show: on an M4, figgy draws the Seoul flight 2.2× faster than MapLibre Native (see Mac below), so dense levels need no geometry budget for now.
- **Browser tile loads were an extra frame, now fixed.** In the browser, figgy's tile load (cold minus warm) cost 33–204 ms in the table above, against 0.3–1.1 ms natively. Profiling a cold view ([#699 comment](https://github.com/shim9610/figgy/issues/699#issuecomment-8033015747)) found it was not loading. The fetch from memory, the copies into wasm and the GPU upload together took a few milliseconds. The rest was an extra full frame drawn with fallback tiles before the fetch, in which each pending tile drew its ancestor in its own scissor. [#757](https://github.com/shim9610/figgy/pull/757) draws each ancestor once and, when the tiles come at once, draws the view in one frame. It cut the tile load from 359 to 6 ms on Seoul and from 121 to 2 ms on Natural Earth countries (SwiftShader, 1080p, medians of 3 alternating runs against integration/0.20 at c551de78). The table above predates that change.

## Mac (Metal)

Apple M4 (Mac mini), macOS 27.2.1, figgy `map_bench` against MapLibre Native 6.4.1 (Node 22), 1920 × 1080, integration/0.20 at 30df3b9f, 2026-12-25. Seoul flight, medians of 3 alternating runs; fixed zooms one run each. RSS is the maximum resident set size from `/usr/bin/time -l` for both engines.

| Seoul | Engine | First frame | Frame median | Frame p99 | Cold | Warm | Tile load | Peak RSS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Flight | figgy | **0.044 s** | **4.44 ms** | **11.5 ms** | **1.16 ms** | **0.73 ms** | **0.43 ms** | **234 MiB** |
| | MapLibre | 0.448 s | 9.97 ms | 121 ms | 15.8 ms | 3.59 ms | 12.2 ms | 1558 MiB |
| Zoom 11 | figgy | 0.040 s | **6.70 ms** | 10.0 ms | 0.58 ms | 0.34 ms | 0.24 ms | **231 MiB** |
| | MapLibre | 0.476 s | 18.6 ms | 25.1 ms | 3.79 ms | 3.05 ms | 1.63 ms | 695 MiB |
| Zoom 13 | figgy | 0.041 s | **5.01 ms** | 6.28 ms | **3.27 ms** | 1.99 ms | **1.28 ms** | **230 MiB** |
| | MapLibre | 0.11 s | 6.04 ms | 8.51 ms | 52.0 ms | 4.90 ms | 47.3 ms | 492 MiB |

MapLibre's empty frame is 3.06 ms (p99 4.77 ms, 160 MiB); its frame includes a readback. On the GPU the Seoul set that was 2× slower on lavapipe draws 2.2× faster than MapLibre Native over the flight, with a tenth of the p99, a twenty-eighth of the tile load and 6.7× less memory.

The earlier Natural Earth run (M4, 2026-12-23, 1080p, frame median, figgy against MapLibre Native) was:
- empty: 0.48 against 3.06 ms;
- countries: 0.76 against 3.52 ms;
- roads: 0.87 against 3.41 ms;
- places: 0.55 against 3.18 ms.

Subtracting each engine's empty frame, the roads frame is +0.37 against +0.35 ms.

## Reproducing

- **Native, figgy:**
  ```text
  cargo run --release -p figgy-geo --example map_bench -- ARCHIVE 1920 1080 --path LON,LAT,ZOOM:LON,LAT,ZOOM
  ```
  Run it with `VK_ICD_FILENAMES` set to lavapipe's ICD for the CPU numbers. `peak_rss_mib` is read from `/proc` and is `null` elsewhere; on macOS, run under `/usr/bin/time -l` and read its maximum resident set size.
- **Native, MapLibre:**
  ```text
  npm install @maplibre/maplibre-gl-native@6.4.1
  xvfb-run -a node bench/maplibre_native.js DIR LAYERS 1920 1080 LON,LAT,ZOOM:LON,LAT,ZOOM
  ```
  `BENCH_EMPTY=1` draws only the background. On macOS, drop `xvfb-run -a`. The 6.4.1 binaries cover Node up to 22, so use Node 22 there. Set `NODE_PATH` to the `node_modules` folder when the script runs from another directory.
- **Browser:**
  1. Copy `bench/browser/` to a scratch folder.
  2. In that folder, run `npm install maplibre-gl@5`.
  3. Build the web package with the map feature (`cargo build --release -p figgy --target wasm32-unknown-unknown --features map`, then `wasm-bindgen --target web --out-dir pkg`), and copy `crates/web/figgy-chart.js` into the folder.
  4. Run:
     ```text
     xvfb-run -a node run.cjs figgy "archive=ABS_PATH&w=1920&h=1080&steps=60&path=…"
     xvfb-run -a node run.cjs ml "dir=BASE64URL_DIR&layers=…&maxzoom=N&w=1920&h=1080&steps=60&path=…"
     ```
- **OSM layers:** `python3 bench/osm_to_geojson.py Seoul.osm.pbf OUT_DIR` (needs `pip install osmium`).

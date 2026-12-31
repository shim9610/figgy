# figgy for the browser

`crates/web` is figgy's browser product: the wasm-bindgen page (`FiggyPage`)
and the `<figgy-chart>` custom element, which owns a canvas, forwards pointer
events, schedules frames and adapts async calls. It is maintained with the
renderer: every renderer feature ships its wrapper methods.

The library packages on crates.io are `figgy-renderer` 0.19 and
`figgy-model` 0.13. The browser product is the Cargo package `figgy`
0.17.0-beta.1, which has its own version and is named for its generated JS/WASM
filenames. It is built from this repository against the renderer
(0.20.0-beta.1) and model sources in the checkout through path
dependencies (`publish = false`; the publication target is open,
[#57](https://github.com/shim9610/figgy/issues/57)). The `figgy` crate on crates.io and the
`figgy` package on npm are unrelated projects. An application that reuses this
wrapper in its own crate depends on the published renderer with the `serde`
feature, which the wrapper's JSON methods need:

```toml
renderer = { package = "figgy-renderer", version = "0.19", features = ["serde"] }
```

The generated module exports one page class, `FiggyPage` ([#722](https://github.com/shim9610/figgy/issues/722)).
A page owns the GPU device, one renderer, its column pool and every chart on
the page; each chart draws into its own canvas and is addressed by the id the
host gives it. A column belongs to the page, so a column several charts draw
is uploaded and stored once, and the pipelines are compiled once for every
chart. `page.addChart(id, canvas)` adds a chart that draws Cartesian charts,
including polar plots (`Config.polar`; see the
[polar guide](../renderer/POLAR.md)), categorical bars, box plots and radar
charts. `page.addRadialChart(id, canvas, "radial", document, width, height)`
adds a radial chart (including donuts).
`page.addMapArchive(id, { url })` adds a PMTiles map archive read over byte
ranges, and `page.addMapChart(id, canvas, archive, document, width, height)`
a map chart on it (#699): the charts on one archive share its tiles on the
GPU, each tile fetched once
([map charts](../renderer/WASM.md#9-map-charts)). Map charts are the
`map` Cargo feature, off by default (`wasm-pack build -- --features map`);
without it the map calls are refused with `feature_disabled`.
The bio chart calls (#946) build a chart from the page's columns in one
call: `page.setVolcano(id, { fold, log_p, class })`, and `setMaPlot`,
`setManhattan`, `setQqPlot`, `setPaeMatrix`, `setPlddtStructure`,
`setKaplanMeier`, `setForestPlot`, `setSwimmerPlot`, `setSpiderPlot`,
`setEmbedding`, `setRidgelinePlot`, `setBiplot`, `setMutationLollipop`,
`setMirrorSpectrum`, `setSbs96`, `setSequenceLogo`, `setOncoprint`,
`setUpSet`, `setDotPlot`, `setClusteredHeatmap`, `setMsa`,
`setGenomeTracks`, `setKaryotype`, `setLinearSynteny`, `setGenomeDotPlot`,
`setCircos`, `setHicMap`, `setFluorescenceImage`, `setSpatialOmics`,
`setTrajectory`, `setPseudotimeTrends`, `setPhylogeny` and
`setPathwayNetwork`, each taking the
`FiggyBio*` options of `figgy-types.d.ts`. They compute no data: the host
registers the values drawn. They are the `bio` Cargo feature, off by
default (`wasm-pack build -- --features bio`, about 690 KB of wasm);
without it the calls are refused with `feature_disabled`.

The JS module [figgy-chart.js](figgy-chart.js) exports a `FiggyPage` that wraps
the wasm page. Its `page.chart(id)` returns the chart's own object, called
`FiggyChart` in these guides: every chart call under its name, without the id
(`chart.setConfig(config)`), and `free()`, which removes the chart from the
page. `page.radial(id)` returns the radial chart's object, called
`FiggyBoundedChart`. On the wasm page itself a chart call takes the chart id
first (`page.setConfig(id, config)`), and a radial chart's calls are named
`radial…` (`page.radialGetDocument(id)`). Column calls (`registerColumnF32`,
`removeColumn`, `removeColumns`, the uploads) take no chart id: they act on the page's pool.

A long call (an export, a pick, `selectionDetails`, `autoFitAll`, a prewarm,
`releaseUnusedGpuMemory`) does not hold the page while it waits for the GPU:
the wasm page begins it, a step object awaits it, and the page continues it.
The JS page runs those steps and keeps the promise-returning names, so the
other charts keep drawing meanwhile. Streaming (`configureStreaming`,
`renderStreamingChart`) is an experimental feature: a streamed line is drawn
segment by segment, so where its pieces overlap a dense line looks thicker
and a translucent line darker than the same data uploaded as columns (#1028).
The streaming waits
(`cancelStreamingAndWait`, `finishStreamExport` and a streamed chart's pick)
still hold the page; while one runs, the JS page refuses every other call
with `page_busy`.

The renderer keeps an export's pipelines for the next export.
`prepareExport(scale)` (`page.prepareExport(id, scale)`) compiles them
ahead without drawing, for example while an export dialog is open, so the
export that follows starts at once; `releaseExportPipelines()` drops them
(#795). A streamed chart rejects `prepareExport` with `streamed_source`.

Earlier releases opened categorical bar, box plot and radar documents through
`FiggyBoundedChart`. `FiggyChart` now opens them:

- `setCategoricalDocument(document)` reads `CategoricalChart` JSON as category
  bars on a categorical axis.
- `setBoxplotDocument(document)` reads `BoxPlotChart` JSON as box plot series
  that read a record and a ragged outlier column.
- `setRadarDocument(document)` reads `RadarChart` JSON as radar series on a
  polar chart with a categorical angle axis.

Free functions serve an editor before any chart exists (#314):
`defaultConfig()`, `defaultConfigForSeries(series)` (the default
config in the frame of the series' family: no axes for a Feynman diagram,
the Grotrian frame for energy levels, the timeline frame for a chart with
range links, #357),
`validateConfig(config, series?)` (structured
errors with field paths), `normalizeConfig(config)` and
`convertCategoricalDocument` / `convertBoxplotDocument` /
`convertRadarDocument`, which return the converted config and series, the
uploads without their values, the series of each column and notes on every
field the document set that the chart does not carry. Given
`{"chart_area": [x, y, w, h]}` (the chart's chart area) as a second
argument, the conversion is the one the setter installs on that chart, so
a preview and the opened chart agree (#334). Each `set*Document(document,
options?)` returns the same report from the conversion it installs,
and `{"refuse": ["path", ...] | "any"}` makes it throw `code:
"conversion_loss"` with the refused notes, before anything changes, when
the conversion would drop or change a listed path (or any field). See the
[model API for editors](../renderer/WASM.md#model-api).

The three calls replace the chart atomically: a document that fails to
validate, upload, fit or commit rejects with an `Error` whose `stage` names
the step, and the chart stays as it was. `clearSelection()` ends the
element and annotation selections and any drag, `beginColumnUpload(...)`
uploads one column in chunks into a GPU staging buffer and installs it on
`commit(chart)`, `beginColumnsTransaction(...)` stages several chunked
columns and the next Config and Series and installs them together or not at
all (#334), and `inspectStreamingCapabilities(config, series)` checks
a candidate document without changing the chart
([edit safety](../renderer/WASM.md#edit-safety)).

`addRadialChart` takes the `"radial"` family argument. Its `"categorical"`,
`"boxplot"` and `"radar"` families are errors that name the chart call to use
instead, and `FiggyPage.radialFamilies()` returns `["radial"]`
([#315](https://github.com/shim9610/figgy/issues/315); one migration example
per family is in [WASM.md](../renderer/WASM.md#bounded-family-migration)). The `<figgy-chart>` custom
element wraps a chart only. Hosts of a radial chart own its canvas events and
scheduling; see the
[radial chart host API](../renderer/WASM.md#bounded-chart-host).

A radial chart and the Cartesian charts of a page share the page's device,
renderer, device-loss record and memory budget (#313, #722). Removing one
chart never touches another. The radial chart also exports over a
transparent or another background (`exportPngWithBackground`), keeps a
host's own slice labels while it regenerates the automatic ones after an edit
(`text_generated`, `regenerateLabels`), and puts a moved decoration back
(`resetDecorationPosition`).

## Build and run

From the repository root, with Rust 1.99.0 and Node installed:

```bash
rustup target add wasm32-unknown-unknown
npx --yes wasm-pack@0.15.0 build crates/web --release --target web --locked
npx --yes serve crates/web -l 8142
```

Open <http://localhost:8142/> for the interactive histogram, or
<http://localhost:8142/timestamp-demo.html> for timestamp axes. Use a browser
with WebGPU enabled. Localhost is a secure context; remote hosting needs HTTPS.
Opening the HTML directly as a `file:` URL is not the supported flow.

The pages and [figgy-chart.js](figgy-chart.js) load the generated `pkg/` files.
Keep the JavaScript and WASM from the same build together. `pkg/` is generated,
not checked into the source snapshot.

The browser tests (`tests/*_browser.rs`) run in CI's `browser` job, in
Chromium on SwiftShader WebGPU. Run them locally the same way with
[`ci/wasm_browser_test.cjs`](../../ci/wasm_browser_test.cjs) (Playwright
Chromium), as the [CI guide](../../ci/README.md#browser-tests) describes.

The `<figgy-chart>` element has its own test,
[tests/figgy-chart.test.mjs](tests/figgy-chart.test.mjs). It loads
`figgy-chart.js` against a mock kernel, so it needs Node but no build, no
browser and no GPU. The element is an ES module loaded through `node:vm`, which
needs a flag:

```bash
node --experimental-vm-modules --test crates/web/tests/figgy-chart.test.mjs
```

| Source / guide | Purpose |
|---|---|
| [index.html](index.html) | Interactive histogram, bin/stroke controls and PNG, SVG and PDF output |
| [timestamp-demo.html](timestamp-demo.html) | Timestamp data and axis formatting |
| [figgy-chart.js](figgy-chart.js) | `<figgy-chart>` element: host lifecycle, events and Promise adaptation |
| [src/lib.rs](src/lib.rs) and [src/web/](src/web/page.rs) | wasm-bindgen bridge to the renderer: `FiggyPage` in `src/web/page.rs` with its calls in `src/web/page/` (the chart calls, the steps, the canvas surface and the radial chart), the chart's work in `src/web/` (one file per concern) |
| [WASM guide](../renderer/WASM.md) (mostly in Korean; the [streaming contract](../renderer/WASM.md#streaming-contract), the document and monotonic-x line parts of section 7, and section 8, the radial chart host with the annotation layer and Cartesian selection helpers, are in English) | Build, lifecycle, streaming, async export and wrapper methods |
| [JSON reference](SCHEMA.md) | The wrapper's JSON representation of the shared model |

## npm package

The npm package of this product is `figgyplot` (the Cargo package, the
generated files and the API keep the name `figgy`). It is not published yet
([#57](https://github.com/shim9610/figgy/issues/57)).
[ci/npm_package.py](../../ci/npm_package.py) builds it from this crate and
runs `npm pack`; it publishes nothing:

```bash
python3 ci/npm_package.py --pack          # default and full builds
python3 ci/npm_package.py --no-full --pack
```

The package holds two builds with the same API: `import "figgyplot"` (the
default features) and `import "figgyplot/full"` (with `map` and `bio`). Its
manifest and npm README are in [npm/](npm/). Prereleases go out under the
npm dist-tag of their prerelease word (`npm install figgyplot@beta`); the
script refuses a manifest whose `publishConfig.tag` does not match its
version.

## Errors and the element's calling convention

Every value the wrapper and `<figgy-chart>` throw or reject with is an
`Error` with a stable snake_case `code`
([#499](https://github.com/shim9610/figgy/issues/499)), so a host branches on
`error.code` and never parses the message:

- A rule refusal (`setConfig`, `setSeries`, a document call, a fit) has its
  rule's name in snake case: `axis_bounds_order`, `series_id_empty`,
  `fit_padding`. `validateConfig` reports the same codes.
- JSON that does not parse is `json`; a malformed argument is
  `invalid_argument` and an unknown id or index `not_found`; a selection whose
  target is gone is `stale`; an internal invariant is `internal`.
- A memory refusal is `pool_space`, `budget_exceeded`, `device_limit` or
  `allocation_failed`, with `requested_bytes`, `limit_bytes`,
  `largest_free_bytes` and `total_free_bytes` where they apply.
- The element's own refusals are `busy` and `not_ready`; a cancelled
  operation rejects with `name` `"AbortError"` and `code` `"aborted"`.

Extra fields on an `Error` (`stage`, `column`, `series_id`, `label`, the byte
counts) are snake_case. The [WASM guide](../renderer/WASM.md#error-codes)
lists every code.

`<figgy-chart>` and the raw `FiggyChart` take and return objects
([#499](https://github.com/shim9610/figgy/issues/499)): a config, series
list, annotation, document, layer, colour or option argument is a plain
value (JSON text is refused with `invalid_argument`), and every result is one
(`element.getConfig()` is the config object). JSON text stays only in the
document text forms a host stores: `getConfigJson()` / `setConfigJson(text)`
and `getSeriesJson()` / `setSeriesJson(text)`. Every method and member name
is camelCase; long argument lists are option objects
(`beginColumnUpload({ id, length, encoding, sourceRevision?, maxChunkBytes })`,
`configureStreaming({ ... })`, `richTextFromTex(tex, { fontSize })`,
`setMonotonic(source, range)`, `setSubplotArea(index, { x, y, width, height })`,
`setClearColor({ r, g, b, a })`); presets are names
(`applyAxisPreset("OpenOutward")`, `applyColorCycle("Tableau10")`), and
`applyPublication3d()` gives a 3D chart the publication look (#564); and
annotations are addressed by id. A config and each series are written with a
top-level `version` ([SCHEMA.md](SCHEMA.md)). The element also forwards what hosts used
to reach through `element.kernel`: the annotation layer
(`annotations`, `addAnnotation`, `setAnnotation`, `removeAnnotation`,
`dragAnnotation`, `hitAnnotation`, ...), `setCategoricalDocument`,
`setBoxplotDocument` and `setRadarDocument`, `registerRecord`,
`registerRagged`, `registerTriangles` and `registerTree`, `decorationBounds`,
`autoFitSubplot`, `zoomView`, `pressFeynman`, `pressRangeLink` and
`pressEnergyLabel`, all through its busy gate. It holds the snap modifier
itself while Alt (Option) is down on a pointer event; `setSnapModifier(true)`
holds it from elsewhere until the host passes `false`.

The streaming protocol between `figgy-chart.js` and the kernel is internal:
its kernel methods have underscore-prefixed camelCase JS names
(`_requestAutoStreamingChart`, `_autoStreamChartStep`, ...) and the
element no longer exposes them. Hosts stream with `renderChart` /
`renderStreamingChart`. `loadDemo` and `waitSubmittedWork` are
diagnostics built only with the crate's `debug-api` feature
(`wasm-pack build crates/web -- --features debug-api`).

## Readiness and selected values

Await `FiggyPage.create()` before adding a chart; `page.addChart(id, canvas)`
then draws the chart's initial empty frame. Neither waits for a pipeline
compile: the renderer schedules its render pipelines and the browser goes on
compiling them after the chart is on screen. The host calls and awaits nothing for this.
`await chart.prewarmAll()`
remains for a host that wants every pipeline prepared before it goes on.
While a chart's pipelines compile in the background
([#299](https://github.com/shim9610/figgy/issues/299)), a frame draws every
series whose pipelines are ready, with the axes and legend, and leaves the others
out; `frame()` draws again as soon as one of them has compiled, so a chart fills in
without host calls. `chart.frameComplete()` tells whether the last frame drew every
series, and `chart.pipelineStatus()` returns `{ screen: { total, ready, compiling,
failed }, all: { … }, frame_complete }`: `screen` counts what the chart on screen
needs, and its `total` changes only with the chart. `await chart.seriesReady()` resolves
once a frame draws every series (`firstFrameReady()` also waits for that frame's GPU
work) and `await chart.pipelinesReady()` once every compile has ended; both reject
with an `Error` carrying `label` and `kind` when one failed, and
`chart.pipelineFailures()` lists them as `[{ label, kind, message }]` (`kind`:
`"validation"`, `"internal"`, `"rejected"`, `"device_lost"`, `"cancelled"`).
`<figgy-chart>` has the same methods; its `pipelineStatus()` is the last frame's
snapshot, readable while the chart is busy, and it reports `{ scope:
"renderer.pipelines", stage: "screen complete" }` and then `"all complete"` on the
`figgy-init-progress` event. It starts its picker prewarm once the render pipelines
have compiled. An export always draws the whole chart: it compiles its pipelines
through the browser's asynchronous compiler first. `pickPoint` and `pickData` answer
the ink of the last frame drawn on screen, so a series that frame left out while its
pipelines compiled is not picked; await `chart.seriesReady()` (or
`firstFrameReady()`) before a pick that must see every series. A pick compiles what
it needs itself through the asynchronous compiler (the picker's pipelines, the
nearest-datum kernel and the typed data pick kernels, which a drawn chart has already
queued), so neither an export nor a pick compiles on the page's thread.
No wait holds the page except the streaming waits (#722). `readiness()` returns
a `FiggyReadiness` for the page's compiles ([#315](https://github.com/shim9610/figgy/issues/315)):
its `seriesReady()` and `pipelinesReady()` wait for the same compiles without
drawing, its `status()` (`{ screen, all, disposed }`) is readable meanwhile, and the
host can resize, draw or remove charts while it waits; freeing the page rejects
the wait with an `Error` whose message starts with `"chart disposed"`. See
[Readiness without borrowing the chart](../renderer/WASM.md#readiness-handle).
Every annotation call takes the annotation's `id`, and `annotationIds()`
lists them ([annotation ids](../renderer/WASM.md#annotation-ids)).

## TypeScript

`figgy-types.d.ts` declares every document and result type the API takes
and returns (`FiggyConfig`, `FiggySeriesConfig`, `FiggyAnnotation`,
`FiggyDataPick`, `FiggyRenderWarning`, ...), and the generated
`pkg/figgy.d.ts` embeds it, so each kernel method is typed with them.
`figgy-chart.d.ts` declares the `<figgy-chart>` element
(`FiggyChartElement`, its events and its methods). The declarations are
written by hand and held to real outputs: `src/typescript_samples.rs` writes
the default config, the config and series of every family, the released
documents read and saved again, themes, picks, reports and layouts into
`tests/types/samples.ts`, and `tests/typescript.test.mjs` type-checks it and a
host's use of the element with `tsc --strict`:

```sh
cargo test -p figgy --lib typescript_samples           # the samples are current
node --test crates/web/tests/typescript.test.mjs       # they type-check
```

After a model or wrapper change, rewrite the samples with
`FIGGY_BLESS_TYPES=1 cargo test -p figgy --lib typescript_samples` and update
`figgy-types.d.ts` until they type-check.

The string unions the wrapper hands out (the error `code`,
`FiggyDataPick.kind`, `FiggyPipelineFailure.kind`, `FiggyTheme.kind`,
`FiggyDataRenderType` as `getSeries` returns it, `shaderSet()` and the
init progress event's `scope` and `stage`) describe what this release
produces and may gain members in minor and patch releases. A host that
switches on one keeps a default branch instead of an exhaustive `never`
check ([output unions](../renderer/WASM.md#output-unions)). An optional
argument is declared optional (`validateConfig(config, series?)`,
`set*Document(document, options?)`, `inspectDocumentLayout(config?,
surfaceWidth?, surfaceHeight?)`, `FiggyPage.create(options?)`).

A chart starts on the basic shader set, which draws rectangular charts with
linear and logarithmic axes, and moves itself to the full set when its config
first has an axis break, a probability axis or polar coordinates
([#299](https://github.com/shim9610/figgy/issues/299)). A host that knows it
will show such a chart creates the page on the full set, so the basic set is
not compiled first and discarded:
`await FiggyPage.create({ shaders: "full" })`, or
`<figgy-chart shaders="full">`. The shader set and the compiled pipelines
belong to the page, so every chart on it moves together. The options are
`shaders` (`"basic"`, the default, or `"full"`) and `onProgress` (a
`FiggyInitProgressCallback` that receives `{ scope, stage, phase }`); any other option, including the beta spelling
`on_progress`, or value is refused with an `Error` (`code`
`"invalid_options"`) that names it. `chart.shaderSet()` and `element.shaders` read the current
set; `chart.requireShaderSet("full")` and `element.shaders = "full"` move a
ready chart up early. A chart never goes back to the basic set.
After installing data/configuration, `await chart.firstFrameReady()` submits
that state and waits for GPU completion. For the radial chart, creation
prepares the document, and the host must explicitly await
`view.firstFrameReady()` before presenting the chart as ready. Device loss or
rejected GPU completion must be treated as initialization failure.

A raw Cartesian host can inspect its current typed selection with
`await chart.selectionDetails()`. Histogram results include the
selected bin's boundaries, stored value and orientation; a category bar
reports its `category_id`, `category_label`, `value`, `direction` and `mode`.
Points report their
index and coordinates, plus `color_value` / `size_value` when the series has a
point color or size map, and with a size map also `mapped_radius_px` (the
radius `PointSizeMap::radius_px` gives that value, in logical pixels; `null`
for a non-finite value) and `size_hidden` (`true` when the value is not finite
and the draw skips the marker); matrix cells report their indices, coordinates and
cell value; vector series report their `u` and `v` components in place of a
value. The call reads back only the selected values, not whole columns.
`chart.stepSelection(dx, dy)` moves the selection through resident data:
points (point-vector arrows included), histogram bins, category bars (along
the categories and across the series of the bar group) and matrix cells
(grid-vector cells included). `<figgy-chart>` forwards both
([#468](https://github.com/shim9610/figgy/issues/468)): its
`selectionDetails()` holds the element's operation gate until the readbacks
resolve, so frames and pointer edits wait for it instead of racing the
read through `element.kernel`. See the
[selection contract](SCHEMA.md#resident-selection-details).

The value labels of category bars, box plots and radar series are pick and
drag targets: `pickPoint` and `pickData` report a label under the pointer
with its `label_id` (`"series:<series_id>:label:<index>"`), and
`pressValueLabel(label_id)` selects it and starts its drag, which
`onMove` continues (writing the series' `labels.offsets`) and `onRelease`
ends. A selected label reports its category, string and offset in
`selectionDetails()`; `stepSelection` does not step it.

An editor on the raw `FiggyChart` can ask the renderer, without changing the
document, the selection or the raster
([#312](https://github.com/shim9610/figgy/issues/312)):
`annotationPreview(item)` (where an annotation that is not added yet would be
drawn, in canvas and document pixels), `convertAnnotationAnchor(item, kind)`
(the same item with `"Data"` or `"Ratio"` anchors at the same drawn position),
`inspectDocumentLayout(config?, surfaceWidth?, surfaceHeight?)` (the
document area, scale and every panel's frame, data area and layer, for the
installed document or a candidate config, on this canvas or at the physical
surface size given without resizing anything), `panelAt(x, y)` (the panel on top at a point), `dataAreaRect()`
(the active layer's exact data area), `legendEntry(series_id)` (one legend row
as the auto legend writes it) and `renderWarnings()` (every warning of the
last frame, including `LegendSymbolMismatch` for a legend symbol that does not
draw the series it names, [#483](https://github.com/shim9610/figgy/issues/483)). The free function
`inspectConfigLayout(config, surfaceWidth, surfaceHeight)`
returns that layout for a candidate without a chart, and equals what a chart
with that surface reports ([#334](https://github.com/shim9610/figgy/issues/334)).
The radial `FiggyBoundedChart` has `annotationPreview(item)` too,
with the same contract
([#334](https://github.com/shim9610/figgy/issues/334)). The
[WASM guide](../renderer/WASM.md#editor-queries-figgychart-312) gives the
result shapes and error codes.

A Feynman diagram's parts are pick and drag targets too: `pickPoint`
reports a vertex, a propagator or a label as `{kind: "feynman_vertex" |
"feynman_propagator" | "feynman_label", series_id, index, part?}`, and
`pressFeynman(series_id, kind, index, part)` selects it and starts its drag:
`onMove` moves a vertex (the first drag commits the layout), bends a
propagator or moves a label, and `onRelease` ends it. The wrapper commits a
diagram's layout as its series is registered; `placeFeynmanVertices(series_id)`
commits it again after an edit in place.

Serialize asynchronous operations and keep rendering, pointer edits, resize
and disposal behind the same gate until the operation finishes. This includes
selected-value reads; wasm-bindgen does not queue competing calls. The
[async host guide](../renderer/WASM.md#39-async-메서드와-객체-잠금-필독)
(in Korean) describes the lifecycle contract.

## Dashboard themes and monotonic fills

`applyTheme("dashboard")` and `applyTheme("dashboard-dark")` (and
`applyThemeTo`, `theme(name)` and `FiggyBoundedChart.applyTheme`) take the
light and dark dashboard families ([#527](https://github.com/shim9610/figgy/issues/527),
[#530](https://github.com/shim9610/figgy/issues/530)); `themeNames()` lists
the six families (`gallery`, `cool-slate`, `midnight`, `warm-paper`,
`dashboard`, `dashboard-dark`). Both draw their texts in Figgy Dashboard
Sans through the theme's `typeface` (`FiggyTypeface`: one family for the
titles, the headings, the other texts and the tick labels). The face is
bundled only when the wrapper is built with the Cargo feature
`font-dashboard`, off by default:

```bash
npx --yes wasm-pack@0.15.0 build crates/web --release --target web --locked -- --features font-dashboard
```

Without it the families draw every text in the default face (Liberation
Sans); the colours are the same. A page that registers the font
files itself with `registerFont(bytes)` gets Regular and Bold under
`"Figgy Dashboard Sans"`; the Medium and SemiBold faces the titles and
headings name need the feature, and fall back to the default face without
it.

A monotonic-x line fills to a baseline through its series' `line.fill`
([#532](https://github.com/shim9610/figgy/issues/532)):
`"line": { ..., "fill": { "ToBaseline": 0.0 }, "fill_color": { ... } }` in
the `MonotonicLine` render type of `setMonotonicDocument(config, series)`.
The fill follows every `setMonotonic`, `appendMonotonic`, `resizeMonotonic`,
`fitLayout` and export of the chart as the line does. A fill to another
series (`ToSeries`) is refused with `code` `"monotonic_fill"`.

## Linking a live demo from GitHub

GitHub repository READMEs display images and GIFs but do not execute JavaScript,
WASM or embedded iframes. An interactive chart needs its own page. The files
above can be hosted on an HTTPS static site such as GitHub Pages after building
the matching `pkg/`. Do not publish an empty `pkg/` or link to an unbuilt page.
A link to a repository HTML file opens its source on GitHub, not a running chart.

The repository links no hosted build of these pages.
[figgyplot.com Studio](https://figgyplot.com/) is a separate application built
on the renderer, with its own deployment and UI.

## 한국어 안내

이 디렉터리는 figgy의 브라우저용 제품이다. wasm-bindgen 페이지(`FiggyPage`)와
`<figgy-chart>` 사용자 정의 요소가 캔버스·이벤트·비동기 호출을 연결한다. 렌더러와 함께 관리하므로
렌더러에 기능을 더하면 래퍼 메서드도 함께 더한다. WASM으로 컴파일되는 렌더러와 이 래퍼는
서로 다른 계층이며, 페이지나 `<figgy-chart>`가 모든 Rust 차트 API를 제공하지는 않는다.

페이지 하나가 GPU 장치, 렌더러 하나, 컬럼 풀, 페이지의 모든 차트를 가진다([#722](https://github.com/shim9610/figgy/issues/722)).
차트마다 자기 캔버스에 그리고, 호스트가 붙인 id로 찾는다. 컬럼은 페이지에 속하므로 여러 차트가 그리는
컬럼도 한 번만 올리고 한 번만 저장하며, 파이프라인도 모든 차트를 위해 한 번만 컴파일한다.
`page.addChart(id, canvas)`는 직교 좌표 차트를, `page.addRadialChart(id, canvas, "radial", document, width, height)`는
원형 차트를 더한다. `page.addMapArchive(id, { url })`는 범위 요청으로 읽는 PMTiles 지도 아카이브를,
`page.addMapChart(id, canvas, archive, document, width, height)`는 그 아카이브의 지도 차트를 더한다.
한 아카이브의 차트들은 GPU의 타일을 함께 쓰고, 타일마다 한 번만 받는다. 지도 차트는 기본으로 꺼진 Cargo 기능
`map`이다(`wasm-pack build -- --features map`). 끄고 빌드하면 지도 호출은 `feature_disabled`로 거부된다. 바이오 차트 호출(`page.setVolcano(id, { fold, log_p, class })` 등 34종, #946)은 페이지 컬럼으로 차트를 한 번에 만들며, 값은 계산하지 않는다. 기본으로 꺼진 Cargo 기능 `bio`이다(`wasm-pack build -- --features bio`, wasm 약 690 KB). 끄고 빌드하면 `feature_disabled`로 거부된다. JS 모듈 `figgy-chart.js`의 `FiggyPage`는 wasm 페이지를 감싸며, `page.chart(id)`가
돌려주는 차트 객체(이 안내서에서 `FiggyChart`라 부른다)는 id 없이 차트 메서드를 그대로 받고 `free()`로
페이지에서 빠진다. `page.radial(id)`가 돌려주는 원형 차트 객체는 `FiggyBoundedChart`라 부른다.
wasm 페이지에서는 차트 메서드가 차트 id를 첫 인자로 받고(`page.setConfig(id, config)`), 원형 차트 메서드는
`radial…` 이름이다(`page.radialGetDocument(id)`). 컬럼 메서드는 페이지의 풀에 작용하므로 차트 id를 받지 않는다.
내보내기·픽·`selectionDetails`·`autoFitAll`·프리웜·`releaseUnusedGpuMemory`처럼 GPU를 기다리는 호출은
페이지를 빌린 채 기다리지 않는다. wasm 페이지가 시작하고, 단계 객체가 기다리고, 페이지가 이어 간다.
JS 페이지가 이 단계를 돌리며 Promise를 돌려주는 기존 이름을 유지하므로, 기다리는 동안에도 다른 차트는
계속 그린다. 스트리밍의 대기 호출(`cancelStreamingAndWait`, `finishStreamExport`, 스트리밍 차트의 픽)은
여전히 페이지를 빌리며, 그동안 JS 페이지는 다른 호출을 `page_busy`로 거부한다.
렌더러는 내보내기 파이프라인을 다음 내보내기를 위해 보관한다. `prepareExport(scale)`
(`page.prepareExport(id, scale)`)은 그리지 않고 미리 컴파일하므로 내보내기 대화상자가 열린 동안
부르면 뒤따르는 내보내기가 바로 시작한다. `releaseExportPipelines()`는 보관한 것을 놓는다(#795).
스트리밍 차트의 `prepareExport`는 `streamed_source`로 거부된다.

원형 차트와 직교 좌표 차트는 페이지의 장치, 렌더러, 장치 손실 기록, 메모리 예산을 함께 쓴다.
한 차트를 빼도 다른 차트에는 영향이 없다. 원형 차트는 투명하거나 다른 색의
배경으로 내보낼 수 있고(`exportPngWithBackground`), 편집 뒤 자동 라벨을 다시 쓰면서 호스트가 쓴
라벨은 그대로 두며(`text_generated`, `regenerateLabels`), 옮긴 장식을 원래 자리로 돌린다
(`resetDecorationPosition`).

Cargo 패키지 `figgy` 0.17.0-beta.1은 렌더러와 별도로 버전을 매기며 이 저장소에서 빌드한다
(`publish = false`, 배포 대상은 아직 정하지 않았다: [#57](https://github.com/shim9610/figgy/issues/57)).
crates.io의 `figgy` 크레이트와 npm의 `figgy` 패키지는 이 프로젝트와 관계없다.
브라우저 테스트(`tests/*_browser.rs`)는 CI의 `browser` 작업이 SwiftShader WebGPU를 쓰는
Chromium에서 실행한다. 로컬에서도 같은 방식으로 `ci/wasm_browser_test.cjs`(Playwright Chromium)로 실행한다.
`<figgy-chart>` 요소 테스트(`tests/figgy-chart.test.mjs`)는 빌드나 브라우저 없이 Node만으로
실행한다: `node --experimental-vm-modules --test crates/web/tests/figgy-chart.test.mjs`.

차트의 파이프라인이 백그라운드에서 컴파일되는 동안([#299](https://github.com/shim9610/figgy/issues/299))
프레임은 파이프라인이 준비된 시리즈와 축·범례를 그리고 나머지는 뺀다. 그 파이프라인의 컴파일이
끝나면 `frame()`이 다시 그리므로 호스트가 호출하지 않아도 차트가 채워진다.
`chart.frameComplete()`는 마지막 프레임이 모든 시리즈를 그렸는지 알려 준다.
`chart.pipelineStatus()`는 `{ screen, all, frame_complete }` 객체로 컴파일 현황을 돌려준다.
`screen`은 지금 화면에 필요한 것만 세며, 그 `total`은 차트가 바뀔 때만 바뀐다.
`await chart.seriesReady()`는 모든 시리즈가 그려지면, `await chart.pipelinesReady()`는 모든
컴파일이 끝나면 풀린다. 둘 다 컴파일이 실패하면 `label`과 `kind`가 담긴 `Error`로 거부되고,
`chart.pipelineFailures()`가 실패 목록(`[{ label, kind, message }]`)을 돌려준다.
`<figgy-chart>`도 같은 메서드를 갖는다. 요소의 `pipelineStatus()`는 마지막 프레임의 스냅샷이라
차트가 바쁠 때도 읽을 수 있고, `figgy-init-progress` 이벤트로 `"screen complete"`와
`"all complete"`를 알린다. 이미지 출력과 피킹은 늘 차트 전체를 그린다.
스트리밍의 대기 호출 말고는 어떤 대기도 페이지를 빌리지 않는다(#722). `readiness()`가 돌려주는
`FiggyReadiness`는 페이지의 컴파일을 다룬다([#315](https://github.com/shim9610/figgy/issues/315)). 이 핸들의 `seriesReady()`와
`pipelinesReady()`는 같은 컴파일을 기다리되 그리지는 않고, 기다리는 동안에도 `status()`
(`{ screen, all, disposed }`)를 읽거나 차트의 크기를 바꾸고 그리고 차트를 뺄 수 있다. 페이지를 해제하면
기다리던 호출이 `"chart disposed"`로 시작하는 `Error`로 거부된다. 주석은 `id`로 찾고 다루며
`annotationIds()`가 그 목록을 돌려준다. 모든 주석 메서드는 인덱스가 아닌 id를 받는다. 생성되는
`.d.ts`는 `figgy-types.d.ts`의 인터페이스(`FiggyConfig`, `FiggyDataPick` 등)로 각 메서드의 인자와 결과를 표시한다.
`FiggyPage.radialFamilies()`는 `["radial"]`을 돌려준다. 범주형 막대·상자 그림·레이더 차트를
차트 설정 메서드로 옮기는 예제는 [WASM.md](../renderer/WASM.md#bounded-family-migration)에 있다.

차트를 만들기 전에 편집기가 쓸 수 있는 독립 함수가 있다(#314). `defaultConfig()`는 기본 설정을,
`defaultConfigForSeries(series)`는 시리즈 계열의 틀을 적용한 기본 설정(파인만 도표는 축 없음,
에너지 준위는 그로트리안 틀, 범위 링크가 있는 차트는 타임라인 틀, #357)을,
`validateConfig(config, series?)`는 거부된 필드의 경로가 담긴 검사 결과를,
`normalizeConfig(config)`는 표준 형태로 다시 쓴 설정을 돌려준다.
`convertCategoricalDocument`, `convertBoxplotDocument`, `convertRadarDocument`는 레거시 문서를
변환한 설정과 시리즈, 값을 뺀 업로드 목록, 컬럼별 시리즈, 그리고 문서에 있었지만 옮기지 못한
필드의 목록(`notes`)을 돌려준다. 두 번째 인자로 `{"chart_area": [x, y, w, h]}`(차트의 차트 영역)를 주면 그 차트에서 설정 메서드가 설치하는 것과 같은 변환을 하므로 미리 보기와 열린 차트가 일치한다(#334). `set*Document(document, options?)`는 설치한 변환과 같은 보고서를 객체로 돌려주고, `{"refuse": ["path", ...] | "any"}`를 주면 변환이 나열한 경로(또는 어떤 필드든)를 버리거나 바꿀 때 아무것도 바꾸기 전에 거부된 notes와 함께 `code: "conversion_loss"`를 던진다. 자세한 내용은 [편집기용 모델 API](../renderer/WASM.md#model-api)를 참고한다.

원시 `FiggyChart` 위의 편집기는 문서·선택·래스터를 바꾸지 않고 렌더러에 물어볼 수 있다
([#312](https://github.com/shim9610/figgy/issues/312)). `annotationPreview(item)`는 아직 넣지 않은
주석이 그려질 자리를 캔버스 픽셀과 문서 픽셀로, `convertAnnotationAnchor(item, kind)`는 그려지는
위치를 지킨 채 앵커를 `"Data"`나 `"Ratio"`로 바꾼 항목을 돌려준다. `inspectDocumentLayout(config?, surfaceWidth?, surfaceHeight?)`는
설치된 문서나 후보 설정의 문서 영역·배율·패널별 프레임·데이터 영역·레이어를 이 캔버스에서, 또는 캔버스를 바꾸지 않고 주어진 물리 표면 크기에서, `panelAt(x, y)`는
그 점에서 맨 위에 있는 패널을, `dataAreaRect()`는 활성 레이어의 정확한 데이터 영역을 돌려준다.
`legendEntry(series_id)`는 자동 범례가 쓰는 한 줄을, `renderWarnings()`는 마지막 프레임의 모든
경고(이름 붙인 시리즈와 다른 범례 기호를 알리는 `LegendSymbolMismatch` 포함, #483)를 돌려준다. 원형 차트의 `FiggyBoundedChart`에도 같은 계약과 JSON의 `annotationPreview(item)`가 있으며,
좌표는 그 차트의 문서 논리 픽셀이다([#334](https://github.com/shim9610/figgy/issues/334)).
차트 없이 쓰는 `inspectConfigLayout(config, surfaceWidth, surfaceHeight)`은 그 표면 크기의 차트와 같은 레이아웃을 돌려준다(#334).
결과 형식과 오류 코드는 [WASM 안내](../renderer/WASM.md#editor-queries-figgychart-312)에 있다.

`setCategoricalDocument`·`setBoxplotDocument`·`setRadarDocument`는 차트를 한 번에 바꾼다.
검사·업로드·축 맞춤·반영 중 어느 단계에서 실패하든 `stage`로 그 단계를 알려 주는 `Error`를 던지고
차트는 그대로 둔다. `clearSelection()`은 장식·주석 선택과 진행 중인 끌기를 끝내고,
`beginColumnUpload(...)`는 컬럼 하나를 조각으로 나눠 GPU 스테이징 버퍼에 쓴 뒤 `commit(chart)`에서
설치한다. `beginColumnsTransaction(...)`은 조각으로 나눈 컬럼 여러 개와 다음 Config·Series를 준비해 두었다가 함께 설치하거나 하나도 설치하지 않는다(#334). `inspectStreamingCapabilities(config, series)`는 차트를 바꾸지 않고 후보 문서의 스트리밍
가능 여부를 검사한다([edit safety](../renderer/WASM.md#edit-safety)).

래퍼와 `<figgy-chart>`가 던지거나 거부하는 값은 모두 바뀌지 않는 snake_case `code`를 가진
`Error`다([#499](https://github.com/shim9610/figgy/issues/499)). 규칙 거부는 규칙 이름을 snake_case로 쓴
코드(`axis_bounds_order` 등, `validateConfig`도 같은 코드)를, 파싱되지 않는 JSON은 `json`을, 잘못된
인자는 `invalid_argument`를, 없는 id나 인덱스는 `not_found`를 쓴다. 메모리 거부는 `pool_space`,
`budget_exceeded`, `device_limit`, `allocation_failed`이고 `requested_bytes`, `limit_bytes`,
`largest_free_bytes`, `total_free_bytes`를 함께 준다. `Error`의 다른 필드도 snake_case다. 요소 자체의
거부는 `busy`와 `not_ready`이고, 취소된 작업은 `name`이 `"AbortError"`, `code`가 `"aborted"`인
`Error`로 거부된다. `<figgy-chart>`와 저수준 `FiggyChart`는 객체를 받고 객체를 돌려준다(#499).
설정·시리즈·주석·문서·레이어·색·옵션 인자는 JSON 문자열이 아닌 값으로 받으며(문자열은
`invalid_argument`로 거부), 결과도 모두 객체다. JSON 문자열은 문서를 저장할 때 쓰는 텍스트 형식
(`getConfigJson` / `setConfigJson`, `getSeriesJson` / `setSeriesJson`)에만 남았다. 메서드와 멤버 이름은
모두 camelCase이고, 긴 위치 인자 목록은 옵션 객체(`beginColumnUpload({ ... })`, `configureStreaming({ ... })`,
`richTextFromTex(tex, { fontSize })`, `setMonotonic(source, range)`, `setSubplotArea(i, { x, y, width, height })`,
`setClearColor({ r, g, b, a })`)로 바뀌었다. 프리셋은 이름(`"OpenOutward"`, `"Tableau10"`)으로 주고, 주석은
id로 가리킨다. 설정과 시리즈는 맨 위에 `version`을 붙여 저장한다. 타입은 `figgy-types.d.ts`와
`figgy-chart.d.ts`에 있고, 실제 출력에 맞는지 `tests/typescript.test.mjs`가 확인한다. 예전에 `element.kernel`로만 쓰던 주석 편집, 레거시 문서 설정, 레코드·래그드·
삼각형 등록, `decorationBounds`, `autoFitSubplot`, `zoomView`, `pressFeynman`,
`pressRangeLink`, `pressEnergyLabel`도 요소가 바쁨 게이트를 거쳐 전달한다. 포인터 이벤트에서
Alt(Option)가 눌려 있으면 요소가 스냅 보조 키를 직접 누른 상태로 둔다. `figgy-chart.js`와 커널 사이의
스트리밍 프로토콜은 내부용이라 JS 이름이 밑줄로 시작하고 요소에서 빠졌다. `loadDemo`와
`waitSubmittedWork`는 `debug-api` 기능으로 빌드할 때만 있다.

차트는 기본 셰이더 세트로 시작하고, 끊긴 축·확률 축·극좌표가 설정에 처음 들어오면 전체 세트로
스스로 올라간다([#299](https://github.com/shim9610/figgy/issues/299)). 처음부터 전체 세트가
필요하면 페이지를 `FiggyPage.create({ shaders: "full" })`로 만들거나 `<figgy-chart shaders="full">`을 쓴다.
셰이더 세트와 컴파일한 파이프라인은 페이지에 속하므로 페이지의 모든 차트가 함께 올라간다.
옵션은 `shaders`(`"basic"`이 기본값, 또는 `"full"`)와
`onProgress`(`{ scope, stage, phase }`를 받는 `FiggyInitProgressCallback`)이고,
베타의 `on_progress`를 포함한 다른 옵션이나 값은 그 이름을 알려 주는 `Error`(`code` `"invalid_options"`)로 거부한다.

래퍼가 내주는 문자열 합집합(오류 `code`, `FiggyDataPick.kind`, `FiggyPipelineFailure.kind`,
`FiggyTheme.kind`, `getSeries`가 돌려주는 `FiggyDataRenderType`, `shaderSet()`, 초기화 진행 이벤트의
`scope`와 `stage`)은 이 릴리스가 내는 값이며, 마이너·패치 릴리스에서 값이 늘어날 수 있다. 이 값으로
분기하는 호스트는 모든 경우를 다룬다고 `never`로 검사하지 말고 기본 분기를 둔다
([출력 합집합](../renderer/WASM.md#output-unions)). 생략할 수 있는 인자는 `.d.ts`에서도 선택 인자로
표시한다(`validateConfig(config, series?)`, `set*Document(document, options?)`,
`inspectDocumentLayout(config?, surfaceWidth?, surfaceHeight?)`, `FiggyPage.create(options?)`).

`applyTheme("dashboard")`와 `applyTheme("dashboard-dark")`(그리고 `applyThemeTo`, `theme(name)`,
`FiggyBoundedChart.applyTheme`)는 밝은 대시보드 계열과 어두운 대시보드 계열을 적용한다
([#527](https://github.com/shim9610/figgy/issues/527), [#530](https://github.com/shim9610/figgy/issues/530)).
`themeNames()`는 여섯 계열(`gallery`, `cool-slate`, `midnight`, `warm-paper`, `dashboard`,
`dashboard-dark`)을 돌려준다. 두 계열은 테마의 `typeface`(`FiggyTypeface`: 제목, 머리글, 그 밖의 글,
눈금 라벨마다 글꼴 계열 하나)로 Figgy Dashboard Sans를 쓴다. 이 글꼴은 Cargo 기능 `font-dashboard`
(기본값은 꺼짐)를 켜고 빌드할 때만 들어간다
(`npx --yes wasm-pack@0.15.0 build crates/web --release --target web --locked -- --features font-dashboard`).
기능이 없으면 두 계열의 글은 모두 기본 글꼴(Liberation Sans)로 그려지고, 색은 같다. 페이지가
`registerFont(bytes)`로 글꼴 파일을 직접 등록하면 `"Figgy Dashboard Sans"` 이름으로 Regular와 Bold만
얻는다. 제목과 머리글이 쓰는 Medium과 SemiBold는 이 기능이 있어야 하며, 없으면 기본 글꼴로 그린다.

단조 x 선은 시리즈의 `line.fill`로 기준선까지 채운다([#532](https://github.com/shim9610/figgy/issues/532)).
`setMonotonicDocument(config, series)`에 넘기는 `MonotonicLine` 렌더 타입의
`"line": { ..., "fill": { "ToBaseline": 0.0 }, "fill_color": { ... } }`가 그 형태다. 채움은 선과 마찬가지로
`setMonotonic`, `appendMonotonic`, `resizeMonotonic`, `fitLayout`과 내보내기를 따른다. 다른 시리즈까지
채우는 `ToSeries`는 `code` `"monotonic_fill"`로 거부한다.

위 명령으로 빌드하고 로컬 서버를 열면 히스토그램과 시간축 데모를 조작할 수 있다.
GitHub README 안에서는 JavaScript와 WASM을 실행할 수 없으므로, 직접 조작하는 데모는
별도 HTTPS 페이지에 올리고 링크로 연결한다. 저장소에는 이 데모를 배포한 실행 페이지 링크가
아직 없다. [figgyplot.com Studio](https://figgyplot.com/)는 렌더러를 사용하는 별도
애플리케이션이며 배포와 UI도 이 저장소의 브라우저용 제품과 별개다.

npm 패키지 이름은 `figgyplot`이다(Cargo 패키지, 생성 파일, API 이름은 `figgy` 그대로다). 아직
배포하지 않았다([#57](https://github.com/shim9610/figgy/issues/57)).
`python3 ci/npm_package.py --pack`이 이 크레이트로 패키지를 만들고 `npm pack`까지 하며, 배포는 하지
않는다. 패키지에는 API가 같은 빌드 두 개가 들어 있다. `import "figgyplot"`는 기본 기능이고,
`import "figgyplot/full"`은 `map`과 `bio`를 켠 빌드다. 둘째를 빼려면 `--no-full`을 준다. 베타는
npm 태그 `beta`로 올라간다(`npm install figgyplot@beta`). 매니페스트의 `publishConfig.tag`가 버전과
맞지 않으면 스크립트가 거부한다.

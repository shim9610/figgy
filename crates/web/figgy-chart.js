import init, {
  FiggyPage as RawFiggyPage,
  colorCycleCss,
  drawStyleModes,
  drawStyleParamSpecs,
} from "./pkg/figgy.js";

let wasmReady = null;

async function ensureWasm() {
  if (!wasmReady) {
    wasmReady = init();
  }
  await wasmReady;
}

// ------------------------------------------------------------------
// FiggyPage (#722): one renderer, one column pool and every chart of a
// page. The wasm page is called synchronously; its long calls are begun
// by a sync call and awaited as a step object that does not hold the
// page, so every other chart keeps drawing meanwhile.
// ------------------------------------------------------------------

// The wasm page's calls that take no chart id: the rest take the chart id
// first.
const PAGE_CALLS = new Set([
  "_cancelStreamOperationAndWait",
  "_discardStreamSelectionRequest",
  "_finishStreamExport",
  "_streamingGpuReady",
  "beginColumnUpload",
  "columnRevision",
  "configureAutoResidency",
  "configureStreaming",
  "frameComplete",
  "gpuMemoryStatus",
  "inspectColumnAdmission",
  "inspectStreamingCapabilities",
  "pipelineFailures",
  "pipelineStatus",
  "pipelinesReady",
  "readiness",
  "registerColumnF32",
  "registerColumnF64",
  "registerColumnsF32",
  "registerColumnsF64",
  "registerFont",
  "registerRagged",
  "registerRecord",
  "registerTree",
  "removeRowSet",
  "registerTriangles",
  "removeTree",
  "removeTriangles",
  "requireShaderSet",
  "setPoolAutoGrowth",
  "shaderSet",
  "streamingUsage",
  "themeNames",
  "updateRegisterColumnF32",
  "updateRegisterColumnF64",
  "upsertRowSet",
  "waitSubmittedWork",
]);

// The steps of an export (`FiggyExportStep.next()`): begin again while the
// pipelines compile, await each step, hand a vector export's images back,
// and take the image or the document.
// Whether an SVG or PDF export's `options` ask for vector data marks (#752).
function vectorMarks(options) {
  const value = options?.vectorData ?? "image";
  if (value !== "image" && value !== "marks") {
    throw figgyError("invalid_argument", `unknown vectorData '${value}': expected image or marks`);
  }
  return value === "marks";
}

// How an SVG or PDF export's `options` ask for its text (#793):
// "outlines" (the default), "text" naming the faces, or "embedded" with
// the faces embedded (`embedFonts`, true unless false).
function vectorText(options) {
  const value = options?.text ?? "outlines";
  if (value !== "outlines" && value !== "text") {
    throw figgyError("invalid_argument", `unknown text '${value}': expected outlines or text`);
  }
  if (value === "outlines") return "outlines";
  return options?.embedFonts === false ? "text" : "embedded";
}

// The size on paper of an SVG or PDF export's `options` (#904):
// `{ width, height?, unit }` with unit "pt" or "mm", the height following
// the chart's aspect when left out; `[NaN, NaN, ""]` without one.
function vectorPaper(options) {
  const paper = options?.paper;
  if (paper === undefined || paper === null) return [NaN, NaN, ""];
  const unit = paper.unit ?? "pt";
  if (unit !== "pt" && unit !== "mm") {
    throw figgyError("invalid_argument", `unknown paper unit '${unit}': expected pt or mm`);
  }
  const height = paper.height ?? NaN;
  if (typeof paper.width !== "number" || typeof height !== "number") {
    throw figgyError("invalid_argument", "paper width and height must be numbers");
  }
  return [paper.width, height, unit];
}

// An SVG or PDF export of `chart` on the wasm page `raw`, with the data
// marks as vector content (#752), the text as text (#793) and a size on
// paper (#904) when `options` asks for them.
function exportVector(raw, chart, format, scale, options) {
  const marks = vectorMarks(options);
  const text = vectorText(options);
  const [paperWidth, paperHeight, paperUnit] = vectorPaper(options);
  return runExport(raw, marks || text !== "outlines" || paperUnit !== ""
    ? () => raw._beginExportVector(chart, format, scale, marks, text,
      paperWidth, paperHeight, paperUnit)
    : () => raw._beginExport(chart, format, scale));
}

async function runExport(raw, begin) {
  let step = begin();
  for (;;) {
    switch (step.next()) {
      case "wait":
        try {
          await step.wait();
        } catch (error) {
          raw._cancelExport(step);
          step.free();
          throw error;
        }
        break;
      case "begin_again":
        step.free();
        step = begin();
        break;
      case "continue":
        try {
          raw._continueExport(step);
        } catch (error) {
          raw._cancelExport(step);
          step.free();
          throw error;
        }
        break;
      case "png": {
        const png = step.takePng();
        step.free();
        return png;
      }
      case "document": {
        const document = step.takeDocument();
        step.free();
        return document;
      }
      default:
        step.free();
        throw figgyError("internal", "an export step was left in no state");
    }
  }
}

// Draw `chart` until a frame draws every series (#299), awaiting the
// page's compiles between the draws without holding the page.
async function drawUntilComplete(raw, chart) {
  let again = false;
  while (!raw._drawStep(chart, again)) {
    // A failed compile is reported by the draw that needs it.
    await raw.readiness().seriesReady().catch(() => {});
    again = true;
  }
}

// The streaming calls that hold the page while they await (rule 8, #722):
// the page refuses every other call with `page_busy` until they end.
const STREAM_WAITS = new Set([
  "_cancelStreamingAndWait",
  "_cancelStreamOperationAndWait",
  "_finishStreamExport",
  "_pickStream",
]);

// Run a step object to its end: await it, then let the page take its
// next step, until it is done.
async function runSteps(step, next) {
  try {
    while (!step.isDone()) {
      await step.wait();
      next(step);
    }
    return step;
  } catch (error) {
    step.free();
    throw error;
  }
}

// The bytes a PMTiles archive keeps its header and root directory in.
const MAP_HEAD_BYTES = 16384;

// `source`'s range fetcher: `fetchRange(offset, length, tile)` resolving
// to a `Uint8Array`. A `{ url }` source fetches with an HTTP `Range`
// header; a server that ignores it and sends the whole file is answered
// from that response's slice. Tile and leaf directory ranges (`tile`)
// bypass the browser's HTTP cache: Chrome lets one request at a time write
// a URL's cache entry, so the many ranges of one view on one archive URL
// would come one round trip after another; outside the cache they come in
// parallel. The head and the metadata, fetched alone, stay cacheable.
function mapRangeFetcher(source) {
  if (typeof source?.fetchRange === "function") {
    return async (offset, length) => {
      const bytes = await source.fetchRange(offset, length);
      return bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
    };
  }
  if (typeof source?.url !== "string") {
    throw figgyError("invalid_argument", "a map archive source is { url } or { fetchRange }");
  }
  return async (offset, length, tile) => {
    const response = await fetch(source.url, {
      headers: { Range: `bytes=${offset}-${offset + length - 1}` },
      ...(tile ? { cache: "no-store" } : {}),
    });
    if (!response.ok) {
      throw figgyError("map_fetch", `fetching ${source.url} failed: ${response.status}`);
    }
    const bytes = new Uint8Array(await response.arrayBuffer());
    if (response.status === 206) {
      return bytes;
    }
    // A full response: the requested range of it (the archive's head may
    // be shorter than the 16 KiB asked for).
    return bytes.subarray(offset, Math.min(offset + length, bytes.length));
  };
}

// The page every `<figgy-chart>` of a document draws on, made by the
// first one that connects.
let sharedPage = null;

export class FiggyPage {
  // The wasm page. Its calls are reached through this object as well:
  // a call this class does not define goes to it unchanged.
  raw;

  // Whether a streaming wait holds the page (`STREAM_WAITS`).
  busy = false;

  // `fn` bound to the page, refused while a streaming wait holds it, and
  // holding the page itself when it is one.
  guard(name, fn) {
    return (...args) => {
      if (this.busy) {
        throw figgyError("page_busy",
          `${String(name)} waits for a streaming call on this page to end`);
      }
      if (!STREAM_WAITS.has(name)) {
        return fn(...args);
      }
      this.busy = true;
      return Promise.resolve()
        .then(() => fn(...args))
        .finally(() => { this.busy = false; });
    };
  }

  // `options` as the wasm page takes them: `shaders` ("basic", the
  // default, or "full") and `onProgress`.
  static async create(options) {
    await ensureWasm();
    const page = new FiggyPage();
    page.raw = await RawFiggyPage.create(options);
    return new Proxy(page, {
      get(target, name, receiver) {
        if (name in target) {
          const own = Reflect.get(target, name, receiver);
          return typeof own === "function" && name !== "guard" && name !== "constructor"
            ? target.guard(name, own.bind(receiver))
            : own;
        }
        if (BIO_CALLS.has(name)) {
          return target.guard(name, (id, options) => {
            requireBio(target.raw, name);
            return target.raw[name](id, objectArg(options, "options"));
          });
        }
        const value = target.raw[name];
        return typeof value === "function"
          ? target.guard(name, value.bind(target.raw))
          : value;
      },
    });
  }

  // The page the document's `<figgy-chart>` elements share. The first
  // call makes it with `options`; a later call that asks for the full
  // shader set upgrades it.
  static async shared(options) {
    sharedPage ??= FiggyPage.create(options).catch((error) => {
      // A page that failed to start is made again by the next element.
      sharedPage = null;
      throw error;
    });
    const page = await sharedPage;
    if (options?.shaders === "full" && page.raw.shaderSet() !== "full") {
      page.raw.requireShaderSet("full");
    }
    return page;
  }

  exportPng(chart, scale) {
    return runExport(this.raw, () => this.raw._beginExport(chart, "png", scale));
  }

  // `options.vectorData`: "image" (the default) embeds each panel's data
  // as an image; "marks" writes the data marks as vector content (#752).
  // `options.text`: "outlines" (the default) writes glyph paths; "text"
  // writes text, its faces embedded unless `options.embedFonts` is false
  // (#793). `options.paper`: `{ width, height?, unit: "pt" | "mm" }`, the
  // page's size on paper (#904).
  exportSvg(chart, scale, options) {
    return exportVector(this.raw, chart, "svg", scale, options);
  }

  exportPdf(chart, scale, options) {
    return exportVector(this.raw, chart, "pdf", scale, options);
  }

  exportPngMonotonic(chart, scale, sources) {
    return runExport(this.raw,
      () => this.raw._beginExportMonotonic(chart, "png", scale, sources));
  }

  exportSvgMonotonic(chart, scale, sources) {
    return runExport(this.raw,
      () => this.raw._beginExportMonotonic(chart, "svg", scale, sources));
  }

  exportPdfMonotonic(chart, scale, sources) {
    return runExport(this.raw,
      () => this.raw._beginExportMonotonic(chart, "pdf", scale, sources));
  }

  // Compile what chart `chart`'s export at `scale` draws with, without
  // drawing it, and keep it for the next export (#795): for example while
  // an export dialog is open. Resolves once prepared.
  async prepareExport(chart, scale) {
    for (;;) {
      const step = this.raw._beginPrepareExport(chart, scale);
      try {
        if (step.next() !== "wait") {
          return;
        }
        await step.wait();
      } finally {
        step.free();
      }
    }
  }

  // Drop the export pipelines the renderer keeps between exports (#795).
  releaseExportPipelines() {
    this.raw.releaseExportPipelines();
  }

  // Compact the page's columns and drop the unused pool slab, in steps;
  // resolves to `gpuMemoryStatus()`.
  async releaseUnusedGpuMemory() {
    const step = this.raw._beginReleaseUnusedGpuMemory();
    try {
      for (;;) {
        await step.wait();
        const status = this.raw._continueReleaseUnusedGpuMemory(step);
        if (step.done()) {
          return status;
        }
      }
    } finally {
      step.free();
    }
  }

  // The point pick of `chart` at canvas pixel `(x, y)`, or with `data`
  // the typed data pick: prepared and resolved in steps.
  async pick(chart, x, y, maxDistancePx, data) {
    const step = this.raw._beginPick(chart, x, y, maxDistancePx, data);
    if (step.needsStream()) {
      step.free();
      return this.guard("_pickStream", (...args) => this.raw._pickStream(...args))(
        chart, x, y, maxDistancePx, data);
    }
    await runSteps(step, (s) => this.raw._continuePick(s));
    const result = step.result();
    step.free();
    return result;
  }

  pickPoint(chart, x, y, maxDistancePx) {
    return this.pick(chart, x, y, maxDistancePx, false);
  }

  pickData(chart, x, y, maxDistancePx) {
    return this.pick(chart, x, y, maxDistancePx, true);
  }

  // The rows of series `series` of `chart` drawn inside a region (#684):
  // `points` in canvas pixels as [x0, y0, x1, y1, ...], two points a box's
  // corners, three or more a lasso. `options.mode` ("replace", "add",
  // "subtract" or "intersect") joins them into `options.base` (an earlier
  // result); `options.rowSet` receives the result as a row set. Answers the
  // selected rows, ascending, as a Uint32Array.
  async selectRegion(chart, series, points, options = {}) {
    const step = this.raw._beginSelectRegion(
      chart,
      series,
      points instanceof Float32Array ? points : Float32Array.from(points),
      options.mode ?? "replace",
      options.base ?? undefined,
      options.rowSet ?? undefined,
    );
    await runSteps(step, (s) => this.raw._continueSelectRegion(s));
    const result = step.result();
    step.free();
    return result;
  }

  // The first typed selection of `chart` as an object, or `null`; its
  // words are read in steps.
  async selectionDetails(chart) {
    const step = this.raw._beginSelectionDetails(chart);
    await runSteps(step, (s) => this.raw._continueSelectionDetails(s));
    const details = step.details();
    step.free();
    return details;
  }

  // Fit every axis of `chart` to its drawable series, in steps.
  async autoFitAll(chart, padding) {
    const step = this.raw._beginAutoFitAll(chart, padding);
    await runSteps(step, (s) => this.raw._continueAutoFitAll(s));
    step.free();
  }

  // Compile pipeline `group` ("all", "extent" or "picking") in steps,
  // reporting each stage to `onEvent`.
  async prewarm(chart, group, onEvent) {
    const step = this.raw._beginPrewarm(chart, group, onEvent);
    await runSteps(step, (s) => this.raw._continuePrewarm(s));
    step.free();
  }

  // Compile the extent engine every fit reduction runs.
  ensureExtentEngine(chart) {
    return this.prewarm(chart, "extent");
  }

  // Compile the picker and prepare `chart`'s pick cache.
  prewarmGpuPicking(chart) {
    return this.prewarm(chart, "picking");
  }

  // Compile every pipeline group, reporting each stage to `onEvent`.
  prewarmAllWithProgress(chart, onEvent) {
    return this.prewarm(chart, "all", onEvent);
  }

  prewarmAll(chart) {
    return this.prewarm(chart, "all");
  }

  // Resolves once a frame of `chart` draws every series and the GPU has
  // finished it.
  async firstFrameReady(chart) {
    await drawUntilComplete(this.raw, chart);
    await this.raw._submittedWork();
  }

  // Resolves once a frame of `chart` draws every series; rejects with the
  // first of its compiles that failed.
  async seriesReady(chart) {
    await drawUntilComplete(this.raw, chart);
    await this.raw.readiness().seriesReady();
  }

  // The families `addRadialChart` opens (`["radial"]`), or none in a build
  // without radial charts.
  static radialFamilies() {
    return RawFiggyPage.radialFamilies?.() ?? [];
  }

  // Add radial chart `id` drawn into `canvas`: the radial pipelines are
  // compiled first, without holding the page, then the chart is added and
  // its first frame drawn. `document` is the radial document object and
  // `width` x `height` its logical size.
  async addRadialChart(id, canvas, family, document, width, height) {
    await this.prewarm(undefined, "radial");
    this.raw.addRadialChart(id, canvas, family, document, width, height);
  }

  // Radial chart `id` as an object of its calls under the names
  // `FiggyBoundedChart` had: each takes the chart's arguments only, and
  // `free()` removes the chart from the page. A GPU pick (hover, pick,
  // press, hit test) is begun on the page and awaited without it.
  radial(id) {
    const page = this;
    const raw = page.raw;
    // The awaited slice pick at `(x, y)`, handed to the call that applies it.
    const hit = async (x, y) => {
      const step = raw._radialHit(id, x, y);
      try {
        await step.wait();
      } catch (error) {
        step.free();
        throw error;
      }
      return step;
    };
    // A hit whose feature is reported with its attributes: the archive's
    // metadata is waited for after the GPU pick, so the pick reads the
    // view the call was made on.
    const described = async (x, y) => {
      const step = await hit(x, y);
      try {
        await page.mapMetadataReady(archive());
      } catch (error) {
        step.free();
        throw error;
      }
      return step;
    };
    const own = {
      id,
      page: raw,
      free: () => { raw.removeChart(id); },
      exportPng: (scale) => page.exportPng(id, scale),
      exportSvg: (scale, options) => page.exportSvg(id, scale, options),
      exportPdf: (scale, options) => page.exportPdf(id, scale, options),
      prepareExport: (scale) => page.prepareExport(id, scale),
      releaseExportPipelines: () => page.releaseExportPipelines(),
      exportPngWithBackground: (scale, background) =>
        runExport(raw, () => raw._beginRadialExportPng(id, scale, background)),
      firstFrameReady: async () => {
        raw.radialFrame(id);
        await raw._submittedWork();
      },
      hitTest: async (x, y) => {
        const step = raw._radialDecorationAt(id, x, y);
        try {
          await step.wait();
          return step.decoration();
        } finally {
          step.free();
        }
      },
      onPress: async (x, y) => {
        const step = raw._radialBeginPress(id, x, y);
        try {
          await step.wait();
        } catch (error) {
          step.free();
          throw error;
        }
        return raw.radialPress(id, step);
      },
      pick: async (x, y, toggle) => raw.radialPick(id, await hit(x, y), toggle),
      hover: async (x, y, dt) => raw.radialHover(
        id, x === undefined || y === undefined ? undefined : await hit(x, y), dt),
    };
    return new Proxy(own, {
      get(target, name) {
        if (name in target) {
          const value = target[name];
          return typeof value === "function" && name !== "free"
            ? page.guard(name, value)
            : value;
        }
        if (typeof name !== "string" || name.length === 0) {
          return undefined;
        }
        const call = raw[`radial${name[0].toUpperCase()}${name.slice(1)}`];
        return typeof call === "function"
          ? page.guard(name, (...args) => call.call(raw, id, ...args))
          : undefined;
      },
    });
  }

  // Add map archive `id` (#699): a PMTiles archive of figgy map tiles that
  // the page reads over byte ranges. `source` is `{ url }` (HTTP `Range`
  // requests) or `{ fetchRange(offset, length) }` resolving to an
  // `ArrayBuffer` or `Uint8Array`. The header and root directory (the
  // first 16 KiB) are fetched now; tiles as charts need them. The metadata
  // (the layer table with every feature's attributes, megabytes on a large
  // archive) draws nothing, so it is fetched after the first chart on the
  // archive has its first view, or earlier when a call reads it: `hover`
  // and `pick` wait for it. With `options.keepTiles` the page keeps every
  // tile it fetched until the archive is removed; by default a tile's
  // bytes are dropped once a chart has copied it to the GPU, and fetched
  // again if the GPU copy is evicted and needed again.
  async addMapArchive(id, source, options) {
    this.requireMap();
    const fetchRange = mapRangeFetcher(source);
    const head = await fetchRange(0, MAP_HEAD_BYTES);
    const [offset, length] = this.raw._addMapArchive(id, head, Boolean(options?.keepTiles));
    this.mapFetchers.set(id, fetchRange);
    this.mapMetadata.set(id, { offset, length, loading: null, done: length === 0 });
  }

  // Resolves once map archive `archive` holds its metadata, fetching it
  // the first time it is asked for (and again after a failed fetch). A
  // fetch that settles after the archive was removed is dropped.
  mapMetadataReady(archive) {
    const entry = this.mapMetadata.get(archive);
    if (!entry || entry.done) {
      return Promise.resolve();
    }
    if (!entry.loading) {
      const fetchRange = this.mapFetchers.get(archive);
      entry.loading = fetchRange(entry.offset, entry.length)
        .then((bytes) => {
          if (this.mapMetadata.get(archive) === entry) {
            this.raw._mapSupplyMetadata(archive, bytes);
            entry.done = true;
          }
        })
        .finally(() => {
          if (!entry.done) {
            entry.loading = null;
          }
        });
    }
    return entry.loading;
  }

  // Start fetching `archive`'s metadata without waiting for it; a failure
  // is reported by the call that next waits for it.
  mapMetadataSoon(archive) {
    this.mapMetadataReady(archive).catch(() => {});
  }

  // Map charts are a Cargo feature of the wasm build (`map`, off by
  // default, #699): without it the wasm page has no map calls, and every
  // map call here is refused with `feature_disabled`.
  requireMap() {
    if (typeof this.raw._addMapArchive !== "function") {
      throw figgyError(
        "feature_disabled",
        "this figgy build has no map charts: build the wasm package with the `map` feature",
      );
    }
  }

  // The range fetcher of each map archive on the page.
  mapFetchers = new Map();

  // The metadata of each map archive on the page: its range, the fetch in
  // flight, and whether the archive holds it.
  mapMetadata = new Map();

  // The range fetches in flight on each map archive, by range: the charts
  // on one archive, and the loads of one chart, share them, so a range is
  // fetched once however many frames ask for it while it is on its way.
  mapFetches = new Map();

  // The tile load running for each map chart: `frame()` calls made while
  // it runs draw at once and ask it to go round again for their view,
  // instead of starting loads of their own.
  mapLoads = new Map();

  // Remove map archive `id`; refused with `in_use` while a map chart reads
  // it. Resolves whether the archive was on the page.
  removeMapArchive(id) {
    this.requireMap();
    const removed = this.raw.removeMapArchive(id);
    this.mapFetchers.delete(id);
    this.mapFetches.delete(id);
    this.mapMetadata.delete(id);
    return removed;
  }

  // Draw map chart `chart` and fetch the tiles its view still needs,
  // drawing again until none is pending. A call made while the chart's
  // load runs draws, then resolves with that load, which goes round once
  // more for the view the call drew. Tiles that come at once (from memory
  // or a cache: their fetches settle within a few microtask turns) are
  // drawn in one frame; otherwise the view is drawn with its fallback
  // tiles first, before the page renders, as a frame drawn at the call.
  async mapLoad(chart, archive) {
    const running = this.mapLoads.get(chart);
    if (running?.archive === archive) {
      this.raw._mapFrame(chart);
      running.again = true;
      return running.done;
    }
    const pending = this.raw._mapPlan(chart);
    if (pending === 0) {
      this.raw._mapFrame(chart);
      return undefined;
    }
    const load = { archive, again: false, done: null };
    load.done = this.mapLoadRounds(chart, archive, load, pending);
    this.mapLoads.set(chart, load);
    try {
      return await load.done;
    } finally {
      if (this.mapLoads.get(chart) === load) {
        this.mapLoads.delete(chart);
      }
    }
  }

  // The fetch rounds of `load`: fetch what the chart's planned frame still
  // needs, hand it in and plan again, until nothing is pending and no
  // `frame()` asked for another round; then draw. A round whose ranges do
  // not come at once draws the planned frame (its fallback tiles) first.
  async mapLoadRounds(chart, archive, load, pending) {
    try {
      for (;;) {
        const requests = pending > 0 ? this.raw._mapRequests(chart) : [];
        if (requests.length === 0 && !load.again) {
          this.raw._mapFrame(chart);
          return;
        }
        if (requests.length > 0) {
          const ranges = this.mapFetchRanges(archive, requests);
          if (!(await mapSettledAtOnce(ranges.values()))) {
            this.raw._mapFrame(chart);
          }
          await this.mapSupplyRound(chart, requests, ranges);
        }
        load.again = false;
        // Plan before asking again: the requests are the last frame's
        // pending tiles, and another chart on the archive may have made one
        // resident (and released its bytes) meanwhile. A tile behind a leaf
        // directory is asked for by the frame after the leaf came in.
        pending = this.raw._mapPlan(chart);
      }
    } catch (error) {
      // The view as far as it came, then the failure.
      try {
        this.raw._mapFrame(chart);
      } catch {
        // The chart's own failure (it may be gone) does not replace the
        // fetch's.
      }
      throw error;
    }
  }

  // Start (or join) the fetch of each distinct range of one `_mapRequests`
  // answer (tiles behind one leaf directory share it), by range.
  mapFetchRanges(archive, requests) {
    const fetchRange = this.mapFetchers.get(archive);
    let shared = this.mapFetches.get(archive);
    if (!shared) {
      shared = new Map();
      this.mapFetches.set(archive, shared);
    }
    const ranges = new Map();
    for (let i = 0; i < requests.length; i += 6) {
      const range = `${requests[i + 4]}:${requests[i + 5]}`;
      if (ranges.has(range)) {
        continue;
      }
      let fetching = shared.get(range);
      if (!fetching) {
        fetching = Promise.resolve(fetchRange(requests[i + 4], requests[i + 5], true));
        shared.set(range, fetching);
        // Settled, the range leaves the in-flight set.
        const settled = () => {
          if (shared.get(range) === fetching) {
            shared.delete(range);
          }
        };
        fetching.then(settled, settled);
      }
      ranges.set(range, fetching);
    }
    return ranges;
  }

  // Hand in the fetched ranges of one `_mapRequests` answer.
  async mapSupplyRound(chart, requests, ranges) {
    // Every range is awaited and the ones that came are handed in, so a
    // failed range does not cost the others a second fetch; the first
    // failure then rejects the round.
    const settled = new Map();
    for (const [range, fetching] of ranges) {
      settled.set(range, await fetching.then(
        (bytes) => ({ bytes }),
        (error) => ({ error }),
      ));
    }
    const done = new Set();
    let failure = null;
    for (let i = 0; i < requests.length; i += 6) {
      const kind = requests[i + 3];
      const range = `${requests[i + 4]}:${requests[i + 5]}`;
      const { bytes, error } = settled.get(range);
      if (error !== undefined) {
        failure ??= { error };
        continue;
      }
      if (kind === 0 && done.has(range)) {
        continue;
      }
      done.add(range);
      this.raw._mapSupply(
        chart, requests[i], requests[i + 1], requests[i + 2], kind, requests[i + 4], bytes);
    }
    if (failure) {
      throw failure.error;
    }
  }

  // Add map chart `id` drawn into `canvas`, reading map archive `archive`:
  // `document` is the map document and `width` x `height` its logical
  // size. Resolves once its view's tiles are fetched and drawn; the
  // archive's metadata is fetched after that.
  async addMapChart(id, canvas, archive, document, width, height) {
    this.requireMap();
    if (!this.mapFetchers.has(archive)) {
      throw figgyError("unknown_archive", `no map archive '${archive}' on this page`);
    }
    this.raw._addMapChart(id, canvas, archive, objectArg(document, "document"), width, height);
    try {
      await this.mapLoad(id, archive);
    } finally {
      this.mapMetadataSoon(archive);
    }
  }

  // Link map chart `map` and chart `chart` so they show one place (#699):
  // `options.owner` ("map", the default, or "chart") sets the view first,
  // then the side edited last leads; `options.layer` is the chart's plot
  // ("Base", { Overlay: n } or { Subplot: i }); `options.aspect` (default
  // true) keeps map pixels square. Returns the link for `unlinkMap`. Draw
  // both after an edit of either: the map under the chart, in one region.
  linkMap(map, chart, options) {
    this.requireMap();
    return this.raw.linkMap(map, chart, options);
  }

  // End a link `linkMap` returned.
  unlinkMap(link) {
    this.requireMap();
    return this.raw.unlinkMap(link);
  }

  // Map chart `id` as an object of its calls under their short names
  // (`frame`, `pan`, `onMove`, …): each takes the chart's arguments only,
  // and `free()` removes the chart from the page. `frame()` draws and
  // fetches what the view needs; a GPU pick (`hover`, `pick`) is begun on
  // the page and awaited without it.
  map(id) {
    this.requireMap();
    const page = this;
    const raw = page.raw;
    const archive = () => raw._mapArchiveOf(id);
    const hit = async (x, y) => {
      const step = raw._mapHit(id, x, y);
      try {
        await step.wait();
      } catch (error) {
        step.free();
        throw error;
      }
      return step;
    };
    // A hit whose feature is reported with its attributes: the archive's
    // metadata is waited for after the GPU pick, so the pick reads the
    // view the call was made on.
    const described = async (x, y) => {
      const step = await hit(x, y);
      try {
        await page.mapMetadataReady(archive());
      } catch (error) {
        step.free();
        throw error;
      }
      return step;
    };
    const own = {
      id,
      page: raw,
      free: () => { raw.removeChart(id); },
      frame: () => page.mapLoad(id, archive()),
      firstFrameReady: async () => {
        await page.mapLoad(id, archive());
        await raw._submittedWork();
      },
      resize: (width, height) => raw.mapResize(id, width, height),
      hover: async (x, y) => raw.mapHover(id, await described(x, y)),
      // A pick overtaken while it waited (any selection change, by any
      // call) changes nothing and resolves to the selection as it stands.
      pick: async (x, y, toggle) => raw.mapPick(id, await described(x, y), Boolean(toggle)),
      // Synchronous: before the metadata is in, the feature comes without
      // its layer name and attributes, and a step does not wrap at a
      // layer's last feature. Each asks for the metadata.
      selection: () => {
        page.mapMetadataSoon(archive());
        return raw.mapSelection(id);
      },
      stepSelection: (dx, dy) => {
        page.mapMetadataSoon(archive());
        return raw.mapStepSelection(id, dx, dy);
      },
      exportPng: async (scale) => {
        await page.mapLoad(id, archive());
        return runExport(raw, () => raw._beginMapExportPng(id, scale));
      },
      // The map with its linked charts drawn over it.
      exportPngLinked: async (scale) => {
        await page.mapLoad(id, archive());
        return runExport(raw, () => raw._beginMapExportPngLinked(id, scale));
      },
      // A map's export draws with its own pipelines (#795).
      prepareExport: (scale) => page.prepareExport(id, scale),
      releaseExportPipelines: () => page.releaseExportPipelines(),
    };
    return new Proxy(own, {
      get(target, name) {
        if (name in target) {
          const value = target[name];
          return typeof value === "function" && name !== "free"
            ? page.guard(name, value)
            : value;
        }
        if (typeof name !== "string" || name.length === 0) {
          return undefined;
        }
        const call = raw[`map${name[0].toUpperCase()}${name.slice(1)}`];
        return typeof call === "function"
          ? page.guard(name, (...args) => call.call(raw, id, ...args))
          : undefined;
      },
    });
  }

  // Chart `id` as an object of its own calls: each takes the chart's
  // arguments only, and `free()` removes the chart from the page. What
  // the `<figgy-chart>` element calls.
  chart(id) {
    const page = this;
    const own = {
      id,
      page: page.raw,
      free: () => { page.raw.removeChart(id); },
      exportPng: (scale) => page.exportPng(id, scale),
      exportSvg: (scale, options) => page.exportSvg(id, scale, options),
      exportPdf: (scale, options) => page.exportPdf(id, scale, options),
      exportPngMonotonic: (scale, sources) => page.exportPngMonotonic(id, scale, sources),
      exportSvgMonotonic: (scale, sources) => page.exportSvgMonotonic(id, scale, sources),
      exportPdfMonotonic: (scale, sources) => page.exportPdfMonotonic(id, scale, sources),
      prepareExport: (scale) => page.prepareExport(id, scale),
      releaseExportPipelines: () => page.releaseExportPipelines(),
      releaseUnusedGpuMemory: () => page.releaseUnusedGpuMemory(),
      firstFrameReady: () => page.firstFrameReady(id),
      seriesReady: () => page.seriesReady(id),
      pipelinesReady: () => page.raw.pipelinesReady(),
      pickPoint: (x, y, maxDistancePx) => page.pickPoint(id, x, y, maxDistancePx),
      pickData: (x, y, maxDistancePx) => page.pickData(id, x, y, maxDistancePx),
      selectRegion: (series, points, options) => page.selectRegion(id, series, points, options),
      selectionDetails: () => page.selectionDetails(id),
      autoFitAll: (padding) => page.autoFitAll(id, padding),
      ensureExtentEngine: () => page.ensureExtentEngine(id),
      prewarmGpuPicking: () => page.prewarmGpuPicking(id),
      prewarmAllWithProgress: (onEvent) => page.prewarmAllWithProgress(id, onEvent),
      prewarmAll: () => page.prewarmAll(id),
    };
    return new Proxy(own, {
      get(target, name) {
        if (name in target) {
          const value = target[name];
          return typeof value === "function" && name !== "free"
            ? page.guard(name, value)
            : value;
        }
        if (BIO_CALLS.has(name)) {
          return page.guard(name, (options) => {
            requireBio(page.raw, name);
            return page.raw[name](id, objectArg(options, "options"));
          });
        }
        const value = page.raw[name];
        if (typeof value !== "function") {
          return value;
        }
        return page.guard(name, PAGE_CALLS.has(name)
          ? value.bind(page.raw)
          : (...args) => value.call(page.raw, id, ...args));
      },
    });
  }
}

let nextChartId = 0;

// Every value the element throws or rejects with is an `Error` with a
// stable snake_case `code` (#499), as every error of the kernel is.
function coded(error, code) {
  error.code = code;
  return error;
}

// Microtask turns a range fetch may take and still count as at once: an
// async function returning bytes it holds settles in one or two. Turns,
// not time: they all run before the page renders, so a frame drawn after
// them shows as soon as one drawn at the call.
const MAP_AT_ONCE_TURNS = 8;

// Whether every promise in `promises` settles within MAP_AT_ONCE_TURNS
// microtask turns. Never rejects.
async function mapSettledAtOnce(promises) {
  let settled = false;
  Promise.allSettled([...promises]).then(() => {
    settled = true;
  });
  for (let turn = 0; turn < MAP_AT_ONCE_TURNS && !settled; turn += 1) {
    await null;
  }
  return settled;
}

// The bio chart calls (#946): the `bio` Cargo feature of the wasm build,
// off by default, and for some calls another feature too. A call the
// build lacks is refused with `feature_disabled`, naming what to build
// with.
const BIO_CALLS = new Map([
  ["setVolcano", []],
  ["setMaPlot", []],
  ["setManhattan", ["genomic"]],
  ["setQqPlot", []],
  ["setPaeMatrix", ["field"]],
  ["setPlddtStructure", ["molecule"]],
  ["setKaplanMeier", []],
  ["setForestPlot", ["bar"]],
  ["setSwimmerPlot", ["bar"]],
  ["setSpiderPlot", []],
  ["setEmbedding", []],
  ["setRidgelinePlot", []],
  ["setBiplot", []],
  ["setMutationLollipop", []],
  ["setMirrorSpectrum", []],
  ["setSbs96", ["bar"]],
  ["setSequenceLogo", ["bar", "sequence"]],
  ["setOncoprint", ["tile_matrix", "tracks"]],
  ["setUpSet", ["tile_matrix", "tracks"]],
  ["setDotPlot", ["tile_matrix", "tracks"]],
  ["setClusteredHeatmap", ["tile_matrix", "tracks", "hierarchy"]],
  ["setMsa", ["tile_matrix", "tracks"]],
  ["setGenomeTracks", ["genomic", "ribbon"]],
  ["setKaryotype", ["polygon"]],
  ["setLinearSynteny", ["genomic", "ribbon"]],
  ["setGenomeDotPlot", ["genomic", "ribbon"]],
  ["setCircos", ["genomic", "ribbon", "tracks"]],
  ["setHicMap", ["field"]],
  ["setFluorescenceImage", ["field"]],
  ["setSpatialOmics", ["field", "polygon"]],
  ["setTrajectory", ["field"]],
  ["setPseudotimeTrends", ["field"]],
  ["setPhylogeny", ["hierarchy", "tile_matrix", "tracks"]],
  ["setPathwayNetwork", ["network"]],
]);

function requireBio(raw, name) {
  if (typeof raw[name] === "function") {
    return;
  }
  // `setVolcano` needs `bio` alone, so its absence means no bio at all.
  if (typeof raw.setVolcano !== "function") {
    throw figgyError(
      "feature_disabled",
      "this figgy build has no bio charts: build the wasm package with the `bio` feature",
    );
  }
  const features = BIO_CALLS.get(name).map((feature) => `\`${feature}\``).join(" and ");
  throw figgyError(
    "feature_disabled",
    `this figgy build has no ${name}: it also needs the ${features} feature`,
  );
}

function figgyError(code, message) {
  return coded(new Error(message), code);
}

// A cancelled or superseded operation: `name` "AbortError", `code`
// "aborted".
function abortError(message) {
  const error = figgyError("aborted", message);
  error.name = "AbortError";
  return error;
}

// The element takes and returns objects (#499): a document, series list,
// annotation or option argument is a plain value, never JSON text, and so
// is every result. The document text forms (`getConfigJson`,
// `setConfigJson`, ...) alone take and return JSON text.
function objectArg(value, name) {
  if (typeof value === "string") {
    throw coded(
      new TypeError(`${name} must be an object or array, not JSON text`),
      "invalid_argument",
    );
  }
  return value;
}

function optionalObjectArg(value, name) {
  return value === undefined || value === null ? undefined : objectArg(value, name);
}

function textArg(value, name) {
  if (typeof value !== "string") {
    throw coded(new TypeError(`${name} must be JSON text`), "invalid_argument");
  }
  return value;
}

function dispatchFiggyEvent(target, type, detail = {}) {
  target.dispatchEvent(new CustomEvent(type, { detail, bubbles: true, composed: true }));
}

function streamArrayEncoding(values) {
  if (values instanceof Float32Array) return "f32";
  if (values instanceof Float64Array) return "f64";
  return null;
}

function validateStreamRangeArray(values, encoding, length, id) {
  const actualEncoding = streamArrayEncoding(values);
  if (actualEncoding !== encoding) {
    throw coded(new TypeError(
      `readRange for ${id} must return a ${encoding === "f32" ? "Float32Array" : "Float64Array"}`,
    ), "invalid_argument");
  }
  if (values.length !== length) {
    throw coded(new RangeError(
      `readRange for ${id} returned ${values.length} values; renderer requested ${length}`,
    ), "invalid_argument");
  }
  return values;
}

class FiggyRenderJob {
  #state;
  #cancel;

  constructor(state, cancel) {
    this.#state = state;
    this.#cancel = cancel;
    this.done = state.done;
    this.finished = state.done;
  }

  get status() { return this.#state.status; }
  get executionId() { return this.#state.executionId; }
  get submittedPrimitives() { return this.#state.submittedPrimitives; }
  get totalPrimitives() { return this.#state.totalPrimitives; }
  get revision() { return this.#state.revision ?? null; }
  get autoFitPending() { return this.#state.autoFitPending ?? false; }
  cancel() { return this.#cancel(); }
}

export class FiggyChartElement extends HTMLElement {
  #canvas;
  #kernel = null;
  /// The last frame's compile snapshot (#299), or null.
  #pipelineStatus = null;
  /// The kernel's shader set as last read (#299), or null before ready.
  #shaderSet = null;
  #resizeObserver = null;
  #raf = 0;
  #started = false;
  #lifecycleGeneration = 0;
  #readyToken = null;
  #operationToken = null;
  #lastPoint = null;
  #dpr = 1;
  #pendingResize = null;
  #pendingRelease = null;
  #pendingPrewarm = null;
  #streamSources = new Map();
  #streamExecution = null;
  #streamReplay = null;
  #nextStreamExecution = 1;
  #lastStreamState = null;
  #streamWake = 0;
  #streamChannel = null;
  #streamTaskPending = false;
  #streamRefreshRequested = false;
  #streamSelection = null;
  #selectionDirty = false;
  #snapHeld = false;

  constructor() {
    super();
    const shadow = this.attachShadow({ mode: "open" });
    const style = document.createElement("style");
    style.textContent = `
      :host {
        display: block;
        inline-size: 100%;
        block-size: 100%;
        min-inline-size: 1px;
        min-block-size: 1px;
      }
      canvas {
        display: block;
        inline-size: 100%;
        block-size: 100%;
        touch-action: none;
      }
    `;
    this.#canvas = document.createElement("canvas");
    shadow.append(style, this.#canvas);
    this.#resetReady();
    this.#installPointerHandlers();
  }

  connectedCallback() {
    if (!this.#started) {
      this.#started = true;
      const generation = ++this.#lifecycleGeneration;
      const readyToken = this.#readyToken;
      this.#connect(generation, readyToken).catch((error) => {
        if (this.#isCurrentConnection(generation, readyToken)) {
          this.#fail(error, readyToken);
        }
      });
    }
  }

  disconnectedCallback() {
    this.free();
  }

  get canvas() {
    return this.#canvas;
  }

  get kernel() {
    if (this.busy) {
      throw figgyError("busy", "figgy chart is busy");
    }
    if (!this.#kernel) {
      throw figgyError("not_ready", "figgy chart is not ready yet; await element.ready first");
    }
    return this.#kernel;
  }

  get busy() {
    return this.#operationToken !== null;
  }

  #isCurrentConnection(generation, readyToken = this.#readyToken) {
    return this.#started
      && this.isConnected
      && this.#lifecycleGeneration === generation
      && this.#readyToken === readyToken;
  }

  #isCurrentOperation(token) {
    return this.#operationToken === token
      && this.#lifecycleGeneration === token.generation
      && (token.kind === "connect" || this.#kernel === token.kernel);
  }

  async #connect(generation, readyToken) {
    const token = this.#beginOperation("connect", null, generation);
    let kernel = null;
    let resizeObserver = null;
    let published = false;
    try {
      await ensureWasm();
      if (!this.#isCurrentConnection(generation, readyToken)
          || !this.#isCurrentOperation(token)) {
        return;
      }
      this.#resizeCanvas(false);
      if (!this.#isCurrentConnection(generation, readyToken)
          || !this.#isCurrentOperation(token)) {
        return;
      }
      // The `shaders` attribute as it is when the element connects (#299):
      // the kernel refuses a value other than "basic" or "full", and that
      // rejection fails `ready`.
      // Every element of the document draws on one page (#722): the
      // first to connect makes it, and its progress is reported here.
      const page = await FiggyPage.shared({
        shaders: this.getAttribute("shaders") ?? "basic",
        onProgress: (event) => {
          if (this.#isCurrentConnection(generation, readyToken)
              && this.#isCurrentOperation(token)) {
            dispatchFiggyEvent(this, "figgy-init-progress", event);
          }
        },
      });
      const id = `figgy-chart-${nextChartId++}`;
      await page.raw.addChart(id, this.#canvas);
      kernel = page.chart(id);
      token.kernel = kernel;
      if (!this.#isCurrentConnection(generation, readyToken)
          || !this.#isCurrentOperation(token)) {
        return;
      }
      resizeObserver = new ResizeObserver(() => this.#resizeCanvas(true));
      resizeObserver.observe(this);
      if (!this.#isCurrentConnection(generation, readyToken)
          || !this.#isCurrentOperation(token)) {
        return;
      }
      this.#kernel = kernel;
      this.#resizeObserver = resizeObserver;
      this.#pendingResize = null;
      this.#pendingRelease = null;
      published = true;
    } finally {
      if (!published && resizeObserver) {
        resizeObserver.disconnect();
      }
      if (!published && kernel && token.disposal === "attached") {
        token.disposal = "freed";
        kernel.free();
      }
      this.#settleOperation(token);
    }

    if (!published || !this.#isCurrentConnection(generation, readyToken)
        || this.#kernel !== kernel) {
      return;
    }
    readyToken.state = "fulfilled";
    readyToken.resolve(this);
    if (typeof kernel.shaderSet === "function") this.#shaderSet = kernel.shaderSet();
    dispatchFiggyEvent(this, "figgy-ready", { chart: this, kernel });
    if (this.#isCurrentConnection(generation, readyToken) && this.#kernel === kernel) {
      this.#startLoop();
      this.#queueBackgroundPrewarm(generation, kernel);
    }
  }

  #resetReady() {
    const token = {
      state: "pending",
      resolve: null,
      reject: null,
      promise: null,
    };
    token.promise = new Promise((resolve, reject) => {
      token.resolve = resolve;
      token.reject = reject;
    });
    // A disconnect is a normal custom-element lifecycle event. Keep the
    // rejected Promise observable to callers without generating a page-level
    // unhandledrejection when nobody retained that connection's `ready`.
    token.promise.catch(() => {});
    this.#readyToken = token;
    this.ready = token.promise;
  }

  #fail(error, readyToken) {
    console.error("figgy-chart:", error);
    if (this.#readyToken === readyToken && readyToken.state === "pending") {
      readyToken.state = "rejected";
      readyToken.reject(error);
    }
    dispatchFiggyEvent(this, "figgy-error", { error });
  }

  #startLoop() {
    if (!this.#raf) {
      this.#raf = requestAnimationFrame(this.#tick);
    }
  }

  #tick = () => {
    this.#raf = requestAnimationFrame(this.#tick);
    this.#advanceFrame();
  };

  #advanceFrame() {
    if (!this.#kernel || this.busy) {
      return;
    }
    if ((window.devicePixelRatio || 1) !== this.#dpr) {
      this.#resizeCanvas(true);
    }
    try {
      if (this.#streamRefreshRequested && !this.#streamExecution) {
        this.#streamRefreshRequested = false;
        this.#replayCompletedStreamAfterResize();
      }
      const deadline = performance.now() + (this.#streamExecution?.maxFrameTimeMs ?? 8);
      for (let step = 0; step < 32; step += 1) {
        const execution = this.#streamExecution;
        if (!execution) break;
        const before = execution.state.submittedPrimitives;
        const started = performance.now();
        const more = this.#pumpStreamingExecution();
        const elapsed = performance.now() - started;
        const submitted = execution.state.submittedPrimitives - before;
        if (submitted > 0) {
          const estimate = Math.floor(submitted * execution.maxFrameTimeMs * 0.5 / Math.max(0.05, elapsed));
          execution.chunkPrimitives = Math.max(1, Math.min(
            execution.maxPrimitivesPerChunk, execution.chunkPrimitives * 2, estimate,
          ));
        }
        if (more && (step === 31 || performance.now() >= deadline) && !this.busy) {
          this.#queueStreamTask();
        }
        if (!more || performance.now() >= deadline || this.busy) break;
      }
      if (!this.busy) this.#pumpStreamSelection();
      if (!this.busy) this.#kernel?.frame();
      if (!this.busy) this.#observePipelines();
      // A picker prewarm waits for the render compiles (#299).
      if (this.#pendingPrewarm && !this.busy) this.#drainBackgroundPrewarm();
    } catch (error) {
      if (this.#streamExecution && !this.#streamExecution.settled) {
        this.#failStreamingExecution(this.#streamExecution, error);
      }
      console.error("figgy frame:", error);
      dispatchFiggyEvent(this, "figgy-error", { error });
    }
  }

  #scheduleStreamWake() {
    if (this.#streamWake || !this.#streamExecution) return;
    this.#streamWake = setTimeout(() => {
      this.#streamWake = 0;
      if (document.hidden) this.#advanceFrame();
      this.#scheduleStreamWake();
    }, document.hidden ? 16 : 100);
  }

  #queueStreamTask() {
    if (this.#streamTaskPending || (!this.#streamExecution && !this.#streamRefreshRequested
        && !this.#selectionDirty && !this.#streamSelection)) return;
    if (!this.#streamChannel) {
      this.#streamChannel = new MessageChannel();
      this.#streamChannel.port1.onmessage = () => {
        this.#streamTaskPending = false;
        if (this.#streamExecution || this.#streamRefreshRequested
            || this.#selectionDirty || this.#streamSelection) this.#advanceFrame();
      };
    }
    this.#streamTaskPending = true;
    this.#streamChannel.port2.postMessage(null);
  }

  #wakeOnGpuCompletion(execution) {
    if (execution.gpuWakePending || this.busy || execution.settled) return;
    execution.gpuWakePending = true;
    execution.kernel._streamingGpuReady().then(() => {
      execution.gpuWakePending = false;
      if (this.#streamExecution === execution && !execution.settled) this.#queueStreamTask();
    }, (error) => {
      execution.gpuWakePending = false;
      if (this.#streamExecution === execution && !execution.settled) {
        this.#failStreamingExecution(execution, error);
      }
    });
  }

  #notifyStreamingMutation() {
    this.#selectionDirty = true;
    if (this.#streamExecution) {
      this.#streamExecution.reconcileRequested = true;
    } else if (this.#streamReplay) {
      this.#streamRefreshRequested = true;
    }
    this.#queueStreamTask();
  }

  #mutateChart(method, ...args) {
    const result = this.#kernelForCall()[method](...args);
    this.#notifyStreamingMutation();
    return result;
  }

  #mutateSelection(method, json) {
    const result = this.#kernelForCall()[method](json);
    if (this.#streamReplay || this.#streamExecution || this.#streamSelection) {
      this.#selectionDirty = true;
      this.#queueStreamTask();
    }
    return result;
  }

  #releaseSelectionRequest() {
    const selection = this.#streamSelection;
    this.#streamSelection = null;
    if (selection) {
      if (selection.timer) clearTimeout(selection.timer);
      selection.request?.free?.();
      selection.request = null;
      selection.chunks = null;
      selection.sources = null;
    }
  }

  #pumpStreamSelection() {
    if (this.busy) return;
    const replay = this.#streamReplay;
    const kernel = this.#kernel;
    if (!replay || !kernel) {
      this.#releaseSelectionRequest();
      this.#selectionDirty = false;
      return;
    }
    let selection = this.#streamSelection;
    if (selection && (selection.kernel !== kernel || selection.replay !== replay)) {
      this.#releaseSelectionRequest();
      selection = null;
      this.#selectionDirty = true;
    }
    try {
      if (selection?.error && !this.#selectionDirty) throw selection.error;
      if (this.#selectionDirty || (selection && !selection.request && !selection.waitingGpu)) {
        const request = kernel._streamSelectionRequestRanges();
        const status = request.status;
        this.#selectionDirty = false;
        if (status === "complete" || status === "failed") {
          request.free?.();
          this.#releaseSelectionRequest();
          return;
        }
        if (status === "backpressure") {
          request.free?.();
          this.#releaseSelectionRequest();
          selection = this.#streamSelection = { kernel, replay, request: null, waitingGpu: true };
          kernel._streamingGpuReady().then(() => {
            if (this.#streamSelection !== selection) return;
            // A held source request can occupy the shared slot without GPU
            // work; an already-resolved fence must not create a task spin.
            selection.timer = setTimeout(() => {
              if (this.#streamSelection === selection) {
                selection.waitingGpu = false;
                this.#queueStreamTask();
              }
            }, 16);
          }, (error) => {
            if (this.#streamSelection === selection) {
              selection.error = error;
              this.#queueStreamTask();
            }
          });
          return;
        }
        if (status !== "ready") {
          request.free?.();
          throw figgyError("internal", `renderer returned unexpected selection state: ${status}`);
        }
        if (selection?.request && request.sameSelectionRequest(selection.request)) {
          request.free?.();
        } else {
          this.#releaseSelectionRequest();
          selection = this.#streamSelection = {
            kernel, replay, request, chunks: null, error: null,
            ids: request.sourceIds, revisions: request.sourceRevisions,
            sourceLengths: request.sourceLengths, offsets: request.offsets,
            lengths: request.lengths, encodings: request.encodings,
            sources: new Map(replay.columns.map((source) => [source.id, source])),
            started: performance.now(),
          };
          if (replay.stallTimeoutMs > 0) {
            selection.timer = setTimeout(() => {
              if (this.#streamSelection === selection) {
                selection.error = figgyError("stream_stalled", `stream selection stalled for ${replay.stallTimeoutMs} ms`);
                this.#queueStreamTask();
              }
            }, replay.stallTimeoutMs);
          }
          const { ids, revisions, sourceLengths, offsets, lengths, encodings } = selection;
          if ([revisions, sourceLengths, offsets, lengths, encodings].some((v) => v.length !== ids.length)) {
            throw figgyError("internal", "renderer returned mismatched selection range arrays");
          }
          const reads = ids.map(async (id, index) => {
            const source = selection.sources.get(id);
            const sourceLength = source?.values?.length ?? source?.length;
            const encoding = source?.values ? streamArrayEncoding(source.values) : source?.encoding;
            const offset = offsets[index], length = lengths[index];
            if (!source || source.revision !== revisions[index]
                || sourceLength !== sourceLengths[index] || encoding !== encodings[index]) {
              throw figgyError("stale", `selection source ${id} does not match its render revision`);
            }
            if (!Number.isSafeInteger(offset) || !Number.isSafeInteger(length)
                || offset < 0 || length <= 0 || offset + length > sourceLength) {
              throw figgyError("out_of_range", `selection range for ${id} exceeds its source`);
            }
            return source.values ? source.values.subarray(offset, offset + length)
              : replay.readRange({ id, revision: source.revision, offset, length, encoding });
          });
          Promise.all(reads).then((chunks) => {
            if (this.#streamSelection !== selection) return;
            selection.chunks = chunks.map((chunk, index) => validateStreamRangeArray(
              chunk, encodings[index], lengths[index], ids[index],
            ));
          }).catch((error) => {
            if (this.#streamSelection === selection) selection.error = error;
          }).finally(() => {
            if (this.#streamSelection === selection) this.#queueStreamTask();
          });
          return;
        }
      }
      if (!selection) return;
      if (selection.error) throw selection.error;
      if (selection.chunks) {
        kernel._streamSelectionSubmitRanges(selection.request, selection.ids, selection.revisions,
          selection.sourceLengths, selection.offsets, selection.chunks);
        this.#releaseSelectionRequest();
        this.#selectionDirty = true;
        this.#queueStreamTask();
      } else if (selection.request && replay.stallTimeoutMs > 0
          && performance.now() - selection.started > replay.stallTimeoutMs) {
        throw figgyError("stream_stalled", `stream selection stalled for ${replay.stallTimeoutMs} ms`);
      }
    } catch (error) {
      if (selection?.request) {
        try { kernel._discardStreamSelectionRequest(selection.request); }
        catch (cleanupError) {
          dispatchFiggyEvent(this, "figgy-error", { error: cleanupError, operation: "selection_cleanup" });
        }
      }
      this.#releaseSelectionRequest();
      this.#selectionDirty = false;
      dispatchFiggyEvent(this, "figgy-error", { error, operation: "stream_selection", recoverable: true });
    }
  }

  #emitStreamingProgress(execution) {
    const progress = {
      executionId: execution.state.executionId,
      revision: execution.state.revision ?? null,
      status: execution.state.status,
      submittedPrimitives: execution.state.submittedPrimitives,
      totalPrimitives: execution.state.totalPrimitives,
    };
    try {
      execution.onProgress?.(progress);
    } catch (error) {
      dispatchFiggyEvent(this, "figgy-error", {
        error,
        operation: "stream_progress_callback",
        recoverable: true,
      });
    }
    dispatchFiggyEvent(this, "figgy-stream-progress", progress);
  }

  #settleStreamingExecution(execution, status, error = null) {
    if (execution.settled) {
      return;
    }
    if (status === "complete") {
      execution.state.autoFitPending = JSON.parse(execution.kernel.streamStatus()).auto_fit_pending;
    }
    execution.settled = true;
    execution.state.status = status;
    this.#lastStreamState = execution.state;
    execution.signal?.removeEventListener("abort", execution.abortListener);
    if (status === "failed"
        && this.#streamReplay?.token === execution.replayToken) {
      this.#streamReplay = execution.previousReplay;
    }
    if (status === "resident" && this.#streamReplay?.token === execution.replayToken) {
      this.#streamReplay = null;
      this.#streamRefreshRequested = false;
      this.#releaseSelectionRequest();
      this.#selectionDirty = false;
    }
    execution.previousReplay = null;
    if (this.#streamExecution === execution) {
      this.#streamExecution = null;
    }
    const result = {
      status,
      submittedPrimitives: execution.state.submittedPrimitives,
      totalPrimitives: execution.state.totalPrimitives,
    };
    this.#emitStreamingProgress(execution);
    if (error) {
      execution.reject(error);
      dispatchFiggyEvent(this, "figgy-error", {
        error,
        operation: "render_streaming_chart",
      });
    } else {
      execution.resolve(result);
    }
    execution.sources = [];
    execution.rangeSources = null;
    execution.rangeResolved = null;
    execution.rangeError = null;
    execution.rangePending = false;
    execution.readRange = null;
    execution.signal = null;
    execution.abortListener = null;
    execution.onProgress = null;
    execution.kernel = null;
    if (!this.#streamExecution && this.#streamWake) {
      clearTimeout(this.#streamWake);
      this.#streamWake = 0;
    }
    if (!this.#streamExecution && !this.#streamRefreshRequested && this.#streamChannel) {
      this.#streamChannel.port1.close();
      this.#streamChannel.port2.close();
      this.#streamChannel = null;
      this.#streamTaskPending = false;
    }
  }

  #completedStreamingJob(onProgress, replayToken = this.#streamReplay?.token) {
    if (!Number.isSafeInteger(this.#nextStreamExecution)) {
      throw figgyError("internal", "render execution counter exhausted");
    }
    const current = JSON.parse(this.#kernel.streamStatus());
    const result = {
      status: "complete",
      submittedPrimitives: current.submitted_primitives,
      totalPrimitives: current.total_primitives,
    };
    const state = {
      executionId: this.#nextStreamExecution++,
      revision: current.revision,
      autoFitPending: current.auto_fit_pending,
      ...result,
      done: Promise.resolve(result),
    };
    this.#lastStreamState = state;
    try {
      onProgress?.(result);
    } catch (error) {
      dispatchFiggyEvent(this, "figgy-error", {
        error,
        operation: "stream_progress_callback",
        recoverable: true,
      });
    }
    dispatchFiggyEvent(this, "figgy-stream-progress", result);
    const execution = { state, settled: true, replayToken, kernel: this.#kernel };
    return new FiggyRenderJob(state, () => this.#cancelStreamingExecution(execution));
  }

  #createStreamReplay(columns, maxPrimitivesPerChunk, onProgress, readRange,
    maxFrameTimeMs, stallTimeoutMs) {
    return {
      token: {},
      columns: columns.map((column) => {
        if (!column || typeof column !== "object") return column;
        const snapshot = {
          id: column.id,
          revision: column.revision,
        };
        if ("values" in column) snapshot.values = column.values;
        if ("length" in column) snapshot.length = column.length;
        if ("encoding" in column) snapshot.encoding = column.encoding;
        return snapshot;
      }),
      maxPrimitivesPerChunk,
      maxFrameTimeMs,
      stallTimeoutMs,
      onProgress,
      readRange,
    };
  }

  #renderWithStreamReplay(replay, render) {
    const previous = this.#streamReplay;
    replay.previousReplay = previous;
    this.#streamReplay = replay;
    this.#selectionDirty = true;
    try {
      const job = render();
      delete replay.previousReplay;
      if (job.status === "resident") {
        if (this.#streamReplay === replay) this.#streamReplay = null;
      } else if (job.status === "failed") {
        if (this.#streamReplay === replay) this.#streamReplay = previous;
      } else if (this.#streamReplay === replay
          && this.#streamExecution?.handle === job) {
        this.#streamExecution.replayToken = replay.token;
        this.#streamExecution.previousReplay = previous;
      }
      return job;
    } catch (error) {
      delete replay.previousReplay;
      if (this.#streamReplay === replay) this.#streamReplay = previous;
      throw error;
    }
  }

  #clearStreamReplay(execution) {
    if (this.#streamReplay?.token === execution.replayToken) {
      for (const column of this.#streamReplay.columns) {
        const source = this.#streamSources.get(column.id);
        if (source?.revision === column.revision) {
          this.#streamSources.set(column.id, {
            revision: source.revision,
            length: source.length ?? source.values?.length,
            encoding: source.encoding ?? streamArrayEncoding(source.values),
            values: null,
          });
        }
      }
      this.#streamReplay = null;
      this.#streamRefreshRequested = false;
      this.#releaseSelectionRequest();
      this.#selectionDirty = false;
    }
    execution.previousReplay = null;
  }

  #cancelStreamingExecution(execution) {
    if (execution.cancelPromise) return execution.cancelPromise;
    const replayMatches = this.#streamReplay?.token === execution.replayToken;
    if (replayMatches && this.#streamExecution && this.#streamExecution !== execution) {
      return this.#cancelStreamingExecution(this.#streamExecution);
    }
    if (this.#streamExecution !== execution && !replayMatches) {
      return Promise.resolve({ status: execution.state.status });
    }
    this.#clearStreamReplay(execution);
    execution.rangeGeneration = (execution.rangeGeneration ?? 0) + 1;
    execution.rangeResolved = null;
    execution.rangePending = false;
    execution.cancelPromise = new Promise((resolve, reject) => {
      execution.cancelResolve = resolve;
      execution.cancelReject = reject;
    });
    execution.cancelPromise.catch(() => {});
    if (execution.settled) {
      execution.kernel = this.#kernel;
      execution.cleanupOnly = true;
      this.#streamExecution = execution;
    } else {
      execution.state.status = "cancel_requested";
      this.#emitStreamingProgress(execution);
    }
    this.#drainStreamingCancellation(execution);
    return execution.cancelPromise;
  }

  #drainStreamingCancellation(execution) {
    if (execution.draining || this.busy || !this.#kernel) return;
    execution.draining = true;
    const kernel = this.#kernel;
    this.#runKernelOperation("stream-cancel", (current) => current._cancelStreamingAndWait())
      .then(() => {
        if (execution.cleanupOnly) {
          if (this.#streamExecution === execution) this.#streamExecution = null;
          execution.kernel = null;
        } else if (!execution.settled) {
          this.#settleStreamingExecution(execution,
            execution.terminalError ? "failed" : "cancelled", execution.terminalError);
        }
        execution.cancelResolve({ status: "cancelled" });
      }, (error) => {
        if (execution.cleanupOnly) {
          if (this.#streamExecution === execution) this.#streamExecution = null;
          execution.kernel = null;
        } else if (!execution.settled) {
          this.#settleStreamingExecution(execution, "failed", error);
        }
        execution.cancelReject(error);
      }).finally(() => {
        if (this.#kernel === kernel && !this.#streamExecution && this.#streamWake) {
          clearTimeout(this.#streamWake);
          this.#streamWake = 0;
        }
        if (!this.#streamExecution && !this.#streamRefreshRequested && this.#streamChannel) {
          this.#streamChannel.port1.close();
          this.#streamChannel.port2.close();
          this.#streamChannel = null;
          this.#streamTaskPending = false;
        }
      });
  }

  #replayCompletedStreamAfterResize() {
    const replay = this.#streamReplay;
    if (!replay || this.#streamExecution || !this.#kernel || this.busy) {
      return;
    }
    try {
      const render = replay.readRange !== null
          || replay.columns.some((column) => !column?.values)
        ? () => this.#renderRangeStreamingChart({
          columns: replay.columns,
          maxPrimitivesPerChunk: replay.maxPrimitivesPerChunk,
          maxFrameTimeMs: replay.maxFrameTimeMs,
          stallTimeoutMs: replay.stallTimeoutMs,
          signal: null,
          onProgress: replay.onProgress,
          readRange: replay.readRange,
        })
        : () => this.#renderTypedArrayStreamingChart({
          columns: replay.columns,
          maxPrimitivesPerChunk: replay.maxPrimitivesPerChunk,
          maxFrameTimeMs: replay.maxFrameTimeMs,
          stallTimeoutMs: replay.stallTimeoutMs,
          signal: null,
          onProgress: replay.onProgress,
        });
      const job = this.#renderWithStreamReplay(replay, render);
      job.done.catch(() => {
        // The execution path already emits figgy-error with the original error.
      });
      return job;
    } catch (error) {
      dispatchFiggyEvent(this, "figgy-error", {
        error,
        operation: "stream_resize_replay",
      });
    }
  }

  #handleStreamingResize() {
    const execution = this.#streamExecution;
    if (!execution) {
      this.#replayCompletedStreamAfterResize();
      return;
    }
    if (execution.state.status === "cancel_requested") {
      return;
    }
    if (execution.rangeSources) {
      execution.rangeGeneration += 1;
      execution.rangePending = false;
      execution.rangeResolved = null;
      execution.rangeError = null;
      execution.restartForResize = true;
    }
    this.#queueStreamTask();
  }

  #bindStreamingSources(execution, request) {
    if (request.status !== "started") {
      return;
    }
    const ids = request.sourceIds;
    const revisions = request.sourceRevisions;
    if (ids.length !== revisions.length) {
      throw figgyError("internal", "renderer returned mismatched streaming source identities");
    }
    const sources = [];
    for (let index = 0; index < ids.length; index += 1) {
      const source = this.#streamSources.get(ids[index]);
      if (!source || source.revision !== revisions[index]) {
        throw figgyError("stale", `stream source ${ids[index]} revision ${revisions[index]} is not registered in this chart`);
      }
      sources.push(source.values);
    }
    execution.ids = [...ids];
    execution.revisions = [...revisions];
    execution.sources = sources;
    execution.state.submittedPrimitives = 0;
    execution.state.totalPrimitives = 0;
    execution.state.revision = request.revision ?? null;
  }

  #bindRangeStreamingSources(execution, request) {
    if (request.status !== "started") {
      return;
    }
    const ids = request.sourceIds;
    const revisions = request.sourceRevisions;
    if (ids.length !== revisions.length) {
      throw figgyError("internal", "renderer returned mismatched streaming source identities");
    }
    for (let index = 0; index < ids.length; index += 1) {
      const source = execution.rangeSources.get(ids[index]);
      if (!source || source.revision !== revisions[index]) {
        throw figgyError("stale", `stream source ${ids[index]} revision ${revisions[index]} is not bound to this request`);
      }
    }
    execution.ids = [...ids];
    execution.revisions = [...revisions];
    execution.state.submittedPrimitives = 0;
    execution.state.totalPrimitives = 0;
    execution.state.revision = request.revision ?? null;
  }

  #completeRangeStreamingExecution(execution) {
    for (const id of execution.ids) {
      const source = execution.rangeSources.get(id);
      this.#streamSources.set(id, {
        revision: source.revision,
        length: source.length,
        encoding: source.encoding,
        values: source.values ?? null,
      });
    }
    this.#settleStreamingExecution(execution, "complete");
  }

  #failStreamingExecution(execution, error) {
    execution.terminalError = error;
    this.#cancelStreamingExecution(execution);
  }

  #updateStreamProgress(execution, progress) {
    const before = execution.state.submittedPrimitives;
    if (progress.submittedPrimitives !== undefined) {
      execution.state.submittedPrimitives = progress.submittedPrimitives;
      execution.state.totalPrimitives = progress.totalPrimitives;
    }
    if (progress.revision !== undefined) execution.state.revision = progress.revision;
    // Scan/replay preparation submits useful GPU work before any primitive is
    // drawable. Backpressure and status-only polling are not forward progress.
    if (before !== execution.state.submittedPrimitives || progress.status === "submitted") {
      execution.lastProgressTime = performance.now();
    }
  }

  #applyStreamChunkBudget(execution) {
    if (execution.appliedChunkPrimitives !== execution.chunkPrimitives) {
      execution.kernel._setStreamChunkBudget(execution.chunkPrimitives);
      execution.appliedChunkPrimitives = execution.chunkPrimitives;
    }
  }

  #restartRangeStreamingExecution(execution) {
    const request = execution.kernel._requestAutoStreamingChart(
      execution.maxPrimitivesPerChunk,
    );
    execution.restartForResize = false;
    execution.reconcileRequested = false;
    if (request.status === "complete") {
      this.#updateStreamProgress(execution, request);
      this.#completeRangeStreamingExecution(execution);
      return false;
    }
    if (request.status === "started") {
      execution.appliedChunkPrimitives = null;
      execution.rangeGeneration += 1;
      execution.rangePending = false;
      execution.rangeResolved = null;
      execution.rangeError = null;
      execution.lastProgressTime = performance.now();
      this.#bindRangeStreamingSources(execution, request);
      execution.state.status = "running";
      this.#emitStreamingProgress(execution);
      return true;
    }
    if (request.status === "active") {
      return true;
    }
    throw figgyError("internal", `renderer returned unexpected stream state: ${request.status}`);
  }

  #pumpRangeStreamingExecution(execution) {
    if (execution.state.status === "cancel_requested") {
      this.#drainStreamingCancellation(execution);
      return false;
    }
    if ((execution.restartForResize || execution.reconcileRequested)
        && !this.#restartRangeStreamingExecution(execution)) {
      return false;
    }
    if (this.busy || this.#streamExecution !== execution || execution.settled
        || execution.state.status === "cancel_requested") {
      return false;
    }
    this.#applyStreamChunkBudget(execution);
    if (execution.rangeError) {
      const error = execution.rangeError;
      execution.rangeError = null;
      throw error;
    }
    if (execution.rangeResolved) {
      const resolved = execution.rangeResolved;
      execution.rangeResolved = null;
      const args = [resolved.ids, resolved.revisions, resolved.sourceLengths,
        resolved.offsets, resolved.chunks];
      const progress = execution.kernel._autoStreamChartSubmitRanges(...args);
      execution.state.status = progress.status === "all_submitted"
        ? "waiting_gpu"
        : "running";
      this.#updateStreamProgress(execution, progress);
      this.#emitStreamingProgress(execution);
      if (progress.status !== "submitted") this.#wakeOnGpuCompletion(execution);
      return progress.status === "submitted";
    }
    if (execution.rangePending) {
      return false;
    }

    const request = execution.kernel._autoStreamChartRequestRanges();
    this.#updateStreamProgress(execution, request);
    if (request.status === "complete") {
      this.#completeRangeStreamingExecution(execution);
      return false;
    }
    if (request.status === "backpressure" || request.status === "all_submitted") {
      execution.state.status = request.status === "all_submitted"
        ? "waiting_gpu"
        : "running";
      this.#emitStreamingProgress(execution);
      this.#wakeOnGpuCompletion(execution);
      return false;
    }
    if (request.status !== "ready") {
      throw figgyError("internal", `renderer returned unexpected range state: ${request.status}`);
    }

    const ids = request.sourceIds;
    const revisions = request.sourceRevisions;
    const sourceLengths = request.sourceLengths;
    const offsets = request.offsets;
    const lengths = request.lengths;
    const encodings = request.encodings;
    const count = ids.length;
    if (revisions.length !== count
        || sourceLengths.length !== count
        || offsets.length !== count
        || lengths.length !== count
        || encodings.length !== count) {
      throw figgyError("internal", "renderer returned mismatched range arrays");
    }

    const generation = ++execution.rangeGeneration;
    execution.lastProgressTime = performance.now();
    execution.rangePending = true;
    const reads = ids.map(async (id, index) => {
      if (execution.settled || this.#streamExecution !== execution
          || execution.state.status === "cancel_requested") {
        throw abortError("stream range request cancelled");
      }
      const source = execution.rangeSources.get(id);
      if (!source
          || source.revision !== revisions[index]
          || source.length !== sourceLengths[index]
          || source.encoding !== encodings[index]) {
        throw figgyError("stale", `range request source ${id} no longer matches its captured revision`);
      }
      const offset = offsets[index];
      const length = lengths[index];
      if (source.values) {
        return source.values.subarray(offset, offset + length);
      }
      return execution.readRange({
        id,
        revision: revisions[index],
        offset,
        length,
        encoding: encodings[index],
      });
    });
    Promise.all(reads.map((read) => Promise.resolve(read))).then((chunks) => {
      if (execution.settled
          || this.#streamExecution !== execution
          || execution.rangeGeneration !== generation
          || execution.state.status === "cancel_requested") {
        return;
      }
      const validated = chunks.map((chunk, index) => validateStreamRangeArray(
        chunk,
        encodings[index],
        lengths[index],
        ids[index],
      ));
      execution.rangeResolved = {
        ids,
        revisions,
        sourceLengths,
        offsets,
        chunks: validated,
      };
      execution.lastProgressTime = performance.now();
    }).catch((error) => {
      if (execution.settled
          || this.#streamExecution !== execution
          || execution.rangeGeneration !== generation) {
        return;
      }
      execution.rangeError = error;
    }).finally(() => {
      if (execution.rangeGeneration === generation) {
        execution.rangePending = false;
        if (execution.rangeResolved || execution.rangeError) this.#queueStreamTask();
      }
    });
    return false;
  }

  #pumpStreamingExecution() {
    const execution = this.#streamExecution;
    if (this.busy || !execution || execution.settled || execution.kernel !== this.#kernel) {
      return false;
    }
    try {
      if (execution.stallTimeoutMs > 0
          && performance.now() - execution.lastProgressTime > execution.stallTimeoutMs) {
        throw figgyError("stream_stalled", `streaming stalled for ${execution.stallTimeoutMs} ms`);
      }
      if (execution.rangeSources) {
        return this.#pumpRangeStreamingExecution(execution);
      }
      if (execution.state.status === "cancel_requested") {
        this.#drainStreamingCancellation(execution);
        return false;
      }

      const request = this.#kernel._requestAutoStreamingChart(
        execution.maxPrimitivesPerChunk,
      );
      this.#bindStreamingSources(execution, request);
      if (request.status === "started") execution.appliedChunkPrimitives = null;
      if (request.status === "complete") {
        this.#updateStreamProgress(execution, request);
        this.#settleStreamingExecution(execution, "complete");
        return false;
      }
      if (execution.ids.length === 0) {
        throw figgyError("internal", "automatic streaming execution has no pinned source set");
      }

      this.#applyStreamChunkBudget(execution);

      const progress = this.#kernel._autoStreamChartStep(
        execution.ids,
        execution.revisions,
        execution.sources,
      );
      if (progress.status === "complete") {
        this.#updateStreamProgress(execution, progress);
        this.#settleStreamingExecution(execution, "complete");
        return false;
      }
      execution.state.status = progress.status === "all_submitted"
        ? "waiting_gpu"
        : "running";
      this.#updateStreamProgress(execution, progress);
      this.#emitStreamingProgress(execution);
      if (progress.status !== "submitted") this.#wakeOnGpuCompletion(execution);
      return progress.status === "submitted";
    } catch (error) {
      this.#failStreamingExecution(execution, error);
      return false;
    }
  }

  #measureCanvas() {
    const rect = this.getBoundingClientRect();
    const cssWidth = Math.max(1, Math.round(rect.width || this.clientWidth || 1));
    const cssHeight = Math.max(1, Math.round(rect.height || this.clientHeight || 1));
    const dpr = window.devicePixelRatio || 1;
    const width = Math.max(1, Math.round(cssWidth * dpr));
    const height = Math.max(1, Math.round(cssHeight * dpr));
    return { width, height, cssWidth, cssHeight, dpr };
  }

  // A chart with monotonic series (#271) resizes only with its groups'
  // sources: the host answers `figgy-resize` with `resizeMonotonic`.
  #isMonotonic(kernel) {
    return kernel !== null && kernel !== undefined &&
      kernel.monotonicGroups().length > 0;
  }

  #monotonicBeforeOperation(kernel) {
    try { return this.#isMonotonic(kernel); }
    catch { return false; }
  }

  #resizeCanvas(notifyKernel) {
    const { width, height, cssWidth, cssHeight, dpr } = this.#measureCanvas();
    this.#dpr = dpr;

    if (this.#canvas.width === width && this.#canvas.height === height) {
      return;
    }

    // A busy kernel cannot be asked whether it is monotonic: the operation
    // recorded it when it began. While busy the canvas keeps the kernel's
    // size and nothing is dispatched; the settle sends the monotonic resize.
    const monotonic = notifyKernel && this.#kernel && (this.busy
      ? this.#operationToken?.monotonic === true
      : this.#isMonotonic(this.#kernel));
    if (monotonic) {
      if (this.busy) {
        this.#pendingResize = {
          token: this.#operationToken,
          width,
          height,
          cssWidth,
          cssHeight,
          previous: this.#pendingResize?.previous ??
            { width: this.#canvas.width, height: this.#canvas.height },
        };
        return;
      }
      dispatchFiggyEvent(this, "figgy-resize", {
        width,
        height,
        cssWidth,
        cssHeight,
        devicePixelRatio: dpr,
        monotonic: true,
      });
      return;
    }

    // The size the kernel's surface has, kept while a resize waits.
    const previous = this.#pendingResize?.previous ??
      { width: this.#canvas.width, height: this.#canvas.height };
    this.#canvas.width = width;
    this.#canvas.height = height;
    if (notifyKernel && this.#kernel) {
      if (this.busy) {
        this.#pendingResize = {
          token: this.#operationToken,
          width,
          height,
          cssWidth,
          cssHeight,
          previous,
        };
      } else {
        this.#kernel.resize(width, height);
        this.#pendingResize = null;
        this.#handleStreamingResize();
      }
    }
    dispatchFiggyEvent(this, "figgy-resize", {
      width,
      height,
      cssWidth,
      cssHeight,
      devicePixelRatio: dpr,
    });
  }

  #installPointerHandlers() {
    this.#canvas.addEventListener("pointerdown", (event) => {
      if (!this.#kernel || this.busy) {
        return;
      }
      this.#canvas.setPointerCapture(event.pointerId);
      const [x, y] = this.#eventPoint(event);
      this.#lastPoint = [x, y];
      this.#applySnapModifier(event);
      const selected = this.#kernel.onPress(x, y);
      this.#notifyStreamingMutation();
      dispatchFiggyEvent(this, "figgy-select", { selected, x, y, originalEvent: event });
    });

    this.#canvas.addEventListener("pointermove", (event) => {
      if (!this.#kernel || !this.#lastPoint || this.busy) {
        return;
      }
      const [x, y] = this.#eventPoint(event);
      const [lastX, lastY] = this.#lastPoint;
      this.#applySnapModifier(event);
      this.#kernel.onMove(x - lastX, y - lastY);
      this.#notifyStreamingMutation();
      this.#lastPoint = [x, y];
      dispatchFiggyEvent(this, "figgy-drag", { x, y, dx: x - lastX, dy: y - lastY });
    });

    const release = () => {
      if (!this.#kernel || !this.#lastPoint) {
        return;
      }
      this.#lastPoint = null;
      const token = this.#operationToken;
      if (token) {
        if (this.#isCurrentOperation(token)) {
          this.#pendingRelease = { token };
        }
        return;
      }
      const kernel = this.#kernel;
      kernel.onRelease();
      this.#notifyStreamingMutation();
      dispatchFiggyEvent(this, "figgy-release", { selected: kernel.hasSelection() });
      this.#emitPlotResizeRequest(kernel);
    };
    this.#canvas.addEventListener("pointerup", release);
    this.#canvas.addEventListener("pointercancel", release);
  }

  // A plot-area resize gesture on a chart with monotonic series (#271)
  // applies nothing: it proposes a plot rect, and the host applies it with
  // `resizeMonotonic(sources, plotArea)`.
  #emitPlotResizeRequest(kernel) {
    const request = kernel.takePlotResizeRequest?.();
    if (request === undefined || request === null) return;
    dispatchFiggyEvent(this, "figgy-plot-resize", {
      plotArea: request,
      monotonic: true,
    });
  }

  // The snap modifier (#440, #499): a drag snaps unless Alt / Option is
  // held on the pointer event or the host holds it with
  // `setSnapModifier(true)`.
  #applySnapModifier(event) {
    this.#kernel.setSnapModifier?.(Boolean(event.altKey) || this.#snapHeld);
  }

  #eventPoint(event) {
    const rect = this.#canvas.getBoundingClientRect();
    const sx = this.#canvas.width / Math.max(1, rect.width);
    const sy = this.#canvas.height / Math.max(1, rect.height);
    return [(event.clientX - rect.left) * sx, (event.clientY - rect.top) * sy];
  }

  #kernelForCall() {
    if (this.busy) {
      throw figgyError("busy", "figgy chart is busy");
    }
    return this.kernel;
  }

  #beginOperation(kind, kernel = this.kernel, generation = this.#lifecycleGeneration) {
    if (this.busy) {
      throw figgyError("busy", "figgy chart is busy");
    }
    if (this.#streamSelection && kernel === this.#kernel) {
      kernel._suspendStreamSelection();
      this.#releaseSelectionRequest();
      this.#selectionDirty = true;
    }
    const token = {
      kind,
      generation,
      kernel,
      disposal: "attached",
      // Read before the operation borrows the kernel: a resize while busy
      // needs it (#271).
      monotonic: this.#monotonicBeforeOperation(kernel),
    };
    this.#operationToken = token;
    return token;
  }

  async #runKernelOperation(kind, operation) {
    const token = this.#beginOperation(kind);
    let failed = false;
    try {
      return await operation(token.kernel, token);
    } catch (error) {
      failed = true;
      throw error;
    } finally {
      try { this.#settleOperation(token); }
      catch (error) {
        if (!failed) throw error;
        dispatchFiggyEvent(this, "figgy-error", { error, operation: "operation_cleanup" });
      }
    }
  }

  #queueBackgroundPrewarm(generation, kernel) {
    this.#pendingPrewarm = { generation, kernel };
    Promise.resolve().then(() => this.#drainBackgroundPrewarm());
  }

  #drainBackgroundPrewarm() {
    const pending = this.#pendingPrewarm;
    if (!pending) {
      return;
    }
    if (!this.#started
        || !this.isConnected
        || this.#lifecycleGeneration !== pending.generation
        || this.#kernel !== pending.kernel) {
      this.#pendingPrewarm = null;
      return;
    }
    if (this.busy) {
      return;
    }
    // The picker's compute pipelines compile one at a time after the
    // chart's render pipelines (#299): the prewarm holds the kernel, and
    // the frames that fill the chart in must not wait behind it. The frame
    // loop drains this again once they have compiled.
    const status = typeof pending.kernel.pipelineStatus === "function"
      ? pending.kernel.pipelineStatus()
      : null;
    if (status && (status.all.compiling > 0 || !status.frame_complete)) {
      return;
    }
    this.#pendingPrewarm = null;
    this.#runKernelOperation(
      "picker-prewarm",
      (kernel) => kernel.prewarmGpuPicking(),
    ).catch((error) => {
      if (this.#started
          && this.isConnected
          && this.#lifecycleGeneration === pending.generation
          && this.#kernel === pending.kernel) {
        console.error("figgy picker prewarm:", error);
        dispatchFiggyEvent(this, "figgy-error", {
          error,
          operation: "prewarm_gpu_picking",
          recoverable: true,
        });
      }
    });
  }

  resize() {
    this.#resizeCanvas(true);
  }

  frame() {
    if (!this.busy) {
      this.kernel.frame();
    }
  }

  async exportPng(scale = 1.0) {
    if (this.#streamReplay) return this.#replayStreamExport(scale);
    return this.#runKernelOperation("export", (kernel) => kernel.exportPng(scale));
  }

  // The SVG document (a string) and the PDF bytes of a resident chart.
  // Streaming is not extended to them: a chart shown from a stream rejects.
  // `options.vectorData: "marks"` writes the data marks as vector content
  // instead of an image of them, in either document (#752).
  async exportSvg(scale = 1.0, options) {
    if (this.#streamReplay) throw figgyError("streamed_source", "SVG export does not support streamed sources");
    vectorMarks(options);
    vectorText(options);
    return this.#runKernelOperation("export", (kernel) => kernel.exportSvg(scale, options));
  }

  async exportPdf(scale = 1.0, options) {
    if (this.#streamReplay) throw figgyError("streamed_source", "PDF export does not support streamed sources");
    vectorMarks(options);
    vectorText(options);
    return this.#runKernelOperation("export", (kernel) => kernel.exportPdf(scale, options));
  }

  // Compile and keep what `exportPng`, `exportSvg` or `exportPdf` at
  // `scale` draw with, without drawing (#795), so the export that follows
  // compiles nothing. Streaming is not extended: a streamed chart rejects.
  async prepareExport(scale = 1.0) {
    if (this.#streamReplay) throw figgyError("streamed_source", "prepareExport does not support streamed sources");
    return this.#runKernelOperation("export", (kernel) => kernel.prepareExport(scale));
  }

  // Drop the export pipelines kept between exports (#795).
  releaseExportPipelines() {
    this.#kernel?.releaseExportPipelines();
  }

  // An export at another scale than the screen's maps a monotonic series'
  // plot to other device pixels: these take each group's whole source,
  // `[{ group, start, interval, data, stride?, columns? }]` (#271).
  async exportPngMonotonic(scale, sources) {
    return this.#runKernelOperation(
      "export", (kernel) => kernel.exportPngMonotonic(scale, sources));
  }

  async exportSvgMonotonic(scale, sources) {
    return this.#runKernelOperation(
      "export", (kernel) => kernel.exportSvgMonotonic(scale, sources));
  }

  async exportPdfMonotonic(scale, sources) {
    return this.#runKernelOperation(
      "export", (kernel) => kernel.exportPdfMonotonic(scale, sources));
  }

  async #waitStreamOperation(token, pending, timeoutMs) {
    let timer = 0;
    try {
      const waits = [pending, token.cancelled];
      if (timeoutMs > 0) {
        waits.push(new Promise((_, reject) => {
          timer = setTimeout(() => reject(figgyError("stream_stalled", `stream ${token.kind} stalled for ${timeoutMs} ms`)), timeoutMs);
        }));
      }
      return await Promise.race(waits);
    } finally {
      if (timer) clearTimeout(timer);
    }
  }

  async #yieldStreamOperation(token, timeoutMs) {
    let channel;
    let timer;
    try {
      const nextTask = new Promise((resolve) => {
        if (typeof MessageChannel === "function") {
          channel = new MessageChannel();
          channel.port1.onmessage = resolve;
          channel.port2.postMessage(null);
        } else {
          timer = setTimeout(resolve, 0);
        }
      });
      await this.#waitStreamOperation(token, nextTask, timeoutMs);
    } finally {
      channel?.port1.close();
      channel?.port2.close();
      if (timer) clearTimeout(timer);
    }
  }

  async #replayStreamExport(scale) {
    if (this.#streamExecution) {
      throw figgyError("streamed_source", "stream export requires a completed render revision");
    }
    const replay = this.#streamReplay;
    return this.#runKernelOperation("export", async (kernel, token) => {
      const sources = new Map(replay.columns.map((column) => [column.id, column]));
      token.cancelled = new Promise((_, reject) => { token.cancel = reject; });
      token.cancelled.catch(() => {});
      const timeoutMs = replay.stallTimeoutMs;
      let handle = null;
      let finished = false;
      let failed = false;
      try {
        handle = await kernel._beginStreamExport(scale, replay.maxPrimitivesPerChunk);
        if (!this.#isCurrentOperation(token)) {
          throw abortError("chart disconnected during stream operation");
        }
        let chunkPrimitives = Math.min(replay.maxPrimitivesPerChunk, 4096);
        kernel._setStreamOperationChunkBudget(handle, chunkPrimitives);
        let quantumStart = performance.now();
        let steps = 0;
        while (true) {
          if (!this.#isCurrentOperation(token)) {
            throw abortError("chart disconnected during stream operation");
          }
          const request = kernel._streamOperationRequestRanges(handle);
          let ids, revisions, sourceLengths, offsets, lengths, encodings, status, submittedBefore;
          try {
            status = request.status;
            if (status === "ready") {
              ids = request.sourceIds;
              revisions = request.sourceRevisions;
              sourceLengths = request.sourceLengths;
              offsets = request.offsets;
              lengths = request.lengths;
              encodings = request.encodings;
              submittedBefore = request.submittedPrimitives;
            }
          } finally {
            request.free?.();
          }
          if (status === "complete") break;
          if (status === "backpressure" || status === "all_submitted") {
            await this.#waitStreamOperation(token, kernel._streamingGpuReady(), timeoutMs);
          } else if (status === "ready") {
            if ([revisions, sourceLengths, offsets, lengths, encodings]
                .some((values) => values.length !== ids.length)) {
              throw figgyError("internal", "renderer returned mismatched operation range arrays");
            }
            const reads = ids.map(async (id, index) => {
              if (!this.#isCurrentOperation(token)) {
                throw abortError("chart disconnected during stream operation");
              }
              const source = sources.get(id);
              const sourceLength = source?.values?.length ?? source?.length;
              const encoding = source?.values
                ? streamArrayEncoding(source.values) : source?.encoding;
              if (!source || source.revision !== revisions[index]
                  || sourceLength !== sourceLengths[index] || encoding !== encodings[index]) {
                throw figgyError("stale", `operation source ${id} does not match the completed revision`);
              }
              const offset = offsets[index];
              const length = lengths[index];
              if (!Number.isSafeInteger(offset) || !Number.isSafeInteger(length)
                  || offset < 0 || length < 0 || offset + length > sourceLength) {
                throw figgyError("out_of_range", `operation range for ${id} exceeds its source`);
              }
              if (source.values) return source.values.subarray(offset, offset + length);
              return replay.readRange({ id, revision: source.revision, offset, length, encoding });
            });
            const chunks = await this.#waitStreamOperation(token, Promise.all(reads), timeoutMs);
            if (!this.#isCurrentOperation(token)) {
              throw abortError("chart disconnected during stream operation");
            }
            for (let index = 0; index < chunks.length; index += 1) {
              validateStreamRangeArray(chunks[index], encodings[index], lengths[index], ids[index]);
            }
            const submitStarted = performance.now();
            const progress = kernel._streamOperationSubmitRanges(
              handle, ids, revisions, sourceLengths, offsets, chunks,
            );
            let submitted;
            try { submitted = progress.submittedPrimitives - submittedBefore; }
            finally { progress.free?.(); }
            if (submitted > 0) {
              const elapsed = performance.now() - submitStarted;
              const estimate = Math.floor(submitted * replay.maxFrameTimeMs * 0.5 / Math.max(0.05, elapsed));
              chunkPrimitives = Math.max(1, Math.min(
                replay.maxPrimitivesPerChunk, chunkPrimitives * 2, estimate,
              ));
              kernel._setStreamOperationChunkBudget(handle, chunkPrimitives);
            }
          } else {
            throw figgyError("internal", `renderer returned unexpected operation state: ${status}`);
          }
          if (++steps >= 32 || performance.now() - quantumStart >= replay.maxFrameTimeMs) {
            await this.#yieldStreamOperation(token, timeoutMs);
            quantumStart = performance.now();
            steps = 0;
          }
        }
        const result = await kernel._finishStreamExport(handle);
        finished = true;
        return result;
      } catch (error) {
        failed = true;
        throw error;
      } finally {
        token.cancel = null;
        if (handle) {
          let cleanupError = null;
          try {
            if (!finished) await kernel._cancelStreamOperationAndWait(handle);
          } catch (error) {
            cleanupError = error;
          }
          try { handle.free?.(); }
          catch (error) { cleanupError ??= error; }
          if (cleanupError) {
            if (!failed) throw cleanupError;
            dispatchFiggyEvent(this, "figgy-error", {
              error: cleanupError, operation: "stream_operation_cleanup",
            });
          }
        }
      }
    });
  }

  async firstFrameReady() {
    await this.#runKernelOperation("first-frame", (kernel) => kernel.firstFrameReady());
  }

  /// Resolves once a frame draws every series (#299); rejects with an
  /// `Error` carrying `label`, `kind` and `message` when a compile the chart
  /// needs failed (the chart still draws that series).
  async seriesReady() {
    await this.#runKernelOperation("series-ready", (kernel) => kernel.seriesReady());
  }

  /// Resolves once every background compile scheduled so far has ended
  /// (#299); rejects like `seriesReady` with the first that failed.
  async pipelinesReady() {
    await this.#runKernelOperation("pipelines-ready", (kernel) => kernel.pipelinesReady());
  }

  /// The chart's background compiles (#299) as of the last frame:
  /// `{ screen: { total, ready, compiling, failed }, all: { … },
  /// frame_complete }`, or `null` before the chart is ready. It reads a
  /// snapshot the frame loop takes, so it answers while the chart is busy.
  pipelineStatus() {
    return this.#pipelineStatus;
  }

  /// Every background compile that failed (#299), as
  /// `[{ label, kind, message }]`.
  pipelineFailures() {
    return this.#kernelForCall().pipelineFailures();
  }

  /// Take the frame's compile snapshot and report, on the
  /// `figgy-init-progress` event, when the screen's and then all compiles
  /// have ended (#299): `{ scope: "renderer.pipelines", stage: "screen
  /// complete" | "all complete", phase: "finished" }`.
  #observePipelines() {
    const kernel = this.#kernel;
    if (!kernel || typeof kernel.pipelineStatus !== "function") return;
    const status = kernel.pipelineStatus();
    // A chart moves to the full set by itself on its first break,
    // probability axis or polar config.
    if (typeof kernel.shaderSet === "function") this.#shaderSet = kernel.shaderSet();
    const before = this.#pipelineStatus;
    this.#pipelineStatus = status;
    const screenDone = (s) => s.frame_complete && s.screen.compiling === 0;
    const allDone = (s) => s.all.compiling === 0;
    if (screenDone(status) && (!before || !screenDone(before))) {
      dispatchFiggyEvent(this, "figgy-init-progress", {
        scope: "renderer.pipelines", stage: "screen complete", phase: "finished",
      });
    }
    if (allDone(status) && before && !allDone(before)) {
      dispatchFiggyEvent(this, "figgy-init-progress", {
        scope: "renderer.pipelines", stage: "all complete", phase: "finished",
      });
    }
  }

  async ensureExtentEngine() {
    await this.#runKernelOperation(
      "extent-prewarm",
      (kernel) => kernel.ensureExtentEngine(),
    );
  }

  async prewarmGpuPicking() {
    await this.#runKernelOperation(
      "picker-prewarm",
      (kernel) => kernel.prewarmGpuPicking(),
    );
  }

  async prewarmAllWithProgress(onEvent) {
    await this.#runKernelOperation(
      "prewarm-all",
      (kernel) => kernel.prewarmAllWithProgress(onEvent),
    );
  }

  async prewarmAll() {
    await this.#runKernelOperation(
      "prewarm-all",
      (kernel) => kernel.prewarmAll(),
    );
  }

  #settleOperation(token) {
    let cleanupError = null;
    let resized = false;
    if (this.#isCurrentOperation(token) && this.#pendingRelease?.token === token) {
      this.#pendingRelease = null;
      try {
        token.kernel.onRelease();
        const selected = token.kernel.hasSelection();
        dispatchFiggyEvent(this, "figgy-release", { selected });
        this.#emitPlotResizeRequest(token.kernel);
      } catch (error) {
        cleanupError = error;
      }
    }

    if (this.#isCurrentOperation(token) && this.#pendingResize?.token === token) {
      const { width, height, cssWidth, cssHeight, previous } = this.#pendingResize;
      this.#pendingResize = null;
      try {
        if (this.#isMonotonic(token.kernel)) {
          // The canvas keeps the kernel's size until the host resizes the
          // chart with its sources (#271). Assigning a size clears a
          // canvas, so only a size that changed is put back.
          if (this.#canvas.width !== previous.width) this.#canvas.width = previous.width;
          if (this.#canvas.height !== previous.height) this.#canvas.height = previous.height;
          dispatchFiggyEvent(this, "figgy-resize", {
            width,
            height,
            cssWidth,
            cssHeight,
            devicePixelRatio: this.#dpr,
            monotonic: true,
          });
        } else {
          token.kernel.resize(width, height);
          resized = true;
        }
      } catch (error) {
        cleanupError ??= error;
      }
    }

    if (this.#operationToken === token) {
      this.#operationToken = null;
    }
    if (token.disposal === "deferred") {
      token.disposal = "freed";
      if (token.kernel) {
        try {
          token.kernel.free();
        } catch (error) {
          cleanupError ??= error;
        }
      }
    }
    if (this.#pendingPrewarm) {
      Promise.resolve().then(() => this.#drainBackgroundPrewarm());
    }
    if (resized && !cleanupError && this.#kernel === token.kernel) {
      this.#handleStreamingResize();
    }
    if (this.#streamExecution || this.#streamSelection || this.#selectionDirty) this.#queueStreamTask();
    const execution = this.#streamExecution;
    if (execution?.cancelPromise && !execution.draining) {
      this.#drainStreamingCancellation(execution);
    }
    if (cleanupError) {
      throw cleanupError;
    }
  }

  free() {
    const operationToken = this.#operationToken;
    const active = this.#started
      || this.#kernel !== null
      || this.#resizeObserver !== null
      || this.#raf !== 0
      || this.#operationToken !== null;
    if (!active) {
      return;
    }

    const kernel = this.#kernel;
    this.#releaseSelectionRequest();
    this.#selectionDirty = false;
    this.#kernel = null;
    this.#pipelineStatus = null;
    this.#shaderSet = null;
    ++this.#lifecycleGeneration;
    operationToken?.cancel?.(abortError("chart disconnected during stream operation"));
    if (this.#streamExecution) {
      const execution = this.#streamExecution;
      this.#settleStreamingExecution(this.#streamExecution, "cancelled");
      if (!execution.draining && execution.cancelReject) {
        execution.cancelReject(abortError("chart freed before cancellation drain"));
      }
    }
    this.#streamReplay = null;
    this.#streamSources.clear();
    this.#lastStreamState = null;
    this.#streamRefreshRequested = false;
    if (this.#streamWake) {
      clearTimeout(this.#streamWake);
      this.#streamWake = 0;
    }
    this.#streamChannel?.port1.close();
    this.#streamChannel?.port2.close();
    this.#streamChannel = null;
    this.#streamTaskPending = false;
    this.#started = false;
    this.#lastPoint = null;
    this.#pendingResize = null;
    this.#pendingRelease = null;
    this.#pendingPrewarm = null;
    this.#operationToken = null;
    if (operationToken?.disposal === "attached") {
      operationToken.disposal = "deferred";
    }

    if (this.#raf) {
      cancelAnimationFrame(this.#raf);
      this.#raf = 0;
    }
    if (this.#resizeObserver) {
      this.#resizeObserver.disconnect();
      this.#resizeObserver = null;
    }
    const readyToken = this.#readyToken;
    if (readyToken.state === "pending") {
      const error = abortError("figgy chart connection ended before it became ready");
      readyToken.state = "rejected";
      readyToken.reject(error);
    }
    this.#resetReady();

    if (kernel) {
      if (operationToken?.kernel !== kernel) {
        kernel.free();
      }
    }
  }

  registerFont(bytes) { return this.#kernelForCall().registerFont(bytes); }
  // `limits`: `{ maxActiveCharts, maxInFlightChunks, maxColumnsPerChunk,
  // maxChunkInputBytes, maxInFlightGpuBytes }` (#499).
  configureStreaming(limits) {
    return this.#kernelForCall().configureStreaming(objectArg(limits, "limits"));
  }
  configureAutoResidency(memoryBudgetBytes, workingSetLimitBytes) {
    return this.#kernelForCall().configureAutoResidency(
      memoryBudgetBytes,
      workingSetLimitBytes,
    );
  }
  registerStreamingColumns(ids, revisions, sources) {
    const result = this.#kernelForCall().registerStreamingColumns(ids, revisions, sources);
    for (let index = 0; index < ids.length; index += 1) {
      this.#streamSources.set(ids[index], {
        revision: revisions[index],
        values: sources[index],
      });
    }
    return result;
  }
  replaceStreamingColumns(ids, revisions, sources) {
    const result = this.#kernelForCall().replaceStreamingColumns(ids, revisions, sources);
    for (let index = 0; index < ids.length; index += 1) {
      this.#streamSources.set(ids[index], {
        revision: revisions[index],
        values: sources[index],
      });
    }
    return result;
  }
  demoteAutoResidentColumns(ids, revisions, sources) {
    const result = this.#kernelForCall().demoteAutoResidentColumns(ids, revisions, sources);
    for (let index = 0; index < ids.length; index += 1) {
      this.#streamSources.set(ids[index], {
        revision: revisions[index],
        values: sources[index],
      });
    }
    return result;
  }
  #renderRangeStreamingChart({
    columns,
    maxPrimitivesPerChunk,
    maxFrameTimeMs,
    stallTimeoutMs,
    signal,
    onProgress,
    readRange,
  }) {
    const kernel = this.#kernelForCall();
    const ids = [];
    const revisions = [];
    const lengths = [];
    const encodings = [];
    const rangeSources = new Map();
    const seen = new Set();
    let registeredCount = 0;
    let changedCount = 0;
    for (const column of columns) {
      if (!column || typeof column.id !== "string" || column.id.length === 0) {
        throw coded(new TypeError("each streaming column needs a non-empty id"), "invalid_argument");
      }
      if (seen.has(column.id)) {
        throw coded(new TypeError(`streaming column ${column.id} appears more than once`), "invalid_argument");
      }
      if (!Number.isSafeInteger(column.revision) || column.revision < 0) {
        throw coded(new RangeError(`streaming column ${column.id} has an invalid revision`), "invalid_argument");
      }
      const valuesEncoding = column.values ? streamArrayEncoding(column.values) : null;
      if (column.values && !valuesEncoding) {
        throw coded(new TypeError(
          `streaming column ${column.id} values must be a Float32Array or Float64Array`,
        ), "invalid_argument");
      }
      const encoding = valuesEncoding ?? column.encoding;
      if (encoding !== "f32" && encoding !== "f64") {
        throw coded(new TypeError(`streaming column ${column.id} needs encoding 'f32' or 'f64'`), "invalid_argument");
      }
      const length = column.values?.length ?? column.length;
      if (!Number.isSafeInteger(length) || length < 0) {
        throw coded(new RangeError(`streaming column ${column.id} has an invalid length`), "invalid_argument");
      }
      if (!column.values && typeof readRange !== "function") {
        throw coded(new TypeError("readRange must be a function when a column has no typed array"), "invalid_argument");
      }
      seen.add(column.id);
      ids.push(column.id);
      revisions.push(column.revision);
      lengths.push(length);
      encodings.push(encoding);
      rangeSources.set(column.id, {
        revision: column.revision,
        length,
        encoding,
        values: column.values ?? null,
      });
      const current = this.#streamSources.get(column.id);
      if (current) {
        registeredCount += 1;
        if (current.revision === column.revision
            && ((current.length ?? current.values?.length) !== length
              || (current.encoding ?? streamArrayEncoding(current.values)) !== encoding)) {
          throw figgyError("stale", `streaming column ${column.id} changed metadata without a new revision`);
        }
        if (current.revision !== column.revision) {
          changedCount += 1;
        }
      }
    }

    if (!Number.isSafeInteger(this.#nextStreamExecution)) {
      throw figgyError("internal", "stream execution counter exhausted");
    }
    if (registeredCount !== 0 && registeredCount !== columns.length) {
      throw figgyError("invalid_argument", "one render request cannot mix new and registered range-provider columns");
    }
    if (registeredCount === 0) {
      kernel.registerStreamingColumnSources(ids, revisions, lengths, encodings);
    } else if (changedCount > 0) {
      const changedIds = [];
      const changedRevisions = [];
      const changedLengths = [];
      const changedEncodings = [];
      for (let index = 0; index < ids.length; index += 1) {
        if (this.#streamSources.get(ids[index]).revision === revisions[index]) continue;
        changedIds.push(ids[index]);
        changedRevisions.push(revisions[index]);
        changedLengths.push(lengths[index]);
        changedEncodings.push(encodings[index]);
      }
      kernel.replaceStreamingColumnSources(
        changedIds,
        changedRevisions,
        changedLengths,
        changedEncodings,
      );
    }
    for (const [id, source] of rangeSources) {
      this.#streamSources.set(id, { ...source });
    }
    const request = kernel._requestAutoStreamingChart(maxPrimitivesPerChunk);
    if (request.status === "active" && this.#streamExecution) {
      return this.#streamExecution.handle;
    }
    if (request.status === "complete") {
      if (this.#streamExecution) {
        const handle = this.#streamExecution.handle;
        this.#updateStreamProgress(this.#streamExecution, request);
        this.#settleStreamingExecution(this.#streamExecution, "complete");
        return handle;
      }
      return this.#completedStreamingJob(onProgress);
    }
    if (request.status !== "started") {
      throw figgyError("internal", `renderer returned unexpected automatic stream state: ${request.status}`);
    }
    if (!Number.isSafeInteger(this.#nextStreamExecution)) {
      kernel.interruptRender();
      throw figgyError("internal", "stream execution counter exhausted");
    }
    if (this.#streamExecution) {
      this.#settleStreamingExecution(this.#streamExecution, "superseded");
    }

    let resolve;
    let reject;
    const done = new Promise((yes, no) => {
      resolve = yes;
      reject = no;
    });
    const state = {
      executionId: this.#nextStreamExecution++,
      status: "running",
      submittedPrimitives: 0,
      totalPrimitives: 0,
      done,
    };
    const execution = {
      kernel,
      state,
      resolve,
      reject,
      settled: false,
      ids: [],
      revisions: [],
      sources: [],
      rangeSources,
      readRange,
      rangePending: false,
      rangeGeneration: 0,
      rangeResolved: null,
      rangeError: null,
      restartForResize: false,
      maxPrimitivesPerChunk,
      maxFrameTimeMs,
      stallTimeoutMs,
      chunkPrimitives: Math.min(maxPrimitivesPerChunk, 4096),
      lastProgressTime: performance.now(),
      signal,
      abortListener: null,
      onProgress,
      handle: null,
      replayToken: this.#streamReplay?.token,
      previousReplay: this.#streamReplay?.previousReplay ?? null,
    };
    execution.handle = new FiggyRenderJob(state, () => this.#cancelStreamingExecution(execution));
    this.#streamExecution = execution;
    this.#scheduleStreamWake();
    this.#queueStreamTask();
    try {
      this.#bindRangeStreamingSources(execution, request);
    } catch (error) {
      try {
        kernel.interruptRender();
      } catch {
        // Preserve the source identity error.
      }
      this.#settleStreamingExecution(execution, "failed", error);
      return execution.handle;
    }
    if (signal) {
      execution.abortListener = () => execution.handle.cancel();
      signal.addEventListener("abort", execution.abortListener, { once: true });
      if (signal.aborted) execution.abortListener();
    }
    this.#emitStreamingProgress(execution);
    return execution.handle;
  }
  renderStreamingChart({
    columns,
    maxPrimitivesPerChunk = 262144,
    maxFrameTimeMs = 8,
    stallTimeoutMs = 30000,
    signal = null,
    onProgress = null,
    readRange = null,
  } = {}) {
    this.#kernelForCall();
    if (!Array.isArray(columns) || columns.length === 0) {
      throw coded(new TypeError("columns must be a non-empty array"), "invalid_argument");
    }
    if (!Number.isSafeInteger(maxPrimitivesPerChunk) || maxPrimitivesPerChunk <= 0) {
      throw coded(new RangeError("maxPrimitivesPerChunk must be a positive safe integer"), "invalid_argument");
    }
    if (!Number.isFinite(maxFrameTimeMs) || maxFrameTimeMs <= 0) {
      throw coded(new RangeError("maxFrameTimeMs must be finite and positive"), "invalid_argument");
    }
    if (!Number.isFinite(stallTimeoutMs) || stallTimeoutMs < 0) {
      throw coded(new RangeError("stallTimeoutMs must be finite and non-negative (0 disables it)"), "invalid_argument");
    }
    if (onProgress !== null && typeof onProgress !== "function") {
      throw coded(new TypeError("onProgress must be a function"), "invalid_argument");
    }
    if (signal !== null
        && (typeof signal.addEventListener !== "function"
          || typeof signal.removeEventListener !== "function")) {
      throw coded(new TypeError("signal must be an AbortSignal"), "invalid_argument");
    }
    if (readRange !== null && typeof readRange !== "function") {
      throw coded(new TypeError("readRange must be a function"), "invalid_argument");
    }
    const replay = this.#createStreamReplay(
      columns,
      maxPrimitivesPerChunk,
      onProgress,
      readRange,
      maxFrameTimeMs,
      stallTimeoutMs,
    );
    if (readRange !== null || columns.some((column) => !column?.values)) {
      return this.#renderWithStreamReplay(
        replay,
        () => this.#renderRangeStreamingChart({
          columns,
          maxPrimitivesPerChunk,
          maxFrameTimeMs,
          stallTimeoutMs,
          signal,
          onProgress,
          readRange,
        }),
      );
    }

    return this.#renderWithStreamReplay(
      replay,
      () => this.#renderTypedArrayStreamingChart({
        columns,
        maxPrimitivesPerChunk,
        maxFrameTimeMs,
        stallTimeoutMs,
        signal,
        onProgress,
      }),
    );
  }

  #renderTypedArrayStreamingChart({
    columns,
    maxPrimitivesPerChunk,
    maxFrameTimeMs,
    stallTimeoutMs,
    signal,
    onProgress,
  }) {
    const kernel = this.#kernelForCall();

    const ids = [];
    const revisions = [];
    const sources = [];
    const seen = new Set();
    let existing = 0;
    for (const column of columns) {
      if (!column || typeof column.id !== "string" || column.id.length === 0) {
        throw coded(new TypeError("each streaming column needs a non-empty id"), "invalid_argument");
      }
      if (seen.has(column.id)) {
        throw coded(new TypeError(`streaming column ${column.id} appears more than once`), "invalid_argument");
      }
      if (!Number.isSafeInteger(column.revision) || column.revision < 0) {
        throw coded(new RangeError(`streaming column ${column.id} has an invalid revision`), "invalid_argument");
      }
      if (!column.values || !Number.isSafeInteger(column.values.length)) {
        throw coded(new TypeError(`streaming column ${column.id} needs a typed-array source`), "invalid_argument");
      }
      seen.add(column.id);
      ids.push(column.id);
      revisions.push(column.revision);
      sources.push(column.values);
      existing += this.#streamSources.has(column.id) ? 1 : 0;
    }
    if (existing !== 0 && existing !== columns.length) {
      throw figgyError("invalid_argument", "one render request cannot mix newly registered and replacement streaming columns");
    }

    if (existing === 0) {
      this.registerStreamingColumns(ids, revisions, sources);
    } else {
      const changedIds = [];
      const changedRevisions = [];
      const changedSources = [];
      for (let index = 0; index < ids.length; index += 1) {
        const current = this.#streamSources.get(ids[index]);
        if (current.revision === revisions[index]) {
          if (current.values && current.values !== sources[index]) {
            throw figgyError("stale", `streaming column ${ids[index]} changed values without a new revision`);
          }
          if (!current.values) {
            if (current.length !== sources[index].length
                || current.encoding !== streamArrayEncoding(sources[index])) {
              throw figgyError("stale", `streaming column ${ids[index]} changed metadata without a new revision`);
            }
            this.#streamSources.set(ids[index], { ...current, values: sources[index] });
          }
          continue;
        }
        changedIds.push(ids[index]);
        changedRevisions.push(revisions[index]);
        changedSources.push(sources[index]);
      }
      if (changedIds.length > 0) {
        this.replaceStreamingColumns(changedIds, changedRevisions, changedSources);
      }
    }

    const request = kernel._requestAutoStreamingChart(maxPrimitivesPerChunk);
    if (request.status === "active" && this.#streamExecution) {
      return this.#streamExecution.handle;
    }
    if (request.status === "complete" && this.#streamExecution) {
      const handle = this.#streamExecution.handle;
      this.#updateStreamProgress(this.#streamExecution, request);
      this.#settleStreamingExecution(this.#streamExecution, "complete");
      return handle;
    }
    if (request.status === "complete") {
      return this.#completedStreamingJob(onProgress);
    }
    if (request.status !== "started") {
      throw figgyError("internal", `renderer returned unexpected automatic stream state: ${request.status}`);
    }
    if (!Number.isSafeInteger(this.#nextStreamExecution)) {
      kernel.interruptRender();
      throw figgyError("internal", "stream execution counter exhausted");
    }

    if (this.#streamExecution) {
      this.#settleStreamingExecution(this.#streamExecution, "superseded");
    }
    let resolve;
    let reject;
    const done = new Promise((yes, no) => {
      resolve = yes;
      reject = no;
    });
    const state = {
      executionId: this.#nextStreamExecution++,
      status: "running",
      submittedPrimitives: 0,
      totalPrimitives: 0,
      done,
    };
    const execution = {
      kernel,
      state,
      resolve,
      reject,
      settled: false,
      ids: [],
      revisions: [],
      sources: [],
      maxPrimitivesPerChunk,
      maxFrameTimeMs,
      stallTimeoutMs,
      chunkPrimitives: Math.min(maxPrimitivesPerChunk, 4096),
      lastProgressTime: performance.now(),
      signal,
      abortListener: null,
      onProgress,
      handle: null,
      replayToken: this.#streamReplay?.token,
      previousReplay: this.#streamReplay?.previousReplay ?? null,
    };
    execution.handle = new FiggyRenderJob(state, () => this.#cancelStreamingExecution(execution));
    this.#streamExecution = execution;
    this.#scheduleStreamWake();
    this.#queueStreamTask();
    try {
      this.#bindStreamingSources(execution, request);
    } catch (error) {
      try {
        kernel.interruptRender();
      } catch {
        // Preserve the original missing-source contract failure.
      }
      this.#settleStreamingExecution(execution, "failed", error);
      return execution.handle;
    }
    if (signal) {
      execution.abortListener = () => execution.handle.cancel();
      signal.addEventListener("abort", execution.abortListener, { once: true });
      if (signal.aborted) {
        execution.abortListener();
      }
    }
    this.#emitStreamingProgress(execution);
    return execution.handle;
  }
  renderChart(options = {}) {
    return this.renderStreamingChart(options);
  }
  streamStatus() {
    const state = this.#streamExecution?.state ?? this.#lastStreamState;
    const renderer = JSON.parse(this.#kernelForCall().streamStatus());
    return {
      ...renderer,
      execution_id: state?.executionId ?? null,
      execution_status: state?.status ?? null,
    };
  }
  inspectColumnAdmission(metadata) {
    if (!Array.isArray(metadata)) throw coded(new TypeError("metadata must be an array"), "invalid_argument");
    const lengths = metadata.map((column) => {
      if (!column || !Number.isSafeInteger(column.length) || column.length < 0) {
        throw coded(new TypeError("each column metadata entry needs a non-negative safe integer length"), "invalid_argument");
      }
      return column.length;
    });
    return JSON.parse(this.#kernelForCall().inspectColumnAdmission(lengths));
  }
  streamingCapabilities() {
    return JSON.parse(this.#kernelForCall().streamingCapabilities());
  }
  setPoolAutoGrowth(enabled) {
    if (typeof enabled !== "boolean") throw coded(new TypeError("enabled must be a boolean"), "invalid_argument");
    return this.#kernelForCall().setPoolAutoGrowth(enabled);
  }
  /// The shader set the chart compiles (#299): "basic" or "full". Before the
  /// chart is ready it is the `shaders` attribute ("basic" when absent).
  get shaders() {
    return this.#shaderSet ?? this.getAttribute("shaders") ?? "basic";
  }

  /// Ask for a shader set (#299): "basic" or "full"; any other value throws.
  /// It sets the `shaders` attribute, which a chart reads when it connects,
  /// and moves a ready chart to at least that set at once (a chart never
  /// goes back to "basic").
  set shaders(value) {
    if (value !== "basic" && value !== "full") {
      throw coded(new TypeError(`shaders must be "basic" or "full", got ${JSON.stringify(value)}`), "invalid_argument");
    }
    if (this.#kernel) {
      const kernel = this.#kernelForCall();
      kernel.requireShaderSet(value);
      this.#shaderSet = kernel.shaderSet();
    }
    this.setAttribute("shaders", value);
  }

  gpuMemoryStatus() {
    return this.#kernelForCall().gpuMemoryStatus();
  }
  async releaseUnusedGpuMemory() {
    if (this.#streamExecution) {
      throw figgyError("stream_active", "finish or cancel the active stream before GPU pool cleanup");
    }
    return this.#runKernelOperation(
      "gpu-memory-cleanup",
      (kernel) => kernel.releaseUnusedGpuMemory(),
    );
  }
  registerStreamingColumnSources(ids, revisions, lengths, encodings) {
    const result = this.#kernelForCall().registerStreamingColumnSources(
      ids, revisions, lengths, encodings,
    );
    for (let index = 0; index < ids.length; index += 1) {
      this.#streamSources.set(ids[index], {
        revision: revisions[index], length: lengths[index], encoding: encodings[index], values: null,
      });
    }
    return result;
  }
  replaceStreamingColumnSources(ids, revisions, lengths, encodings) {
    const result = this.#kernelForCall().replaceStreamingColumnSources(
      ids, revisions, lengths, encodings,
    );
    for (let index = 0; index < ids.length; index += 1) {
      this.#streamSources.set(ids[index], {
        revision: revisions[index], length: lengths[index], encoding: encodings[index], values: null,
      });
    }
    this.#notifyStreamingMutation();
    return result;
  }
  interruptRender() { return this.#kernelForCall().interruptRender(); }
  streamingUsage() { return this.#kernelForCall().streamingUsage(); }
  registerColumnF32(id, data) { return this.#kernelForCall().registerColumnF32(id, data); }
  registerColumnF64(id, data) { return this.#kernelForCall().registerColumnF64(id, data); }
  // Matrix batch: `data` is one flat buffer of ids.length x valuesPerColumn
  // values, in id order. One upload for the whole batch, all-or-nothing.
  registerColumnsF32(ids, data, valuesPerColumn) {
    return this.#kernelForCall().registerColumnsF32(ids, data, valuesPerColumn);
  }
  registerColumnsF64(ids, data, valuesPerColumn) {
    return this.#kernelForCall().registerColumnsF64(ids, data, valuesPerColumn);
  }
  updateRegisterColumnF32(id, data) {
    return this.#mutateChart("updateRegisterColumnF32", id, data);
  }
  updateRegisterColumnF64(id, data) {
    return this.#mutateChart("updateRegisterColumnF64", id, data);
  }
  removeColumn(id) { return this.#mutateChart("removeColumn", id); }
  removeColumns(ids) { return this.#mutateChart("removeColumns", ids); }
  setSeriesLabel(seriesId, label) { return this.#mutateChart("setSeriesLabel", seriesId, label); }
  removeSeries(seriesId) { return this.#mutateChart("removeSeries", seriesId); }
  autoFitX(column, padding) { return this.#mutateChart("autoFitX", column, padding); }
  autoFitY(column, padding) { return this.#mutateChart("autoFitY", column, padding); }
  autoFitOverlayY(layer, column, padding) {
    return this.#mutateChart("autoFitOverlayY", layer, column, padding);
  }
  autoFitOverlayX(layer, column, padding) {
    return this.#mutateChart("autoFitOverlayX", layer, column, padding);
  }
  // `layer`: "Base", "Annotations", { Overlay: n }, { Subplot: i } or
  // { SubplotOverlay: [i, j] }: a layer value, which may be a string.
  setActiveLayer(layer) {
    return this.#mutateChart("setActiveLayer", layer);
  }
  activeLayer() { return this.#kernelForCall().activeLayer(); }
  autoFitColorbar(padding) { return this.#mutateChart("autoFitColorbar", padding); }
  // Every axis the series use, from their registered columns, in one call
  // (#297): the fit for a first plot. Synchronous; `autoFitAll` measures
  // the active layer's drawn extents instead.
  fitRanges() { return this.#mutateChart("fitRanges"); }
  // A candidate config fitted without installing it (#312): an object in,
  // an object out; the chart is untouched. The Y variant keeps every X
  // axis; the scoped one (#334) moves only the axes its scope selects.
  fitConfig(config, padding) {
    return this.#kernelForCall().fitConfig(objectArg(config, "config"), padding);
  }
  fitYAxesConfig(config, padding) {
    return this.#kernelForCall().fitYAxesConfig(objectArg(config, "config"), padding);
  }
  fitConfigScoped(config, scope, padding) {
    return this.#kernelForCall().fitConfigScoped(
      objectArg(config, "config"), objectArg(scope, "scope"), padding);
  }
  // One series' style domain from its columns' statistics (#312).
  fitPointSizeDomain(seriesId) { return this.#mutateChart("fitPointSizeDomain", seriesId); }
  fitVectorScale(seriesId, target) {
    return this.#mutateChart("fitVectorScale", seriesId, target);
  }
  // Edit safety (#311): end every selection and pointer gesture, read a
  // column's revision, check a candidate document's streaming support, and
  // upload one column in chunks. The upload handle's `commit()` installs the
  // column on this element's chart.
  clearSelection() { return this.#mutateChart("clearSelection"); }
  // The selected point's details (#447) await GPU readbacks, so the read
  // holds the operation gate: frames and pointer edits wait for it.
  async selectionDetails() {
    return (await this.#runKernelOperation(
      "selection-details", (kernel) => kernel.selectionDetails())) ?? null;
  }
  stepSelection(dx, dy) { return this.#mutateChart("stepSelection", dx, dy); }
  columnRevision(id) { return this.#kernelForCall().columnRevision(id); }
  inspectStreamingCapabilities(config, series) {
    return JSON.parse(this.#kernelForCall().inspectStreamingCapabilities(
      JSON.stringify(objectArg(config, "config")), JSON.stringify(objectArg(series, "series"))));
  }
  // `column`: `{ id, length, encoding, sourceRevision?, maxChunkBytes }`
  // (#499).
  beginColumnUpload(column) {
    const handle = this.#kernelForCall().beginColumnUpload(objectArg(column, "column"));
    return {
      push: (offset, chunk) => handle.push(offset, chunk),
      commit: () => {
        const result = handle.commit(this.#kernelForCall().page);
        this.#notifyStreamingMutation();
        return result;
      },
      cancel: () => handle.cancel(),
      written: () => handle.written(),
      length: () => handle.length(),
      isOpen: () => handle.isOpen(),
      // Releases the wasm object (and a staging buffer still held) now
      // instead of at garbage collection. The wrapper is unusable after.
      free: () => handle.free(),
    };
  }
  // Several chunked columns and the next config and series in one commit
  // (#334). The transaction's `stage(column)` and `commit()` use this
  // element's chart.
  beginColumnsTransaction(maxChunkBytes) {
    const tx = this.#kernelForCall().beginColumnsTransaction(maxChunkBytes);
    return {
      stage: (column) => tx.stage(this.#kernelForCall().page, objectArg(column, "column")),
      push: (id, offset, chunk) => tx.push(id, offset, chunk),
      setState: (config, series) =>
        tx.setState(objectArg(config, "config"), optionalObjectArg(series, "series")),
      commit: () => {
        const result = tx.commit(this.#kernelForCall().page);
        this.#notifyStreamingMutation();
        return result;
      },
      cancel: () => tx.cancel(),
      isOpen: () => tx.isOpen(),
      written: (id) => tx.written(id),
      length: (id) => tx.length(id),
      stagedCount: () => tx.stagedCount(),
      hasState: () => tx.hasState(),
      free: () => tx.free(),
    };
  }
  // Editor queries (#312): objects in and out; nothing on the chart
  // changes.
  annotationPreview(item) {
    return this.#kernelForCall().annotationPreview(objectArg(item, "annotation"));
  }
  convertAnnotationAnchor(item, kind) {
    return this.#kernelForCall().convertAnnotationAnchor(objectArg(item, "annotation"), kind);
  }
  // Optional physical surface dimensions (#334): both or neither.
  inspectDocumentLayout(config, surfaceWidth, surfaceHeight) {
    return this.#kernelForCall().inspectDocumentLayout(
      optionalObjectArg(config, "config"),
      surfaceWidth ?? undefined,
      surfaceHeight ?? undefined,
    );
  }
  panelAt(x, y) { return this.#kernelForCall().panelAt(x, y); }
  dataAreaRect() { return this.#kernelForCall().dataAreaRect(); }
  legendEntry(seriesId) { return this.#kernelForCall().legendEntry(seriesId); }
  renderWarnings() { return this.#kernelForCall().renderWarnings(); }
  readiness() { return this.#kernelForCall().readiness(); }
  async autoFitAll(padding) {
    const kernel = this.#kernelForCall();
    if (kernel._requestStreamAutoFit(padding)) {
      let execution = this.#streamExecution;
      let job;
      if (execution) {
        if (execution.cancelPromise) throw abortError("stream is cancelling");
        execution.reconcileRequested = true;
        this.#queueStreamTask();
        job = execution.handle;
      } else if (this.#streamReplay) {
        job = this.#replayCompletedStreamAfterResize();
      } else {
        const columns = [...this.#streamSources].map(([id, source]) => ({ id, ...source }));
        if (!columns.length || columns.some((column) => !column.values)) {
          throw figgyError("streamed_source", "stream auto-fit needs replayable sources; call renderChart with readRange first");
        }
        job = this.renderChart({ columns });
      }
      if (!job) throw figgyError("internal", "stream auto-fit could not start its replay");
      const result = await job.done;
      if (result.status !== "complete" && result.status !== "resident") {
        throw abortError(`stream auto-fit ${result.status}`);
      }
      if (this.#kernel !== kernel) throw abortError("chart was freed during auto-fit");
      if (job.autoFitPending) {
        throw figgyError("internal", "stream completed without committing the requested auto-fit");
      }
      return;
    }
    await this.#runKernelOperation(
      "auto-fit",
      (kernel) => kernel.autoFitAll(padding),
    );
  }
  setContourNiceLevels(seriesId, targetCount, useColormapColors) {
    return this.#mutateChart("setContourNiceLevels",
      seriesId,
      targetCount,
      useColormapColors,
    );
  }
  seriesDrawInfo(seriesId) {
    return this.#kernelForCall().seriesDrawInfo(seriesId);
  }
  // Monotonic-x line series (#271): a group's source is
  // `{ group, start, interval, data, stride?, columns? }`, its samples at
  // `start + i * interval`: one typed array per channel, or one
  // interleaved array with a stride. Four calls move a group's x-to-pixel
  // mapping and each takes its source: `setMonotonic` (the only call that
  // sets the x range: `[xMin, xMax]`, "autoscale" or `{ trailing: span }`,
  // which then follows the newest samples, #587), `appendMonotonic`
  // (the new samples, `{ group, data, stride?, columns? }`),
  // `resizeMonotonic` and `fitLayout`. Every other setting needs no
  // source. A canvas resize of a chart with monotonic series waits for the
  // host: `figgy-resize` carries `monotonic: true` and the canvas keeps its
  // size until `resizeMonotonic(sources)`. `needsSource()` lists the
  // series whose group was never supplied.
  setMonotonic(source, range) {
    return this.#mutateChart("setMonotonic", objectArg(source, "source"), range);
  }
  appendMonotonic(samples, options) {
    return this.#mutateChart(
      "appendMonotonic", objectArg(samples, "samples"), optionalObjectArg(options, "options"));
  }
  // Several groups that share an x axis (#618): one source (or samples
  // object) per group, in one atomic call. A sliding append moves every
  // group by the largest span among the entries.
  setMonotonicGroups(sources, range) {
    return this.#mutateChart("setMonotonicGroups", objectArg(sources, "sources"), range);
  }
  appendMonotonicGroups(samples, options) {
    return this.#mutateChart(
      "appendMonotonicGroups", objectArg(samples, "samples"), optionalObjectArg(options, "options"));
  }
  needsSource() { return this.#kernelForCall().needsSource(); }
  monotonicGroups() { return this.#kernelForCall().monotonicGroups(); }
  // A monotonic chart (#271): the only chart that holds monotonic series.
  setMonotonicDocument(config, series) {
    return this.#mutateChart("setMonotonicDocument",
      objectArg(config, "config"), objectArg(series, "series"));
  }
  clearMonotonicDocument() { return this.#mutateChart("clearMonotonicDocument"); }
  // `sources`: `[{ group, start, interval, data, stride?, columns? }]`.
  // `plotArea`: the rect a `figgy-plot-resize` event proposed, or undefined.
  resizeMonotonic(sources, plotArea) {
    const size = this.#measureCanvas();
    const kernel = this.#kernelForCall();
    kernel.resizeMonotonic(size.width, size.height, sources, plotArea);
    this.#canvas.width = size.width;
    this.#canvas.height = size.height;
    this.#pendingResize = null;
    this.#notifyStreamingMutation();
  }
  // A chart without monotonic series takes no argument.
  fitLayout(sources) { return this.#mutateChart("fitLayout", sources); }
  setTitle(text) { return this.#mutateChart("setTitle", text); }
  setXTitle(text) { return this.#mutateChart("setXTitle", text); }
  setYTitle(text) { return this.#mutateChart("setYTitle", text); }
  setColorbarTitle(text) { return this.#mutateChart("setColorbarTitle", text); }
  setColorbarAxis(axis) {
    return this.#mutateChart("setColorbarAxis", objectArg(axis, "axis"));
  }
  // `area`: `{ x, y, width, height }` in document pixels (#499), the shape
  // `subplotArea(index)` returns.
  setSubplotArea(index, area) {
    return this.#mutateChart("setSubplotArea", index, objectArg(area, "area"));
  }
  subplotArea(index) { return this.#kernelForCall().subplotArea(index); }
  // `dock`: `{ parent, side, gap?, thickness }` (#647), or null to undock.
  setSubplotDock(index, dock) {
    return this.#mutateChart("setSubplotDock", index, dock ?? null);
  }
  subplotDock(index) { return this.#kernelForCall().subplotDock(index); }
  setSubplotBackground(index, color) {
    return this.#mutateChart("setSubplotBackground", index, color ?? null);
  }
  setSubplotTextScale(index, mode) {
    return this.#mutateChart("setSubplotTextScale", index, mode);
  }
  subplotTextScale(index) { return this.#kernelForCall().subplotTextScale(index); }
  subplotTextFactor(index) { return this.#kernelForCall().subplotTextFactor(index); }
  // The whole document: the chart and every subplot.
  applyTheme(name) { return this.#mutateChart("applyTheme", name); }
  // `scope`: "all", "base", an array of subplot indices (those subplots
  // alone) or an array holding "base" (the base chart and those subplots).
  applyThemeTo(name, scope = "all") {
    return this.#mutateChart("applyThemeTo", name, scope);
  }
  themeNames() { return this.#kernelForCall().themeNames(); }
  theme(name) { return this.#kernelForCall().theme(name); }
  subplotTheme(index, name) { return this.#kernelForCall().subplotTheme(index, name); }
  // `cycle`: a palette name such as "Balanced" (#499).
  themeWithPalette(name, cycle) {
    return this.#kernelForCall().themeWithPalette(name, cycle);
  }
  applyCustomTheme(theme) { return this.#mutateChart("applyCustomTheme", theme); }
  applyCustomThemeTo(theme, scope = "all") {
    return this.#mutateChart("applyCustomThemeTo", theme, scope);
  }
  // `color`: `{ r, g, b, a }`, or null for a transparent chart area.
  setBackground(color) {
    return this.#mutateChart("setBackground", color ?? null);
  }
  insets() { return this.#kernelForCall().insets(); }
  // `preset`: an axis preset name such as "BoxedInward"; `cycle`: a
  // palette name such as "Balanced" (#499).
  applyAxisPreset(preset) { return this.#mutateChart("applyAxisPreset", preset); }
  applyColorCycle(cycle) { return this.#mutateChart("applyColorCycle", cycle); }
  // The 3D publication look (#564); true when a 3D view was lit.
  applyPublication3d() { return this.#mutateChart("applyPublication3d"); }
  getConfig() { return this.#kernelForCall().getConfig(); }
  setConfig(config) { return this.#mutateChart("setConfig", objectArg(config, "config")); }
  getSeries() { return this.#kernelForCall().getSeries(); }
  setSeries(series) { return this.#mutateChart("setSeries", objectArg(series, "series")); }
  // The document text forms (#499): the saved JSON of the config and the
  // series, for a host that writes them to a file or a store.
  getConfigJson() { return this.#kernelForCall().getConfigJson(); }
  setConfigJson(text) { return this.#mutateChart("setConfigJson", textArg(text, "text")); }
  getSeriesJson() { return this.#kernelForCall().getSeriesJson(); }
  setSeriesJson(text) { return this.#mutateChart("setSeriesJson", textArg(text, "text")); }
  resetLegendFromSeriesLabels() { return this.#mutateChart("resetLegendFromSeriesLabels"); }
  hitTest(x, y) {
    const hit = this.#kernelForCall().hitTest(x, y);
    return hit === undefined ? null : hit;
  }
  async pickPoint(x, y, maxDistancePx) {
    // The renderer only picks a completed chart-local packed view. A streamed
    // image without that cache returns no hit; it never replays its source.
    const hit = await this.#runKernelOperation(
      "pick",
      (kernel) => kernel.pickPoint(x, y, maxDistancePx),
    );
    return hit ?? null;
  }
  async pickData(x, y, maxDistancePx) {
    const hit = await this.#runKernelOperation(
      "pick",
      (kernel) => kernel.pickData(x, y, maxDistancePx),
    );
    return hit ?? null;
  }
  nextViewPointIndex(sourceId, seriesId, current, forward) {
    const index = this.#kernelForCall().nextViewPointIndex(sourceId ?? undefined, seriesId, current, forward);
    return index === undefined ? null : index;
  }
  setPickedData(picked) {
    return this.#mutateSelection("setPickedData", picked === null ? null : objectArg(picked, "picked"));
  }
  // `color`: `{ r, g, b, a }` (#499), the colour object `setBackground`
  // takes.
  setClearColor(color) { return this.#mutateChart("setClearColor", objectArg(color, "color")); }
  onPress(x, y) { return this.#mutateChart("onPress", x, y); }
  // A value label a pick reported (`hit.label_id`): selects it and starts
  // its drag; the pointer's moves then move it.
  pressValueLabel(labelId) { return this.#mutateChart("pressValueLabel", labelId); }
  onMove(dx, dy) { return this.#mutateChart("onMove", dx, dy); }
  onRelease() { return this.#mutateChart("onRelease"); }
  hasSelection() { return this.#kernelForCall().hasSelection(); }
  // Feynman diagrams (#234): commit the place of every unplaced vertex of
  // the series. Returns whether anything was written.
  placeFeynmanVertices(seriesId) {
    return this.#mutateChart("placeFeynmanVertices", seriesId);
  }
  // A Feynman vertex, propagator or label (`kind`, `index`, `part`), a
  // range link (`extentPx`: the bar's drawn length, or undefined) or an
  // energy-level label a pick reported: selects it and starts its drag.
  pressFeynman(seriesId, kind, index, part) {
    return this.#mutateChart("pressFeynman", seriesId, kind, index, part ?? undefined);
  }
  pressRangeLink(seriesId, index, extentPx) {
    return this.#mutateChart("pressRangeLink", seriesId, index, extentPx ?? undefined);
  }
  // A range link's exit (`offset`: a fraction 0..=1 of its predecessor's
  // drawn length, or null to let the layout choose).
  setLinkExitOffset(seriesId, index, offset) {
    return this.#mutateChart("setLinkExitOffset", seriesId, index, offset ?? undefined);
  }
  pressEnergyLabel(seriesId, part, index) {
    return this.#mutateChart("pressEnergyLabel", seriesId, part, index);
  }

  // The snap modifier (#440): while held, a decoration or annotation drag
  // follows the pointer exactly. The element already holds it while Alt /
  // Option is down on a pointer event; a host holds it from elsewhere (a
  // toolbar toggle) with `setSnapModifier(true)` until it passes false.
  setSnapModifier(held) {
    if (typeof held !== "boolean") {
      throw coded(new TypeError("held must be a boolean"), "invalid_argument");
    }
    this.#mutateChart("setSnapModifier", held);
    this.#snapHeld = held;
  }

  // The annotation layer (#312, #315, #499), addressed by id:
  // `annotations()` lists the drawn items, `addAnnotation(item)` returns
  // the new item's id (an item without one takes `"annotation-<n>"`), and
  // every other call takes the id `annotationIds()` lists.
  annotations() { return this.#kernelForCall().annotations(); }
  annotationIds() { return this.#kernelForCall().annotationIds(); }
  addAnnotation(item) {
    return this.#mutateChart("addAnnotation", objectArg(item, "annotation"));
  }
  setAnnotation(id, item) {
    return this.#mutateChart("setAnnotation", id, objectArg(item, "annotation"));
  }
  removeAnnotation(id) { return this.#mutateChart("removeAnnotation", id); }
  // `handle`: a resize handle name from `annotationHandle`, or undefined
  // to move the item.
  dragAnnotation(id, dx, dy, handle) {
    return this.#mutateChart("dragAnnotation", id, dx, dy, handle ?? undefined);
  }
  hitAnnotation(x, y) {
    return this.#kernelForCall().hitAnnotation(x, y) ?? null;
  }
  // The resize handle or vertex of annotation `id` under (x, y), or null.
  annotationHandle(id, x, y) {
    return this.#kernelForCall().annotationHandle(id, x, y) ?? null;
  }
  annotationVertex(id, x, y) {
    return this.#kernelForCall().annotationVertex(id, x, y) ?? null;
  }
  // `text`: a RichText object; `corner`: a NoteAlign name ("TopLeft",
  // "Top", ..., "BottomRight"). Returns the note's id.
  addCornerNote(text, corner) {
    return this.#mutateChart("addCornerNote", objectArg(text, "text"), corner);
  }
  // `id`: an annotation id, or null to clear the annotation selection.
  selectAnnotation(id) {
    return this.#mutateChart("selectAnnotation", id ?? undefined);
  }
  selectedAnnotation() { return this.#kernelForCall().selectedAnnotation() ?? null; }

  // Linked selection (#651): a row set column (a Uint32Array of rows) that
  // a series highlights through `highlight_rows`, and the rows a series has
  // selected, to pass to another chart's row set.
  upsertRowSet(id, rows) { return this.#mutateChart("upsertRowSet", id, rows); }
  removeRowSet(id) { return this.#mutateChart("removeRowSet", id); }
  selectedRows(seriesId) { return this.#kernelForCall().selectedRows(seriesId); }
  // Lasso and box selection (#684): the rows of `seriesId` drawn inside a
  // polygon (or a box, given as two corners) in canvas pixels.
  async selectRegion(seriesId, points, options) {
    return this.#runKernelOperation(
      "pick",
      (kernel) => kernel.selectRegion(seriesId, points, options),
    );
  }
  setAnnotationsVisible(visible) {
    return this.#mutateChart("setAnnotationsVisible", visible);
  }
  annotationWarnings() { return this.#kernelForCall().annotationWarnings(); }
  // An anchor (`kind`: "Data" or "Ratio") at canvas point (x, y).
  pointerToAnchor(x, y, kind) {
    return this.#kernelForCall().pointerToAnchor(x, y, kind);
  }

  // A decoration's drawn rectangle (`target`: a hit id such as "title").
  decorationBounds(target) {
    return this.#kernelForCall().decorationBounds(target);
  }
  // Fit subplot `index`'s `axis` ("x" or "y") to `columns`.
  autoFitSubplot(index, axis, columns, padding) {
    return this.#mutateChart("autoFitSubplot", index, axis, columns, padding);
  }
  // Zoom the view about its centre by `factor`; returns whether it moved.
  zoomView(factor) { return this.#mutateChart("zoomView", factor); }

  // Legacy bounded documents opened as Cartesian charts (#334): the
  // document and the loss policy (`{ refuse: [path, ...] | "any" }`,
  // optional) are objects, and the conversion report comes back as one.
  setCategoricalDocument(document, options) {
    return this.#mutateChart("setCategoricalDocument",
      objectArg(document, "document"), optionalObjectArg(options, "options"));
  }
  setBoxplotDocument(document, options) {
    return this.#mutateChart("setBoxplotDocument",
      objectArg(document, "document"), optionalObjectArg(options, "options"));
  }
  setRadarDocument(document, options) {
    return this.#mutateChart("setRadarDocument",
      objectArg(document, "document"), optionalObjectArg(options, "options"));
  }

  // The bio chart calls (#946): each builds the chart from the page's
  // columns; refused with `feature_disabled` in a build without `bio`.
  setVolcano(options) { return this.#mutateChart("setVolcano", objectArg(options, "options")); }
  setMaPlot(options) { return this.#mutateChart("setMaPlot", objectArg(options, "options")); }
  setManhattan(options) { return this.#mutateChart("setManhattan", objectArg(options, "options")); }
  setQqPlot(options) { return this.#mutateChart("setQqPlot", objectArg(options, "options")); }
  setPaeMatrix(options) { return this.#mutateChart("setPaeMatrix", objectArg(options, "options")); }
  setPlddtStructure(options) { return this.#mutateChart("setPlddtStructure", objectArg(options, "options")); }
  setKaplanMeier(options) { return this.#mutateChart("setKaplanMeier", objectArg(options, "options")); }
  setForestPlot(options) { return this.#mutateChart("setForestPlot", objectArg(options, "options")); }
  setSwimmerPlot(options) { return this.#mutateChart("setSwimmerPlot", objectArg(options, "options")); }
  setSpiderPlot(options) { return this.#mutateChart("setSpiderPlot", objectArg(options, "options")); }
  setEmbedding(options) { return this.#mutateChart("setEmbedding", objectArg(options, "options")); }
  setRidgelinePlot(options) { return this.#mutateChart("setRidgelinePlot", objectArg(options, "options")); }
  setBiplot(options) { return this.#mutateChart("setBiplot", objectArg(options, "options")); }
  setMutationLollipop(options) { return this.#mutateChart("setMutationLollipop", objectArg(options, "options")); }
  setMirrorSpectrum(options) { return this.#mutateChart("setMirrorSpectrum", objectArg(options, "options")); }
  setSbs96(options) { return this.#mutateChart("setSbs96", objectArg(options, "options")); }
  setSequenceLogo(options) { return this.#mutateChart("setSequenceLogo", objectArg(options, "options")); }
  setOncoprint(options) { return this.#mutateChart("setOncoprint", objectArg(options, "options")); }
  setUpSet(options) { return this.#mutateChart("setUpSet", objectArg(options, "options")); }
  setDotPlot(options) { return this.#mutateChart("setDotPlot", objectArg(options, "options")); }
  setClusteredHeatmap(options) { return this.#mutateChart("setClusteredHeatmap", objectArg(options, "options")); }
  setMsa(options) { return this.#mutateChart("setMsa", objectArg(options, "options")); }
  setGenomeTracks(options) { return this.#mutateChart("setGenomeTracks", objectArg(options, "options")); }
  setKaryotype(options) { return this.#mutateChart("setKaryotype", objectArg(options, "options")); }
  setLinearSynteny(options) { return this.#mutateChart("setLinearSynteny", objectArg(options, "options")); }
  setGenomeDotPlot(options) { return this.#mutateChart("setGenomeDotPlot", objectArg(options, "options")); }
  setCircos(options) { return this.#mutateChart("setCircos", objectArg(options, "options")); }
  setHicMap(options) { return this.#mutateChart("setHicMap", objectArg(options, "options")); }
  setFluorescenceImage(options) { return this.#mutateChart("setFluorescenceImage", objectArg(options, "options")); }
  setSpatialOmics(options) { return this.#mutateChart("setSpatialOmics", objectArg(options, "options")); }
  setTrajectory(options) { return this.#mutateChart("setTrajectory", objectArg(options, "options")); }
  setPseudotimeTrends(options) { return this.#mutateChart("setPseudotimeTrends", objectArg(options, "options")); }
  setPhylogeny(options) { return this.#mutateChart("setPhylogeny", objectArg(options, "options")); }
  setPathwayNetwork(options) { return this.#mutateChart("setPathwayNetwork", objectArg(options, "options")); }

  // Columns of other shapes: a box plot record (`fields`: an object of
  // typed arrays keyed by field name), a ragged column (`values` and
  // `offsets`, Float64Arrays) and a triangle index column (`indices`, a
  // Uint32Array).
  registerRecord(id, fields) { return this.#mutateChart("registerRecord", id, fields); }
  registerRagged(id, values, offsets) {
    return this.#mutateChart("registerRagged", id, values, offsets);
  }
  registerTriangles(id, indices) {
    return this.#mutateChart("registerTriangles", id, indices);
  }
  removeTriangles(id) { return this.#mutateChart("removeTriangles", id); }
  // A tree column (#646): `parents`, a Uint32Array of each node's parent
  // row in pre-order, 0xFFFFFFFF for a root.
  registerTree(id, parents) { return this.#mutateChart("registerTree", id, parents); }
  removeTree(id) { return this.#mutateChart("removeTree", id); }
}

if (!customElements.get("figgy-chart")) {
  customElements.define("figgy-chart", FiggyChartElement);
}

export {
  RawFiggyPage,
  colorCycleCss,
  drawStyleModes,
  drawStyleParamSpecs,
};

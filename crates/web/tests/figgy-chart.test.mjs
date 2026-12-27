import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import path from "node:path";
import test from "node:test";
import vm from "node:vm";
import { fileURLToPath, pathToFileURL } from "node:url";

const TEST_DIR = path.dirname(fileURLToPath(import.meta.url));
const FACADE_PATH = path.resolve(TEST_DIR, "..", "figgy-chart.js");
const RAW_STARTUP_STAGES = [
  ["window", "instance"],
  ["window", "surface"],
  ["window", "adapter"],
  ["window", "device"],
  ["window", "configure"],
  ["window", "figgy frame msaa target"],
  ["renderer", "capabilities"],
  ["renderer", "figgy column pool"],
  ["renderer", "shader modules"],
  ["renderer", "figgy fullscreen textured pipeline"],
  ["renderer", "identity"],
  ["web.create", "chart resources"],
  ["web.create", "first frame"],
];

// A value from the facade's realm as a plain value of this one.
function plain(value) {
  return JSON.parse(JSON.stringify(value));
}

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((yes, no) => {
    resolve = yes;
    reject = no;
  });
  return { promise, resolve, reject };
}

async function flushTasks() {
  await Promise.resolve();
  await new Promise((resolve) => setImmediate(resolve));
  await Promise.resolve();
}

async function waitForIdle(element) {
  for (let attempt = 0; attempt < 8; attempt += 1) {
    await flushTasks();
    if (!element.busy) return;
  }
  throw new Error("facade did not become idle");
}

class FakeEventTarget {
  constructor() {
    this.listeners = new Map();
  }

  addEventListener(type, listener) {
    const listeners = this.listeners.get(type) ?? [];
    listeners.push(listener);
    this.listeners.set(type, listeners);
  }

  dispatchEvent(event) {
    event.target ??= this;
    for (const listener of this.listeners.get(event.type) ?? []) {
      listener.call(this, event);
    }
    return true;
  }

  emit(type, fields = {}) {
    this.dispatchEvent({ type, ...fields });
  }
}

class FakeCanvas extends FakeEventTarget {
  constructor() {
    super();
    this.width = 300;
    this.height = 150;
    this.rect = { left: 0, top: 0, width: 640, height: 480 };
    this.capturedPointers = [];
  }

  getBoundingClientRect() {
    return { ...this.rect };
  }

  setPointerCapture(pointerId) {
    this.capturedPointers.push(pointerId);
  }
}

class FakeHTMLElement extends FakeEventTarget {
  constructor() {
    super();
    this.isConnected = false;
    this.clientWidth = 640;
    this.clientHeight = 480;
    this.rect = { left: 0, top: 0, width: 640, height: 480 };
    this.shadow = null;
    this.attributes = new Map();
  }

  getAttribute(name) {
    return this.attributes.has(name) ? this.attributes.get(name) : null;
  }

  setAttribute(name, value) {
    this.attributes.set(name, String(value));
  }

  attachShadow() {
    this.shadow = {
      children: [],
      append: (...children) => this.shadow.children.push(...children),
    };
    return this.shadow;
  }

  getBoundingClientRect() {
    return { ...this.rect };
  }

  setRect(width, height) {
    this.rect = { ...this.rect, width, height };
    this.clientWidth = width;
    this.clientHeight = height;
  }
}

class FakeCustomEvent {
  constructor(type, options = {}) {
    this.type = type;
    this.detail = options.detail;
    this.bubbles = options.bubbles ?? false;
    this.composed = options.composed ?? false;
    this.target = null;
  }
}

async function loadFacade({ initImpl, createImpl } = {}) {
  const state = {
    initCalls: 0,
    createCalls: [],
    createOptions: [],
    observers: [],
    rafs: new Map(),
    nextRaf: 1,
    timers: new Map(),
    nextTimer: 1,
    now: 0,
    messages: [],
    errors: [],
  };

  class FakeResizeObserver {
    constructor(callback) {
      this.callback = callback;
      this.target = null;
      this.disconnectCalls = 0;
      state.observers.push(this);
    }

    observe(target) {
      this.target = target;
    }

    disconnect() {
      this.target = null;
      this.disconnectCalls += 1;
    }
  }

  const registry = new Map();
  const document = {
    hidden: false,
    createElement(tag) {
      if (tag === "canvas") {
        return new FakeCanvas();
      }
      return { textContent: "" };
    },
  };
  const customElements = {
    define(name, constructor) {
      registry.set(name, constructor);
    },
    get(name) {
      return registry.get(name);
    },
  };
  const requestAnimationFrame = (callback) => {
    const id = state.nextRaf++;
    state.rafs.set(id, callback);
    return id;
  };
  const cancelAnimationFrame = (id) => {
    state.rafs.delete(id);
  };
  const quietConsole = {
    error: (...args) => state.errors.push(args),
    log() {},
    warn() {},
  };

  const context = vm.createContext({
    HTMLElement: FakeHTMLElement,
    document,
    customElements,
    CustomEvent: FakeCustomEvent,
    ResizeObserver: FakeResizeObserver,
    requestAnimationFrame,
    cancelAnimationFrame,
    performance: { now: () => state.now },
    setTimeout: (callback) => {
      const id = state.nextTimer++;
      state.timers.set(id, callback);
      return id;
    },
    clearTimeout: (id) => state.timers.delete(id),
    MessageChannel: class {
      constructor() {
        this.port1 = { onmessage: null, closed: false, close() { this.closed = true; } };
        this.port2 = {
          postMessage: () => state.messages.push(() => { if (!this.port1.closed) this.port1.onmessage?.(); }),
          close() {},
        };
      }
    },
    window: { devicePixelRatio: 1 },
    DOMException,
    // A map archive's `{ url }` source fetches through this.
    fetch: (...args) => state.fetch(...args),
    console: quietConsole,
    Uint8Array,
    Float32Array,
    Float64Array,
  });

  class RawFiggyChart {
    static create(canvas) {
      state.createCalls.push(canvas);
      return createImpl(canvas, state.createCalls.length - 1);
    }
    static async createWithProgress(canvas, onEvent) {
      for (const [scope, stage] of RAW_STARTUP_STAGES) {
        onEvent({ scope, stage, phase: "started" });
        if (stage !== "first frame") {
          onEvent({ scope, stage, phase: "finished" });
        }
      }
      const kernel = await RawFiggyChart.create(canvas);
      onEvent({ scope: "web.create", stage: "first frame", phase: "finished" });
      return kernel;
    }
    // As the kernel: the options are checked before anything is created.
    static async createWithOptions(canvas, options = {}) {
      state.createOptions.push({ ...options });
      for (const key of Object.keys(options)) {
        if (key !== "shaders" && key !== "onProgress") {
          throw new Error(`unknown create option "${key}": the options are shaders and onProgress`);
        }
      }
      const shaders = options.shaders ?? "basic";
      if (shaders !== "basic" && shaders !== "full") {
        throw new Error(`shaders must be "basic" or "full", got "${shaders}"`);
      }
      const kernel = options.onProgress
        ? await RawFiggyChart.createWithProgress(canvas, options.onProgress)
        : await RawFiggyChart.create(canvas);
      if (kernel && typeof kernel === "object") {
        kernel.shaderSetValue = shaders;
      }
      return kernel;
    }
  }

  // The page (#722) as the facade sees it: each chart's calls go to the
  // fake kernel `createImpl` made for it, the page's own calls to the last
  // chart's kernel, and the long calls the facade runs in steps wrap the
  // kernel's awaited call.
  function awaitedStep(run) {
    let state = "wait";
    let value;
    return {
      next: () => state,
      async wait() {
        value = await run();
        state = typeof value === "string" || !(value instanceof Uint8Array) && value?.png === undefined
          ? (typeof value === "string" ? "document" : "png")
          : "png";
      },
      takePng: () => value,
      takeDocument: () => value,
      free() {},
    };
  }
  class RawFiggyPage {
    static async create(options = {}) {
      return new FakePage(options);
    }
  }
  class FakePage {
    constructor(options) {
      this.options = options;
      this.kernels = new Map();
      this.last = null;
      this.framed = null;
      return new Proxy(this, {
        get(target, name) {
          if (name in target) return target[name];
          if (typeof name !== "string" || name === "then") return undefined;
          if (typeof target.last?.[name] !== "function") return undefined;
          return (...args) => {
            const routed = typeof args[0] === "string" && target.kernels.has(args[0]);
            const kernel = routed ? target.kernels.get(args.shift()) : target.last;
            if (typeof kernel?.[name] !== "function") throw new Error(`fake page: no ${name}`);
            return kernel[name](...args);
          };
        },
      });
    }
    async addChart(id, canvas) {
      const kernel = await RawFiggyChart.createWithOptions(canvas, this.options);
      this.kernels.set(id, kernel);
      this.last = kernel;
    }
    removeChart(id) {
      const kernel = this.kernels.get(id);
      this.kernels.delete(id);
      kernel?.free();
      return kernel !== undefined;
    }
    shaderSet() {
      return this.last?.shaderSet?.() ?? this.last?.shaderSetValue ?? this.options.shaders ?? "basic";
    }
    _beginExport(id, format, scale) {
      const kernel = this.kernels.get(id);
      const call = { png: "exportPng", svg: "exportSvg", pdf: "exportPdf" }[format];
      return awaitedStep(() => kernel[call](scale));
    }
    _beginExportVector(id, format, scale, marks, text) {
      const kernel = this.kernels.get(id);
      const call = { svg: "exportSvg", pdf: "exportPdf" }[format];
      const options = text === "outlines"
        ? { vectorData: marks ? "marks" : "image" }
        : { vectorData: marks ? "marks" : "image", text };
      return awaitedStep(() => kernel[call](scale, options));
    }
    _beginExportMonotonic(id, format, scale, sources) {
      const kernel = this.kernels.get(id);
      const call = { png: "exportPngMonotonic", svg: "exportSvgMonotonic", pdf: "exportPdfMonotonic" }[format];
      return awaitedStep(() => kernel[call](scale, sources));
    }
    _cancelExport() {}
    _continueExport() {}
    _beginReleaseUnusedGpuMemory() {
      const kernel = this.last;
      let status;
      let done = false;
      return {
        async wait() { status = await kernel.releaseUnusedGpuMemory(); },
        done: () => done,
        take() { done = true; return status; },
        free() {},
      };
    }
    _continueReleaseUnusedGpuMemory(step) {
      return step.take();
    }
    // The page's step calls (#722), each run by the chart kernel's mock
    // of the call the steps replace.
    mockStep(id, run) {
      const kernel = this.kernels.get(id);
      let value;
      let done = false;
      return {
        async wait() { value = await run(kernel); done = true; },
        isDone: () => done,
        needsStream: () => false,
        result: () => value,
        details: () => value,
        free() {},
      };
    }
    _beginPick(id, x, y, max, data) {
      return this.mockStep(id, (k) => (data ? k.pickData(x, y, max) : k.pickPoint(x, y, max)));
    }
    _continuePick() {}
    _beginSelectionDetails(id) {
      return this.mockStep(id, (k) => k.selectionDetails());
    }
    _continueSelectionDetails() {}
    _beginAutoFitAll(id, padding) {
      return this.mockStep(id, (k) => k.autoFitAll(padding));
    }
    _continueAutoFitAll() {}
    _beginPrewarm(id, group, onEvent) {
      if (group === "radial") {
        (this.radialCalls ??= []).push(["prewarm", id]);
        return this.mockStep(id, () => undefined);
      }
      return this.mockStep(id, (k) => {
        if (group === "extent") return k.ensureExtentEngine();
        if (group === "picking") return k.prewarmGpuPicking();
        return onEvent === undefined ? k.prewarmAll() : k.prewarmAllWithProgress(onEvent);
      });
    }
    _continuePrewarm() {}
    // Radial charts (#722): recorded calls only.
    addRadialChart(...args) {
      (this.radialCalls ??= []).push(["addRadialChart", ...args]);
    }
    radialGetDocument(id) {
      this.radialCalls.push(["radialGetDocument", id]);
      return { slices: [] };
    }
    _radialHit(id, x, y) {
      this.radialCalls.push(["_radialHit", id, x, y]);
      const calls = this.radialCalls;
      return {
        point: [x, y],
        async wait() { calls.push(["wait", x, y]); },
        free() { calls.push(["free"]); },
      };
    }
    radialPick(id, hit, toggle) {
      this.radialCalls.push(["radialPick", id, hit.point, toggle]);
      return { ring: 0, index: 1 };
    }
    radialHover(id, hit, dt) {
      this.radialCalls.push(["radialHover", id, hit?.point, dt]);
      return true;
    }
    // Map charts (#699): recorded calls, a tile behind a leaf directory
    // pending until both ranges are supplied.
    _addMapArchive(id, head, keepTiles) {
      (this.mapCalls ??= []).push(["_addMapArchive", id, head.length, keepTiles]);
      return [100, 20];
    }
    _mapSupplyMetadata(id, bytes) {
      this.mapCalls.push(["_mapSupplyMetadata", id, bytes.length]);
    }
    removeMapArchive(id) {
      this.mapCalls.push(["removeMapArchive", id]);
      return true;
    }
    _addMapChart(id, canvas, archive, document, width, height) {
      this.mapCalls.push(["_addMapChart", id, archive, document, width, height]);
      this.mapArchives = { ...this.mapArchives, [id]: archive };
      this.mapStage = 0;
    }
    _mapArchiveOf(id) {
      return this.mapArchives[id];
    }
    _mapFrame(id) {
      this.mapCalls.push(["_mapFrame", id]);
      return this.mapStage >= 2 ? 0 : 2;
    }
    _mapPlan(id) {
      this.mapCalls.push(["_mapPlan", id]);
      return this.mapStage >= 2 ? 0 : 2;
    }
    _mapRequests(id) {
      this.mapCalls.push(["_mapRequests", id]);
      // Two tiles behind one leaf directory, then their payloads.
      if (this.mapStage === 0) return new Float64Array([1, 0, 0, 0, 500, 40, 1, 1, 0, 0, 500, 40]);
      if (this.mapStage === 1) return new Float64Array([1, 0, 0, 1, 600, 8, 1, 1, 0, 1, 608, 8]);
      return new Float64Array([]);
    }
    _mapSupply(id, z, x, y, kind, offset, bytes) {
      this.mapCalls.push(["_mapSupply", id, z, x, y, kind, offset, bytes.length]);
      this.mapSupplied = (this.mapSupplied ?? 0) + 1;
      if (this.mapStage === 0 && this.mapSupplied === 1) this.mapStage = 1;
      if (this.mapStage === 1 && this.mapSupplied === 3) this.mapStage = 2;
    }
    mapCamera(id) {
      this.mapCalls.push(["mapCamera", id]);
      return { lon: 1, lat: 2, zoom: 3 };
    }
    _drawStep(id) {
      this.framed = this.kernels.get(id);
      return true;
    }
    _submittedWork() {
      return this.framed.firstFrameReady();
    }
    readiness() {
      const kernel = this.framed ?? this.last;
      if (kernel.readiness) return kernel.readiness();
      return { seriesReady: () => kernel.seriesReady?.() ?? Promise.resolve() };
    }
  }

  const init = () => {
    state.initCalls += 1;
    return initImpl?.() ?? Promise.resolve();
  };
  const bindings = new vm.SyntheticModule(
    [
      "default",
      "FiggyPage",
      "colorCycleCss",
      "drawStyleModes",
      "drawStyleParamSpecs",
    ],
    function setBindings() {
      this.setExport("default", init);
      this.setExport("FiggyPage", RawFiggyPage);
      this.setExport("colorCycleCss", () => []);
      this.setExport("drawStyleModes", () => []);
      this.setExport("drawStyleParamSpecs", () => []);
    },
    { context, identifier: "figgy-test-bindings" },
  );

  const source = await readFile(FACADE_PATH, "utf8");
  const facade = new vm.SourceTextModule(source, {
    context,
    identifier: pathToFileURL(FACADE_PATH).href,
  });
  await facade.link((specifier) => {
    assert.equal(specifier, "./pkg/figgy.js");
    return bindings;
  });
  await facade.evaluate();

  return {
    Element: facade.namespace.FiggyChartElement,
    Page: facade.namespace.FiggyPage,
    state,
    document,
    browserWindow: context.window,
  };
}

// The fake kernel behind an element's chart on the page (#722).
function kernelOf(element) {
  const chart = element.kernel;
  return chart ? chart.page.kernels.get(chart.id) : chart;
}

function connect(element) {
  element.isConnected = true;
  element.connectedCallback();
}

function disconnect(element) {
  element.isConnected = false;
  element.disconnectedCallback();
}

function makeKernel(name, options = {}) {
  const calls = [];
  const kernel = {
    name,
    calls,
    freeCalls: 0,
    exportImpl: options.exportImpl ?? (() => Promise.resolve(new Uint8Array([1]))),
    prewarmImpl: options.prewarmImpl ?? (() => Promise.resolve()),
    prewarmAllWithProgressImpl:
      options.prewarmAllWithProgressImpl ?? (() => Promise.resolve()),
    prewarmAllImpl: options.prewarmAllImpl ?? (() => Promise.resolve()),
    hitValue: undefined,
    pickImpl: () => Promise.resolve(undefined),
    pickDataImpl: () => Promise.resolve(undefined),
    free() {
      this.freeCalls += 1;
      calls.push(["free"]);
    },
    frame() {
      calls.push(["frame"]);
    },
    resize(width, height) {
      calls.push(["resize", width, height]);
      if (options.resizeError) {
        throw options.resizeError;
      }
    },
    monotonicGroups() {
      return options.monotonicGroups ?? [];
    },
    onPress(x, y) {
      calls.push(["press", x, y]);
      return true;
    },
    onMove(dx, dy) {
      calls.push(["move", dx, dy]);
    },
    onRelease() {
      calls.push(["release"]);
      options.onRelease?.();
      if (options.releaseError) {
        throw options.releaseError;
      }
    },
    hasSelection() {
      calls.push(["has_selection"]);
      return true;
    },
    exportPng(scale) {
      calls.push(["export", scale]);
      return this.exportImpl(scale);
    },
    exportSvg(scale, options) {
      calls.push(options === undefined
        ? ["export_svg", scale]
        : options.text === undefined
          ? ["export_svg", scale, options.vectorData]
          : ["export_svg", scale, options.vectorData, options.text]);
      return Promise.resolve("<svg/>");
    },
    exportPdf(scale, options) {
      calls.push(options === undefined ? ["export_pdf", scale] : ["export_pdf", scale, options.vectorData]);
      return Promise.resolve(new Uint8Array([37, 80, 68, 70]));
    },
    firstFrameReady() {
      calls.push(["first_frame_ready"]);
      return options.firstFrameImpl?.() ?? Promise.resolve();
    },
    hitTest() {
      return this.hitValue;
    },
    pickPoint(x, y, maxDistancePx) {
      calls.push(["pick", x, y, maxDistancePx]);
      return this.pickImpl(x, y, maxDistancePx);
    },
    pickData(x, y, maxDistancePx) {
      calls.push(["pick_data", x, y, maxDistancePx]);
      return this.pickDataImpl(x, y, maxDistancePx);
    },
    autoFitAll(padding) {
      calls.push(["auto_fit_all", padding]);
      return options.autoFitImpl?.(padding) ?? Promise.resolve();
    },
    ensureExtentEngine() {
      calls.push(["ensure_extent_engine"]);
      return options.ensureExtentImpl?.() ?? Promise.resolve();
    },
    prewarmGpuPicking() {
      calls.push(["prewarm_gpu_picking"]);
      return this.prewarmImpl();
    },
    prewarmAllWithProgress(onEvent) {
      calls.push(["prewarm_all_with_progress", onEvent]);
      return this.prewarmAllWithProgressImpl(onEvent);
    },
    prewarmAll() {
      calls.push(["prewarm_all"]);
      return this.prewarmAllImpl();
    },
    _requestStreamAutoFit() { return false; },
    streamStatus() {
      return JSON.stringify({ status: "complete", revision: "1", job_id: "1",
        submitted_primitives: 0, total_primitives: 0, auto_fit_pending: false });
    },
    _setStreamChunkBudget(size) { calls.push(["set_stream_chunk_budget", size]); },
    _streamingGpuReady() { return new Promise(() => {}); },
    _streamSelectionRequestRanges() { return { status: "complete", free() {} }; },
    _suspendStreamSelection() { calls.push(["suspend_stream_selection"]); },
    _cancelStreamingAndWait() {
      calls.push(["cancel_streaming_and_wait"]);
      this.interruptRender?.();
      return options.cancelImpl?.() ?? Promise.resolve();
    },
    configureAutoResidency(memoryBudgetBytes, workingSetLimitBytes) {
      calls.push(["configure_auto_residency", memoryBudgetBytes, workingSetLimitBytes]);
    },
    tryAutoResidentChart(ids, revisions, sources) {
      calls.push(["try_auto_resident_chart", ids, revisions, sources]);
      return { status: "streamed", reason: "policy_unset" };
    },
    demoteAutoResidentColumns(ids, revisions, sources) {
      calls.push(["demote_auto_resident_columns", ids, revisions, sources]);
    },
  };
  return kernel;
}

async function completedReplayFixture({ readRange = null, typed = false, extraColumn = null } = {}) {
  const kernel = makeKernel("auxiliary-replay");
  kernel.registerStreamingColumns = () => {};
  kernel.registerStreamingColumnSources = () => {};
  kernel._requestAutoStreamingChart = () => ({ status: "complete" });
  const environment = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new environment.Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const values = new Float32Array([0, 1, 2, 3, 4, 5, 6, 7]);
  const columns = typed
    ? [{ id: "x", revision: 2, values }]
    : [{ id: "x", revision: 2, length: 8, encoding: "f32" }];
  if (extraColumn) columns.push(extraColumn);
  await element.renderChart({ columns, readRange, maxPrimitivesPerChunk: 4 }).done;
  let pending = true;
  const handle = { free: () => kernel.calls.push(["handle-free"]) };
  kernel._beginStreamExport = (...args) => {
    kernel.calls.push(["begin-export", ...args]);
    pending = true;
    return handle;
  };
  kernel._streamOperationRequestRanges = (actual) => {
    assert.equal(actual, handle);
    return pending ? {
      status: "ready", sourceIds: ["x"], sourceRevisions: [2], sourceLengths: [8],
      offsets: [3], lengths: [2], encodings: ["f32"],
      free: () => kernel.calls.push(["request-free"]),
    } : { status: "complete", free: () => kernel.calls.push(["request-free"]) };
  };
  kernel._streamOperationSubmitRanges = (actual, ids, revisions, lengths, offsets, chunks) => {
    assert.equal(actual, handle);
    kernel.calls.push(["submit-aux", ids, revisions, lengths, offsets, chunks]);
    pending = false;
    return { free: () => kernel.calls.push(["progress-free"]) };
  };
  kernel._finishStreamExport = () => Promise.resolve(new Uint8Array([137, 80, 78, 71]));
  kernel._setStreamOperationChunkBudget = (_handle, count) => {
    kernel.calls.push(["aux-budget", count]);
  };
  kernel._cancelStreamOperationAndWait = () => {
    kernel.calls.push(["cancel-aux"]);
    return Promise.resolve();
  };
  return { ...environment, kernel, element, values };
}

async function rangeStreamFixture() {
  const kernel = makeKernel("provider-view-cache");
  let revision = 1;
  let offset = 0;
  kernel.registerStreamingColumnSources = (_ids, revisions) => { revision = revisions[0]; };
  kernel.replaceStreamingColumnSources = (_ids, revisions) => { revision = revisions[0]; offset = 0; };
  kernel._requestAutoStreamingChart = () => ({
    status: "started", sourceIds: ["x"], sourceRevisions: [revision],
  });
  kernel._autoStreamChartRequestRanges = () => ({
    status: offset === 4 ? "complete" : "ready",
    sourceIds: ["x"], sourceRevisions: [revision], sourceLengths: [4],
    offsets: [offset], lengths: [2], encodings: ["f32"],
    submittedPrimitives: offset, totalPrimitives: 4,
  });
  kernel._autoStreamChartSubmitRanges = (ids, revisions, lengths, offsets, chunks) => {
    assert.equal(offsets[0], offset);
    assert.equal(chunks[0].length, 2);
    kernel.calls.push(["stream-submit", revisions[0], chunks[0]]);
    offset += 2;
    return { status: "submitted", submittedPrimitives: offset, totalPrimitives: 4 };
  };
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const runFrame = async () => {
    const [id, callback] = [...state.rafs.entries()].at(-1);
    state.rafs.delete(id);
    callback(0);
    await flushTasks();
  };
  const request = (readRange, sourceRevision = 1) => element.renderChart({
    columns: [{ id: "x", revision: sourceRevision, length: 4, encoding: "f32" }],
    maxPrimitivesPerChunk: 2, readRange,
  });
  const finishFrames = async () => { for (let index = 0; index < 6; index += 1) await runFrame(); };
  return { kernel, element, request, runFrame, finishFrames };
}

test("range-provider uses bounded exact stream without full-column promotion", async () => {
  const fixture = await rangeStreamFixture();
  const reads = [];
  const job = fixture.request((request) => {
    reads.push(request);
    return new Float32Array(request.length).fill(request.offset);
  });
  await fixture.finishFrames();
  assert.equal((await job.done).status, "complete");
  assert.deepEqual(reads.map(({ offset, length }) => [offset, length]), [[0, 2], [2, 2]]);
  assert.equal(fixture.kernel.calls.filter(([name]) => name === "stream-submit").length, 2);
  assert.equal(fixture.kernel.calls.filter(([name]) => name === "try_auto_resident_chart").length, 0);
});

test("range-provider cancellation discards late data without another source read", async () => {
  const fixture = await rangeStreamFixture();
  const late = deferred();
  const job = fixture.request(() => late.promise);
  await fixture.runFrame();
  await job.cancel();
  late.resolve(new Float32Array(2));
  await fixture.finishFrames();
  assert.equal((await job.done).status, "cancelled");
  assert.equal(fixture.kernel.calls.filter(([name]) => name === "stream-submit").length, 0);
  assert.equal(fixture.kernel.calls.filter(([name]) => name === "cancel_streaming_and_wait").length, 1);
});
test("completed stream export reuses source views and picking delegates without replay", async () => {
  const { kernel, element, values } = await completedReplayFixture({ typed: true });
  assert.deepEqual(Array.from(await element.exportPng(2)), [137, 80, 78, 71]);
  const callsBeforePick = kernel.calls.length;
  assert.equal(await element.pickPoint(10, 20, 4), null);
  assert.equal(await element.pickData(10, 20, 4), null);
  assert.deepEqual(kernel.calls.slice(callsBeforePick).map(([name]) => name),
    ["pick", "pick_data"], "stream picking may use the packed GPU cache but must not replay sources");
  const submissions = kernel.calls.filter(([name]) => name === "submit-aux");
  assert.equal(submissions.length, 1);
  for (const [, ids, revisions, lengths, offsets, chunks] of submissions) {
    assert.deepEqual([...ids], ["x"]);
    assert.deepEqual([...revisions], [2]);
    assert.deepEqual([...lengths], [8]);
    assert.deepEqual([...offsets], [3]);
    assert.deepEqual([...chunks[0]], [3, 4]);
    assert.equal(chunks[0].buffer, values.buffer, "the facade must borrow a view, not clone data");
  }
  assert.equal(kernel.calls.filter(([name]) => name === "cancel-aux").length, 0);
  assert.equal(kernel.calls.filter(([name]) => name === "handle-free").length, 1);
  assert.equal(kernel.calls.filter(([name]) => name === "request-free").length, 2);
  assert.equal(kernel.calls.filter(([name]) => name === "progress-free").length, 1);
  assert.equal(element.busy, false);
});

test("SVG and PDF export run as the export operation on a resident chart", async () => {
  const kernel = makeKernel("vector");
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const svg = element.exportSvg(2);
  assert.equal(element.busy, true, "the export holds the operation gate");
  await assert.rejects(element.exportPdf(), /busy/);
  assert.equal(await svg, "<svg/>");
  assert.equal(element.busy, false);
  assert.deepEqual(Array.from(await element.exportPdf()), [37, 80, 68, 70]);
  assert.deepEqual(
    kernel.calls.filter(([name]) => name.startsWith("export")),
    [["export_svg", 2], ["export_pdf", 1]],
  );
});

test("an SVG or PDF export with vector data marks runs the marks export and rejects an unknown kind", async () => {
  const kernel = makeKernel("vector-marks");
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  assert.equal(await element.exportSvg(2, { vectorData: "marks" }), "<svg/>");
  assert.equal(await element.exportSvg(1, { vectorData: "image" }), "<svg/>");
  await assert.rejects(element.exportSvg(1, { vectorData: "paths" }), /unknown vectorData 'paths'/);
  assert.deepEqual(
    kernel.calls.filter(([name]) => name === "export_svg"),
    [["export_svg", 2, "marks"], ["export_svg", 1]],
  );
  assert.deepEqual(Array.from(await element.exportPdf(2, { vectorData: "marks" })), [37, 80, 68, 70]);
  await assert.rejects(element.exportPdf(1, { vectorData: "paths" }), /unknown vectorData 'paths'/);
  assert.deepEqual(
    kernel.calls.filter(([name]) => name === "export_pdf"),
    [["export_pdf", 2, "marks"]],
  );
  assert.equal(element.busy, false);
});

test("an SVG export with text as text passes the text mode and rejects an unknown one", async () => {
  const kernel = makeKernel("vector-text");
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  assert.equal(await element.exportSvg(1, { text: "text" }), "<svg/>");
  assert.equal(await element.exportSvg(1, { text: "text", embedFonts: false, vectorData: "marks" }), "<svg/>");
  assert.equal(await element.exportSvg(1, { text: "outlines" }), "<svg/>");
  await assert.rejects(element.exportSvg(1, { text: "glyphs" }), /unknown text 'glyphs'/);
  assert.deepEqual(
    kernel.calls.filter(([name]) => name === "export_svg"),
    [["export_svg", 1, "image", "embedded"], ["export_svg", 1, "marks", "text"], ["export_svg", 1]],
  );
  assert.equal(element.busy, false);
});

test("SVG and PDF export reject a chart shown from a stream without calling the kernel", async () => {
  const { kernel, element } = await completedReplayFixture({ typed: true });
  await assert.rejects(element.exportSvg(2), /SVG export does not support streamed sources/);
  await assert.rejects(element.exportPdf(2), /PDF export does not support streamed sources/);
  assert.equal(kernel.calls.filter(([name]) => name === "export_svg" || name === "export_pdf").length, 0);
  assert.equal(element.busy, false);
});

function runFacadeFrame(state) {
  const [id, callback] = [...state.rafs.entries()].at(-1);
  state.rafs.delete(id);
  callback(state.now);
}

function selectionRequest(index, freed) {
  return {
    status: "ready", index, sourceIds: ["x"], sourceRevisions: [2], sourceLengths: [8],
    offsets: [index], lengths: [1], encodings: ["f32"],
    sameSelectionRequest(other) { return other.index === index; },
    free() { freed.push(index); },
  };
}

test("selection-only mutations do not replay a completed stream", async () => {
  const { kernel, element, state } = await completedReplayFixture({ typed: true });
  let replayRequests = 0;
  kernel._requestAutoStreamingChart = () => {
    replayRequests += 1;
    return { status: "complete" };
  };
  kernel.setPickedData = () => {};
  for (let index = 0; index < 10; index += 1) {
    element.setPickedData(index);
    runFacadeFrame(state);
  }
  element.setPickedData(null);
  runFacadeFrame(state);
  await flushTasks();
  assert.equal(replayRequests, 0);
  element.free();
});

test("selection replacement keeps old overlay until the newest bounded range resolves", async () => {
  const reads = [], freed = [], first = deferred(), newest = deferred();
  const { kernel, element, state } = await completedReplayFixture({ readRange(range) {
    reads.push(range);
    return range.offset === 3 ? first.promise : newest.promise;
  } });
  let desired = 3, committed = 1;
  kernel.setPickedData = (picked) => { desired = JSON.parse(JSON.stringify(picked)); };
  kernel._streamSelectionRequestRanges = () => desired === committed
    ? { status: "complete", free() {} } : selectionRequest(desired, freed);
  kernel._streamSelectionSubmitRanges = (request, ids, revisions, lengths, offsets, chunks) => {
    assert.equal(request.index, desired);
    assert.deepEqual([...chunks[0]], [desired]);
    committed = desired;
  };
  runFacadeFrame(state);
  await flushTasks();
  runFacadeFrame(state);
  assert.equal(reads.length, 1, "unchanged pending selection must not re-read");
  assert.equal(committed, 1);
  element.setPickedData(5);
  runFacadeFrame(state);
  await flushTasks();
  assert.deepEqual(reads.map((r) => r.offset), [3, 5]);
  assert.equal(committed, 1, "old overlay stays visible while new source is delayed");
  first.resolve(new Float32Array([3]));
  await flushTasks();
  runFacadeFrame(state);
  assert.equal(committed, 1, "late superseded reply cannot replace the overlay");
  newest.resolve(new Float32Array([5]));
  await flushTasks();
  runFacadeFrame(state);
  assert.equal(committed, 5);
  assert.ok(freed.includes(3) && freed.includes(5));
  assert.equal(element.busy, false);
  element.free();
});

test("a superseded selection rejection cannot swallow a newer selection mutation", async () => {
  const old = deferred(), reads = [], freed = [];
  const { kernel, element, state } = await completedReplayFixture({ readRange(range) {
    reads.push(range.offset);
    return range.offset === 3 ? old.promise : new Float32Array([5]);
  } });
  let desired = 3, committed = 1;
  kernel.setPickedData = (picked) => { desired = JSON.parse(JSON.stringify(picked)); };
  kernel._streamSelectionRequestRanges = () => desired === committed
    ? { status: "complete", free() {} } : selectionRequest(desired, freed);
  kernel._streamSelectionSubmitRanges = (request) => { committed = request.index; };
  kernel._discardStreamSelectionRequest = () => assert.fail("superseded ticket must not abandon current selection");
  runFacadeFrame(state);
  old.reject(new Error("old selection failed"));
  await flushTasks();
  element.setPickedData(5);
  runFacadeFrame(state);
  await flushTasks();
  runFacadeFrame(state);
  assert.deepEqual(reads, [3, 5]);
  assert.equal(committed, 5);
  element.free();
});

test("selection borrows typed-array ranges without copying", async () => {
  const { kernel, element, values, state } = await completedReplayFixture({ typed: true });
  const freed = [];
  let complete = false;
  kernel._streamSelectionRequestRanges = () => complete
    ? { status: "complete", free() {} } : selectionRequest(4, freed);
  kernel._streamSelectionSubmitRanges = (_request, _ids, _revisions, _lengths, offsets, chunks) => {
    assert.deepEqual([...offsets], [4]);
    assert.equal(chunks[0].buffer, values.buffer);
    assert.deepEqual([...chunks[0]], [4]);
    complete = true;
  };
  runFacadeFrame(state);
  await flushTasks();
  runFacadeFrame(state);
  assert.equal(complete, true);
  element.free();
  assert.ok(freed.includes(4));
});

test("disconnect releases an unresolved selected-row request and ignores its late reply", async () => {
  const pending = deferred(), freed = [];
  const { kernel, element, state } = await completedReplayFixture({ readRange() { return pending.promise; } });
  kernel._streamSelectionRequestRanges = () => selectionRequest(3, freed);
  kernel._streamSelectionSubmitRanges = () => assert.fail("disconnected selection must not submit");
  runFacadeFrame(state);
  element.free();
  assert.deepEqual(freed, [3]);
  pending.resolve(new Float32Array([3]));
  await flushTasks();
  assert.equal(state.timers.size, 0);
});

test("selection backpressure uses a bounded wake rather than spinning on an already-complete fence", async () => {
  const { kernel, element, state } = await completedReplayFixture({ typed: true });
  let requests = 0, fences = 0;
  kernel._streamSelectionRequestRanges = () => { requests++; return { status: "backpressure", free() {} }; };
  kernel._streamingGpuReady = () => { fences++; return Promise.resolve(); };
  runFacadeFrame(state);
  await flushTasks();
  for (let i = 0; i < 5; i++) runFacadeFrame(state);
  assert.equal(requests, 1);
  assert.equal(fences, 1);
  assert.equal(state.timers.size, 1);
  element.free();
  assert.equal(state.timers.size, 0);
});

test("selection provider failure abandons only its ticket and leaves data execution available", async () => {
  const failure = new Error("selected range unavailable");
  const { kernel, element, state } = await completedReplayFixture({ readRange() { throw failure; } });
  const errors = [];
  element.addEventListener("figgy-error", (event) => errors.push(event));
  const freed = [];
  let abandoned = 0, requests = 0;
  kernel._streamSelectionRequestRanges = () => { requests++; return selectionRequest(3, freed); };
  kernel._discardStreamSelectionRequest = (request) => { assert.equal(request.index, 3); abandoned++; };
  kernel._streamSelectionSubmitRanges = () => assert.fail("failed input must not be submitted");
  runFacadeFrame(state);
  await flushTasks();
  runFacadeFrame(state);
  runFacadeFrame(state);
  assert.equal(abandoned, 1);
  assert.equal(requests, 1, "failed selection must not loop without a new mutation");
  assert.ok(errors.some((event) => event.type === "figgy-error"
    && event.detail.error === failure && event.detail.operation === "stream_selection"));
  assert.equal(kernel.calls.filter(([name]) => name === "cancel_streaming_and_wait").length, 0);
  assert.equal(element.busy, false);
  element.free();
});

test("exclusive operations suspend a selected-row reservation and resume it in a hidden tab", async () => {
  const oldRead = deferred(), warm = deferred(), freed = [];
  let reads = 0;
  const { kernel, element, state } = await completedReplayFixture({ readRange() {
    return ++reads === 1 ? oldRead.promise : new Float32Array([3]);
  } });
  let reserved = false, committed = false;
  kernel._streamSelectionRequestRanges = () => {
    if (committed) return { status: "complete", free() {} };
    reserved = true;
    return selectionRequest(3, freed);
  };
  kernel._suspendStreamSelection = () => { reserved = false; };
  kernel._streamSelectionSubmitRanges = () => { committed = true; reserved = false; };
  kernel.prewarmImpl = () => {
    assert.equal(reserved, false, "exclusive GPU work must not wait behind a held source ticket");
    return warm.promise;
  };
  runFacadeFrame(state);
  const operation = element.prewarmGpuPicking();
  assert.equal(element.busy, true);
  oldRead.resolve(new Float32Array([3]));
  await flushTasks();
  for (let i = 0; i < 8 && state.messages.length; i++) state.messages.shift()();
  assert.equal(committed, false);
  warm.resolve();
  await operation;
  // No rAF callback is invoked after the exclusive operation settles.
  for (let i = 0; i < 12; i++) {
    if (state.messages.length) state.messages.shift()();
    await flushTasks();
  }
  assert.equal(committed, true);
  assert.equal(reads, 2);
  assert.equal(element.busy, false);
  element.free();
});

test("stream auxiliary provider receives only bounded ranges and waits on GPU backpressure", async () => {
  const reads = [];
  const { kernel, element } = await completedReplayFixture({
    readRange(request) { reads.push(request); return new Float32Array([3, 4]); },
  });
  const gpu = deferred();
  let initial = true;
  const request = kernel._streamOperationRequestRanges;
  kernel._streamOperationRequestRanges = (handle) => {
    if (initial) { initial = false; return { status: "backpressure" }; }
    return request(handle);
  };
  kernel._streamingGpuReady = () => gpu.promise;
  const exported = element.exportPng(2);
  await flushTasks();
  assert.equal(reads.length, 0);
  assert.equal(element.busy, true);
  gpu.resolve();
  await exported;
  assert.deepEqual(JSON.parse(JSON.stringify(reads)), [
    { id: "x", revision: 2, offset: 3, length: 2, encoding: "f32" },
  ]);
});

test("free interrupts an unresolved stream export provider and drains before disposing", async () => {
  const read = deferred();
  const drained = deferred();
  const { kernel, element } = await completedReplayFixture({ readRange: () => read.promise });
  kernel._cancelStreamOperationAndWait = () => {
    kernel.calls.push(["cancel-aux"]);
    return drained.promise;
  };
  const exported = element.exportPng();
  const rejected = assert.rejects(exported, (error) => error.name === "AbortError");
  await flushTasks();
  disconnect(element);
  await flushTasks();
  assert.equal(kernel.calls.filter(([name]) => name === "cancel-aux").length, 1);
  assert.equal(kernel.freeCalls, 0);
  drained.resolve();
  await rejected;
  assert.equal(kernel.freeCalls, 1);
  read.resolve(new Float32Array([3, 4]));
  await flushTasks();
  assert.equal(kernel.calls.filter(([name]) => name === "submit-aux").length, 0);
});

test("invalid stream export input is rejected and its reservation is drained", async () => {
  const { kernel, element } = await completedReplayFixture({
    readRange: () => new Float64Array([3, 4]),
  });
  await assert.rejects(element.exportPng(), /Float32Array/);
  assert.equal(kernel.calls.filter(([name]) => name === "submit-aux").length, 0);
  assert.equal(kernel.calls.filter(([name]) => name === "cancel-aux").length, 1);
  assert.equal(element.busy, false);
});

test("stream auxiliary cleanup errors do not replace the original provider failure", async () => {
  const primary = new Error("provider failed");
  const cleanup = new Error("drain failed");
  const { kernel, element } = await completedReplayFixture({
    readRange: () => Promise.reject(primary),
  });
  const cleanupEvents = [];
  element.addEventListener("figgy-error", (event) => cleanupEvents.push(event.detail));
  kernel._cancelStreamOperationAndWait = () => Promise.reject(cleanup);
  await assert.rejects(element.exportPng(), (error) => error === primary);
  assert.equal(cleanupEvents.length, 1);
  assert.equal(cleanupEvents[0].error, cleanup);
  assert.equal(kernel.calls.filter(([name]) => name === "handle-free").length, 1);
  assert.equal(element.busy, false);
});

test("queued resize cleanup preserves a stream auxiliary provider failure", async () => {
  const read = deferred();
  const primary = new Error("provider failed before queued resize");
  const cleanup = new Error("queued resize failed");
  const { kernel, element } = await completedReplayFixture({ readRange: () => read.promise });
  const cleanupEvents = [];
  element.addEventListener("figgy-error", (event) => cleanupEvents.push(event.detail));
  kernel.resize = (width, height) => {
    kernel.calls.push(["resize", width, height]);
    throw cleanup;
  };
  const exported = element.exportPng();
  const rejected = assert.rejects(exported, (error) => error === primary);
  await flushTasks();
  element.setRect(800, 600);
  element.resize();
  assert.equal(kernel.calls.filter(([name]) => name === "resize").length, 0);
  read.reject(primary);
  await rejected;
  assert.equal(cleanupEvents.length, 1);
  assert.equal(cleanupEvents[0].error, cleanup);
  assert.equal(cleanupEvents[0].operation, "operation_cleanup");
  assert.equal(kernel.calls.filter(([name]) => name === "resize").length, 1);
  assert.equal(kernel.calls.filter(([name]) => name === "cancel-aux").length, 1);
  assert.equal(kernel.calls.filter(([name]) => name === "handle-free").length, 1);
  assert.equal(element.busy, false);
});

test("synchronous provider throw still observes earlier pending range rejections", async () => {
  const pending = deferred();
  const primary = new Error("second provider throws synchronously");
  const { kernel, element } = await completedReplayFixture({
    extraColumn: { id: "y", revision: 2, length: 8, encoding: "f32" },
    readRange({ id }) {
      if (id === "x") return pending.promise;
      throw primary;
    },
  });
  kernel._streamOperationRequestRanges = () => ({
    status: "ready", sourceIds: ["x", "y"], sourceRevisions: [2, 2], sourceLengths: [8, 8],
    offsets: [3, 3], lengths: [2, 2], encodings: ["f32", "f32"],
  });
  await assert.rejects(element.exportPng(), (error) => error === primary);
  pending.reject(new Error("first provider rejects later"));
  await flushTasks();
  assert.equal(element.busy, false);
  assert.equal(kernel.calls.filter(([name]) => name === "cancel-aux").length, 1);
});

test("disconnect during wasm init rejects only the old ready generation", async () => {
  const init = deferred();
  const create = deferred();
  const kernel = makeKernel("current");
  const { Element, state } = await loadFacade({
    initImpl: () => init.promise,
    createImpl: () => create.promise,
  });
  const element = new Element();
  let readyEvents = 0;
  element.addEventListener("figgy-ready", () => {
    readyEvents += 1;
  });

  const oldReady = element.ready;
  connect(element);
  await flushTasks();
  assert.equal(state.initCalls, 1);
  assert.equal(state.createCalls.length, 0);

  disconnect(element);
  await assert.rejects(oldReady, (error) => error?.name === "AbortError");
  const nextReady = element.ready;
  element.free();
  assert.equal(element.ready, nextReady, "repeated free must not strand another ready");

  connect(element);
  init.resolve();
  await flushTasks();
  assert.equal(state.initCalls, 1, "wasm init promise is shared");
  assert.equal(state.createCalls.length, 1, "only the current generation may create");

  create.resolve(kernel);
  await nextReady;
  await waitForIdle(element);
  assert.equal(kernelOf(element), kernel);
  assert.equal(readyEvents, 1);
  assert.equal(state.observers.filter((observer) => observer.target === element).length, 1);
  assert.equal(state.rafs.size, 1);

  disconnect(element);
  element.free();
  assert.equal(kernel.freeCalls, 1);
  assert.equal(state.rafs.size, 0);
});

test("resize callback generation changes stop stale create before it starts", async () => {
  const kernel = makeKernel("current");
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  let reconnectedReady;
  let resizeEvents = 0;
  element.addEventListener("figgy-resize", () => {
    resizeEvents += 1;
    if (resizeEvents === 1) {
      disconnect(element);
      reconnectedReady = element.ready;
      connect(element);
    }
  });

  connect(element);
  await flushTasks();
  assert.ok(reconnectedReady);
  await reconnectedReady;
  await waitForIdle(element);
  assert.equal(state.createCalls.length, 1, "stale generation must stop after resize callback");
  assert.equal(kernelOf(element), kernel);
  assert.equal(state.observers.filter((observer) => observer.target === element).length, 1);
  assert.equal(state.rafs.size, 1);
});

test("stale create success is freed and stale rejection cannot fail current ready", async () => {
  {
    const first = deferred();
    const second = deferred();
    const staleKernel = makeKernel("stale");
    const currentKernel = makeKernel("current");
    const creates = [first, second];
    const { Element } = await loadFacade({
      createImpl: () => creates.shift().promise,
    });
    const element = new Element();
    const oldReady = element.ready;
    connect(element);
    await flushTasks();
    disconnect(element);
    await assert.rejects(oldReady, (error) => error?.name === "AbortError");
    const currentReady = element.ready;
    connect(element);
    await flushTasks();

    first.resolve(staleKernel);
    await flushTasks();
    assert.equal(staleKernel.freeCalls, 1);
    assert.equal(element.busy, true, "the current connection owns the operation token");

    second.resolve(currentKernel);
    await currentReady;
    await waitForIdle(element);
    assert.equal(kernelOf(element), currentKernel);
  }

  {
    const first = deferred();
    const second = deferred();
    const currentKernel = makeKernel("current");
    const creates = [first, second];
    const { Element, state } = await loadFacade({
      createImpl: () => creates.shift().promise,
    });
    const element = new Element();
    let errorEvents = 0;
    element.addEventListener("figgy-error", () => {
      errorEvents += 1;
    });
    const oldReady = element.ready;
    connect(element);
    await flushTasks();
    disconnect(element);
    await assert.rejects(oldReady, (error) => error?.name === "AbortError");
    const currentReady = element.ready;
    connect(element);
    await flushTasks();

    second.resolve(currentKernel);
    await currentReady;
    await waitForIdle(element);
    const staleError = new Error("stale create failed");
    first.reject(staleError);
    await flushTasks();
    assert.equal(kernelOf(element), currentKernel);
    assert.equal(errorEvents, 0);
    assert.equal(state.errors.length, 0);
  }

  {
    const first = deferred();
    const second = deferred();
    const staleKernel = makeKernel("late-stale");
    const currentKernel = makeKernel("current-first");
    const creates = [first, second];
    const { Element } = await loadFacade({
      createImpl: () => creates.shift().promise,
    });
    const element = new Element();
    const oldReady = element.ready;
    connect(element);
    await flushTasks();
    disconnect(element);
    await assert.rejects(oldReady, (error) => error?.name === "AbortError");
    const currentReady = element.ready;
    connect(element);
    await flushTasks();

    second.resolve(currentKernel);
    await currentReady;
    await waitForIdle(element);
    first.resolve(staleKernel);
    await flushTasks();
    assert.equal(kernelOf(element), currentKernel);
    assert.equal(staleKernel.freeCalls, 1);
    assert.equal(currentKernel.freeCalls, 0);
  }
});

test("ready-event teardown publishes only the reconnected observer and rAF", async () => {
  const firstKernel = makeKernel("first-ready");
  const currentKernel = makeKernel("second-ready");
  const kernels = [firstKernel, currentKernel];
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernels.shift()),
  });
  const element = new Element();
  let readyEvents = 0;
  let reconnectedReady;
  element.addEventListener("figgy-ready", () => {
    readyEvents += 1;
    if (readyEvents === 1) {
      disconnect(element);
      reconnectedReady = element.ready;
      connect(element);
    }
  });

  const firstReady = element.ready;
  connect(element);
  await firstReady;
  await flushTasks();
  assert.ok(reconnectedReady);
  await reconnectedReady;
  await waitForIdle(element);
  assert.equal(readyEvents, 2);
  assert.equal(firstKernel.freeCalls, 1);
  assert.equal(kernelOf(element), currentKernel);
  assert.equal(state.observers.filter((observer) => observer.target === element).length, 1);
  assert.equal(state.rafs.size, 1, "stale ready callback must not schedule its own rAF");
});

test("facade relays the exact raw startup contract as bubbling composed events", async () => {
  const order = [];
  const kernel = makeKernel("progress-contract", {
    prewarmImpl: () => {
      order.push({ kind: "prewarm" });
      return Promise.resolve();
    },
  });
  const { Element } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  element.addEventListener("figgy-init-progress", (event) => {
    order.push({
      kind: "progress",
      detail: { ...event.detail },
      bubbles: event.bubbles,
      composed: event.composed,
    });
  });
  element.addEventListener("figgy-ready", () => {
    order.push({ kind: "ready" });
  });

  connect(element);
  await element.ready;
  await waitForIdle(element);

  const progress = order.filter(({ kind }) => kind === "progress");
  const expected = RAW_STARTUP_STAGES.flatMap(([scope, stage]) => [
    { scope, stage, phase: "started" },
    { scope, stage, phase: "finished" },
  ]);
  assert.deepEqual(progress.map(({ detail }) => detail), expected);
  assert.ok(progress.every(({ bubbles, composed }) => bubbles && composed));

  const firstFrameFinished = order.findIndex(({ kind, detail }) => (
    kind === "progress"
      && detail.stage === "first frame"
      && detail.phase === "finished"
  ));
  const ready = order.findIndex(({ kind }) => kind === "ready");
  const prewarm = order.findIndex(({ kind }) => kind === "prewarm");
  assert.ok(firstFrameFinished < ready, "first-frame finished must precede ready");
  assert.ok(ready < prewarm, "background prewarm must follow ready publication");
});

test("first-frame completion and ready publish before recoverable background prewarm", async () => {
  const firstPrewarm = deferred();
  const order = [];
  let prewarmAttempts = 0;
  let nestedExport;
  let element;
  const kernel = makeKernel("background-prewarm", {
    prewarmImpl: () => {
      prewarmAttempts += 1;
      order.push(`prewarm-${prewarmAttempts}`);
      return prewarmAttempts === 1 ? firstPrewarm.promise : Promise.resolve();
    },
    onRelease: () => {
      nestedExport = element.exportPng();
      nestedExport.catch(() => {});
    },
  });
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  element = new Element();
  const errors = [];
  element.addEventListener("figgy-init-progress", ({ detail }) => {
    if (detail.stage === "first frame" && detail.phase === "finished") {
      order.push("first-frame-finished");
    }
  });
  element.addEventListener("figgy-ready", () => {
    order.push("ready-event");
    element.canvas.emit("pointerdown", { pointerId: 7, clientX: 10, clientY: 20 });
  });
  element.addEventListener("figgy-error", ({ detail }) => errors.push(detail));

  connect(element);
  await element.ready;
  order.push("ready-promise");
  await flushTasks();

  assert.deepEqual(order, [
    "first-frame-finished",
    "ready-event",
    "prewarm-1",
    "ready-promise",
  ]);
  assert.equal(element.busy, true);
  assert.equal(kernel.calls.filter(([name]) => name === "press").length, 1);

  for (const callback of [...state.rafs.values()]) callback(0);
  assert.equal(kernel.calls.filter(([name]) => name === "frame").length, 0);
  assert.throws(() => element.getConfig(), /busy/);

  element.setRect(700, 500);
  element.resize();
  element.setRect(900, 700);
  element.resize();
  element.canvas.emit("pointerup");
  element.canvas.emit("pointercancel");
  assert.equal(kernel.calls.filter(([name]) => name === "release").length, 0);
  assert.equal(kernel.calls.filter(([name]) => name === "resize").length, 0);

  const prewarmError = new Error("synthetic picker prewarm failure");
  firstPrewarm.reject(prewarmError);
  await flushTasks();
  await assert.rejects(nestedExport, /busy/);

  assert.equal(element.busy, false);
  assert.equal(await element.ready, element, "ready stays fulfilled after picker failure");
  assert.equal(errors.length, 1);
  assert.equal(errors[0].error, prewarmError);
  assert.equal(errors[0].operation, "prewarm_gpu_picking");
  assert.equal(errors[0].recoverable, true);
  assert.deepEqual(kernel.calls.filter(([name]) => name === "resize"), [
    ["resize", 900, 700],
  ]);
  assert.equal(kernel.calls.filter(([name]) => name === "release").length, 1);

  await element.prewarmGpuPicking();
  await element.prewarmGpuPicking();
  assert.equal(prewarmAttempts, 3, "retries delegate to renderer-owned idempotence");

  const frameCount = kernel.calls.filter(([name]) => name === "frame").length;
  for (const callback of [...state.rafs.values()]) callback(1);
  assert.ok(kernel.calls.filter(([name]) => name === "frame").length > frameCount);
});

test("all async facade borrows share the operation gate", async () => {
  const firstFrame = deferred();
  const extent = deferred();
  const pick = deferred();
  const explicitPrewarm = deferred();
  let prewarmCalls = 0;
  const kernel = makeKernel("async-gate", {
    firstFrameImpl: () => firstFrame.promise,
    ensureExtentImpl: () => extent.promise,
    prewarmImpl: () => {
      prewarmCalls += 1;
      return prewarmCalls === 1 ? Promise.resolve() : explicitPrewarm.promise;
    },
  });
  kernel.pickImpl = () => pick.promise;
  kernel.pickDataImpl = () => pick.promise;
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await flushTasks();

  const cases = [
    [() => element.firstFrameReady(), firstFrame],
    [() => element.ensureExtentEngine(), extent],
    [() => element.pickPoint(1, 2, 3), pick],
    [() => element.pickData(1, 2, 3), pick],
    [() => element.prewarmGpuPicking(), explicitPrewarm],
  ];
  for (const [start, operation] of cases) {
    const frameCount = kernel.calls.filter(([name]) => name === "frame").length;
    const pending = start();
    assert.equal(element.busy, true);
    assert.throws(() => element.setTitle("blocked"), /busy/);
    for (const callback of [...state.rafs.values()]) callback(0);
    assert.equal(kernel.calls.filter(([name]) => name === "frame").length, frameCount);
    operation.resolve(undefined);
    await pending;
    assert.equal(element.busy, false);
  }
});

test("stale background prewarm settles and frees only its disconnected generation", async () => {
  const oldPrewarm = deferred();
  const newPrewarm = deferred();
  const oldKernel = makeKernel("old-prewarm", {
    prewarmImpl: () => oldPrewarm.promise,
  });
  const newKernel = makeKernel("new-prewarm", {
    prewarmImpl: () => newPrewarm.promise,
  });
  const kernels = [oldKernel, newKernel];
  const { Element } = await loadFacade({
    createImpl: () => Promise.resolve(kernels.shift()),
  });
  const element = new Element();
  let errorEvents = 0;
  element.addEventListener("figgy-error", () => {
    errorEvents += 1;
  });

  connect(element);
  await element.ready;
  await flushTasks();
  assert.equal(element.busy, true);
  disconnect(element);
  assert.equal(oldKernel.freeCalls, 0);

  const newReady = element.ready;
  connect(element);
  await newReady;
  await flushTasks();
  assert.equal(element.busy, true);
  assert.throws(() => element.kernel, /busy/);

  oldPrewarm.reject(new Error("stale prewarm failed"));
  await flushTasks();
  assert.equal(oldKernel.freeCalls, 1);
  assert.equal(newKernel.freeCalls, 0);
  assert.equal(element.busy, true, "stale settle cannot release the new operation");
  assert.equal(errorEvents, 0, "stale failure is not reported on the new generation");

  newPrewarm.resolve();
  await flushTasks();
  assert.equal(element.busy, false);
  assert.equal(kernelOf(element), newKernel);
  disconnect(element);
  assert.equal(newKernel.freeCalls, 1);
});

test("autoFitAll holds busy so rAF does not call frame", async () => {
  const fit = deferred();
  const kernel = makeKernel("fit", {
    autoFitImpl: () => fit.promise,
  });
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  const pending = element.autoFitAll(0.05);
  assert.equal(element.busy, true);
  for (const callback of [...state.rafs.values()]) {
    callback(0);
  }
  await flushTasks();
  assert.deepEqual(
    kernel.calls.filter(([name]) => name === "frame"),
    [],
    "frame must not run while auto_fit_all is pending",
  );
  await assert.rejects(element.autoFitAll(0.1), /busy/);
  fit.resolve();
  await pending;
  assert.equal(element.busy, false);
  assert.deepEqual(kernel.calls.filter(([name]) => name === "auto_fit_all"), [
    ["auto_fit_all", 0.05],
  ]);
});

test("new synchronous facade APIs forward values and preserve raw failures", async () => {
  const kernel = makeKernel("sync-forwarding");
  const fitResult = { fitted: true };
  const contourError = new Error("raw contour failure");
  kernel.autoFitColorbar = (padding) => {
    kernel.calls.push(["auto_fit_colorbar", padding]);
    return fitResult;
  };
  kernel.setContourNiceLevels = (seriesId, targetCount, useColormapColors) => {
    kernel.calls.push([
      "set_contour_nice_levels",
      seriesId,
      targetCount,
      useColormapColors,
    ]);
    if (seriesId === "broken") throw contourError;
    return 7;
  };
  kernel.seriesDrawInfo = (seriesId) => {
    kernel.calls.push(["series_draw_info", seriesId]);
    return {
      drawn_count: 12,
      cols: 4,
      rows: 3,
      truncated: false,
    };
  };
  kernel.setPickedData = (json) => {
    kernel.calls.push(["set_picked_data", json]);
    return "picked-data-updated";
  };
  kernel.setColorbarAxis = (json) => {
    kernel.calls.push(["set_colorbar_axis", json]);
    return "colorbar-axis-updated";
  };
  kernel.setColorbarTitle = (title) => {
    kernel.calls.push(["set_colorbar_title", title]);
    return "colorbar-title-updated";
  };
  const { Element } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  assert.equal(element.autoFitColorbar(0.125), fitResult);
  assert.equal(element.setContourNiceLevels("contour", 7, true), 7);
  assert.deepEqual(
    JSON.parse(JSON.stringify(element.seriesDrawInfo("contour"))),
    { drawn_count: 12, cols: 4, rows: 3, truncated: false },
  );
  assert.equal(element.setPickedData(null), "picked-data-updated");
  assert.equal(element.setColorbarAxis({ tick: "Both" }), "colorbar-axis-updated");
  assert.equal(element.setColorbarTitle("intensity"), "colorbar-title-updated");
  assert.deepEqual(kernel.calls.filter(([name]) => (
    name === "auto_fit_colorbar"
      || name === "set_contour_nice_levels"
      || name === "series_draw_info"
      || name === "set_picked_data"
      || name === "set_colorbar_axis"
      || name === "set_colorbar_title"
  )), [
    ["auto_fit_colorbar", 0.125],
    ["set_contour_nice_levels", "contour", 7, true],
    ["series_draw_info", "contour"],
    ["set_picked_data", null],
    ["set_colorbar_axis", { tick: "Both" }],
    ["set_colorbar_title", "intensity"],
  ]);
  assert.throws(
    () => element.setContourNiceLevels("broken", 5, false),
    (error) => error === contourError,
  );
  // The kernel's errors reach the host unchanged.
  const drawInfoError = new Error("raw draw info failure");
  kernel.seriesDrawInfo = () => { throw drawInfoError; };
  assert.throws(
    () => element.seriesDrawInfo("contour"),
    (error) => error === drawInfoError,
  );
});

test("the streaming protocol is hidden and interruptRender forwards (#499)", async () => {
  const kernel = makeKernel("auto-stream-forwarding");
  kernel.interruptRender = () => {
    kernel.calls.push(["interrupt_render"]);
    return "stream_cancel_queued";
  };
  const { Element } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  for (const name of [
    "request_auto_streaming_chart", "auto_stream_chart_step", "request_resident_stream_handoff",
    "auto_stream_chart_request_ranges", "auto_stream_chart_submit_ranges", "begin_streaming",
    "stream_step", "cancel_streaming",
  ]) {
    assert.equal(element[name], undefined, `${name} is the element's protocol, not its API`);
  }
  assert.equal(element.interruptRender(), "stream_cancel_queued");
  assert.deepEqual(kernel.calls.slice(-1), [["interrupt_render"]]);
});

test("high-level streaming job owns pumping, progress, and completion", async () => {
  const kernel = makeKernel("owned-stream-executor");
  const x = new Float32Array([0, 1, 2, 3]);
  const y = new Float64Array([4, 5, 6, 7]);
  let requestCount = 0;
  const steps = [
    { status: "submitted", submittedPrimitives: 2, totalPrimitives: 4 },
    { status: "all_submitted", submittedPrimitives: 4, totalPrimitives: 4 },
  ];
  kernel.registerStreamingColumns = (ids, revisions, sources) => {
    kernel.calls.push(["register_streaming_columns", ids, revisions, sources]);
  };
  kernel._requestAutoStreamingChart = (chunkSize) => {
    kernel.calls.push(["request_auto_streaming_chart", chunkSize]);
    requestCount += 1;
    if (requestCount === 1) {
      return {
        status: "started",
        sourceIds: ["x", "y"],
        sourceRevisions: [1, 1],
      };
    }
    return requestCount <= 3
      ? { status: "active", sourceIds: [], sourceRevisions: [] }
      : { status: "complete", sourceIds: [], sourceRevisions: [] };
  };
  kernel._autoStreamChartStep = (ids, revisions, sources) => {
    kernel.calls.push(["auto_stream_chart_step", ids, revisions, sources]);
    return steps.shift();
  };
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  const progress = [];
  const job = element.renderStreamingChart({
    columns: [
      { id: "x", revision: 1, values: x },
      { id: "y", revision: 1, values: y },
    ],
    maxPrimitivesPerChunk: 2,
    onProgress: (event) => progress.push(event.status),
  });
  assert.equal(element.busy, false, "streaming must not block config and series calls");
  assert.equal(job.status, "running");

  for (let frame = 0; frame < 2; frame += 1) {
    const [id, callback] = [...state.rafs.entries()].at(-1);
    state.rafs.delete(id);
    callback(frame);
  }
  assert.deepEqual(JSON.parse(JSON.stringify(await job.done)), {
    status: "complete",
    submittedPrimitives: 4,
    totalPrimitives: 4,
  });
  assert.equal(job.status, "complete");
  assert.deepEqual(progress, ["running", "running", "waiting_gpu", "complete"]);
  const registration = kernel.calls.find(([name]) => name === "register_streaming_columns");
  assert.deepEqual(JSON.parse(JSON.stringify(registration.slice(0, 3))), [
    "register_streaming_columns",
    ["x", "y"],
    [1, 1],
  ]);
  assert.equal(registration[3][0], x);
  assert.equal(registration[3][1], y);
  const supplied = kernel.calls.filter(([name]) => name === "auto_stream_chart_step");
  assert.equal(supplied.length, 2);
  for (const [, ids, revisions, sources] of supplied) {
    assert.deepEqual(JSON.parse(JSON.stringify([ids, revisions])), [["x", "y"], [1, 1]]);
    assert.equal(sources[0], x);
    assert.equal(sources[1], y);
  }

  const repeated = element.renderStreamingChart({
    columns: [
      { id: "x", revision: 1, values: x },
      { id: "y", revision: 1, values: y },
    ],
    maxPrimitivesPerChunk: 2,
  });
  assert.deepEqual(JSON.parse(JSON.stringify(await repeated.done)), {
    status: "complete",
    submittedPrimitives: 0,
    totalPrimitives: 0,
  });
  assert.equal(kernel.calls.filter(([name]) => name === "auto_stream_chart_step").length, 2);

  const requestsBeforeResize = requestCount;
  element.setRect(800, 600);
  element.resize();
  assert.equal(requestCount, requestsBeforeResize + 1);
  await repeated.cancel();
  element.setRect(900, 700);
  element.resize();
  assert.equal(
    requestCount,
    requestsBeforeResize + 1,
    "cancelling a completed job must release its retained source references",
  );
});

test("range-provider streaming fetches only renderer-selected chunks and owns completion", async () => {
  const kernel = makeKernel("range-provider-executor");
  const requested = [];
  let rangeStep = 0;
  let renderRequests = 0;
  kernel.registerStreamingColumnSources = (ids, revisions, lengths, encodings) => {
    kernel.calls.push([
      "register_streaming_column_sources",
      ids,
      revisions,
      lengths,
      encodings,
    ]);
  };
  kernel._requestAutoStreamingChart = () => {
    renderRequests += 1;
    return renderRequests === 1 ? {
      status: "started",
      sourceIds: ["x", "y"],
      sourceRevisions: [1, 1],
    } : {
      status: "complete",
      sourceIds: [],
      sourceRevisions: [],
    };
  };
  kernel._autoStreamChartRequestRanges = () => {
    rangeStep += 1;
    if (rangeStep === 1) {
      return {
        status: "ready",
        sourceIds: ["x", "y"],
        sourceRevisions: [1, 1],
        sourceLengths: [8, 8],
        offsets: [2, 2],
        lengths: [3, 3],
        encodings: ["f32", "f64"],
        submittedPrimitives: 2,
        totalPrimitives: 7,
      };
    }
    if (rangeStep === 2) {
      return {
        status: "all_submitted",
        sourceIds: [],
        sourceRevisions: [],
        sourceLengths: [],
        offsets: [],
        lengths: [],
        encodings: [],
        submittedPrimitives: 7,
        totalPrimitives: 7,
      };
    }
    return {
      status: "complete",
      sourceIds: [],
      sourceRevisions: [],
      sourceLengths: [],
      offsets: [],
      lengths: [],
      encodings: [],
      submittedPrimitives: 0,
      totalPrimitives: 0,
    };
  };
  kernel._autoStreamChartSubmitRanges = (
    ids, revisions, sourceLengths, offsets, sources,
  ) => {
    kernel.calls.push([
      "auto_stream_chart_submit_ranges",
      ids,
      revisions,
      sourceLengths,
      offsets,
      sources,
    ]);
    return { status: "submitted", submittedPrimitives: 7, totalPrimitives: 7 };
  };
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  const job = element.renderChart({
    columns: [
      { id: "x", revision: 1, length: 8, encoding: "f32" },
      { id: "y", revision: 1, length: 8, encoding: "f64" },
    ],
    maxPrimitivesPerChunk: 2,
    readRange(request) {
      requested.push(request);
      return request.encoding === "f32"
        ? new Float32Array(request.length).fill(3)
        : Promise.resolve(new Float64Array(request.length).fill(4));
    },
  });
  const runFrame = (time) => {
    const [id, callback] = [...state.rafs.entries()].at(-1);
    state.rafs.delete(id);
    callback(time);
  };
  runFrame(0);
  await flushTasks();
  runFrame(1);
  runFrame(2);

  assert.deepEqual(JSON.parse(JSON.stringify(await job.done)), {
    status: "complete",
    submittedPrimitives: 0,
    totalPrimitives: 0,
  });
  assert.deepEqual(JSON.parse(JSON.stringify(requested)), [
    { id: "x", revision: 1, offset: 2, length: 3, encoding: "f32" },
    { id: "y", revision: 1, offset: 2, length: 3, encoding: "f64" },
  ]);
  const submit = kernel.calls.find(([name]) => name === "auto_stream_chart_submit_ranges");
  assert.deepEqual(JSON.parse(JSON.stringify(submit.slice(0, 5))), [
    "auto_stream_chart_submit_ranges",
    ["x", "y"],
    [1, 1],
    [8, 8],
    [2, 2],
  ]);
  assert.equal(submit[5][0] instanceof Float32Array, true);
  assert.equal(submit[5][1] instanceof Float64Array, true);

  const repeated = element.renderChart({
    columns: [
      { id: "x", revision: 1, length: 8, encoding: "f32" },
      { id: "y", revision: 1, length: 8, encoding: "f64" },
    ],
    maxPrimitivesPerChunk: 2,
    readRange() {
      throw new Error("completed identical input must not be read again");
    },
  });
  assert.deepEqual(JSON.parse(JSON.stringify(await repeated.done)), {
    status: "complete",
    submittedPrimitives: 0,
    totalPrimitives: 0,
  });
  assert.equal(renderRequests, 2);
  assert.equal(requested.length, 2);
});

for (const dprOnly of [false, true]) {
test(`completed range-provider stream replays exact source ranges after ${dprOnly ? "DPR change" : "resize"}`, async () => {
  const kernel = makeKernel("range-provider-resize-replay");
  let renderRequests = 0;
  let rangeReady = false;
  let reads = 0;
  let submits = 0;
  kernel.registerStreamingColumnSources = () => {};
  kernel._requestAutoStreamingChart = () => {
    renderRequests += 1;
    rangeReady = true;
    return {
      status: "started",
      sourceIds: ["x"],
      sourceRevisions: [1],
    };
  };
  kernel._autoStreamChartRequestRanges = () => {
    if (!rangeReady) {
      return {
        status: "complete",
        sourceIds: [], sourceRevisions: [], sourceLengths: [],
        offsets: [], lengths: [], encodings: [],
        submittedPrimitives: 0, totalPrimitives: 0,
      };
    }
    return {
      status: "ready",
      sourceIds: ["x"],
      sourceRevisions: [1],
      sourceLengths: [8],
      offsets: [2],
      lengths: [2],
      encodings: ["f32"],
      submittedPrimitives: 0,
      totalPrimitives: 7,
    };
  };
  kernel._autoStreamChartSubmitRanges = () => {
    submits += 1;
    rangeReady = false;
    return { status: "submitted", submittedPrimitives: 7, totalPrimitives: 7 };
  };
  const { Element, state, browserWindow } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const runFrame = (time) => {
    const [id, callback] = [...state.rafs.entries()].at(-1);
    state.rafs.delete(id);
    callback(time);
  };

  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, length: 8, encoding: "f32" }],
    readRange(request) {
      reads += 1;
      return new Float32Array(request.length).fill(reads);
    },
  });
  runFrame(0);
  await flushTasks();
  runFrame(1);
  await job.done;
  assert.equal(renderRequests, 1);
  assert.equal(reads, 1);
  assert.equal(submits, 1);

  if (dprOnly) {
    browserWindow.devicePixelRatio = 2;
    runFrame(2);
  } else {
    element.setRect(800, 600);
    element.resize();
  }
  assert.deepEqual(kernel.calls.filter(([name]) => name === "resize").at(-1), [
    "resize", dprOnly ? 1280 : 800, dprOnly ? 960 : 600,
  ]);
  assert.equal(renderRequests, 2, "resize must start an exact replay without host pumping");
  if (!dprOnly) runFrame(2);
  await flushTasks();
  runFrame(3);
  await flushTasks();

  assert.equal(reads, 2, "the retained provider must supply the resized target");
  assert.equal(submits, 2);
});

test(`active range-provider ${dprOnly ? "DPR change" : "resize"} restarts the same job and drops the old read`, async () => {
  const kernel = makeKernel("range-provider-active-resize");
  const oldRead = deferred();
  let renderRequests = 0;
  let ready = false;
  let reads = 0;
  const submitted = [];
  kernel.registerStreamingColumnSources = () => {};
  kernel._requestAutoStreamingChart = () => {
    renderRequests += 1;
    ready = true;
    return {
      status: "started",
      sourceIds: ["x"],
      sourceRevisions: [1],
    };
  };
  kernel._autoStreamChartRequestRanges = () => {
    if (!ready) {
      return {
        status: "complete",
        sourceIds: [], sourceRevisions: [], sourceLengths: [],
        offsets: [], lengths: [], encodings: [],
        submittedPrimitives: 0, totalPrimitives: 0,
      };
    }
    return {
      status: "ready",
      sourceIds: ["x"],
      sourceRevisions: [1],
      sourceLengths: [8],
      offsets: [0],
      lengths: [2],
      encodings: ["f32"],
      submittedPrimitives: 0,
      totalPrimitives: 7,
    };
  };
  kernel._autoStreamChartSubmitRanges = (_ids, _revisions, _lengths, _offsets, chunks) => {
    submitted.push([...chunks[0]]);
    ready = false;
    return { status: "submitted", submittedPrimitives: 7, totalPrimitives: 7 };
  };
  const { Element, state, browserWindow } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const runFrame = (time) => {
    const [id, callback] = [...state.rafs.entries()].at(-1);
    state.rafs.delete(id);
    callback(time);
  };

  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, length: 8, encoding: "f32" }],
    readRange() {
      reads += 1;
      return reads === 1 ? oldRead.promise : new Float32Array([2, 2]);
    },
  });
  const executionId = job.executionId;
  runFrame(0);
  assert.equal(reads, 1);

  if (dprOnly) {
    browserWindow.devicePixelRatio = 2;
  } else {
    element.setRect(800, 600);
    element.resize();
  }
  runFrame(1);
  assert.deepEqual(kernel.calls.filter(([name]) => name === "resize").at(-1), [
    "resize", dprOnly ? 1280 : 800, dprOnly ? 960 : 600,
  ]);
  await flushTasks();
  runFrame(2);
  await job.done;

  oldRead.resolve(new Float32Array([1, 1]));
  await flushTasks();
  assert.equal(job.executionId, executionId);
  assert.equal(renderRequests, 2);
  assert.deepEqual(submitted, [[2, 2]], "late data for the old target must be discarded");
});
}

test("cancelled range-provider work discards late async data without submitting it", async () => {
  const kernel = makeKernel("range-provider-cancel");
  const pending = deferred();
  let cancelled = false;
  let submits = 0;
  let renderRequests = 0;
  kernel.registerStreamingColumnSources = () => {};
  kernel._requestAutoStreamingChart = () => {
    renderRequests += 1;
    return {
      status: "started",
      sourceIds: ["x"],
      sourceRevisions: [1],
    };
  };
  kernel._autoStreamChartRequestRanges = () => {
    if (cancelled) throw new Error("automatic streaming chart has no active execution");
    return {
      status: "ready",
      sourceIds: ["x"],
      sourceRevisions: [1],
      sourceLengths: [8],
      offsets: [0],
      lengths: [2],
      encodings: ["f32"],
      submittedPrimitives: 0,
      totalPrimitives: 7,
    };
  };
  kernel._autoStreamChartSubmitRanges = () => {
    submits += 1;
    return { status: "submitted", submittedPrimitives: 2, totalPrimitives: 7 };
  };
  kernel.interruptRender = () => {
    cancelled = true;
    return "stream_cancel_queued";
  };
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, length: 8, encoding: "f32" }],
    readRange: () => pending.promise,
  });
  let [id, callback] = [...state.rafs.entries()].at(-1);
  state.rafs.delete(id);
  callback(0);
  const cancellation = job.cancel();
  assert.equal(typeof cancellation.then, "function");
  [id, callback] = [...state.rafs.entries()].at(-1);
  state.rafs.delete(id);
  callback(1);
  pending.resolve(new Float32Array([1, 2]));
  await flushTasks();
  await cancellation;

  assert.equal(submits, 0);
  assert.equal(job.status, "cancelled");
  assert.deepEqual(JSON.parse(JSON.stringify(await job.done)), {
    status: "cancelled",
    submittedPrimitives: 0,
    totalPrimitives: 7,
  });
  element.setRect(800, 600);
  element.resize();
  assert.equal(renderRequests, 1, "cancel must release the replay provider reference");
});

test("range-provider type mismatch fails the job and never submits", async () => {
  const kernel = makeKernel("range-provider-invalid-type");
  let submits = 0;
  let renderRequests = 0;
  kernel.registerStreamingColumnSources = () => {};
  kernel._requestAutoStreamingChart = () => {
    renderRequests += 1;
    return { status: "started", sourceIds: ["x"], sourceRevisions: [1] };
  };
  kernel._autoStreamChartRequestRanges = () => ({
    status: "ready",
    sourceIds: ["x"],
    sourceRevisions: [1],
    sourceLengths: [4],
    offsets: [0],
    lengths: [2],
    encodings: ["f32"],
    submittedPrimitives: 0,
    totalPrimitives: 3,
  });
  kernel._autoStreamChartSubmitRanges = () => { submits += 1; };
  kernel.interruptRender = () => "stream_cancel_queued";
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, length: 4, encoding: "f32" }],
    readRange: () => new Float64Array([1, 2]),
  });
  const [id, callback] = [...state.rafs.entries()].at(-1);
  state.rafs.delete(id);
  callback(0);
  await flushTasks();
  const [nextId, nextCallback] = [...state.rafs.entries()].at(-1);
  state.rafs.delete(nextId);
  nextCallback(1);
  await assert.rejects(job.done, /must return a Float32Array/);
  assert.equal(submits, 0);
  assert.equal(job.status, "failed");
  element.setRect(800, 600);
  element.resize();
  assert.equal(renderRequests, 1, "a failed provider must not become the resize replay source");
});

test("typed-array render never invokes whole-column automatic promotion", async () => {
  const kernel = makeKernel("packed-view-executor");
  kernel.registerStreamingColumns = () => {};
  kernel._requestAutoStreamingChart = () => ({
    status: "started", sourceIds: ["x", "y"], sourceRevisions: [1, 1],
  });
  kernel._autoStreamChartRequestRanges = () => ({
    status: "backpressure", submittedPrimitives: 0, totalPrimitives: 2,
  });
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const job = element.renderChart({
    columns: [
      { id: "x", revision: 1, values: new Float32Array([0, 1, 2]) },
      { id: "y", revision: 1, values: new Float32Array([2, 1, 0]) },
    ],
  });
  assert.equal(job.status, "running");
  assert.equal(kernel.calls.filter(([name]) => name === "try_auto_resident_chart").length, 0);
  await job.cancel();
});
test("high-level streaming cancellation settles without restarting", async () => {
  const kernel = makeKernel("owned-stream-cancel");
  const x = new Float32Array([0, 1]);
  kernel.registerStreamingColumns = () => {};
  kernel._requestAutoStreamingChart = () => ({
    status: "started",
    sourceIds: ["x"],
    sourceRevisions: [3],
  });
  kernel.interruptRender = () => "stream_cancel_queued";
  kernel._autoStreamChartStep = () => {
    throw new Error("automatic streaming chart has no active execution");
  };
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  const job = element.renderStreamingChart({
    columns: [{ id: "x", revision: 3, values: x }],
  });
  const cancellation = job.cancel();
  assert.equal(typeof cancellation.then, "function");
  assert.equal(job.status, "cancel_requested");
  const [id, callback] = [...state.rafs.entries()].at(-1);
  state.rafs.delete(id);
  callback(0);
  await cancellation;
  assert.deepEqual(JSON.parse(JSON.stringify(await job.done)), {
    status: "cancelled",
    submittedPrimitives: 0,
    totalPrimitives: 0,
  });
  assert.equal(job.status, "cancelled");
});

test("cancel Promise waits for GPU drain and is idempotent without rAF", async () => {
  const drain = deferred();
  const kernel = makeKernel("cancel-drain", { cancelImpl: () => drain.promise });
  kernel.registerStreamingColumns = () => {};
  kernel._requestAutoStreamingChart = () => ({
    status: "started", revision: "5", sourceIds: ["x"], sourceRevisions: [3],
  });
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const job = element.renderChart({ columns: [{ id: "x", revision: 3, values: new Float32Array(4) }] });
  assert.equal(job.finished, job.done);
  const cancelled = job.cancel();
  assert.equal(job.cancel(), cancelled);
  let finished = false;
  job.done.then(() => { finished = true; });
  await flushTasks();
  assert.equal(finished, false);
  assert.equal(element.busy, true);
  drain.resolve();
  assert.equal((await cancelled).status, "cancelled");
  assert.equal((await job.done).status, "cancelled");
  assert.equal(element.busy, false);
  assert.equal(kernel.calls.filter(([name]) => name === "cancel_streaming_and_wait").length, 1);
});

test("range configuration edits replace pending reads but decorations preserve them", async () => {
  const kernel = makeKernel("range-mutation");
  const firstRead = deferred();
  const secondRead = deferred();
  let requestCount = 0;
  let view = 1;
  let captured = 0;
  let readCount = 0;
  const submitted = [];
  kernel.registerStreamingColumnSources = () => {};
  kernel.setTitle = () => {};
  kernel.setConfig = () => { view += 1; };
  kernel._requestAutoStreamingChart = () => {
    requestCount += 1;
    if (captured === view) return { status: "active" };
    captured = view;
    return { status: "started", revision: String(view), sourceIds: ["x"], sourceRevisions: [1] };
  };
  kernel._autoStreamChartRequestRanges = () => ({
    status: "ready", sourceIds: ["x"], sourceRevisions: [1], sourceLengths: [8],
    offsets: [0], lengths: [2], encodings: ["f32"], submittedPrimitives: 0, totalPrimitives: 8,
  });
  kernel._autoStreamChartSubmitRanges = (_a, _b, _c, _d, chunks) => {
    submitted.push([...chunks[0]]);
    return { status: "all_submitted", submittedPrimitives: 8, totalPrimitives: 8 };
  };
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const frame = () => {
    const [id, callback] = [...state.rafs.entries()].at(-1);
    state.rafs.delete(id);
    callback();
  };
  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, length: 8, encoding: "f32" }],
    readRange: () => (++readCount === 1 ? firstRead.promise : secondRead.promise),
  });
  frame();
  element.setTitle("Decoration only");
  frame();
  assert.equal(readCount, 1, "a title change must not discard the pending range");
  element.setConfig({ transform: "new" });
  frame();
  assert.equal(readCount, 2);
  assert.equal(job.revision, "2");
  firstRead.resolve(new Float32Array([1, 1]));
  secondRead.resolve(new Float32Array([2, 2]));
  await flushTasks();
  frame();
  assert.deepEqual(submitted, [[2, 2]]);
  assert.equal(requestCount, 3);
  await job.cancel();
});

test("adaptive chunk sizing yields at the budget and runs in a hidden document", async () => {
  const kernel = makeKernel("adaptive-stream");
  let count = 0;
  let registered = false;
  let chunk = 0;
  let submitted = 0;
  const budgets = [];
  const requests = [];
  kernel.registerStreamingColumns = () => {};
  kernel._setStreamChunkBudget = (value) => { chunk = value; budgets.push(value); };
  kernel._requestAutoStreamingChart = (maximum) => {
    requests.push(maximum);
    if (!registered) {
      registered = true;
      return { status: "started", revision: "7", sourceIds: ["x"], sourceRevisions: [1] };
    }
    return count < 3 ? { status: "active" } : {
      status: "complete", revision: "7", submittedPrimitives: submitted, totalPrimitives: submitted,
    };
  };
  const { Element, state, document } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  kernel._autoStreamChartStep = () => {
    count += 1;
    submitted += chunk;
    state.now += 20;
    return { status: "submitted", submittedPrimitives: submitted, totalPrimitives: 10000 };
  };
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, values: new Float32Array(10000) }],
    maxPrimitivesPerChunk: 8192, maxFrameTimeMs: 8,
  });
  document.hidden = true;
  for (let turn = 0; turn < 4; turn += 1) {
    const [id, callback] = [...state.timers.entries()].at(-1);
    state.timers.delete(id);
    callback();
    assert.ok(count <= turn + 1, "no second chunk once the measured budget is exhausted");
  }
  await job.done;
  assert.equal(budgets[0], 4096);
  assert.ok(budgets[1] < budgets[0]);
  assert.ok(requests.every((value) => value === 8192), "adaptive sizes must not change request identity");
  assert.equal(state.timers.size, 0);
});

test("stream auto-fit Promise waits for Config commit without blocking the pump", async () => {
  const kernel = makeKernel("stream-fit");
  const prewarm = deferred();
  let prewarmPromise;
  let prewarming = false;
  let requests = 0;
  let pendingFit = false;
  let step = 0;
  kernel.registerStreamingColumns = () => {};
  kernel._requestAutoStreamingChart = () => {
    requests += 1;
    if (requests <= 2) return { status: "started", revision: String(requests), sourceIds: ["x"], sourceRevisions: [1] };
    return { status: "active" };
  };
  kernel._requestStreamAutoFit = () => { pendingFit = true; return true; };
  kernel._autoStreamChartStep = () => {
    step += 1;
    if (step < 2) return { status: "all_submitted", submittedPrimitives: 4, totalPrimitives: 4 };
    pendingFit = false;
    return { status: "complete", revision: "3", submittedPrimitives: 4, totalPrimitives: 4 };
  };
  kernel.streamStatus = () => {
    if (prewarming) throw new Error("WASM borrow conflict");
    return JSON.stringify({ auto_fit_pending: pendingFit });
  };
  kernel.prewarmAll = () => { prewarming = true; return prewarm.promise; };
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, values: new Float32Array(4) }],
    onProgress: ({ status }) => {
      if (status === "complete") prewarmPromise = element.prewarmAll();
    },
  });
  state.messages.shift()();
  assert.equal(state.messages.length, 0);
  let resolved = false;
  const fit = element.autoFitAll(0.05).then(() => { resolved = true; });
  await flushTasks();
  assert.equal(element.busy, false);
  assert.equal(resolved, false);
  assert.equal(state.messages.length, 1, "fit must wake an execution waiting for GPU completion");
  state.messages.shift()();
  await fit;
  assert.equal(job.status, "complete");
  assert.equal(job.revision, "3");
  assert.equal(pendingFit, false);
  assert.equal(element.busy, true, "fit must resolve without borrowing the kernel held by a callback");
  prewarm.resolve();
  await prewarmPromise;
});

test("same completed request keeps final counts and status queries have no commands", async () => {
  const kernel = makeKernel("read-only-status");
  const result = { status: "complete", revision: "9", jobId: "7", submittedPrimitives: 100, totalPrimitives: 100 };
  let commandCount = 0;
  kernel.registerStreamingColumnSources = () => {};
  kernel.streamStatus = () => JSON.stringify({
    status: "complete", revision: "9", job_id: "7", submitted_primitives: 100, total_primitives: 100,
  });
  kernel._requestAutoStreamingChart = () => { commandCount += 1; return result; };
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const job = element.renderChart({ columns: [{ id: "x", revision: 1, length: 100, encoding: "f32" }], readRange: () => { throw new Error("must not read"); } });
  assert.equal((await job.done).submittedPrimitives, 100);
  assert.equal(job.totalPrimitives, 100);
  assert.equal(job.revision, "9");
  assert.equal(element.streamStatus().execution_id, job.executionId);
  assert.equal(element.streamStatus().job_id, "7");
  assert.equal(commandCount, 1);
  await job.cancel();
});

test("completed-job drain failure clears the executor so a new request can run", async () => {
  const kernel = makeKernel("completed-drain-error", { cancelImpl: () => Promise.reject(new Error("drain failed")) });
  kernel.registerStreamingColumnSources = () => {};
  kernel._requestAutoStreamingChart = () => ({ status: "complete" });
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const options = { columns: [{ id: "x", revision: 1, length: 4, encoding: "f32" }], readRange: () => new Float32Array(4) };
  const completed = element.renderChart(options);
  await completed.done;
  await assert.rejects(completed.cancel(), /drain failed/);
  assert.equal(element.busy, false);
  const retried = element.renderChart(options);
  assert.equal((await retried.done).status, "complete");
  element.free();
});

test("free detaches the kernel before cancelled progress can reenter render", async () => {
  const kernel = makeKernel("free-reentry");
  kernel.registerStreamingColumns = () => {};
  kernel._requestAutoStreamingChart = () => ({
    status: "started", sourceIds: ["x"], sourceRevisions: [1],
  });
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const columns = [{ id: "x", revision: 1, values: new Float32Array(4) }];
  let callbacks = 0;
  let reentryError;
  const job = element.renderChart({ columns, onProgress(progress) {
    if (progress.status !== "cancelled") return;
    callbacks += 1;
    try { element.renderChart({ columns }); } catch (error) { reentryError = error; }
  } });
  element.free();
  assert.equal((await job.done).status, "cancelled");
  assert.equal(callbacks, 1);
  assert.match(reentryError?.message ?? "", /not ready/);
  assert.equal(kernel.freeCalls, 1);
  assert.equal(state.timers.size, 0);
  for (const message of state.messages.splice(0)) message();
  assert.equal(state.messages.length, 0);
});

test("completed typed-array replay does not pump across a reentrant async borrow", async () => {
  const prewarm = deferred();
  const kernel = makeKernel("replay-borrow");
  kernel.registerStreamingColumns = () => {};
  kernel.setTitle = () => {};
  let requests = 0;
  let borrow;
  let element;
  kernel._requestAutoStreamingChart = () => {
    assert.equal(element.busy, false, "every pump must recheck the WASM borrow gate");
    requests += 1;
    return requests === 2
      ? { status: "started", sourceIds: ["x"], sourceRevisions: [1] }
      : { status: "complete" };
  };
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  kernel.prewarmAllImpl = () => prewarm.promise;
  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, values: new Float32Array(4) }],
    onProgress(progress) {
      if (progress.status === "running") borrow = element.prewarmAll();
    },
  });
  await job.done;
  element.setTitle("changed");
  state.messages.shift()();
  assert.equal(element.busy, true);
  assert.equal(requests, 2);
  prewarm.resolve();
  await borrow;
  state.messages.shift()();
  assert.equal(requests, 3);
  element.free();
});

test("background message tasks continue after the step quantum and wake on GPU completion", async () => {
  const completion = deferred();
  const kernel = makeKernel("background-quantum");
  kernel.registerStreamingColumns = () => {};
  kernel._requestAutoStreamingChart = () => ({
    status: "started", sourceIds: ["x"], sourceRevisions: [1],
  });
  let steps = 0;
  let fences = 0;
  let complete = false;
  kernel._autoStreamChartStep = () => {
    steps += 1;
    return { status: complete ? "complete" : steps <= 40 ? "submitted" : "all_submitted",
      submittedPrimitives: Math.min(steps, 40), totalPrimitives: 40 };
  };
  kernel._streamingGpuReady = () => { fences += 1; return completion.promise; };
  const { Element, state, document } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  document.hidden = true;
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, values: new Float32Array(41) }],
    maxPrimitivesPerChunk: 1,
  });
  state.messages.shift()();
  assert.equal(steps, 32);
  assert.equal(state.messages.length, 1, "quantum exhaustion must queue a task without rAF/timer");
  state.messages.shift()();
  assert.equal(steps, 41);
  assert.equal(fences, 1);
  assert.equal(state.messages.length, 0, "GPU backpressure must not busy-spin message tasks");
  element.setRect(800, 600);
  element.resize();
  assert.equal(state.messages.length, 1, "active TypedArray resize must wake without rAF");
  state.messages.shift()();
  assert.equal(state.messages.length, 0);
  assert.equal(fences, 1, "resize must not duplicate an outstanding GPU completion waiter");
  complete = true;
  completion.resolve();
  await flushTasks();
  assert.equal(state.messages.length, 1);
  state.messages.shift()();
  assert.equal((await job.done).status, "complete");
  assert.equal(state.messages.length, 0);
  assert.equal(state.timers.size, 0);
  element.free();
});

test("GPU preparation submissions do not falsely stall before the first drawable primitive", async () => {
  const kernel = makeKernel("arc-collect-progress");
  kernel.registerStreamingColumns = () => {};
  let requests = 0;
  let steps = 0;
  kernel._requestAutoStreamingChart = () => ({
    status: ++requests === 1 ? "started" : "active",
    revision: "1", sourceIds: ["x"], sourceRevisions: [1],
  });
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  kernel._autoStreamChartStep = () => {
    state.now += 8;
    return ++steps <= 6
      ? { status: "submitted", submittedPrimitives: 0, totalPrimitives: 4 }
      : { status: "complete", submittedPrimitives: 4, totalPrimitives: 4 };
  };
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, values: new Float32Array(5) }],
    maxFrameTimeMs: 4, stallTimeoutMs: 10,
  });
  for (let step = 0; step < 7; step++) {
    assert.equal(state.messages.length, 1, "accepted GPU preparation must schedule further work");
    state.messages.shift()();
    if (step < 6) assert.equal(job.submittedPrimitives, 0);
  }
  assert.equal((await job.done).status, "complete");
  assert.equal(steps, 7);
  assert.equal(state.errors.length, 0);
  element.free();
});

test("backpressure polling does not refresh the streaming stall watchdog", async () => {
  const kernel = makeKernel("stalled-backpressure");
  kernel.registerStreamingColumns = () => {};
  let requests = 0;
  kernel._requestAutoStreamingChart = () => ({
    status: ++requests === 1 ? "started" : "active",
    sourceIds: ["x"], sourceRevisions: [1],
  });
  kernel._autoStreamChartStep = () => ({
    status: "backpressure", submittedPrimitives: 0, totalPrimitives: 4,
  });
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const job = element.renderChart({
    columns: [{ id: "x", revision: 1, values: new Float32Array(5) }],
    stallTimeoutMs: 10,
  });
  const rejected = assert.rejects(job.done, /streaming stalled for 10 ms/);
  state.messages.shift()();
  for (const time of [6, 12]) {
    state.now = time;
    const frames = [...state.rafs.values()];
    state.rafs.clear();
    for (const callback of frames) callback(time);
  }
  await rejected;
  assert.equal(job.status, "failed");
  assert.equal(kernel.calls.filter(([name]) => name === "cancel_streaming_and_wait").length, 1);
  element.free();
});

test("full prewarm APIs share busy lifecycle and recover after resolve and reject", async () => {
  const progressPrewarm = deferred();
  const rejectedPrewarm = deferred();
  let plainCalls = 0;
  const kernel = makeKernel("full-prewarm", {
    prewarmAllWithProgressImpl: () => progressPrewarm.promise,
    prewarmAllImpl: () => {
      plainCalls += 1;
      return plainCalls === 1 ? rejectedPrewarm.promise : Promise.resolve();
    },
  });
  const { Element, state } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  const onProgress = () => {};
  const frameCount = kernel.calls.filter(([name]) => name === "frame").length;
  const withProgress = element.prewarmAllWithProgress(onProgress);
  assert.equal(element.busy, true);
  assert.equal(
    kernel.calls.find(([name]) => name === "prewarm_all_with_progress")[1],
    onProgress,
  );
  for (const callback of [...state.rafs.values()]) callback(0);
  assert.equal(kernel.calls.filter(([name]) => name === "frame").length, frameCount);
  await assert.rejects(element.prewarmAll(), /busy/);
  assert.equal(kernel.calls.filter(([name]) => name === "prewarm_all").length, 0);
  progressPrewarm.resolve();
  await withProgress;
  assert.equal(element.busy, false);

  const rawError = new Error("raw full prewarm failed");
  const rejected = element.prewarmAll();
  assert.equal(element.busy, true);
  rejectedPrewarm.reject(rawError);
  await assert.rejects(rejected, (error) => error === rawError);
  assert.equal(element.busy, false);

  await element.prewarmAll();
  assert.equal(element.busy, false);
  assert.equal(plainCalls, 2);
  assert.equal(kernel.calls.filter(([name]) => name === "prewarm_all").length, 2);
  element.frame();
});

test("busy pointer release is deferred once and settled before resize", async () => {
  const firstExport = deferred();
  const secondExport = deferred();
  const exports = [firstExport, secondExport];
  let element;
  const kernel = makeKernel("active", {
    exportImpl: () => exports.shift().promise,
    onRelease: () => element.canvas.emit("pointercancel"),
  });
  const { Element } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  element = new Element();
  const order = [];
  let nestedExport;
  element.addEventListener("figgy-release", () => {
    order.push("event");
    nestedExport ??= element.exportPng();
  });
  connect(element);
  await element.ready;
  await waitForIdle(element);

  element.canvas.emit("pointerdown", { pointerId: 1, clientX: 10, clientY: 20 });
  const exported = element.exportPng(2);
  assert.equal(element.busy, true);
  element.canvas.emit("pointerdown", { pointerId: 99, clientX: 30, clientY: 40 });
  element.canvas.emit("pointermove", { pointerId: 99, clientX: 50, clientY: 60 });
  assert.equal(kernel.calls.filter(([name]) => name === "press").length, 1);
  assert.equal(kernel.calls.filter(([name]) => name === "move").length, 0);
  element.canvas.emit("pointerup");
  element.canvas.emit("pointercancel");
  assert.equal(kernel.calls.filter(([name]) => name === "release").length, 0);
  assert.equal(kernel.calls.filter(([name]) => name === "has_selection").length, 0);

  element.setRect(800, 600);
  element.resize();
  firstExport.resolve(new Uint8Array([2]));
  assert.deepEqual(Array.from(await exported), [2]);
  await assert.rejects(nestedExport, /busy/);
  assert.equal(element.busy, false);
  assert.equal(kernel.calls.filter(([name]) => name === "release").length, 1);
  assert.equal(kernel.calls.filter(([name]) => name === "has_selection").length, 1);
  assert.equal(kernel.calls.filter(([name]) => name === "resize").length, 1);
  assert.deepEqual(order, ["event"]);

  element.canvas.emit("pointerup");
  assert.equal(kernel.calls.filter(([name]) => name === "release").length, 1);

  element.canvas.emit("pointerdown", { pointerId: 2, clientX: 5, clientY: 6 });
  const rejected = element.exportPng(1);
  element.canvas.emit("pointercancel");
  const exportError = new Error("export failed");
  secondExport.reject(exportError);
  await assert.rejects(rejected, (error) => error === exportError);
  assert.equal(element.busy, false);
  assert.equal(kernel.calls.filter(([name]) => name === "release").length, 2);
});

test("release cleanup cannot strand busy and listener teardown suppresses stale resize", async () => {
  {
    const operation = deferred();
    const releaseError = new Error("release cleanup failed");
    const kernel = makeKernel("throws", {
      exportImpl: () => operation.promise,
      releaseError,
    });
    const { Element } = await loadFacade({
      createImpl: () => Promise.resolve(kernel),
    });
    const element = new Element();
    connect(element);
    await element.ready;
    await waitForIdle(element);
    element.canvas.emit("pointerdown", { pointerId: 1, clientX: 1, clientY: 1 });
    const exported = element.exportPng();
    element.canvas.emit("pointerup");
    element.setRect(700, 500);
    element.resize();
    operation.resolve(new Uint8Array([1]));
    await assert.rejects(exported, (error) => error === releaseError);
    assert.equal(element.busy, false);
    assert.equal(kernel.calls.filter(([name]) => name === "resize").length, 1);
  }

  {
    const operation = deferred();
    const kernel = makeKernel("reconnected-by-listener-old", {
      exportImpl: () => operation.promise,
    });
    const currentKernel = makeKernel("reconnected-by-listener-current");
    const kernels = [kernel, currentKernel];
    const { Element } = await loadFacade({
      createImpl: () => Promise.resolve(kernels.shift()),
    });
    const element = new Element();
    connect(element);
    await element.ready;
    await waitForIdle(element);
    let reconnectedReady;
    element.addEventListener("figgy-release", () => {
      disconnect(element);
      assert.equal(kernel.freeCalls, 0, "exporting kernel must remain alive during settle");
      reconnectedReady = element.ready;
      connect(element);
    });
    element.canvas.emit("pointerdown", { pointerId: 1, clientX: 1, clientY: 1 });
    const exported = element.exportPng();
    element.canvas.emit("pointerup");
    element.setRect(900, 700);
    element.resize();
    operation.resolve(new Uint8Array([3]));
    assert.deepEqual(Array.from(await exported), [3]);
    await flushTasks();
    await reconnectedReady;
    await waitForIdle(element);
    assert.equal(element.busy, false);
    assert.equal(kernel.freeCalls, 1);
    assert.equal(kernel.calls.filter(([name]) => name === "resize").length, 0);
    assert.equal(kernelOf(element), currentKernel);
    assert.equal(currentKernel.calls.filter(([name]) => name === "resize").length, 0);
  }

  {
    const operation = deferred();
    const resizeError = new Error("resize cleanup failed");
    const kernel = makeKernel("resize-throws", {
      exportImpl: () => operation.promise,
      resizeError,
    });
    const { Element } = await loadFacade({
      createImpl: () => Promise.resolve(kernel),
    });
    const element = new Element();
    connect(element);
    await element.ready;
    await waitForIdle(element);
    const exported = element.exportPng();
    element.setRect(750, 550);
    element.resize();
    operation.resolve(new Uint8Array([4]));
    await assert.rejects(exported, (error) => error === resizeError);
    assert.equal(element.busy, false);
    assert.equal(kernel.calls.filter(([name]) => name === "resize").length, 1);
  }
});

test("stale export settle cannot clear a reconnected kernel export token", async () => {
  const oldExport = deferred();
  const newExport = deferred();
  const oldKernel = makeKernel("old", { exportImpl: () => oldExport.promise });
  const newKernel = makeKernel("new", { exportImpl: () => newExport.promise });
  const kernels = [oldKernel, newKernel];
  const { Element } = await loadFacade({
    createImpl: () => Promise.resolve(kernels.shift()),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  const oldPromise = element.exportPng();

  disconnect(element);
  assert.equal(oldKernel.freeCalls, 0, "disconnect must defer disposal until export settles");
  const newReady = element.ready;
  connect(element);
  await newReady;
  await waitForIdle(element);
  const newPromise = element.exportPng();
  assert.equal(element.busy, true);
  assert.equal(oldKernel.freeCalls, 0);
  assert.equal(newKernel.freeCalls, 0);

  oldExport.resolve(new Uint8Array([1]));
  await oldPromise;
  assert.equal(element.busy, true, "old finally must not release the new export");
  assert.equal(oldKernel.freeCalls, 1);
  assert.equal(newKernel.freeCalls, 0);

  newExport.resolve(new Uint8Array([2]));
  await newPromise;
  assert.equal(element.busy, false);
  assert.equal(oldKernel.freeCalls, 1);
  assert.equal(newKernel.freeCalls, 0);
});

test("disconnect defers exporting kernel disposal exactly once on resolve and reject", async () => {
  {
    const operation = deferred();
    const kernel = makeKernel("resolve-after-disconnect", {
      exportImpl: () => operation.promise,
    });
    const { Element, state } = await loadFacade({
      createImpl: () => Promise.resolve(kernel),
    });
    const element = new Element();
    connect(element);
    await element.ready;
    await waitForIdle(element);

    const exported = element.exportPng();
    disconnect(element);
    element.free();

    assert.equal(kernel.freeCalls, 0);
    assert.equal(state.rafs.size, 0);
    assert.equal(state.observers.filter((observer) => observer.target === element).length, 0);
    assert.throws(() => element.kernel, /not ready/);

    operation.resolve(new Uint8Array([7]));
    assert.deepEqual(Array.from(await exported), [7]);
    assert.equal(kernel.freeCalls, 1);
    element.free();
    assert.equal(kernel.freeCalls, 1);
  }

  {
    const operation = deferred();
    const exportError = new Error("export rejected after disconnect");
    const kernel = makeKernel("reject-after-disconnect", {
      exportImpl: () => operation.promise,
    });
    const { Element } = await loadFacade({
      createImpl: () => Promise.resolve(kernel),
    });
    const element = new Element();
    connect(element);
    await element.ready;
    await waitForIdle(element);

    const exported = element.exportPng();
    disconnect(element);
    assert.equal(kernel.freeCalls, 0);

    operation.reject(exportError);
    await assert.rejects(exported, (error) => error === exportError);
    assert.equal(kernel.freeCalls, 1);
  }
});

test("deferred exports from separate generations dispose independently out of order", async () => {
  const oldExport = deferred();
  const newExport = deferred();
  const oldKernel = makeKernel("old-deferred", { exportImpl: () => oldExport.promise });
  const newKernel = makeKernel("new-deferred", { exportImpl: () => newExport.promise });
  const kernels = [oldKernel, newKernel];
  const { Element } = await loadFacade({
    createImpl: () => Promise.resolve(kernels.shift()),
  });
  const element = new Element();

  connect(element);
  await element.ready;
  await waitForIdle(element);
  const oldPromise = element.exportPng();
  disconnect(element);

  const newReady = element.ready;
  connect(element);
  await newReady;
  await waitForIdle(element);
  const newPromise = element.exportPng();
  disconnect(element);

  assert.equal(oldKernel.freeCalls, 0);
  assert.equal(newKernel.freeCalls, 0);

  newExport.resolve(new Uint8Array([2]));
  assert.deepEqual(Array.from(await newPromise), [2]);
  assert.equal(oldKernel.freeCalls, 0);
  assert.equal(newKernel.freeCalls, 1);

  oldExport.resolve(new Uint8Array([1]));
  assert.deepEqual(Array.from(await oldPromise), [1]);
  assert.equal(oldKernel.freeCalls, 1);
  assert.equal(newKernel.freeCalls, 1);
});

test("facade normalizes hit and pick results without changing rejection reasons", async () => {
  const kernel = makeKernel("contract");
  const { Element } = await loadFacade({
    createImpl: () => Promise.resolve(kernel),
  });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  kernel.hitValue = undefined;
  assert.equal(element.hitTest(1, 2), null);
  kernel.hitValue = "legend";
  assert.equal(element.hitTest(1, 2), "legend");

  kernel.pickImpl = () => Promise.resolve(undefined);
  assert.equal(await element.pickPoint(1, 2, 3), null);
  kernel.pickImpl = () => Promise.resolve({
    source_id: null,
    series_id: "series-a",
    point_index: 4,
    distance_px: 0.5,
  });
  assert.deepEqual(
    JSON.parse(JSON.stringify(await element.pickPoint(1, 2, 3))),
    {
      source_id: null,
      series_id: "series-a",
      point_index: 4,
      distance_px: 0.5,
    },
  );
  kernel.pickImpl = () => Promise.resolve({
    source_id: "source-a",
    series_id: "series-a",
    point_index: 5,
    distance_px: 1,
  });
  assert.equal((await element.pickPoint(1, 2, 3)).source_id, "source-a");

  kernel.pickDataImpl = () => Promise.resolve(undefined);
  assert.equal(await element.pickData(1, 2, 3), null);
  kernel.nextViewPointIndex = (source, series, current, forward) => {
    assert.deepEqual([source, series, current, forward], ["source-a", "series-a", 5, true]);
    return 9;
  };
  assert.equal(element.nextViewPointIndex("source-a", "series-a", 5, true), 9);
  kernel.nextViewPointIndex = () => undefined;
  assert.equal(element.nextViewPointIndex(null, "series-a", 9, false), null);
  kernel.pickDataImpl = () => Promise.resolve({
    kind: "matrix_cell",
    source_id: "source-grid",
    series_id: "heatmap-a",
    x_index: 2,
    y_index: 3,
    distance_px: 0,
  });
  assert.deepEqual(
    JSON.parse(JSON.stringify(await element.pickData(1, 2, 3))),
    {
      kind: "matrix_cell",
      source_id: "source-grid",
      series_id: "heatmap-a",
      x_index: 2,
      y_index: 3,
      distance_px: 0,
    },
  );

  const rawError = new Error("raw pick failed");
  kernel.pickImpl = () => Promise.reject(rawError);
  await assert.rejects(element.pickPoint(1, 2, 3), (error) => error === rawError);
  kernel.pickDataImpl = () => Promise.reject(rawError);
  await assert.rejects(element.pickData(1, 2, 3), (error) => error === rawError);
});

test("facade exposes pool growth, detailed memory status, and awaited cleanup", async () => {
  const kernel = makeKernel("memory");
  let growth = null;
  kernel.setPoolAutoGrowth = (enabled) => { growth = enabled; };
  kernel.gpuMemoryStatus = () => ({ total_bytes: 32, pool: { capacity_bytes: 16 } });
  kernel.releaseUnusedGpuMemory = () => Promise.resolve({
    total_bytes: 16, pool: { capacity_bytes: 8 },
  });
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  assert.throws(() => element.setPoolAutoGrowth(1), /enabled must be a boolean/);
  element.setPoolAutoGrowth(true);
  assert.equal(growth, true);
  assert.equal(element.gpuMemoryStatus().pool.capacity_bytes, 16);
  const cleaned = await element.releaseUnusedGpuMemory();
  assert.equal(cleaned.total_bytes, 16);
  assert.equal(cleaned.pool.capacity_bytes, 8);
  assert.equal(element.busy, false);
});

test("monotonic calls forward their sources and typed arrays as they are (#271, #499)", async () => {
  const kernel = makeKernel("monotonic", { monotonicGroups: ["daq"] });
  const update = { len: 4, truncated: false, dropped: 0, x_range: [0, 3], pixel_offset: 0 };
  kernel.setMonotonic = (source, range) => {
    kernel.calls.push(["set_monotonic", source, range]);
    return update;
  };
  kernel.appendMonotonic = (samples, options) => {
    kernel.calls.push(["append_monotonic", samples, options]);
    return { ...update, len: 6, x_range: [2, 5] };
  };
  kernel.needsSource = () => {
    kernel.calls.push(["needs_source"]);
    return [{ series_id: "ch0", group: "daq", change: "NotBuilt" }];
  };
  kernel.resizeMonotonic = (width, height, sources, plotArea) => {
    kernel.calls.push(["resize_monotonic", width, height, sources, plotArea]);
  };
  let plotRequest = { x: 60, y: 20, width: 300, height: 140 };
  kernel.takePlotResizeRequest = () => {
    const request = plotRequest;
    plotRequest = undefined;
    return request;
  };
  kernel.fitLayout = (sources) => {
    kernel.calls.push(["fit_layout", sources]);
  };
  kernel.setMonotonicDocument = (config, series) => {
    kernel.calls.push(["set_monotonic_document", config, series]);
  };
  kernel.clearMonotonicDocument = () => {
    kernel.calls.push(["clear_monotonic_document"]);
  };
  kernel.exportPngMonotonic = (scale, sources) => {
    kernel.calls.push(["export_png_monotonic", scale, sources]);
    return Promise.resolve(new Uint8Array([137, 80]));
  };
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  const channels = [new Float64Array([1, 2, 3, 4]), new Int16Array([5, 6, 7, 8])];
  const plain = (value) => JSON.parse(JSON.stringify(value));
  const source = { group: "daq", start: 0, interval: 1, data: channels };
  assert.deepEqual(plain(element.setMonotonic(source, "autoscale")), update);
  const frames = new Uint16Array([0, 1, 2, 0, 3, 4]);
  const samples = { group: "daq", data: frames, stride: 3, columns: [1, 2] };
  assert.deepEqual(
    plain(element.appendMonotonic(samples, { sliding: true }).x_range),
    [2, 5],
  );
  assert.throws(() => element.setMonotonic("daq", "autoscale"), /source must be an object/);
  assert.deepEqual(plain(element.needsSource()), [
    { series_id: "ch0", group: "daq", change: "NotBuilt" },
  ]);
  assert.deepEqual(plain(element.monotonicGroups()), ["daq"]);
  element.setMonotonicDocument({ chart_area: {} }, []);
  element.clearMonotonicDocument();

  // A canvas resize of a monotonic chart waits for the host's sources: the
  // canvas keeps its size and figgy-resize says so.
  const resizes = [];
  element.addEventListener("figgy-resize", (event) => resizes.push(event.detail));
  const before = [element.canvas.width, element.canvas.height];
  element.setRect(320, 200);
  element.resize();
  assert.equal(kernel.calls.filter(([name]) => name === "resize").length, 0);
  assert.deepEqual([element.canvas.width, element.canvas.height], before);
  assert.equal(resizes.at(-1).monotonic, true);
  assert.deepEqual([resizes.at(-1).width, resizes.at(-1).height], [320, 200]);
  const sources = [{ group: "daq", start: 0, interval: 1, data: channels }];
  element.resizeMonotonic(sources);
  assert.deepEqual([element.canvas.width, element.canvas.height], [320, 200]);
  element.fitLayout(sources);

  // A plot-area resize gesture proposes a rect on release; the host applies
  // it with the sources.
  const plotResizes = [];
  element.addEventListener("figgy-plot-resize", (event) => plotResizes.push(event.detail));
  element.canvas.emit("pointerdown", { pointerId: 3, clientX: 10, clientY: 20 });
  element.canvas.emit("pointerup");
  assert.deepEqual(plain(plotResizes), [
    { plotArea: { x: 60, y: 20, width: 300, height: 140 }, monotonic: true },
  ]);
  element.canvas.emit("pointerdown", { pointerId: 3, clientX: 10, clientY: 20 });
  element.canvas.emit("pointerup");
  assert.equal(plotResizes.length, 1, "a request is emitted once");
  element.resizeMonotonic(sources, plotResizes[0].plotArea);

  const png = element.exportPngMonotonic(2, sources);
  assert.equal(element.busy, true, "the export holds the operation gate");
  assert.deepEqual(Array.from(await png), [137, 80]);
  const calls = kernel.calls.filter(([name]) =>
    name.includes("monotonic") || name === "needs_source" || name === "fit_layout");
  assert.equal(calls[0][1], source, "the source is passed as it is");
  assert.equal(calls[0][1].data, channels, "the channel arrays are passed as they are");
  assert.equal(calls[0][2], "autoscale", "the range is forwarded");
  assert.equal(calls[1][1], samples, "the samples are passed as they are");
  assert.equal(calls[1][1].data, frames, "an interleaved array is passed as it is");
  assert.deepEqual(calls[1][2], { sliding: true });
  assert.deepEqual(
    calls.slice(2).map(([name]) => name),
    [
      "needs_source", "set_monotonic_document", "clear_monotonic_document",
      "resize_monotonic", "fit_layout", "resize_monotonic", "export_png_monotonic",
    ],
  );
  assert.deepEqual(plain(calls[3].slice(1)), [{ chart_area: {} }, []]);
  assert.deepEqual(calls[5].slice(1, 3), [320, 200]);
  assert.equal(calls[5][3], sources, "the sources are passed as they are");
  assert.equal(calls[5][4], undefined);
  assert.equal(calls[6][1], sources);
  assert.deepEqual(plain(calls[7][4]), { x: 60, y: 20, width: 300, height: 140 });
  assert.equal(calls[8][2], sources);
});

test("fitRanges, the theme pair, fitLayout and placeFeynmanVertices forward (#297)", async () => {
  const kernel = makeKernel("api-297");
  for (const name of [
    "fitRanges", "applyTheme", "applyThemeTo", "fitLayout", "placeFeynmanVertices",
  ]) {
    kernel[name] = (...args) => {
      kernel.calls.push([name, ...args]);
      return name === "placeFeynmanVertices" ? true : undefined;
    };
  }
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  element.fitRanges();
  element.applyTheme("midnight");
  element.applyThemeTo("midnight");
  element.applyThemeTo("gallery", [0, 2]);
  element.applyThemeTo("gallery", "base");
  element.applyThemeTo("gallery", ["base", 1]);
  // An ordinary chart fits its layout with no argument.
  element.fitLayout();
  assert.equal(element.placeFeynmanVertices("s-channel"), true);
  const names = new Set([
    "fitRanges", "applyTheme", "applyThemeTo", "fitLayout", "placeFeynmanVertices",
  ]);
  // A scope array reaches the kernel as the array (#499).
  assert.deepEqual(
    JSON.parse(JSON.stringify(kernel.calls.filter(([name]) => names.has(name)))),
    [
      ["fitRanges"],
      ["applyTheme", "midnight"],
      ["applyThemeTo", "midnight", "all"],
      ["applyThemeTo", "gallery", [0, 2]],
      ["applyThemeTo", "gallery", "base"],
      ["applyThemeTo", "gallery", ["base", 1]],
      ["fitLayout", null],
      ["placeFeynmanVertices", "s-channel"],
    ],
  );
});

test("the candidate fits and the style domain fits forward (#312)", async () => {
  const kernel = makeKernel("api-312");
  const names = ["fitConfig", "fitYAxesConfig", "fitPointSizeDomain", "fitVectorScale"];
  for (const name of names) {
    kernel[name] = (...args) => {
      kernel.calls.push([name, ...args]);
      return name.endsWith("Config") ? { fitted: name } : undefined;
    };
  }
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  assert.deepEqual(plain(element.fitConfig({}, 0.1)), { fitted: "fitConfig" });
  assert.deepEqual(plain(element.fitYAxesConfig({}, 0)), { fitted: "fitYAxesConfig" });
  assert.throws(
    () => element.fitConfig("{}", 0.1),
    (error) => error.name === "TypeError" && error.code === "invalid_argument",
    "the element takes objects, not JSON text",
  );
  element.fitPointSizeDomain("bubbles");
  element.fitVectorScale("wind", 24);
  const wanted = new Set(names);
  assert.deepEqual(
    JSON.parse(JSON.stringify(kernel.calls.filter(([name]) => wanted.has(name)))),
    [
      ["fitConfig", {}, 0.1],
      ["fitYAxesConfig", {}, 0],
      ["fitPointSizeDomain", "bubbles"],
      ["fitVectorScale", "wind", 24],
    ],
  );
});

test("the edit-safety, editor-query and annotation-id calls forward (#311, #312, #315)", async () => {
  const kernel = makeKernel("api-311-315");
  const names = [
    "clearSelection", "columnRevision", "inspectStreamingCapabilities",
    "annotationPreview", "convertAnnotationAnchor", "inspectDocumentLayout", "panelAt",
    "dataAreaRect", "legendEntry", "renderWarnings", "annotationIds", "selectAnnotation",
    "readiness",
  ];
  for (const name of names) {
    kernel[name] = (...args) => {
      kernel.calls.push([name, ...args]);
      // The streaming capability check is the streaming protocol's text;
      // every other query answers an object (#499).
      return name === "inspectStreamingCapabilities" ? `{"from":"${name}"}` : { from: name };
    };
  }
  const upload = [];
  kernel.beginColumnUpload = (...args) => {
    kernel.calls.push(["begin_column_upload", ...args]);
    return {
      push: (offset, chunk) => upload.push(["push", offset, chunk.length]),
      // An upload commits on the page (#722), whose columns every chart reads.
      commit: (target) => { upload.push(["commit", target.kernels?.has("figgy-chart-0") === true]); return "handle"; },
      cancel: () => upload.push(["cancel"]),
      written: () => 3,
      length: () => 4,
      isOpen: () => true,
    };
  };
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  element.clearSelection();
  element.columnRevision("y");
  assert.deepEqual(
    plain(element.inspectStreamingCapabilities({}, [])),
    { from: "inspectStreamingCapabilities" },
  );
  assert.deepEqual(plain(element.annotationPreview({})), { from: "annotationPreview" });
  assert.deepEqual(
    plain(element.convertAnnotationAnchor({}, "Ratio")),
    { from: "convertAnnotationAnchor" },
  );
  assert.deepEqual(plain(element.inspectDocumentLayout()), { from: "inspectDocumentLayout" });
  assert.deepEqual(plain(element.panelAt(1, 2)), { from: "panelAt" });
  assert.deepEqual(plain(element.dataAreaRect()), { from: "dataAreaRect" });
  assert.deepEqual(plain(element.legendEntry("a")), { from: "legendEntry" });
  assert.deepEqual(plain(element.renderWarnings()), { from: "renderWarnings" });
  element.annotationIds();
  element.selectAnnotation("note");
  element.readiness();
  assert.throws(
    () => element.beginColumnUpload("y", 4, "f32", undefined, 1024),
    (error) => error.code === "invalid_argument",
    "the upload takes one column object (#499)",
  );
  const column = { id: "y", length: 4, encoding: "f32", maxChunkBytes: 1024 };
  const handle = element.beginColumnUpload(column);
  handle.push(0, new Float32Array(3));
  assert.equal(handle.written(), 3);
  assert.equal(handle.length(), 4);
  assert.equal(handle.isOpen(), true);
  assert.equal(handle.commit(), "handle");
  handle.cancel();
  const wanted = new Set([...names, "begin_column_upload"]);
  assert.deepEqual(
    JSON.parse(JSON.stringify(kernel.calls.filter(([name]) => wanted.has(name)))),
    [
      ["clearSelection"],
      ["columnRevision", "y"],
      ["inspectStreamingCapabilities", "{}", "[]"],
      ["annotationPreview", {}],
      ["convertAnnotationAnchor", {}, "Ratio"],
      ["inspectDocumentLayout", null, null, null],
      ["panelAt", 1, 2],
      ["dataAreaRect"],
      ["legendEntry", "a"],
      ["renderWarnings"],
      ["annotationIds"],
      ["selectAnnotation", "note"],
      ["readiness"],
      ["begin_column_upload", { id: "y", length: 4, encoding: "f32", maxChunkBytes: 1024 }],
    ],
  );
  assert.deepEqual(upload, [["push", 0, 3], ["commit", true], ["cancel"]]);
});

test("the shaders attribute reaches the kernel's create options and round-trips", async () => {
  // Absent: the basic set, which is the kernel's default.
  const plainKernel = makeKernel("shaders-default");
  plainKernel.shaderSet = () => plainKernel.shaderSetValue;
  const plain = await loadFacade({ createImpl: () => Promise.resolve(plainKernel) });
  const first = new plain.Element();
  assert.equal(first.shaders, "basic");
  connect(first);
  await first.ready;
  await waitForIdle(first);
  assert.equal(plain.state.createOptions.length, 1);
  assert.equal(plain.state.createOptions[0].shaders, "basic");
  assert.equal(typeof plain.state.createOptions[0].onProgress, "function");
  assert.equal(first.shaders, "basic");

  // `shaders="full"`: the chart is created on the full set.
  const fullKernel = makeKernel("shaders-full");
  fullKernel.shaderSet = () => fullKernel.shaderSetValue;
  const full = await loadFacade({ createImpl: () => Promise.resolve(fullKernel) });
  const second = new full.Element();
  second.setAttribute("shaders", "full");
  assert.equal(second.shaders, "full");
  connect(second);
  await second.ready;
  await waitForIdle(second);
  assert.equal(full.state.createOptions[0].shaders, "full");
  assert.equal(second.shaders, "full");
});

test("the shaders property upgrades a ready chart and refuses any other value", async () => {
  const kernel = makeKernel("shaders-upgrade");
  kernel.shaderSetValue = "basic";
  kernel.shaderSet = () => kernel.shaderSetValue;
  kernel.requireShaderSet = (value) => {
    kernel.calls.push(["require_shader_set", value]);
    if (value === "full") kernel.shaderSetValue = "full";
  };
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  assert.equal(element.shaders, "basic");

  for (const invalid of ["Full", "fast", "", null, undefined, 1]) {
    assert.throws(() => { element.shaders = invalid; }, /shaders must be "basic" or "full"/);
  }
  assert.equal(element.getAttribute("shaders"), null);
  assert.deepEqual(kernel.calls.filter(([name]) => name === "require_shader_set"), []);

  element.shaders = "full";
  assert.equal(element.getAttribute("shaders"), "full");
  assert.equal(element.shaders, "full");
  // A chart never goes back: asking for "basic" again leaves it on "full".
  element.shaders = "basic";
  assert.equal(element.shaders, "full");
  assert.deepEqual(
    kernel.calls.filter(([name]) => name === "require_shader_set"),
    [["require_shader_set", "full"], ["require_shader_set", "basic"]],
  );
});

test("an invalid shaders attribute fails ready with the kernel's error and creates nothing", async () => {
  const kernel = makeKernel("shaders-invalid");
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  element.setAttribute("shaders", "turbo");
  connect(element);
  await assert.rejects(element.ready, /shaders must be "basic" or "full", got "turbo"/);
  assert.equal(state.createCalls.length, 0);
});

test("the element snapshots compile status each frame, reports completion and forwards the waits", async () => {
  const kernel = makeKernel("pipeline-status");
  kernel.shaderSetValue = "basic";
  kernel.shaderSet = () => kernel.shaderSetValue;
  const counts = (total, ready, compiling) => ({ total, ready, compiling, failed: 0 });
  const statuses = [
    { screen: counts(1, 0, 1), all: counts(61, 4, 57), frame_complete: false },
    { screen: counts(1, 1, 0), all: counts(61, 30, 31), frame_complete: true },
    { screen: counts(1, 1, 0), all: counts(61, 61, 0), frame_complete: true },
  ];
  let next = 0;
  kernel.pipelineStatus = () => statuses[Math.min(next, statuses.length - 1)];
  kernel.pipelineFailures = () => [{ label: "x", kind: "validation", message: "bad" }];
  kernel.seriesReady = async () => { kernel.calls.push(["series_ready"]); };
  kernel.pipelinesReady = async () => { kernel.calls.push(["pipelines_ready"]); };
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  assert.equal(element.pipelineStatus(), null, "no snapshot before the chart is ready");
  const stages = [];
  element.addEventListener("figgy-init-progress", ({ detail }) => {
    if (detail.scope === "renderer.pipelines") stages.push(detail.stage);
  });
  connect(element);
  await element.ready;
  await waitForIdle(element);

  runFacadeFrame(state);
  assert.equal(element.pipelineStatus().screen.compiling, 1);
  assert.deepEqual(stages, []);
  next = 1;
  runFacadeFrame(state);
  assert.deepEqual(stages, ["screen complete"]);
  next = 2;
  runFacadeFrame(state);
  runFacadeFrame(state);
  assert.deepEqual(stages, ["screen complete", "all complete"], "each reported once");
  assert.equal(element.pipelineStatus().all.ready, 61);

  // The chart moved to the full set by itself: the property follows. (The
  // picker prewarm the finished compiles started holds the chart first.)
  await waitForIdle(element);
  kernel.shaderSetValue = "full";
  runFacadeFrame(state);
  assert.equal(element.shaders, "full");

  assert.deepEqual(element.pipelineFailures(), [{ label: "x", kind: "validation", message: "bad" }]);
  await element.seriesReady();
  await element.pipelinesReady();
  assert.deepEqual(
    kernel.calls.filter(([name]) => name === "series_ready" || name === "pipelines_ready"),
    [["series_ready"], ["pipelines_ready"]],
  );
});

test("selectionDetails holds the operation gate and stepSelection forwards (#468)", async () => {
  const details = deferred();
  const kernel = makeKernel("selection-468");
  kernel.selectionDetails = () => {
    kernel.calls.push(["selection_details"]);
    return details.promise;
  };
  kernel.stepSelection = (dx, dy) => {
    kernel.calls.push(["step_selection", dx, dy]);
    return true;
  };
  const { Element, state } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  assert.equal(element.stepSelection(1, 0), true);
  const pending = element.selectionDetails();
  assert.equal(element.busy, true, "the read holds the operation gate");
  kernel.calls.length = 0;
  for (const callback of [...state.rafs.values()]) callback(0);
  await flushTasks();
  assert.deepEqual(
    kernel.calls.filter(([name]) => name === "frame"),
    [],
    "frame must not run while the read awaits its readbacks",
  );
  assert.throws(() => element.stepSelection(1, 0), /busy/);
  element.canvas.emit("pointerdown", { pointerId: 1, clientX: 10, clientY: 20 });
  assert.deepEqual(kernel.calls.filter(([name]) => name === "press"), []);
  details.resolve({ series_id: "s" });
  assert.deepEqual(plain(await pending), { series_id: "s" });
  assert.equal(element.busy, false);
});

test("a resize while a monotonic chart is busy waits for the settle (#468)", async () => {
  const exported = deferred();
  const kernel = makeKernel("monotonic-busy-468", { monotonicGroups: ["daq"] });
  kernel.exportPngMonotonic = () => exported.promise;
  kernel.resizeMonotonic = (width, height) => kernel.calls.push(["resize_monotonic", width, height]);
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  const resizes = [];
  element.addEventListener("figgy-resize", (event) => resizes.push(event.detail));
  const before = [element.canvas.width, element.canvas.height];
  const png = element.exportPngMonotonic(2, []);
  element.setRect(320, 200);
  element.resize();
  assert.deepEqual([element.canvas.width, element.canvas.height], before,
    "the canvas keeps the kernel's size while busy");
  assert.deepEqual(resizes, [], "nothing is dispatched while busy");
  exported.resolve(new Uint8Array([1]));
  await png;
  assert.deepEqual([element.canvas.width, element.canvas.height], before);
  assert.deepEqual(JSON.parse(JSON.stringify(resizes)), [{
    width: 320, height: 200, cssWidth: 320, cssHeight: 200, devicePixelRatio: 1, monotonic: true,
  }]);
  assert.equal(kernel.calls.filter(([name]) => name === "resize").length, 0);
});

test("the upload and transaction wrappers forward free() (#468)", async () => {
  const kernel = makeKernel("free-468");
  const freed = [];
  kernel.beginColumnUpload = () => ({ free: () => freed.push("upload") });
  kernel.beginColumnsTransaction = () => ({ free: () => freed.push("transaction") });
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);

  element.beginColumnUpload({ id: "y", length: 4, encoding: "f32", maxChunkBytes: 1024 }).free();
  element.beginColumnsTransaction(1024).free();
  assert.deepEqual(freed, ["upload", "transaction"]);
});

test("the element forwards what hosts reached through element.kernel (#499)", async () => {
  const exported = deferred();
  const kernel = makeKernel("forward-499", { exportImpl: () => exported.promise });
  const json = {
    annotations: [{ id: "a" }],
    decorationBounds: { x: 1 },
    annotationWarnings: [],
    pointerToAnchor: { Data: [1, 2] },
    setCategoricalDocument: { report: "categorical" },
    setBoxplotDocument: { report: "boxplot" },
    setRadarDocument: { report: "radar" },
  };
  const values = {
    addAnnotation: "n", hitAnnotation: undefined, annotationHandle: "Right",
    annotationVertex: undefined, addCornerNote: "annotation-1", selectedAnnotation: undefined,
    dragAnnotation: true, zoomView: true, pressFeynman: true, pressRangeLink: true,
    pressEnergyLabel: true, setLinkExitOffset: true, removeTriangles: true, removeTree: true,
    removeRowSet: true, selectedRows: new Uint32Array([4, 2]),
  };
  const names = [
    "annotations", "addAnnotation", "setAnnotation", "removeAnnotation", "dragAnnotation",
    "hitAnnotation", "annotationHandle", "annotationVertex", "addCornerNote",
    "selectAnnotation", "selectedAnnotation", "setAnnotationsVisible",
    "annotationWarnings", "pointerToAnchor", "setCategoricalDocument",
    "setBoxplotDocument", "setRadarDocument", "registerRecord", "registerRagged",
    "registerTriangles", "removeTriangles", "registerTree", "removeTree",
    "setSnapModifier", "decorationBounds",
    "autoFitSubplot", "zoomView", "pressFeynman", "pressRangeLink",
    "pressEnergyLabel", "setLinkExitOffset", "upsertRowSet", "removeRowSet",
    "selectedRows",
  ];
  for (const name of names) {
    kernel[name] = (...args) => {
      kernel.calls.push([name, ...args]);
      return name in json ? json[name] : values[name];
    };
  }
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  kernel.calls.length = 0;

  const fields = { median: new Float64Array([1]) };
  const values64 = new Float64Array([1, 2]);
  const offsets = new Float64Array([0, 2]);
  const indices = new Uint32Array([0, 1, 2]);
  assert.deepEqual(plain(element.annotations()), [{ id: "a" }]);
  assert.equal(element.addAnnotation({ id: "n" }), "n");
  element.setAnnotation("n", { id: "m" });
  element.removeAnnotation("m");
  assert.equal(element.dragAnnotation("a", 2, 3), true);
  assert.equal(element.hitAnnotation(4, 5), null);
  assert.equal(element.annotationHandle("a", 1, 2), "Right");
  assert.equal(element.annotationVertex("a", 1, 2), null);
  assert.equal(element.addCornerNote({ segments: [] }, "TopLeft"), "annotation-1");
  element.selectAnnotation(null);
  assert.equal(element.selectedAnnotation(), null);
  element.setAnnotationsVisible(false);
  assert.deepEqual(plain(element.annotationWarnings()), []);
  assert.deepEqual(plain(element.pointerToAnchor(1, 2, "Data")), { Data: [1, 2] });
  assert.deepEqual(plain(element.setCategoricalDocument({ kind: "c" })), { report: "categorical" });
  assert.deepEqual(
    plain(element.setBoxplotDocument({ kind: "b" }, { refuse: "any" })),
    { report: "boxplot" },
  );
  assert.deepEqual(plain(element.setRadarDocument({ kind: "r" })), { report: "radar" });
  element.registerRecord("r", fields);
  element.registerRagged("g", values64, offsets);
  element.registerTriangles("t", indices);
  assert.equal(element.removeTriangles("t"), true);
  const parents = new Uint32Array([0xffffffff, 0, 0]);
  element.registerTree("p", parents);
  assert.equal(element.removeTree("p"), true);
  element.setSnapModifier(true);
  assert.deepEqual(plain(element.decorationBounds("title")), { x: 1 });
  element.autoFitSubplot(1, "y", ["a"], 0.05);
  assert.equal(element.zoomView(2), true);
  assert.equal(element.pressFeynman("d", "vertex", 1), true);
  assert.equal(element.pressRangeLink("l", 0, 40), true);
  assert.equal(element.pressEnergyLabel("e", "level", 2), true);
  assert.equal(element.setLinkExitOffset("l", 0, null), true);
  const rows = new Uint32Array([3, 1]);
  element.upsertRowSet("rs", rows);
  assert.deepEqual([...element.selectedRows("s")], [4, 2]);
  assert.equal(element.removeRowSet("rs"), true);
  const calls = kernel.calls.filter(([name]) => names.includes(name));
  assert.deepEqual(plain(calls), [
    ["annotations"],
    ["addAnnotation", { id: "n" }],
    ["setAnnotation", "n", { id: "m" }],
    ["removeAnnotation", "m"],
    ["dragAnnotation", "a", 2, 3, null],
    ["hitAnnotation", 4, 5],
    ["annotationHandle", "a", 1, 2],
    ["annotationVertex", "a", 1, 2],
    ["addCornerNote", { segments: [] }, "TopLeft"],
    ["selectAnnotation", null],
    ["selectedAnnotation"],
    ["setAnnotationsVisible", false],
    ["annotationWarnings"],
    ["pointerToAnchor", 1, 2, "Data"],
    ["setCategoricalDocument", { kind: "c" }, null],
    ["setBoxplotDocument", { kind: "b" }, { refuse: "any" }],
    ["setRadarDocument", { kind: "r" }, null],
    ["registerRecord", "r", { median: { 0: 1 } }],
    ["registerRagged", "g", { 0: 1, 1: 2 }, { 0: 0, 1: 2 }],
    ["registerTriangles", "t", { 0: 0, 1: 1, 2: 2 }],
    ["removeTriangles", "t"],
    ["registerTree", "p", { 0: 0xffffffff, 1: 0, 2: 0 }],
    ["removeTree", "p"],
    ["setSnapModifier", true],
    ["decorationBounds", "title"],
    ["autoFitSubplot", 1, "y", ["a"], 0.05],
    ["zoomView", 2],
    ["pressFeynman", "d", "vertex", 1, null],
    ["pressRangeLink", "l", 0, 40],
    ["pressEnergyLabel", "e", "level", 2],
    ["setLinkExitOffset", "l", 0, null],
    ["upsertRowSet", "rs", { 0: 3, 1: 1 }],
    ["selectedRows", "s"],
    ["removeRowSet", "rs"],
  ]);
  // Typed arrays reach the kernel as they were passed, not copied.
  assert.equal(calls.find(([name]) => name === "registerRecord")[2], fields);
  assert.equal(calls.find(([name]) => name === "registerRagged")[2], values64);
  assert.equal(calls.find(([name]) => name === "registerTriangles")[2], indices);
  assert.equal(calls.find(([name]) => name === "upsertRowSet")[2], rows);
  assert.equal(calls.find(([name]) => name === "registerTree")[2], parents);
  // Objects only: JSON text is refused before the kernel is called.
  kernel.calls.length = 0;
  for (const call of [
    () => element.addAnnotation('{"id":"n"}'),
    () => element.setAnnotation("a", "{}"),
    () => element.setRadarDocument("{}"),
    () => element.setCategoricalDocument({}, '{"refuse":"any"}'),
  ]) {
    assert.throws(call, (error) => error.name === "TypeError" && error.code === "invalid_argument");
  }
  assert.deepEqual(kernel.calls, []);

  // Every call waits behind the element's busy gate.
  const pending = element.exportPng(1);
  assert.equal(element.busy, true);
  for (const name of names) {
    assert.throws(
      () => element[name](...(name === "setSnapModifier" ? [true] : [0, 0, 0])),
      (error) => error.code === "busy" && /busy/.test(error.message),
      `${name} must refuse while the chart is busy`,
    );
  }
  exported.resolve(new Uint8Array([1]));
  await pending;
});

test("the element drives the snap modifier from Alt on pointer events (#499)", async () => {
  const kernel = makeKernel("snap-499");
  kernel.setSnapModifier = (held) => kernel.calls.push(["snap", held]);
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  kernel.calls.length = 0;

  const relevant = () => kernel.calls.filter(([name]) => ["snap", "press", "move"].includes(name));
  element.canvas.emit("pointerdown", { pointerId: 1, clientX: 10, clientY: 20, altKey: true });
  element.canvas.emit("pointermove", { pointerId: 1, clientX: 12, clientY: 20, altKey: false });
  assert.deepEqual(relevant().map(([name, value]) => [name, name === "snap" ? value : "-"]), [
    ["snap", true],
    ["press", "-"],
    ["snap", false],
    ["move", "-"],
  ]);
  // A host that holds the modifier keeps it held whatever the key says.
  kernel.calls.length = 0;
  element.setSnapModifier(true);
  element.canvas.emit("pointermove", { pointerId: 1, clientX: 14, clientY: 20, altKey: false });
  element.setSnapModifier(false);
  element.canvas.emit("pointermove", { pointerId: 1, clientX: 16, clientY: 20, altKey: false });
  assert.deepEqual(
    relevant().filter(([name]) => name === "snap").map(([, held]) => held),
    [true, true, false, false],
  );
  assert.throws(
    () => element.setSnapModifier("yes"),
    (error) => error.name === "TypeError" && error.code === "invalid_argument",
  );
});

test("the element's own errors carry a snake_case code (#499)", async () => {
  const kernel = makeKernel("codes-499");
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  assert.throws(() => element.kernel, (error) => error.code === "not_ready");
  connect(element);
  const ready = element.ready;
  disconnect(element);
  await assert.rejects(
    ready,
    (error) => error.name === "AbortError" && error.code === "aborted",
  );
  for (const call of [
    () => element.setPoolAutoGrowth("on"),
    () => element.inspectColumnAdmission({}),
  ]) {
    assert.throws(call, (error) => typeof error.code === "string" && /^[a-z]+(_[a-z0-9]+)*$/.test(error.code));
  }
});

test("the element takes option objects and keeps text only for the document forms (#499)", async () => {
  const kernel = makeKernel("options-499");
  const names = [
    "setClearColor", "setSubplotArea", "configureStreaming", "getConfigJson", "setConfigJson",
    "getSeriesJson", "setSeriesJson", "applyAxisPreset", "applyColorCycle", "setBackground",
    "applyPublication3d",
  ];
  for (const name of names) {
    kernel[name] = (...args) => {
      kernel.calls.push([name, ...args]);
      return name.startsWith("get") ? `{"from":"${name}"}` : undefined;
    };
  }
  const { Element } = await loadFacade({ createImpl: () => Promise.resolve(kernel) });
  const element = new Element();
  connect(element);
  await element.ready;
  await waitForIdle(element);
  kernel.calls.length = 0;

  const color = { r: 0.1, g: 0.2, b: 0.3, a: 1 };
  const area = { x: 10, y: 20, width: 300, height: 200 };
  const limits = {
    maxActiveCharts: 1, maxInFlightChunks: 2, maxColumnsPerChunk: 3,
    maxChunkInputBytes: 4096, maxInFlightGpuBytes: 8192,
  };
  element.setClearColor(color);
  element.setSubplotArea(0, area);
  element.configureStreaming(limits);
  assert.equal(element.getConfigJson(), '{"from":"getConfigJson"}');
  element.setConfigJson('{"version":1}');
  assert.equal(element.getSeriesJson(), '{"from":"getSeriesJson"}');
  element.setSeriesJson("[]");
  element.applyAxisPreset("OpenOutward");
  element.applyColorCycle("Tableau10");
  element.setBackground(null);
  element.applyPublication3d();
  const calls = kernel.calls.filter(([name]) => names.includes(name));
  assert.deepEqual(plain(calls), [
    ["setClearColor", color],
    ["setSubplotArea", 0, area],
    ["configureStreaming", limits],
    ["getConfigJson"],
    ["setConfigJson", '{"version":1}'],
    ["getSeriesJson"],
    ["setSeriesJson", "[]"],
    ["applyAxisPreset", "OpenOutward"],
    ["applyColorCycle", "Tableau10"],
    ["setBackground", null],
    ["applyPublication3d"],
  ]);
  assert.equal(calls[0][1], color, "the colour object is passed as it is");

  // The positional forms are gone, and the text forms take only text.
  kernel.calls.length = 0;
  for (const call of [
    () => element.setClearColor("{}"),
    () => element.setSubplotArea(0, "{}"),
    () => element.configureStreaming("{}"),
    () => element.setConfigJson({ version: 1 }),
    () => element.setSeriesJson([]),
  ]) {
    assert.throws(call, (error) => error.name === "TypeError" && error.code === "invalid_argument");
  }
  assert.deepEqual(kernel.calls, []);
  assert.equal(typeof element.addLineSeries, "undefined");
  assert.equal(typeof element.annotationIndex, "undefined");
});

test("a streaming wait holds the page and every other call refuses with page_busy (#722)", async () => {
  const cancel = deferred();
  const kernel = makeKernel("held", { cancelImpl: () => cancel.promise });
  const other = makeKernel("other");
  const kernels = [kernel, other];
  const { Page } = await loadFacade({ createImpl: () => Promise.resolve(kernels.shift()) });
  const page = await Page.create({});
  await page.raw.addChart("held", new FakeCanvas());
  await page.raw.addChart("other", new FakeCanvas());
  const held = page.chart("held");
  const elsewhere = page.chart("other");

  const waiting = held._cancelStreamingAndWait();
  await flushTasks();
  assert.equal(page.busy, true);
  for (const call of [
    () => elsewhere.pickPoint(1, 2, 4),
    () => elsewhere.exportPng(1),
    () => page.shaderSet(),
    () => held._cancelStreamingAndWait(),
  ]) {
    assert.throws(call, (error) => error?.code === "page_busy");
  }

  cancel.resolve();
  await waiting;
  assert.equal(page.busy, false);
  await elsewhere.pickPoint(1, 2, 4);
});

test("a radial chart's object forwards its calls by id and awaits its picks off the page (#722)", async () => {
  const { Page } = await loadFacade({ createImpl: () => Promise.resolve(makeKernel("unused")) });
  const page = await Page.create({});
  const canvas = new FakeCanvas();
  await page.addRadialChart("r", canvas, "radial", { slices: [] }, 480, 360);
  const calls = page.raw.radialCalls;
  assert.deepEqual(calls.splice(0), [
    ["prewarm", undefined],
    ["addRadialChart", "r", canvas, "radial", { slices: [] }, 480, 360],
  ]);
  const radial = page.radial("r");
  assert.deepEqual(plain(radial.getDocument()), { slices: [] });
  assert.deepEqual(calls.splice(0), [["radialGetDocument", "r"]]);
  assert.deepEqual(plain(await radial.pick(3, 4, true)), { ring: 0, index: 1 });
  assert.deepEqual(calls.splice(0), [
    ["_radialHit", "r", 3, 4],
    ["wait", 3, 4],
    ["radialPick", "r", [3, 4], true],
  ]);
  assert.equal(await radial.hover(undefined, undefined, 0.05), true);
  assert.deepEqual(calls.splice(0), [["radialHover", "r", undefined, 0.05]]);
  assert.equal(radial.notACall, undefined);
  page.busy = true;
  assert.throws(() => radial.getDocument(), (error) => error?.code === "page_busy");
  page.busy = false;
});

test("a map chart fetches its archive's ranges once each and forwards its calls by id (#699)", async () => {
  const { Page } = await loadFacade({ createImpl: () => Promise.resolve(makeKernel("unused")) });
  const page = await Page.create({});
  const fetched = [];
  const source = {
    async fetchRange(offset, length) {
      fetched.push([offset, length]);
      return new Uint8Array(length);
    },
  };
  await page.addMapArchive("world", source, { keepTiles: true });
  const canvas = new FakeCanvas();
  await page.addMapChart("m", canvas, "world", { layers: [] }, 480, 360);
  await flushTasks();
  // The head, the shared leaf directory once, each payload, and only then
  // the metadata, which draws nothing.
  assert.deepEqual(fetched, [[0, 16384], [500, 40], [600, 8], [608, 8], [100, 20]]);
  const calls = page.raw.mapCalls;
  assert.deepEqual(calls.splice(0, 2), [
    ["_addMapArchive", "world", 16384, true],
    ["_addMapChart", "m", "world", { layers: [] }, 480, 360],
  ]);
  const supplied = calls.filter((c) => c[0] === "_mapSupply");
  assert.deepEqual(supplied, [
    ["_mapSupply", "m", 1, 0, 0, 0, 500, 40],
    ["_mapSupply", "m", 1, 0, 0, 1, 600, 8],
    ["_mapSupply", "m", 1, 1, 0, 1, 608, 8],
  ]);
  assert.deepEqual(calls.slice(-2), [["_mapFrame", "m"], ["_mapSupplyMetadata", "world", 20]]);
  calls.splice(0);
  const map = page.map("m");
  assert.deepEqual(plain(map.camera()), { lon: 1, lat: 2, zoom: 3 });
  assert.deepEqual(calls.splice(0), [["mapCamera", "m"]]);
  // Nothing pending: planned, then drawn (an unchanged view prepares once:
  // the second call reuses the frame).
  await map.frame();
  assert.deepEqual(calls.splice(0), [["_mapPlan", "m"], ["_mapFrame", "m"]]);
  await assert.rejects(
    page.addMapChart("n", canvas, "nowhere", { layers: [] }, 480, 360),
    (error) => error?.code === "unknown_archive",
  );
  assert.equal(page.removeMapArchive("world"), true);
});

// A map page whose wasm side is a small model: each chart's view needs
// tiles at `ranges` (offset, length); a tile is pending until its range is
// handed in, and `_mapRequests` names the pending ones of the last frame.
async function modelMapPage(views, metadataLength = 0) {
  const { Page } = await loadFacade({ createImpl: () => Promise.resolve(makeKernel("unused")) });
  const page = await Page.create({});
  const raw = page.raw;
  const supplied = new Set();
  const lastPending = new Map();
  const view = new Map();
  raw._addMapArchive = () => [100, metadataLength];
  raw._mapSupplyMetadata = (id, bytes) => model.events.push(["metadata", id, bytes.length]);
  raw._mapHit = (id, x, y) => ({
    point: [x, y],
    freed: false,
    async wait() { model.events.push(["hit", id, x, y]); },
    free() { this.freed = true; model.events.push(["free", id]); },
  });
  raw.mapHover = (id, hit) => {
    model.events.push(["hover", id, ...hit.point]);
    return { layer: 0, feature: 7 };
  };
  raw._addMapChart = (id) => view.set(id, views[id]);
  raw._mapArchiveOf = () => "world";
  raw._mapPlan = (id) => {
    if (!view.has(id)) throw Object.assign(new Error("no chart"), { code: "unknown_chart" });
    const pending = view.get(id).filter(([offset]) => !supplied.has(offset));
    lastPending.set(id, pending);
    return pending.length;
  };
  // A drawn frame: planned, then drawn with what it still lacks.
  raw._mapFrame = (id) => {
    const pending = raw._mapPlan(id);
    model.drawn.push([id, pending]);
    return pending;
  };
  raw._mapRequests = (id) => {
    const out = [];
    for (const [offset, length] of lastPending.get(id) ?? []) {
      if (!supplied.has(offset)) out.push(1, offset, 0, 1, offset, length);
    }
    return new Float64Array(out);
  };
  raw._mapSupply = (id, z, x, y, kind, offset) => supplied.add(offset);
  const model = {
    page, view, supplied, fetched: [], fetches: new Map(), fail: new Set(), events: [],
    drawn: [], instant: false,
  };
  // Each fetch waits until the test settles it, or, with `model.instant`,
  // answers at once (an async source holding the bytes).
  const source = {
    fetchRange(offset, length) {
      model.fetched.push(offset);
      const wait = deferred();
      model.fetches.set(offset, wait);
      if (model.instant) wait.resolve();
      return wait.promise.then(() => {
        if (model.fail.has(offset)) {
          throw Object.assign(new Error(`range ${offset} failed`), { code: "map_fetch" });
        }
        return new Uint8Array(length);
      });
    },
  };
  // The head comes back at once.
  const head = source.fetchRange;
  source.fetchRange = (offset, length) =>
    offset === 0 ? Promise.resolve(new Uint8Array(length)) : head(offset, length);
  await page.addMapArchive("world", source);
  model.settle = async (offsets) => {
    for (const offset of offsets) model.fetches.get(offset).resolve();
    await flushTasks();
  };
  return model;
}

test("frames asked for while a map chart's tiles are on their way fetch each range once (#699)", async () => {
  const model = await modelMapPage({ m: [[1000, 10], [2000, 10]] });
  const { page } = model;
  const adding = page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360);
  await flushTasks();
  assert.deepEqual(model.fetched, [1000, 2000]);
  // A pan, say, asks for frames while both ranges are still in flight:
  // each draws now and joins the running load instead of fetching again.
  const map = page.map("m");
  const frames = [map.frame(), map.frame(), map.frame()];
  await flushTasks();
  assert.deepEqual(model.fetched, [1000, 2000]);
  // The view moves on to a third tile before the fetches come back: the
  // load goes round again for it.
  model.view.set("m", [[1000, 10], [2000, 10], [3000, 10]]);
  frames.push(map.frame());
  await model.settle([1000, 2000]);
  assert.deepEqual(model.fetched, [1000, 2000, 3000]);
  await model.settle([3000]);
  await Promise.all([adding, ...frames]);
  assert.deepEqual([...model.supplied].sort(), [1000, 2000, 3000]);
  assert.equal(page.raw._mapFrame("m"), 0);
});

test("map tiles that come at once are drawn in one frame (#699)", async () => {
  const model = await modelMapPage({ m: [[1000, 10], [2000, 10]] });
  const { page } = model;
  model.instant = true;
  await page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360);
  // No frame with fallback tiles: the view is drawn once, complete.
  assert.deepEqual(model.drawn, [["m", 0]]);
  // A new view whose tiles come at once: again one frame.
  model.view.set("m", [[1000, 10], [3000, 10]]);
  model.drawn.splice(0);
  await page.map("m").frame();
  assert.deepEqual(model.drawn, [["m", 0]]);
  assert.deepEqual(model.fetched, [1000, 2000, 3000]);
});

test("map tiles on their way show the fallback before the page's next task (#699)", async () => {
  const model = await modelMapPage({ m: [[1000, 10], [2000, 10]] });
  const { page } = model;
  model.instant = true;
  await page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360);
  model.instant = false;
  model.drawn.splice(0);
  // A slow fetch: the frame with fallback tiles is drawn within the
  // call's own task (microtasks only), so it shows at the same rendering
  // opportunity as a frame drawn at the call.
  model.view.set("m", [[1000, 10], [3000, 10]]);
  const framing = page.map("m").frame();
  const atNextTask = await new Promise((resolve) => setTimeout(() => resolve([...model.drawn]), 0));
  assert.deepEqual(atNextTask, [["m", 1]]);
  await model.settle([3000]);
  await framing;
  assert.deepEqual(model.drawn, [["m", 1], ["m", 0]]);
});

test("map charts on one archive share a range fetch in flight (#699)", async () => {
  const model = await modelMapPage({ m: [[1000, 10], [2000, 10]], n: [[2000, 10], [3000, 10]] });
  const { page } = model;
  const m = page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360);
  const n = page.addMapChart("n", new FakeCanvas(), "world", { layers: [] }, 480, 360);
  await flushTasks();
  assert.deepEqual(model.fetched, [1000, 2000, 3000]);
  await model.settle([1000, 2000, 3000]);
  await Promise.all([m, n]);
  assert.deepEqual(model.fetched, [1000, 2000, 3000]);
  assert.equal(page.raw._mapFrame("m") + page.raw._mapFrame("n"), 0);
});

test("a failed map range fetch rejects the frame once and leaves no unhandled rejection (#699)", async () => {
  const model = await modelMapPage({ m: [[1000, 10], [2000, 10], [3000, 10]] });
  const { page } = model;
  const unhandled = [];
  const onUnhandled = (reason) => unhandled.push(reason);
  process.on("unhandledRejection", onUnhandled);
  try {
    model.fail.add(1000);
    model.fail.add(3000);
    const adding = assert.rejects(
      page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360),
      (error) => error?.code === "map_fetch",
    );
    await flushTasks();
    await model.settle([1000, 2000, 3000]);
    await adding;
    await flushTasks();
    assert.deepEqual(unhandled, []);
    // The range that came was handed in; the next frame fetches the two
    // that failed, and recovers.
    assert.deepEqual([...model.supplied], [2000]);
    model.fail.clear();
    const again = page.map("m").frame();
    await flushTasks();
    await model.settle([1000, 3000]);
    await again;
    assert.equal(page.raw._mapFrame("m"), 0);
    assert.deepEqual(unhandled, []);
  } finally {
    process.off("unhandledRejection", onUnhandled);
  }
});

test("a map archive's metadata is fetched after the first view, and hover waits for it (#699)", async () => {
  const model = await modelMapPage({ m: [[1000, 10], [2000, 10]] }, 50);
  const { page } = model;
  // Adding the archive fetches only its head.
  assert.deepEqual(model.fetched, []);
  const adding = page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360);
  await flushTasks();
  // The view's tiles go first, alone on the connection.
  assert.deepEqual(model.fetched, [1000, 2000]);
  await model.settle([1000, 2000]);
  await adding;
  assert.deepEqual(model.fetched, [1000, 2000, 100]);
  // A hover before the metadata is in picks now and reports once it came.
  let hovered = null;
  const hover = page.map("m").hover(3, 4).then((feature) => { hovered = feature; });
  await flushTasks();
  assert.deepEqual(model.events, [["hit", "m", 3, 4]]);
  assert.equal(hovered, null);
  await model.settle([100]);
  await hover;
  assert.deepEqual(model.events, [["hit", "m", 3, 4], ["metadata", "world", 50], ["hover", "m", 3, 4]]);
  assert.deepEqual(plain(hovered), { layer: 0, feature: 7 });
  // Once in, the metadata is not fetched again.
  model.events.splice(0);
  await page.map("m").hover(5, 6);
  assert.deepEqual(model.fetched, [1000, 2000, 100]);
  assert.deepEqual(model.events, [["hit", "m", 5, 6], ["hover", "m", 5, 6]]);
});

test("a failed map metadata fetch rejects the hover waiting for it and is fetched again (#699)", async () => {
  const model = await modelMapPage({ m: [[1000, 10]] }, 50);
  const { page } = model;
  const unhandled = [];
  const onUnhandled = (reason) => unhandled.push(reason);
  process.on("unhandledRejection", onUnhandled);
  try {
    model.fail.add(100);
    const adding = page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360);
    await flushTasks();
    await model.settle([1000]);
    await adding;
    // Nothing waits for the metadata yet: its failure is not unhandled.
    await model.settle([100]);
    await flushTasks();
    assert.deepEqual(unhandled, []);
    // The next hover fetches it again; a failure rejects that hover and
    // frees its pick.
    const failing = assert.rejects(page.map("m").hover(1, 1), (error) => error?.code === "map_fetch");
    await flushTasks();
    assert.deepEqual(model.fetched, [1000, 100, 100]);
    await model.settle([100]);
    await failing;
    assert.deepEqual(model.events, [["hit", "m", 1, 1], ["free", "m"]]);
    model.fail.clear();
    model.events.splice(0);
    const hover = page.map("m").hover(2, 2);
    await flushTasks();
    await model.settle([100]);
    await hover;
    assert.deepEqual(model.events, [["hit", "m", 2, 2], ["metadata", "world", 50], ["hover", "m", 2, 2]]);
    assert.deepEqual(unhandled, []);
  } finally {
    process.off("unhandledRejection", onUnhandled);
  }
});

test("map metadata that arrives after its archive was removed is dropped (#699)", async () => {
  const model = await modelMapPage({ m: [[1000, 10]] }, 50);
  const { page } = model;
  const adding = page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360);
  await flushTasks();
  await model.settle([1000]);
  await adding;
  assert.deepEqual(model.fetched, [1000, 100]);
  page.raw.removeChart("m");
  model.view.delete("m");
  page.raw.removeMapArchive = () => true;
  assert.equal(page.removeMapArchive("world"), true);
  await model.settle([100]);
  assert.deepEqual(model.events, []);
});

test("a { url } map archive fetches tile ranges outside the HTTP cache, the head and metadata in it (#699)", async () => {
  const { Page, state } = await loadFacade({ createImpl: () => Promise.resolve(makeKernel("unused")) });
  const page = await Page.create({});
  const requests = [];
  state.fetch = async (url, init) => {
    requests.push([url, init.headers.Range, init.cache ?? "default"]);
    const [start, end] = init.headers.Range.slice(6).split("-").map(Number);
    return {
      ok: true,
      status: 206,
      arrayBuffer: async () => new ArrayBuffer(end - start + 1),
    };
  };
  await page.addMapArchive("world", { url: "/tiles/world.pmtiles" });
  await page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360);
  await flushTasks();
  assert.deepEqual(requests, [
    ["/tiles/world.pmtiles", "bytes=0-16383", "default"],
    ["/tiles/world.pmtiles", "bytes=500-539", "no-store"],
    ["/tiles/world.pmtiles", "bytes=600-607", "no-store"],
    ["/tiles/world.pmtiles", "bytes=608-615", "no-store"],
    ["/tiles/world.pmtiles", "bytes=100-119", "default"],
  ]);
});

test("map calls are refused with feature_disabled on a build without the map feature (#699)", async () => {
  const { Page } = await loadFacade({ createImpl: () => Promise.resolve(makeKernel("unused")) });
  const page = await Page.create({});
  // A wasm page built without `map` has none of the map calls.
  page.raw._addMapArchive = undefined;
  const disabled = (error) => error?.code === "feature_disabled";
  await assert.rejects(
    page.addMapArchive("world", { fetchRange: async () => new Uint8Array(0) }),
    disabled,
  );
  await assert.rejects(
    page.addMapChart("m", new FakeCanvas(), "world", { layers: [] }, 480, 360),
    disabled,
  );
  assert.throws(() => page.map("m"), disabled);
  assert.throws(() => page.removeMapArchive("world"), disabled);
});

test("bio calls forward one options object, or are refused with feature_disabled (#946)", async () => {
  const { Page } = await loadFacade({ createImpl: () => Promise.resolve(makeKernel("unused")) });
  const page = await Page.create({});
  await page.raw.addChart("bio", new FakeCanvas());
  const disabled = (error) => error?.code === "feature_disabled";
  // A wasm page built without `bio` has none of the calls.
  assert.throws(() => page.chart("bio").setVolcano({ fold: 1, log_p: 2 }), disabled);
  assert.throws(() => page.chart("bio").setSequenceLogo({ letters: [] }), disabled);
  // The page call is refused the same way, not with a bare TypeError.
  assert.throws(() => page.setVolcano("bio", { fold: 1, log_p: 2 }), disabled);
  const calls = [];
  page.raw.setVolcano = (id, options) => { calls.push([id, options]); };
  page.chart("bio").setVolcano({ fold: 1, log_p: 2 });
  page.setVolcano("bio", { fold: 3, log_p: 4 });
  assert.deepEqual(calls, [["bio", { fold: 1, log_p: 2 }], ["bio", { fold: 3, log_p: 4 }]]);
  // With `bio` but without a call's other feature, the refusal names it.
  assert.throws(
    () => page.chart("bio").setSequenceLogo({ letters: [] }),
    (error) => disabled(error) && /`bar` and `sequence`/.test(error.message),
  );
  assert.throws(
    () => page.setManhattan("bio", {}),
    (error) => disabled(error) && /`genomic`/.test(error.message),
  );
  assert.throws(
    () => page.chart("bio").setVolcano('{"fold":1}'),
    (error) => error?.code === "invalid_argument",
  );
});

// Shared by every bench page: the data a case draws and the result
// protocol the runner reads. A page for another library (Plotly.js,
// ChartGPU, ...) imports this, builds the same data with `makeData`,
// and reports through `report` with the same keys, so the runner and
// its tables take it unchanged.

// The case the runner asked for: `?n=50000000&dtype=f64&variant=after`.
export function params() {
  const q = new URLSearchParams(location.search);
  return {
    n: Number(q.get("n") || 1e6),
    dtype: q.get("dtype") === "f32" ? "f32" : "f64",
    variant: q.get("variant") || "",
    frames: Number(q.get("frames") || 40),
    // `draw=0`: upload only, no chart (a software adapter draws a large
    // column for minutes).
    draw: q.get("draw") !== "0",
  };
}

// `canvas=WxH`: the chart's size in CSS px (default 1200x700, device
// pixel ratio 1), applied before the library sees the element, to tell
// fragment-bound from vertex-bound frames.
export function sizeChart(el) {
  const m = /^(\d+)x(\d+)$/.exec(new URLSearchParams(location.search).get("canvas") || "");
  if (!m) return;
  const [w, h] = [Number(m[1]), Number(m[2])];
  el.style.width = `${w}px`; el.style.height = `${h}px`;
  if (el instanceof HTMLCanvasElement) { el.width = w; el.height = h; }
}

// x: seconds from 1.7e9 at 1 ms steps (an f64 time axis whose steps an
// f32 cannot hold); y: a slow sine with deterministic noise. Built
// before any timer starts.
export function makeData(n, dtype) {
  const Array = dtype === "f32" ? Float32Array : Float64Array;
  const x = new Array(n);
  const y = new Array(n);
  const t0 = dtype === "f32" ? 0 : 1.7e9;
  let seed = 12345;
  for (let i = 0; i < n; i++) {
    seed = (seed * 1103515245 + 12345) >>> 0;
    x[i] = t0 + i * 1e-3;
    y[i] = Math.sin(i * 2e-6) + (seed / 4294967296 - 0.5) * 0.2;
  }
  return { x, y, xMin: t0, xMax: t0 + (n - 1) * 1e-3, yMin: -1.1, yMax: 1.1 };
}

// The x window of pan/zoom frame `k` of `frames`: zoom in to 1/1000 of
// the data over the first half, then pan across the second half.
export function viewAt(k, frames, xMin, xMax) {
  const span = xMax - xMin;
  const half = Math.max(1, Math.floor(frames / 2));
  if (k < half) {
    const width = span * Math.pow(1e-3, (k + 1) / half);
    const mid = xMin + span * 0.5;
    return [mid - width / 2, mid + width / 2];
  }
  const width = span * 1e-3;
  const t = (k - half + 1) / Math.max(1, frames - half);
  const start = xMin + (span - width) * t;
  return [start, start + width];
}

export function stats(values) {
  const s = [...values].sort((a, b) => a - b);
  const at = (p) => s[Math.min(s.length - 1, Math.round((s.length - 1) * p))];
  return { median: at(0.5), p90: at(0.9), max: s[s.length - 1], min: s[0] };
}

export function jsHeapMiB() {
  return performance.memory ? performance.memory.usedJSHeapSize / 2 ** 20 : null;
}

// Hand the result (or the error) to the runner.
export function report(result) {
  window.benchResult = result;
}

export async function run(body) {
  try {
    report(await body());
  } catch (error) {
    report({ error: String(error?.message ?? error), code: error?.code ?? null });
  }
}

// Run the bench pages in a browser and print a table.
//
//   node ci/web_bench/run.cjs [--variants before,after] [--pages figgy]
//        [--sizes 1e6,1e7,5e7] [--dtypes f32,f64] [--reps 3]
//        [--frames 40] [--draw 1] [--timeout <s per case>]
//        [--out target/web-bench/results.json]
//
// Variants are the builds under target/web-bench/v (build.cjs). Every case
// runs in a fresh browser, so wasm memory is per case and a lost GPU
// process loses one case only, and the reps
// alternate the variants (before, after, before, after, ...) so drift
// hits both alike. The table shows the median of the reps.
//
// Browser: Playwright's Chromium, or BENCH_CHANNEL=chrome for the
// installed Chrome (real GPU on macOS and Windows). BENCH_HEADLESS=0 shows
// the window; BENCH_ARGS adds Chromium flags. `--draw 0` times the upload
// alone (for a software adapter, where drawing 10^7 points takes minutes). A page for another library
// goes in pages/<name>.html and reports through pages/common.js.
const { chromium } = require("playwright");
const http = require("node:http");
const fs = require("node:fs");
const path = require("node:path");

const here = __dirname;
const root = path.resolve(here, "../..");
const benchDir = path.join(root, "target", "web-bench");
const opt = { variants: null, pages: "figgy", sizes: "1e6,1e7,5e7", dtypes: "f32,f64", reps: "3", frames: "40", draw: "1", settle: "0", quiet: "0", canvas: "", out: path.join(benchDir, "results.json") };
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i += 2) opt[argv[i].replace(/^--/, "")] = argv[i + 1];
const pages = opt.pages.split(",");
// Only the figgy page needs builds: a comparison-only run needs none.
const variants = opt.variants
  ? opt.variants.split(",")
  : pages.includes("figgy") ? fs.readdirSync(path.join(benchDir, "v")).sort().reverse() : [];
// figgy pages run every build; another library's page runs once, its
// version from fetch_libs.cjs.
// ChartGPU runs twice: with its defaults ("default": sampling and LOD as
// the library picks them, which may draw a dense line from fewer points)
// and drawing every point ("full": sampling "none", lod "strict").
const pageVariants = (name) => (name === "figgy" ? variants : name === "chartgpu" ? ["default", "full"] : ["npm"]);
const sizes = opt.sizes.split(",").map(Number);
const dtypes = opt.dtypes.split(",");
const reps = Number(opt.reps);

const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json" };
const server = http.createServer((req, res) => {
  const url = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const base = url.startsWith("/v/") || url.startsWith("/lib/") ? benchDir : path.join(here, "pages");
  const file = path.resolve(base, "." + url);
  // Serve only files under the bench roots: an encoded `..` is refused.
  if (!file.startsWith(base + path.sep)) { res.writeHead(403); res.end(); return; }
  fs.readFile(file, (err, body) => {
    if (err) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { "content-type": types[path.extname(file)] || "application/octet-stream", "cache-control": "no-store" });
    res.end(body);
  });
});

(async () => {
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const base = `http://127.0.0.1:${server.address().port}`;
  const launch = () => chromium.launch({
    channel: process.env.BENCH_CHANNEL || undefined,
    headless: process.env.BENCH_HEADLESS !== "0",
    args: ["--enable-unsafe-webgpu", "--enable-precise-memory-info", ...(process.env.BENCH_ARGS || "").split(/\s+/).filter(Boolean)],
  });
  const browser = await launch();
  const results = [];
  const meta = { browser: browser.version(), platform: process.platform, arch: process.arch, builds: {} };
  for (const v of variants) {
    try { meta.builds[v] = JSON.parse(fs.readFileSync(path.join(benchDir, "v", v, "build.json"), "utf8")); } catch {}
  }
  try { meta.libs = JSON.parse(fs.readFileSync(path.join(benchDir, "lib", "versions.json"), "utf8")); } catch {}
  {
    const page = await browser.newPage();
    await page.goto(`${base}/common.js`);
    meta.adapter = await page.evaluate(async () => {
      const a = await navigator.gpu?.requestAdapter();
      if (!a) return null;
      const info = a.info || {};
      return { vendor: info.vendor, architecture: info.architecture, description: info.description,
        maxBufferSize: a.limits.maxBufferSize, maxStorageBufferBindingSize: a.limits.maxStorageBufferBindingSize };
    });
    await browser.close();
  }
  console.error(JSON.stringify(meta));
  for (const name of pages) for (const dtype of dtypes) for (const n of sizes) for (let rep = 0; rep < reps; rep++) {
    for (const variant of (rep % 2 ? [...pageVariants(name)].reverse() : pageVariants(name))) {
      const caseBrowser = await launch();
      const page = await caseBrowser.newPage();
      const logs = [];
      page.on("console", (m) => { if (m.type() === "error" || process.env.BENCH_VERBOSE) logs.push(m.text()); });
      page.on("pageerror", (e) => logs.push(String(e)));
      const timeout = opt.timeout ? Number(opt.timeout) * 1000 : 120000 + n / 1e3 * 40;
      let result;
      try {
        // The case's own time limit covers the page from its first byte: a
        // page that builds its data before the load event must not hit
        // the navigation limit (30 s by default).
        await page.goto(`${base}/${name}.html?n=${n}&dtype=${dtype}&variant=${variant}&frames=${opt.frames}&draw=${opt.draw === "0" ? 0 : 1}&settle=${Number(opt.settle) || 0}&quiet=${opt.quiet === "1" ? 1 : 0}${opt.canvas ? `&canvas=${encodeURIComponent(opt.canvas)}` : ""}`, { waitUntil: "commit", timeout });
        await page.waitForFunction(() => window.benchResult, null, { timeout, polling: 250 });
        result = await page.evaluate(() => window.benchResult);
      } catch (error) {
        result = { error: String(error).split("\n")[0] };
      }
      result = { page: name, variant, n, dtype, rep, ...result, ...(logs.length ? { logs: logs.slice(0, 20) } : {}) };
      results.push(result);
      console.error(JSON.stringify(result));
      await caseBrowser.close();
    }
  }
  server.close();
  fs.mkdirSync(path.dirname(opt.out), { recursive: true });
  fs.writeFileSync(opt.out, JSON.stringify({ meta, results }, null, 2));

  const med = (xs) => { const s = xs.filter((x) => typeof x === "number").sort((a, b) => a - b); return s.length ? s[(s.length - 1) >> 1] : NaN; };
  const f = (x, d = 0) => Number.isFinite(x) ? x.toFixed(d) : "-";
  console.log(`browser ${meta.browser}, adapter ${JSON.stringify(meta.adapter)}, libs ${JSON.stringify(meta.libs ?? {})}`);
  console.log("| page | variant | dtype | n | upload CPU ms | upload+GPU ms | ns/value | first frame ms | upload to first frame ms | pan/zoom median ms | p90 ms | wasm MiB before→after | JS heap MiB end | errors |");
  console.log("|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---:|---|");
  for (const name of pages) for (const dtype of dtypes) for (const n of sizes) for (const variant of pageVariants(name)) {
    const rs = results.filter((r) => r.page === name && r.dtype === dtype && r.n === n && r.variant === variant);
    const ok = rs.filter((r) => !r.error);
    const errs = rs.filter((r) => r.error).map((r) => r.error.slice(0, 80));
    const cpu = med(ok.map((r) => r.upload_cpu_ms));
    console.log(`| ${name} | ${variant} | ${dtype} | ${n.toExponential(0)} | ${f(cpu)} | ${f(med(ok.map((r) => r.upload_total_ms)))} | ${f(cpu * 1e6 / (2 * n), 1)} | ${f(med(ok.map((r) => r.first_frame_ms)))} | ${f(med(ok.map((r) => r.handoff_to_frame_ms)))} | ${f(med(ok.map((r) => r.frame_ms?.median)), 1)} | ${f(med(ok.map((r) => r.frame_ms?.p90)), 1)} | ${f(med(ok.map((r) => r.wasm_mib_before)), 1)}→${f(med(ok.map((r) => r.wasm_mib_end)), 1)} | ${f(med(ok.map((r) => r.js_heap_mib_end)))} | ${[...new Set(errs)].join("; ")} |`);
  }
  console.log(`results: ${opt.out}`);
})().catch((e) => { console.error(e); process.exit(1); });

// One browser run of the map benchmark (see ../../BENCHMARKS.md), in
// Chromium with SwiftShader for WebGPU (figgy) and WebGL (MapLibre GL JS):
//   xvfb-run -a node run.cjs figgy|ml QUERY   -> one JSON line
const { chromium } = require('playwright');
const fs = require('fs');
const serve = require('./server.cjs');
const [engine, query] = process.argv.slice(2);
// Resident memory of every Chromium process, summed.
const rssTree = () => {
  let total = 0;
  for (const d of fs.readdirSync('/proc').filter(d => /^\d+$/.test(d))) {
    try {
      const cmd = fs.readFileSync(`/proc/${d}/cmdline`, 'utf8');
      if (cmd.includes('chrom')) total += +fs.readFileSync(`/proc/${d}/status`, 'utf8').match(/VmRSS:\s+(\d+)/)[1];
    } catch {}
  }
  return total / 1024;
};
(async () => {
  const srv = await serve(query);
  const browser = await chromium.launch({ headless: false, args: ['--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader', '--enable-features=Vulkan', '--use-vulkan=swiftshader', '--disable-gpu-watchdog', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] });
  const page = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
  page.on('console', m => { if (m.type() === 'error') console.error('PAGE', m.text()); });
  page.on('pageerror', e => console.error('PAGEERR', e.message));
  let peak = 0; const sampler = setInterval(() => { peak = Math.max(peak, rssTree()); }, 250);
  await page.goto(`http://127.0.0.1:${srv.address().port}/${engine}.html?${query}`);
  await page.waitForFunction(() => window.ready, null, { timeout: 60000 });
  const r = await page.evaluate(() => window.run());
  clearInterval(sampler);
  const q = (v, p) => { v = [...v].sort((x, y) => x - y); return +v[Math.round((v.length - 1) * p)].toFixed(2); };
  const loads = r.cold.map((c, i) => c - r.warm[i]);
  console.log(JSON.stringify({ engine: r.engine, version: r.version, query, first_frame_s: +r.first_frame_s.toFixed(3), frame_ms_median: q(r.times, 0.5), frame_ms_p99: q(r.times, 0.99), cold_view_ms_median: q(r.cold, 0.5), warm_view_ms_median: q(r.warm, 0.5), tile_load_ms_median: q(loads, 0.5), browser_peak_rss_mib: Math.round(peak) }));
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  await browser.close(); srv.close();
})().catch(e => { console.error(e); process.exit(1); });

// MapLibre Native's side of the map benchmark (see ../BENCHMARKS.md): the
// same fly-through and cold/warm views as `examples/map_bench.rs`, over a
// tippecanoe tile directory (`-e DIR --no-tile-compression`).
//   xvfb-run -a node maplibre_native.js DIR LAYER[,LAYER] W H LON,LAT,ZOOM:LON,LAT,ZOOM [PNG]
const mbgl = require('@maplibre/maplibre-gl-native');
const fs = require('fs');
const [dir, layerList, W = 1920, H = 1080, path = '-20,20,1:10,48,7', png] = process.argv.slice(2);
const [a, b] = path.split(':').map(s => s.split(',').map(Number));
const rgb = (r, g, bl) => `rgb(${Math.round(r * 255)},${Math.round(g * 255)},${Math.round(bl * 255)})`;
const layers = [{ id: 'bg', type: 'background', paint: { 'background-color': 'rgb(0,0,0)' } }];
if (!process.env.BENCH_EMPTY) for (const l of layerList.split(',')) layers.push(
  { id: l + 'fill', type: 'fill', source: 's', 'source-layer': l, filter: ['==', '$type', 'Polygon'],
    paint: { 'fill-color': rgb(0.80, 0.86, 0.74), 'fill-antialias': false } },
  { id: l + 'outline', type: 'line', source: 's', 'source-layer': l, filter: ['==', '$type', 'Polygon'],
    paint: { 'line-color': rgb(0.35, 0.40, 0.55), 'line-width': 1 } },
  { id: l + 'line', type: 'line', source: 's', 'source-layer': l, filter: ['==', '$type', 'LineString'],
    paint: { 'line-color': rgb(0.35, 0.40, 0.55), 'line-width': 1 }, layout: { 'line-join': 'round', 'line-cap': 'round' } },
  { id: l + 'pt', type: 'circle', source: 's', 'source-layer': l, filter: ['==', '$type', 'Point'],
    paint: { 'circle-color': rgb(0.85, 0.30, 0.20), 'circle-radius': 2.5 } });
const style = { version: 8, sources: { s: { type: 'vector', tiles: [`file://${dir}/{z}/{x}/{y}.pbf`], minzoom: 0,
  maxzoom: Math.max(...fs.readdirSync(dir).filter(d => /^\d+$/.test(d)).map(Number)) } }, layers };
const map = new mbgl.Map({ ratio: 1, request(req, cb) {
  fs.readFile(req.url.replace('file://', ''), (err, data) => (err ? cb() : cb(null, { data }))); } });
map.load(style);
const render = o => new Promise((ok, no) => map.render(o, (e, buf) => (e ? no(e) : ok(buf))));
const cam = t => ({ zoom: a[2] + (b[2] - a[2]) * t, center: [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] });
const toWorld = (lon, lat) => [(lon + 180) / 360, 0.5 - Math.log(Math.tan(Math.PI / 4 + lat * Math.PI / 360)) / (2 * Math.PI)];
const toLonLat = (x, y) => [x * 360 - 180, (2 * Math.atan(Math.exp((0.5 - y) * 2 * Math.PI)) - Math.PI / 2) * 180 / Math.PI];
const ms = t0 => Number(process.hrtime.bigint() - t0) / 1e6;
(async () => {
  const w = +W, h = +H;
  let t0 = process.hrtime.bigint();
  let buf = await render({ ...cam(0), width: w, height: h });
  const first = ms(t0) / 1e3;
  if (png) fs.writeFileSync(`${png}-first.raw`, buf);
  const steps = 240, times = [];
  for (let i = 0; i < steps; i++) {
    t0 = process.hrtime.bigint();
    buf = await render({ ...cam(i / (steps - 1)), width: w, height: h });
    times.push(ms(t0));
  }
  if (png) fs.writeFileSync(`${png}-last.raw`, buf);
  const end = cam(1), worldPx = 512 * 2 ** end.zoom, cold = [], warm = [], loads = [];
  for (const [sx, sy] of [[1.2, 1.2], [-1.2, 1.2], [1.2, -1.2], [-1.2, -1.2]]) {
    const [x, y] = toWorld(...end.center);
    const center = toLonLat(x + sx * w / worldPx, y + sy * h / worldPx);
    const r = [];
    for (let k = 0; k < 2; k++) { t0 = process.hrtime.bigint(); await render({ zoom: end.zoom, center, width: w, height: h }); r.push(ms(t0)); }
    cold.push(r[0]); warm.push(r[1]); loads.push(r[0] - r[1]);
  }
  const q = (v, p) => { v = [...v].sort((x, y) => x - y); return +v[Math.round((v.length - 1) * p)].toFixed(2); };
  // Peak RSS in KiB on Linux and macOS alike.
  const rss = process.resourceUsage().maxRSS / 1024;
  console.log(JSON.stringify({ engine: 'maplibre-native', dir, first_frame_s: +first.toFixed(3),
    frame_ms_median: q(times, 0.5), frame_ms_p99: q(times, 0.99), cold_view_ms_median: q(cold, 0.5),
    warm_view_ms_median: q(warm, 0.5), tile_load_ms_median: q(loads, 0.5), peak_rss_mib: Math.round(rss) }));
  map.release();
})().catch(e => { console.error(e); process.exit(1); });

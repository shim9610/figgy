// The benchmark pages' server (see ../../BENCHMARKS.md): static files from
// this folder, /file?p=ABS for the one archive the run names,
// /mvt/<b64dir>/z/x/y.pbf for tiles of the one tippecanoe directory it names.
// It answers only those: any other path is refused, and responses carry no
// CORS header, so a page from another origin cannot read them.
const http = require('http'), fs = require('fs'), path = require('path');
const types = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css' };
const inside = (root, file) => {
  const rel = path.relative(root, file);
  return rel !== '' && !rel.startsWith('..') && !path.isAbsolute(rel);
};
// `query` is the page query run.cjs opens: its `archive` (figgy) and `dir`
// (MapLibre, base64url) are the only data the server hands out.
module.exports = (query = '') => new Promise(ok => {
  const q = new URLSearchParams(query);
  const archive = q.get('archive') ? path.resolve(q.get('archive')) : null;
  const dir = q.get('dir') || null;
  const tileRoot = dir ? path.resolve(Buffer.from(dir, 'base64url').toString()) : null;
  const srv = http.createServer((req, res) => {
    const u = new URL(req.url, 'http://x');
    let file = null;
    if (u.pathname === '/file') {
      const p = u.searchParams.get('p');
      if (archive && p && path.resolve(p) === archive) file = archive;
    } else if (u.pathname.startsWith('/mvt/')) {
      const [, , d, z, x, y] = u.pathname.split('/');
      if (tileRoot && d === dir && /^\d+$/.test(z) && /^\d+$/.test(x) && /^\d+\.pbf$/.test(y)) {
        const t = path.join(tileRoot, z, x, y);
        if (inside(tileRoot, t)) file = t;
      }
    } else {
      const s = path.join(__dirname, u.pathname);
      if (inside(__dirname, s)) file = s;
    }
    if (!file) { res.writeHead(404); return res.end(); }
    fs.readFile(file, (err, data) => {
      if (err) { res.writeHead(204); return res.end(); }
      res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream' });
      res.end(data);
    });
  });
  srv.listen(0, '127.0.0.1', () => ok(srv));
});

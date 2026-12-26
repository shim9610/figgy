// The benchmark pages' server (see ../../BENCHMARKS.md): static files from
// this folder, /file?p=ABS for archives,
// /mvt/<b64dir>/z/x/y.pbf for tippecanoe directories.
const http = require('http'), fs = require('fs'), path = require('path');
const types = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css' };
module.exports = () => new Promise(ok => {
  const srv = http.createServer((req, res) => {
    const u = new URL(req.url, 'http://x');
    let file;
    if (u.pathname === '/file') file = u.searchParams.get('p');
    else if (u.pathname.startsWith('/mvt/')) {
      const [, , dir, z, x, y] = u.pathname.split('/');
      file = path.join(Buffer.from(dir, 'base64url').toString(), z, x, y);
    } else file = path.join(__dirname, u.pathname);
    fs.readFile(file, (err, data) => {
      if (err) { res.writeHead(204); return res.end(); }
      res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream', 'access-control-allow-origin': '*' });
      res.end(data);
    });
  });
  srv.listen(0, '127.0.0.1', () => ok(srv));
});

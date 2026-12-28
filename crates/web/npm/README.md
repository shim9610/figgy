# figgyplot

Scientific charts for the browser. `figgyplot` is the browser build of
[figgy](https://github.com/shim9610/figgy): a WebGPU chart renderer written in
Rust and compiled to WebAssembly, with the `<figgy-chart>` custom element.
Columns are uploaded to the GPU once and drawn from there, so large data stays
interactive.

This is a prerelease. Install it with the `beta` tag:

```bash
npm install figgyplot@beta
```

It needs a browser with WebGPU (Chrome and Edge, Firefox 141+, Safari 26+)
and a secure context (HTTPS or `localhost`).

## Two builds

| Import | Contents |
| --- | --- |
| `figgyplot` | Every chart except maps and the bio chart builders |
| `figgyplot/full` | The same, plus map charts (`addMapChart`) and the bio chart builders (`setVolcano`, `setManhattan`, ...) |

Both have the same API. In the default build the map and bio calls are refused
with the error code `feature_disabled`. Import one of the two on a page, not
both: each is its own WebAssembly module.

## Use with a bundler

Vite, webpack 5 and other bundlers that understand
`new URL("...", import.meta.url)` copy the `.wasm` file for you.

```html
<figgy-chart id="chart" style="display:block; width:640px; height:400px"></figgy-chart>
```

```js
import "figgyplot"; // defines <figgy-chart>

async function draw() {
  const chart = document.getElementById("chart");
  await chart.ready;

  const x = new Float32Array(200).map((_, i) => i / 20);
  chart.registerColumnF32("x", x);
  chart.registerColumnF32("y", x.map(Math.sin));
  chart.setSeries([{
    version: 1,
    series_id: "sine",
    x_column: "x",
    y_column: "y",
    label: null,
    render_type: { Line: { line: {
      line_color: { r: 0.12, g: 0.47, b: 0.71, a: 1 },
      line_style: "Solid",
      line_width: 1.5,
    } } },
  }]);
  await chart.autoFitAll(0.05);
}
draw();
```

Vite 5's dev server pre-bundles dependencies, which moves the module away
from its `.wasm` file. Leave the package out of pre-bundling there (Vite 8
needs nothing):

```js
// vite.config.js
export default { optimizeDeps: { exclude: ["figgyplot"] } };
```

## Use without a bundler

Serve `node_modules/figgyplot/` (or a copy of it) with your page and import
the module by path, or map the name with an import map:

```html
<script type="importmap">
  { "imports": { "figgyplot": "/node_modules/figgyplot/figgy-chart.js" } }
</script>
<script type="module">
  import "figgyplot";
</script>
```

Keep the files of one build together: `figgy-chart.js` loads `pkg/figgy.js`,
which loads `pkg/figgy_bg.wasm` from beside itself.

## Documentation

- [Browser guide](https://github.com/shim9610/figgy/tree/master/crates/web#readme):
  the page, the element, columns, exports and errors.
- [WASM guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/WASM.md):
  every call in detail.
- TypeScript declarations ship with the package (`figgy-chart.d.ts`,
  `figgy-types.d.ts`). The generated classes implement `Symbol.dispose`, so
  the compiler's `lib` needs `esnext.disposable` (or `esnext`), unless
  `skipLibCheck` is on.

## License

MIT or Apache-2.0, at your option.

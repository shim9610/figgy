# Trying egui_figure on Windows

A preview branch for the maintainer. Nothing here is published: the crate's
name is provisional, and it builds against the renderer in this checkout
(`figgy-renderer` 0.19.5, by path).

`Plot3D::publication` is held back on this branch. It needs the lighting of
#564, which is on `integration/0.20` only.

Run each command on its own line in PowerShell, from any folder for the
first two and from the checkout for the rest. The first build takes a few
minutes.

## Get the branch

```powershell
git clone --branch preview/egui-figure-0.19 https://github.com/shim9610/figgy.git figgy-preview
```

```powershell
cd figgy-preview
```

## The gallery

Every widget in one window: lines, points, bars, a histogram, a heatmap, a
live plot, box plots, candles, a band, polar, radar, a sunburst and three 3D
plots.

```powershell
cargo run --release -p egui_figure --example gallery
```

What to look at:

- The typesetting is locked: click or drag a title, a legend, an axis, its
  tick labels, a colour bar or a pie's slice labels. Nothing is
  selected or moves; a drag that starts on one pans (or orbits a 3D plot)
  as a drag on the plot does. Pan, zoom, box zoom, double click, hover,
  clicking data, the arrow keys and legend clicks work as before.
- A host unlocks it with `.edit_decorations(true)` on the plot builder.
- Hold Ctrl and scroll over the x axis's tick labels: only x zooms; over
  the y axis's labels only y. Inside the plot, Ctrl + Shift + scroll zooms
  only x and Ctrl + Alt + scroll only y.
- A host adds a tool row with `.toolbox(true)`: Pan, Box, X, Y, Sx, Sy and
  Fit, in a band above the plot, decide what a left drag does (Sx and Sy
  scale one axis while the drag moves; Fit returns to the whole data).

## The gallery in a scroll area

The same plots at a fixed size inside a scroll area that fills a smaller
window. Scroll with the wheel, or drag the scroll bars, in both directions.

```powershell
cargo run --release -p egui_figure --example gallery -- --scroll
```

What to look at:

- A plot scrolled partly out of the window is cut at the scroll area's
  edge. It is not squeezed, moved or dropped, and it does not draw over the
  top bar.
- A plot that goes out through the top or the left keeps its place: its
  contents do not shift as its corner leaves the window.
- Hover and click answer on the visible part of a cut plot, at the right
  data.
- The pie (sunburst) and the 3D plots behave as the others do.
- egui fades the content at a scrolled area's edges by itself; that soft
  band is egui's.

## Input as an app configures it

An app-side toolbar choosing what a left drag does, a help panel listing
the plot's bindings as configured now, and a plot inside a scrolling page.

```powershell
cargo run --release -p egui_figure --example custom_input
```

What to look at:

- The help panel on the right lists every binding as the plot is set up
  now; tick a box or pick a tool and watch it change.
- The status line at the bottom says, every frame, what the plot did with
  your last input, or that it passed it to the page.
- Drag on the x axis's numbers: x zooms (right zooms in). Same on the y
  axis's numbers.
- Pick Scale X or Scale Y: a left drag inside the plot scales that axis
  while you move, the same as a drag on its numbers. Zoom X and Zoom Y
  instead zoom to the span you mark.
- With "Wheel scrolls the page" on, the wheel over the plot scrolls the
  page; off, it pans the plot and the page stays.
- With "Alt + wheel zooms" on, Alt + wheel zooms, Alt + Ctrl zooms y only,
  and Ctrl + wheel does not zoom.

## The live monotonic demo

Three channels of 100 million samples each, beside a bar chart of their
levels, with a dark and light switch and PNG export. The history fills up
in chunks of 10M a frame, drawn while it grows; then a million new samples
a second arrive per channel and the oldest are dropped. The second line of
the top bar shows the samples kept and the target, the spans kept and
shown, the frame time, host memory (about 1.2 GB) and the GPU pool (a few
MiB: the plot keeps only its envelope). Use `--release`; `-- --samples
10000000` keeps 10M per channel instead.

```powershell
cargo run --release -p egui_figure --example live_dashboard
```

What to look at, here and in the window below:

- The `Live` button in the top bar is lit while the plot follows the
  newest samples.
- Zoom or drag along y: the plot keeps following.
- Zoom along x (Ctrl + wheel, or a pinch): the window gets shorter or
  longer and its right edge stays on the newest sample.
- Drag the plot to the right, back in time: the button turns to `Paused`,
  and the window stays where you put it while samples keep arriving.
- Drag back to the left until the newest sample is at the right edge, or
  click the button, or double click the plot: it follows again.
- Click a sample to select it and let it slide out of the window: the ring
  goes, and nothing else changes.
- Zoom out along x as far as you like: it stops when the whole kept
  history is shown. Drag back in time: it stops at the oldest kept sample.
  Nothing scrolls into empty space.
- After the fill-up the whole 100 seconds are on screen, so new samples
  move it slowly: zoom in along x to watch them arrive.

## 100 million live samples in a window

The benchmark example's window mode: one `MonotonicPlot` whose history
fills up to 100 million samples in 10M chunks, drawn as it grows, then
takes a million new samples a second. The top bar shows samples kept and
the target, the spans kept and shown, the frame time, host memory and the
GPU pool.

```powershell
cargo run --release -p egui_figure --example monotonic_bench -- --demo
```

The host keeps the samples in a `MonotonicBuffer`, a ring that drops the oldest in place. `--samples 1000000000` keeps a billion (4 GB), `--chunk 1000000` fills in
1M chunks, `--rate 100000` slows the live samples. The gallery's live plot
does the same with one channel of 100M.

Without `--demo` the example runs headless and prints one line of timings.
Its memory figures are read from `/proc`, so they are Linux only.

## Captures from this branch

Taken from the eframe window on a software adapter (lavapipe), not on a GPU:

- `crates/egui/assets/egui-gallery-dark.png`, `egui-gallery-light.png`: the
  gallery.
- `crates/egui/assets/egui-gallery-scroll-dark.png`,
  `egui-gallery-scroll-light.png`: the scroll mode, scrolled 260 points
  right and 180 down.

To take them again, into a folder of your choice:

```powershell
cargo run --release -p egui_figure --example gallery -- --capture captures
```

```powershell
cargo run --release -p egui_figure --example gallery -- --scroll --capture captures
```

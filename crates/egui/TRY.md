# Trying egui_figure on Windows

A preview branch for the maintainer. Nothing here is published: the crate's
name is provisional, and it builds against the renderer in this checkout
(`figgy-renderer` 0.19.3 with the host clip of #581, by path).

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
  tick labels, a colour bar, a note or a pie's slice labels. Nothing is
  selected or moves; a drag that starts on one pans (or orbits a 3D plot)
  as a drag on the plot does. Pan, zoom, box zoom, double click, hover,
  clicking data, the arrow keys and legend clicks work as before.
- A host unlocks it with `.edit_decorations(true)` on the plot builder.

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

## The live monotonic demo

Three channels at about 1 kHz sliding as samples arrive, beside a bar
chart of their levels, with a dark and light switch and PNG export. The
host keeps a minute of history and the plot shows 5 s of it; the top bar
shows both (`kept … s of 60 s, shown … s`).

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

## A million live samples in a window

The benchmark example's window mode: one `MonotonicPlot` showing a million
samples first, with 60,000 new ones a second. The host keeps the last
minute (3.6 million samples, 14 MB) and lends all of it; the top bar shows
the span kept, its memory, the span shown and the frame time.

```powershell
cargo run --release -p egui_figure --example monotonic_bench -- --demo --samples 1000000
```

`--rate 1000000` streams a million samples a second (a minute is then
240 MB), and `--retain 10` keeps ten seconds instead of a minute.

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

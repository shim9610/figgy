# egui_figure

GPU plots for [egui](https://github.com/emilk/egui) with the egui_plot API,
drawn by the [figgy renderer](../renderer/README.md) inside egui-wgpu paint
callbacks. The crate's name is provisional.

**Live signals at any length.** `MonotonicPlot` draws an evenly spaced
signal at display resolution: the frame costs the same at a million samples
as at a hundred million, and the plot keeps no copy of them (see
[Performance](#performance)).

| Dark | Light |
|---|---|
| ![Gallery, dark](assets/egui-gallery-dark.png) | ![Gallery, light](assets/egui-gallery-light.png) |

*The `gallery` example in an eframe window: lines with a filled area and
annotations (a span, a reference line, an arrow and a boxed note), points
with error bars, bars, a histogram the host binned, a heatmap, a
`MonotonicPlot` sliding through a million samples, box plots of the host's
summaries, candlesticks, a band, a `PolarPlot` of an antenna pattern, a
`RadarChart`, a `PieChart` sunburst, and three `Plot3D`s: a terrain in
figgy's publication look with floor contours and a trail over it, points
coloured by height, and a perspective wireframe, following egui's
visuals.*

## Usage

Install the renderer once, from eframe's wgpu render state:

```rust,ignore
let render_state = cc.wgpu_render_state.as_ref().expect("eframe's wgpu renderer");
egui_figure::FiggyContext::install(&cc.egui_ctx, render_state, Default::default())?;
```

Then build plots every frame, as with egui_plot:

```rust,ignore
use egui_figure::{BarChart, Legend, Line, Plot, Points};

let response = Plot::new("signal")
    .legend(Legend::default())
    .x_axis_label("t [s]")
    .show(ui, |plot_ui| {
        plot_ui.line(Line::new("signal", &xs[..], &ys[..]).width(2.0).revision(revision));
        plot_ui.points(Points::new("peaks", &px[..], &py[..]).radius(4.0));
    });
if let Some(hovered) = &response.hovered {
    ui.label(format!("{hovered:?}"));
}
```

- **Items**: `Line` (with `fill` for an area), `Points` (with `x_errors`
  and `y_errors`), `BarChart`, `Histogram` (bins the host computed),
  `Heatmap`, `BoxPlot` (the host's five-number summaries, egui_plot's
  `BoxSpread` order), `Candles` (OHLC) and `Band` (the area between two
  lines, egui_plot's `FilledArea`), styled as in egui_plot (`color`,
  `width`, `style`, `radius`, `shape`, `fill`, …).
- **Annotations**: `Text`, `Note` (boxed text), `HLine`, `VLine`, `Span`
  and `Arrows`, added with `plot_ui.text(..)`, `plot_ui.note(..)` and so on,
  and drawn on figgy's annotation layer. A click selects one
  (`PlotResponse::selected_annotation` names it) and a drag moves it; the
  moved position stays, across restyles, until the host changes the plot's
  annotations.
- **Data**: an item takes any `ColumnSource`: `&[f64]`, `&[f32]` or a type
  of yours. The plot uploads it to the GPU on first use and again only
  when the item's `revision` or length changes; the GPU pool holds the only
  copy. A streamed source is not a `ColumnSource`, so it cannot be given.
- **State**: bounds, selection and hidden items live in egui's memory
  under the plot's id; the chart and its columns live in the figgy
  context. The host keeps no handle.

### Live plots

`MonotonicPlot` draws large, evenly spaced signals (telemetry, oscilloscope
and sensor views) at display resolution, whatever the sample count. A
`MonotonicGroup` lends the host's `MonotonicSource` for the frame; the plot
keeps no samples. Move the group's revision on by one and give the new
samples with `appended`: only they are reduced, and the window slides.

```rust,ignore
use egui_figure::{MonotonicGroup, MonotonicLine, MonotonicPlot};
use egui_figure::MonotonicSlices;

let channels = [window.as_slice()];
let source = MonotonicSlices::new(start, 1e-3, &channels);
let new = [fresh.as_slice()];
let appended = MonotonicSlices::new(0.0, 1e-3, &new);
MonotonicPlot::new("sensors").show(ui, |plot_ui| {
    plot_ui.group(
        MonotonicGroup::new("daq", &source)
            .revision(revision)
            .appended(&appended)
            .line(MonotonicLine::new("pressure")),
    );
});
```

A live plot **follows** its newest samples: each append slides the window
and the right edge stays on the newest sample. x and y are independent.

| Input while following | Result |
|---|---|
| Zoom or pan of y | y changes; the plot keeps following |
| Zoom of x | The window's span changes and its right edge stays on the newest sample, wherever the pointer is |
| Pan back in x (a drag or scroll mostly along x, towards older samples), or a box zoom | The follow pauses: the window stays where it was put while samples keep arriving |
| Pan forward until the right edge reaches the newest sample | The follow resumes there |
| Double click | The follow resumes, autoscaled |

`.follow(false)` starts a plot paused. `PlotResponse::following` reports
the state each frame and `MonotonicPlot::set_following(ctx, id, bool)`
sets it, so a host can draw a "Live" toggle; the `live_dashboard` example
has one. A selected sample keeps its index when the window slides past it
and loses its ring: `PlotResponse::selected_in_view` says so, and the plot
never clears it itself. An arrow key from such a selection moves to the
oldest sample the plot still keeps, just left of the window.

### Polar plots, radar charts and pies

```rust,ignore
use egui_figure::{Line, PieChart, PolarPlot, RadarChart, RadarPolygon, Slice};

PolarPlot::new("antenna").zero_angle(90.0).clockwise(true).show(ui, |plot_ui| {
    plot_ui.line(Line::new("gain", &bearing[..], &gain[..]).fill(0.0));
});
RadarChart::new("models")
    .categories(["Speed", "Power", "Range", "Cost"])
    .show(ui, |radar| radar.polygon(RadarPolygon::new("A", &scores[..])));
PieChart::new("share").donut(0.4).show(ui, |pie| {
    pie.slice(Slice::new("Compute", 42.0).children([Slice::new("GPU", 30.0), Slice::new("CPU", 12.0)]));
    pie.slice(Slice::new("Storage", 28.0));
});
```

- **`PolarPlot`** takes `Line`, `Points`, a rose `BarChart` and a
  `Heatmap` with the angle as x and the radius as y (`zero_angle`,
  `clockwise`, `angle_unit`, `sector`, `inner_radius`, `grid_shape`).
- **`RadarChart`** takes `RadarPolygon`s over its `categories`, on one
  radius (`range` fixes it), with value labels carrying the host's text.
- **`PieChart`** takes `Slice`s (children make a sunburst), as a pie or a
  donut, with labels inside or outside. Its slices are the chart's
  document: figgy's radial chart holds at most 64 slices per ring and 8
  rings. A hover or click reports `DataIndex::Slice { ring, index }`.
- On these three, annotations (`Text`, `Note`, `Arrows`) sit at fractions
  of the plot area, the anchors polar axes and pies draw.

### 3D plots

```rust,ignore
use egui_figure::{ColorMap, Line3D, Plot3D, Points3D, Projection3d, Surface};

Plot3D::new("terrain")
    .azimuth(-58.0)
    .elevation(28.0)
    .projection(Projection3d::Perspective)
    .publication(true)
    .z_axis_label("height")
    .show(ui, |plot| {
        plot.surface(Surface::new("terrain", &x[..], &y[..], heights.iter().map(Vec::as_slice))
            .colormap(ColorMap::Viridis)
            .contours(levels.iter().copied()));
        plot.line(Line3D::new("trail", &tx[..], &ty[..], &tz[..]).width(2.0));
        plot.points(Points3D::new("stops", &px[..], &py[..], &pz[..]).color_by_z(true));
    });
```

- **`Surface`** is a heightmap with one host column per x position, as
  `Heatmap` takes it: `.colormap`, `.contours` (isolines on the floor at
  the host's levels), `.wireframe`.
- **`Line3D`** and **`Points3D`** take x, y and z columns. Points colour by
  their height through the colour bar with `.color_by_z(true)`.
- The camera: `azimuth`, `elevation` (degrees), `distance`, `projection`
  (orthographic by default) and `box_aspect`. `.publication(true)` gives
  figgy's publication look (depth cue, outlines, ambient occlusion).
- The colour bar fits the values it colours and sits next to the box,
  following an orbit, until the user drags it (the widget places it until
  #578); x, y and z fit the data.
- `x_tick_spacing`, `y_tick_spacing` and `z_tick_spacing` set the step
  between ticks, where the host wants its own. The renderer thins the
  labels of a box axis that is short on screen (#576), so a small plot
  needs none.
- Annotations sit at fractions of the plot area, as on polar plots.

## Performance

A window of N samples slides by 10,000 new samples every frame, drawn by
`MonotonicPlot` and, beside it, by egui_plot's `Line` on the same data
(`examples/monotonic_bench.rs`; egui_plot is a dev-dependency of that
example only).

| Samples in view | Plot | First frame | Median frame | p95 frame | Host data | Peak RSS beyond the data | figgy GPU memory |
|---|---|---|---|---|---|---|---|
| 1M | `MonotonicPlot` | 99–129 ms | 47–48 ms | 52–56 ms | 6 MiB | 163 MiB | 29 MiB |
| 1M | egui_plot `Line` | 59 ms | 42 ms | 46 ms | 17 MiB | 144 MiB | – |
| 10M | `MonotonicPlot` | 115–122 ms | 56–59 ms | 69–72 ms | 41 MiB | 163 MiB | 29 MiB |
| 10M | egui_plot `Line` | 269 ms | 269 ms | 353 ms | 155 MiB | 202 MiB | – |
| 100M | `MonotonicPlot` | 116–155 ms | 63–66 ms | 70–75 ms | 384 MiB | 164 MiB | 29 MiB |
| 100M | egui_plot `Line` | 2,485 ms | 2,339 ms | 2,519 ms | 1,528 MiB | 888 MiB | – |

`MonotonicPlot`'s frame time and memory stay flat as the window grows; the
appended samples are reduced and the rest of the window is not read again.
egui_plot tessellates every point in view each frame, so its frame time and
memory grow with N. At 1M egui_plot is slightly faster here. On a software
rasteriser, most of `MonotonicPlot`'s frame is GPU work, not the data or
the CPU raster. That GPU work includes the pick ink mask, which the
renderer redraws after every slide (#381). The append itself takes about
0.6 ms.

**Where a slide's frame goes** ([#569](https://github.com/shim9610/figgy/issues/569)).
These numbers were measured again on a slower lavapipe container (same
method), before and after the renderer change for #569. That change stops
an empty annotation layer from counting as written. The frame times did not
change:

| Samples in view | Median frame, before | Median frame, after | p95 frame, after |
|---|---|---|---|
| 1M | 59.6–61.4 ms | 58.9–62.9 ms | 68–81 ms |
| 10M | 72.1–73.7 ms | 70.0–74.8 ms | 83–86 ms |
| 100M | 80.2–86.8 ms | 80.5–85.9 ms | 91–100 ms |

At 1M on that container, the CPU raster of the grid, axes and labels after
a slide takes about 5 ms of the 60 ms frame. The ink mask redraw blocks the
prepare for about 22–33 ms: turning it off for a test takes the frame to
43 ms. A re-raster of only the changed tick bands was measured and was
slower, so it is not used. The details are on the issue.

**Method.**

- lavapipe (llvmpipe, LLVM 20, 4 cores), a release build, a 1280×720 frame
  at 1 pixel per point, rendered headlessly through egui_kittest's wgpu
  renderer.
- A frame time is egui's frame, the plot's work, the GPU's work and the
  readback of the frame together, measured after two settling frames.
- `MonotonicPlot`: 3 runs of 60 sliding frames each (the ranges above);
  egui_plot: 1 run of 10 frames.
- Each case runs in its own process. Memory is read from
  `/proc/self/status` (`VmHWM`, peak resident set) less the host's own
  sample buffer and the process's memory before the run. The host buffer
  holds the window and the samples still to come: `f32` for figgy,
  egui_plot's `PlotPoint` (two `f64`) for egui_plot, lent by borrow to both.
- figgy GPU memory is the renderer's own count of live buffers and
  textures.

Reproduce:

```sh
cargo run --release -p egui_figure --example monotonic_bench -- \
    --case figure --samples 10000000 --step 10000 --frames 60
cargo run --release -p egui_figure --example monotonic_bench -- \
    --case egui_plot --samples 10000000 --step 10000 --frames 10
```

`--demo` opens the same stream in an eframe window, with the frame time
above the plot: `cargo run --release -p egui_figure --example
monotonic_bench -- --demo --samples 10000000`.

## Interactions

| Input | What it does |
|---|---|
| Drag the plot | Pans (`allow_drag`; `allow_plot_area_edit` moves and resizes the plot area instead) |
| Scroll | Pans (`allow_scroll`) |
| Ctrl + scroll, pinch | Zooms around the pointer (`allow_zoom`) |
| Secondary-button drag | Zooms to the box (`allow_boxed_zoom`) |
| Double click | Returns to the automatic bounds (`allow_double_click_reset`) |
| Click a legend entry | Hides or shows its item |
| `link_axis`, `link_cursor` | Plots of one group share their bounds, or draw each other's cursor |
| Hover | A GPU pick: `PlotResponse::hovered`, and a tooltip with the datum or the pointer's coordinates |
| Click on data | Selects it, highlighted by the renderer: `PlotResponse::selected` |
| Arrow keys, Escape | Step the selection, clear it |
| Drag the title, legend, axes, labels | Moves them |
| Click or drag an annotation | Selects it (`PlotResponse::selected_annotation`) or moves it; the handles move a span's ends, a line or an arrow's end points |

On a live plot, a pan or zoom of x reduces the visible samples from the
lent source at the new range, and a pan back pauses its follow (see "Live
plots"). On a `PolarPlot` or `RadarChart` a zoom or
a scroll zooms the radius and a double click resets it (the angle has
nothing linear to pan); the radius label ray turns when dragged and each
category label drags. On a `PieChart`, a hover lifts the slice, a click
selects it, the arrow keys step ring by ring, and the title, the pie
(moved, or resized by its handles) and the slice labels drag. On a
`Plot3D` a drag orbits the camera, a scroll or a pinch moves it closer or
farther, and a double click returns to the builder's camera and the fitted
ranges. A hover or click picks what the pixel shows: a surface cell
(`DataIndex::Cell`), a point or a line vertex (`DataIndex::Point`) or a
floor contour; the arrow keys step the selection, and the title, legend,
colour bar, axes and labels drag. Linked axes and cursors do not apply to
3D plots.

## Styles, DPI and export

`.style(FiggyStyle::from_visuals(&visuals))` maps egui's panel fill, text
colour, strokes and text size into the chart; `FiggyStyle::named(..)` picks
one of figgy's theme families. The chart is drawn in the display's
physical pixels (`pixels_per_point`). `egui_figure::export_png(ctx,
response.id, ExportScale::X1)` exports a plot at its size in points, `X2`
at twice that; `MonotonicPlot::export_png` takes the groups' sources.

## Widgets

Each chart kind gets its own widget in egui_plot's style; the crate does
not hand out the renderer or the chart document (#566). The planned
widgets are all here: `Plot`, `MonotonicPlot`, `PolarPlot`, `RadarChart`,
`PieChart` and `Plot3D`. Follow-ups are tracked on #566.

## Examples

```sh
cargo run -p egui_figure --example gallery
cargo run -p egui_figure --example live_dashboard
cargo run --release -p egui_figure --example monotonic_bench -- --demo
cargo run --locked --manifest-path examples/egui/Cargo.toml --example egui_embed
```

`gallery -- --capture <dir>` takes the window's own screenshots in dark
and light (the images above; under a virtual display, run it with
`xvfb-run`). `live_dashboard -- --capture <dir>` renders a dashboard of
three channels at 2 kHz headlessly in dark and light.

## License

MIT OR Apache-2.0.

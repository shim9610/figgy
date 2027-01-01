# egui_figure

GPU plots for [egui](https://github.com/emilk/egui) with an egui_plot-style
builder API, drawn by the
[figgy renderer](https://github.com/shim9610/figgy/blob/master/crates/renderer/README.md)
inside egui-wgpu paint callbacks. The crate's name is provisional.

**Live signals at any length.** `MonotonicPlot` draws an evenly spaced
signal at display resolution: the frame costs the same at a million samples
as at a hundred million, and the plot keeps no copy of them (see
[Performance](#performance)).

| Dark | Light |
|---|---|
| ![Gallery, dark](https://raw.githubusercontent.com/shim9610/figgy/eeb46e18c2c6f874780b8dcea91d663a6c3e21a4/crates/egui/assets/egui-gallery-dark.png) | ![Gallery, light](https://raw.githubusercontent.com/shim9610/figgy/eeb46e18c2c6f874780b8dcea91d663a6c3e21a4/crates/egui/assets/egui-gallery-light.png) |

*The `gallery` example in an eframe window: lines with a filled area and
annotations (a span, a reference line, an arrow and a boxed note), points
with error bars, bars, a histogram the host binned, a heatmap, a
`MonotonicPlot` sliding through a million samples, box plots of the host's
summaries, 20,000 candlesticks the widget summarises at the panel's size
(the legend names the period, `price (256:1)`; zoom in for single
candles), a band, a `PolarPlot` of an antenna pattern, a
`RadarChart`, a `PieChart` sunburst, and three `Plot3D`s: a terrain in
figgy's publication look with floor contours and a trail over it, points
coloured by height, and a perspective wireframe, following egui's
visuals.*

## Install

egui_figure draws through egui-wgpu, so the app's eframe needs its
`wgpu` renderer. The crate is native only (on wasm32 the library is
empty; the browser product is the `figgy` crate).

```sh
cargo add egui_figure
cargo add eframe --no-default-features --features wgpu,default_fonts,x11,wayland
```

or, in `Cargo.toml`:

```toml
[dependencies]
egui_figure = "0.1"
eframe = { version = "0.38", default-features = false, features = ["wgpu", "default_fonts", "x11", "wayland"] }
```

Choose the wgpu renderer in the native options, and install the renderer
once in the app's creation closure, where eframe's wgpu render state is
ready. A whole app (`egui` comes through eframe, so the app needs no egui
dependency of its own):

```rust,ignore
use eframe::egui;
use egui_figure::{FiggyContext, Line, Plot};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "app",
        options,
        Box::new(|cc| {
            let render_state = cc
                .wgpu_render_state
                .as_ref()
                .expect("eframe's wgpu renderer");
            FiggyContext::install(&cc.egui_ctx, render_state, Default::default())?;
            Ok(Box::new(App::default()))
        }),
    )
}

#[derive(Default)]
struct App;

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            let xs = [0.0, 1.0, 2.0, 3.0];
            let ys = [0.0, 1.0, 4.0, 9.0];
            Plot::new("squares").show(ui, |plot| plot.line(Line::new("y = x²", &xs[..], &ys[..])));
        });
    }
}
```

A plot shown before the install, or in an app on another renderer, draws
nothing and reports it in `PlotResponse::error`.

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
if let Some(hovered) = &response.hovered_data {
    ui.label(format!("{hovered:?}"));
}
```

- **Items**: `Line` (with `fill` for an area), `Points` (with `x_errors`
  and `y_errors`), `BarChart`, `Histogram` (bins the host computed),
  `Heatmap`, `BoxPlot` (the host's five-number summaries, egui_plot's
  `BoxSpread` order), `Candles` (OHLC) and `Band` (the area between two
  lines, egui_plot's `FilledArea`), styled as in egui_plot (`color`,
  `width`, `style`, `radius`, `shape`, `fill`, …).
- **Violins and raw points**: `BoxPlot::violin` draws a body behind each box
  from the host's density curves (`Violin::symmetric`, or `Violin::split`
  for one curve per side; the host computes the density, the plot draws
  it), and `BoxPlot::points` the raw points beside the boxes, jittered by
  the renderer (the same on every draw, pick and export). A curve is a
  ragged column: box `i`'s positions are `values[offsets[i]..offsets[i+1]]`,
  with `density` at each, and its widest point fills the half slot. Their
  look is the item's `configure` (`BoxSeries::violin`, `BoxSeries::points`).
  A split violin's half reports `DataIndex::ViolinHalf`, a raw point
  `DataIndex::Point` (with raw points, a pick takes the nearest one); the
  readout names the box and the value. ([#971](https://github.com/shim9610/figgy/issues/971))

  ```rust,ignore
  plot_ui.box_plot(
      BoxPlot::new("dose", &lo, &q1, &med, &q3, &hi)
          .violin(Violin::symmetric(ViolinCurve::new(&grid, &offsets, &density)))
          .points(&point_box, &point_value),
  );
  ```
- **Candle summaries**: `Candles` takes the host's `&[f64]` slices (x
  ascending, open, high, low, close). When candles would draw narrower
  than about 3 physical pixels, the widget resamples them into periods of
  a power of two of the spacing, aligned to the first candle (first open,
  highest high, lowest low, last close), and uploads only those; the
  legend shows the ratio (`price (64:1)`). The level follows the zoom, a
  pan keeps it, and a pick of a summary candle reports
  `DataIndex::Range { first, last }` of the host rows it covers.
  `.summarize(false)` draws every candle.
- **Annotations**: `Text`, `Note` (boxed text), `HLine`, `VLine`, `Span`
  and `Arrows`, added with `plot_ui.text(..)`, `plot_ui.note(..)` and so on,
  and drawn on figgy's annotation layer. With `.edit_decorations(true)` a
  click selects one (`PlotResponse::selected_annotation` names it) and a
  drag moves it; the moved position stays, across restyles, until the host
  changes the plot's annotations.
- **Data**: an item takes the host's columns by reference: `&xs` for a
  `Vec<f64>`, `&xs[..]`, `xs.as_slice()` or an array, of `f64`, `f32`,
  `u32` or `Option<f64>` (`PlotData`). A host's own `ColumnSource` goes in
  `HostColumn`: `Line::new("signal", HostColumn(&my_x), HostColumn(&my_y))`. The plot
  uploads the column to the GPU pool on first use and again only when the
  item's `revision` or length changes, and keeps no copy; the hover
  tooltip reads the hovered datum's values from the slices lent that
  frame (a `HostColumn` shows the datum without values). A streamed source is
  not a `ColumnSource`, so it cannot be given.
- **State**: bounds, selection and hidden items live in egui's memory
  under the plot's id; the chart and its columns live in the figgy
  context. The host keeps no handle.
- **Size**: a plot needs about 50 pt of height and width for its tick
  labels and a data area; a smaller one reports the layout error in
  `PlotResponse::error`. A shorter plot than the default margins allow is
  registered with smaller margins and laid out from its labels. The
  toolbox takes a 22 pt band above the chart and shows only on a plot at
  least 102 pt tall. `PolarPlot`, `RadarChart`, `PieChart` and `Plot3D`
  need more: their labels, title and legend take a fixed band first and
  the circle or box gets what is left, so give them about 300 × 300 pt. A
  `PieChart` smaller than 160 × 160 pt is laid out with margins that shrink
  with it (#904); when its labels have no room it draws nothing and reports
  "radial labels have no room on this canvas" (hide the labels for a small
  inset pie). A `PieChart` larger than the device's texture limit
  (in physical pixels) draws the part egui's clip shows, from a window
  somewhat larger than it, and answers hovers and clicks over the whole
  pie (#615); its PNG export still needs the whole pie to fit.
- **Scrolling**: a plot inside a `ScrollArea` is prepared once and moved
  by its paint offset, so a scroll lays nothing out and rasters no grid or
  labels again ([#586](https://github.com/shim9610/figgy/issues/586)). A
  resize, a zoom or new data still lays the plot out as before.
- **Ids**: `Plot::new(id_source)` takes its id in the parent `Ui`'s id scope,
  as egui's widgets do (`ui.make_persistent_id`): one id source in two
  windows or two `ui.push_id` scopes is two plots, but in one `Ui` the same
  source is the same id: the first plot shown draws, a second one in the
  same frame draws nothing and reports `Error::DuplicateId` in
  `PlotResponse::error`, and egui marks the clash in debug builds. In a
  loop, show each plot inside `ui.push_id(i, |ui| ..)` or give it
  `.id(..)`. `PlotResponse::id` reads the id back. `.id(egui::Id)` sets it
  as given, for a host that needs it before `show` (`set_primary_drag`,
  `export_png`, `FiggyContext::forget`).
- **Series ids**: `DataIndex` names a plot item's series `item{index}`
  (its place among the items) and a live line's `group/line`.
- **Bounds and when they are fitted**: the renderer chooses automatic
  bounds from the columns' statistics; the plot decides when to ask. A
  data revision that stays inside the bounds shown costs its column upload
  and its draw: no fit, and the grid and axis labels are not drawn again.
  `.auto_fit(policy)` sets when a plot asks after its data changed:

  | `AutoFit` | Fits again when |
  |---|---|
  | `Grow` (default) | the data leaves the bounds shown; the bounds grow and do not shrink until a double click, so the axes hold still |
  | `Always` | the data's extent changes, growing or shrinking |
  | `Once` | never; only the first data and a double click fit |

  Bounds the host fixes with both `default_x_bounds` and
  `default_y_bounds`, and bounds the user chose with a pan or zoom, are
  never fitted. Every policy fits on the first data, on a double click and
  when the plot's items change. A bar chart, radar polygon or heatmap
  that changes its number of categories or cells, and a box plot's
  summaries, always ask for a fit. A plot with a `Heatmap` is
  fitted tight: its axis ends are the outer edges of its first and last
  cells.

### Coming from egui_plot

The builders, `show(ui, |plot_ui| ..)` and most plot options carry over;
the items take the host's columns by reference instead of point lists, so
a port rewrites each item's constructor.

| egui_plot | egui_figure |
|---|---|
| `Plot::new(..)`, `.legend`, `.view_aspect`, `.include_x`/`.include_y`, `.default_x_bounds`/`.default_y_bounds`, `.allow_drag`/`.allow_zoom`/`.allow_scroll`/`.allow_boxed_zoom`/`.allow_double_click_reset`, `.link_axis`, `.link_cursor`, `.x_axis_label`/`.y_axis_label` | the same |
| `Line::new(name, PlotPoints)` from `[x, y]` pairs | `Line::new(name, &xs, &ys)`: two borrowed columns, `f64`, `f32`, `u32` or `Option<f64>` |
| `Points::new(name, ..)` | `Points::new(name, &xs, &ys)` |
| `BarChart::new(name, Vec<Bar>)`, `Bar::new(x, height)` | `BarChart::new(name, &values).categories([..])`: one bar per category; the bars make the x axis categorical |
| `BoxPlot`, `BoxElem`, `BoxSpread` | `BoxPlot` of the host's five-number summaries, in `BoxSpread` order |
| `LineStyle::Dashed { length }`, `Dotted { spacing }` | `LineStyle::Dashed`, `LineStyle::Dotted` (no length) |
| `PlotUi::plot_bounds()`, `pointer_coordinate()`, `response()` inside the closure | `PlotResponse::bounds`, `PlotResponse::pointer` and `PlotResponse::response` after `show` |
| `HLine`, `VLine`, `Text`, `Arrows` | `HLine`, `VLine`, `Text` (and the boxed `Note`), `Arrows` on figgy's annotation layer; `Span` shades an x range |
| `Polygon`, `PlotImage` | not in this release |
| `.data_aspect`, `.x_axis_formatter`/`.y_axis_formatter`, `.label_formatter`, `.custom_x_axes` | not in this release |

### Live plots

`MonotonicPlot` draws large, evenly spaced signals (telemetry, oscilloscope
and sensor views) at display resolution, whatever the sample count. A
`MonotonicGroup` lends the host's `MonotonicSource` for the frame; the plot
keeps no samples. Move the group's revision on by one and give the new
samples with `appended`: only they are reduced, and the window slides.

A plot may show several groups, sampled at other rates or starts: they
share its x axis, and each frame moves every group together in one renderer
call, so a live window slides by the same distance for all of them. The
channels of one source are lines of one group
([#618](https://github.com/shim9610/figgy/issues/618)).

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
| Zoom of x (scroll, pinch, `ScaleX`, a drag on the x tick labels) | The window's span changes and its right edge stays on the newest sample, wherever the pointer is |
| Pan back in x (a drag or scroll mostly along x, towards older samples), or a box zoom | The follow pauses: the window stays where it was put while samples keep arriving |
| Pan forward (nothing newer to reach) | Dropped: nothing moves and nothing is reported |
| Pan forward, while paused, until the right edge reaches the newest sample | The follow resumes there |
| Double click | The follow resumes, autoscaled |

`.follow(false)` starts a plot paused. `PlotResponse::following` reports
the state each frame and `MonotonicPlot::set_following(ctx, id, bool)`
sets it, so a host can draw a "Live" toggle; the `live_dashboard` example
has one. A selected sample keeps its index when the window slides past it
and loses its ring: `PlotResponse::selected_in_view` says so, and the plot
never clears it itself. An arrow key from such a selection moves to the
oldest sample the plot still keeps, just left of the window.

x navigation stays inside the source the host lends, from its first
sample to its newest: a zoom out stops when the whole source is shown, and
a pan back stops at the oldest sample.

`MonotonicBuffer` is a host-owned ring that does the bookkeeping:
`MonotonicBuffer::new(channels, start, interval).retain(max_samples)`,
`push(&[&chunk_of_channel_0, ...])` per chunk (one slice per channel; a
chunk of another channel count is refused with `Error::ChannelCount`), and
`MonotonicGroup::from_buffer(name, &buffer)` each frame. Past the cap a
push overwrites the oldest samples in place (no growth, no shifting, no
compaction); each push moves the buffer's revision on by one and is merged
as an append, and a push that replaced everything moves it by two, which
the plot reduces again.

```rust,ignore
let mut buffer = MonotonicBuffer::<f32>::new(1, 0.0, 1e-6).retain(100_000_000);
// Every frame:
buffer.push(&[new_samples.as_slice()])?;
MonotonicPlot::new("daq").show(ui, |plot_ui| {
    plot_ui.group(
        MonotonicGroup::from_buffer("daq", &buffer).line(MonotonicLine::new("ch0")),
    );
});
```

#### Retention

The plot shows what the host lends and nothing more, so how far a user
can look back is the host's choice. Keep a retention buffer apart from the
span shown, lend all of it as the source, and let the plot's x range
choose the view (`default_x_bounds` sets the first span; the plot's zoom
changes it). Size it by time or by memory: one `f32` channel at a rate of
R samples per second costs 4·R bytes per second, so a minute at 1 kHz is
240 kB and a minute at 1 MHz is 240 MB, per channel. Drop the oldest
samples from the front as new ones arrive and keep moving the revision on
by one with `appended`; the plot merges only the new samples. An append
never changes the x scale (M4), so a history that should grow on screen
(a fill-up) is lent with a revision that is not one on and no `appended`:
the plot reduces it all again, autoscaled while the user has not moved
the view. When the host drops samples, the next full reduction (after a
resize, a zoom or pan, or a revision that is not one on) reduces from what
is lent then, and a paused view over dropped samples shows nothing there
until the user moves it.

The live examples keep 100 million samples per channel by default in a
`MonotonicBuffer` (`support/retained.rs`): the history fills in chunks of 10M a frame, drawn
while it grows, then takes a million live samples a second and drops the
oldest. `live_dashboard` keeps three channels (1.2 GB of f32 on the host;
1259 MiB with the generation scratch), the gallery's live plot and
`monotonic_bench --demo` one (420 MiB). The GPU pool stays at 16 to 50
MiB: the plot keeps only its envelope. `--samples`, `--chunk` and
`--rate` change the sizes. Measured headless on lavapipe with
`monotonic_bench --case fill` (one channel, 100M, 1280×720):

| | Frame time |
|---|---|
| Fill in 10M chunks (10 frames; each reduces the history so far) | median 195 ms, max 322 ms, plus 129 ms to generate and push a chunk |
| Fill in 1M chunks (100 frames) | median 178 ms, max 342 ms, plus 13 ms to generate and push a chunk |
| Live appends at 1M/s over the whole 100M shown | median 49 ms, p95 60 ms |
| Zoom to an eighth, pan back and forth, zoom out to all of it | median 76 ms, max 368 ms |

lavapipe draws any plot in about 40 ms a frame here; a GPU adapter draws
the same frames in a fraction of that.

#### Threads

A live plot's full reduction (the first show, a resize, a zoom) splits
the samples in view over up to four threads (#962); a view of fewer than
about 4M samples stays on the thread that shows the plot. Set the most
threads once, at install: `FiggyContext::install(ctx, render_state,
FiggyOptions::default().with_monotonic_threads(2))`; `1` keeps every
reduction on egui's thread. Appends always run on it.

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
- **Angle labels** on both: `.angle_labels(AngleLabels::Auto)` (the
  default) keeps every label that fits and thins crowded ones;
  `AngleLabels::Hidden` draws none; `AngleLabels::Every(k)` keeps every
  k-th. On a numeric angle axis the spokes are the labelled angles, so
  they follow (`Every(2)`: a spoke every 60°); on a radar chart or a rose
  every category keeps its spoke and readouts still name it.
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
  figgy's publication look (depth cue, outlines, ambient occlusion). A drag
  orbits; a scroll or pinch zooms out and back in. The box is fitted to the
  plot at the default distance and never drawn larger, so its axes' labels
  stay on the plot: a zoom in stops at that first fit.
- The colour bar fits the values it colours and sits next to the box,
  following an orbit (the renderer places it, #578); a drag moves it from
  there. x, y and z fit the data with a 5 % margin on each, so a
  surface's peak stays off the box's lid (a 2D `Heatmap`, by contrast, is
  fitted tight to its cells).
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

`--demo` opens a live stream in an eframe window: the host's history
fills up in chunks of `--chunk` (default 10M) to `--samples` (default
100M), drawn as it grows, then live samples arrive at `--rate` per second
(default 1M) and the oldest are dropped. The top bar shows the samples
kept and the target, the spans kept and shown, the frame time, host
memory and the GPU pool: `cargo run --release -p egui_figure --example
monotonic_bench -- --demo`. `--case fill` runs it headless and prints the
fill, live and navigation frame times (see "Retention").

`--pattern ruler` draws a verification pattern instead, to check the plot
by eye at any zoom while it fills and slides: `y = i mod 100` over the
logical sample index `i` (the x axis), a 45° staircase at sample level
that fills `0..=99` exactly when zoomed out, with a spike of `100 + 20k` at
every multiple of `10^k` (`k` in 3..=8) on the tick that names its index.
A missing, repeated or shifted sample is a break in the staircase, at a
chunk's edge or where the ring wraps as anywhere. The top bar says how to
check it and shows the samples in view and the samples per pixel column;
the tooltip gives a hovered sample's index and value. `tests/ruler.rs`
checks the same drawing column by column against the formula, zoomed out,
at about one sample per column and zoomed in, across a chunk's edge, an
append's edge and the wrap point:

```sh
cargo run --release -p egui_figure --example monotonic_bench -- --demo --pattern ruler --rate 25000000
```

### Realtime updates

How the general widgets behave in the cases an app meets every frame,
beside egui_plot where it has the item (`examples/realtime_bench.rs`;
egui_plot is a dev-dependency of that example only). The common case is
fixed data under a moving view; a growing series belongs in
`MonotonicPlot`. Frame times are medians on lavapipe, a software
rasteriser, headless at 1280×720, 20–30 frames per row; a real GPU's
numbers come from `--report` below.

**Fixed data, moving view.** The data is uploaded once; every frame the
view moves by a scroll (pan) or a zoom of both axes, as a user's input
does, so the bounds are manual.

| Item | Points | `Plot` idle | `Plot` pan | `Plot` zoom | egui_plot idle | egui_plot pan | egui_plot zoom |
|---|---|---|---|---|---|---|---|
| `Points` | 10k | 14.8 ms | 54.7 ms | 44.2 ms | 23.3 ms | 24.7 ms | 20.4 ms |
| | 1M | 16.0 ms | 1,907 ms | 1,273 ms | 1,031 ms | 985 ms | 772 ms |
| `Line` | 10k | 13.6 ms | 45.4 ms | 44.3 ms | 16.3 ms | 17.9 ms | 17.0 ms |
| | 1M | 13.6 ms | 1,432 ms | 1,346 ms | 48.2 ms | 54.8 ms | 552 ms |
| | 10M | – | draws nothing (#592) | | | | |

An idle `Plot` costs the same at 1M points as at 10k: nothing is redrawn.
A moved view redraws every point, so on this adapter a pan of 1M points
takes 1.4–1.9 s, while egui_plot's line pans 1M points in 55 ms. Where
the time goes was broken down for changed data on #590 (the series draw
and the pick ink mask, #569); a view change takes the same path. These
are software-rasteriser numbers: the GPU work here runs on the CPU.

**Live data: `MonotonicPlot`.** A window of N samples sliding by 100 new
samples a frame (`examples/monotonic_bench.rs` goes further):

| Samples in view | 10k | 1M | 10M |
|---|---|---|---|
| `MonotonicPlot` | 45.7 ms | 62.2 ms | 86.3 ms |

**Polar spectrum.** An audio visualiser: a spectrum around the circle,
every bin written again each frame, on a `PolarPlot` (egui_plot has no
polar plot). The upload is 0.1–0.3 ms in every row.

| Filled line, bins | 360 | 1,024 | 3,600 | | |
|---|---|---|---|---|---|
| | 32.4 ms | 38.0 ms | 46.7 ms | | |
| **Rose, bars** | **16** | **36** | **64** | **128** | **256** |
| | 31.2 ms | 34.9 ms | 31.7 ms | 42.8 ms | 60.5 ms |

#### Worst case: every value replaced every frame

Every value is written again each frame, which re-uploads whole columns.
That happens when a simulation or a decoder produces a new frame of data
each time; a series that only grows belongs in `MonotonicPlot`. These
rows found #588 and #589. "Idle" is the same plot with its data left
alone.

| Scenario | Size | `Plot` median | `Plot` p95 | Column upload | `Plot` idle | egui_plot median | egui_plot p95 |
|---|---|---|---|---|---|---|---|
| `Points`, all rewritten | 10k | 58.8 ms | 70.6 ms | 0.41 ms | 12.5 ms | 18.1 ms | 21.4 ms |
| | 100k | 290 ms | 324 ms | 2.0 ms | 11.8 ms | 115 ms | 138 ms |
| | 1M | 2,243 ms | 2,520 ms | 15.4 ms | 12.5 ms | 986 ms | 1,018 ms |
| `Line`, 100 points appended | 10k | 64.5 ms | 85.3 ms | 0.38 ms | 11.4 ms | 15.5 ms | 20.2 ms |
| | 100k | 214 ms | 259 ms | 2.0 ms | 12.4 ms | 20.0 ms | 24.3 ms |
| | 1M | 1,479 ms | 1,693 ms | 17.0 ms | 12.3 ms | 45.0 ms | 49.0 ms |
| `Line`, window sliding by 100 | 10k | 45.6 ms | 52.8 ms | 0.27 ms | | 17.0 ms | 22.1 ms |
| | 100k | 215 ms | 267 ms | 1.8 ms | | 18.6 ms | 23.6 ms |
| | 1M | 1,488 ms | 1,739 ms | 17.4 ms | | 46.7 ms | 56.0 ms |
| `BarChart`, all values changing | 100 | 29.1 ms | 35.3 ms | 0.10 ms | 11.5 ms | 14.7 ms | 18.5 ms |
| | 10k | 689 ms | 799 ms | 0.30 ms | 11.8 ms | 108 ms | 126 ms |
| `Heatmap`, all rewritten | 256² | 123 ms | 141 ms | 41.6 ms | 12.0 ms | 76.0 ms | 87.0 ms |
| | 1024² | 556 ms | 651 ms | 457 ms | 12.3 ms | 762 ms | 822 ms |
| | 2048² | 1,928 ms | 2,206 ms | 1,819 ms | 12.3 ms | does not draw | |
| `Candles`, one appended | 1k | 22.4 ms | 28.8 ms | 0.59 ms | 11.1 ms | no item | |
| | 100k | 411 ms | 459 ms | 4.8 ms | 11.4 ms | no item | |
| `PolarPlot`, level by bearing as a filled `Line` | 36 | 32.9 ms | 39.6 ms | 0.59 ms | 12.3 ms | no polar plot | |
| | 360 | 32.3 ms | 39.7 ms | 0.55 ms | 11.7 ms | | |
| | 3,600 | 44.2 ms | 52.8 ms | 0.63 ms | 13.1 ms | | |
| `PolarPlot`, the same as a rose (`BarChart`) | 36 | 26.9 ms | 32.1 ms | 0.10 ms | 13.0 ms | no polar plot | |

Memory:

| Scenario | Size | `Plot` host data | `Plot` peak RSS beyond the data | figgy GPU memory | egui_plot host data | egui_plot peak RSS beyond the data |
|---|---|---|---|---|---|---|
| `Points` | 10k | 0.1 MiB | 196 MiB | 29 MiB | 0.2 MiB | 127 MiB |
| | 100k | 0.8 MiB | 264 MiB | 29 MiB | 1.5 MiB | 234 MiB |
| | 1M | 7.6 MiB | 851 MiB | 45 MiB | 15.3 MiB | 1,200 MiB |
| `Line`, appended | 10k | 0.3 MiB | 214 MiB | 29 MiB | 0.3 MiB | 115 MiB |
| | 100k | 1.3 MiB | 297 MiB | 29 MiB | 1.7 MiB | 119 MiB |
| | 1M | 11.6 MiB | 387 MiB | 45 MiB | 15.3 MiB | 127 MiB |
| `BarChart` | 100 | under 0.1 MiB | 187 MiB | 29 MiB | under 0.1 MiB | 113 MiB |
| | 10k | under 0.1 MiB | 217 MiB | 29 MiB | under 0.1 MiB | 133 MiB |
| `Heatmap` | 256² | 0.3 MiB | 192 MiB | 29 MiB | 0.5 MiB | 172 MiB |
| | 1024² | 4.0 MiB | 198 MiB | 29 MiB | 8.0 MiB | 692 MiB |
| | 2048² | 16.0 MiB | 324 MiB | 77 MiB | | |
| `Candles` | 1k | under 0.1 MiB | 187 MiB | 29 MiB | | |
| | 100k | 2.3 MiB | 260 MiB | 29 MiB | | |
| `PolarPlot`, line | 36 to 3,600 | under 0.1 MiB | 203–207 MiB | 29 MiB | | |

Where a changed frame goes at the small sizes, where the gap to the idle
frame matters for a dashboard. The stages were timed with temporary timers
that waited for the GPU after each stage, so its work is counted where it
was submitted; the last three columns are whole frames with a stage
skipped. Times in ms, one run each, and a run varies by a few ms:

| Scenario | Changed frame | Idle | Upload and document | Auto-fit | Axis raster (CPU) | Series draw | Pick ink mask | Frame without the ink mask | Frame without the auto-fit | Without both |
|---|---|---|---|---|---|---|---|---|---|---|
| `Points`, 10k | 50.6 | 12.5 | 0.8 | 1.6 | 2.7 | 15.6 | 16.6 | 35.6 | 44.2 | 29.3 |
| `Line`, 10k appended | 64.9 | 11.4 | 0.8 | 2.1 | 2.6 | 20.3 | 22.9 | 45.7 | 44.1 | 31.2 |
| `BarChart`, 100 | 33.3 | 11.5 | 0.4 | 1.5 | 6.5 | 4.0 | 5.8 | 27.6 | 25.6 | 16.2 |
| `Candles`, 1k | 24.2 | 11.1 | 0.9 | 0.3 | not redrawn | 3.3 | 6.3 | 18.8 | 23.3 | 17.3 |
| `PolarPlot` line, 360 | 34.9 | 11.7 | 0.8 | 1.2 | 4.0 | 2.4 | 9.7 | 23.7 | 25.5 | 16.3 |

What the numbers say:

- **On this adapter egui_plot is faster in every scenario but the 1024²
  heatmap**: about 2–3 times for the scatter, 4 times (10k) to 33 times
  (1M) for the line, 2–6 times for the bars. These are software-rasteriser
  numbers. `Plot` draws on the GPU, and here the GPU is the CPU: at 1M
  points the main thread waits in the renderer's prepare (the pick ink
  masks) and in the frame's submit. They do not say how the two compare on
  a hardware GPU; the demo below measures that.
- **A changed frame is a full redraw.** An idle `Plot` frame is about
  12 ms at every size. A frame after a change is 22–65 ms at the smallest
  sizes of the scatter, line, bars and candles, and grows with the size,
  whatever the size of the change: one appended candle or 100 appended
  points redraw the whole series.
- **The pick ink mask costs about as much as the series draw.** After a
  data change the renderer draws the series for the display and again for
  the pick ink mask
  ([#569](https://github.com/shim9610/figgy/issues/569) found the same on
  a monotonic slide). Skipping the mask takes 5–19 ms off these frames.
- **A fit costs a few milliseconds when it moves the bounds.** These
  rows were measured before `AutoFit`, when automatic bounds were fitted
  after every revision. Now a plot asks for a fit only when its `AutoFit`
  policy says the data calls for one (`Grow` by default: the data left
  the bounds shown); bounds the host fixes with both `default_x_bounds`
  and `default_y_bounds`, and bounds the user chose, are never fitted.
  The fit itself is 0.3–2.1 ms; when it moves the bounds the axis layer
  is rasterized again on the CPU (2.6–6.5 ms), and the frame as a whole
  was 6–21 ms longer than with the fit skipped.
- **Appended candles left the view in these rows**
  ([#591](https://github.com/shim9610/figgy/issues/591), fixed in
  figgy-renderer 0.19.4). The renderer's whole-chart fit took no range
  bars, so the candle rows above are frames whose new candles were drawn
  outside the plot; the fit now takes them.
- **The upload is not the cost for items of a few columns.** Two columns
  of 1M values upload in 15–17 ms, about 8 ns per value, of a 1.5–2.2 s
  frame. At 1M, `Plot::show` as a whole takes 64–67 ms of the frame; the
  part outside the upload was not broken down.
- **The upload is the cost for a heatmap**
  ([#588](https://github.com/shim9610/figgy/issues/588)). A heatmap's
  field is one column per x position, so a frame replaces `W + 2` columns.
  Writing the values takes 0.7 ms, 8.9 ms and 34 ms at the three sizes; the
  rest of the 42 ms, 457 ms and 1,819 ms is per-call work in the
  renderer's `upsert_column`, which copies the column pool's slot table on
  every call. The cost grows with the square of the column count.
- **A bar chart of 10k categories spends its frame on the category axis**
  ([#589](https://github.com/shim9610/figgy/issues/589)): the upload is
  0.3 ms, and the renderer measures and rasterizes the axis on the CPU
  after every change.
- **An item has one revision.** A change re-uploads every column of the
  item: a scatter's x with its y, a heatmap's x and y with its field.
- egui_plot's `Heatmap` does not draw the 2048² field: its 4.2M tiles need
  a 336 MB vertex buffer, above wgpu's default 256 MiB buffer limit.
  egui_plot has no candle item and no polar plot.

**Method.**

- lavapipe (llvmpipe, LLVM 20.1.2, 4 cores), a release build, a 1280×720
  frame at 1 pixel per point, rendered headlessly through egui_kittest's
  wgpu renderer. One run per row, each in its own process: 120 measured
  frames after 3 settling frames; 20 frames for egui_plot at 1M points and
  at 1024².
- A frame time is egui's pass, the plot's work, the GPU's work and the
  readback of the frame together. The host's own rewrite of its data runs
  before the clock starts.
- The column upload is the span from the plot's first look at an item's
  column to the end of the last column's write into the renderer's staging
  buffer, taken by wrapping the host's `ColumnSource`s. It covers every
  `upsert_column` call of the frame but the last one's commit.
- The host holds `f32` columns (`f64` for the line's and the candles' x)
  for figgy and egui_plot's own types for egui_plot: borrowed
  `PlotPoint`s, and a `Vec` of bars or of tile values built every frame,
  as its `BarChart` and `Heatmap` take them by value.
- Memory is read as for the live plot above: `VmHWM` less the host's data and
  the process's memory before the run. An egui_plot case runs without
  figgy installed. figgy GPU memory is the renderer's own count.

Reproduce one row headless (`--scenario
scatter|line|bars|heatmap|candles|polar|monotonic`, `--n` the size,
`--drive idle|pan|zoom-x|zoom|rewrite`, `--case egui_plot` for egui_plot):

```sh
cargo run --release -p egui_figure --example realtime_bench -- \
    --scenario line --n 1000000 --drive pan --frames 30
cargo run --release -p egui_figure --example realtime_bench -- \
    --scenario line --n 1000000 --drive pan --frames 20 --case egui_plot
```

The runs above are headless, on the adapter egui_kittest picks, which is
a software adapter where there is one (lavapipe, WARP on Windows). Two
windowed modes measure a machine's own GPU instead, with vsync off, on any
platform. A windowed frame time is the time from one frame's start to the
next, less the host's own update of its data.

The windowed modes raise the device's limits for the large rows (see
[Large data](#large-data)); `--default-limits` keeps eframe's. Every mode
prints the plot's error, and the windows show it in red and name the
pool's ceiling in the top bar.

Host RAM: the 80M rows build the data in host memory first, a 640 MB
`f64` x column alone, so allow about 4 GB free for them.

`--report` runs every row, each in its own process and window: the view
and idle rows for `Points` and `Line` at 10k, 1M, 10M and 80M points, the
`MonotonicPlot` rows, the polar spectrum and the worst case, both plots
where each has the item. It writes `realtime_report.md` (`--out <path>`
for another file) with the adapter and its limits at the top, after every
row, and prints the file's name at the end. A row is up to `--frames`
frames (120) or `--seconds` (15); a refused upload, a panic or a row far
over its time is written into the row, and the run goes on. In
PowerShell:

```powershell
cargo run --release -p egui_figure --example realtime_bench -- --report
```

`--demo` opens one row and keeps it running. The top bar shows the
adapter and the pool's ceiling, the row, and the median and p95 frame and
the median upload over the last 120 frames. Tab, or the button, switches
between `Plot` and egui_plot on the same data where egui_plot has the
item; Space pauses the drive; D steps to the next drive. A demo's
candles are summarised as the widget does by default, with the period in
the legend; `--no-summary` draws every candle, as the measured rows do
(`--summary` summarises a measured row):

```powershell
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario line --n 1000000 --drive pan
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario scatter --n 1000000 --drive zoom
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario line --n 10000000 --drive pan
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario monotonic --n 10000000
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario polar --n 1024
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario candles --n 200
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario candles --n 200 --no-summary
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario polar --mode rose --n 64
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario heatmap --n 1024 --drive rewrite
```

### Large data

A plot's data has a ceiling the host sets
([#592](https://github.com/shim9610/figgy/issues/592)). figgy keeps every
column of a context in one GPU buffer bound as one storage binding, at
the width of its values (4 bytes for `f32`, 8 for `f64`), so the context
holds what the device's `max_storage_buffer_binding_size` allows. eframe
requests wgpu's default limits, 128 MiB: 33.5M `f32` values or 16.7M
`f64` values in all, a single `f64` line of 8.39M points. Past it the
upload fails, `PlotResponse::error` says so and the plot draws nothing; a
10M-point `f64` line does that on any eframe app with default limits. A host that needs more raises `max_storage_buffer_binding_size`
and `max_buffer_size` to the adapter's in its device descriptor
(`WgpuSetupCreateNew::device_descriptor`), as `realtime_bench`'s windowed
modes do, with `egui_figure::raise_data_limits`:

```rust,ignore
if let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
    let base = setup.device_descriptor.clone();
    setup.device_descriptor = std::sync::Arc::new(move |adapter| {
        let mut descriptor = base(adapter);
        descriptor.required_limits =
            egui_figure::raise_data_limits(descriptor.required_limits, adapter);
        descriptor
    });
}
```

`FiggyContext::capacity()` says how many values the device lets the
context hold and how many it holds now, counted in `f32` values (an `f64`
value counts twice). A refused upload reports
`Error::UploadRefused` (the item and the renderer's reason), drawn in the
plot's rectangle in egui's error colour (`.show_errors(false)` leaves the
drawing to the app). The plot does not try the same data again: it
reports the refusal each frame until an item's revision or length
changes. A `MonotonicPlot` is not bound by this: it uploads only its
envelope, four values per pixel column and channel.

Plots that are not shown keep their GPU data, so switching tabs costs
nothing. When an upload would not fit, the context frees the plots and
pies not shown this frame, least recently shown first, until it fits; it
refuses only if it still does not. `.keep_alive(true)` exempts a plot.
`FiggyContext::clear_unused()` frees every plot not shown this frame.
A freed plot keeps its bounds, hidden items, tool and selection, uploads
again from the host's data when shown, and reports
`PlotResponse::reloaded` on that frame. An item that goes frees its
columns at once.

## Input and interaction

Every binding below is the default; the right column says how to change
it. Nothing changes for a host that sets nothing.

| Input | Default | Change it with |
|---|---|---|
| Primary drag on the plot | Pans | `.primary_drag(DragAction::{Pan, BoxZoom, ZoomX, ZoomY, ScaleX, ScaleY, Lasso, BoxSelect, None})`; at run time `Plot::set_primary_drag(ctx, id, action)` or the toolbox |
| Secondary drag | Zooms to the dragged box | `.secondary_drag(DragAction::…)` (`allow_boxed_zoom(false)` is `.secondary_drag(DragAction::None)`) |
| Scroll | Pans | `allow_scroll(bool or [x, y])` |
| Ctrl + scroll, pinch | Zooms around the pointer | `allow_zoom(bool or [x, y])`; `.zoom_modifiers(ZoomModifiers::new(..))` for other keys |
| Ctrl + scroll over an axis's tick labels | Zooms only that axis, for the whole gesture (a layout that moves the plot under the pointer mid-zoom does not change the axis) | — |
| Primary drag on an axis's tick labels | Zooms that axis, right or down zooming in (as in egui_plot). Where the axis may not zoom (`allow_zoom` off for it, or `allow_axis_zoom_drag` off), it is a primary drag on the plot: the primary action, or nothing under `primary_drag_propagation(PassThrough)` | `allow_axis_zoom_drag(bool or [x, y])` |
| Secondary drag on an axis's tick labels | The secondary action, as anywhere on the plot: the axis zoom is the primary button's | `.secondary_drag(DragAction::…)` |
| Ctrl + Shift + scroll, Ctrl + Alt + scroll | Zoom only x, only y (egui's horizontal and vertical scroll modifiers) | `ZoomModifiers::x_only`, `y_only` |
| Double click | Returns to the automatic bounds | `allow_double_click_reset(false)` |
| Click a legend entry | Hides or shows its item | — |
| Click on data | Selects it: `PlotResponse::selected_data` | `.select(false)` turns the data selection off (no click, key or press pick); `click_propagation(Propagation::PassThrough)` leaves clicks to the parent |
| Hover | A GPU pick: `PlotResponse::hovered_data` and a tooltip. The tooltip names the item and the datum (`name #index`, `name [x, y]` for a heatmap cell) and its values, read from the columns the host lent this frame: `x` and `y` of a line or point (a live plot's kept sample), a bar's category and value, a histogram bin's edges and count, a heatmap cell's `x`, `y` and value, a box's five values, a candle's `x` and OHLC, a band's `x`, lower and upper. A summary candle (`name #first..=last`) and a host's own source given as `HostColumn(..)` show the name only. With nothing under the pointer it shows the pointer's `x` and `y` | `.hover(false)` asks no pick; `show_tooltip(false)` keeps the pick and drops the tooltip |
| Arrow keys, Escape | Step the selection, clear it | `key_propagation(..)`; off with `.select(false)` |
| Toolbox | Off | `.toolbox(true)`: Pan, Box, X, Y, Sx, Sy and Fit in the top right corner, sharing the run-time primary drag |
| `link_axis`, `link_cursor` | Off | Plots of one group share their bounds, or draw each other's cursor |
| Drag the title, legend, axes, labels, colour bar, plot area, annotations | Locked | `.edit_decorations(true)` (see below) |

With `.hover(false)` and `.select(false)` together a plot never asks the
renderer for a pick, for a display-only chart. On figgy-renderer 0.19 the
chart's prepare still draws its pick ink; renderers that draw it on
demand (#569) then draw none.

The drag actions: `Pan`; `BoxZoom` zooms to the dragged box; `ZoomX` and
`ZoomY` zoom that axis to the dragged span (a box on one axis); `ScaleX`
and `ScaleY` scale that axis continuously while the drag moves, about the
point it started at (right or down zooms in), as a drag on that axis's
tick labels does; `None` leaves the drag to nothing. On a live plot a
`ScaleX` keeps the right edge on the newest sample and a `ScaleY` never
pauses the follow.

`Lasso` and `BoxSelect` select rows (#684): the widget draws the lasso or
box while you drag, and on release the GPU selects the rows of the plot's
point and line series drawn inside it and highlights them. Shift adds to
the selection, Alt subtracts from it, Shift + Alt keeps the rows in both,
and Escape clears it. Series the selection does not take (bars, heat maps,
3D, a live plot) keep none. `PlotResponse::interaction.region_selected`
says the selection changed; read the rows of one series, without a copy,
with `FiggyContext::region_selection(id, "item0", |rows| ..)`. New data
uploaded for the plot drops the selection, as it drops a pick.

`PlotResponse::primary_drag` reports the drag action in effect, and an
app can drive its own toolbar with `set_primary_drag` and
`reset_primary_drag`; the built-in toolbox uses the same state.

### Which inputs reach the parent

Each input kind has a `Propagation`: `ConsumeWhenUsed` (the default for
all), `PassThrough` or `AlwaysConsume`. Set them together with
`.input_policy(InputPolicy::default().scroll(..).keys(..))` or one at a time
with `.scroll_propagation(..)`, `.zoom_propagation(..)`,
`.primary_drag_propagation(..)`, `.secondary_drag_propagation(..)`,
`.click_propagation(..)`, `.double_click_propagation(..)` and
`.key_propagation(..)`, on every widget (`PieChart` takes the click, drag
and key kinds).

| Kind | `ConsumeWhenUsed` | egui mechanism |
|---|---|---|
| Scroll | Taken on the axes the view moved; an axis `allow_scroll` turns off, or a live plot's limit, is left to the parent | The widget zeroes those axes of `InputState::smooth_scroll_delta` (`ui.input_mut`); a `ScrollArea` reads it after its contents |
| Zoom | Used when the view moved | egui keeps `zoom_factor_delta` private, so a zoom cannot be hidden from a parent that reads `zoom_delta()`; with egui's modifiers it never reaches a `ScrollArea`'s scroll. A wheel zoom on the widget's own modifiers is taken from `smooth_scroll_delta` |
| Primary and secondary drag, click, double click | Taken while an action is bound | The response's `Sense` (`click_and_drag`, `click`, `drag` or `hover`): egui senses per widget, so a drag passes through only when both buttons' drags do |
| Keys | The arrow keys and Escape the widget acted on | `InputState::consume_key` |

Inside a `ScrollArea`, the default lets the wheel pan the plot and keeps
the page still; `.scroll_propagation(Propagation::PassThrough)` lets the
page scroll over the plot, and `.allow_scroll([true, false])` passes the
vertical wheel while keeping horizontal panning.

`PlotResponse::interaction` reports what the widget did this frame:
`view_changed`, `tool_changed`, `picked`, and `consumed` per input kind.
`examples/custom_input.rs` shows an app-side toolbar and a plot in a
scroll area with a propagation switch.

The typesetting is locked by default: the title, legend, axes and their
titles, tick labels, colour bar, plot area, annotations and slice labels
take no pointer and show no selection box, and a drag that starts on one
pans (or orbits) as a drag on the plot does. Pan, zoom, box zoom, reset,
hover, data selection, the arrow keys, a legend click and the live
Live/Paused toggle work either way. `.edit_decorations(true)` unlocks the
typesetting on any plot widget, `PieChart` included;
`allow_plot_area_edit(true)` unlocks the plot area alone.

On a live plot, a pan or zoom of x reduces the visible samples from the
lent source at the new range, and a pan back pauses its follow (see "Live
plots"). On a `PolarPlot` or `RadarChart` a zoom or
a scroll zooms the radius and a double click resets it (the angle has
nothing linear to pan); unlocked, the radius label ray turns when dragged
and each category label drags. On a `PieChart`, a hover lifts the slice, a click
selects it, the arrow keys step ring by ring, and, unlocked, the title,
the pie (moved, or resized by its handles) and the slice labels drag. On a
`Plot3D` a drag orbits the camera, a scroll or a pinch moves it closer or
farther, and a double click returns to the builder's camera and the fitted
ranges. A hover or click picks what the pixel shows: a surface cell
(`DataIndex::Cell`), a point or a line vertex (`DataIndex::Point`) or a
floor contour; the arrow keys step the selection, and, unlocked, the
title, legend, colour bar, axes and labels drag. A polar plot, a radar
chart and a 3D plot have no toolbox, drag actions, tick-label drag or
linked axes and cursors: those builders are on `Plot` and `MonotonicPlot`
only.

## Styles, DPI and export

`.style(FiggyStyle::from_visuals(&visuals))` maps egui's panel fill, text
colour, strokes and text size into the chart; `FiggyStyle::named(..)` picks
one of figgy's theme families. The chart is drawn in the display's
physical pixels (`pixels_per_point`). `egui_figure::export_png(ctx,
response.id, ExportScale::X1)` exports a plot at its size in points, `X2`
at twice that; `MonotonicPlot::export_png` takes the groups' sources.
`export_svg` and `export_pdf` (and `MonotonicPlot::export_svg` /
`export_pdf`) write the same document as SVG or a one-page PDF; their last
argument edits the renderer's `ExportOptions` after the widget has set the
scale and background, for a size on paper, the data as vector marks, or
text as text:

```rust,ignore
use egui_figure::renderer::{PaperSize, VectorData};

// 85 mm wide, as a journal column; the height follows the plot.
let pdf = egui_figure::export_pdf(ctx, response.id, ExportScale::X1, |options| {
    options.paper = Some(PaperSize::width_millimetres(85.0));
    options.vector_data = VectorData::Marks;
})?;
```

An export is what the screen shows: the same ink (a plot with no host style
draws in egui's dark or light ink, and exports in it), and the same
background. Where the chart's own background is transparent, the PNG is
filled with the `Ui`'s panel fill the widget was last shown on, not left
transparent; a host that wants a transparent PNG gives the plot a style
with a transparent background and the panel's fill under it.

## Settings beyond the builders: `configure`

The builders cover what egui_plot has. Everything else the renderer can
draw is one door away: `configure` lends the document the widget built,
by `&mut`, after the widget has written it (#971). On the widget's `Ui`
(`PlotUi`, `PolarPlotUi`, `RadarUi`, `Plot3DUi`, `MonotonicPlotUi`) it is
the renderer's `Config`, on `PieUi` its `RadialChart`, and on each item its
`SeriesConfig`. The types are the renderer's, re-exported as
`egui_figure::renderer`.

```rust,ignore
use egui_figure::renderer::config::{AxisBreak, AxisBreaks};
use egui_figure::renderer::data_config::{CellBorder, CellGaps, FieldFillConfig};
use egui_figure::renderer::{Color, DataRenderType, FillPattern, FillPatternKind};

Plot::new("expression").show(ui, |plot_ui| {
    // A broken y axis: 40..900 cut out.
    plot_ui.configure(0, |config| {
        config.left_y.breaks =
            Some(AxisBreaks::new().with_ranges(vec![AxisBreak::new(40.0, 900.0)]));
    });
    // A heat map's cell borders and a gap after the third column.
    plot_ui.heatmap(Heatmap::new("cells", &xs, &ys, columns).configure(0, |series| {
        if let DataRenderType::Field(field) = &mut series.render_type {
            let fill = field.fill.get_or_insert_with(FieldFillConfig::new);
            fill.cell_border = Some(CellBorder::new(Color::WHITE, 1.0));
            fill.cell_gaps = Some(CellGaps::new(vec![3], vec![], 4.0));
        }
    }));
    // Hatched bars.
    plot_ui.bar_chart(BarChart::new("counts", &counts).configure(0, |series| {
        if let DataRenderType::CategoryBars(bars) = &mut series.render_type {
            bars.style.pattern = Some(FillPattern::new(FillPatternKind::Diagonal));
        }
    }));
});
```

- **When it runs.** On the frames the widget writes its document: the
  first show, a change of its builders, items or style, an egui theme
  switch, and a change of the edit's `revision` (the first argument).
  Change the revision when what the edit writes changes; between writes the
  closure is dropped unrun, so a frame costs nothing.
- **Nothing is copied.** The edit writes into the one document the renderer
  holds; the widget keeps only the revision. No setting lives twice.
- **What stays the widget's.** Where the chart is drawn (an edit of the
  chart area is undone), the series' ids (an item's edit cannot rename its
  series), the axes' ranges (the fit and the user's navigation own them:
  use `default_x_bounds` and `include_x`) and, without a host style, the
  chrome's colours. A live plot's x mapping moves only through its sources
  (M4): an edit that would move it is refused.
- **A refused edit** is the widget's error (`Error::Renderer`), shown in its
  rectangle while the host keeps it; the widget draws its own document
  meanwhile.
- **Navigation follows the axes.** Pan, zoom, box zoom and the pointer's
  readout read the document's axes, so a logarithmic, probability or broken
  axis set through `configure` pans and zooms about the pointer, and the
  pointer reads no value inside a broken axis' gap.

## Figures: the renderer's chart builders

`Figure` shows a chart whose whole document a builder writes: the
renderer's 34 bio charts (`renderer::bio`: volcano, Manhattan, oncoprint,
Circos, genome tracks, mirror spectra, …) or a host's own builder with the
same signature. The host lends its columns, which return the ids the
builder takes, and hands over the builder:

```rust,ignore
use egui_figure::Figure;
use egui_figure::renderer::bio::Volcano;

Figure::new("volcano").show(ui, |fig| {
    let fold = fig.column("fold", revision, &fold);
    let log_p = fig.column("log_p", revision, &log_p);
    fig.build(revision, move |renderer, width, height| {
        Volcano::new(fold, log_p).build(renderer, width, height)
    });
});
```

- **Columns** are lent each frame with `column`, `ragged` (a polygon or a
  curve per group) and `tree` (parent indices), each with a revision, as
  plot items are: uploaded once to the GPU pool when the revision or the
  length moves, freed when a frame stops lending them. The builder reads
  only their statistics; nothing is copied.
- **The builder runs** on the first show, when its `revision` or a lent
  column moves, and when the widget's size in points changes (builders
  size text and tracks by the chart). It owns the text, series colours and
  ranges; the chrome's ink follows egui's visuals.
- **Interaction** is a plot's: hover, the readout, click selection, the
  arrow keys, pan, zoom, box zoom, double click back to the builder's
  ranges, the toolbox, and PNG, SVG and PDF export. A drag or wheel over a
  docked panel (a genome track, the lower half of a mirror spectrum) moves
  that panel's axes; an axis it links to the main panel moves both.
- **The host's own layer**: `text`, `note`, `hline`, `vline`, `span` and
  `arrows` draw over the builder's annotations, and `configure` edits the
  builder's document on the frames it is written, as on a plot.
- **Feature**: the renderer's builders need the crate's `bio` feature, off
  by default so an app without bio charts stays light:
  `egui_figure = { version = "…", features = ["bio"] }`. `Figure` itself,
  with a host's own builder, needs none.

## Maps

`MapPlot` (feature `map`, off by default) draws a map chart from the
tiles of one archive the host owns: `figgy-geo`'s `PmTilesSource` (an
archive in memory), `PmTilesRanges` (one fetched by byte ranges) or the
host's own `MapSource`.

```rust,ignore
use egui_figure::MapPlot;
use egui_figure::renderer::{Color, MapCamera, MapLayerStyle};

let source = figgy_geo::PmTilesSource::open("world.pmtiles")?;
MapPlot::new("world")
    .default_camera(MapCamera::new(127.0, 37.5, 4.0))
    .show(ui, &source, |map| {
        map.configure(style_revision, |doc| {
            doc.layers = vec![MapLayerStyle::new(0).with_fill(Color::from_rgb8(200, 210, 190))];
        });
        map.text(Text::new("seoul", [126.98, 37.57], "Seoul")); // [longitude, latitude]
    });
```

- **Tiles** are lent to `show` every frame and never kept: each tile in
  view is copied once into the renderer's GPU tile arena. Tiles the source
  answers `Pending` for draw their nearest ancestor;
  `FiggyContext::map_pending(id, |ids| ..)` lends their ids so the host
  fetches them, and the widget looks again shortly.
- **The document** (layer styles, title, legend, scale bar, highlight,
  background) is the renderer's `MapConfig`, set through `configure`. A
  title or scale bar left at the model's default colour takes the `Ui`'s
  text colour.
- **The camera** is the widget's: a drag pans, the wheel or a pinch zooms
  about the pointer, a double click returns to `default_camera`.
  `FiggyContext::map_camera` reads it and `set_map_camera` moves it.
- **Interaction**: hover (`DataIndex::MapFeature { layer, feature }`, the
  pointer's longitude and latitude in `PlotResponse::pointer`), click
  selection with the document's highlight, the arrow keys (features
  left and right, layers up and down), Escape. With `edit_decorations`
  the title, legend, scale bar, the map's area (from its edges), labels
  and the host's annotations move.
- **Export**: `MapPlot::export_png(ctx, id, scale, &source)` at 1x or 2x,
  with the source lent to the export. Maps have no SVG or PDF export.
- **Plot items over the map**: `map.plot(|plot| ..)` takes the items of a
  `Plot` (points, lines, bands and the rest) with x the longitude and y the
  latitude in degrees:

  ```rust,ignore
  MapPlot::new("world").plot_legend(Legend::default()).show(ui, &source, |map| {
      map.plot(|plot| {
          plot.points(Points::new("cities", &lons, &lats).radius(4.0));
      });
  });
  ```

  They follow the map's view (the renderer's map link, the map owning it:
  a drag still pans the map), are picked before the map's features
  (`DataIndex::Point` with the series id `item0`, ...), and hold one
  selection with the map: a click on a datum ends the feature's, a click
  on a feature ends the datum's. The arrow keys step the items' selection
  while they hold one. Their document has a Web Mercator y axis and no
  axes, grid or background; `plot.configure(rev, |config| ..)` edits it.
  `plot_legend` shows their legend, which moves with `edit_decorations`.
  Text, notes, lines and arrows added through the `PlotUi` join the map's
  annotations. The export draws them over the map.

## Widgets

Each chart kind gets its own widget in egui_plot's style; the crate does
not hand out the renderer, and lends the chart document only to
`configure` (#566, #971). The planned
widgets are all here: `Plot`, `MonotonicPlot`, `PolarPlot`, `RadarChart`,
`PieChart` and `Plot3D`, with `Figure` for the renderer's chart builders and `MapPlot` for maps. Follow-ups are tracked on #566.

## Examples

```sh
cargo run -p egui_figure --example gallery
cargo run -p egui_figure --example live_dashboard
cargo run -p egui_figure --example custom_input
cargo run --release -p egui_figure --example monotonic_bench -- --demo
cargo run --release -p egui_figure --example realtime_bench -- --demo --scenario line --drive pan
cargo run --locked --manifest-path examples/egui/Cargo.toml --example egui_embed
```

The commands run inside a clone of this repository. To copy an example
into an app of your own, add what it uses directly besides `egui_figure`
and `eframe`: `egui = "0.38"`, and for some `egui-wgpu = "0.38"` and
`wgpu = "30"`; the two benchmarks also draw with `egui_plot = "0.39"`.

`custom_input` configures input from the app: a toolbar choosing what a
left drag does, a help panel listing the plot's bindings as configured,
and a status line naming the input the plot took or left to the page.

`gallery -- --capture <dir>` takes the window's own screenshots in dark
and light (the images above; under a virtual display, run it with
`xvfb-run`). `live_dashboard -- --capture <dir>` renders a dashboard of
three channels at 2 kHz headlessly in dark and light.

## License

MIT OR Apache-2.0.

# Monotonic-x lines / 단조 x 선

A monotonic-x line chart draws large, evenly spaced signals, such as a data
acquisition recording or a live sensor feed, as lines at display
resolution. All channels of a group share one x grid: sample `i` is at
`x = start + i × interval`, with `interval > 0`. For each pixel column the
chart keeps four of the column's samples, the first, the lowest, the
highest and the last (the **M4** reduction), and draws the line through
them. The image looks like a line drawn through every sample (see
[Accuracy](#accuracy)), and the cost of a frame depends on the plot width
and the number of channels, not on the number of samples.

The chart draws lines, optionally filled to a baseline. A scatter plot
would lose the points between the four kept samples of a column, so it is
not offered.

Your samples stay in your memory. You lend them, as a `MonotonicSource`, to
each call that reads them, and the chart holds no reference to them after
the call returns. What the chart keeps for each group is its **envelope**:
the kept points of every pixel column of every channel.

The source types and the envelope are in `model::monotonic` (re-exported by
`figgy-renderer` as `renderer::monotonic`). The chart calls are on the
renderer's `MonotonicChart`. The browser product offers the same calls on
typed arrays: see
[Monotonic-x lines in WASM.md](https://github.com/shim9610/figgy/blob/master/crates/renderer/WASM.md#monotonic-lines).

## Quick start

```rust,ignore
use renderer::{MonotonicGroupRef, MonotonicRange};
use renderer::{MonotonicAppend, MonotonicSlices, SeriesConfig};

// One series per channel; both read group "daq".
let series = vec![
    SeriesConfig::monotonic_line("ch0", "daq", 0).label("channel 0"),
    SeriesConfig::monotonic_line("ch1", "daq", 1).label("channel 1"),
];
let id = renderer.register_monotonic_chart(config, series)?;

// The full call: the whole data with its grid. `Autoscale` fits both axes.
let channels = [ch0.as_slice(), ch1.as_slice()];
let source = MonotonicSlices::new(0.0, 1e-3, &channels);
let mut daq = renderer.monotonic_chart(id)?;
daq.set_monotonic("daq", &source, MonotonicRange::Autoscale)?;

// New samples only. `sliding` keeps the window's length and scrolls it.
let fresh = [new0.as_slice(), new1.as_slice()];
daq.append_monotonic("daq", &MonotonicSlices::new(0.0, 1e-3, &fresh),
    MonotonicAppend::sliding())?;

// A zoom is a full call at the new x range.
daq.set_monotonic("daq", &source, MonotonicRange::X { min: 0.0, max: 2.0 })?;

// A resize or a layout fit takes the groups' sources too.
let groups = [MonotonicGroupRef::new("daq", &source)];
daq.resize(chart_area, None, Some((width, height)), &groups)?;
```

[USAGE.md](https://github.com/shim9610/figgy/blob/master/crates/renderer/USAGE.md#monotonic-x-lines)
has the same example with the editor, drawing and export.

The playground in `tools/playground` has a worked example, the scene
"Monotonic x (recorded channels)": four channels of 200 000 samples each.
The scene keeps its samples and lends them on every call that takes a
source.

## Lending the samples

A `MonotonicSource` describes one group: its grid (`start()`, and
`interval()`, finite and positive), `len()` samples in each channel, and
`channel_count()` channels. It is borrowed for one call. Two built-in
sources cover the usual layouts:

| Source | Channel `n`, sample `i` |
|---|---|
| `MonotonicSlices::new(start, interval, &[&[T]])` | `slices[n][i]` |
| `MonotonicInterleaved::new(start, interval, values, stride, columns)` | `values[i * stride + columns[n]]` |

- `MonotonicSlices` takes one slice per channel. When the slices differ in
  length, it lends their common length and the call reports `truncated`.
- `MonotonicInterleaved` takes one sample-major buffer with `stride` values
  per frame, and channel `n` reads frame column `columns[n]`. Columns that
  no channel names, such as a timestamp, are skipped. A trailing partial
  frame counts once it is complete. `new` returns a `Result`: it fails with
  `InvalidStride` for a zero stride and with `InvalidColumn` for a column
  outside the frame.
- The element type `T` is `f64`, `f32`, `i32`, `i16`, `u16` or `u8`, so raw
  integer samples can be lent as they are, without converting them to
  `f64` first.
- A NaN or infinite float is a gap in the line. Integers have no gaps.

For another layout, such as a ring buffer, implement `MonotonicSource`
yourself. `lend(range, visit)` passes the requested samples to `visit` as
contiguous runs (`MonotonicRun::slices` or `MonotonicRun::interleaved`), in
order, with no gaps or overlaps. A ring buffer lends a wrapped range as two
runs.

## The chart

Register a chart with monotonic series through
`Renderer::register_monotonic_chart(config, series)`. It returns a
`MonotonicChartId`, and `Renderer::monotonic_chart(id)` lends a
`MonotonicChart` with the chart's calls. The chart may hold ordinary
series too, but no Feynman series: registration and `set_series` refuse
one with `FiggyError::InvalidSeriesConfig { series_id, kind:
RuleKind::MonotonicFeynman }` ("a monotonic chart takes no Feynman
series", [#468](https://github.com/shim9610/figgy/issues/468)) and change
nothing. A diagram's drags
are general chart calls, so it lives on a general chart.

Each channel you draw is its own series, with its own id, label, colour,
style and legend entry. `SeriesConfig::monotonic_line(id, group, channel)`
builds one: a `DataRenderType::MonotonicLine(MonotonicLineSeries { group,
channel, line })`. Series that name the same group share its source; a
series draws channel `channel` of it, counted from 0. In JSON the series is
`{"MonotonicLine": {"group": .., "channel": .., "line": {..}}}`.

The document never holds the samples. A series' `x_column` and `y_column`
name the two pool columns the chart draws its envelope from, and the helper
names them `<id>.monotonic.x` and `<id>.monotonic.y`. Only the chart writes
them: writing or removing one yourself fails with `ReservedColumnId`, and
so does any other series that reads one, in this chart or another.

The document must suit the reduction, or the chart refuses it:

- The line is linear (`line.interpolation` is `Linear`). A monotonic line
  has no markers.
- The line may be filled to a baseline, `line.fill =
  Some(LineFill::ToBaseline(b))` (the helper `.fill_to(b)`, with
  `.fill_color(c)` for its colour,
  [#532](https://github.com/shim9610/figgy/issues/532)). The fill is the
  ordinary line fill drawn under the envelope: the area between the kept
  polyline and `y = b`, composited like any series fill (every fill of the
  panel first, then every line). A fill to another series
  (`LineFill::ToSeries`) is refused with `RuleKind::MonotonicFill`.
- The x axis is linear, numeric and unbroken. A logarithmic, probability,
  categorical or broken x axis is refused.
- The chart is a rectangular 2D chart. Polar, ternary, parallel and 3D
  charts are refused.

The general chart calls (`ChartMut::set_config`, `ChartMut::set_state`,
`ChartMut::set_view_state`, `ChartMut::set_display`, `ChartMut::hold_display`, the
auto-fit calls, streaming and the rest) take a `ChartId`. A monotonic chart
never hands one out, so the compiler rejects any attempt to apply them to
it, and monotonic charts do not appear in `chart_order()`. In the other
direction, `register_chart`, `ChartMut::set_series`, `ChartMut::set_state` and
`ChartMut::begin_replace_columns` refuse a monotonic line series
(`MonotonicGeneralChart`).

## Calls

The **x-to-pixel mapping** decides which pixel column each sample falls in:
the x range, the plot's width in device pixels, and the x scale, breaks and
direction. Since the chart holds only the envelope, a change of the
mapping needs the samples again. Four calls change it, and each takes the
source:

| `MonotonicChart::` | Source | What it does |
|---|---|---|
| `set_monotonic(group, &source, range)` | the whole data | Reduces the group from scratch and sets its x range. |
| `append_monotonic(group, &new, MonotonicAppend::new(sliding))` | the new samples only | Adds samples; with `sliding`, scrolls the window. |
| `set_monotonic_groups(&[MonotonicGroupRef], range)` | each group's whole data | `set_monotonic` for several groups on one x axis at once (#618); autoscale fits the union of their spans. |
| `append_monotonic_groups(&[MonotonicGroupRef], MonotonicAppend::new(sliding))` | each group's new samples | `append_monotonic` for several groups; a slide moves every group by one x distance, the largest span of new samples. |
| `resize(chart_area, plot_area, surface, &[MonotonicGroupRef])` | each moved group's | Resizes the chart, the plot or the display. |
| `fit_layout(&[MonotonicGroupRef])` | each moved group's | Fits the layout to the labels and titles. |

Everything else works without the source: the document editor
(`edit_config`), `set_series` (a style, a channel, a group, series added or
removed), `step_selection`, `set_selection`, `pick_data`, `pick`,
`prepare_picking`, `remove`, drawing, and an export at the screen's scale.
The envelope is in data units, so changing the y range or y scale, colours,
the line's width and style, titles, ticks, the legend or annotations needs
no source.

### `set_monotonic`: the full call

`set_monotonic(group, &source, range)` reduces every series that names
`group` from scratch, at the mapping its panel is drawn at, and is the only
call that sets the x range. `range` is one of:

- `MonotonicRange::X { min, max }`: this x range, written to the x axis the
  group's series are drawn against. The rest of the axis and the y range
  stay as they are. A zoom or a pan is a full call with the new range.
- `MonotonicRange::Autoscale`: the x range is set to the samples' span,
  `start ..= start + (len - 1) × interval`, with the tick plan an auto-fit
  uses. Each y axis the group draws on is fitted to the lowest and highest
  values that every monotonic series drawn on it keeps in the plot, of this
  group and of any other, padded by 5 % of the span on each side, so two
  channels, or two groups, on one axis both stay in view. A
  series on the base layer fits the panel's `left_y` (and its
  partner axis), an overlay series fits its overlay's own axes (its own x
  axis too while the overlay's `link_x` is off; the panel's `left_y` while
  its `link_y` is on), and a subplot series fits its subplot's axes (its x
  axis through the root of its link chain). An extent with no width, such as one sample or a
  constant channel, leaves its axis as it is. The general auto-fit calls do
  not reach a monotonic chart, so this is how you fit one.
- `MonotonicRange::Trailing { span }`: the last `span` x units of the
  samples, `[newest − span, newest]` with `newest = start + (len − 1) ×
  interval` (with several groups, the latest of their newest samples),
  written as `X` writes a range; the y range stays. The group then
  **follows** its newest samples ([#587](https://github.com/shim9610/figgy/issues/587)):
  every later append slides the window by the new samples' span, whatever
  its `sliding` option says, so a live view keeps showing the last `span`
  units without bookkeeping in the host. A full call with `X` or
  `Autoscale` stops the follow (a zoom or a pan into the history pauses
  it), and a full call with `Trailing` again resumes it at the newest
  samples. `span` must be finite and positive (`MonotonicFollowSpan`); a
  span longer than the samples shows them all, at the right. The follow is
  stored in the document, on every series of the group
  (`MonotonicLineSeries::follow`, `{"follow": {"span": ..}}` in JSON,
  absent while the group does not follow), so a document saved while
  following reopens following; the series of one group follow alike
  (`MonotonicFollowMixed`).

**Fitting y to the view.** `X` and `Trailing` leave the y range alone. Set
`MonotonicLineSeries::fit_y` (`{"fit_y": true}` in JSON, absent while off)
on a group's series and the y range follows the view instead: after every
call that moves the group's x-to-pixel mapping (`set_monotonic` with any
range, `append_monotonic`, `resize`, `fit_layout`), each y axis the group
draws on is fitted as `Autoscale` fits it, padded by 5 %, to every
monotonic series on that axis. The envelope keeps each pixel column's true
lowest and highest sample, so the range is the exact extent of the samples
in view, not an estimate, and the fit reads only the envelope (plot width
× channels), whatever the data's length. Turning it on with `set_series`
fits at once from the envelope the chart holds, with no source; turning it
off leaves the range where it is. A y range you set while it is on lasts
until the next such call. The series of one group fit alike
(`MonotonicFitYMixed`).

The call reads only the samples in view, 64 pixel columns' worth beyond
each edge of the plot, and one sample on each side of that, so zooming into
a small part of a long recording costs only what is in view. The sample
indices the chart reports (in picks and selections) count from the start of
this source.

### `append_monotonic`: new samples

`append_monotonic(group, &new, MonotonicAppend::new(sliding))` takes only the
new samples, every channel the same count. Sample `j` of `new` becomes
sample `len + j` of the group, at `start + (len + j) × interval`, where
`len` is the number of samples the group holds. The new samples continue
the grid of the last full call: `new`'s own `start` and `interval` are not
read, and the x scale never changes. An append never reads earlier samples,
so you can drop old data between full calls; the next call that takes the
source reduces from whatever source you lend it.

- Without `sliding`, the window stays where it is. New samples inside it
  are drawn. Samples beyond its right edge are counted but not kept, except
  the first one, which the line runs to.
- A group that follows (a full call with `Trailing`) slides on every
  append, as with `sliding: true`.
- With `sliding: true`, the window keeps its length and the x range moves
  by exactly `new.len() × interval`, which the call writes to the x axis
  (the panel's `bottom_x`, the overlay's own `x_axis` for a group on an
  overlay with `link_x` off, or a subplot's own x axis at the root of its
  link chain). The pixel columns stay on the grid of the last full call:
  columns that leave the window on the left are dropped and new samples
  join at the right. A slide by part of a column therefore differs from a
  full call by less than one pixel column until the next full call
  realigns it.
- A slide fails with `SlidePastKept` when it would bring into view samples
  that were counted but not kept, that is, samples an earlier append
  without `sliding` placed beyond the right edge. Make a full call with
  the source instead.
- A slide also fails, with `MonotonicSourceRequired { change: XRange }`,
  when the x axis it moves draws another group too. A refused append
  changes nothing.

An append before the group's first full call fails with `NotBuilt`, and an
append with another channel count fails with `ChannelCountChanged`.

### `resize` and `fit_layout`

`resize(chart_area, plot_area, surface, &groups)` sets the chart area, the
plot (data) area a plot-area resize proposes, in document pixels (`None`
keeps the margins), and the display surface in device pixels (`None`: no
display). `fit_layout(&groups)` fits the layout to the labels and titles,
measured with the chart's own font, which can move the plot's edges.

`groups` lends sources as `MonotonicGroupRef::new(group, &source)`. When
the call changes the chart, every group whose source you pass is reduced
again from it. A group you leave out keeps its envelope if its series stay
on the same device pixels; if they move, the call fails with
`FiggyError::MonotonicSourceRequired { series_id, change }`. Passing every
group's source is always safe. A call that changes nothing reads no source.

Both calls are atomic: a refusal changes nothing, neither the document nor
the display nor the image. A plot rect the margins cannot place is refused
with `NoFeasibleLayout`.

### Editing the document

`edit_config(|editor| ..)` lends a `MonotonicConfig` over a copy of the
document. `config()` reads the whole `Config`, and the editor changes
everything that leaves the mapping alone: the legend, the chart title, the
grid, annotations, the data selection (`picked_data`), the active layer,
the chart background, each axis (`MonotonicAxis`: title, tick labels and
their format, ticks, and a y axis' range), overlay axes (`overlay_axis`,
and `overlay_x_axis` for an overlay's own x axis, whose range is the
monotonic calls') and legends, and subplots under the same rules. Any other
field that leaves the mapping alone (the plot background, an axis' tick
spacing or line) is edited through `assign`. It has no setter for the x
range, x scale, breaks, direction, chart area or plot area.

Decoration drags go through `nudge` and `drag`, which reject a move that
would change the mapping, such as an axis or plot edge that changes the
plot's width, or a subplot frame. `assign(config)` replaces the whole
document, for a document edited as data, and refuses one that changes the
mapping. When the edited copy changes the mapping anyway, the edit fails
with `MonotonicMappingEdit` and changes nothing.

### Reading, drawing and exporting

- Reads take `&Renderer`: `MonotonicChartRef::config`, `MonotonicChartRef::series`,
  `MonotonicChartRef::selection`, `MonotonicChartRef::display_config`,
  `MonotonicChartRef::render_stamp`, `MonotonicChartRef::series_draw_info`,
  `MonotonicChartRef::kept_point` (a kept point's `(x, y)` by sample index), and
  `MonotonicChartRef::needs_source`, which lists the series whose group has never
  had a full call (`MappingChange::NotBuilt`). Those series draw nothing
  until `set_monotonic`.
- `Renderer::prepare_monotonic` and `WindowedRenderer::draw_monotonic` draw
  `MonotonicChartDrawItem`s. A frame never needs the source.
- `ExportSource::Monotonic { chart, monotonic: &groups }` exports the chart
  as PNG, SVG or PDF. At the screen's mapping, pass `&[]`. At another
  mapping (a 2x export, or a 1x export of a chart displayed at another
  scale), pass the sources: each group is reduced at the export's mapping
  for that export only. A series whose source is missing fails the export
  with `MonotonicSourceRequired`.

Every call that reduces returns a `MonotonicUpdate`: `len` (samples the
group holds), `truncated`, `dropped` (columns a slide dropped), `x_range`
(the x range after the call) and `pixel_offset` (how far, as a fraction of
a column in `0..1`, the window has slid past the column grid; the chart
draws the columns shifted by it).

## Cost

- **Per frame**, each channel draws `8 × (plot width + 131)` rows of the
  line pipeline, whatever the sample count: four points per pixel column,
  each followed by a join row, over the plot and its 64-column margin on
  each side. About half of the rows draw nothing.
- **Memory**: per group, `channels × (plot width + 131)` column records on
  the CPU for each mapping its series are drawn at (a subplot of another
  width adds one); per series, two pool columns of
  `8 × (plot width + 131)` rows. None of it grows with the sample count.
  The plot width here is in device pixels.
- **A full call** reads the samples in view plus the margins, once each.
  On native targets it splits them into whole pixel columns over up to
  `Renderer::set_monotonic_threads` threads (#962; default: the machine's
  threads, at most 4), each share at least `MIN_SAMPLES_PER_THREAD` (2M)
  samples, so smaller views stay on the calling thread. The threads live for
  the call only, write disjoint columns and keep the same points as one
  thread; no lock, no copy. In wasm it runs on the calling thread.
- **An append** reads only the new samples, on the calling thread.

### Measured on Apple M4

`crates/renderer/examples/monotonic_bench.rs` times a monotonic chart
through `register_monotonic_chart`, `resize`, `set_monotonic`,
`append_monotonic`, `prepare_monotonic` and `paint_prepared`. The numbers
below were taken with it at commit 479f8ad
([#286](https://github.com/shim9610/figgy/pull/286)). They are one
machine's numbers, not a guarantee.

```text
cargo run --locked --release -p figgy-renderer --example monotonic_bench -- once  --samples 100000000 [--type i16] [--scale 2]
cargo run --locked --release -p figgy-renderer --example monotonic_bench -- slide --window 100000000 --step 2500000 --frames 120 [--type i16] [--scale 2]
cargo run --locked --release -p figgy-renderer --example monotonic_bench -- check --samples 100000000 --type i16 --no-grid --y-pad 3000 --sine 10000 --noise 12000 --spike-every 1000003
```

**Setup.**

- Apple M4 (10-core CPU, 10-core GPU, 16 GB unified memory), on AC power.
  macOS 27.2, wgpu 30.0.1 on Metal, rustc 1.99.0, `--release`.
- The default config at 1280×720 logical px, major grid lines on, one
  monotonic series, one channel. `resize` sets the display scale to 1
  (1280×720 px) or 2 (2560×1440 px).
- The target is an offscreen `Bgra8Unorm` texture with one sample: no
  MSAA, no presentation, no vsync.
- A frame is `prepare_monotonic`, `paint_prepared`, submit, then
  `wait_idle`, run one after another. A frame time is CPU and GPU
  together, not a display rate.
- The data is generated before the timed calls. An append lends only its
  new samples.
  - **f64**: a random walk plus a slow swing, y axis
    `MonotonicRange::Autoscale`.
  - **i16**: ADC counts, a sine of ±20000 counts plus uniform noise of ±512
    counts, y axis fixed at −32768..32767 counts and printed as −5..5 V
    with `AxisUnit`.
  - **i16 noisy**: a sine of ±10000 counts plus uniform noise of ±12000
    counts, and a one-sample spike to +32767 or −32768 every 1,000,003
    samples.
- `once`: six calls in a fresh process. "First" is the first call,
  pipeline creation included. "Warm" is the median of calls 2–6.
  `slide`: 400 frames (50M / 250K) or 120 frames (100M / 2.5M); medians
  per frame, and frames/s is the frame count over the wall time.
- Three runs per cell, each in a fresh process. A range is the minimum to
  the maximum of the three runs.

**One full draw of 100,000,000 samples.**

| Data | Scale | First call | Warm call | Warm `set_monotonic` alone |
| --- | --- | ---: | ---: | ---: |
| f64 (800 MB) | 1 | 53.5–64.5 ms | 38.5–40.0 ms | 37.7–39.0 ms |
| f64 | 2 | 63.1–67.4 ms | 40.4–41.9 ms | 38.8–40.6 ms |
| i16 (200 MB) | 1 | 30.2–32.1 ms | 21.8–22.0 ms | 20.9 ms |
| i16 | 2 | 37.2–38.9 ms | 22.7–23.1 ms | 21.1–21.7 ms |
| i16 noisy | 1 | 30.6–34.8 ms | 21.9–23.0 ms | 20.9–22.1 ms |
| i16 noisy | 2 | 36.7–37.6 ms | 22.8–23.6 ms | 21.2–21.4 ms |

Almost all of a warm call is the reduction in `set_monotonic`, which runs
on the calling thread. The GPU wait of a warm call is 0.50–2.73 ms.

**Sliding a window** (milliseconds, medians per frame).

| Window / step | Data | Scale | append | prepare | GPU wait | Frame | Frame p95 | Frames/s |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 50M / 250K | f64 | 1 | 0.38–0.41 | 1.49–1.58 | 0.76–0.93 | 2.65–2.95 | 3.19–3.50 | 336–367 |
| 50M / 250K | f64 | 2 | 0.54–0.57 | 5.42–5.67 | 1.95–2.00 | 7.97–8.27 | 8.73–9.18 | 120–125 |
| 50M / 250K | i16 | 1 | 0.29–0.30 | 1.70–1.92 | 0.97–1.04 | 2.99–3.31 | 3.41–3.82 | 300–332 |
| 50M / 250K | i16 | 2 | 0.46 | 5.31–5.41 | 1.95–1.97 | 7.73–7.87 | 8.49–8.88 | 126–129 |
| 50M / 250K | i16 noisy | 1 | 0.30 | 1.69–1.93 | 1.07–1.11 | 3.08–3.39 | 3.50–3.93 | 293–321 |
| 50M / 250K | i16 noisy | 2 | 0.46–0.47 | 5.32–5.41 | 2.19–2.20 | 7.99–8.12 | 8.56–8.74 | 123–125 |
| 100M / 2.5M | f64 | 1 | 1.36–2.02 | — | — | 4.39–4.98 | 5.31–5.59 | 199–222 |
| 100M / 2.5M | f64 | 2 | 1.57–1.61 | — | — | 9.50–9.70 | 10.74–10.97 | 103–104 |
| 100M / 2.5M | i16 | 1 | 0.78–0.83 | 1.89–2.11 | 1.07–1.11 | 3.85–4.07 | 4.36–4.51 | 244–258 |
| 100M / 2.5M | i16 | 2 | 0.95–0.99 | 5.49–5.61 | 2.00–2.06 | 8.49–8.68 | 9.18–9.94 | 114–117 |
| 100M / 2.5M | i16 noisy | 1 | 0.78–0.87 | 1.93–2.13 | 1.12–1.23 | 3.91–4.26 | 4.42–5.15 | 228–253 |
| 100M / 2.5M | i16 noisy | 2 | 0.97–0.98 | 5.47–5.52 | 2.27–2.31 | 8.82–8.85 | 9.25–9.57 | 112–113 |

The f64 100M / 2.5M rows (3.2 GB of samples) come from a rerun that
printed only append, frame and frames/s, hence the dashes. In the first
batch two of its six runs were slower (frame medians of 7.2 ms at scale 1
and 12.0 ms at scale 2); the machine reported swap in use afterwards, and
the cause was not established.

What the slide numbers show:

- The append cost grows with the new samples per frame and is lower per
  sample for i16.
- `prepare_monotonic` does not depend on the window: it is the same for
  50M and 100M samples.
- At scale 2, `prepare_monotonic` is about two thirds of the frame. A
  sliding append moves the x range every frame, so the grid and the
  decoration layers are rastered again on the CPU and uploaded whole. A
  profile put about half of it in tiny-skia strokes, mostly the grid, and
  most of the rest in the `write_texture` copies of the two layers. With
  `--no-grid`, the 50M / 250K f64 frame drops from 2.69–2.72 to
  2.02–2.04 ms at scale 1 and from 7.81–7.90 to 5.66–5.71 ms at scale 2.

**Fidelity** (`check`, i16, scale 1, `--no-grid --y-pad 3000`, a plot
area of 1128×590 logical px). Over 1116 of the 1128 pixel columns,
staying 4 px away from the plot frame, the check looks for the line in the
column and its two neighbours and requires it to cover the data's min..max
there. It also requires every one-sample spike to be a kept point.

| Data | Columns missing min..max by > 1.5 px | Worst miss | Spikes kept |
| --- | ---: | ---: | ---: |
| i16 noisy, 100M samples | 0 | 0.00 px | 100 of 100 |
| i16 noisy, 10M samples | 0 | 0.00 px | 10 of 10 |
| i16 noisy, 2M samples | 0 | 0.00 px | 2 of 2 |
| i16 with spikes, 100M samples | 0 | 0.00 px | 100 of 100 |

Not measured: other adapters (Vulkan, DX12, other Apple GPUs), the
windowed path (4x MSAA, presentation, vsync), the browser, several
channels or charts per frame, and `check` at scale 2.

## Accuracy

Compared with a chart that draws the same samples as an ordinary line:

- **The stroke** (#999) gives each pixel the coverage of the one piece
  that covers it most. An ordinary line blends every piece over a pixel,
  so where pieces overlap (every joint, and the short pieces an envelope
  packs at each column's edges) its edges grow darker than the stroke's
  width: a steep 1.5 px line read 2.1 px wide, with a knot at every
  column. A monotonic stroke is as wide as its style says. Each piece is
  drawn as the ordinary stroke draws it, with the same coverage,
  antialiasing width and samples, so only overlaps differ. Dashed and
  sketched monotonic lines keep the ordinary stroke.
- **Sparse views**, at most 4 visible samples per pixel column, keep every
  sample. The images match the ordinary line's at 1x and 2x except where
  pieces overlap, which the stroke never paints darker than the ordinary
  line.
- **Dense and mixed views** draw each column's span through its first,
  lowest, highest and last samples. Every pixel either image paints lies
  within one pixel of a pixel the other paints, at 1x and 2x, for hairlines
  and thick lines. The images are not byte-identical: the full draw stacks
  one antialiased stroke per sample, and each stroke's fringe reaches the
  neighbouring column from wherever its sample lies.
- **Appends and whole-column slides** draw byte for byte as a full call on
  the same window. **Slides by part of a column** stay within one pixel of
  the full draw.
- **A gap narrower than one pixel column** is drawn joined: it cannot be
  resolved at display resolution. A wider gap breaks the line, and zooming
  in until a gap spans a column shows it.
- Kept points lie exactly where a full draw places them, slid or not.
- **A fill to a baseline** (#532) follows the same rules: in each pixel
  column the kept polyline passes through the column's lowest and highest
  samples, so the fill covers `min(lowest, b) ..= max(highest, b)` there,
  the span a fill of every sample covers. Compared with an ordinary line of
  every sample with the same fill, a sparse view matches but for its
  stroke's overlaps and a dense, mixed, gapped or slid view paints within one pixel, at 1x and 2x,
  whether the baseline is below, inside or above the data. The fill
  follows full calls, appends, slides, `resize` and `fit_layout` exactly as
  the line does.

## Interactions (M6)

- **Picks** (`pick`, `pick_data`, hover and click selection) hit when the
  series' drawn ink lies within the pick reach of the pointer, read from the
  chart's ink mask as on every registered chart (#381), and then report the
  logical sample index of the kept point nearest to the pointer: the
  nearest-datum kernel scans the kept points, and each row maps back to its
  sample index through the shared envelope. Off the line nothing is picked.
  A dense column's drawn pixels come from exactly its kept points. A fill is
  drawn ink too: as on an ordinary filled line, a pointer inside it hits
  the series and reports the nearest kept point.
- **The picked highlight** rings the kept point with the selected sample
  index. A sample the envelope does not keep has no ring.
- **Highlighted rows** (#651): a series naming a row set
  (`SeriesConfig::highlight_rows`) draws each sample index of the set as
  the envelope span of the pixel column that holds it, in the picked
  selection's colour, the stroke's width plus the outline on each side.
  Every sample of the set draws, kept or not; an index past the samples
  draws nothing. No source is read.
- **`step_selection`** steps through the kept points.
- **The legend** shows a line swatch in the series' colour, with a band
  of the fill colour under it when the line is filled, and a theme's
  palette and fill opacity restyle both.
- **Layers**: overlays and subplots (their own x range and width) both
  work. An overlay follows the parent's x axis by default; with its
  `link_x` off it has an x axis of its own, so a group recorded on another
  clock or at another rate shares the plot and each group's full call,
  append and Autoscale move only its own x axis (the playground's
  "Monotonic x (two clocks)" scene). Groups that share one x axis are moved
  together, so a call that moves it needs every group's source.
- **Decorations and the plot**: dragging the title, legend, axis titles,
  tick labels or the plot goes through the editor's `nudge` and `drag`. A
  plot-area resize is a `resize` with a plot rect, so it takes the
  sources.
- **Exports**: PNG, SVG and PDF at any scale, with the sources when the
  mapping differs from the screen's.
- **Streaming**: a monotonic series in a streamed display is refused
  (`StreamedMonotonic`).

## Errors

Errors from the reduction arrive as `FiggyError::Monotonic { group, error }`
with a `MonotonicError`:

| `MonotonicError` | Cause |
|---|---|
| `InvalidGrid { start, interval }` | `start` is not finite, or `interval` is not finite and positive. |
| `InvalidMapping { .. }` | The x range is not finite and increasing, or the plot width is zero. |
| `UnsupportedXMapping` | The x axis is not linear, or it is broken. |
| `InvalidStride`, `InvalidColumn { column, stride }` | `MonotonicInterleaved::new` got a zero stride or a column outside the frame. |
| `NotBuilt` | An append before the group's first full call. |
| `ChannelCountChanged { expected, found }` | An append with another channel count; make a full call. |
| `SlidePastKept` | A slide would show samples that were counted but not kept; make a full call. |
| `CountOverflow` | The group's sample count would overflow `usize`. |
| `OutOfMemory` | The envelope's memory could not be allocated. |
| `SourceRequired { change }` | `MonotonicEnvelope::check_mapping` found another mapping (the renderer's core). |

The chart's own refusals follow. Those named by a `RuleKind` carry it in
the error's `kind` field.

| Error | Cause |
|---|---|
| `FiggyError::UnknownMonotonicGroup { group }` | No series of the chart names the group. |
| `FiggyError::MonotonicSourceRequired { series_id, change }` | A resize, layout fit or export would move a series whose group's source was not passed. Nothing changes. |
| `FiggyError::ReservedColumnId { id }` | A host write or removal of an envelope column, or a series other than its monotonic series that reads one. |
| `RuleKind::MonotonicRange` | `MonotonicRange::X` with a range that is not finite and increasing. |
| `RuleKind::MonotonicMappingEdit` | An editor change that would move the mapping. |
| `RuleKind::NoFeasibleLayout` | A resize's plot rect the margins cannot place. |
| `RuleKind::MonotonicChannel { channel, channels }` | A series names a channel the group's source does not have. |
| `RuleKind::MonotonicColumnTaken { column }` | An envelope column id already belongs to a host column, another series or another chart. |
| `RuleKind::MonotonicGeneralChart` | A monotonic series given to a general chart call. |
| `RuleKind::MonotonicFeynman` | A Feynman series given to `register_monotonic_chart` or `MonotonicChart::set_series`. |
| `RuleKind::StreamedMonotonic` | A monotonic series in a streamed display. |
| `MonotonicXAxis`, `MonotonicChartKind`, `PolarMonotonic`, `MonotonicInterpolation`, `MonotonicFill`, `MonotonicGroupEmpty`, `MonotonicColumns`, `MonotonicColumnsShared` | The document breaks a rule of [The chart](#the-chart): the x axis, the chart kind, the line, a fill to another series (`MonotonicFill`; a fill to a baseline is accepted), an empty group name, or the envelope column ids. |

## Limits

- **Stroke width.** The envelope reaches 64 pixel columns beyond each edge
  of the plot, at the scale it is drawn at. Strokes up to about 120 device
  pixels wide (the width times the display or export scale) draw their
  edges as a full draw does; a wider stroke may miss ink at the plot's
  edges. Changing the width is a plain style edit and needs no source.
- **x axis.** Linear, numeric and unbroken only, on a rectangular 2D chart.
- **Lines only.** No scatter, no markers, no step interpolation. A fill
  reaches a baseline only, not another series.
- **No gestures that move the mapping without a source.** In the browser,
  wheel and drag zoom are off for monotonic charts, and a resize or
  plot-area resize waits for the host to pass the sources.
- **No streaming.**
- **No count limits** (M7).

## The core

`MonotonicEnvelope` is the reduction on its own: the renderer's CPU cache
behind a monotonic chart. It lives in the hidden
`figgy_model::internal::monotonic` module with `MonotonicMapping`,
`MonotonicGrid`, `VisibleSlice`, `MonotonicView`, `EnvelopeCell`,
`CELL_POINTS` and `same_mapping` (#496). A host reaches it only through the
`MonotonicChartId` handle (rule M4); the module carries no compatibility
promise. The rest of this section describes how the renderer uses it.

- `MonotonicEnvelope::empty()` makes one. `set_monotonic(&source,
  &mapping)` is the full call, and `append_monotonic(&new,
  MonotonicAppend::new(sliding))` the append, as above. Both return a
  `MonotonicUpdate`.
- `MonotonicMapping` holds the x range, the plot width in device pixels,
  the x scale, breaks and inversion, and `margin_px`, the whole pixel
  columns kept beyond each edge of the plot.
  `MonotonicMapping::linear(x_min, x_max, plot_width_px)` builds a plain
  one with no margin. Sample `i` falls in plot column
  `floor((start + i × interval - x_min) / x_per_pixel)`, where
  `x_per_pixel = (x_max - x_min) / plot_width_px`.
- `check_mapping(&current)` fails with `SourceRequired { change }` when
  `current` differs from the mapping the envelope was built for, slides
  included. The envelope cannot rebuild itself: make a full call.
- `is_grid_aligned()` says whether the columns are aligned to the current
  x range (no pixel offset).
- Each channel has `slots()` slots, `w + 3` where `w` is the plot width plus
  twice the margin: the lead edge sample (the last sample left of the
  columns), the columns `0..w`, column `w` (kept in full so that a slide by
  part of a column can show it), and the trail edge sample (the first
  sample right of column `w`). `cell(channel, slot)` returns an
  `EnvelopeCell` of up to 4 points, each with its value and sample index.
- To draw a channel, join point `k` of a cell to point `k + 1` where
  `cell.linked(k)` is true, and join the last point of a cell to the first
  point of the next non-empty cell where `EnvelopeCell::joins` is true
  (both finite, consecutive sample indices).
- `column_of_x(x)` gives the column under an x, and `pick(channel, column,
  y)` the kept point nearest to `y`, as its sample index and value.

## Guarantees (M1–M7)

What monotonic line series promise. Other documents refer to these as
M1–M7.

- **M1. Input.** Samples enter only through a `MonotonicSource`, which
  carries the values, `start` and `interval`, and is passed to every call
  that reads them. No call takes `start` or `interval` separately. You
  never upload the samples as columns.
- **M2. Reduction.** Each pixel column is reduced to its first, lowest,
  highest and last samples. After a full call or a whole-column change,
  each column covers the same span as drawing every segment, and a sparse
  view draws the same image as a full draw, except that overlapping pieces
  are blended once (#999). While sliding by fractions of a
  column, the image differs by less than one pixel column until the next
  full call realigns it. A gap narrower than a column is not shown. A fill
  to a baseline covers each column's span to the baseline, as a fill of
  every sample does.
- **M3. Memory.** The chart keeps only the envelope (at most 4 points per
  column, sized by the plot width and the channel count, never by the
  number of samples) and the scalars it was built with. It keeps no copy of
  your samples, so any call that rebuilds the envelope needs the source.
- **M4. Recompute.** A full call reduces from scratch. Only an append adds
  samples, and only a sliding append drops columns from the front. An
  append never changes the scale. Only the four calls that take the source
  (`set_monotonic`, `append_monotonic`, `resize`, `fit_layout`) move the
  mapping; no general chart call reaches a monotonic chart, and the
  document editor refuses an edit that would move it.
- **M5. Not streaming.** Monotonic series do not use the streaming runtime,
  and a monotonic series in a streamed display is refused.
- **M6. Interactions.** Every interaction of a line series works (see
  [Interactions](#interactions-m6)). Hover, click selection,
  `step_selection` and the picked highlight report the sample index of a
  kept point and need no source.
- **M7. No count limits.** Any number of samples, channels and columns, and
  any stride, can be used.

## 한국어

단조 x 선 차트는 데이터 수집 기록이나 실시간 센서 값처럼 간격이 일정한 대용량 신호를 화면
해상도에 맞춰 선으로 그린다. 한 묶음의 채널은 모두 같은 x 격자를 쓴다. 샘플 `i`는
`x = start + i × interval`에 놓이며 `interval > 0`이다. 차트는 픽셀 열마다 그 열의 샘플 가운데
첫 샘플, 가장 낮은 샘플, 가장 높은 샘플, 마지막 샘플 넷을 남기고(**M4** 축약) 그 점들을 잇는
선을 그린다. 그림은 모든 샘플을 이은 선과 같아 보이며([정확도](#정확도) 참고), 프레임 비용은
샘플 수가 아니라 플롯 너비와 채널 수로 정해진다.

이 차트는 선을 그리며, 기준선까지 채울 수도 있다. 산점도로 그리면 열마다 남긴 네 샘플 사이의
점이 사라지므로 산점도는 제공하지 않는다.

샘플은 호스트 메모리에 그대로 있다. 샘플을 읽는 호출마다 `MonotonicSource`로 빌려주며, 호출이
끝나면 차트는 소스를 참조하지 않는다. 차트가 묶음마다 보관하는 것은 **엔벌로프**, 곧 채널별로
픽셀 열마다 남긴 점이다.

소스 타입과 엔벌로프는 `model::monotonic`에 있고 `figgy-renderer`가 `renderer::monotonic`으로
다시 내보낸다. 차트 호출은 렌더러의 `MonotonicChart`에 있다. 브라우저 제품은 같은 호출을 타입
배열로 제공한다.
[WASM.md의 단조 x 선](https://github.com/shim9610/figgy/blob/master/crates/renderer/WASM.md#monotonic-lines)을
참고한다.

### 빠른 시작

위 [Quick start](#quick-start)의 Rust 예제를 참고한다. 채널마다 시리즈를 하나씩 만들어
`register_monotonic_chart`로 등록하고, `set_monotonic`으로 전체 데이터를 넘긴 뒤,
`append_monotonic`으로 새 샘플만 덧붙인다. 확대·이동은 새 x 범위로 하는 전체 호출이고, 크기
조정과 배치 맞춤도 묶음의 소스를 받는다. 편집기, 그리기, 내보내기까지 담은 예제는
[USAGE.md](https://github.com/shim9610/figgy/blob/master/crates/renderer/USAGE.md#단조-x-선)에 있다.

`tools/playground`의 플레이그라운드에 사용 예가 있다. "Monotonic x (recorded channels)" 장면은
채널 넷에 각 200 000개 샘플을 담는다. 장면은 샘플을 직접 들고 있다가 소스를 받는 호출마다
빌려준다.

### 샘플 빌려주기

`MonotonicSource`는 묶음 하나를 나타낸다. 격자(`start()`, 그리고 유한한 양수인 `interval()`),
채널마다 샘플 `len()`개, 채널 `channel_count()`개를 알려 주며, 호출 한 번 동안 빌려준다. 흔한
배치는 내장 소스 두 가지로 처리한다.

| 소스 | 채널 `n`의 샘플 `i` |
|---|---|
| `MonotonicSlices::new(start, interval, &[&[T]])` | `slices[n][i]` |
| `MonotonicInterleaved::new(start, interval, values, stride, columns)` | `values[i * stride + columns[n]]` |

- `MonotonicSlices`는 채널마다 슬라이스를 하나씩 받는다. 슬라이스 길이가 다르면 공통 길이만
  빌려주고, 호출 결과에 `truncated`를 알린다.
- `MonotonicInterleaved`는 프레임마다 값이 `stride`개인 샘플 순서 버퍼 하나를 받으며, 채널 `n`은
  프레임의 `columns[n]`번째 값을 읽는다. 타임스탬프처럼 어느 채널도 지정하지 않은 값은 건너뛴다.
  끝에 덜 채워진 프레임은 다 찬 뒤에 센다. `new`는 `Result`를 돌려주며, `stride`가 0이면
  `InvalidStride`, 프레임 밖의 열을 지정하면 `InvalidColumn`으로 실패한다.
- 원소 형식 `T`는 `f64`, `f32`, `i32`, `i16`, `u16`, `u8` 가운데 하나다. 정수 원시 샘플도 `f64`로
  바꾸지 않고 그대로 빌려줄 수 있다.
- 부동소수 NaN과 무한대는 선의 끊김이다. 정수에는 끊김이 없다.

링 버퍼처럼 다른 배치는 `MonotonicSource`를 직접 구현한다. `lend(range, visit)`는 요청받은 샘플을
연속 구간(`MonotonicRun::slices` 또는 `MonotonicRun::interleaved`)으로 나눠 순서대로, 빠짐도
겹침도 없이 `visit`에 넘긴다. 링 버퍼는 한 바퀴 돈 범위를 두 구간으로 넘긴다.

### 차트

단조 시리즈가 있는 차트는 `Renderer::register_monotonic_chart(config, series)`로 등록한다. 이
호출은 `MonotonicChartId`를 돌려주고, `Renderer::monotonic_chart(id)`가 차트 호출을 담은
`MonotonicChart`를 빌려준다. 차트에 일반 시리즈를 함께 넣어도 되지만 Feynman 시리즈는 넣을 수
없다. 등록과 `set_series`는 Feynman 시리즈를
`FiggyError::InvalidSeriesConfig { series_id, kind: RuleKind::MonotonicFeynman }`("a monotonic chart
takes no Feynman series")으로 거부하고 아무것도 바꾸지 않는다(#468).
다이어그램 드래그는 일반 차트 호출이므로 다이어그램은 일반 차트에 둔다.

그리는 채널마다 시리즈가 하나씩이며 각자 id, 라벨, 색, 스타일, 범례 항목을 가진다.
`SeriesConfig::monotonic_line(id, group, channel)`이 시리즈를 만든다. 형태는
`DataRenderType::MonotonicLine(MonotonicLineSeries { group, channel, line })`이다. 같은 묶음을
가리키는 시리즈는 그 묶음의 소스를 함께 쓰고, 각 시리즈는 0부터 센 `channel`번 채널을 그린다.
JSON 형태는 `{"MonotonicLine": {"group": .., "channel": .., "line": {..}}}`이다.

문서에는 샘플이 들어가지 않는다. 시리즈의 `x_column`과 `y_column`은 차트가 엔벌로프를 그릴 때
읽는 풀 컬럼 두 개의 이름이며, 도우미는 이를 `<id>.monotonic.x`, `<id>.monotonic.y`로 짓는다.
이 컬럼은 차트만 쓴다. 호스트가 직접 쓰거나 지우면 `ReservedColumnId`로 실패하고, 이 차트든 다른
차트든 다른 시리즈가 이 컬럼을 읽으려 해도 같은 오류로 실패한다.

문서가 축약에 맞지 않으면 차트가 거부한다.

- 선은 직선으로 잇는다(`line.interpolation`이 `Linear`). 단조 선에는 마커가 없다.
- 선 아래를 기준선까지 채울 수 있다. `line.fill = Some(LineFill::ToBaseline(b))`이며, 도우미로는
  `.fill_to(b)`, 채움 색은 `.fill_color(c)`이다([#532](https://github.com/shim9610/figgy/issues/532)).
  채움은 엔벌로프 아래에 그리는 보통 선 채움이다. 남긴 점을 이은 선과 `y = b` 사이를 칠하고,
  다른 시리즈 채움처럼 합성한다(패널의 모든 채움을 먼저, 그다음 모든 선). 다른 시리즈까지
  채우는 `LineFill::ToSeries`는 `RuleKind::MonotonicFill`로 거부한다.
- x 축은 선형이고 수치형이며 끊김이 없어야 한다. 로그·확률·범주형·끊긴 x 축은 거부한다.
- 차트는 직교 2D 차트여야 한다. 극좌표·삼각·평행좌표·3D 차트는 거부한다.

일반 차트 호출(`ChartMut::set_config`, `ChartMut::set_state`, `ChartMut::set_view_state`,
`ChartMut::set_display`, `ChartMut::hold_display`, 자동 맞춤 호출, 스트리밍 등)은 `ChartId`를 받는다.
단조 차트는 `ChartId`를 내주지 않으므로 이 호출을 단조 차트에 쓰면 컴파일러가 막고,
`chart_order()`에도 단조 차트는 나오지 않는다. 반대로 `register_chart`, `ChartMut::set_series`,
`ChartMut::set_state`, `ChartMut::begin_replace_columns`는 단조 선 시리즈를 거부한다
(`MonotonicGeneralChart`).

### 호출

**x-픽셀 매핑**은 샘플이 어느 픽셀 열에 들어갈지를 정한다. x 범위, 장치 픽셀 단위의 플롯 너비,
x 축 스케일·끊기·방향이 여기에 속한다. 차트는 엔벌로프만 보관하므로 매핑이 바뀌면 샘플을 다시
받아야 한다. 매핑을 바꾸는 호출은 넷이며 모두 소스를 받는다.

| `MonotonicChart::` | 소스 | 하는 일 |
|---|---|---|
| `set_monotonic(group, &source, range)` | 전체 데이터 | 묶음을 처음부터 축약하고 x 범위를 정한다. |
| `append_monotonic(group, &new, MonotonicAppend::new(sliding))` | 새 샘플만 | 샘플을 덧붙인다. `sliding`이면 창을 민다. |
| `resize(chart_area, plot_area, surface, &[MonotonicGroupRef])` | 옮겨지는 묶음의 소스 | 차트, 플롯, 표시 크기를 바꾼다. |
| `fit_layout(&[MonotonicGroupRef])` | 옮겨지는 묶음의 소스 | 배치를 라벨과 제목에 맞춘다. |

나머지는 소스 없이 동작한다. 문서 편집기(`edit_config`), `set_series`(스타일, 채널, 묶음 변경,
시리즈 추가와 삭제), `step_selection`, `set_selection`, `pick_data`, `pick`, `prepare_picking`,
`remove`, 그리기, 화면과 같은 배율의 내보내기가 그렇다. 엔벌로프는 데이터 단위이므로 y 범위·y
스케일, 색, 선 굵기와 모양, 제목, 눈금, 범례, 주석을 바꿔도 소스가 필요 없다.

#### `set_monotonic`: 전체 호출

`set_monotonic(group, &source, range)`는 `group`을 가리키는 모든 시리즈를 각자 그려지는 패널의
매핑에서 처음부터 축약한다. x 범위를 정하는 호출은 이것 하나뿐이다. `range`는 다음 가운데
하나다.

- `MonotonicRange::X { min, max }`: 이 x 범위를 묶음의 시리즈가 그려지는 x 축에 쓴다. 축의
  나머지 설정과 y 범위는 그대로 둔다. 확대와 이동은 새 범위로 하는 전체 호출이다.
- `MonotonicRange::Autoscale`: x 범위를 샘플이 차지하는 구간
  `start ..= start + (len - 1) × interval`로 정하고, 눈금 계획은 자동 맞춤과 같은 방식으로 맞춘다.
  묶음이 그리는 y 축마다, 그 축에 그려지는 모든 단조 시리즈(이 묶음과 다른 묶음 모두)가 플롯
  안에 남긴 가장 낮은 값과 가장 높은 값에 맞추고, 양쪽에 폭의 5 %씩 여유를 둔다. 그래서 한 축에
  채널이나 묶음이 둘이면 둘 다 화면 안에 들어온다. 기본
  레이어 시리즈는 패널의 `left_y`(짝 축 포함)를, 오버레이 시리즈는 오버레이 자신의 축을(오버레이의
  `link_x`가 꺼져 있으면 자기 x 축도, `link_y`가 켜져 있으면 패널의 `left_y`를),
  서브플롯 시리즈는 서브플롯의 축(x 축은 연결의 맨 처음 축)을 맞춘다. 샘플이 하나뿐이거나 채널
  값이 일정해 폭이 없으면 그 축은 그대로 둔다. 일반 자동 맞춤 호출은 단조 차트에 닿지 않으므로
  단조 차트는 이 방법으로 맞춘다.
- `MonotonicRange::Trailing { span }`: 샘플의 마지막 `span` x 단위, 곧 `[newest − span, newest]`를
  `X`처럼 쓴다. `newest = start + (len − 1) × interval`이며, 묶음이 여럿이면 그중 가장 늦은
  샘플이다. y 범위는 그대로 둔다. 그 뒤로 묶음은 가장 새 샘플을 **따라간다**
  ([#587](https://github.com/shim9610/figgy/issues/587)). 이후 덧붙이기는 `sliding` 옵션과 상관없이
  새 샘플의 폭만큼 창을 밀어, 호스트가 따로 계산하지 않아도 실시간 화면이 마지막 `span` 단위를
  계속 보여 준다. `X`나 `Autoscale`로 전체 호출을 하면 따라가기를 멈추고(과거 구간을 확대하거나
  옮기면 멈춘다), 다시 `Trailing`으로 전체 호출을 하면 가장 새 샘플에서 이어 간다. `span`은 유한한
  양수여야 하고(`MonotonicFollowSpan`), 샘플보다 길면 샘플 전체를 오른쪽에 맞춰 보여 준다.
  따라가기는 문서에 묶음의 모든 시리즈마다 저장된다(`MonotonicLineSeries::follow`, JSON에서는
  `{"follow": {"span": ..}}`, 따라가지 않으면 키가 없다). 그래서 따라가는 중에 저장한 문서는 다시
  열어도 따라간다. 한 묶음의 시리즈는 모두 같게 따라가야 한다(`MonotonicFollowMixed`).

**y를 보이는 구간에 맞추기.** `X`와 `Trailing`은 y 범위를 건드리지 않는다. 묶음의 시리즈에
`MonotonicLineSeries::fit_y`를 켜면(JSON에서는 `{"fit_y": true}`, 꺼져 있으면 키가 없다) y 범위가
화면을 따라간다. 묶음의 x-픽셀 매핑을 움직이는 호출(`set_monotonic`의 모든 범위,
`append_monotonic`, `resize`, `fit_layout`)이 끝날 때마다, 묶음이 그리는 y 축마다 그 축의 모든
단조 시리즈를 `Autoscale`과 같은 방식으로 5 % 여유를 두고 맞춘다. 엔벨로프는 픽셀 열마다 실제
최저·최고 샘플을 가지고 있으므로 맞춘 범위는 화면 안 샘플의 정확한 범위이고, 데이터 길이와
상관없이 엔벨로프(플롯 폭 × 채널 수)만 읽는다. `set_series`로 켜면 차트가 가진 엔벨로프로 바로
맞추므로 소스가 필요 없고, 끄면 범위는 그 자리에 남는다. 켜 둔 동안 직접 정한 y 범위는 다음
호출까지 유지된다. 한 묶음의 시리즈는 모두 같게 맞춰야 한다(`MonotonicFitYMixed`).

이 호출은 화면에 보이는 샘플, 플롯 양쪽 바깥 64픽셀 열에 해당하는 샘플, 그리고 그 양 끝의
샘플 하나씩만 읽는다. 그래서 긴 기록의 작은 부분을 확대해도 보이는 만큼만 비용이 든다. 차트가
알려 주는 샘플 번호(피킹과 선택)는 이 소스의 처음부터 센다.

#### `append_monotonic`: 새 샘플

`append_monotonic(group, &new, MonotonicAppend::new(sliding))`는 새 샘플만 받으며, 채널마다 개수가
같아야 한다. `new`의 샘플 `j`는 묶음의 샘플 `len + j`가 되어 `start + (len + j) × interval`에
놓인다. `len`은 묶음이 가진 샘플 수다. 새 샘플은 마지막 전체 호출의 격자를 이어 가므로 `new`의
`start`와 `interval`은 읽지 않으며 x 스케일도 바뀌지 않는다. 덧붙이기는 이전 샘플을 읽지 않으므로
전체 호출 사이에 오래된 데이터를 버려도 된다. 소스를 받는 다음 호출은 그때 빌려준 소스로
축약한다.

- `sliding`이 아니면 창은 그대로다. 창 안에 들어오는 새 샘플은 그리고, 창 오른쪽 끝을 넘는
  샘플은 세기만 하고 남기지 않는다. 다만 선이 이어지는 첫 샘플 하나는 남긴다.
- 따라가는 묶음(`Trailing`으로 전체 호출한 묶음)은 덧붙일 때마다 `sliding: true`처럼 민다.
- `sliding: true`이면 창 길이를 유지한 채 x 범위를 정확히 `new.len() × interval`만큼 옮기고, 그
  범위를 x 축(패널의 `bottom_x`, `link_x`를 끈 오버레이의 묶음이면 그 오버레이 자기 `x_axis`, 서브플롯 자신의 축이면 연결의 맨 처음 축)에 쓴다. 픽셀 열은
  마지막 전체 호출의 격자에 고정된다. 창 왼쪽으로 벗어난 열은 버리고 새 샘플은 오른쪽에 합친다.
  그래서 열보다 작게 밀면 다음 전체 호출이 다시 맞출 때까지 전체 호출과 픽셀 한 열 미만만큼
  다를 수 있다.
- 세기만 하고 남기지 않은 샘플, 곧 `sliding` 없이 덧붙여 창 오른쪽 끝 너머에 놓인 샘플이 밀어내기로
  화면에 들어와야 하면 `SlidePastKept`로 실패한다. 이때는 소스를 넘겨 전체 호출을 한다.
- 밀어내기가 옮기는 x축에 다른 묶음도 그려지면 `MonotonicSourceRequired { change: XRange }`로
  실패한다. 거부된 덧붙이기는 아무것도 바꾸지 않는다.

묶음의 첫 전체 호출 전에 덧붙이면 `NotBuilt`, 채널 수가 다른 소스를 덧붙이면
`ChannelCountChanged`로 실패한다.

#### `resize`와 `fit_layout`

`resize(chart_area, plot_area, surface, &groups)`는 차트 영역, 데이터 영역 크기 조정이 제안한
플롯(데이터 영역, 문서 픽셀 단위. `None`이면 여백 유지), 장치 픽셀 단위의 표시 표면(`None`이면
표시 없음)을 정한다. `fit_layout(&groups)`는 차트 자신의 글꼴로 잰 라벨과 제목에 배치를 맞추며,
이때 플롯 경계가 움직일 수 있다.

`groups`에는 `MonotonicGroupRef::new(group, &source)`로 소스를 담는다. 호출이 차트를 바꾸면,
넘긴 소스가 있는 묶음은 모두 그 소스로 다시 축약한다. 넘기지 않은 묶음은 시리즈가 같은 장치
픽셀에 머물면 엔벌로프를 그대로 쓰고, 옮겨지면 호출이
`FiggyError::MonotonicSourceRequired { series_id, change }`로 실패한다. 모든 묶음의 소스를 넘기면
언제나 안전하다. 아무것도 바꾸지 않는 호출은 소스를 읽지 않는다.

두 호출은 원자적이다. 거부되면 문서, 표시, 그림 가운데 어느 것도 바뀌지 않는다. 여백으로 놓을 수
없는 플롯 사각형은 `NoFeasibleLayout`으로 거부한다.

#### 문서 편집

`edit_config(|editor| ..)`는 문서 사본 위의 `MonotonicConfig`를 빌려준다. `config()`로 `Config`
전체를 읽을 수 있고, 편집기로는 매핑에 영향이 없는 것을 모두 바꿀 수 있다. 범례, 차트 제목, 격자,
주석, 데이터 선택(`picked_data`), 활성 레이어, 차트 배경, 각 축(`MonotonicAxis`: 제목, 눈금 라벨과
형식, 눈금, y 축이면 범위), 오버레이 축(`overlay_axis`, 오버레이 자기 x 축은
`overlay_x_axis`이며 그 범위는 단조 호출이 정한다)과 범례, 같은 규칙을 따르는 서브플롯이 여기에
속한다. 매핑에 영향이 없는 나머지 필드(플롯 배경, 축의 눈금 간격과 축선)는 `assign`으로 바꾼다. x 범위, x 스케일, 끊기, 방향, 차트 영역, 플롯 영역을 바꾸는 메서드는 없다.

꾸밈 요소 끌기는 `nudge`와 `drag`로 하며, 플롯 너비를 바꾸는 축이나 플롯 가장자리, 서브플롯 틀처럼
매핑을 바꿀 움직임은 거절한다. `assign(config)`는 데이터로 편집한 문서 전체를 바꾸며, 매핑을
바꾸는 문서는 거부한다. 고친 사본이 결국 매핑을 바꾸면 편집은 `MonotonicMappingEdit`로 실패하고
아무것도 바뀌지 않는다.

#### 읽기, 그리기, 내보내기

- 읽기는 `&Renderer`로 한다. `MonotonicChartRef::config`, `MonotonicChartRef::series`, `MonotonicChartRef::selection`,
  `MonotonicChartRef::display_config`, `MonotonicChartRef::render_stamp`, `MonotonicChartRef::series_draw_info`,
  `MonotonicChartRef::kept_point`(샘플 번호로 찾은 남긴 점의 `(x, y)`), 그리고 아직 전체 호출을 한 번도
  받지 않은 묶음의 시리즈를 알려 주는 `MonotonicChartRef::needs_source`(`MappingChange::NotBuilt`)가 있다.
  이 시리즈는 `set_monotonic` 전까지 아무것도 그리지 않는다.
- `Renderer::prepare_monotonic`과 `WindowedRenderer::draw_monotonic`이
  `MonotonicChartDrawItem`을 그린다. 프레임을 그릴 때는 소스가 필요 없다.
- `ExportSource::Monotonic { chart, monotonic: &groups }`로 차트를 PNG, SVG, PDF로 내보낸다.
  화면과 같은 매핑이면 `&[]`를 넘긴다. 2배 출력이나 다른 배율로 표시 중인 차트의 1배 출력처럼
  매핑이 다르면 소스를 넘기며, 묶음마다 그 출력에만 쓰는 엔벌로프를 출력 매핑으로 축약한다.
  소스가 빠진 시리즈가 있으면 `MonotonicSourceRequired`로 실패한다.

축약하는 호출은 모두 `MonotonicUpdate`를 돌려준다. `len`(묶음이 가진 샘플 수), `truncated`,
`dropped`(밀어내기로 버린 열 수), `x_range`(호출 뒤의 x 범위), `pixel_offset`(창이 열 격자보다
얼마나 앞서 밀렸는지를 열의 비율로 나타낸 `0..1` 값. 차트는 이만큼 열을 옮겨 그린다)이 담긴다.

### 비용

- **프레임마다** 채널 하나는 샘플 수와 상관없이 선 파이프라인으로 `8 × (플롯 너비 + 131)`행을
  그린다. 픽셀 열마다 점 넷과 각 점 뒤의 이음 행이며, 플롯과 양쪽 64열 여백을 포함한다. 그중
  절반 정도는 아무것도 그리지 않는다.
- **메모리**: 묶음마다 그 시리즈가 그려지는 매핑별로 CPU에 열 기록 `채널 수 × (플롯 너비 + 131)`개를
  두며, 너비가 다른 서브플롯이 있으면 하나 더 생긴다. 시리즈마다 `8 × (플롯 너비 + 131)`행짜리 풀
  컬럼 두 개를 둔다. 어느 것도 샘플 수에 따라 늘지 않는다. 여기서 플롯 너비는 장치 픽셀 단위다.
- **전체 호출**은 보이는 샘플과 여백의 샘플을 한 번씩 읽는다. 네이티브에서는 이를 픽셀 열 단위로
  나눠 최대 `Renderer::set_monotonic_threads`개 스레드에서 축약한다(#962, 기본값은 기기의 스레드
  수이되 최대 4). 스레드마다 적어도 `MIN_SAMPLES_PER_THREAD`(2M) 샘플을 맡으므로 그보다 작은 화면은
  호출한 스레드에서만 돈다. 스레드는 그 호출 동안만 살고 서로 겹치지 않는 열에 쓰며, 남기는 점은
  스레드 하나일 때와 같다. 잠금도 복사도 없다. wasm에서는 호출한 스레드에서 돈다.
- **덧붙이기**는 새 샘플만, 호출한 스레드에서 읽는다.

#### Apple M4 측정

`crates/renderer/examples/monotonic_bench.rs`로 잰 결과와 측정 환경은 영어 절
[Measured on Apple M4](#measured-on-apple-m4)에 있다. 요약하면 다음과 같다(Metal, 1280×720,
화면 배율 1, 오프스크린 타깃, 프레임은 CPU와 GPU를 합친 시간).

- 1억 샘플 전체 호출(웜): f64는 38.5–40.0 ms, i16은 21.8–22.0 ms. 거의 전부가
  `set_monotonic`의 축소 시간이다.
- 5천만 샘플 창을 25만 샘플씩 밀기: f64 프레임 2.65–2.95 ms(336–367 프레임/초).
  `prepare_monotonic`은 창 크기와 상관없다.
- i16 충실도 검사: 1억 샘플에서 데이터의 min..max를 1.5 px 넘게 놓친 열은 없고, 한 샘플짜리
  스파이크 100개를 모두 지켰다.

### 정확도

같은 샘플을 보통 선으로 그린 차트와 비교하면 다음과 같다.

- **선**(#999)은 픽셀마다 그 픽셀을 가장 많이 덮는 조각 하나의 덮임을 칠한다. 보통 선은 픽셀
  위의 조각을 모두 겹쳐 칠하므로, 조각이 겹치는 곳(모든 이음매, 그리고 엔벨로프가 열 가장자리마다
  모아 두는 짧은 조각들)의 가장자리가 선 굵기보다 진해진다. 가파른 1.5 px 선이 2.1 px로 보이고
  열마다 매듭이 생겼다. 단조 선은 스타일에 적힌 굵기 그대로 그린다. 조각 하나하나는 보통 선과 같은
  덮임, 안티에일리어싱 폭, 샘플로 그리므로 겹치는 곳만 다르다. 점선과 스케치 스타일의 단조 선은
  보통 선을 그대로 쓴다.
- **희소한 보기**(픽셀 열마다 보이는 샘플 4개 이하)는 샘플을 모두 남긴다. 1배와 2배에서 조각이
  겹치는 곳을 빼면 보통 선과 같고, 겹치는 곳도 보통 선보다 진하게 칠하지 않는다.
- **조밀하거나 섞인 보기**는 열마다 첫 샘플, 가장 낮은 샘플, 가장 높은 샘플, 마지막 샘플로 열의
  범위를 그린다. 한쪽 그림이 칠한 픽셀은 모두 다른 쪽이 칠한 픽셀에서 1픽셀 안에 있으며, 1배와
  2배, 가는 선과 굵은 선에서 모두 그렇다. 바이트까지 같지는 않다. 전체 그리기는 샘플마다
  안티에일리어싱된 선을 하나씩 쌓고, 선 가장자리가 샘플의 열 안 위치에 따라 이웃 열까지 번지기
  때문이다.
- **덧붙이기와 열 단위 밀어내기**는 같은 창을 전체 호출한 결과와 바이트까지 같다. **열보다 작은
  밀어내기**는 전체 그리기와 1픽셀 안에서 같다.
- **픽셀 한 열보다 좁은 끊김**은 이어서 그린다. 화면 해상도로는 구분할 수 없는 끊김이다. 더 넓은
  끊김은 선을 끊으며, 끊김이 한 열을 차지할 때까지 확대하면 보인다.
- 남긴 점은 밀어냈든 아니든 전체 그리기와 정확히 같은 자리에 놓인다.
- **기준선까지 채우기**(#532)도 같은 규칙을 따른다. 남긴 점을 이은 선은 열마다 그 열의 가장 낮은
  샘플과 가장 높은 샘플을 지나므로, 채움은 그 열에서 `min(lowest, b) ..= max(highest, b)`를
  덮는다. 모든 샘플을 채운 것과 같은 범위다. 모든 샘플을 같은 채움으로 그린 보통 선과 비교하면
  희소한 보기는 선이 겹치는 곳을 빼면 같고, 조밀하거나 섞이거나 끊기거나 밀어낸 보기는 기준선이 데이터
  아래든 안이든 위든 1배와 2배에서 1픽셀 안에서 같다. 채움은 전체 호출, 덧붙이기, 밀어내기,
  `resize`, `fit_layout`을 선과 똑같이 따른다.

### 상호작용(M6)

- **피킹**(`pick`, `pick_data`, 마우스 올림, 클릭 선택)은 다른 등록 차트처럼 차트의 잉크 마스크를
  읽어, 포인터에서 픽 사거리 안에 시리즈가 그린 잉크가 있으면 적중한다(#381). 적중하면 포인터에
  가장 가까운 남긴 점의 논리 샘플 번호를 알려 준다. 최근접 데이터 커널이 남긴 점을 훑고, 각 행은
  공유 엔벌로프를 거쳐 샘플 번호로 돌아간다. 선에서 벗어나면 아무것도 고르지 않는다. 조밀한 열의
  픽셀은 정확히 그 열의 남긴 점으로 그린다. 채움도 그린 잉크이므로, 보통 채운 선처럼 채움 안의
  포인터는 시리즈에 적중하고 가장 가까운 남긴 점을 알려 준다.
- **선택 강조**는 선택한 샘플 번호의 남긴 점에 고리를 그린다. 엔벌로프가 남기지 않은 샘플에는
  고리가 없다.
- **행 강조**(#651): 행 집합을 지정한 시리즈(`SeriesConfig::highlight_rows`)는 집합의 샘플 번호마다
  그 샘플이 속한 픽셀 열의 엔벌로프 범위를 선택 강조 색으로 그린다. 너비는 선 굵기에 양쪽 외곽선을
  더한 만큼이다. 남긴 점이든 아니든 집합의 모든 샘플을 그리고, 샘플 수를 넘는 번호는 그리지 않는다.
  소스는 읽지 않는다.
- **`step_selection`**은 남긴 점을 따라 이동한다.
- **범례**에는 시리즈 색의 선 기호가 나오고, 선을 채우면 그 아래에 채움 색 띠가 붙는다. 테마의
  색 순환과 채움 불투명도가 둘 다 바꾼다.
- **레이어**: 오버레이와 서브플롯(자기 x 범위와 너비)을 모두 지원한다. 오버레이는 기본으로 부모의
  x 축을 따르고, `link_x`를 끄면 자기 x 축을 가진다. 그래서 다른 시계나 다른 간격으로 기록한
  묶음도 같은 플롯에 겹치고, 묶음마다 전체 호출·추가·Autoscale이 자기 x 축만 움직인다(플레이그라운드의
  "Monotonic x (two clocks)" 장면). 한 x 축을 함께 쓰는 묶음은 함께 움직이므로, 그 축을 움직이는
  호출에는 모든 묶음의 소스가 필요하다.
- **꾸밈 요소와 플롯**: 제목, 범례, 축 제목, 눈금 라벨, 플롯 끌기는 편집기의 `nudge`와 `drag`로
  한다. 데이터 영역 크기 조정은 플롯 사각형을 넘기는 `resize`이므로 소스를 받는다.
- **내보내기**: PNG, SVG, PDF를 어떤 배율로도 내보낸다. 매핑이 화면과 다르면 소스를 함께 넘긴다.
- **스트리밍**: 스트리밍 표시에 든 단조 시리즈는 거부한다(`StreamedMonotonic`).

### 오류

축약에서 난 오류는 `FiggyError::Monotonic { group, error }`에 `MonotonicError`로 담겨 온다.

| `MonotonicError` | 원인 |
|---|---|
| `InvalidGrid { start, interval }` | `start`가 유한하지 않거나, `interval`이 유한한 양수가 아니다. |
| `InvalidMapping { .. }` | x 범위가 유한하지 않거나 증가하지 않는다. 또는 플롯 너비가 0이다. |
| `UnsupportedXMapping` | x 축이 선형이 아니거나 끊겨 있다. |
| `InvalidStride`, `InvalidColumn { column, stride }` | `MonotonicInterleaved::new`에 0인 `stride`나 프레임 밖의 열을 넘겼다. |
| `NotBuilt` | 묶음의 첫 전체 호출 전에 덧붙였다. |
| `ChannelCountChanged { expected, found }` | 채널 수가 다른 소스를 덧붙였다. 전체 호출을 해야 한다. |
| `SlidePastKept` | 세기만 하고 남기지 않은 샘플이 밀어내기로 화면에 들어온다. 전체 호출을 해야 한다. |
| `CountOverflow` | 묶음의 샘플 수가 `usize`를 넘친다. |
| `OutOfMemory` | 엔벌로프 메모리를 할당하지 못했다. |
| `SourceRequired { change }` | `MonotonicEnvelope::check_mapping`이 다른 매핑을 발견했다(렌더러 코어). |

차트가 직접 거부하는 경우는 다음과 같다. `RuleKind`로 적은 오류는 오류의 `kind` 필드에 그 값이
들어 있다.

| 오류 | 원인 |
|---|---|
| `FiggyError::UnknownMonotonicGroup { group }` | 그 묶음을 가리키는 시리즈가 차트에 없다. |
| `FiggyError::MonotonicSourceRequired { series_id, change }` | 크기 조정, 배치 맞춤, 내보내기가 소스를 넘기지 않은 묶음의 시리즈를 옮긴다. 아무것도 바뀌지 않는다. |
| `FiggyError::ReservedColumnId { id }` | 호스트가 엔벌로프 컬럼을 쓰거나 지우려 했거나, 그 컬럼의 단조 시리즈가 아닌 시리즈가 읽으려 했다. |
| `RuleKind::MonotonicRange` | `MonotonicRange::X`의 범위가 유한하지 않거나 증가하지 않는다. |
| `RuleKind::MonotonicMappingEdit` | 편집기에서 매핑을 바꾸려 했다. |
| `RuleKind::NoFeasibleLayout` | 크기 조정의 플롯 사각형을 여백으로 놓을 수 없다. |
| `RuleKind::MonotonicChannel { channel, channels }` | 시리즈가 묶음의 소스에 없는 채널을 가리킨다. |
| `RuleKind::MonotonicColumnTaken { column }` | 엔벌로프 컬럼 id를 이미 호스트 컬럼, 다른 시리즈, 다른 차트가 쓰고 있다. |
| `RuleKind::MonotonicGeneralChart` | 일반 차트 호출에 단조 시리즈를 넘겼다. |
| `RuleKind::MonotonicFeynman` | `register_monotonic_chart`나 `MonotonicChart::set_series`에 Feynman 시리즈를 넘겼다. |
| `RuleKind::StreamedMonotonic` | 스트리밍 표시에 단조 시리즈가 들어 있다. |
| `MonotonicXAxis`, `MonotonicChartKind`, `PolarMonotonic`, `MonotonicInterpolation`, `MonotonicFill`, `MonotonicGroupEmpty`, `MonotonicColumns`, `MonotonicColumnsShared` | 문서가 [차트](#차트)의 규칙(x 축, 차트 종류, 선, 다른 시리즈까지 채우기(`MonotonicFill`. 기준선까지 채우기는 받는다), 빈 묶음 이름, 엔벌로프 컬럼 id)을 어긴다. |

### 한계

- **선 굵기.** 엔벌로프는 그리는 배율에서 플롯 양쪽 바깥으로 64픽셀 열까지 닿는다. 장치 픽셀로 약
  120픽셀(선 굵기에 표시 배율이나 내보내기 배율을 곱한 값)까지의 선은 가장자리를 전체 그리기와
  똑같이 그린다. 더 굵은 선은 플롯 가장자리의 잉크를 놓칠 수 있다. 굵기 변경은 일반 스타일
  수정이므로 소스가 필요 없다.
- **x 축.** 직교 2D 차트의 선형·수치형·끊김 없는 축만 쓴다.
- **선만 그린다.** 산점도, 마커, 계단 보간은 없다. 채움은 기준선까지만 하고 다른 시리즈까지는
  하지 않는다.
- **소스 없이 매핑을 바꾸는 몸짓은 없다.** 브라우저에서는 단조 차트의 휠·끌기 확대가 꺼져 있고,
  크기 조정과 데이터 영역 크기 조정은 호스트가 소스를 넘길 때까지 기다린다.
- **스트리밍은 지원하지 않는다.**
- **개수 제한은 없다**(M7).

### 코어

`MonotonicEnvelope`는 축약만 따로 떼어 낸 타입으로, 모노토닉 차트 뒤에 있는 렌더러의 CPU 캐시다.
`MonotonicMapping`, `MonotonicGrid`, `VisibleSlice`, `MonotonicView`, `EnvelopeCell`, `CELL_POINTS`,
`same_mapping`과 함께 숨겨진 `figgy_model::internal::monotonic` 모듈에 있다(#496). 호스트는
`MonotonicChartId` 핸들로만 닿는다(규칙 M4). 이 모듈은 호환성을 약속하지 않으며, 아래 설명은 렌더러가
쓰는 방식이다.

- `MonotonicEnvelope::empty()`로 만든다. `set_monotonic(&source, &mapping)`이 전체 호출이고
  `append_monotonic(&new, MonotonicAppend::new(sliding))`이 덧붙이기이며, 동작은 위와 같다. 둘 다
  `MonotonicUpdate`를 돌려준다.
- `MonotonicMapping`은 x 범위, 장치 픽셀 단위의 플롯 너비, x 축 스케일·끊기·뒤집기, 그리고 플롯
  양쪽 바깥에 둘 픽셀 열 수인 `margin_px`를 담는다.
  `MonotonicMapping::linear(x_min, x_max, plot_width_px)`는 여백이 없는 기본 매핑을 만든다. 샘플
  `i`는 플롯 열 `floor((start + i × interval - x_min) / x_per_pixel)`에 들어가며,
  `x_per_pixel = (x_max - x_min) / plot_width_px`다.
- `check_mapping(&current)`는 `current`가 엔벌로프를 만든 매핑(밀어내기 반영)과 다르면
  `SourceRequired { change }`로 실패한다. 엔벌로프는 스스로 다시 만들 수 없으므로 전체 호출을 한다.
- `is_grid_aligned()`는 열이 현재 x 범위에 맞춰져 있는지(픽셀 오프셋이 없는지) 알려 준다.
- 채널마다 슬롯이 `slots()`개, 곧 `w + 3`개 있다. `w`는 플롯 너비에 양쪽 여백을 더한 값이다.
  슬롯은 왼쪽 경계 샘플(열 0 왼쪽의 마지막 샘플), 열 `0..w`, 열 `w`(열보다 작은 밀어내기에서 보일
  수 있으므로 통째로 둔다), 오른쪽 경계 샘플(열 `w` 오른쪽의 첫 샘플) 순서다.
  `cell(channel, slot)`은 점을 최대 4개 담은 `EnvelopeCell`을 돌려주며, 점마다 값과 샘플 번호가
  있다.
- 채널을 그리려면 셀 안에서 `cell.linked(k)`가 참인 곳의 점 `k`와 `k + 1`을 잇고, 한 셀의 마지막
  점과 다음 비어 있지 않은 셀의 첫 점은 `EnvelopeCell::joins`가 참일 때(둘 다 유한하고 샘플
  번호가 연속) 잇는다.
- `column_of_x(x)`는 x가 놓인 열을, `pick(channel, column, y)`는 그 열에 남긴 점 가운데 `y`에 가장
  가까운 점의 샘플 번호와 값을 돌려준다.

### 보장(M1–M7)

단조 선 시리즈가 지키는 약속이다. 다른 문서는 이를 M1–M7로 가리킨다.

- **M1. 입력.** 샘플은 값과 `start`, `interval`을 함께 담은 `MonotonicSource`로만 들어오며,
  샘플을 읽는 호출마다 넘긴다. `start`나 `interval`을 따로 받는 호출은 없다. 샘플을 컬럼으로
  올리지 않는다.
- **M2. 축약.** 픽셀 열마다 첫 샘플, 가장 낮은 샘플, 가장 높은 샘플, 마지막 샘플로 줄인다. 전체
  호출 뒤나 열 단위 변경 뒤에는 열마다 모든 선분을 그릴 때와 같은 범위를 덮으며, 희소한 보기는
  겹치는 조각을 한 번만 칠하는 것(#999)을 빼면 전체 그리기와 같은 그림을 그린다. 열보다 작게 밀어내는 동안에는 다음 전체 호출이 다시 맞출
  때까지 픽셀 한 열 미만만큼 다를 수 있다. 열보다 좁은 끊김은 보이지 않는다. 기준선까지 채우면
  열마다 그 열의 범위에서 기준선까지 덮으며, 모든 샘플을 채운 것과 같다.
- **M3. 메모리.** 차트는 엔벌로프(열마다 점 4개 이하. 크기는 플롯 너비와 채널 수로 정해지며 샘플
  수와 무관하다)와 그것을 만들 때 쓴 스칼라 값만 보관한다. 샘플 복사본을 두지 않으므로
  엔벌로프를 다시 만드는 호출은 모두 소스를 받는다.
- **M4. 재계산.** 전체 호출은 처음부터 축약한다. 샘플을 덧붙이는 것은 `append`뿐이고, 앞쪽 열을
  버리는 것은 밀어내기 `append`뿐이다. 덧붙이기는 스케일을 바꾸지 않는다. 매핑은 소스를 받는 호출
  넷(`set_monotonic`, `append_monotonic`, `resize`, `fit_layout`)만 옮긴다. 일반 차트 호출은 단조
  차트에 닿지 못하고, 문서 편집기는 매핑을 옮길 편집을 거부한다.
- **M5. 스트리밍과 무관.** 단조 시리즈는 스트리밍 런타임을 쓰지 않으며, 스트리밍 표시에 든 단조
  시리즈는 거부한다.
- **M6. 상호작용.** 선 시리즈의 상호작용을 모두 지원한다([상호작용](#상호작용m6) 참고). 마우스
  올림, 클릭 선택, `step_selection`, 선택 강조는 남긴 점의 샘플 번호를 알려 주며 소스가 필요 없다.
- **M7. 개수 제한 없음.** 샘플, 채널, 열 수와 간격(stride)에 상한이 없다.

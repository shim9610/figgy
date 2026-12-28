# Native Rust usage / Rust 사용법

[Start here](https://github.com/shim9610/figgy/blob/master/README.md#quick-start) · [한국어 시작하기](https://github.com/shim9610/figgy/blob/master/README.ko.md#빠른-시작)

## 1. Usage

### Toolchain and builds

The repository pins **Rust 1.99.0** in
[`rust-toolchain.toml`](https://github.com/shim9610/figgy/blob/master/rust-toolchain.toml), including the wasm32 target,
rustfmt and clippy. With rustup installed, commands in this checkout select
that toolchain automatically. The package manifests declare Rust 1.99 as the
support floor; earlier toolchains have not been validated. Use the committed
`Cargo.lock` with `--locked` when building this checkout; downstream crates
resolve dependencies with their own lockfile.

```bash
cargo check --locked --workspace --all-targets --all-features
npx wasm-pack@0.15.0 build crates/web --release --target web --locked
```

### Package names and compatibility

The Cargo packages are `figgy-renderer` and `figgy-model`, and their Rust
library names are `renderer` and `model`: code imports `renderer::...` and
`model::...`, and each dependency names its package with the `package` key
shown below.

Use the renderer's optional `serde` feature for serialization of its re-exported
model types; no direct model dependency is needed for that. Direct host GPU
sharing requires wgpu 30. The WASM wrapper (`figgy`, the browser product) is a
separate package with `publish = false`; its publication target is
[open](https://github.com/shim9610/figgy/issues/57).
See [Rust API contracts](API.md) for ownership, frame lifetimes,
render targets and compatibility policy.

### Adding the dependency

```toml
[dependencies]
renderer = { package = "figgy-renderer", version = "0.19" }
wgpu     = "30"
```

This installs `figgy-renderer` 0.19 from crates.io. A crate that uses the
model types without the renderer depends on
`model = { package = "figgy-model", version = "0.13" }`.

For a local checkout, replace `version` with a `path` relative to the consuming
application's `Cargo.toml`. A native program needs no async executor: every call
that waits for the GPU has a `_blocking` form (see
[GPU results](#gpu-results-awaited-blocking-or-checked)), as
[examples/line.rs](examples/line.rs) uses.

### Host crates

The default library features require neither winit, egui nor iced. Add only the
host crates you use (the repository's egui examples are a separate
[example crate](https://github.com/shim9610/figgy/blob/master/examples/egui) with these dependencies):

```toml
# winit standalone
winit = "0.30"

# egui embedded: the egui_figure widgets (crates/egui), or the raw pattern below
egui_figure = "0.1"
eframe     = { version = "0.38", default-features = false, features = ["wgpu", "default_fonts", "x11", "wayland"] }
egui       = "0.38"
egui-wgpu  = "0.38"
```

The X11/Wayland features above enable Linux window creation; select the Linux
window backends appropriate for your host. For iced, see
[iced integration status](#iced-integration-status).

### Editing and refreshing a chart

To edit a chart, change only the fields you need in its `Config`, the single
source of truth (SSOT) from which its view and exports are derived. For example,
write axis `min` / `max` through `Chart::with_axis_range_change` to preserve tick
settings. Convenience helpers such as `set_x_range`, `auto_fit_*` and `with_title`
also adjust related ticks, labels or title layout. See the
[operation table and range-only example](API.md#direct-ssot-edits-and-convenience-helpers)
before choosing an edit path.

For the full model-edit → prepare → pick → redraw → export sequence, including
the distinction between logical and physical pointer coordinates, see
[the native API workflow](API.md#native-edit-pick-and-export-workflow).

Cartesian hosts own the derived `ChartView` and, with `prepare`, the series'
`ChartStyle` values. After changing axes, grid, labels, legend or panel size
through the `Chart`, just prepare: `prepare` redraws the view's text and axis
raster when the chart changed since the view was drawn, with the element
`chart.select(..)` names drawn selected. `refresh_axis(view, chart, rect,
AxisRefresh::new())` (with `.with_selected(Some(id))` for a highlight) is for
a host that redraws the raster itself. After changing a series' appearance,
mapped styles or identity, recreate its `ChartStyle` with
`create_style_for_series(&series, StyleOptions::new())` (with
`.with_display_scale(scale)` at the display scale the style was built for);
`prepare` does not rebuild it. Charts registered with
`Renderer::register_chart` keep their own style cache, updated through their
handle (`renderer.chart_mut(id)?.set_config(..)` / `.set_series(..)`), and
`prepare_registered` redraws the caller-owned `ChartView` from the stored
chart and its selection.

Every value the renderer fits is fitted once, where the renderer first holds
the chart and its series ([#357](https://github.com/shim9610/figgy/issues/357)).
`register_chart` with a new chart's config (`LayoutState::Fitted`:
`Chart::sized`, `default::config_for_series`, the family presets) fits its
axis ranges (the `fit_ranges` path), its layout, the scale of every
auto-scaled vector series and the stroke share of every energy-level
series' column slots (`slot_fraction`, narrowed so the level labels fit
their own lane), and stores them in the chart's config and
series; draws and exports read them as stored and nothing refits them on
its own. A `Fixed` config, such as a loaded document, is registered as
given. `register_chart_as_given(config, series)` registers any config
without the fit, and `Chart::as_given(config)` makes a chart object
without the layout fit `Chart::new` makes. A streamed source cannot be
fitted (rule 8): `register_chart` refuses a new chart over one with
`ColumnNotResident`; register it as given.
See the [edit table and compiled example](API.md#cartesian-edits-update-the-derived-inputs-before-preparing).

A redraw also reports tick settings the axis raster could not draw as written.
Read `view.render_warnings()` after a prepare that redrew the view: each
`RenderWarning` names the axis, the value as written and the value drawn, such
as a `major_spacing` that would need more than 1000 intervals and was drawn at
automatic spacing. The list is re-derived only when the view is rasterized,
never per frame. Compare it
with the previous list to show only changes. The same list ends with the
annotation layer's `AnnotationSkipped` warnings for items the annotation raster
could not place, then, on a registered chart's view, `LegendSymbolMismatch`
warnings for legend symbols that do not draw the series they name
([#483](https://github.com/shim9610/figgy/issues/483); a held chart's view has
no series, so its host calls `Config::legend_warnings(series)`; see
[CONFIG.md](CONFIG.md)). After an edit of `config.annotations.items`, `refresh_axis`
redoes the annotation rasters together with the axes, and `refresh_annotations`
redoes only the annotation layer (its underlay and overlay textures). Registered
charts report that edit through `ChartRenderStamp::needs_annotation_raster_since`
(see [the annotation layer](INTERACTION.md#annotation-layer)).

Constructors initialize base resources; they do not create every pipeline in
advance. Use explicit `prewarm_all` or detached preparation when needed,
following the [constructor/prewarm table](API.md#construction-and-prewarming).
On native, a device bundle creates pipelines through a wgpu pipeline cache
when the device has `Features::PIPELINE_CACHE`; a host can save its bytes and
load them in the next run ([pipeline cache](API.md#pipeline-cache-native)).
`set_memory_budget` is a policy for checked allocations, not a hard VRAM ceiling;
the [budget contract](API.md#gpu-memory-accounting-and-budget-scope) lists its
initial-pool behavior, tracked lifetime and exclusions.

### Windows (DX12) shader compiler

wgpu compiles shaders on DX12 with DXC when it can: with its `static-dxc`
feature, or with `dxcompiler.dll` (1.8.2502 or later, from the
[DirectXShaderCompiler releases](https://github.com/microsoft/DirectXShaderCompiler/releases))
beside the executable or on the DLL search path. Without either it falls back
to FXC, the old compiler, which draws the same charts but compiles several
times slower: on a GitHub `windows-2025` runner the renderer's full pipeline
set took 1,465 s with FXC against 352 s with DXC, and some field and box plot
pipelines take 6 to 24 s each on first use
([measurements](https://github.com/shim9610/figgy/blob/master/ci/shader-compilation.md#fxc-on-native-dx12-974)).
The easiest choice is the feature in the host's own wgpu dependency,
`wgpu = { version = "30", features = ["static-dxc"] }`; a host that ships the
DLL can name it with `wgpu::Dx12Compiler::DynamicDxc` in its
`InstanceDescriptor`'s `backend_options.dx12.shader_compiler`. The `helpers`
feature's `Renderer::headless` reads `WGPU_DX12_COMPILER` (`dxc`,
`staticdxc` or `fxc`) from the environment. The
[pipeline cache](API.md#pipeline-cache-native) does nothing on DX12, so
every run compiles again; prewarm the pipelines a host needs
([constructor/prewarm table](API.md#construction-and-prewarming)) off the
first frame.

### Standalone setup and drawing (winit + figgy)

The following initialization/draw fragment belongs in a winit
`ApplicationHandler::resumed` handler, with `event_loop: &ActiveEventLoop`.
See [winit_simple.rs](examples/winit_simple.rs) for the complete
event loop and persistent window/renderer state.

```rust
use std::sync::Arc;
use renderer::{
    Chart, ChartDrawItem, DataLineStyleConfig, DataRenderType, Renderer, Series, SeriesConfig,
    color::Color, default, layout::{ChartArea, Rect}, line::LineStylePreset,
};

let window = Arc::new(event_loop.create_window(winit::window::Window::default_attributes()).unwrap());
let size = window.inner_size();

// One-line setup — figgy owns instance/adapter/device/queue/surface/swap chain.
// `WindowOptions::new()`: a 16 MiB column pool that grows on demand, the
// basic shader set, the first adapter that presents to the window.
let mut renderer = Renderer::for_window_blocking(
    Arc::clone(&window),
    (size.width, size.height),
    renderer::WindowOptions::new(),
).unwrap();

// renderer.add_column takes `&dyn ColumnSource`. A `Vec` or slice of f64,
// f32, u32 or Option<f64> uploads as it is; implement the trait on your own
// type (see `ColumnSource` section below) for ndarray, polars Series, mmap, anything.
let xs: Vec<f64> = (0..1024).map(|i| i as f64 * 0.01).collect();
let ys: Vec<f64> = xs.iter().map(|x| x.sin()).collect();
renderer.add_column("x", &xs).unwrap();
renderer.add_column("y", &ys).unwrap();

// Chart — builder pattern.
let mut config = default::default_config();
config.chart_area = ChartArea(Rect { x:8, y:8, width: size.width.saturating_sub(16).max(1), height: size.height.saturating_sub(16).max(1) });
let mut chart = Chart::new(config)
    .with_title("Sine")
    .with_x_title("x")
    .with_y_title("sin(x)");

// Series = SeriesConfig (declaration) + ChartStyle (GPU style auto-built from that declaration).
let line = DataLineStyleConfig::new()
    .with_line_style(LineStylePreset::Solid)
    .with_line_color(Color::from_rgb8(20, 110, 230))
    .with_line_width(2.0);
let mut cfg = SeriesConfig::new(
    "sin", "x", "y",
    DataRenderType::Xy(renderer::data_config::XySeries::line(line)),
);
// A chart starts at a 0..1 placeholder range: fit every axis the series use
// to the registered columns (5% padding). For one axis or another padding,
// use `chart.auto_fit_x(&renderer, "x", 0.02)` and its family.
renderer.fit_ranges(&mut chart, std::slice::from_mut(&mut cfg)).unwrap();
let style = renderer.create_style_for_series(&cfg, renderer::StyleOptions::new()).unwrap();   // budget-checked ChartStyle
let mut view = renderer.create_chart_view(&chart, chart.config().chart_area.0, renderer::ViewOptions::new()).unwrap();

// frame loop:
let series = [Series { config: &cfg, style: &style }];
let mut items = [ChartDrawItem {
    view: &mut view,
    chart: &chart,
    series: &series,
}];
renderer.draw(Color::WHITE, &mut items).unwrap();   // acquire surface frame → prepare (redraws a stale raster) → encoder → pass → paint_prepared → submit → present
```

A real loop handles `draw`'s errors instead of unwrapping them: an acquire
failure is `FiggyError::SurfaceAcquireFailed { kind, .. }`, where `kind` says
whether to skip the frame, resize, or replace a lost surface with
`replace_surface` (which keeps the columns and charts). A lost device is
`FiggyError::DeviceLost`, and the host rebuilds the renderer
([Errors](API.md#errors)). `winit_simple.rs` handles each case.

A chart the renderer holds is picked through its id. Register it, draw it
once (the pick reads the ink that draw leaves), then pick at a window pixel;
picking enables itself on the first pick:

```rust,ignore
let id = renderer.register_chart(chart.config().clone(), vec![cfg.clone()])?;
let mut view = renderer.create_chart_view(&chart, chart.config().chart_area.0, ViewOptions::new())?;
renderer.draw_registered(Color::WHITE, &mut [RegisteredChartDrawItem { chart_id: id, view: &mut view }])?;
// On a click at window pixel (x, y), within 6 px of the ink:
let hit = renderer.pick_window_data(id, [x, y], 6.0)?.resolve_full_blocking()?;
// Highlight it: the selection is part of the document.
let mut config = renderer.chart(id)?.config().clone();
let mut selections = DataSelectionsConfig::empty();
selections.refs = hit.picked.iter().map(PickedData::to_ref).collect();
config.picked_data = Some(selections);
renderer.chart_mut(id)?.set_config(config)?;
```

A pick before the chart's first on-screen prepare is refused with
`FiggyError::NotPrepared` instead of hitting nothing.
`examples/winit_pick.rs` runs this loop end to end.

### `ColumnSource` — the data adapter trait

`Renderer::add_column` takes `&dyn ColumnSource`: implement the trait on any container of yours. The values are uploaded during the call, so the host may drop or change its container afterwards. A source only writes values. The `ColumnPairWriter` it writes through records the column's statistics in that same pass: the finite minimum and maximum and the smallest finite value above zero. `writer.write_value(index, v)` writes an f64 as its `(hi, lo)` split and records `v` itself; `writer.write_pair(index, hi, lo)` records `hi as f64 + lo as f64`. A value the GPU reads as zero (below f32 range) is recorded as zero. Auto-fit reads them, and log-axis auto-fit uses the smallest positive value as the lower bound when the data contains zeros or negatives. Non-finite values are left out. A streamed source is measured the same way, one chunk at a time. Use `Renderer::add_hilo_column` with `&dyn HiLoColumnSource` for large absolute timestamps or coordinates that must preserve sub-f32 deltas.

`add_column` / `add_hilo_column` register a new id. To replace an existing id
atomically, use `upsert_column` / `upsert_hilo_column`: if the replacement
fails, the call returns the error and the previous column, the charts that use
it and picking stay as they were. A host that keeps derived state of its own
can call `begin_upsert_*`, read the provisional pool through the guard's
`pool()`, prepare that state, and then call the guard's `commit`, which cannot
fail; dropping the guard instead keeps the previous column. The renderer
updates picking either way.

```rust
pub trait ColumnSource {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool { self.len() == 0 }  // default

    /// Write every value as a `(value as f32, 0)` pair (or a `(hi, lo)`
    /// split), each index in `0..len()` once. null → `f32::NAN`.
    fn write_pairs(&self, writer: &mut ColumnPairWriter<'_>);

    /// `Single` when every value is written as `(value, 0)`: the resident
    /// upload then stages 4 bytes per value instead of 8 (#317).
    fn lanes(&self) -> ColumnLanes { ColumnLanes::Pair }  // default

    /// One streamed chunk: `writer.len()` values from `start`. Sources that
    /// are never streamed keep the default, which reports `Unsupported`.
    fn write_pair_range(
        &self,
        _start: u64,
        _writer: &mut ColumnPairWriter<'_>,
    ) -> Result<(), ColumnRangeWriteError> {
        Err(ColumnRangeWriteError::Unsupported)  // default
    }
}
```

**Built-in implementors**: `Vec<T>`, `[T]` and `&[T]` for `T` = `f64`, `f32`, `u32` and `Option<f64>` (`None` → NaN). Arrays are not implementors: pass `&arr.as_slice()`. The `f32` ones return `ColumnLanes::Single`.

```rust
pub trait HiLoColumnSource {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool { self.len() == 0 }

    /// Write every value as a `(hi, lo)` pair.
    fn write_pairs(&self, writer: &mut ColumnPairWriter<'_>);

    /// One streamed chunk, as for `ColumnSource`.
    fn write_pair_range(
        &self,
        _start: u64,
        _writer: &mut ColumnPairWriter<'_>,
    ) -> Result<(), ColumnRangeWriteError> {
        Err(ColumnRangeWriteError::Unsupported)  // default
    }
}
```

The `f64`, `f32` and `Option<f64>` implementors also implement
`HiLoColumnSource`; browser hosts should pass a
`Float64Array` through `registerColumnF64` for the first upload and
`updateRegisterColumnF64` for an explicit replacement when using timestamp
axes with large Unix epoch values.

`write_pairs` has no default: every source implements it. The column's
statistics always come from the values the source writes.

**Custom — time series / DataFrame / mmap / FFI data, anything**:

```rust
struct MyTimeSeries {
    samples: Vec<f64>,    // or Arc<[f64]>, ndarray::ArrayView, polars::Series, ...
}

impl renderer::ColumnSource for MyTimeSeries {
    fn len(&self) -> usize { self.samples.len() }
    fn write_pairs(&self, writer: &mut renderer::ColumnPairWriter<'_>) {
        debug_assert_eq!(writer.len(), self.samples.len());
        for (index, &sample) in self.samples.iter().enumerate() {
            writer.write_pair(index, sample as f32, 0.0);
        }
    }
}

renderer.add_column("temperature", &my_series)?;   // my_series: MyTimeSeries
```

A native `f32` container does the same: iterate the values and call
`writer.write_pair(index, value, 0.0)`, and return `ColumnLanes::Single` from
`lanes()` so the upload stages 4 bytes per value instead of 8; the pool and
the drawing are the same either way. A source that returns `Single` and writes
a non-zero second lane fails its upload. `ColumnPairWriter` takes values by
index, one pair at a time, and does not expose the mapped bytes, so a source
never handles wgpu types.

### Native examples — sine / RC / cross-section

```bash
cargo run -p figgy-renderer --example winit_simple
cargo run --locked --manifest-path examples/egui/Cargo.toml --example egui_embed
```

Each example shows:
- Three panels with different grid options (off / major / major + dotted minor);
  `winit_simple` adds a fourth panel with a heatmap and labelled contours
- Click selection of axes, tick labels, axis titles, chart titles, legends and the
  data area; dragging moves the selected element, and eight handles resize the
  data area
- The RC panel renders 2 series (charging + discharging)
- Line widths of 1 / 2 / 3.5 px across panels
- Legends
- DPI input + Save PNG button (egui) or `S` key (winit) → per-panel PNG bytes in memory → written by the example to `/tmp/figgy_*_panel_{i}.png`
- In `winit_simple`, the `A` key cycles the axis frame presets and the `C` key
  the series colour cycles

### Browser timestamp axes demo

`crates/web/timestamp-demo.html` exercises the browser timestamp path with
absolute Unix time values uploaded through `registerColumnF64(Float64Array)`
and explicitly replaced through `updateRegisterColumnF64`.
It lets you change the visible time window, data unit, timezone, fractional
second policy, label pattern, chart width, and export scale while the x axis
uses `LabelFormat::Timestamp` + `AutoCalendar` to choose non-overlapping labels.

```bash
npx wasm-pack@0.15.0 build crates/web --release --target web --locked
cd crates/web
python3 -m http.server 8142 --bind 127.0.0.1
# open http://127.0.0.1:8142/timestamp-demo.html
```

### Live editing at scale (`ssot_lab`)

```bash
cargo run --locked --release --manifest-path examples/egui/Cargo.toml --example ssot_lab
```

A 2×2 grid, one draw style per panel (Precise dashed / Sketch / Milkyway /
Constellation), all four series reading a single shared `x` pool column. The
sidebar edits the chart's configuration live: pan direction per x-linked
column pair, window width, and point density up to 3M/series (12M total, 5
columns), lower when the device allows a smaller pool. Every edit flows
through `Renderer::prepare` → `Renderer::paint_prepared`; the host needs no
`Mutex` and no per-frame `update_transform` call. The status box's `frames
skipped` counter counts panel frames that had no token or whose `paint_prepared`
call failed, so it shows whether a stale token made a panel skip a frame during
an edit.

### egui integration pattern (summary)

Most egui apps use the [egui_figure](https://github.com/shim9610/figgy/blob/master/crates/egui/README.md)
crate instead (#566), used as egui_plot's plots are: `Plot` for lines, points,
bars, box plots, candles, bands, histograms, heatmaps and annotations,
`PolarPlot`, `RadarChart` and `PieChart` for polar axes, radar polygons and
pies, `Plot3D` for surfaces, 3D lines and 3D points, and `MonotonicPlot` for live monotonic plots, with egui_plot's navigation and
figgy's interactions, and styles that follow `egui::Visuals`. The crate is built on the pattern below,
which stays the low-level path for hosts that drive the renderer
themselves.

The frame is split to match host callback shapes: every mutation lives in
`Renderer::prepare` (`&mut self`), pure command recording lives in
`Renderer::paint_prepared` (`&self`) — so the paint callback needs no
`Mutex` around the renderer:

```rust
// Sketch: parameter types are elided; see crates/egui/src/paint.rs in the
// repository for the full code.
// stored in CallbackResources as plain FiggyState
struct FiggyState { renderer: renderer::Renderer, panels: Vec<PanelEntry> }
struct PanelEntry { /* chart, view, … */ prepared: Option<renderer::PreparedFrame> }
struct FiggyCallback { panel_idx: usize /* one callback per panel */ }

impl egui_wgpu::CallbackTrait for FiggyCallback {
    fn prepare(&self, _device, _queue, _screen, _enc, resources) -> Vec<...> {
        let state = resources.get_mut::<FiggyState>().unwrap();
        // No raster or transform handling: prepare redraws a stale raster and
        // updates the transform itself. The panel lends its view
        // mutably and its chart and series immutably (disjoint fields), so
        // `state.renderer` stays free for this `&mut` call. The guard ends
        // this panel's frame when it drops (see "Frames" below).
        let mut frame = state.renderer.begin_frame();
        let prepared = frame.prepare(&mut items).unwrap();
        // store the token per panel — egui runs every callback's prepare before
        // any paint, so one shared token would be overwritten by later panels
        state.panels[self.panel_idx].prepared = Some(prepared);
        Vec::new()
    }
    fn paint(&self, info, render_pass, resources) {
        let state = resources.get::<FiggyState>().unwrap();
        let prepared = state.panels[self.panel_idx].prepared.as_ref().unwrap();
        // The target's size and egui's clip rectangle for this callback. The
        // paint sets the pass's scissor itself, so a scissor egui set before
        // the callback is lost: pass the clip, and a panel in a scroll area
        // is cut by it (#581). `offset` is the one `PaintTarget::place` gave
        // when the panel was placed (below).
        let clip = info.clip_rect_in_pixels();
        let target = PaintTarget::new((info.screen_size_px[0], info.screen_size_px[1]))
            .with_clip_at(
                [clip.left_px, clip.top_px],
                (clip.width_px.max(0) as u32, clip.height_px.max(0) as u32),
            )
            .with_offset(state.panels[self.panel_idx].offset);
        state.renderer.paint_prepared_to(render_pass, target, prepared).unwrap();
    }
}
```

`paint_prepared` takes the target's `(width, height)`. `paint_prepared_to`
takes a `PaintTarget`, which adds two things a host with clipped or
scrolled regions needs (#581):

- **A clip**, in physical target pixels (`with_clip`, or `with_clip_at` for
  a clip whose corner may be negative). Every scissor the paint sets is
  intersected with it and no viewport changes, so the chart is cut and not
  squeezed, and nothing outside the clip is touched.
- **A signed offset.** A chart area is unsigned, so a panel whose corner
  lies left of or above the target cannot name its place.
  `PaintTarget::place(corner, size)` returns the rectangle to prepare the
  chart at (its true size, with the negative coordinates of the corner
  replaced by 0) and the target whose offset puts it back at `corner`. The
  paint moves every viewport and scissor by the offset: the panel keeps its
  place and size and is cut by the target.

```rust,ignore
// When the widget is laid out: its corner may be negative.
let (chart_area, target) = PaintTarget::new(size).place([left_px, top_px], (width_px, height_px));
config.chart_area = ChartArea(chart_area);   // prepare the chart here
panel.offset = target.offset();              // keep it for the paint and the pointer
```

The offset may also be positive. A host can keep a chart prepared at one
place, `(0, 0)` say, and pass its whole position as the offset
(`with_offset`): scrolling then changes only the paint, and the chart is not
laid out or rastered again.

A radial chart takes the same target through `RadialFrame::draw_to` and
`BoundedAnnotationFrame::draw_overlay_to`, with the rectangle `place`
returns as its `area`.

#### Pointer positions with an offset

Picks, hover, hit maps and every rectangle the renderer reports are in the
coordinates the chart was **prepared** in, not where the offset painted it.
A host that paints with an offset converts at both ends:

- **Going in:** subtract the offset from a pointer position before any pick,
  hover, drag or hit test.
- **Coming out:** add the offset to any position or rectangle the renderer
  returns (the data area, a decoration's bounds, a hit map's boxes) before
  drawing over it or comparing it with the pointer.

```rust,ignore
let offset = panel.offset;                    // from PaintTarget::place
let to_chart = |p: [f32; 2]| [p[0] - offset[0] as f32, p[1] - offset[1] as f32];
let to_target = |p: [f32; 2]| [p[0] + offset[0] as f32, p[1] + offset[1] as f32];
let picked = renderer.pick_chart(id, GpuPickRequest::new(to_chart(pointer_px), chart_area, 1.0, 2.0))?;
let data_corner = to_target([data_area.x as f32, data_area.y as f32]);
```

A site that is missed shows only when the offset is not zero, that is, once
the chart is scrolled past the top or left edge of the target: picks and
hover then land beside the pointer by exactly the scrolled-off distance, and
overlays the host draws drift from the chart by the same amount. While the
chart is wholly on the target everything looks right, so test with a chart
scrolled out through the top-left. `egui_figure` keeps the two conversions
in one small type (`Space` in `crates/egui/src/shell.rs`, with `px` going in
and `points` coming out); a host can follow it.

#### Frames

A redraw retires the resources it replaced (the previous raster's textures
and buffers). They are destroyed, and their bytes credited, once the GPU
finishes the work submitted before the frame boundary that hands them to
the queue. The boundaries are:

- **A frame guard.** `renderer.begin_frame()` returns a `FrameGuard` that
  derefs to the renderer for `prepare*` and `paint_prepared`. Opening it
  retires what earlier frames left; inside it, `prepare*` retires nothing, so
  commands already recorded from one panel's token stay valid while the next
  panel prepares. Dropping the guard ends the frame (`end_gpu_frame`). Drop it
  after the frame's command buffers are submitted, or discarded: a guard
  dropped without a submit is harmless. The open frame belongs to the device
  bundle: while it is open, no renderer built from the same `RendererDevice`
  retires anything, and a guard that is never dropped (`std::mem::forget`)
  holds retired memory for the whole bundle.

  ```rust
  let mut frame = renderer.begin_frame();
  let prepared = frame.prepare(&mut items)?;
  // record frame.paint_prepared(&mut pass, size, &prepared), then
  queue.submit([encoder.finish()]);
  drop(frame); // or let it go out of scope
  ```

- **Automatic retirement.** A `prepare`, `prepare_registered` or
  `prepare_monotonic` outside a frame first retires the batch held over from
  earlier calls, before it retires anything itself. A host that never ends a
  frame therefore keeps at most about one frame of retired resources: over
  200 paced frames that each redraw a 400×300 raster, the retired bytes stay
  at about one raster (1.7 MB on lavapipe) once the GPU is idle, where they
  grew by every frame before (`tests/host_wrappers.rs`). Until the GPU
  finishes the previous frame, `gpu_memory_usage()` still counts the held-over
  batch beside what this frame retired.
- **`end_gpu_frame()`**, the explicit boundary the guard calls. It is
  idempotent and no longer needed to avoid the leak.

Without a guard, each prepare call is a frame of its own. A host that
records one panel's token and then prepares the next panel before
submitting keeps that token alive until the submit (a dropped token whose
resources were replaced would be retired by the next prepare), or opens a
guard for the whole frame. Memory safety never rests on this timing: wgpu
keeps a resource alive while a submitted command buffer uses it. Getting it
wrong shows as a validation error at the host's submit, not as a use after
free.

`renderer.frame_held_prepares()` reports how many prepares inside the open
frame found retired resources still waiting. A host that keeps a guard open
across frames sees it grow with every redraw, and its retired bytes with
it; every boundary resets it. It is a report, not a limit.

Renderer-owned submit paths (`WindowedRenderer::draw*` and panel export) report
that boundary themselves. A host that also records external passes must submit
those pending command buffers before invoking one of these paths; wgpu command
buffers are opaque, so the renderer cannot identify or retire only one host's
pending references.

`paint_prepared` is repeatable (the same token may be recorded into more than
one pass). `PreparedFrame` owns the resolved draw inputs, so paint neither
reconstructs nor receives `items`. If a captured renderer resource changes
between the two phases, paint records nothing and returns
`FiggyError::StalePreparedFrame` — recover with a fresh `prepare` next frame.
The contour labels (automatic or at explicit anchors), computed arc lengths
and star placements a token recorded are not overwritten by a later `prepare`,
even after the token is dropped, so a command buffer recorded from it stays
valid until submission.

The host must submit a command buffer recorded from a token before the next
mutation of that token's `ChartView` (`refresh_axis`, `update_transform`, or a
later `prepare` using the same view). The renderer rejects stale input before
recording, but it cannot inspect or order a command buffer once the host holds
it.
The one-shot `Renderer::paint(&mut self, …)` is for hosts that own
the renderer exclusively during their frame (winit loop, wasm wrapper): it
runs both phases back to back.

Full version: egui_figure's [paint callback](https://github.com/shim9610/figgy/blob/master/crates/egui/src/paint.rs),
and the raw [ssot_lab.rs](https://github.com/shim9610/figgy/blob/master/examples/egui/examples/ssot_lab.rs). Every
egui example prepares each panel inside its own frame guard, dropped at the
end of the callback: egui records no figgy command until every callback has
prepared and submits each frame before the next one prepares, so nothing
recorded refers to what the guard retires;
[tools/playground/src/main.rs](https://github.com/shim9610/figgy/blob/master/tools/playground/src/main.rs)
is a host that ends its frame after its own `queue.submit`.

### GPU results: awaited, blocking or checked

A pick, an extent, a radial pick, an export and `wait_submitted_work` read a
GPU result back. Each can be waited for in three ways with the same result;
only the wait differs.

| Wait | Calls | Where it waits |
|---|---|---|
| Awaited | `ticket.resolve().await`, `renderer.export_png(..).await`, `wait_submitted_work().await` | Native: the device bundle's poll thread polls the device and the future is `Pending` until the work completes. Browser: the browser polls the device. |
| Blocking (native) | `ticket.resolve_blocking()`, `export_png_blocking(..)`, `wait_submitted_work_blocking()` | The calling thread polls the device until the work completes. |
| Checked | `ticket.try_resolve()` | Never waits: `TryResolve::Ready(result)` once the work has completed, `TryResolve::Pending(ticket)` before, to check again on a later frame. |

`RendererDevice::new` starts one poll thread per device bundle on native,
shared by the bundle's clones, its renderers and every pending ticket. The
thread parks while nothing is pending and exits once all of them are gone. A
host that makes blocking calls only builds the bundle with
`RendererDevice::blocking`, which starts no thread; an awaited wait on it
fails with `FiggyError::AsyncWaitUnavailable` instead of never completing.
One rule covers both forms: a call that waits is an `async fn`, and native
has one `_blocking` twin of it where a host needs one
([async calls and their blocking twins](API.md#async-calls-and-their-blocking-twins)).
A ticket on a streamed series resolves by `resolve` only
(`GpuPickError::Streamed`).

In an immediate-mode UI a hover pick fits `try_resolve`: submit the pick on
a pointer move, keep the ticket next to the panel, and check it each frame.
No thread blocks and the ticket needs no lock:

```rust
// Sketch: `pending: Option<GpuPickTicket>` lives in the panel's state.
if let Some(ticket) = pending.take() {
    match ticket.try_resolve()? {
        renderer::TryResolve::Ready(hit) => hover = hit,
        renderer::TryResolve::Pending(ticket) => pending = Some(ticket),
    }
}
```

### iced integration status

figgy ships no iced integration while iced 0.14 remains on wgpu 27: wgpu
device, queue, and render-pass types cannot be shared across major versions.
An embedder follows the same `prepare` / `paint_prepared` ownership pattern
as the other hosts above.

### Series constructors

With the `helpers` feature (on by default), each chart family has a
constructor on `SeriesConfig` that names its columns and draws with the
host style defaults. Chainable modifiers set the common fields; any other
field is set on the returned series directly. The result is a plain
`SeriesConfig` value.

```rust
use renderer::{ScatterShape, SeriesConfig, color::Color, line::LineStylePreset};

let series = [
    SeriesConfig::line("sine", "x", "y").label("sin x").width(2.0),
    SeriesConfig::scatter("samples", "x", "noisy")
        .label("samples")
        .color(Color::from_rgb8(214, 39, 40))
        .marker(ScatterShape::Diamond, 7.0)
        .y_errors("sigma"),
    SeriesConfig::line("trend", "x", "fit").dash(LineStylePreset::Dash).fill_to(0.0),
];
```

The families: `line`, `scatter`, `scatter_line`, `stem`, `histogram`,
`heatmap`, `contours`, `hexbin`, `rgb_image`, `vectors`, `vectors_grid`,
`vectors_3d`, `streamlines`, `category_bars`, `box_plot`, `range_bars`,
`timeline_bars`, `range_links`, `radar`, `ternary`, `parallel`, `tri_mesh`,
`energy_levels`, `feynman` and `monotonic_line` (and `of_kind` for any
`DataRenderType`). Each is named after its kind (`timeline_bars` builds a
`range_bars` series in the timeline look), and none takes a colour: a
series starts in the first colour of the default cycle
(`ColorCycle::DEFAULT`, the `Balanced` preset) until `.color(c)` or a
theme's palette colours it
([#357](https://github.com/shim9610/figgy/issues/357); it started in black
before), except that `timeline_bars` colours its bars by row and
`range_links` starts amber. A constructor cannot know where its series will stand, so the
series list gives the order: `config.apply_palette(&mut series, palette)`
gives series `i` the palette's colour `i` in every part its kind draws in
a palette colour, and `default::config_for_series(&mut series)` applies
`ColorCycle::DEFAULT` that way. The colours are written into the series,
so the document holds what is drawn (see [Palette presets](#palette-presets)). Matrices are
named with `MatrixRef::columns_are_x` or `columns_are_y` (and
`with_layout`). A family that needs its chart set up (a category axis,
polar, ternary or parallel axes) still validates against that chart.

One-line modifiers cover what most charts of a kind set:

- Any series: `label`, `color`, `width`, `dash`, `marker`, `z` (3D).
- Lines and markers: `with_line`, `no_markers`, `fill_to`, `fill_between`,
  `fill_color`, `interpolation` (steps), `with_stem`, `horizontal` (a
  histogram's bars or sideways stems).
- Error bars: `x_errors`, `y_errors`, `error_bars` (widths and cap size),
  `error_color`.
- Point maps: `color_by`, `size_by`.
- Histograms: `bar_border`, `bar_gap`. A horizontal histogram names its
  columns swapped (counts, then edges) and chains `horizontal()`.
- Range bars: `range_colors` (up/down candles), `whiskers` (wicks),
  `connector` (a waterfall), `bar_labels` (also category bars).
- Box plots: `violin`, `outliers`.
- Fields and meshes: `shading`, `opacity`, `filled`, `contour_levels`,
  `contour_labels`.
- Vectors: `vector_scale`, `arrow_head` (also streamline arrows), `pivot`.
- Ternary: `region`.

Everything else goes through a closure on the family's sub-style:
`style_line`, `style_markers` (including a size map's `scale`),
`style_stem` (a stem's own colour, width or dash), `style_bars` (category
and range bars), `style_vectors` (minimum length, colour grid),
`style_contours`, `style_surface` (3D look), and two that hand over the
whole family series as `&mut` (`renderer::data_config::RangeBarSeries`,
`BoxSeries`):

```rust
use renderer::SeriesConfig;
use renderer::color::Color;
use renderer::data_config::{BoxPoints, CategoryBarLabels, RangeProgress};

let tasks = SeriesConfig::range_bars("tasks", "day", "begin", "end")
    .color(Color::from_rgb8(70, 110, 170))
    .bar_labels(CategoryBarLabels::Outside, owners)     // one string per bar
    .style_range_bars(|parts| {
        parts.progress = Some(RangeProgress::new("done", 0.35));
        parts.slot_width = Some(1.0);                   // a numeric (day) position axis
    });
let commute = SeriesConfig::box_plot("commute", "pos", "record")
    .color(Color::from_rgb8(60, 120, 110))
    .outliers("commute.outliers")
    .style_box_plot(|parts| {
        parts.style.notched = true;
        parts.points = Some(BoxPoints::new("commute.cat", "commute.value")); // a raincloud
    });
```

A modifier or closure that does not apply to a series' family leaves the
series as it is.

### Chart parts

With the `helpers` feature, the parts a host adds to a chart have
constructors too, and `Chart` takes them in a chain:

- `Color::with_alpha(a)`: the same colour at another alpha.
- `Annotation::reference_line(axis, value, color, width)`,
  `span(axis, from, to, fill)`, `text(anchor, text, color, size)` and
  `text_rich(anchor, rich_text)`, then `with_label`, `with_line_style`,
  `with_box` and `with_align`.
- `AxisOptions::overlay_y(title, color)`: the right-hand axis of an overlay
  layer, titled and coloured like its series; `AxisOptions::overlay_x(title,
  color)` is its top-side X axis, for an overlay with an X axis of its own.
- `AxisOptions::unit(scale, offset)`: the axis prints `scale * value +
  offset` ([#273](https://github.com/shim9610/figgy/issues/273)); see
  [Axis units](#axis-units).
- `Subplot::new(config, &series_ids)`, then `with_link_x(cell)` and
  `with_link_y(cell)`. A subplot's text is drawn smaller in a cell smaller
  than the parent chart (([#292](https://github.com/shim9610/figgy/issues/292)), see
  [`Subplot`](CONFIG.md#subplot-configsubplots));
  `with_text_scale(SubplotTextScale::Fixed)` keeps the stored sizes, and
  `Config::subplot_text_factor(i)` reads the factor a subplot draws with.
- `Chart::with_annotation`, `with_label_format` (both main axes),
  `with_x_unit` and `with_y_unit` (the bottom and left axes' units, see
  [Axis units](#axis-units)), `without_grid`, `with_colorbar_title`,
  `with_polar` and `with_subplot`.
- `Chart::with_label_clearance(mode)` sets `label_style.clearance` on every
  axis ([#272](https://github.com/shim9610/figgy/issues/272)).
  `LabelClearanceMode::Auto` (the default) drops a tick label where its box
  comes within a small visual gap of the label of the axis across at a
  corner or a slash of the axis' break mark, closer than the gap both
  across and along the screen. The gap is 2 px in total between two labels
  in the default 18 px tick label font; each box's half is read as that
  share of its own font, so it is `(a + b) / 18` px between an `a` px and
  a `b` px label and scales with the display or export. Boxes 1 px apart at
  18 px count as overlapping; labels the gap apart or more stay, and an
  axis keeps at least two. At a corner one axis yields (a y axis to the x axis, an x axis
  only to a categorical y axis, a 3D chart's z axis to the floor's labels)
  and its setting alone decides. `LabelClearanceMode::Keep` drops none. Set
  one axis' `label_style.clearance` for that axis alone.
- `Chart::placed(x, y, width, height)` puts the chart area at an offset and
  `with_area(..)` resizes a chart built from a document; `set_area(..)` moves
  an existing chart's area in place, as a window resize does;
  `with_overlay(y_axis, &series_ids)` adds an overlay layer with a Y axis of
  its own, and `with_overlay_xy(x_axis, y_axis, &series_ids)` one with its own
  X axis too (`OverlayLayer::link_x` off);
  `with_legend_swatch(label, color)` adds a filled-square entry for a meaning
  that is not a series.

```rust
use renderer::{Annotation, AnnotationAxis, Chart, color::Color, config::AxisOptions};

let red = Color::from_rgb8(200, 60, 50);
let chart = Chart::sized(960, 600)
    .with_overlay(AxisOptions::overlay_y("Pressure (kPa)", red), &["pressure"])
    .with_annotation(Annotation::reference_line(AnnotationAxis::Y, 0.0, Color::BLACK, 1.0))
    .with_annotation(Annotation::span(AnnotationAxis::X, 2.0, 3.5, red.with_alpha(0.15)))
    .without_grid();
```

### Axis units

An axis can print its values in another unit while the data stays as the
host registered it ([#273](https://github.com/shim9610/figgy/issues/273)):
`AxisOptions::unit: Option<AxisUnit>` makes its tick labels read
`scale * value + offset`. Raw 16-bit ADC counts print as volts, kelvin as
degrees Celsius, seconds as milliseconds.

- The ticks are planned in the shown units, so the labels are round numbers
  after the conversion (`0, 1, 2 V`, not converted counts), and each tick
  sits at its data position `(shown - offset) / scale`. `major_spacing` is
  read in shown units.
- `min`, `max`, the data, `breaks`, `cross_at`, annotations and picks stay
  in data units.
- The label format applies to the shown value. A logarithmic axis takes
  only `offset = 0` and `scale > 0` and walks decades of the shown value.
  A probability axis, an axis with `Timestamp` labels and a categorical
  axis refuse a unit.
- `AxisOptions::unit(scale, offset)` (`helpers`) sets the unit and chooses
  the spacing for the shown range; for a main axis, set the field and
  then the range, as `set_y_range` and the `auto_fit_*` family choose the
  spacing of the shown range.
- `Chart::with_x_unit(scale, offset)` and `Chart::with_y_unit(scale,
  offset)` (`helpers`) do that for `bottom_x` and `left_y`: they set the
  unit and choose the spacing for the shown range, before or after the
  range. Like `with_label_format` they write those two axes alone, so
  `top_x`, `right_y` and an overlay's axis can print a second unit. A unit
  the axis refuses is stored as given, and `Config::validate_chart` names
  it; nothing panics.

```rust
let mut chart = Chart::sized(960, 600);
chart.set_x_range(250.0, 350.0);
chart.set_y_range(0.0, 32768.0);
let chart = chart
    .with_x_unit(1.0, -273.15)                         // kelvin printed as °C
    .with_y_unit(5.0 / 32768.0, 0.0);                  // counts printed as V
```

```rust
use renderer::{Chart, color::Color, config::{AxisOptions, AxisUnit}};

let mut chart = Chart::sized(960, 600)
    .with_y_title("Voltage (V)")
    .with_overlay(
        AxisOptions::overlay_y("Temperature (°C)", Color::from_rgb8(176, 64, 32))
            .unit(1.0, -273.15),                       // kelvin printed as °C
        &["temperature"],
    );
chart.config_mut().left_y.unit = Some(AxisUnit::new(5.0 / 32768.0, 0.0)); // counts as V
chart.set_y_range(0.0, 32768.0);                       // ticks at 0, 1, 2, 3, 4, 5 V
```

### Math in labels

The convenience functions that take text as a `&str` read it the way
matplotlib reads a label: `Chart::with_title`, `with_x_title`,
`with_y_title`, `with_legend_entry`, `with_colorbar_title`,
`with_legend_swatch`, `SeriesConfig::label`, `Annotation::text`,
`AxisOptions::overlay_y`, `AxisOptions::overlay_x`, `RadialChart::with_title`, and the browser text
setters ([WASM.md](WASM.md#math-in-labels)).

- `$…$` and `\(…\)` spans are TeX in text style, `$$…$$` spans in display
  style. Text outside the spans is plain.
- `\$` is a dollar sign: `r"Price (\$)"`.
- Text whose TeX does not parse is shown as written, with each `\$` as
  `$`; the wrapper never fails.
- Unicode superscript and subscript characters (`⁰`–`⁹`, `⁺`, `⁻`, `⁽`,
  `⁾`, `ⁿ`, `ᵗ`, `₀`–`₉`, `₊`, `₋`, `₍`, `₎`) become their base character
  with the `superscript` or `subscript` flag. A segment that holds one of
  these characters itself, as a document or a host that builds segments
  may write, keeps it and draws the same way: the renderer maps it with
  `text::unicode_script_char` when it measures, draws and exports, whatever
  fonts are installed (#353).

The same reading is public as `text::rich_segments_from_label`
(`RichText::from_label` for a whole `RichText`). The document types stay
explicit: `RichText::plain` is plain
text, and `RichText::from_tex` returns a `TexError` naming the bytes that do
not parse.

```rust
use renderer::{Chart, SeriesConfig, color::Color, text::RichText};

let fit = SeriesConfig::line("fit", "t", "fit").label(r"$\hat y \pm 1.96\sigma$");
let chart = Chart::sized(960, 600)
    .with_x_title("Time (s)")
    .with_y_title(r"$\sin(2\pi f t)$")
    .with_legend_from(&[fit]);

// Low level: the document's own text, explicit and checked.
let title = RichText::from_tex(r"$E = mc^2$", Color::BLACK, 18.0, "")?;
```

### Cartesian series, maps and layers

Every column-backed series is declared in `SeriesConfig::render_type`
([series schema](CONFIG.md#data_config--declarative-series-schema-the-active-api)).
Beyond lines, scatter, error bars, histograms, heatmaps and contours:

- **Area fills and step lines**: a line's `fill` paints to a baseline or to
  another series sharing its x column, and `interpolation` draws `StepPre`,
  `StepPost` or `StepMid` pieces that dashes and picking follow.
  [Reference](CONFIG.md#area-fill-and-step-lines) and `area_step`.
- **Point colour and size maps**: a scatter series colours its points by a
  value column through the chart's colourbar, or sizes them over an explicit
  domain (a bubble chart).
  [Reference](CONFIG.md#point-colour-and-size-maps) and `value_maps`.
- **Vector fields**: `DataRenderType::Vector` draws one arrow per sample from
  (u, v) columns at scattered anchors or from two matrices on a grid, in
  pixel or data scale, optionally coloured through the colourbar.
  [Reference](CONFIG.md#vector-fields) and `vector_field`.
- **Triangle meshes**: `DataRenderType::TriMesh` draws a colour fill and
  contour lines over triangles the host gives, and a surface in the box of a
  3D chart. Upload the vertex coordinates and values as columns and the
  triangles with `Renderer::upsert_triangles(id, &TriangleSource { indices })`
  (three vertex rows per triangle, from a `Vec<u32>`); the renderer never
  triangulates. [Guide](TRIMESH.md) and the `TriMesh` / `TriSurface`
  playground scenes.
- **Molecules**: `DataRenderType::Molecule` draws atoms as spheres and the
  bonds the host gives as cylinders in the box of a 3D chart, as
  ball-and-stick, spacefill or licorice, coloured by element, chain,
  residue, value or one colour. Upload the atom coordinates, the atomic
  numbers and two bond index columns (`MoleculeBonds::new(from, to)`, a
  `Vec<u32>` each); the renderer never infers a bond. [Guide](MOLECULE.md)
  and the `molecule_dna` example.
- **Cartoons**: `DataRenderType::Cartoon` draws the backbone trace of
  proteins and nucleic acids in the box of a 3D chart: a coil tube, helix
  ribbons or cylinders, strand arrows and a nucleic tube, built in the
  vertex shader from the trace on every draw. Upload one trace atom per
  residue (`x_column`, `y_column`, `z_column`), the host's
  secondary-structure codes (`SecondaryStructure::code`) and optionally a
  chain column; draw bases and ligands beside it with a molecule series.
  [Guide](MOLECULE.md#cartoon) and the `cartoon_complex` example.
- **Overlay axes, subplots and annotations**: each overlay layer draws its series
  over the same plot, against its own right-hand Y axis or the parent's
  (`link_y`), and the parent's X axis or one of its own on the top side
  (`link_x`), so series recorded on another grid or clock share the plot with
  an X axis of their own; subplots arrange whole charts in a grid with
  linked or twin axes; the annotation layer adds reference lines, spans,
  text and arrows. Polar charts (radar charts included) and radial charts have no value axes: they draw
  ratio-anchored text and arrows only and skip reference lines, spans and
  data-anchored items with `RenderWarning::AnnotationSkipped`. A document has
  one annotation layer, drawn in the parent chart's area; subplots have none of
  their own. [Overlays](INTERACTION.md#overlay-layers),
  [Subplots](INTERACTION.md#subplots), [Annotations](INTERACTION.md#annotation-layer);
  `overlay_axes` and `subplots`.

```bash
cargo run --locked -p figgy-renderer --example area_step -- target/area-step
cargo run --locked -p figgy-renderer --example value_maps -- target/value-maps
cargo run --locked -p figgy-renderer --example vector_field -- target/vector-field
cargo run --locked -p figgy-renderer --example overlay_axes -- target/overlay-axes
cargo run --locked -p figgy-renderer --example subplots -- target/subplots
```

### Monotonic-x lines

For fast, large, evenly spaced data (`x = start + i × interval`), such as a
data acquisition stream, `SeriesConfig::monotonic_line(id, group, channel)`
draws one channel of a group as a line through its **M4 envelope**: per
pixel column it keeps the first, lowest, highest and last samples, so the
cost of a frame depends on the plot width and the channel count, not on the
number of samples. The samples stay with the host: every call lends them through a
`MonotonicSource` (`MonotonicSlices` for one slice per channel,
`MonotonicInterleaved` for one sample-major buffer with a stride; `f64`,
`f32`, `i32`, `i16`, `u16` or `u8`), and the source is not retained after
the call.

```rust,ignore
use renderer::{MonotonicGroupRef, MonotonicRange};
use renderer::layout::Side;
use renderer::{MonotonicAppend, MonotonicSlices, SeriesConfig};

let series = vec![
    SeriesConfig::monotonic_line("ch0", "daq", 0).label("channel 0"),
    SeriesConfig::monotonic_line("ch1", "daq", 1).label("channel 1"),
];
// A chart with monotonic series is a monotonic chart, reached only through
// its handle: no general chart call takes it. It holds other series too, but
// no Feynman series (`RuleKind::MonotonicFeynman`).
let id = renderer.register_monotonic_chart(chart.config().clone(), series)?;
// The source carries the samples, start and interval. The full call reduces
// them in full; `Autoscale` fits the x range to the samples and each y axis
// to what every monotonic series on it keeps, `X { min, max }` sets the x range.
let channels = [ch0.as_slice(), ch1.as_slice()];
let source = MonotonicSlices::new(0.0, 1e-3, &channels);
let mut daq = renderer.monotonic_chart(id)?;
daq.set_monotonic("daq", &source, MonotonicRange::Autoscale)?;
// Then only the new samples (an append continues the full call's grid);
// `sliding` keeps the window's length and moves the x range by their span.
let fresh = [new0.as_slice(), new1.as_slice()];
daq.append_monotonic("daq", &MonotonicSlices::new(0.0, 1e-3, &fresh), MonotonicAppend::sliding())?;
// A zoom is a full call at the new range.
daq.set_monotonic("daq", &source, MonotonicRange::X { min: 0.0, max: 2.0 })?;
// A resize (the chart area, or the plot a plot-area resize proposes) and a
// layout fit take the groups' sources too.
let groups = [MonotonicGroupRef::new("daq", &source)];
daq.resize(new_chart_area, None, Some((width, height)), &groups)?;
daq.fit_layout(&groups)?;
// Everything else edits the document through its editor, with no source.
daq.edit_config(|config| {
    config.chart_title().visible = true;
    config.axis(Side::Left).title().visible = true;
})?;
```

Only these four calls move the x-to-pixel mapping (the x range, the plot's
width in device pixels, the x direction), and each takes the source. The
general chart calls take a `ChartId`, which a monotonic chart never hands
out, so they cannot reach it; `register_chart` and the series calls refuse a
monotonic line series (`RuleKind::MonotonicGeneralChart`), and a monotonic
chart refuses a Feynman series (`RuleKind::MonotonicFeynman`). The document
editor (`MonotonicConfig`) edits the legend, titles, axis titles, ticks,
tick labels and their format, colours, annotations, the selection and
decoration drags, and has no setter for the x range, x scale or plot area;
an edit that would move them is refused (`RuleKind::MonotonicMappingEdit`).
A line width is a plain style edit (`set_series`). Strokes up to about 120
device pixels wide draw their edges exactly; a wider one may miss ink at the
plot edges. Frames and picks never need the source.
`renderer.monotonic_chart_ref(id)?.needs_source()` lists the series whose group was never
supplied. `prepare_monotonic` draws `MonotonicChartDrawItem`s, and an export
takes `ExportSource::Monotonic { chart: id, monotonic: &groups }` (`&[]` at
the screen's scale).
Picks report the logical sample index of a kept point. Log, probability and
broken x axes are refused. See [MONOTONIC.md](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md).

### Box plots

A `DataRenderType::BoxPlot` series draws precomputed quartiles, medians,
whiskers, means and outliers over a categorical axis, read from a record of box
statistics and a ragged outlier column, with matte/satin surfaces, individual
styles, grouped layouts and either direction. Notches use explicit median
confidence intervals. `Config::from_boxplot` opens a legacy `BoxPlotChart`
document. See the [box plot guide](BOXPLOT.md) or run
`cargo run -p figgy-renderer --example boxplot_gallery`. Picking, selection,
titles, axes, labels and legends are the Cartesian chart's
([interaction guide](INTERACTION.md)).

### Radar charts

A radar chart is a polar chart with a categorical angle axis: one spoke per
category, one shared numeric radius axis, and `DataRenderType::Radar` series
drawn as closed outlines with fills and vertex markers on a polygon
(`PolarOptions.grid_shape`) or circular grid. The host supplies one value per
category and series as columns; per-spoke normalization is not computed.
`Config::from_radar` opens a legacy `RadarChart` document. See the
[radar guide](RADAR.md) or run
`cargo run -p figgy-renderer --example radar_gallery -- target/radar-gallery`.
Picking, selection, titles, axes, labels and legends are the polar chart's
([interaction guide](INTERACTION.md)).

### Polar plots

A polar plot is a Cartesian chart with `config.set_polar(Some(PolarOptions::new()))`:
the same line, scatter and area series, column pool, picking and export, drawn
in (angle, radius). `bottom_x` is the angle axis and `left_y` the radius axis.
`set_y_range` sets the radius range; `set_x_range` only chooses which angle
ticks, spokes and labels are drawn, because one turn always spans 360° (or 2π)
from `zero_angle_degrees`. The grid becomes rings and spokes, the angle axis the
outer ring and the radius axis a labelled ray that drags around the centre.
Angles are degrees or radians, the circle can be a sector with a hole, and
segments are chords or arcs. Series without a polar form (histograms, heatmaps,
contours, error bars, vectors), overlay layers, step lines under
`PolarInterpolation::Arc` and streamed sources are rejected with an explicit
error. See the [polar guide](POLAR.md) or run
`cargo run -p figgy-renderer --example polar_plot -- target/polar-plot`.

### Categorical bars

The Cartesian `Renderer` draws grouped, stacked and 100% stacked bars in
either direction as `DataRenderType::CategoryBars` series over a categorical
axis, laid out by `Config.bar_groups`. Their positions and values are columns
uploaded through `ColumnSource`; streamed sources are rejected. Per-bar
colours, materials, rounding and outlines are per-bar overrides on the
series, and a bar is picked and selected like a histogram bin. The
renderer's fits span a stacked group to its tallest actual stack, measured on
the GPU; a browser's synchronous fits use a wider bound from the column
statistics ([details](API.md#entry-points-and-input-contracts)).
`Config::from_categorical` opens a legacy `CategoricalChart` document as such
a chart. See the [bar guide](CATEGORICAL.md) or run
`cargo run -p figgy-renderer --example categorical_gallery -- target/categorical-gallery`.

### Fill patterns

`CategoryBarStyle::pattern`, `BoxPlotStyle::pattern` and
`RadialStyle::pattern` draw a `FillPattern` over a bar's, range bar's,
box's or slice's fill, under its outline and over any material
([#790](https://github.com/shim9610/figgy/issues/790)):
`FillPattern::new(FillPatternKind::DiagonalCross).with_spacing(6.0)`. The
kinds are `Diagonal`, `AntiDiagonal`, `Horizontal`, `Vertical`, `Cross`,
`DiagonalCross` and `Dots`; `spacing` (2 to 64) and `line_width` (0.25 up
to the spacing, a dot's diameter) are in logical pixels, so a 2x or 3x
export shows the 1x pattern. `with_color(Some(c))` draws the lines in `c`;
without a colour they darken the fill, or lighten a fill darker than
luminance 0.2. A per-bar override's style carries its own pattern. The
pattern is appearance only: it moves no pick, extent or label. A legend
swatch built by `series_symbol_segments` draws the series' pattern, scaled
to three periods across the swatch (`RichSegment::swatch_pattern`); a
legend written before the series had a pattern is reported by
`Config::legend_warnings` until `update_legend_symbols_preserving_text`
refreshes it. With `VectorData::Marks` a
patterned fill is written as an SVG `<pattern>` or a PDF tiling pattern,
one per distinct pattern and colour. `Material::Hatch` stays as it was.

`ViolinStyle::pattern` draws the same patterns over a violin half's fill,
and a box override's violin style sets or clears one category's;
`DataLineStyleConfig::fill_pattern` draws one over a line's area fill, to
a baseline or between two series, under the line
([#901](https://github.com/shim9610/figgy/issues/901)). A translucent fill
keeps its alpha under the pattern. The legend's box swatch shows a
violin's pattern and a line's entry draws the pattern over its fill band.
A streamed series refuses `fill_pattern` (`RuleKind::StreamedFillPattern`).
`BoxPlotStyle::median_line_style` takes a `LineStylePreset` (`Dash`,
`DashDot`, ...) for the median line; the dashes scale with the export, start
at the median's low end and are written as a dashed stroke in SVG and PDF.
The default, `Solid`, draws as before.

The swatch of an outlined bar, range bar or box draws its outline inside
the square too (`RichSegment::swatch_outline`,
[#825](https://github.com/shim9610/figgy/issues/825)), its width the
series' outline width in em of the nominal legend size. A legend, or any
rich text, sets the space between its lines with
`RichText::line_height_em` (0.8 to 4 font sizes); a line whose ink reaches
further still never overlaps its neighbour, and `None` keeps the spacing
every text had before. A radial chart takes a legend too
(`RadialChart::legend`): `radial_legend_content(&chart)` writes one entry
per drawn slice of the main ring in its colour, pattern and outline. The
legend sits in its corner of the canvas below the title, is selected and
dragged like the title, and its offset is kept in `decorations`
(`DecorationId::Legend`), so the legend's own offsets stay 0.

### Radial charts

A radial chart of a `Renderer` (`register_radial_chart`, then
`radial_chart(id)`) draws pie, donut, and pie-of-pie charts from the slices held in a
`RadialChart`, with procedural matte, ceramic, satin/brushed-metal, toon, and other
surfaces. Rounded sector corners, outlines, hover/selection, per-slice colors and
styles, and label content are fields of that model, which the renderer stores
(`register_radial_chart(chart)`, `set_chart`, `edit_chart`). It is drawn by the same
`Renderer` as the Cartesian charts, on the host's wgpu device, and does not use
the column pool or column streams.
Try the [native editor](https://github.com/shim9610/figgy/blob/master/examples/egui/examples/radial_editor.rs) with
`cargo run --locked --manifest-path examples/egui/Cargo.toml --example radial_editor`.
The [radial chart guide](RADIAL.md) covers the API with an example,
[option defaults and ranges](RADIAL.md#style-option-defaults-and-ranges),
[per-slice editing](RADIAL.md#editing-the-model-and-selection), and
[host update order](RADIAL.md#host-update-order), including frame ownership and export.

### Biology and genomics charts

Genomic coordinate axes, trees and dendrograms, tracks docked beside a plot,
tile matrices, ribbons and Sankey or chord diagrams, polygon, fish and edge
series, multichannel fluorescence images and linked, lasso and box selection
are parts of the same `Renderer` (0.20). Their per-point data enters through
`ColumnSource`, with a column kind of its own where the data is not a plain
column (`upsert_tree`, `upsert_flow`, `upsert_fish`, `upsert_ragged`,
`upsert_row_set`). The host computes every value; the renderer places and
colours it. On top of these parts, `renderer::bio` builds the common
biology charts in one call from registered column ids:

```rust,ignore
let (chart, series) = renderer::bio::Volcano::new("fold", "logp")
    .with_class("class")
    .build(&renderer, 1000, 800)?;
let id = renderer.register_chart(chart.config().clone(), series)?;
```

The [biology guide](BIO.md) covers each part, its Cargo feature and its
example, and the builders; the pictures are in the
[science gallery](https://github.com/shim9610/figgy/blob/master/crates/renderer/gallery/science.md).

### Headless renderer and saving by format

With the `helpers` feature, a renderer without a window takes one call, and
one call exports and writes a file in the format its name gives. The steps
stay explicit: create, upload, set the document, save.

```rust
use renderer::{Chart, ExportOptions, ExportSource, HeadlessOptions, Renderer, SeriesConfig};

let mut renderer = Renderer::headless_blocking(HeadlessOptions::new())?; // instance, adapter, device, pipelines
renderer.add_column("x", &xs)?;                          // a Vec<f64> or a slice, no wrapper
renderer.add_column("y", &ys)?;
let series = [SeriesConfig::line("sine", "x", "y").label("sin x")];
let mut chart = Chart::sized(960, 600).with_title("A sine wave").with_legend_from(&series);
chart.fit_layout();                                       // margins fitted to the labels
let source = ExportSource::Chart { chart: &chart, series: &series };
renderer.save_blocking(source, ExportOptions::document(2.0), "sine.png")?;  // or .svg / .pdf
```

- `Renderer::headless_blocking(options)` (native) and
  `Renderer::headless(options).await` (also in the browser) honour
  `WGPU_BACKEND`; `HeadlessOptions` sets the initial column pool (16 MiB by
  default) and the power preference.
- `ExportFormat` is `Png`, `Svg` or `Pdf`; `ExportFormat::from_path` reads it
  from the extension in any letter case. `export_bytes` (async) and
  `export_bytes_blocking` return the bytes; `save_blocking` picks the format
  from the extension and `save_as_blocking` takes it explicitly. Each routes
  to the export below, so the file is exactly what that export returns.
- A save fails with `FiggyError`: the export's own error,
  `UnknownExportFormat` for an extension that names no format, or
  `WriteFailed` for the file write. `RasterImage::save_png` returns
  `SaveError`, with the same three cases.
- A radial chart's handle (`renderer.radial_chart(id)?`) has the same
  `export_bytes`, `export_bytes_blocking`, `save_blocking` and
  `save_as_blocking`, with the size; they export the document the renderer
  stores, and its saves fail with `FiggyError` too.
- `Chart::sized(width, height)` starts from the documented default look with
  that chart area; `with_legend_from(&series)` adds one legend entry per
  labelled series with the series' own symbol; `fit_layout()` fits the axis
  bands and margins to their labels (`layout::auto_layout`).
- A chart made by `Chart::sized` keeps its layout fitted
  (`layout_state: Fitted`, #357): it is created with its bands fitted, and
  every chart method that edits it (titles, ranges, legend, themes) fits
  them again as part of the edit. Draws and exports never fit and never
  write: they draw the config as stored. An edit through `config_mut()` is
  not fitted; call `fit_layout()` after it. A drag or a placed data area
  sets `Fixed`, which no later edit refits.
- A headless renderer draws radial charts too (`register_radial_chart`),
  `RadialChart::with_title(text)` gives the chart a title in its own font and
  label colour, and `RasterImage::save_png(path)` writes an `export_rgba`
  image as a PNG file, for a host that inspects the pixels before saving.
- The chart's own placement, overlays, annotations and subplots:
  [Chart parts](#chart-parts).

### Themes

A theme (`renderer::theme`, `helpers` feature) writes a whole look into the
document once. It is a value, not a name the document stores: after it is
applied, the document holds plain values and stays the single source of
truth.

The way to theme a chart is a **theme family**: one name that themes any
chart, and a dashboard whose subplots mix kinds, in one call.

```rust
use renderer::{Chart, Color, SeriesConfig};

let mut series = [SeriesConfig::line("sine", "x", "y").label("sin x")];
let mut chart = Chart::sized(960, 600).with_title("A sine wave").with_legend_from(&series);
chart.apply_theme("midnight", &mut series)?;  // refits a fitted layout too

// Any other look: a custom theme, here the member with one colour changed.
let mut theme = chart.theme("midnight", &series)?;
theme.series.palette[0] = Color::from_rgb8(255, 120, 0);
chart.apply_custom_theme(&theme, &mut series)?;
```

- **Families.** Six families (`ThemeFamily`), each with a member theme for
  all 19 chart kinds and for the radial chart. Every member draws in
  `DrawStyle::Precise`.

  | Family | Look |
  |---|---|
  | `gallery` (`Gallery`) | White paper, navy ink, a slate frame and a pale grid: the gallery's look |
  | `cool-slate` (`CoolSlate`) | A light dashboard: slate ink on a cool off-white |
  | `midnight` (`Midnight`) | A dark screen: pale ink on midnight navy |
  | `warm-paper` (`WarmPaper`) | Warm cream paper and brown ink, for reports and print |
  | `dashboard` (`Dashboard`) | A light operations dashboard: white panels on a near-white grey page, thin saturated lines, a faint grid, a small title, green rises and red falls, texts in Figgy Dashboard Sans |
  | `dashboard-dark` (`DashboardDark`) | The dark operations dashboard: panels one step lighter than a near-black page, light ink, otherwise as `dashboard` |

  Both dashboard families derive every colour from their page: the panel,
  the ink, the secondary text, the grid and a palette of saturated hues
  (blue, green, orange, purple, red, teal, pink, yellow) whose lightness
  is moved until each reaches 3:1 against the panel.
  `Theme::dashboard_on(background, kind)` and
  `RadialTheme::dashboard_on(background)` derive the same look from any
  page colour; the derivation is curated for neutral backgrounds, and on a
  strongly saturated one it stays legible but is not curated.

  The `dashboard` families name its typeface (`ChromeTheme::typeface`,
  `Typeface::dashboard_sans()`): SemiBold titles, Medium headings and
  Regular for the other texts and the tick labels. The face is bundled by
  the optional `font-dashboard` Cargo feature, off by default; without it
  those texts draw in the default face ([fonts](API.md#fonts)). The other
  families name no typeface.

  `ThemeFamily::NAMES` (and `chart.theme_names()`) list the names,
  `ThemeFamily::named(name)` returns a family or `None`,
  `ThemeFamily::parse(name)` a family or `ThemeError::UnknownName`, and
  `ThemeFamily::theme(kind)` and `ThemeFamily::radial()` hand out a member.
- **By name.** `Chart::apply_theme(name, &mut series)` themes the whole
  document and `Chart::apply_theme_to(name, &mut series, scope)` the charts
  `scope` names (a `ThemeScope`: the base chart, subplots, or both). Each chart they theme, the base chart and
  every subplot, takes the family's member for its own kind
  (`ChartKind::of`); a chart that draws no series yet takes the line member.
  On a bare `Config`, `Theme::apply_named(name, &mut config, &mut series,
  scope)` does the same and leaves the layout to the host.
- **Custom themes.** Every other look is a `Theme` value made for one kind,
  usually a member with fields changed: `chart.theme(name, &series)` hands
  out the member the base chart takes, `chart.subplot_theme(i, name,
  &series)` the one subplot `i` takes (`Theme::for_chart` for any chart),
  and `chart.chart_kind(&series)` says which kind the base chart is.
  `Chart::apply_custom_theme(&theme, &mut series)` applies a custom theme to
  the charts of its kind (`Theme::apply_to_its_kind`): the base chart and
  every subplot of `theme.kind`, and every chart that draws no series yet.
  Charts of another kind are left as they are. `Chart::apply_custom_theme_to(
  &theme, &mut series, scope)` applies it to the charts `scope` names, every
  one of which must be of its kind. Every field of a theme is public:
  `theme.chrome.title_size = 30.0`, another `theme.series.palette`, a
  different `theme.chrome.draw_style`. `Theme::default()` is the documented
  default look of a line chart; set `kind` for another kind.
- **Kinds.** `ChartKind::of(&config, &series, layer)` reads the kind of the
  base chart or of a subplot from its coordinates, its axes and the series
  drawn on it and on its overlays; a chart that draws no series yet has none
  (`None`). The coordinates decide first: a 3D view is `Surface3d`, then
  `Ternary`, `Parallel`, and on polar coordinates `Radar` when a radar
  series is drawn and `Polar` otherwise. A rectangular chart that mixes
  series families takes the most specific one, in this order: `Feynman`,
  `EnergyLevels`, `Probability` (a probability axis), `VectorField`,
  `TriMesh`, `Field`, `RangeBars`, `Distribution`, `CategoryBars`,
  `Histogram`, `Stem`, `ErrorBars`, then `Scatter` when no x-y series draws a
  line and `Line` otherwise. So a candlestick with a moving average is range
  bars, and wind arrows over a speed field are a vector field.
  `ChartKind::name()` is the kind's name in error messages and in the
  browser API.
- **Refusals.** The apply calls return `Result<(), ThemeError>`. Every chart
  in scope is checked before any is written, so a refusal changes nothing,
  neither the chart nor its series:
  - `ThemeError::UnknownName { name, names }`: the name is not a family's;
    `names` is `ThemeFamily::NAMES`.
  - `ThemeError::WrongKind { theme, chart, layer }`: a custom theme made for
    `theme` and a chart in scope (`layer`) of kind `chart`. Leave that
    chart out of the scope (`ThemeScope::Subplots` leaves the base chart
    out; `Base`, or indices without that subplot, leave a subplot out), use
    `apply_custom_theme`, which skips charts of another kind, or use a
    family. The message names the scope.
  - `ThemeError::UnsupportedDrawStyle { series_id }`: a custom theme's draw
    style cannot draw a series in scope (`renderer::draw_style_supports`),
    which the renderer would drop: Constellation draws a line only with its
    markers. A theme in `DrawStyle::Precise`, every family member among
    them, draws everything.
  - `ThemeError::SubplotIndex(SubplotIndexError { index, count, .. })`: a
    `ThemeScope::Subplots`, a `ThemeScope::BaseAnd` or `subplot_theme` names a subplot past the chart's
    `count`.

  Every message says what to do next. `theme.apply(&mut config, &mut series,
  scope)` on a bare `Config` refuses as `apply_custom_theme_to` does,
  without the draw-style check, which the renderer answers
  (`renderer::check_theme_draw_style`).
- **What a theme writes.** The chrome (`ChromeTheme`): the chart and plot
  fills, the draw style, the axis frame (`AxisPreset`, and `ticks: false` for
  a frame without its ticks), axis, tick-label, title and legend colours,
  fonts and sizes, the grid, the legend box and its padding, the colourbar
  (`ColorBarTheme`: border, thickness, length, gap, ticks and text sizes) and
  the selection highlight. Each series takes its family's part of
  `SeriesTheme`: a colour from `palette` (series `i` takes
  `palette[i % len]`; an empty palette keeps every colour), then `lines`,
  `bars`, `boxes`, `fields`, `vectors`, `radar`, `range_bars`, `ternary`,
  `parallel`, `surfaces`, `energy_levels` or `feynman`. Energy-level and
  Feynman charts take a frame of their own (`Grotrian`, `Hidden`). The
  Grotrian frame draws the energy axis alone and names the term columns
  without a value frame (#357). The legend symbols follow the new series
  look.
- **What it keeps.** Axis ranges, scales, tick spacing, label formats,
  categories, axis breaks, the chart area, every offset, all text content,
  the annotation layer, the overlay and subplot structure, series ids,
  columns and labels, and the selection itself. An `Option` field of a part
  that is `None` (a fill opacity, a range bar's `up` colour, a label look)
  keeps each series' own value.
- **Per-category colours.** With `bars.color_by_category` or
  `boxes.color_by_category`, a chart that draws exactly one category-bar
  series, or exactly one box plot series, takes one palette colour per
  category in reading order (left to right, top to bottom for horizontal
  bars), written as the series' per-category overrides.
- **Contour shading.** `fields.contour_shade: Some(factor)` colours every
  contour level in the colour map's colour at that level, multiplied by
  `factor` (less than 1 is darker). The level's place on the map is the
  colourbar's, so it is written only to a chart with a colourbar: add the
  colourbar before applying the theme. `style_series` alone leaves a
  contour's per-level colours as they are.
- **Overlays and subplots.** Overlays take the theme with their chart; an
  overlay's own axes take the frame of the chart's bottom and left axes,
  since they are data axes too. `ThemeScope` chooses the charts: `All` (the
  base chart and every subplot), `Base` (the base chart alone),
  `Subplots(&[indices])` (those subplots alone, without the base chart) or
  `BaseAnd(&[indices])` (the base chart and those subplots). A subplot in
  scope takes the theme with its own overlays; a series drawn on a chart
  outside the scope keeps its look. `chart.apply_custom_theme_to(&theme,
  &mut series, ThemeScope::Subplots(&[0]))` themes an inset alone, whatever
  the base chart's kind.
- **The parts on their own.** The `Chart` calls refit a fitted layout to
  the new text sizes; a `Fixed` layout (dragged, or a document drawn as
  saved) is kept, as every other edit keeps it. `theme.apply_chrome(&mut config, &series,
  scope)` writes the chrome alone (the legend symbols follow `series`; pass
  `&[]` for a chart without series yet) and `theme.style_series(&mut series,
  index)` styles one series as the `index`-th of its chart.
- **Theme values as JSON.** Behind the `serde` feature a theme and its parts
  serialize (a kind as its name, `"line"`, `"surface-3d"`, …), for a host
  that keeps or edits a theme as JSON. Every field is defaulted: a missing
  field reads the documented default look's, so a theme saved before a
  field was added still parses. Themes are not part of the document format.
- **Subplot text.** `chart.subplot_text_scale(i)` reads how subplot `i`'s
  text follows its cell (`Some(SubplotTextScale::Auto | Fixed)`, `None` past
  the subplots), `chart.set_subplot_text_scale(i, mode)` sets it
  (`SubplotIndexError { index, count, .. }` past the subplots) and
  `chart.subplot_text_factor(i)` is the factor it draws with now. The names
  are the browser's.
- **Palette presets.** `theme.with_palette(cycle)` (and
  `RadialTheme::with_palette`) replaces a theme's palette with a preset;
  see [Palette presets](#palette-presets). The families' palettes hold
  eight or more colours: a member designed with fewer keeps its colours
  first and is filled from public presets (gallery: `Balanced`, `Dark2`;
  cool slate: `Tableau10`, `Dark2`; midnight: `Set2`, `Plotly`; warm paper:
  `Dark2`, `Tableau10`), skipping colours close to one already in, so no
  colour repeats in a chart of up to eight series, range-bar states or
  ternary regions ([#357](https://github.com/shim9610/figgy/issues/357)).
- **Radial charts.** The radial chart is a model of its own and has its own
  theme value, `RadialTheme`. `radial_chart.apply_theme(name)` applies a
  family's radial member (`ThemeFamily::radial()`), refusing any other name
  with `ThemeError::UnknownName`; `theme.apply(&mut radial_chart)` applies a
  `RadialTheme` value, a member with fields changed or
  `RadialTheme::default()`, the documented default look. A radial theme
  writes the background, the label colour and size, the title size, the
  material, the view (tilt and depth), the slice shape (bevel, gap and
  corners), the outline, the palette on the top-level slices and
  `child_tint` on the slices below them (a sunburst's outer rings, the detail
  chart of a split slice). Values, labels, the slice structure, the kind (pie
  or donut, and the hole), the light, the hover response, the font family
  and a slice's own style stay. A sunburst draws flat, so it keeps its top
  view under a tilted theme. An inside label without a colour of its own
  takes white on a dark slice and the theme's label colour on a light one, or
  black when that label colour is itself light.
- **The gallery's looks.** Each gallery image names its theme in the
  [gallery pages](https://github.com/shim9610/figgy/blob/master/crates/renderer/gallery/lines.md): a family, or a custom theme the example
  builds in [examples/support/looks.rs](https://github.com/shim9610/figgy/blob/master/crates/renderer/examples/support/looks.rs).
- Applying the same theme twice changes nothing more.

### Palette presets

`ColorCycle` ([#357](https://github.com/shim9610/figgy/issues/357)) names
the series colour cycles. `ColorCycle::PRESETS` are the categorical
palettes taken from established public sources, each with eight or more
distinct colours; `ColorCycle::ALL` adds figgy's own `Classic`, `Vivid` and
`Monochrome` rotations. `cycle.colors()` is the palette, `cycle.color(i)`
the colour of series `i` (wrapping), `cycle.name()` and
`ColorCycle::from_name(name)` the kebab-case name.

| Preset | Colours | Source | Licence |
|---|---|---|---|
| `Balanced` (default) | 10 | D3 `schemeCategory10` (also matplotlib `tab10`, Vega `category10`), [d3-scale-chromatic](https://github.com/d3/d3-scale-chromatic) | ISC |
| `ColorblindSafe` | 8 | Okabe and Ito, [Color Universal Design](https://jfly.uni-koeln.de/color/) | published as a free recommendation, no licence terms |
| `Tableau10` | 10 | Tableau 10 (2016), D3 `schemeTableau10`, [d3-scale-chromatic](https://github.com/d3/d3-scale-chromatic) | ISC |
| `Set2` | 8 | ColorBrewer Set2, Cynthia Brewer, Mark Harrower and The Pennsylvania State University, [colorbrewer2.org](https://colorbrewer2.org) | Apache-2.0 |
| `Dark2` | 8 | ColorBrewer Dark2, same authors, [colorbrewer2.org](https://colorbrewer2.org) | Apache-2.0 |
| `Plotly` | 10 | plotly.py `qualitative.Plotly`, [plotly.py](https://github.com/plotly/plotly.py) | MIT |
| `HighContrast` | 24 | plotly.py `qualitative.Dark24`, [plotly.py](https://github.com/plotly/plotly.py) | MIT |

ColorBrewer attribution: this product includes color specifications and
designs developed by Cynthia Brewer (http://colorbrewer.org/). The
ColorBrewer colour schemes are licensed under the Apache License, Version
2.0, the licence figgy itself offers in `LICENSE-APACHE`.

```rust
use renderer::{ColorCycle, SeriesConfig, theme::{ChartKind, ThemeFamily}};

// The default flow gives series `i` the default palette's colour `i`.
let mut series = [
    SeriesConfig::line("a", "x", "ya"),
    SeriesConfig::line("b", "x", "yb"),
];
let mut config = renderer::default::config_for_series(&mut series);
// Another palette: the same method with a preset's colours (or any list).
config.apply_palette(&mut series, ColorCycle::Tableau10.colors());
// A colour the host wants for one series is set after the palette.
series[1] = series[1].clone().color(renderer::Color::BLACK);

// A family's look with a preset's colours.
let theme = ThemeFamily::Gallery.theme(ChartKind::Line).with_palette(ColorCycle::Set2);
chart.apply_custom_theme(&theme, &mut series)?;
```

Where the colour is assigned matters for the document. A series' colour is
a plain value in the SSOT and the renderer draws exactly that value; there
is no "unset" colour in the model, and neither loading nor drawing a
document recolours it. So a document saved by an earlier release, with its
black series, reads back and draws the same. A palette is applied only by
an explicit call where the chart is built: the constructors' starting
colour, `Config::apply_palette` (which `default::config_for_series` calls)
on the list the host builds, and in the browser `applyColorCycle`, which
applies a cycle through the same method (a new chart's cycle is now
`Balanced`; it was `Classic`, which starts in black).

`Config::apply_palette` writes colours only: series `i` takes colour
`i % len` in its line, markers, error bars, stems, fill or series colour,
and the legends derived from the series (the base chart's, each overlay's
and each subplot's) redraw their symbols. A field or mesh (its fill comes
from the colour map, its contour lines are dark ink), an RGB image, an
energy-level diagram and a Feynman diagram keep their colours but still
take their index. The layout is not touched. An empty palette changes
nothing.

### PNG export (memory only — saving is the caller's job)

```rust
let bytes = renderer
    .export_png(renderer::ExportSource::chart(&chart, &series_configs), renderer::ExportOptions::panel(scale))
    .await?;
std::fs::write("/tmp/out.png", &bytes)?;          // or clipboard / network / wherever.

// If you only need RGBA:
let img = renderer
    .export_rgba(renderer::ExportSource::chart(&chart, &series_configs), renderer::ExportOptions::panel(scale))
    .await?;
// img.width, img.height, img.rgba (straight alpha, length = w * h * 4)
```

Native hosts can also call `export_png_blocking` and `export_rgba_blocking`
with the same arguments.
The renderer keeps the export's pipelines after an export, so the next
export of the renderer's shader set and sample count compiles nothing.
`prepare_export(source, options)` (or `begin_prepare_export` in steps)
compiles and keeps them without drawing, for example while an export dialog
is open; `release_export_pipelines()` drops them (#795).
In the snippet, `series_configs` holds the `SeriesConfig` values to draw (for the
setup example above, `std::slice::from_ref(&cfg)`) and `scale` is the export
scale, such as `2.0`. The image is the chart area times `scale` on a fully
transparent background. For a background colour, pass
`ExportOptions::panel(scale).with_clear(Color::WHITE)`.
The panel export (`ExportOptions::panel`, `ExportScope::Panel`) draws the base
chart area only. For a chart with `overlays` or `subplots`,
`ExportOptions::document(scale)` draws every layer and subplot into one image
covering all chart areas.
`scale` is at least `renderer::MIN_EXPORT_SCALE` (0.25; NaN and values at or below zero become it) and has no upper bound: the scaled image must fit the device's texture limit (`max_texture_dimension_2d`, commonly 8192 or 16384 px per side), and a larger export fails with `FiggyError::GpuResourceLimit` before anything is allocated.
Convert from standard 96 DPI via `renderer::dpi_to_scale(dpi)`.

When scaling, every pixel-based dimension (font, line, margin, grid, legend)
scales by the same factor, so the layout matches the on-screen chart at a
higher pixel density (or a lower one below 1.0).

### SVG and PDF export

```rust
let svg: String = renderer
    .export_svg(renderer::ExportSource::chart(&chart, &series_configs), renderer::ExportOptions::document(scale))
    .await?;
let pdf: Vec<u8> = renderer
    .export_pdf(renderer::ExportSource::chart(&chart, &series_configs), renderer::ExportOptions::document(scale))
    .await?;
std::fs::write("/tmp/out.svg", svg)?;
std::fs::write("/tmp/out.pdf", pdf)?;
```

The two documents hold the same picture as `export_png`
with the same arguments ([#48](https://github.com/shim9610/figgy/issues/48)).
The decorations are vector content, written from the placement the PNG
draws with: axes, ticks, tick labels, grid, polar rings and spokes, axis and
chart titles, legend, the colourbar's border, axis and labels, and the
annotation layer. Text is written as glyph outlines, so no font is embedded
and the text cannot be selected or searched. The data layer (fills, lines,
markers, bars, fields, contours, vectors, picked highlights and value
labels) is one image at `scale ×` resolution, with the PNG export's own
pixels: one image for a chart and its overlays, one more for each subplot. A
series defined by its configuration alone, such as an energy-level diagram,
is vector content too, placed as in the PNG
([#234](https://github.com/shim9610/figgy/issues/234)).
It sits between the other data under it and the value labels over it, so a
chart or subplot with one is written as an image of the data under it, the
series, then an image of the labels; an image with no other series in it is
left out. The colourbar ramp and the
Milkyway backdrop are images too; the Milkyway glow is not drawn. Selection
boxes are never drawn, as in the PNG export.

`ExportOptions::with_text(VectorText::Text { embed_fonts })` writes the
text of an SVG or PDF export as text instead of glyph outlines
([#793](https://github.com/shim9610/figgy/issues/793)), so a reader
selects, searches and copies it. Each glyph is placed at the pen the layout
computed, so the page looks as the outlines do apart from glyph hinting
(an edge moves by under a pixel at 1x). A PDF embeds each face the text
uses once, as a subset of the glyphs the page draws (TrueType or CFF,
through the `subsetter` crate, behind the default `vector-text` feature),
with a `ToUnicode` map, whatever `embed_fonts` says. An SVG writes each
run as a `<text>` with an `x` and a `y` per character; with `embed_fonts`
each face is that subset made into a web font (with a `cmap` and the
face's `OS/2` added) in an `@font-face` data URI, and without it the runs
only name the face's family, weight and style, so a reader without the
face draws them in another one at the same positions. Glyphs a formula's
math layout assembles (stretched delimiters, radicals) stay outlines, as
does a character an SVG already shows with another glyph of the same face.
A face whose OS/2 `fsType` forbids embedding fails an embedding export
with `FiggyError::FontEmbeddingRestricted` naming its family; a build
without `vector-text` fails with `FiggyError::VectorTextUnsupported`. The
default `VectorText::Outlines` writes the bytes of earlier releases.

`ExportOptions::with_vector_data(VectorData::Marks)` writes the data marks
of an SVG or PDF export as vector content instead of the data image
([#752](https://github.com/shim9610/figgy/issues/752)). The GPU places and
styles each mark with the draw's own shader code, so the file shows what the
PNG draws. These series are written as marks: xy series with markers
(every shape, style tables, overrides, colour and size maps, and their
picked rings), lines (solid or dashed, linear or stepped, with a gap where
a sample is missing), area fills to a baseline or to another series, error
bars (with their style table), stems, histograms (bins with their border,
and the envelope of bins narrower than a pixel), category bars and range
bars (rounded corners, outlines, whiskers, connectors and progress fades),
box plots (bodies with their notch, whiskers, caps, medians, means and
outliers), violins (symmetric or split, with their outline) and their raw
points, and the picked highlight of each. A solid opaque line is one path;
a translucent line or error bar writes each piece as its own path, so the
overlaps blend twice, as they do in the PNG. A fill is one path per chunk
of pieces, so where a fill to another series crosses itself the overlap
blends once instead of twice. A bar is written flat: a bar material other
than `Material::Flat` fails with `FiggyError::VectorDataUnsupported`. A
fill pattern (#790) is written over the flat fill as an SVG `<pattern>` or
a PDF tiling pattern, under the outline. A
picked bar's, box's or violin's emphasis is written by writing what lies
under its inside again, clipped to it, with every colour brightened by the
emphasis, so marks drawn over it (a median, a mean, raw points) stay
visible, and overlapping highlights add up as in the PNG; where the
background shows through, it is white at the emphasis as its opacity, a
little dimmer than the PNG's sum over a light colour. A box plot is
written flat and without value labels: a box material other than
`Material::Flat`, or value labels with text, fails with
`FiggyError::VectorDataUnsupported`. A picked violin's or box's emphasis
costs one more pass over the panel's layers for each earlier highlight it
overlaps, doubling with each. A heat map (`Field`) on a rectangular lattice
with a flat continuous fill is written as rectangles (#792): each cell's
edges and colour come from the field draw's own functions, neighbours of
one colour along a row are one rectangle, an opaque cell reaches half an
output pixel under its right and lower neighbours so viewers show no seam,
and a picked cell's outline is written as four rectangles inside it.
Interpolated shading, a banded fill, a hexagonal lattice and contour lines
fail with `FiggyError::VectorDataUnsupported`. The file grows with the
distinct runs of cells, about 60 bytes each in SVG; there is no cell
limit. The marks are read back in chunks of
`VECTOR_MARKS_CHUNK_BYTES` (4 MiB), so a series of any length is written
whole. A document with any other series kind, a polar, ternary or 3D chart,
or a draw style other than `Precise` fails with
`FiggyError::VectorDataUnsupported`. A radial chart's export writes flat
slices as paths (#792): each slice's two arcs and two edges (a ring for a
whole turn), moved out by its explode, in its colour brightened by its
emphasis, its fill pattern over it and its outline bands over that, the
rim's band one outline width wide and the separators' half of it. The
frame's band narrows towards 1/√2 of its width on diagonals; the file's
is one width all round, which differs by under a pixel at the usual
widths. Slices that are not flat (a material other than `Flat`, a tilt,
depth, a shadow or rounded corners) fail with the same error, its
`series_id` empty; the default,
`VectorData::Image`, writes the same bytes as before, except that a panel
group without series no longer carries an empty data image. The PDF holds the same marks as the SVG: a
marker is written as its outline's path, and each emphasis pass is a
transparency group drawn inside the picked region's clip, so the clip's
antialiased edge applies to the pass once, as an SVG clips a group. On a
web page, `exportSvg(scale, { vectorData: "marks" })` and
`exportPdf(scale, { vectorData: "marks" })` ask for the same
([WASM.md](WASM.md)).

The SVG's `viewBox` is in physical pixels and its `width` / `height`, like
the PDF page, are the logical size in points (1 px = 0.75 pt), so a 2x export
has the same page size with twice the image resolution. `scale` is clamped
as for the PNG export, and a background colour set with
`ExportOptions::with_clear` is a rectangle under everything. Both exports
take the whole document: `ExportOptions::panel` is refused with
`FiggyError::InvalidConfig`. Every export is async, and a native host can
also call its `_blocking` twin (see
[GPU results](#gpu-results-awaited-blocking-or-checked)).
`WindowedRenderer` has the same methods. A series with a streamed
source is rejected with `FiggyError::ColumnNotResident`, as by the PNG
export.

The radial chart exports with `renderer.radial_chart(id)?.export_svg(size,
options)` and `export_pdf` (blocking: `export_svg_blocking` /
`export_pdf_blocking`): the
slices and background are one image, the title, labels, leader lines, split
connectors and annotations are vector content. Every inside label is drawn
above every slice at its place in the PNG, and no selection box is drawn.

---

---

## 1. 사용법

### 툴체인과 빌드

[`rust-toolchain.toml`](https://github.com/shim9610/figgy/blob/master/rust-toolchain.toml)에 개발 환경을 Rust 1.99.0으로 고정하고 wasm32 빌드 대상, rustfmt, clippy를 지정했다. rustup이 설치돼 있으면 저장소 안에서 명령을 실행할 때 자동으로 적용된다. 패키지 manifest에도 지원 하한을 Rust 1.99로 명시했다. 그보다 낮은 버전은 검증하지 않았다.
이 저장소를 빌드할 때는 `--locked`를 사용해 커밋된 `Cargo.lock`을 따른다. figgy를 의존성으로 사용하는 프로젝트는 해당 프로젝트의 잠금 파일로 의존성을 결정한다.

```bash
cargo check --locked --workspace --all-targets --all-features
npx wasm-pack@0.15.0 build crates/web --release --target web --locked
```

### 의존성 추가

Cargo 패키지 이름은 `figgy-renderer`·`figgy-model`이고 Rust 라이브러리 이름은
`renderer`·`model`이다. 코드에서는 `renderer::…`·`model::…`로 가져오며, 의존성에는
아래처럼 `package` 키로 패키지 이름을 지정한다.

렌더러의 `serde` 기능을 켜면 재노출된 모델 타입을 직렬화할 수 있다. 이를 위해 모델을
직접 의존할 필요는 없다. GPU를 직접 공유하려면 호스트도 wgpu 30을 사용해야 한다.
브라우저용 제품인 WASM 래퍼(`figgy`)는 별도 패키지이며 `publish = false`다. 배포 대상은 [아직 정하지 않았다](https://github.com/shim9610/figgy/issues/57).
소유권·프레임 수명·출력 타깃·호환성은 [API 계약](API.md)을 참고한다.

```toml
[dependencies]
renderer = { package = "figgy-renderer", version = "0.19" }
wgpu     = "30"
```

이 설정은 crates.io에서 `figgy-renderer` 0.19를 받는다. 렌더러 없이 모델 타입만 쓰는
크레이트는 `model = { package = "figgy-model", version = "0.13" }`을 의존성으로 지정한다.

로컬 체크아웃을 쓰려면 `version` 대신 `path = "../figgy/crates/renderer"`처럼 애플리케이션의
`Cargo.toml` 기준 경로를 지정한다. 네이티브 프로그램에는 비동기 실행기가 필요 없다. GPU를
기다리는 호출에는 모두 `_blocking` 형태가 있다([GPU 결과](#gpu-결과-비동기-동기-확인)).
[examples/line.rs](examples/line.rs)도 이 형태를 쓴다.

### 호스트 크레이트

기본 라이브러리 기능에는 winit·egui·iced가 필요하지 않다. 사용하는 호스트 크레이트만
추가한다. 저장소의 egui 예제는 이 의존성을 쓰는 별도 [예제 크레이트](https://github.com/shim9610/figgy/blob/master/examples/egui)에 있다.

```toml
# winit standalone
winit = "0.30"

# egui 임베드: egui_figure 위젯(crates/egui) 또는 아래의 직접 통합 패턴
egui_figure = "0.1"
eframe     = { version = "0.38", default-features = false, features = ["wgpu", "default_fonts", "x11", "wayland"] }
egui       = "0.38"
egui-wgpu  = "0.38"
```

위 egui 설정의 `x11`·`wayland` 기능은 Linux에서 창을 만들 때 쓴다. 호스트 환경에 맞는
Linux 창 백엔드만 고른다.

iced 0.14는 wgpu 27을 사용하므로, wgpu 30과 호환되는 iced 버전이 나올 때까지 장치·큐·렌더 패스를 직접 공유하는 통합은 사용할 수 없다([iced 통합 상태](#iced-통합-상태)).

### 차트 편집과 갱신

차트를 편집할 때는 `Config`에서 필요한 필드만 고친다. `Config`는 뷰와 내보내기 결과를
만드는 단일 원본(SSOT)이다. 예를 들어 축 `min` / `max`를 `Chart::with_axis_range_change`로
바꾸면 눈금 설정이 그대로 남는다. `set_x_range`, `auto_fit_*`, `with_title` 같은 편의 함수는
관련 눈금·라벨·제목 배치도 함께 조정한다. 편집 방법을 고르기 전에
[작업 표와 범위 편집 예제](API.md#direct-ssot-edits-and-convenience-helpers)를 확인한다.

모델 편집 → prepare → 피킹 → 다시 그리기 → 내보내기의 전체 순서와 논리·물리 포인터 좌표의
차이는 [네이티브 API 작업 흐름](API.md#native-edit-pick-and-export-workflow)에 있다.

직교 차트 호스트는 파생 상태인 `ChartView`를 보관하고, `prepare`를 쓸 때는 시리즈별
`ChartStyle`도 보관한다. 축·격자·라벨·범례·패널 크기를 `Chart`로 바꿨다면 그대로 prepare하면
된다. `prepare`는 뷰를 그린 뒤로 차트가 바뀌었으면 글자·축 래스터를 다시 그리고,
`chart.select(..)`로 지정한 요소를 선택 상태로 그린다. `refresh_axis(view, chart, rect,
AxisRefresh::new())`(강조할 요소는 `.with_selected(Some(id))`)는 래스터를 직접 다시 그리려는
호스트가 쓴다. 시리즈의 모양·매핑 스타일·식별자를 바꿨다면
`create_style_for_series(&series, StyleOptions::new())`로 `ChartStyle`을 다시 만든다. 특정 표시
배율로 만든 스타일은 `.with_display_scale(scale)`로 같은 배율을 준다. `register_chart`로 등록한
차트는 핸들(`renderer.chart_mut(id)?.set_config(..)` / `.set_series(..)`)로 고친다.
렌더러가 맞추는 값은 렌더러가 차트와 시리즈를 처음 함께 받을 때 한 번만 맞춘다(#357). 새 차트
설정(`LayoutState::Fitted`: `Chart::sized`, `default::config_for_series`, 계열 프리셋)을 받은
`register_chart`는 축 범위(`fit_ranges` 경로), 레이아웃, 자동 배율 벡터 시리즈의 배율, 에너지 준위 시리즈의 칸 폭 비율(`slot_fraction`, 준위 레이블이 제 칸에 들어가도록 좁힘)을 맞춰 차트의
설정과 시리즈에 저장한다. 그리기와 내보내기는 저장된 값을 읽고, 저절로 다시 맞추지 않는다. 불러온
문서처럼 `Fixed`인 설정은 받은 그대로 등록한다. `register_chart_as_given(config, series)`는 어떤 설정이든
맞추지 않고 등록하고, `Chart::as_given(config)`는 `Chart::new`의 레이아웃 맞춤 없이 차트 객체를 만든다.
스트리밍 소스는 맞출 수 없으므로(규칙 8) 그 위의 새 차트는 `register_chart`가 `ColumnNotResident`로
거부한다. 이때는 그대로 등록한다.

`prepare`는 스타일을 다시 만들지 않는다. `Renderer::register_chart`로 등록한 차트는 자체
스타일 캐시를 두고 `ChartMut::set_config` / `ChartMut::set_series`로 갱신하며, `prepare_registered`가
저장된 차트와 그 선택 상태로 호출자의 `ChartView`를 다시 그린다.
[편집 표와 컴파일되는 예제](API.md#cartesian-edits-update-the-derived-inputs-before-preparing)를
참고한다.

래스터를 다시 그리면 축 래스터가 설정대로 그리지 못한 눈금 설정도 알려 준다. 뷰를 다시
그린 prepare 뒤에 `view.render_warnings()`를 읽는다. 각 `RenderWarning`에는 축, 설정한 값,
실제로 그린 값이 들어 있다. 예를 들어 간격이 1000개를 넘어야 하는 `major_spacing`은 자동
간격으로 그린다. 목록은 뷰를 래스터화할 때만 다시 만들므로 프레임마다 비용이 들지 않는다. 바뀐 경고만 보여 주려면 이전 목록과 비교한다.
목록 끝에는 주석 층이 배치하지 못한 항목의 `AnnotationSkipped` 경고가 붙고, 등록 차트의 뷰에서는 그 뒤에 이름 붙인 시리즈의 마크와 다른 범례 기호를 알리는 `LegendSymbolMismatch` 경고가 붙는다([#483](https://github.com/shim9610/figgy/issues/483)). 보관 차트의 뷰는 시리즈를 모르므로 호스트가 `Config::legend_warnings(series)`를 직접 부른다.
`config.annotations.items`를 고친 뒤 `refresh_axis`를 호출하면 축과 함께 주석 래스터도 다시
그리고, `refresh_annotations`는 주석 층(아래층·위층 텍스처)만 다시 그린다. 등록 차트에서는
`ChartRenderStamp::needs_annotation_raster_since`로 이 편집을 확인한다
([주석 층](INTERACTION.md#annotation-layer)).

생성자는 기본 자원만 초기화하며 모든 파이프라인을 미리 만들지는 않는다. 필요하면
`prewarm_all`이나 분리 준비 경로를 명시적으로 사용한다
([생성자·사전 준비 표](API.md#construction-and-prewarming)). 네이티브에서 장치에
`Features::PIPELINE_CACHE`가 있으면 장치 묶음은 wgpu 파이프라인 캐시를 거쳐 파이프라인을 만든다.
호스트는 그 바이트를 저장했다가 다음 실행에서 불러올 수 있다([파이프라인 캐시](API.md#pipeline-cache-native)). `set_memory_budget`은 검사를
거치는 할당에 적용하는 정책이며 VRAM의 절대 상한이 아니다. 초기 풀 처리, 추적 기간, 제외
항목은 [예산 계약](API.md#gpu-memory-accounting-and-budget-scope)에 있다.

<a id="standalone-초기화와-그리기-winit--figgy"></a>

### 독립 창에서 초기화하고 그리기 (winit + figgy)

다음 코드는 winit의 `ApplicationHandler::resumed` 메서드 안에서 실행하는 예다. `event_loop: &ActiveEventLoop`를 인자로 받는다. 전체 이벤트 루프와 창·렌더러 상태를 보관하는 방법은 [winit_simple.rs](examples/winit_simple.rs)를 참고한다.

```rust
use std::sync::Arc;
use renderer::{
    Chart, ChartDrawItem, DataLineStyleConfig, DataRenderType, Renderer, Series, SeriesConfig,
    color::Color, default, layout::{ChartArea, Rect}, line::LineStylePreset,
};

let window = Arc::new(event_loop.create_window(winit::window::Window::default_attributes()).unwrap());
let size = window.inner_size();

// 한 줄로 초기화한다. instance·adapter·device·queue·surface·swap chain은 모두 figgy가 소유한다.
// `WindowOptions::new()`: 처음 16 MiB이고 필요하면 늘어나는 컬럼 풀, 기본 셰이더 묶음,
// 창에 표시할 수 있는 첫 어댑터.
let mut renderer = Renderer::for_window_blocking(
    Arc::clone(&window),
    (size.width, size.height),
    renderer::WindowOptions::new(),
).unwrap();

// renderer.add_column은 `&dyn ColumnSource`를 받는다. f64, f32, u32, Option<f64>의
// `Vec`이나 슬라이스는 그대로 넘긴다. ndarray, polars Series, mmap 같은 다른 데이터는
// 그 타입에 트레이트를 구현해 넘긴다(아래 `ColumnSource` 절 참고).
let xs: Vec<f64> = (0..1024).map(|i| i as f64 * 0.01).collect();
let ys: Vec<f64> = xs.iter().map(|x| x.sin()).collect();
renderer.add_column("x", &xs).unwrap();
renderer.add_column("y", &ys).unwrap();

// Chart — 빌더 패턴.
let mut config = default::default_config();
config.chart_area = ChartArea(Rect { x:8, y:8, width: size.width.saturating_sub(16).max(1), height: size.height.saturating_sub(16).max(1) });
let mut chart = Chart::new(config)
    .with_title("Sine")
    .with_x_title("x")
    .with_y_title("sin(x)");

// 시리즈 = SeriesConfig (선언) + ChartStyle (그 선언에서 자동 빌드된 GPU 스타일).
let line = DataLineStyleConfig::new()
    .with_line_style(LineStylePreset::Solid)
    .with_line_color(Color::from_rgb8(20, 110, 230))
    .with_line_width(2.0);
let mut cfg = SeriesConfig::new(
    "sin", "x", "y",
    DataRenderType::Xy(renderer::data_config::XySeries::line(line)),
);
// 새 차트의 범위는 0..1 자리표시자다. 시리즈가 쓰는 모든 축을 등록된 컬럼에 맞춘다(여백 5%).
// 축 하나만 맞추거나 여백을 바꾸려면 `chart.auto_fit_x(&renderer, "x", 0.02)` 계열을 쓴다.
renderer.fit_ranges(&mut chart, std::slice::from_mut(&mut cfg)).unwrap();
let style = renderer.create_style_for_series(&cfg, renderer::StyleOptions::new()).unwrap();   // budget-checked ChartStyle
let mut view = renderer.create_chart_view(&chart, chart.config().chart_area.0, renderer::ViewOptions::new()).unwrap();

// frame loop:
let series = [Series { config: &cfg, style: &style }];
let mut items = [ChartDrawItem {
    view: &mut view,
    chart: &chart,
    series: &series,
}];
renderer.draw(Color::WHITE, &mut items).unwrap();   // surface frame 획득 → prepare(오래된 래스터를 다시 그림) → encoder → pass → paint_prepared → submit → present
```

실제 루프에서는 `draw`의 오류를 unwrap하지 않고 처리한다. 화면 텍스처를 얻지 못하면
`FiggyError::SurfaceAcquireFailed { kind, .. }`이고, `kind`가 프레임을 건너뛸지, 크기를 다시
맞출지, 잃어버린 surface를 `replace_surface`로 바꿀지(컬럼과 차트는 그대로) 알려 준다. 장치를
잃으면 `FiggyError::DeviceLost`이고, 이때는 렌더러를 다시 만든다 ([오류](API.md#errors)). `winit_simple.rs`가 각 경우를 처리한다.

렌더러가 보관하는 차트는 id로 피킹한다. 차트를 등록하고 한 번 그린 다음(피킹은 그 그리기가 남긴
잉크를 읽는다) 창 픽셀에서 피킹한다. 피킹은 첫 피킹에서 스스로 켜진다.

```rust,ignore
let id = renderer.register_chart(chart.config().clone(), vec![cfg.clone()])?;
let mut view = renderer.create_chart_view(&chart, chart.config().chart_area.0, ViewOptions::new())?;
renderer.draw_registered(Color::WHITE, &mut [RegisteredChartDrawItem { chart_id: id, view: &mut view }])?;
// 창 픽셀 (x, y)를 클릭했을 때, 잉크에서 6 px 이내:
let hit = renderer.pick_window_data(id, [x, y], 6.0)?.resolve_full_blocking()?;
// 강조 표시한다. 선택은 문서의 일부다.
let mut config = renderer.chart(id)?.config().clone();
let mut selections = DataSelectionsConfig::empty();
selections.refs = hit.picked.iter().map(PickedData::to_ref).collect();
config.picked_data = Some(selections);
renderer.chart_mut(id)?.set_config(config)?;
```

차트를 화면용으로 처음 prepare하기 전의 피킹은 아무것도 맞지 않은 것처럼 끝나지 않고
`FiggyError::NotPrepared`로 거부된다. `examples/winit_pick.rs`가 이 흐름 전체를 실행한다.

<a id="columnsource--데이터-어댑터-trait"></a>
<a id="columnsource--데이터-어댑터-트레이트"></a>

### `ColumnSource`: 데이터 어댑터 트레이트

`Renderer::add_column`은 `&dyn ColumnSource`를 받는다. 사용 중인 데이터 타입에 이 트레이트를 구현하면 된다. 값은 호출 중에 올라가므로 호출이 끝나면 호스트는 컨테이너를 버리거나 고쳐도 된다.

데이터 소스는 값만 기록한다. 소스가 값을 쓰는 `ColumnPairWriter`가 같은 순회에서 컬럼 통계, 즉 유한한 최솟값과 최댓값, 0보다 큰 가장 작은 유한값을 기록한다. `writer.write_value(index, v)`로 f64를 쓰면 `(hi, lo)`로 나눠 저장하고 통계에는 `v` 자체를 반영한다. `writer.write_pair(index, hi, lo)`는 `hi as f64 + lo as f64`를 반영한다. GPU가 0으로 읽는 값(f32 범위보다 작은 값)은 0으로 기록하고, 유한하지 않은 값은 통계에서 뺀다. 자동 맞춤이 이 통계를 읽으며, 데이터에 0이나 음수가 있으면 로그축 자동 맞춤은 0보다 큰 가장 작은 값을 하한으로 쓴다. 스트리밍 소스도 청크마다 같은 방식으로 통계를 낸다.

큰 Unix 시각이나 절대 좌표처럼 f32로는 작은 차이가 사라지는 값은 `Renderer::add_hilo_column`에 `&dyn HiLoColumnSource`를 넘겨 등록한다. 기본 제공 구현체 중 `f64`, `f32`, `Option<f64>`를 담는 것은 이 트레이트도 구현한다. 브라우저에서 큰 Unix 시각을 시간축에 쓸 때는 처음 등록할 때 `registerColumnF64`, 교체할 때 `updateRegisterColumnF64`에 `Float64Array`를 넘긴다.

`add_column` / `add_hilo_column`은 새 ID를 등록할 때 사용한다. 기존 ID의 데이터를 원자적으로 교체하려면 `upsert_column` / `upsert_hilo_column`을 사용한다. 교체에 실패하면 오류를 돌려주고, 기존 컬럼과 그 컬럼을 쓰는 차트, 피킹은 그대로 남는다.

호스트가 별도의 파생 상태를 관리한다면 `begin_upsert_*`가 반환한 가드의 `pool()`로 임시 풀을 읽어 그 상태를 미리 준비한 뒤 가드의 `commit`을 호출한다. `commit`은 실패하지 않는다. 가드를 커밋하지 않고 버리면 기존 컬럼이 그대로 남는다. 어느 쪽이든 피킹 갱신은 렌더러가 맡는다.

```rust
pub trait ColumnSource {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool { self.len() == 0 }  // 디폴트 제공

    /// 모든 값을 `(value as f32, 0)` 쌍(또는 `(hi, lo)` 분할)으로 기록한다.
    /// `0..len()`의 각 인덱스를 한 번씩 쓴다. null은 `f32::NAN`으로 기록한다.
    fn write_pairs(&self, writer: &mut ColumnPairWriter<'_>);

    /// 모든 값을 `(value, 0)`으로 쓰면 `Single`을 반환한다. 그러면 상주
    /// 업로드가 값마다 8바이트 대신 4바이트를 스테이징한다(#317).
    fn lanes(&self) -> ColumnLanes { ColumnLanes::Pair }  // 디폴트 제공

    /// 스트리밍 청크 하나: `start`부터 `writer.len()`개의 값을 쓴다.
    /// 스트리밍하지 않는 소스는 `Unsupported`를 반환하는 기본 구현을 쓴다.
    fn write_pair_range(
        &self,
        _start: u64,
        _writer: &mut ColumnPairWriter<'_>,
    ) -> Result<(), ColumnRangeWriteError> {
        Err(ColumnRangeWriteError::Unsupported)  // 디폴트 제공
    }
}
```

**기본 제공 구현체**: `T`가 `f64`, `f32`, `u32`, `Option<f64>`일 때의 `Vec<T>`, `[T]`, `&[T]` (`None` → NaN). 배열은 구현체가 아니므로 `&arr.as_slice()`로 넘긴다. `f32` 구현체는 `ColumnLanes::Single`을 반환한다.

`write_pairs`에는 기본 구현이 없으므로 모든 소스가 직접 구현한다. 컬럼 통계는 언제나 소스가 쓴 값에서 나온다. `HiLoColumnSource`도 같은 이름의 메서드로 `(hi, lo)` 쌍을 기록한다.

**사용자 정의 구현 예: 시계열·DataFrame·mmap·FFI 데이터**

```rust
struct MyTimeSeries {
    samples: Vec<f64>,    // 또는 Arc<[f64]>, ndarray::ArrayView, polars::Series, ...
}

impl renderer::ColumnSource for MyTimeSeries {
    fn len(&self) -> usize { self.samples.len() }
    fn write_pairs(&self, writer: &mut renderer::ColumnPairWriter<'_>) {
        debug_assert_eq!(writer.len(), self.samples.len());
        for (index, &sample) in self.samples.iter().enumerate() {
            writer.write_pair(index, sample as f32, 0.0);
        }
    }
}

renderer.add_column("temperature", &my_series)?;   // my_series: MyTimeSeries
```

네이티브 `f32` 컨테이너도 같다. 값을 순회하며 `writer.write_pair(index, value, 0.0)`를 호출하면 된다. `lanes()`에서 `ColumnLanes::Single`을 반환하면 업로드가 값마다 8바이트 대신 4바이트를 스테이징하며, 풀과 그려지는 결과는 같다. `Single`을 반환한 소스가 두 번째 레인에 0이 아닌 값을 쓰면 업로드가 실패한다. `ColumnPairWriter`는 인덱스로 값 쌍을 하나씩 받을 뿐 매핑된 바이트를 노출하지 않으므로, 소스가 wgpu 타입을 다룰 일은 없다.

<a id="네이티브-example--사인--rc--cross-section"></a>

### 네이티브 예제: 사인 곡선, RC 회로, 단면 그래프

```bash
cargo run -p figgy-renderer --example winit_simple
cargo run --locked --manifest-path examples/egui/Cargo.toml --example egui_embed
```

각 예제에서 다음 기능을 확인할 수 있다.

- 패널 3개에 서로 다른 격자 설정 적용: 격자 없음, 주 격자선, 주 격자선과 점선 보조 격자선.
  `winit_simple`에는 히트맵과 라벨이 붙은 등고선을 그린 네 번째 패널이 더 있다
- 클릭으로 축·눈금 라벨·축 제목·차트 제목·범례·데이터 영역 선택. 선택한 요소는 드래그로 옮기고,
  데이터 영역은 핸들 8개로 크기를 조정한다
- RC 회로 패널의 충전·방전 곡선 두 개
- 패널별 선 두께 1 / 2 / 3.5px와 범례
- egui의 DPI 입력·Save PNG 버튼 또는 winit의 `S` 키로 패널별 PNG 저장. 예제는 메모리로 받은 PNG를 `/tmp/figgy_*_panel_{i}.png`에 저장한다.
- winit 예제에서는 `A` 키로 축 프레임 프리셋을, `C` 키로 시리즈 색 조합을 차례로 바꾼다

<a id="브라우저-timestamp-축-데모"></a>

### 브라우저 시간축 데모

`crates/web/timestamp-demo.html`은 Unix 시간 값을 `registerColumnF64(Float64Array)`로 등록하고 `updateRegisterColumnF64`로 교체하는 예제다. 시간 범위, 데이터 단위, 시간대, 소수 초 표시, 라벨 형식, 차트 너비, 출력 배율을 바꿔 볼 수 있다. X축에는 `LabelFormat::Timestamp`와 `AutoCalendar`를 사용해 눈금 간격을 자동으로 조절한다.

```bash
npx wasm-pack@0.15.0 build crates/web --release --target web --locked
cd crates/web
python3 -m http.server 8142 --bind 127.0.0.1
# http://127.0.0.1:8142/timestamp-demo.html 열기
```

<a id="라이브-ssot-lab--풀-스케일에서-본-분리-api"></a>

### 대용량 실시간 편집 예제 (`ssot_lab`)

```bash
cargo run --locked --release --manifest-path examples/egui/Cargo.toml --example ssot_lab
```

2×2 패널에 `Precise`(점선)·`Sketch`·`Milkyway`·`Constellation` 그리기 스타일을 하나씩 표시한다. 네 시리즈는 GPU 풀의 `x` 컬럼 하나를 공유한다. 사이드바에서 X축이 연동된 패널 쌍의 이동 방향, 표시 범위의 너비, 시리즈당 데이터 수를 바꿀 수 있다. 데이터 수는 시리즈당 최대 300만 개(총 1200만 개, 컬럼 5개)이며, 장치가 허용한 풀 크기가 작으면 상한도 낮아진다.

설정 변경은 `Renderer::prepare`와 `Renderer::paint_prepared`를 거쳐 화면에 반영된다. `Mutex`나 프레임마다 별도로 호출하는 `update_transform`은 필요하지 않다. 상태창의 `frames skipped`로 편집 중 무효화된 프레임 토큰 때문에 그리기를 건너뛰었는지 확인할 수 있다.

### egui 통합 패턴 (요약)

대부분의 egui 앱은 [egui_figure](https://github.com/shim9610/figgy/blob/master/crates/egui/README.md)
크레이트를 쓰면 된다(#566). egui_plot처럼 쓴다. 실시간 단조 플롯은 `MonotonicPlot`으로, 선·산점·막대·상자 그림·캔들·밴드·히스토그램·히트맵·주석은 `Plot`으로, 극좌표·레이더·파이 차트는 `PolarPlot`·`RadarChart`·`PieChart`로, 3D 곡면·선·점은 `Plot3D`로 그린다. egui_plot의 이동·확대 기능과
figgy 상호작용을 함께 지원하고, 스타일은 `egui::Visuals`를 따른다. 이 크레이트는 아래 패턴 위에 만들었으며,
렌더러를 직접 다루는 호스트에게는 아래 패턴이 저수준 경로로 남는다.

호스트의 콜백 구조에 맞춰 프레임 준비와 명령 기록을 나눈다. 상태 변경은 `Renderer::prepare`가 `&mut self`로 수행하고, `Renderer::paint_prepared`는 `&self`로 그리기 명령만 기록한다. 따라서 paint 콜백에서 렌더러를 `Mutex`로 감쌀 필요가 없다.

```rust
// 개요 코드다. 매개변수 타입은 생략했으며 전체 코드는 저장소의
// crates/egui/src/paint.rs에 있다.
// FiggyState를 Mutex 없이 CallbackResources에 그대로 저장한다
struct FiggyState { renderer: renderer::Renderer, panels: Vec<PanelEntry> }
struct PanelEntry { /* chart, view, … */ prepared: Option<renderer::PreparedFrame> }
struct FiggyCallback { panel_idx: usize /* 패널마다 콜백 하나 */ }

impl egui_wgpu::CallbackTrait for FiggyCallback {
    fn prepare(&self, _device, _queue, _screen, _enc, resources) -> Vec<...> {
        let state = resources.get_mut::<FiggyState>().unwrap();
        // 래스터와 transform은 따로 처리하지 않는다. prepare가 오래된 래스터를 다시 그리고
        // transform도 직접 갱신한다. 패널은 뷰를 쓰기 가능하게, 차트와 시리즈는 읽기 전용으로
        // 빌려준다(서로 다른 필드). 그래서 이 `&mut` 호출에 `state.renderer`를 그대로 쓸 수 있다.
        // 가드는 해제될 때 이 패널의 프레임을 끝낸다(아래 "프레임" 참고).
        let mut frame = state.renderer.begin_frame();
        let prepared = frame.prepare(&mut items).unwrap();
        // 토큰은 패널마다 따로 저장한다. egui는 모든 콜백의 prepare를 실행한 뒤 paint를
        // 실행하므로, 토큰 하나를 공유하면 뒤 패널의 prepare가 앞 패널의 토큰을 덮어쓴다
        state.panels[self.panel_idx].prepared = Some(prepared);
        Vec::new()
    }
    fn paint(&self, info, render_pass, resources) {
        let state = resources.get::<FiggyState>().unwrap();
        let prepared = state.panels[self.panel_idx].prepared.as_ref().unwrap();
        // 타깃 크기와 이 콜백의 egui 클립 사각형. paint가 패스의 scissor를 직접
        // 정하므로 egui가 콜백 전에 정한 scissor는 사라진다. 클립을 넘기면 스크롤
        // 영역 안의 패널이 그 클립으로 잘린다(#581). `offset`은 패널을 배치할 때
        // `PaintTarget::place`가 준 값이다(아래).
        let clip = info.clip_rect_in_pixels();
        let target = PaintTarget::new((info.screen_size_px[0], info.screen_size_px[1]))
            .with_clip_at(
                [clip.left_px, clip.top_px],
                (clip.width_px.max(0) as u32, clip.height_px.max(0) as u32),
            )
            .with_offset(state.panels[self.panel_idx].offset);
        state.renderer.paint_prepared_to(render_pass, target, prepared).unwrap();
    }
}
```

`paint_prepared`는 타깃의 `(너비, 높이)`를 받는다. `paint_prepared_to`는 `PaintTarget`을
받으며, 잘리거나 스크롤되는 영역이 있는 호스트에 필요한 두 가지를 더한다(#581).

- **클립.** 물리 픽셀 단위다(`with_clip`, 모서리가 음수일 수 있는 클립은 `with_clip_at`).
  paint가 정하는 모든 scissor를 클립과 교차시키고 뷰포트는 바꾸지 않으므로, 차트는
  찌그러지지 않고 잘리며 클립 밖은 건드리지 않는다.
- **부호 있는 오프셋.** 차트 영역은 부호가 없어서, 모서리가 타깃의 왼쪽이나 위쪽 밖에 있는
  패널은 제 위치를 적을 수 없다. `PaintTarget::place(corner, size)`는 차트를 준비할
  사각형(실제 크기 그대로, 모서리의 음수 좌표만 0으로 바꾼 것)과 차트를 `corner`로 되돌리는
  오프셋을 담은 타깃을 돌려준다. paint가 모든 뷰포트와 scissor를 오프셋만큼 옮기므로
  패널은 제 위치와 크기를 지키고 타깃에서 잘린다.

```rust,ignore
// 위젯을 배치할 때. 모서리는 음수일 수 있다.
let (chart_area, target) = PaintTarget::new(size).place([left_px, top_px], (width_px, height_px));
config.chart_area = ChartArea(chart_area);   // 여기에서 차트를 준비한다
panel.offset = target.offset();              // paint와 포인터 변환에 쓴다
```

오프셋은 양수여도 된다. 호스트가 차트를 한 위치(예: `(0, 0)`)에서 준비해 두고 위치 전체를
오프셋으로 넘기면(`with_offset`), 스크롤할 때 paint만 달라지고 차트를 다시 배치하거나
래스터하지 않는다.

원형 차트는 `RadialFrame::draw_to`와 `BoundedAnnotationFrame::draw_overlay_to`로 같은
타깃을 받고, `place`가 돌려준 사각형을 `area`로 쓴다.

#### 오프셋이 있을 때의 포인터 위치

픽, 호버, 히트 맵, 렌더러가 알려 주는 모든 사각형은 차트를 **준비한** 좌표를 쓴다. 오프셋으로
옮겨 그린 위치가 아니다. 오프셋으로 그리는 호스트는 양쪽 끝에서 변환한다.

- **들어갈 때:** 픽, 호버, 드래그, 히트 테스트 전에 포인터 위치에서 오프셋을 뺀다.
- **나올 때:** 렌더러가 돌려준 위치나 사각형(데이터 영역, 장식의 경계, 히트 맵의 상자)에
  오프셋을 더한 뒤 그 위에 그리거나 포인터와 비교한다.

```rust,ignore
let offset = panel.offset;                    // PaintTarget::place에서 받은 값
let to_chart = |p: [f32; 2]| [p[0] - offset[0] as f32, p[1] - offset[1] as f32];
let to_target = |p: [f32; 2]| [p[0] + offset[0] as f32, p[1] + offset[1] as f32];
let picked = renderer.pick_chart(id, GpuPickRequest::new(to_chart(pointer_px), chart_area, 1.0, 2.0))?;
let data_corner = to_target([data_area.x as f32, data_area.y as f32]);
```

변환을 빠뜨린 곳은 오프셋이 0이 아닐 때만 드러난다. 차트가 타깃의 위쪽이나 왼쪽 가장자리
밖으로 스크롤된 뒤다. 그때 픽과 호버가 스크롤되어 나간 거리만큼 포인터 옆에 잡히고, 호스트가
그리는 오버레이도 같은 거리만큼 차트에서 어긋난다. 차트가 타깃 안에 온전히 있을 때는 모두
맞아 보이므로, 왼쪽 위로 스크롤되어 나간 차트로 테스트한다. `egui_figure`는 두 변환을 작은
타입 하나에 모아 둔다(`crates/egui/src/shell.rs`의 `Space`. 들어갈 때 `px`, 나올 때
`points`). 호스트는 이를 따라 하면 된다.

#### 프레임

다시 그리면 교체된 자원(이전 래스터의 텍스처와 버퍼)이 회수 대상이 된다. 이 자원은 프레임 경계에서 큐에 넘겨지고, 그 경계 전에 제출한 GPU 작업이 끝나면 해제되며 바이트도 반환된다. 경계는 다음과 같다.

- **프레임 가드.** `renderer.begin_frame()`은 `FrameGuard`를 반환하며, 가드는 `prepare*`와 `paint_prepared`에 쓸 수 있도록 렌더러로 역참조된다. 가드를 열면 이전 프레임이 남긴 자원을 회수한다. 가드 안의 `prepare*`는 아무것도 회수하지 않으므로, 한 패널의 토큰으로 이미 기록한 명령은 다음 패널을 준비하는 동안에도 유효하다. 가드를 해제하면 프레임이 끝난다(`end_gpu_frame`). 프레임의 명령 버퍼를 제출하거나 버린 뒤에 해제한다. 제출하지 않고 해제해도 문제는 없다. 열린 프레임은 렌더러 하나가 아니라 장치 묶음에 속한다. 프레임이 열려 있는 동안에는 같은 `RendererDevice`로 만든 어떤 렌더러도 회수하지 않으며, 해제하지 않은 가드(`std::mem::forget`)는 묶음 전체의 회수 대기 메모리를 붙잡아 둔다.
- **자동 회수.** 프레임 밖에서 호출한 `prepare`, `prepare_registered`, `prepare_monotonic`은 자기 작업 전에 앞선 호출이 남긴 묶음부터 회수한다. 따라서 프레임을 끝내지 않는 호스트도 회수 대기 자원을 한 프레임 분량 정도만 보유한다. 매 프레임 400×300 래스터를 다시 그리는 200프레임 루프에서 GPU가 쉬는 시점의 회수 대기 바이트는 래스터 한 장 정도(lavapipe에서 1.7 MB)로 유지된다(`tests/host_wrappers.rs`). GPU가 이전 프레임을 끝내기 전까지는 `gpu_memory_usage()`가 넘겨받은 묶음도 함께 센다.
- **`end_gpu_frame()`**: 가드가 호출하는 명시적 경계다. 여러 번 호출해도 안전하며, 이제 누수를 막으려고 꼭 호출할 필요는 없다.

가드가 없으면 prepare 호출 하나가 프레임 하나다. 한 패널의 토큰으로 기록한 뒤 제출 전에 다음 패널을 준비하는 호스트는 제출할 때까지 그 토큰을 유지하거나 프레임 전체에 가드를 연다. 메모리 안전성은 이 시점에 의존하지 않는다. wgpu는 제출된 명령 버퍼가 쓰는 자원을 살려 둔다. 시점을 잘못 잡으면 해제 후 사용이 아니라 호스트 제출 시점의 검증 오류로 나타난다.

`renderer.frame_held_prepares()`는 열린 프레임 안에서 회수 대기 자원이 남아 있는 채로 실행된 prepare 횟수를 알려 준다. 가드를 여러 프레임에 걸쳐 열어 두는 호스트는 다시 그릴 때마다 이 값과 회수 대기 바이트가 함께 늘어나는 것을 볼 수 있다. 경계를 지날 때마다 0으로 돌아가며, 제한이 아니라 보고용 값이다.

`WindowedRenderer::draw*`나 패널 내보내기(`ExportScope::Panel`)처럼 렌더러가 직접 제출하는 경로에서는 이 처리를 내부에서 수행한다. 외부 렌더 패스 기록과 이 경로를 함께 쓴다면 미리 기록해 둔 명령 버퍼를 먼저 모두 제출해야 한다. 렌더러는 wgpu 명령 버퍼의 내부 참조를 볼 수 없으므로 호스트가 아직 제출하지 않은 자원만 따로 골라 보호할 수 없다.

`paint_prepared`는 같은 토큰으로 여러 패스에 호출할 수 있다. `PreparedFrame`이 그리기에 필요한 입력을 보관하므로 paint 단계에서 `items`를 다시 만들거나 전달하지 않는다. 준비 후 관련 렌더러 자원이 바뀌면 아무 명령도 기록하지 않고 `FiggyError::StalePreparedFrame`을 반환한다. 다음 프레임에서 다시 `prepare`하면 된다.

토큰이 기록한 등고선 라벨(자동 배치와 직접 지정한 앵커 모두), 계산한 경로 길이, 별 위치는 토큰을 해제한 뒤에도 이후의 `prepare`가 덮어쓰지 않는다. 따라서 그 토큰으로 기록한 명령 버퍼는 제출할 때까지 유효하다.

토큰으로 기록한 명령 버퍼는 그 토큰의 `ChartView`를 다시 바꾸기 전에 제출해야 한다. `refresh_axis`, `update_transform`, 같은 뷰로 실행하는 다음 `prepare`가 여기에 해당한다. 렌더러는 기록하기 전에 오래된 입력을 거부하지만, 호스트에 넘어간 명령 버퍼는 검사하거나 순서를 정할 수 없다.

winit 루프나 WASM 래퍼처럼 프레임 동안 렌더러를 단독으로 사용하는 호스트는 두 단계를 연속 실행하는 `Renderer::paint(&mut self, …)`를 사용하면 된다. 전체 코드는 egui_figure의 [paint 콜백](https://github.com/shim9610/figgy/blob/master/crates/egui/src/paint.rs)과 직접 통합 패턴을 쓰는 [ssot_lab.rs](https://github.com/shim9610/figgy/blob/master/examples/egui/examples/ssot_lab.rs)를 참고한다. egui 예제는 모두 패널마다 프레임 가드 안에서 prepare하고 콜백이 끝날 때 가드를 해제한다. egui는 모든 콜백의 prepare가 끝나기 전에는 figgy 명령을 기록하지 않고, 다음 프레임을 준비하기 전에 각 프레임을 제출하므로 가드가 회수하는 자원을 참조하는 기록은 없다. 자기 `queue.submit` 뒤에 프레임을 끝내는 호스트는 [tools/playground/src/main.rs](https://github.com/shim9610/figgy/blob/master/tools/playground/src/main.rs)에서 볼 수 있다.

### GPU 결과: 비동기, 동기, 확인

픽, extent, 원형 차트 픽, 내보내기와 `wait_submitted_work`는 GPU 결과를 읽어 온다.
세 가지 방법으로 기다릴 수 있고 결과는 같다. 기다리는 방법만 다르다.

| 대기 | 호출 | 기다리는 곳 |
|---|---|---|
| 비동기 | `ticket.resolve().await`, `renderer.export_png(..).await`, `wait_submitted_work().await` | 네이티브: 장치 묶음의 poll 스레드가 장치를 처리하고, future는 작업이 끝날 때까지 `Pending`을 돌려준다. 브라우저: 브라우저가 장치를 처리한다. |
| 동기(네이티브) | `ticket.resolve_blocking()`, `export_png_blocking(..)`, `wait_submitted_work_blocking()` | 호출한 스레드가 작업이 끝날 때까지 장치를 처리한다. |
| 확인 | `ticket.try_resolve()` | 기다리지 않는다. 작업이 끝났으면 `TryResolve::Ready(결과)`, 아니면 `TryResolve::Pending(티켓)`을 돌려주므로 다음 프레임에 다시 확인한다. |

네이티브에서 `RendererDevice::new`는 장치 묶음마다 poll 스레드를 하나 띄운다. 묶음의
복제본, 묶음으로 만든 렌더러, 기다리는 티켓이 이 스레드를 함께 소유한다. 기다리는 작업이
없으면 스레드는 잠들고, 소유자가 모두 사라지면 끝난다. 동기 함수만 쓰는 호스트는
`RendererDevice::blocking`으로 스레드 없는 묶음을 만든다. 이 묶음에서 비동기 대기를
부르면 끝나지 않는 대신 `FiggyError::AsyncWaitUnavailable`을 돌려준다. 두 형태의 규칙은
하나다. 기다리는 호출은 `async fn`이고, 호스트에 필요한 곳에만 네이티브 전용 `_blocking` 쌍이
하나 있다([비동기 호출과 동기 쌍](API.md#async-calls-and-their-blocking-twins)). 스트리밍
시리즈의 티켓은 `resolve`로만 읽는다(`GpuPickError::Streamed`).

즉시 모드 UI의 호버 픽에는 `try_resolve`가 맞는다. 포인터가 움직일 때 픽을 제출하고,
티켓을 패널 상태에 두었다가 매 프레임 확인한다. 막히는 스레드도 없고 티켓에 잠금도
필요 없다.

```rust
// 개요: `pending: Option<GpuPickTicket>`은 패널 상태에 둔다.
if let Some(ticket) = pending.take() {
    match ticket.try_resolve()? {
        renderer::TryResolve::Ready(hit) => hover = hit,
        renderer::TryResolve::Pending(ticket) => pending = Some(ticket),
    }
}
```

### iced 통합 상태

iced 0.14는 wgpu 27을 사용하므로 figgy는 iced 통합을 제공하지 않는다. 서로 다른 wgpu 주 버전의 장치·큐·렌더 패스 타입은 공유할 수 없다. 임베드하는 호스트는 위의 다른 호스트와 같은 `prepare` / `paint_prepared` 소유권 패턴을 따른다.

### 시리즈 생성 함수

`helpers` 기능(기본으로 켜져 있다)을 쓰면 차트 종류마다 `SeriesConfig`에 생성 함수가 있다. 생성
함수는 컬럼을 지정하고 호스트용 기본 스타일로 그린다. 이어 붙이는 수정 메서드로 공통 필드를 바꾸고,
그 밖의 필드는 돌려받은 시리즈에서 직접 고친다. 결과는 평범한 `SeriesConfig` 값이다.

```rust
use renderer::{ScatterShape, SeriesConfig, color::Color, line::LineStylePreset};

let series = [
    SeriesConfig::line("sine", "x", "y").label("sin x").width(2.0),
    SeriesConfig::scatter("samples", "x", "noisy")
        .label("samples")
        .color(Color::from_rgb8(214, 39, 40))
        .marker(ScatterShape::Diamond, 7.0)
        .y_errors("sigma"),
    SeriesConfig::line("trend", "x", "fit").dash(LineStylePreset::Dash).fill_to(0.0),
];
```

생성 함수: `line`, `scatter`, `scatter_line`, `stem`, `histogram`, `heatmap`, `contours`, `hexbin`,
`rgb_image`, `vectors`, `vectors_grid`, `vectors_3d`, `streamlines`, `category_bars`, `box_plot`,
`range_bars`, `timeline_bars`, `range_links`, `radar`, `ternary`, `parallel`, `tri_mesh`,
`energy_levels`, `feynman`, `monotonic_line`. 그 밖의 `DataRenderType`은 `of_kind`로 만든다. 생성 함수 이름은 종류 이름과 같고
(`timeline_bars`는 타임라인 모양의 `range_bars` 시리즈를 만든다) 색을 인자로 받지 않는다. 시리즈는
`.color(c)`나 테마 팔레트가 색을 정하기 전까지 기본 색 순환(`ColorCycle::DEFAULT`, `Balanced` 프리셋)의
첫 색이다(#357, 이전에는 검은색). 다만 `timeline_bars`는 막대를 행마다 다른 색으로 칠하고
`range_links`는 호박색으로 시작한다. 생성 함수는 시리즈의
순서를 모르므로 순서는 시리즈 목록이 정한다. `config.apply_palette(&mut series, palette)`는 시리즈
`i`가 팔레트 색으로 그리는 모든 부분에 팔레트의 `i`번째 색을 쓰고, `default::config_for_series(&mut series)`는
이 방법으로 `ColorCycle::DEFAULT`를 적용한다. 필드·메시, RGB 이미지, 에너지 준위 도표, 파인만 도표는 제
색을 유지하고, 시리즈에서 파생된 범례는 기호를 다시 그린다. 레이아웃은 건드리지 않는다. 색은
시리즈에 값으로 써 넣으므로 문서가 그려지는 색을 그대로 담는다. 프리셋과 출처는 영문 절의
[Palette presets](#palette-presets)에 있다. 행렬은 `MatrixRef::columns_are_x`나 `columns_are_y`로
지정한다(`with_layout`도 있다). 차트 설정이 필요한 종류(범주 축, 극좌표, 삼각 좌표, 평행 좌표)는 그
차트 설정에 맞춰 검증된다.

한 줄짜리 수정 메서드는 그 종류의 차트에서 대개 바꾸는 값을 다룬다.

- 모든 시리즈: `label`, `color`, `width`, `dash`, `marker`, `z`(3D).
- 선과 마커: `with_line`, `no_markers`, `fill_to`, `fill_between`, `fill_color`,
  `interpolation`(계단), `with_stem`, `horizontal`(히스토그램 막대를 가로로, 줄기를 옆으로).
- 오차 막대: `x_errors`, `y_errors`, `error_bars`(선 두께와 끝선 길이), `error_color`.
- 점 매핑: `color_by`, `size_by`.
- 히스토그램: `bar_border`, `bar_gap`. 가로 히스토그램은 컬럼을 바꿔(개수, 구간 경계 순서로) 넘기고
  `horizontal()`을 붙인다.
- 범위 막대: `range_colors`(캔들의 상승·하락 색), `whiskers`(꼬리), `connector`(폭포 차트),
  `bar_labels`(범주형 막대에도 쓴다).
- 박스플롯: `violin`, `outliers`.
- 필드와 메시: `shading`, `opacity`, `filled`, `contour_levels`, `contour_labels`.
- 벡터: `vector_scale`, `arrow_head`(유선의 화살표에도 쓴다), `pivot`.
- 삼각 좌표: `region`.

나머지 필드는 하위 스타일을 받는 클로저로 바꾼다. `style_line`, `style_markers`(크기 매핑의
`scale` 포함), `style_stem`(줄기만의 색, 두께, 점선), `style_bars`(범주형·범위 막대),
`style_vectors`(최소 길이, 색 격자), `style_contours`, `style_surface`(3D 모양)가 있다. 범위 막대와
박스플롯은 그 종류의 시리즈 전체를 `&mut`로 넘기는 클로저를 쓴다(`renderer::data_config::RangeBarSeries`,
`BoxSeries`).

```rust
use renderer::SeriesConfig;
use renderer::color::Color;
use renderer::data_config::{BoxPoints, CategoryBarLabels, RangeProgress};

let tasks = SeriesConfig::range_bars("tasks", "day", "begin", "end")
    .color(Color::from_rgb8(70, 110, 170))
    .bar_labels(CategoryBarLabels::Outside, owners)     // 막대마다 문자열 하나
    .style_range_bars(|parts| {
        parts.progress = Some(RangeProgress::new("done", 0.35));
        parts.slot_width = Some(1.0);                   // 숫자(날짜) 위치 축
    });
let commute = SeriesConfig::box_plot("commute", "pos", "record")
    .color(Color::from_rgb8(60, 120, 110))
    .outliers("commute.outliers")
    .style_box_plot(|parts| {
        parts.style.notched = true;
        parts.points = Some(BoxPoints::new("commute.cat", "commute.value")); // 레인클라우드
    });
```

시리즈 종류에 맞지 않는 수정 메서드나 클로저는 시리즈를 바꾸지 않는다.

### 차트 부품

`helpers` 기능을 쓰면 호스트가 차트에 더하는 부품에도 생성 함수가 있고, `Chart`에 이어 붙여 넣을 수
있다.

- `Color::with_alpha(a)`: 알파만 바꾼 같은 색.
- `Annotation::reference_line(axis, value, color, width)`, `span(axis, from, to, fill)`,
  `text(anchor, text, color, size)`, `text_rich(anchor, rich_text)`. 여기에 `with_label`,
  `with_line_style`, `with_box`, `with_align`을 붙인다.
- `AxisOptions::overlay_y(title, color)`: 오버레이 레이어의 오른쪽 축. 제목과 색을 그 축이 맡은
  시리즈에 맞춘다. `AxisOptions::overlay_x(title, color)`는 자기 X 축이 있는 오버레이의 위쪽 X 축이다.
- `AxisOptions::unit(scale, offset)`: 축이 `scale * value + offset`을 찍는다
  ([#273](https://github.com/shim9610/figgy/issues/273)). 아래 [축 단위](#축-단위)를 참고한다.
- `Subplot::new(config, &series_ids)`. 축을 이으려면 `with_link_x(cell)`, `with_link_y(cell)`를 붙인다.
  셀이 부모 차트보다 작으면 서브플롯의 글자를 더 작게 그린다(([#292](https://github.com/shim9610/figgy/issues/292)),
  [`Subplot`](CONFIG.md#subplot-configsubplots) 참고). 저장된 크기 그대로 그리려면
  `with_text_scale(SubplotTextScale::Fixed)`를 붙인다. 서브플롯이 지금 쓰는 배율은
  `Config::subplot_text_factor(i)`로 읽는다.
- `Chart::with_annotation`, `with_label_format`(두 주 축), `with_x_unit`과 `with_y_unit`(아래쪽·왼쪽
  축의 단위, [축 단위](#축-단위) 참고), `without_grid`, `with_colorbar_title`, `with_polar`,
  `with_subplot`.
- `Chart::with_label_clearance(mode)`는 모든 축의 `label_style.clearance`를 정한다
  ([#272](https://github.com/shim9610/figgy/issues/272)). `LabelClearanceMode::Auto`(기본값)는
  모서리에서 눈금 라벨 상자가 건너편 축의 라벨이나 그 축의 끊김 표시 사선에 가로·세로 모두 작은
  시각적 간격보다 가까워지면 그 라벨을 뺀다. 간격은 기본 눈금 라벨 글꼴(18 px)인 두 라벨 사이에서
  합계 2 px이다. 각 상자가 자기 글꼴 크기에 비례해 절반씩 맡으므로 `a` px 라벨과 `b` px 라벨
  사이는 `(a + b) / 18` px이고, 화면·내보내기 배율에 따라 커진다. 18 px에서 1 px 떨어진 상자는
  겹친 것으로 보고, 간격 이상 떨어진 라벨은 그대로 둔다. 축에는 라벨을 두 개 이상 남긴다.
  모서리에서는 한 축만 비켜 주며(y축은
  x축에, x축은 범주형 y축에만, 3D 차트의 z축은 바닥 축 라벨에) 그 축의 설정만 따른다.
  `LabelClearanceMode::Keep`은 라벨을 하나도 빼지 않는다. 한 축만 바꾸려면 그 축의
  `label_style.clearance`를 쓴다.
- `Chart::placed(x, y, width, height)`는 차트 영역을 원하는 위치에 두고, `with_area(..)`는 문서로
  만든 차트의 크기를 바꾸며, `set_area(..)`는 창 크기가 바뀔 때처럼 이미 있는 차트의 영역을 그 자리에서
  옮긴다. `with_overlay(y_axis, &series_ids)`는 자기 Y 축이 있는 오버레이 레이어를,
  `with_overlay_xy(x_axis, y_axis, &series_ids)`는 X 축까지 자기 것인 오버레이 레이어를
  (`OverlayLayer::link_x` 끔) 더하고,
  `with_legend_swatch(label, color)`는 시리즈가 아닌 의미를 나타내는 색 사각형 범례 항목을 더한다.

```rust
use renderer::{Annotation, AnnotationAxis, Chart, color::Color, config::AxisOptions};

let red = Color::from_rgb8(200, 60, 50);
let chart = Chart::sized(960, 600)
    .with_overlay(AxisOptions::overlay_y("Pressure (kPa)", red), &["pressure"])
    .with_annotation(Annotation::reference_line(AnnotationAxis::Y, 0.0, Color::BLACK, 1.0))
    .with_annotation(Annotation::span(AnnotationAxis::X, 2.0, 3.5, red.with_alpha(0.15)))
    .without_grid();
```

### 축 단위

데이터는 호스트가 등록한 그대로 두고 축이 값을 다른 단위로 찍게 할 수 있다
([#273](https://github.com/shim9610/figgy/issues/273)). `AxisOptions::unit: Option<AxisUnit>`를
정하면 눈금 라벨이 `scale * value + offset`을 찍는다. 16비트 ADC 원시 카운트를 볼트로, 켈빈을 섭씨로,
초를 밀리초로 읽게 하는 데 쓴다.

- 눈금은 표시 단위로 고르므로 변환한 뒤에도 라벨이 딱 떨어지는 수(`0, 1, 2 V`)이고, 각 눈금은 데이터
  위치 `(shown - offset) / scale`에 놓인다. `major_spacing`은 표시 단위로 읽는다.
- `min`, `max`, 데이터, `breaks`, `cross_at`, 주석, 피킹 결과는 데이터 단위 그대로다.
- 라벨 형식은 표시 값에 적용한다. 로그축은 `offset = 0`, `scale > 0`만 받고 표시 값의 10배 간격에 눈금을
  놓는다. 확률 축, `Timestamp` 라벨 축, 범주형 축은 단위를 거부한다.
- `AxisOptions::unit(scale, offset)`(`helpers`)은 단위를 정하고 표시 범위에 맞는 간격을 고른다. 주 축은
  필드를 정한 뒤 범위를 정한다. `set_y_range`와 `auto_fit_*` 계열이 표시 범위의 간격을 고른다.
- `Chart::with_x_unit(scale, offset)`과 `Chart::with_y_unit(scale, offset)`(`helpers`)은 `bottom_x`와
  `left_y`에 같은 일을 한다. 단위를 정하고 표시 범위에 맞는 간격을 고르므로 범위를 먼저 정해도 되고
  나중에 정해도 된다. `with_label_format`처럼 이 두 축만 바꾸므로 `top_x`, `right_y`, 오버레이 축에는
  다른 단위를 줄 수 있다. 축이 거부하는 단위는 그대로 저장되고 `Config::validate_chart`가 그 이유를
  알려 준다. 패닉은 일어나지 않는다.

```rust
let mut chart = Chart::sized(960, 600);
chart.set_x_range(250.0, 350.0);
chart.set_y_range(0.0, 32768.0);
let chart = chart
    .with_x_unit(1.0, -273.15)                         // 켈빈을 섭씨로
    .with_y_unit(5.0 / 32768.0, 0.0);                  // 카운트를 볼트로
```

```rust
use renderer::{Chart, color::Color, config::{AxisOptions, AxisUnit}};

let mut chart = Chart::sized(960, 600)
    .with_y_title("Voltage (V)")
    .with_overlay(
        AxisOptions::overlay_y("Temperature (°C)", Color::from_rgb8(176, 64, 32))
            .unit(1.0, -273.15),                       // 켈빈을 섭씨로
        &["temperature"],
    );
chart.config_mut().left_y.unit = Some(AxisUnit::new(5.0 / 32768.0, 0.0)); // 카운트를 볼트로
chart.set_y_range(0.0, 32768.0);                       // 0, 1, 2, 3, 4, 5 V에 눈금
```

### 라벨 속 수식

텍스트를 `&str`로 받는 편의 함수는 matplotlib이 라벨을 읽듯 그 텍스트를 읽는다. `Chart::with_title`,
`with_x_title`, `with_y_title`, `with_legend_entry`, `with_colorbar_title`, `with_legend_swatch`,
`SeriesConfig::label`, `Annotation::text`, `AxisOptions::overlay_y`, `AxisOptions::overlay_x`, `RadialChart::with_title`,
그리고 브라우저의 텍스트 설정 함수([WASM.md](WASM.md#라벨-속-수식))가 여기에 해당한다.

- `$…$`와 `\(…\)` 구간은 본문 스타일의 TeX, `$$…$$` 구간은 디스플레이 스타일의 TeX다. 구간 밖은
  일반 텍스트다.
- `\$`는 달러 기호다. 예: `r"Price (\$)"`.
- TeX를 해석할 수 없는 텍스트는 쓴 그대로 보이고, `\$`만 `$`로 바뀐다. 편의 함수는 실패하지 않는다.
- 유니코드 위첨자·아래첨자 문자(`⁰`–`⁹`, `⁺`, `⁻`, `⁽`, `⁾`, `ⁿ`, `ᵗ`, `₀`–`₉`, `₊`, `₋`, `₍`, `₎`)는
  기본 문자에 `superscript` 또는 `subscript` 플래그를 붙인 구간이 된다. 문서나 호스트가 이 문자를 그대로
  담은 구간을 만들어도 문자는 그대로 남고 같은 모양으로 그려진다. 렌더러가 측정·그리기·내보내기 때
  `text::unicode_script_char`로 변환하므로 설치된 글꼴과 관계없다(#353).

같은 읽기 방식을 `text::rich_segments_from_label`로 직접 쓸 수 있다(`RichText` 전체가 필요하면
`RichText::from_label`). 문서 타입은 명시적으로 남는다. `RichText::plain`은 일반 텍스트이고,
`RichText::from_tex`는 해석하지 못한 바이트 위치를 담은 `TexError`를 돌려준다.

```rust
use renderer::{Chart, SeriesConfig, color::Color, text::RichText};

let fit = SeriesConfig::line("fit", "t", "fit").label(r"$\hat y \pm 1.96\sigma$");
let chart = Chart::sized(960, 600)
    .with_x_title("Time (s)")
    .with_y_title(r"$\sin(2\pi f t)$")
    .with_legend_from(&[fit]);

// 저수준: 문서의 텍스트를 명시적으로, 검사하며 만든다.
let title = RichText::from_tex(r"$E = mc^2$", Color::BLACK, 18.0, "")?;
```

### 직교 시리즈·매핑·레이어

컬럼 기반 시리즈는 모두 `SeriesConfig::render_type`으로 선언한다([시리즈 선언](CONFIG.md#data_config--시리즈-선언-형식)).
선·산점도·오차 막대·히스토그램·히트맵·등고선 외에 다음을 지원한다.

- **면 채움과 계단선**: 선의 `fill`은 기준선 또는 같은 x 컬럼을 쓰는 다른 시리즈까지 칠하고,
  `interpolation`은 `StepPre`·`StepPost`·`StepMid` 계단 조각을 그린다. 대시와 피킹도 그 경로를
  따른다. [설정](CONFIG.md#면-채움과-계단선)과 `area_step` 예제.
- **점 색·크기 매핑**: 산점도의 점을 값 컬럼으로 색상 막대를 거쳐 색칠하거나, 명시한 범위로
  크기를 정한다(버블 차트). [설정](CONFIG.md#점-색과-크기-매핑)과 `value_maps` 예제.
- **벡터장**: `DataRenderType::Vector`는 흩어진 기준점의 (u, v) 컬럼 또는 격자 위 행렬 두 개에서
  표본마다 화살표 하나를 픽셀 또는 데이터 스케일로 그리고, 색상 막대로 색칠할 수 있다.
  [설정](CONFIG.md#벡터장)과 `vector_field` 예제.
- **삼각 메시**: `DataRenderType::TriMesh`는 호스트가 준 삼각형 위에 색 채움과 등고선을
  그리고, 3D 차트에서는 상자 안의 표면으로 그린다. 정점 좌표와 값은 컬럼으로 올리고 삼각형은
  `Renderer::upsert_triangles(id, &TriangleSource { indices })`로 올린다(삼각형마다 정점
  번호 세 개, `Vec<u32>`). 렌더러는 삼각분할을 하지 않는다. [가이드](TRIMESH.md)와
  플레이그라운드의 `TriMesh`, `TriSurface` 장면.
- **분자**: `DataRenderType::Molecule`은 3D 차트의 상자 안에 원자를 구로, 호스트가 준 결합을
  원기둥으로 그린다. 표현은 ball-and-stick, spacefill, licorice이고 색은 원소, 체인, 잔기, 값,
  단색 중 하나를 쓴다. 원자 좌표와 원자 번호, 결합 인덱스 컬럼 두 개(`MoleculeBonds::new(from, to)`,
  각각 `Vec<u32>`)를 올린다. 렌더러는 결합을 추론하지 않는다. [가이드](MOLECULE.md)와
  `molecule_dna` 예제.
- **카툰**: `DataRenderType::Cartoon`은 3D 차트의 상자 안에 단백질과 핵산의 골격 추적선을 코일 튜브,
  나선 리본이나 원기둥, 가닥 화살표, 핵산 튜브로 그린다. 모양은 그리기마다 정점 셰이더가 추적선에서
  만든다. 잔기마다 추적 원자 좌표 하나와 호스트가 정한 2차 구조 코드(`SecondaryStructure::code`),
  선택적으로 체인 컬럼을 올린다. 염기와 리간드는 옆에 분자 시리즈로 그린다.
  [가이드](MOLECULE.md#cartoon)와 `cartoon_complex` 예제.
- **오버레이 축·서브플롯·주석**: 오버레이 레이어는 같은 플롯 위에 시리즈를 그린다. Y는 오른쪽의
  자기 축이나 부모의 축(`link_y`)을, X는 부모의 축이나 위쪽의 자기 축(`link_x`)을 따르므로, 다른
  격자나 다른 시계로 기록한 시리즈도 자기 X 축을 가진 채 같은 플롯에 겹칠 수 있다. 서브플롯은 차트
  여러 개를 연결 축·쌍둥이 축과 함께 격자로 배치하며, 주석 층은 기준선·구간·텍스트·화살표를
  더한다. 극좌표(레이더 포함)·원형 차트에는 값 축이 없으므로 비율 좌표로 둔 텍스트와 화살표만 그리고,
  기준선·구간과 데이터 좌표 항목은 `RenderWarning::AnnotationSkipped` 경고를 내고 건너뛴다.
  주석 층은 문서마다 하나이며 부모 차트 영역에 그린다. 서브플롯에는 따로 없다.
  [오버레이](INTERACTION.md#overlay-layers), [서브플롯](INTERACTION.md#subplots),
  [주석](INTERACTION.md#annotation-layer)과 `overlay_axes`·`subplots` 예제.

```bash
cargo run --locked -p figgy-renderer --example area_step -- target/area-step
cargo run --locked -p figgy-renderer --example value_maps -- target/value-maps
cargo run --locked -p figgy-renderer --example vector_field -- target/vector-field
cargo run --locked -p figgy-renderer --example overlay_axes -- target/overlay-axes
cargo run --locked -p figgy-renderer --example subplots -- target/subplots
```

### 단조 x 선

간격이 일정하고(`x = start + i × interval`) 빠르게 쌓이는 대용량 데이터(데이터 수집 장비의
흐름 등)는 `SeriesConfig::monotonic_line(id, group, channel)`로 묶음의 채널 하나를 M4
엔벌로프로 그린다. 픽셀 열마다 첫 샘플, 가장 낮은 샘플, 가장 높은 샘플, 마지막 샘플만
남기므로, 프레임 비용은 샘플 수가 아니라 플롯 너비와 채널 수로 정해진다.
샘플은 호스트가 가진다. 호출마다 `MonotonicSource`로 빌려주며(채널별 슬라이스는
`MonotonicSlices`, 간격을 둔 섞인 버퍼 하나는 `MonotonicInterleaved`, 원소 형식은 `f64`,
`f32`, `i32`, `i16`, `u16`, `u8`), 호출이 끝난 뒤에는 소스를 붙잡아 두지 않는다.

```rust,ignore
use renderer::{MonotonicGroupRef, MonotonicRange};
use renderer::layout::Side;
use renderer::{MonotonicAppend, MonotonicSlices, SeriesConfig};

let series = vec![
    SeriesConfig::monotonic_line("ch0", "daq", 0).label("channel 0"),
    SeriesConfig::monotonic_line("ch1", "daq", 1).label("channel 1"),
];
// 단조 시리즈가 있는 차트는 단조 차트이며 그 핸들로만 닿는다. 일반 차트 호출은 받지 않는다.
let id = renderer.register_monotonic_chart(chart.config().clone(), series)?;
// 소스가 샘플과 start, interval을 담는다. 전체 호출은 전체를 축약한다. `Autoscale`은 x 범위를
// 샘플에, y 축마다 그 축에 그려지는 모든 단조 시리즈(다른 묶음 포함)가 남긴 값에 맞추고,
// `X { min, max }`는 x 범위를 정한다.
let channels = [ch0.as_slice(), ch1.as_slice()];
let source = MonotonicSlices::new(0.0, 1e-3, &channels);
let mut daq = renderer.monotonic_chart(id)?;
daq.set_monotonic("daq", &source, MonotonicRange::Autoscale)?;
// 그다음에는 새 샘플만 넘긴다(추가는 전체 호출의 격자를 이어 간다). `sliding`은 창 길이를
// 유지하고 x 범위를 새 샘플만큼 옮긴다.
let fresh = [new0.as_slice(), new1.as_slice()];
daq.append_monotonic("daq", &MonotonicSlices::new(0.0, 1e-3, &fresh), MonotonicAppend::sliding())?;
// 확대는 새 범위로 하는 전체 호출이다.
daq.set_monotonic("daq", &source, MonotonicRange::X { min: 0.0, max: 2.0 })?;
// 크기 조정(차트 영역, 또는 데이터 영역 크기 조정이 제안한 플롯)과 배치 맞춤도 소스를 받는다.
let groups = [MonotonicGroupRef::new("daq", &source)];
daq.resize(new_chart_area, None, Some((width, height)), &groups)?;
daq.fit_layout(&groups)?;
// 나머지는 소스 없이 편집기로 문서를 고친다.
daq.edit_config(|config| {
    config.chart_title().visible = true;
    config.axis(Side::Left).title().visible = true;
})?;
```

x에서 픽셀로의 매핑(x 범위, 장치 픽셀 단위 플롯 너비, x 방향)을 옮기는 호출은 이 넷뿐이고
모두 소스를 받는다. 일반 차트 호출은 `ChartId`를 받는데 단조 차트는 이를 내주지 않으므로 단조
차트에 닿지 못한다. `register_chart`와 시리즈 호출은 단조 선 시리즈를 거부한다
(`RuleKind::MonotonicGeneralChart`). 단조 차트는 Feynman 시리즈를 거부한다
(`RuleKind::MonotonicFeynman`). 문서 편집기(`MonotonicConfig`)는 범례, 제목, 축 제목,
눈금, 눈금 라벨과 형식, 색, 주석, 선택, 꾸밈 요소 끌기를 고치며 x 범위, x 스케일, 플롯 영역을
쓰는 메서드는 없다. 이를 옮길 수정은 거부한다(`RuleKind::MonotonicMappingEdit`). 선 굵기는
일반 스타일 수정이다(`set_series`). 굵기가 장치 픽셀 약 120까지인 선은 가장자리를 정확히 그리고,
더 굵은 선은 플롯 가장자리에서 일부가 빠질 수 있다. 프레임과 피킹에는 소스가 필요 없다. `renderer.monotonic_chart_ref(id)?.needs_source()`는 묶음
데이터를 한 번도 받지 않은 시리즈를 알려 준다. `prepare_monotonic`은
`MonotonicChartDrawItem`을 그리고, 내보내기는
`ExportSource::Monotonic { chart: id, monotonic: &groups }`를 받는다(화면 배율이면 `&[]`).
피킹 결과는 남긴 점의 논리 샘플 번호다. 로그·확률·끊긴 x 축은 거부한다.
[MONOTONIC.md](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md)를 참고한다.

### 박스플롯

`DataRenderType::BoxPlot` 시리즈는 범주형 축 위에 미리 집계한 사분위수·중앙값·수염·평균·이상치를
상자 통계 레코드와 이상치 가변 길이 컬럼에서 읽어 그린다.
무광·새틴 금속 질감, 개별 스타일, 그룹 배치, 가로·세로 방향을 지원한다.
노치는 입력받은 중앙값 신뢰구간으로 그린다. 예전 `BoxPlotChart` 문서는 `Config::from_boxplot`으로 연다.
[사용법](BOXPLOT.md)을 참고하거나 `cargo run -p figgy-renderer --example boxplot_gallery`로 예제를 실행한다.
선택과 제목·축·라벨·범례 편집은 직교 좌표 차트와 같다([공통 선택·이동 API](INTERACTION.md)).

### 레이더 차트

레이더 차트는 각도 축이 범주형인 극좌표 차트다. 범주마다 스포크 하나, 숫자 반지름 축 하나를
공유하며, `DataRenderType::Radar` 시리즈는 채움과 꼭짓점 마커를 갖춘 닫힌 외곽선으로 그린다. 고리는
다각형(거미줄, `PolarOptions.grid_shape`) 또는 원으로 그린다. 범주·시리즈마다 값 하나를 호스트가
컬럼으로 넣으며 스포크별 정규화는 계산하지 않는다. 예전 `RadarChart` 문서는 `Config::from_radar`로 연다.
[사용법](RADAR.md)을 참고하거나
`cargo run -p figgy-renderer --example radar_gallery -- target/radar-gallery`로 예제를 실행한다.
선택과 제목·축·라벨·범례 편집은 극좌표 차트와 같다([공통 선택·이동 API](INTERACTION.md)).

### 극좌표 플롯

극좌표 플롯은 `config.set_polar(Some(PolarOptions::new()))`를 켠 직교 차트다. 직교 차트와 같은
선·산점도·면 시리즈, 컬럼 풀, 피킹, 내보내기를 그대로 쓰고 좌표만 (각도, 반지름)으로 바꿔 그린다.
`bottom_x`가 각도 축, `left_y`가 반지름 축이다. `set_y_range`는 반지름 범위를 정한다. 원은 항상
`zero_angle_degrees`에서 시작하는 한 바퀴(360° 또는 2π)이므로 `set_x_range`는 그릴 각도
눈금·스포크·라벨만 정한다. 격자는 고리와 스포크로, 각도 축은 바깥 고리로 그린다. 반지름 축은 중심에서 뻗은 반직선에 눈금 라벨을 붙여 그리며, 드래그하면 중심을 기준으로
돌아간다. 각도 단위는 도 또는 라디안, 원은 구멍이 있는 섹터일 수 있고, 세그먼트는 현 또는 호다.
극좌표 형태가 없는 시리즈(히스토그램·히트맵·등고선·오차 막대·벡터), 오버레이 레이어,
`PolarInterpolation::Arc`에서의 계단선, 스트리밍 소스는 명시적 오류로 거부한다.
[사용법](POLAR.md)을 참고하거나
`cargo run -p figgy-renderer --example polar_plot -- target/polar-plot`로 예제 PNG를 만든다.

### 범주형 막대

범주형 막대는 직교 좌표 `Renderer`가 범주형 축 위에 그리는 `DataRenderType::CategoryBars` 시리즈다.
가로·세로 묶음, 누적, 100% 누적은 `Config.bar_groups`로 정하고, 위치와 값은 `ColumnSource`로 올린
컬럼에서 읽으며, 스트리밍 소스는 거부한다. 막대별 색·재질·둥근 모서리·외곽선은 시리즈에 막대별로
덮어쓰는 값이고, 막대 하나는 히스토그램 구간처럼 선택한다. 렌더러의 맞춤은 누적 묶음을 GPU로 잰
실제 누적값 중 가장 높은 것까지 맞춘다. 브라우저의 동기 맞춤은 컬럼 통계에서 얻은 더 넓은 경계를 쓴다
([자세히](API.md#entry-points-and-input-contracts)). 예전 `CategoricalChart` 문서는
`Config::from_categorical`로 연다.
[API 사용법](CATEGORICAL.md#한국어-사용법)을 참고하거나
`cargo run -p figgy-renderer --example categorical_gallery -- target/categorical-gallery`로 예제 PNG를 만든다.

### 채우기 무늬

`CategoryBarStyle::pattern`, `BoxPlotStyle::pattern`, `RadialStyle::pattern`은 막대, 범위 막대, 박스,
조각의 채우기 위에 `FillPattern`을 그린다. 무늬는 외곽선 아래, 재질 위에 놓인다
([#790](https://github.com/shim9610/figgy/issues/790)). 예:
`FillPattern::new(FillPatternKind::DiagonalCross).with_spacing(6.0)`. 종류는 `Diagonal`, `AntiDiagonal`,
`Horizontal`, `Vertical`, `Cross`, `DiagonalCross`, `Dots`이다. `spacing`(2~64)과 `line_width`(0.25부터
간격까지, 점이면 지름)는 논리 픽셀 단위라서 2배, 3배 내보내기도 1배와 같은 무늬를 그린다.
`with_color(Some(c))`를 주면 선을 `c`로 그린다. 색이 없으면 채우기를 어둡게 하고, 휘도 0.2보다 어두운
채우기는 밝게 한다. 막대별 덮어쓰기 스타일은 자기 무늬를 가진다. 무늬는 겉모습일 뿐이라 선택, 범위, 라벨을
옮기지 않는다. `series_symbol_segments`로 만든 범례 견본은 시리즈의 무늬를 견본 폭에 세 주기가 들어가게
줄여 그린다(`RichSegment::swatch_pattern`). 시리즈에 무늬를 넣기 전에 만든 범례는
`Config::legend_warnings`가 알려 주고, `update_legend_symbols_preserving_text`로 새로 고친다.
`VectorData::Marks`로 내보내면 무늬가 있는 채우기는 SVG `<pattern>`이나 PDF 타일링
패턴으로 쓰고, 무늬와 색이 다를 때마다 하나씩 만든다. `Material::Hatch`는 그대로다.

`ViolinStyle::pattern`은 바이올린 반쪽의 채우기 위에 같은 무늬를 그리고, 박스 덮어쓰기의 바이올린 스타일은
한 범주의 무늬를 바꾸거나 지운다. `DataLineStyleConfig::fill_pattern`은 선 아래 면 채움(기준선까지, 또는 두
시리즈 사이)에 무늬를 그리며 선은 그 위에 놓인다([#901](https://github.com/shim9610/figgy/issues/901)).
반투명 채움은 무늬 아래에서도 알파를 유지한다. 범례의 박스 견본은 바이올린 무늬를, 선 항목은 채움 띠 위의
무늬를 보여 준다. 스트리밍 시리즈는 `fill_pattern`을 거부한다(`RuleKind::StreamedFillPattern`).
`BoxPlotStyle::median_line_style`은 중앙값 선에 `LineStylePreset`(`Dash`, `DashDot` 등)을 준다. 점선 간격은
내보내기 배율을 따르고 중앙값 선의 낮은 끝에서 시작하며, SVG와 PDF에는 점선 스트로크로 쓴다. 기본값
`Solid`는 이전과 같이 그린다.

외곽선이 있는 막대, 범위 막대, 박스의 견본은 정사각형 안쪽에 외곽선도 그린다(`RichSegment::swatch_outline`,
[#825](https://github.com/shim9610/figgy/issues/825)). 폭은 시리즈 외곽선 폭을 범례 기준 글자 크기의 em으로
바꾼 값이다. 범례를 비롯한 모든 서식 텍스트는 `RichText::line_height_em`(글자 크기의 0.8~4배)으로 줄 사이를
정한다. 잉크가 더 큰 줄도 이웃 줄과 겹치지 않으며, `None`이면 예전 간격 그대로다. 원형 차트도 범례를 가진다
(`RadialChart::legend`). `radial_legend_content(&chart)`는 그려지는 바깥 고리 조각마다 색, 무늬, 외곽선을 담은
항목을 하나씩 만든다. 범례는 제목 아래 캔버스 모서리에 놓이고, 제목처럼 선택하고 끌 수 있으며, 위치는
`decorations`(`DecorationId::Legend`)에 남으므로 범례 자체의 오프셋은 0이다.

### 원형 차트

`Renderer`의 원형 차트(`register_radial_chart`로 등록하고 `radial_chart(id)`로 다룬다)는
파이·도넛 차트와, 한 조각을 옆의 작은 원으로 펼치는 분할 원(pie-of-pie)을 그린다. 무광·세라믹·새틴 금속·툰 등의 재질, 둥근 모서리, 외곽선, 호버·선택을 지원한다.
조각별 색·스타일·표기 내용은 `RadialChart` 모델에서 직접 편집한다. 직교 좌표 차트와 같은
`Renderer`가 호스트의 wgpu 장치에서 그리며, 컬럼 풀이나 컬럼 스트림은 쓰지 않는다.
[네이티브 편집기](https://github.com/shim9610/figgy/blob/master/examples/egui/examples/radial_editor.rs)는
저장소 루트에서 `cargo run --locked --manifest-path examples/egui/Cargo.toml --example radial_editor`로 실행한다.
[사용법과 예제](RADIAL.md#한국어-사용법)에서 [옵션 기본값과 범위](RADIAL.md#스타일-옵션-기본값과-범위),
[조각별 편집과 상속](RADIAL.md#모델-편집과-선택), 프레임 수명과 내보내기를 포함한
[호스트 갱신 순서](RADIAL.md#호스트의-갱신-순서)를 확인할 수 있다.

### 생물학·유전체 차트

유전체 좌표축, 계통수·덴드로그램, 플롯 옆에 붙는 트랙, 타일 행렬, 리본과 생키·코드 도표,
다각형·피시·간선 시리즈, 다채널 형광 이미지, 연결·올가미·상자 선택은 같은 `Renderer`의
부품이다(0.20). 점마다의 데이터는 `ColumnSource`로 들어오며, 일반 컬럼이 아닌 데이터는
전용 컬럼 종류로 등록한다(`upsert_tree`, `upsert_flow`, `upsert_fish`, `upsert_ragged`,
`upsert_row_set`). 값은 모두 호스트가 계산하고 렌더러는 놓고 칠하기만 한다. 이 부품 위에서
`renderer::bio`의 빌더가 등록한 컬럼 id로 자주 쓰는 생물학 차트를 한 번에 만든다.
부품별 설명과 Cargo 기능, 예제, 빌더 목록은 [바이오 안내서](BIO.md#한국어-사용법)에 있다.

<a id="png-export-메모리-only--저장은-caller"></a>

### 창 없는 렌더러와 형식별 저장

`helpers` 기능을 쓰면 창 없는 렌더러를 한 번의 호출로 만들고, 파일 이름이 가리키는 형식으로
내보내 저장하는 것도 한 번의 호출로 끝난다. 단계는 그대로 드러난다. 만들기, 올리기, 문서 정하기,
저장하기 순서다.

```rust
use renderer::{Chart, ExportOptions, ExportSource, HeadlessOptions, Renderer, SeriesConfig};

let mut renderer = Renderer::headless_blocking(HeadlessOptions::new())?; // 인스턴스, 어댑터, 장치, 파이프라인
renderer.add_column("x", &xs)?;                          // Vec<f64>나 슬라이스를 감싸지 않고 넘긴다
renderer.add_column("y", &ys)?;
let series = [SeriesConfig::line("sine", "x", "y").label("sin x")];
let mut chart = Chart::sized(960, 600).with_title("A sine wave").with_legend_from(&series);
chart.fit_layout();                                       // 여백을 라벨에 맞춘다
let source = ExportSource::Chart { chart: &chart, series: &series };
renderer.save_blocking(source, ExportOptions::document(2.0), "sine.png")?;  // .svg, .pdf도 된다
```

- `Renderer::headless_blocking(options)`(네이티브)과 `Renderer::headless(options).await`(브라우저 포함)은
  `WGPU_BACKEND`를 따른다. `HeadlessOptions`로 처음 컬럼 풀 크기(기본 16 MiB)와 전력 선호를
  정한다.
- `ExportFormat`은 `Png`, `Svg`, `Pdf`다. `ExportFormat::from_path`는 확장자를 대소문자 구분 없이
  읽는다. `export_bytes`(비동기)와 `export_bytes_blocking`은 바이트를 돌려준다. `save_blocking`은
  확장자로 형식을 고르고 `save_as_blocking`은 형식을 직접 받는다. 모두 아래의 내보내기 함수를 그대로
  부르므로 파일 내용은 그 내보내기 결과와 같다.
- 저장이 실패하면 `FiggyError`를 돌려준다. 내보내기 자체의 오류, 형식을 알 수 없는 확장자
  (`UnknownExportFormat`), 파일 쓰기 오류(`WriteFailed`) 중 하나다. `RasterImage::save_png`는
  같은 세 경우를 `SaveError`로 돌려준다.
- 원형 차트 핸들(`renderer.radial_chart(id)?`)에도 같은 `export_bytes`, `export_bytes_blocking`,
  `save_blocking`, `save_as_blocking`이 있고, 크기를 받아 렌더러가 저장한 문서를 내보낸다. 저장 실패도 `FiggyError`다.
- `Chart::sized(width, height)`는 기본 모양에 그 크기의 차트 영역을 준 차트다.
  `with_legend_from(&series)`는 라벨이 있는 시리즈마다 그 시리즈의 기호로 범례 항목을 하나씩 더하고,
  `fit_layout()`은 축 띠와 여백을 라벨과 제목에 맞춘다(`layout::auto_layout`).
- 헤드리스 렌더러도 원형 차트를 그린다(`register_radial_chart`).
  `RadialChart::with_title(text)`는 차트 자체의 글꼴과 라벨 색으로 제목을 주고,
  `RasterImage::save_png(path)`는 `export_rgba`로 받은 이미지를 PNG 파일로 쓴다. 저장하기 전에
  픽셀을 검사하려는 호스트가 쓴다.
- 차트 영역의 위치, 오버레이, 주석, 서브플롯은 [차트 부품](#차트-부품)에 정리했다.

### 테마

테마(`renderer::theme`, `helpers` 기능)는 차트 전체의 모양을 문서에 한 번 써 넣는다. 문서에
이름으로 저장되는 것이 아니라 값이다. 적용하고 나면 문서에는 평범한 값만 남고, 문서가 계속 하나뿐인
원본(SSOT)으로 남는다.

차트를 꾸미는 방법은 **테마 계열**이다. 이름 하나로 어떤 차트든, 서브플롯마다 종류가 다른
대시보드도 한 번의 호출로 꾸민다.

```rust
use renderer::{Chart, Color, SeriesConfig};

let mut series = [SeriesConfig::line("sine", "x", "y").label("sin x")];
let mut chart = Chart::sized(960, 600).with_title("A sine wave").with_legend_from(&series);
chart.apply_theme("midnight", &mut series)?;  // 맞춘 레이아웃이면 다시 맞춘다

// 그 밖의 모양은 직접 만든 테마다. 여기서는 구성원의 색 하나를 바꾼다.
let mut theme = chart.theme("midnight", &series)?;
theme.series.palette[0] = Color::from_rgb8(255, 120, 0);
chart.apply_custom_theme(&theme, &mut series)?;
```

- **계열.** 계열(`ThemeFamily`)은 여섯 가지이고, 각 계열은 19개 차트 종류와 원형 차트에 구성원
  테마를 하나씩 둔다. 구성원은 모두 `DrawStyle::Precise`로 그린다.

  | 계열 | 모양 |
  |---|---|
  | `gallery`(`Gallery`) | 흰 종이, 남색 글자, 슬레이트색 틀, 옅은 격자. 갤러리의 모양 |
  | `cool-slate`(`CoolSlate`) | 밝은 대시보드. 차가운 흰색 바탕에 슬레이트색 글자 |
  | `midnight`(`Midnight`) | 어두운 화면. 짙은 남색 바탕에 옅은 글자 |
  | `warm-paper`(`WarmPaper`) | 따뜻한 크림색 종이와 갈색 글자. 보고서와 인쇄용 |
  | `dashboard`(`Dashboard`) | 밝은 운영 대시보드. 흰색에 가까운 회색 바탕 위 흰 패널, 가늘고 선명한 선, 옅은 격자, 작은 제목, 상승은 초록·하락은 빨강, 글자는 Figgy Dashboard Sans |
  | `dashboard-dark`(`DashboardDark`) | 어두운 운영 대시보드. 검은색에 가까운 바탕보다 한 단계 밝은 패널, 밝은 글자. 나머지는 `dashboard`와 같다 |

  두 대시보드 계열은 모든 색을 바탕색에서 끌어낸다. 패널, 글자, 보조 글자, 격자, 그리고 선명한 색상
  (파랑, 초록, 주황, 보라, 빨강, 청록, 분홍, 노랑) 팔레트다. 팔레트의 각 색은 패널 대비 3:1이 될 때까지 밝기를 옮긴다.
  `Theme::dashboard_on(background, kind)`와 `RadialTheme::dashboard_on(background)`는 아무 바탕색에서나 같은 모양을 만든다.
  중립적인 바탕색에 맞춰 다듬었고, 채도가 높은 바탕색에서는 읽을 수는 있지만 다듬어진 결과는 아니다.

  두 `dashboard` 계열은 서체를 지정한다(`ChromeTheme::typeface`, `Typeface::dashboard_sans()`).
  제목은 SemiBold, 소제목은 Medium, 나머지 글자와 눈금 레이블은 Regular로 그린다.
  이 글꼴은 선택 Cargo 기능 `font-dashboard`로 들어가며 기본값은 꺼져 있다.
  기능을 켜지 않으면 해당 글자는 기본 글꼴로 그린다([글꼴](API.md#fonts)). 다른 계열은 서체를 지정하지 않는다.

  `ThemeFamily::NAMES`(와 `chart.theme_names()`)는 이름 목록이고, `ThemeFamily::named(name)`은
  계열이나 `None`을, `ThemeFamily::parse(name)`은 계열이나 `ThemeError::UnknownName`을 돌려준다.
  `ThemeFamily::theme(kind)`와 `ThemeFamily::radial()`은 구성원을 돌려준다.
- **이름으로 적용하기.** `Chart::apply_theme(name, &mut series)`는 문서 전체를,
  `Chart::apply_theme_to(name, &mut series, scope)`는 `scope`(`ThemeScope`: 기본 차트, 서브플롯,
  또는 둘 다)가 고른 차트를 꾸민다.
  꾸미는 차트, 즉 기본 차트와 각 서브플롯은 `ChartKind::of`로 읽은 자기 종류의 구성원을 받는다.
  아직 시리즈를 그리지 않는 차트는 선 차트 구성원을 받는다. `Config`에 바로 적용할 때는
  `Theme::apply_named(name, &mut config, &mut series, scope)`를 쓰며, 레이아웃은 호스트에게 맡긴다.
- **직접 만든 테마.** 그 밖의 모양은 모두 한 종류에 속한 `Theme` 값이고, 보통 구성원의 필드를
  바꿔서 만든다. `chart.theme(name, &series)`는 기본 차트가 받는 구성원을,
  `chart.subplot_theme(i, name, &series)`는 서브플롯 `i`가 받는 구성원을 돌려주고(아무 차트에나
  쓰려면 `Theme::for_chart`), `chart.chart_kind(&series)`는 기본 차트의 종류를 알려 준다.
  `Chart::apply_custom_theme(&theme, &mut series)`는 직접 만든 테마를 그 종류의 차트에
  적용한다(`Theme::apply_to_its_kind`). 기본 차트와 서브플롯 가운데 `theme.kind`인 것과 아직
  시리즈가 없는 것에 적용하고, 다른 종류의 차트는 그대로 둔다.
  `Chart::apply_custom_theme_to(&theme, &mut series, scope)`는 `scope`가 고른 차트에 적용하며, 그
  차트가 모두 테마의 종류여야 한다. 테마의 모든 필드가 공개되어 있으므로
  `theme.chrome.title_size = 30.0`처럼 값을 바꾸거나 `theme.series.palette`나
  `theme.chrome.draw_style`을 바꾼다. `Theme::default()`는 선 차트의 문서 기본 모양이며, 다른
  종류에는 `kind`를 바꾼다.
- **종류.** `ChartKind::of(&config, &series, layer)`는 기본 차트나 서브플롯의 종류를 좌표계와 축,
  그 차트와 오버레이에 그려지는 시리즈에서 읽는다. 아직 시리즈를 그리지 않는 차트는 종류가
  없다(`None`). 좌표계가 먼저 정한다. 3D 뷰는 `Surface3d`이고, 이어서 `Ternary`, `Parallel`이며,
  극좌표에서는 레이더 시리즈를 그리면 `Radar`, 아니면 `Polar`다. 직교 좌표 차트에 여러 시리즈
  계열이 섞이면 다음 순서에서 가장 앞선 것이 종류가 된다. `Feynman`, `EnergyLevels`,
  `Probability`(확률 축), `VectorField`, `TriMesh`, `Field`, `RangeBars`, `Distribution`,
  `CategoryBars`, `Histogram`, `Stem`, `ErrorBars` 순이고, 그다음은 선을 그리는 x-y 시리즈가 없으면
  `Scatter`, 있으면 `Line`이다. 그래서 이동 평균선이 있는 캔들 차트는 범위 막대이고, 풍속 필드
  위의 바람 화살표는 벡터 필드다. `ChartKind::name()`은 오류 메시지와 브라우저 API에 쓰이는 종류
  이름이다.
- **거부.** 적용 호출은 `Result<(), ThemeError>`를 돌려준다. 범위 안의 차트를 모두 검사한 뒤에야
  쓰기 시작하므로, 거부되면 차트도 시리즈도 바뀌지 않는다.
  - `ThemeError::UnknownName { name, names }`: 계열 이름이 아니다. `names`는 `ThemeFamily::NAMES`다.
  - `ThemeError::WrongKind { theme, chart, layer }`: `theme` 종류용으로 만든 테마를 범위 안의
    `chart` 종류 차트(`layer`)에 적용했다. 그 차트를 범위에서 빼거나(`ThemeScope::Subplots`는
    기본 차트를 빼고, `Base`나 그 서브플롯이 없는 인덱스 목록은 서브플롯을 뺀다), 다른 종류를
    건너뛰는 `apply_custom_theme`을 쓰거나, 계열을 쓴다. 오류 문장이 쓸 범위를 알려 준다.
  - `ThemeError::UnsupportedDrawStyle { series_id }`: 직접 만든 테마의 그리기 스타일이 범위 안의
    시리즈를 그리지 못한다(`renderer::draw_style_supports`). 그대로 두면 렌더러가 그 시리즈를 빼고
    그린다. Constellation은 선을 마커와 함께일 때만 그린다. `DrawStyle::Precise`인 테마는 모든
    시리즈를 그리며, 계열 구성원은 모두 이 스타일이다.
  - `ThemeError::SubplotIndex(SubplotIndexError { index, count, .. })`: `ThemeScope::Subplots`, `ThemeScope::BaseAnd`나
    `subplot_theme`이 차트의 서브플롯 수(`count`)를 넘는 서브플롯을 가리킨다.

  모든 메시지는 다음에 할 일을 알려 준다. `Config`에 바로 쓰는
  `theme.apply(&mut config, &mut series, scope)`는 `apply_custom_theme_to`처럼 거부하되 그리기
  스타일은 검사하지 않는다. 그 검사는 렌더러가 한다(`renderer::check_theme_draw_style`).
- **테마가 쓰는 것.** 크롬(`ChromeTheme`)을 쓴다. 차트와 플롯 배경, 그리기 스타일, 축
  틀(`AxisPreset`, 눈금 없는 틀은 `ticks: false`), 축·눈금 라벨·제목·범례의 색과 글꼴과 크기,
  격자, 범례 상자와 안쪽 여백, 색상 막대(`ColorBarTheme`: 테두리, 두께, 길이, 간격, 눈금, 글자
  크기), 선택 강조가 여기에 든다. 시리즈는 `SeriesTheme`에서 자기 계열의 부분을 받는다. 먼저
  `palette`의 색을 받고(시리즈 `i`는 `palette[i % len]`, 빈 팔레트는 모든 색을 그대로 둔다),
  이어서 `lines`, `bars`, `boxes`, `fields`, `vectors`, `radar`, `range_bars`, `ternary`,
  `parallel`, `surfaces`, `energy_levels`, `feynman` 가운데 해당하는 부분을 받는다. 에너지 준위
  차트와 파인만 도형은 자기 축 틀(`Grotrian`, `Hidden`)을 받는다. `Grotrian` 틀은 에너지 축만
  그리고, 항 열은 값 테두리 없이 이름만 단다(#357). 범례 기호는 바뀐 시리즈 모양을 따른다.
- **그대로 두는 것.** 축 범위, 스케일, 눈금 간격, 라벨 형식, 범주, 축 끊김, 차트 영역, 모든
  오프셋, 모든 텍스트 내용, 주석 레이어, 오버레이와 서브플롯 구조, 시리즈 id·컬럼·라벨, 선택
  자체는 그대로 둔다. 부분의 `Option` 필드가 `None`이면(채움 불투명도, 범위 막대의 `up` 색, 라벨
  모양 등) 시리즈마다 가진 값을 유지한다.
- **범주별 색.** `bars.color_by_category`나 `boxes.color_by_category`가 켜져 있으면, 범주 막대
  시리즈를 정확히 하나 그리는 차트나 상자 그림 시리즈를 정확히 하나 그리는 차트는 범주마다
  팔레트 색을 하나씩 받는다. 읽는 순서(왼쪽에서 오른쪽, 가로 막대는 위에서 아래)를 따르며,
  시리즈의 범주별 재정의로 쓰인다.
- **등고선 음영.** `fields.contour_shade: Some(factor)`는 등고선 준위마다 색상 맵에서 그 준위의
  색에 `factor`를 곱한 색을 입힌다(1보다 작으면 더 어둡다). 준위가 맵의 어디에 놓이는지는 색상
  막대가 정하므로 색상 막대가 있는 차트에만 쓴다. 테마를 적용하기 전에 색상 막대를 먼저 넣는다.
  `style_series`만으로는 등고선의 준위별 색이 바뀌지 않는다.
- **오버레이와 서브플롯.** 오버레이는 차트와 함께 테마를 받는다. 오버레이 자기 축도 데이터 축이라
  차트의 아래·왼쪽 축과 같은 틀을 받는다. 꾸밀 차트는 `ThemeScope`로 고른다. `All`(기본 차트와
  모든 서브플롯), `Base`(기본 차트만), `Subplots(&[인덱스])`(기본 차트 없이 그 서브플롯만),
  `BaseAnd(&[인덱스])`(기본 차트와 그 서브플롯) 중 하나다. 범위 안의 서브플롯은 자기 오버레이와 함께
  테마를 받고, 범위 밖 차트에 그려지는 시리즈는 모양을 유지한다. `chart.apply_custom_theme_to(&theme,
  &mut series, ThemeScope::Subplots(&[0]))`은 기본 차트의 종류와 관계없이 삽입 차트만 꾸민다.
- **부분만 적용하기.** `Chart`의 호출은 맞춘 레이아웃을 바뀐 글자 크기에 맞춰 다시 맞춘다. 끌어 옮겼거나
  저장된 대로 그리는 `Fixed` 레이아웃은 다른 편집과 마찬가지로 그대로 둔다.
  `theme.apply_chrome(&mut config, &series, scope)`는 크롬만 쓴다(범례 기호는 `series`를 따르며,
  아직 시리즈가 없는 차트에는 `&[]`를 넘긴다). `theme.style_series(&mut series, index)`는 시리즈
  하나를 차트의 `index`번째 시리즈로 꾸민다.
- **테마 값을 JSON으로.** `serde` 기능을 켜면 테마와 그 부분이 직렬화된다(종류는 `"line"`,
  `"surface-3d"` 같은 이름으로). 테마를 JSON으로 보관하거나 고치는 호스트를 위한 것이다. 모든
  필드에 기본값이 있어서 빠진 필드는 문서 기본 모양의 값을 읽으므로, 필드가 늘기 전에 저장한
  테마도 읽힌다. 테마는 문서 형식에 속하지 않는다.
- **서브플롯 글자.** `chart.subplot_text_scale(i)`는 서브플롯 `i`의 글자가 셀을 따르는 방식을
  읽고(`Some(SubplotTextScale::Auto | Fixed)`, 서브플롯 범위를 넘으면 `None`),
  `chart.set_subplot_text_scale(i, mode)`는 그 방식을 정하며(범위를 넘으면
  `SubplotIndexError { index, count, .. }`), `chart.subplot_text_factor(i)`는 지금 그리는 배율을
  돌려준다. 이름은 브라우저 메서드와 같다.
- **팔레트 프리셋.** `theme.with_palette(cycle)`(와 `RadialTheme::with_palette`)는 테마의 팔레트를
  프리셋으로 바꾼다. 계열의 팔레트는 8색 이상이다. 더 적은 색으로 설계된 구성원은 그 색을 앞에 두고
  공개 프리셋(gallery: `Balanced`, `Dark2`, cool slate: `Tableau10`, `Dark2`, midnight: `Set2`,
  `Plotly`, warm paper: `Dark2`, `Tableau10`)에서 이미 있는 색과 가깝지 않은 색을 뒤에 채운다. 그래서
  시리즈, 범위 막대 상태, 삼각 영역이 여덟 개까지인 차트에서는 색이 반복되지 않는다(#357). 프리셋 목록과
  출처, 라이선스는 영문 절의 [Palette presets](#palette-presets)에 있다.
- **원형 차트.** 원형 차트는 모델이 따로 있고 테마 값도 따로 있다(`RadialTheme`).
  `radial_chart.apply_theme(name)`은 계열의 원형 구성원(`ThemeFamily::radial()`)을 적용하고, 그
  밖의 이름은 `ThemeError::UnknownName`으로 거부한다. `theme.apply(&mut radial_chart)`는
  `RadialTheme` 값, 즉 필드를 고친 구성원이나 문서 기본 모양인 `RadialTheme::default()`를 적용한다.
  원형 테마는 배경, 라벨 색과 크기, 제목 크기, 재질, 시점(기울기와 깊이), 조각 모양(베벨, 간격,
  모서리), 외곽선을 쓰고, 최상위 조각에는 팔레트를, 그 아래 조각(선버스트의 바깥 고리, 분리된
  조각의 상세 차트)에는 `child_tint`를 쓴다. 값, 라벨, 조각 구조, 종류(파이나 도넛, 구멍 크기),
  조명, 호버 반응, 글꼴, 조각이 따로 가진 스타일은 그대로 둔다. 선버스트는 평평하게 그리므로
  기울어진 테마를 적용해도 위에서 본 시점을 유지한다. 자기 색이 없는 안쪽 라벨은 어두운 조각
  위에서 흰색을, 밝은 조각 위에서 테마의 라벨 색을 받는다. 그 라벨 색도 밝으면 검은색을 받는다.
- **갤러리의 모양.** 갤러리 그림마다 쓴 테마는 [갤러리 페이지](https://github.com/shim9610/figgy/blob/master/crates/renderer/gallery/lines.md)에 적었다. 계열이거나,
  예제가 [examples/support/looks.rs](https://github.com/shim9610/figgy/blob/master/crates/renderer/examples/support/looks.rs)에서 만든 직접 만든 테마다.
- 같은 테마를 두 번 적용해도 더 바뀌는 것은 없다.

### PNG 내보내기

```rust
let bytes = renderer
    .export_png(renderer::ExportSource::chart(&chart, &series_configs), renderer::ExportOptions::panel(scale))
    .await?;
std::fs::write("/tmp/out.png", &bytes)?;          // 클립보드나 네트워크로 보내도 된다.

// RGBA만 필요하면:
let img = renderer
    .export_rgba(renderer::ExportSource::chart(&chart, &series_configs), renderer::ExportOptions::panel(scale))
    .await?;
// img.width, img.height, img.rgba (straight alpha, 길이 = w * h * 4)
```

네이티브 호스트는 같은 인자로 `export_png_blocking`과 `export_rgba_blocking`도 호출할 수 있다.
렌더러는 내보낸 뒤 내보내기 파이프라인을 보관하므로, 같은 셰이더 세트와 샘플 수의 다음 내보내기는
아무것도 컴파일하지 않는다. `prepare_export(source, options)`(단계로는 `begin_prepare_export`)는
그리지 않고 이 파이프라인을 미리 컴파일해 보관한다. 내보내기 대화상자가 열려 있는 동안 부르면 좋다.
`release_export_pipelines()`는 보관한 파이프라인을 놓는다(#795).
파일 저장은 호출자가 담당한다.
예제의 `series_configs`는 그릴 `SeriesConfig` 슬라이스이고(앞의 초기화 예제라면
`std::slice::from_ref(&cfg)`), `scale`은 `2.0` 같은 출력 배율이다. 결과 이미지는 차트 영역에
`scale`을 곱한 크기이며 배경은 완전히 투명하다. 배경색을 넣으려면
`ExportOptions::panel(scale).with_clear(Color::WHITE)`를 넘긴다.
패널 내보내기(`ExportOptions::panel`, `ExportScope::Panel`)는 기본 차트 영역만 그린다. `overlays`나
`subplots`가 있는 차트에 `ExportOptions::document(scale)`를 주면 레이어와 서브플롯을 이미지 한 장에
모두 그린다. 이 이미지는 모든 차트 영역을 합친 크기다.
`scale`의 최솟값은 `renderer::MIN_EXPORT_SCALE`(0.25)이고 NaN이나 0 이하의 값은 0.25로 바꾼다. 상한은 없다. 배율을 적용한 이미지가 장치의 텍스처 크기 한도(`max_texture_dimension_2d`, 보통 한 변 8192 또는 16384픽셀) 안에 들어와야 하며, 넘으면 메모리를 잡기 전에 `FiggyError::GpuResourceLimit` 오류를 돌려준다. DPI에서 배율을 구하려면 표준값 96 DPI를 기준으로 계산하는 `renderer::dpi_to_scale(dpi)`를 사용한다.

폰트, 선, 여백, 격자, 범례의 픽셀 크기가 모두 같은 비율로 바뀌므로 화면과 같은 배치를 더 높은 해상도로 얻는다. 1.0보다 작은 배율은 해상도를 낮춘다.

### SVG와 PDF 내보내기

```rust
let svg: String = renderer
    .export_svg(renderer::ExportSource::chart(&chart, &series_configs), renderer::ExportOptions::document(scale))
    .await?;
let pdf: Vec<u8> = renderer
    .export_pdf(renderer::ExportSource::chart(&chart, &series_configs), renderer::ExportOptions::document(scale))
    .await?;
std::fs::write("/tmp/out.svg", svg)?;
std::fs::write("/tmp/out.pdf", pdf)?;
```

두 문서에는 같은 인자로 `export_png`를 호출했을 때와 같은 그림이 담긴다([#48](https://github.com/shim9610/figgy/issues/48)).
장식 요소는 PNG를 그릴 때와 같은 배치에서 벡터로 기록한다. 축, 눈금, 눈금 라벨, 격자, 극좌표의 원과 방사선, 축 제목과 차트 제목, 범례, 색상 막대의 테두리·축·라벨, 주석 층이 여기에 해당한다. 글자는 글리프 윤곽선으로 기록하므로 글꼴을 포함하지 않으며, 글자를 선택하거나 검색할 수 없다.
데이터 층(채움, 선, 마커, 막대, 필드, 등고선, 벡터, 선택 강조, 값 라벨)은 `scale`배 해상도의 이미지로 넣으며, 이미지의 픽셀은 PNG 출력의 픽셀과 같다. 차트와 그 오버레이가 이미지 한 장이고, 서브플롯마다 한 장씩 더해진다. 에너지 준위 도표처럼 설정만으로 정의되는 시리즈도 PNG와 같은 배치로 벡터로 기록한다([#234](https://github.com/shim9610/figgy/issues/234)). 이 시리즈는 아래쪽의 다른 데이터와 위쪽 값 라벨 사이에 놓이므로, 이런 시리즈가 있는 차트나 서브플롯은 아래 데이터 이미지, 시리즈, 라벨 이미지 순으로 기록한다. 다른 시리즈가 하나도 없는 이미지는 넣지 않는다. 색상 막대의 색 띠와 Milkyway 배경도 이미지로 넣으며, Milkyway의 발광 효과는 그리지 않는다. PNG 출력과 마찬가지로 선택 상자는 그리지 않는다.

SVG의 `viewBox`는 실제 픽셀 단위이고 `width`·`height`는 PDF 페이지처럼 논리 크기를 포인트로 나타낸다(1 px = 0.75 pt). 따라서 2배 출력은 페이지 크기가 같고 이미지 해상도만 두 배가 된다. `scale`은 PNG 출력과 같은 범위로 제한한다. `ExportOptions::with_clear`로 정한 배경색은 맨 아래에 사각형으로 그린다. 두 출력은 문서 전체를 받으며 `ExportOptions::panel`은 `FiggyError::InvalidConfig`로 거부한다. 출력 함수는 모두 비동기이고, 네이티브 호스트는 `_blocking` 함수도 쓸 수 있다([GPU 결과](#gpu-결과-비동기-동기-확인)). `WindowedRenderer`에도 같은 메서드가 있다. 스트리밍 원본을 쓰는 시리즈는 PNG 출력처럼 `FiggyError::ColumnNotResident`로 거부한다.

`ExportOptions::with_text(VectorText::Text { embed_fonts })`를 주면 SVG와 PDF 출력의 글자를 글리프 윤곽선 대신 글자로 쓴다([#793](https://github.com/shim9610/figgy/issues/793)). 그래서 뷰어에서 글자를 선택하고 검색하고 복사할 수 있다. 글리프는 레이아웃이 계산한 펜 위치에 놓으므로, 글리프 힌팅 차이(1x에서 1픽셀 미만)를 빼면 윤곽선과 같은 모습이다. PDF는 `embed_fonts` 값과 상관없이, 글자에 쓰인 글꼴마다 페이지에 그린 글리프만 남긴 부분 집합(TrueType 또는 CFF, 기본 기능 `vector-text`의 `subsetter` 크레이트)을 한 번 넣고 `ToUnicode` 표를 붙인다. SVG는 글자 묶음마다 글자별 `x`, `y`가 있는 `<text>`를 쓴다. `embed_fonts`를 주면 같은 부분 집합에 `cmap`과 원래 글꼴의 `OS/2`를 더한 웹 글꼴을 `@font-face` 데이터 URI로 넣고, 주지 않으면 패밀리, 굵기, 기울임만 적는다. 이때 그 글꼴이 없는 뷰어는 같은 위치에 다른 글꼴로 그린다. 수식 레이아웃이 조립한 글리프(늘인 괄호, 근호)와, SVG에서 같은 글꼴의 다른 글리프로 이미 쓴 문자는 윤곽선으로 남는다. OS/2 `fsType`이 넣기를 금지한 글꼴을 넣으려 하면 그 패밀리 이름과 함께 `FiggyError::FontEmbeddingRestricted`로 실패한다. `vector-text`가 없는 빌드는 `FiggyError::VectorTextUnsupported`로 실패한다. 기본값 `VectorText::Outlines`는 이전 릴리스와 같은 바이트를 쓴다. 웹 페이지에서는 `exportSvg(scale, { text: "text" })`로 요청한다([WASM.md](WASM.md)).

`ExportOptions::with_vector_data(VectorData::Marks)`를 주면 SVG와 PDF 출력이 데이터 이미지 대신 데이터 마크를 벡터로 쓴다([#752](https://github.com/shim9610/figgy/issues/752)). 마크의 위치와 스타일은 그리기와 같은 셰이더 코드로 GPU가 정하므로, 파일에는 PNG에 그려지는 모습이 그대로 담긴다. 마크로 쓰는 시리즈는 xy 시리즈의 마커(모든 모양, 스타일 표, 개별 지정, 색·크기 매핑, 선택 링), 선(실선과 점선, 직선과 계단, 빠진 값은 끊김), 기준선이나 다른 시리즈까지의 면적 채우기, 에러바(스타일 표 포함), 줄기(stem), 히스토그램(테두리가 있는 막대와, 한 픽셀보다 좁은 막대의 외곽선), 범주 막대와 범위 막대(둥근 모서리, 테두리, 수염, 연결선, 진행 페이드), 박스 플롯(노치가 있는 몸통, 수염, 캡, 중앙값, 평균, 이상치), 바이올린(대칭과 반쪽, 외곽선 포함)과 원시 점, 그리고 각각의 선택 강조다. 불투명한 실선은 경로 하나로 쓴다. 반투명한 선과 에러바는 조각마다 경로를 따로 써서, PNG처럼 겹친 곳이 두 번 섞인다. 면적 채우기는 청크마다 경로 하나라서, 다른 시리즈까지의 채우기가 서로 교차해 겹치는 곳은 PNG와 달리 한 번만 섞인다. 막대는 평면 재질로 쓰며, `Material::Flat`이 아닌 재질은 `FiggyError::VectorDataUnsupported`로 거부한다. 채우기 무늬(#790)는 평면 채우기 위, 외곽선 아래에 SVG `<pattern>`이나 PDF 타일링 패턴으로 쓴다. 선택한 막대, 박스, 바이올린의 강조는 그 안쪽 아래에 있는 것을 안쪽으로 잘라 다시 쓰면서 모든 색을 강조 밝기만큼 밝게 해서 쓴다. 그래서 위에 그려진 중앙값, 평균, 원시 점이 가려지지 않고, 겹친 강조는 PNG처럼 밝기가 더해진다. 겹친 이전 강조 하나마다 패널의 레이어를 다시 쓰는 횟수가 두 배가 된다. 직사각형 격자에 평면 연속 채우기를 쓰는 히트맵(`Field`)은 사각형으로 쓴다(#792). 칸의 경계와 색은 필드 그리기의 함수로 정하고, 한 행에서 같은 색이 이어지는 칸은 사각형 하나로 합친다. 불투명한 칸은 오른쪽과 아래 이웃 밑으로 출력 픽셀 반만큼 더 뻗어서 뷰어에 이음매가 보이지 않는다. 선택한 칸의 외곽선은 칸 안쪽의 사각형 네 개로 쓴다. 보간 셰이딩, 구간 채우기, 육각 격자, 등고선은 `FiggyError::VectorDataUnsupported`로 거부한다. 파일 크기는 서로 다른 칸 묶음 수에 비례하며(SVG에서 하나에 약 60바이트), 칸 수 제한은 없다. 박스 플롯은 평면 재질로, 값 라벨 없이 쓰며, `Material::Flat`이 아닌 재질이나 글자가 있는 값 라벨은 `FiggyError::VectorDataUnsupported`로 거부한다. 범위 막대의 진행 분할 너머처럼 배경이 비치는 곳은 강조 밝기를 불투명도로 한 흰색으로 써서, 밝은 색 위에서는 PNG보다 조금 덜 밝다. 마크는 `VECTOR_MARKS_CHUNK_BYTES`(4 MiB) 단위로 나눠 읽으므로 길이와 상관없이 모든 점을 쓴다. 그 밖의 시리즈 종류, 극좌표·삼원·3D 차트, `Precise`가 아닌 그리기 스타일이 있으면 `FiggyError::VectorDataUnsupported`로 실패한다. 원형 차트는 평면 조각을 경로로 쓴다(#792). 조각마다 호 두 개와 변 두 개(한 바퀴 전체면 고리)를 explode만큼 옮겨, 강조만큼 밝힌 색으로 채우고, 그 위에 채우기 무늬, 그 위에 외곽선 띠를 쓴다. 테두리 띠는 외곽선 너비, 구분선 띠는 그 절반이다. 화면의 띠는 대각선 방향에서 너비의 1/√2까지 좁아지고 파일의 띠는 어디서나 같은 너비라서, 보통 너비에서는 1픽셀 미만으로 다르다. 평면이 아닌 조각(`Flat`이 아닌 재질, 기울기, 두께, 그림자, 둥근 모서리)은 같은 오류로 실패한다(`series_id`는 빈 문자열). 기본값 `VectorData::Image`는 이전과 같은 바이트를 쓰되, 시리즈가 없는 패널 묶음에는 빈 데이터 이미지를 더 이상 넣지 않는다. PDF에는 SVG와 같은 마크가 들어간다. 마커는 윤곽선 경로로 쓰고, 강조를 다시 쓰는 단계 하나하나는 선택한 영역의 클립 안에 그리는 투명 그룹이라서, SVG가 그룹을 자르듯 클립의 안티에일리어싱 가장자리가 그 단계 전체에 한 번만 적용된다. 웹 페이지에서는 `exportSvg(scale, { vectorData: "marks" })`와 `exportPdf(scale, { vectorData: "marks" })`로 같은 출력을 요청한다([WASM.md](WASM.md)).

원형 차트는 `renderer.radial_chart(id)?.export_svg(size, options)`와 `export_pdf`(동기 버전 `export_svg_blocking` / `export_pdf_blocking`)로 내보낸다. 조각과 배경은 이미지 한 장이고, 제목, 라벨과 그 지시선, 분할 원을 잇는 선, 주석은 벡터로 기록한다. 내부 라벨은 모두 PNG에서와 같은 위치에 모든 조각 위로 그리며, 선택 상자는 그리지 않는다.

---

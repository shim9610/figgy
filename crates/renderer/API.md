# Rust API contracts

## Package names and features

The Cargo packages are `figgy-renderer` and `figgy-model`, and their Rust
library names are `renderer` and `model`: code imports `renderer::...` and
`model::...`, and the dependency names its package with the `package` key:

```toml
[dependencies]
renderer = { package = "figgy-renderer", version = "0.19" }
```

A crate that uses the model types without the renderer depends on
`model = { package = "figgy-model", version = "0.13" }`. To build against a
local checkout, replace `version` with a `path` to `crates/renderer` or
`crates/model`.

The versions above are the latest on crates.io (figgy-renderer 0.19.8,
figgy-model 0.13.4). This guide describes 0.20.0-beta.2 (figgy-model
0.14.0-beta.2), which is not published yet: build against the repository
(`git = "https://github.com/shim9610/figgy"` or a `path`) to use what is new
in 0.20, such as the biology parts and the Cargo features below.

### Cargo features

Series kinds are Cargo features (#620), on by default. A build without one
compiles none of its drawing, picking or shaders and refuses its series by
name (`RuleKind::FeatureDisabled`); documents that name it still parse. With
`default-features = false`, enable the kinds the host draws, or every chart
of that kind is refused.

| Feature | Default | What it compiles |
|---|---|---|
| `helpers` | on | `Default` on the document types, `renderer::default`, the theme helpers |
| `bundled-fonts` (`font-sans`, `font-math`, `font-handwritten`) | on | The bundled faces, about 3 MB ([Fonts](#fonts)) |
| `font-dashboard` | off | Figgy Dashboard Sans, the `dashboard` themes' face |
| `vector-text` | on | PDF text written as selectable text (`VectorText::Text`) |
| `serde` | off | Serialization of the model types |
| `bar` | on | Histograms, category bars, box plots and violins, range bars and links |
| `errorbar` | on | Error bars on xy series |
| `field` | on | Heatmaps, contours, RGB and channel images, field surfaces |
| `vector` | on | Quiver arrows and streamlines |
| `radial` | on | The radial chart (pie, donut, sunburst) and radar series |
| `three_d` | on | 3D charts: surfaces, 3D points and lines, lighting |
| `molecule` | on | Molecule and cartoon series (needs `three_d`) |
| `parallel` | on | Parallel coordinates |
| `ternary` | on | Ternary charts |
| `feynman` | on | Feynman diagrams |
| `energy_levels` | on | Energy-level diagrams |
| `monotonic` | on | Monotonic-x line charts ([MONOTONIC.md](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md)) |
| `streaming` | on | Streamed sources and streaming charts (experimental; see below) |
| `genomic` | on | Genomic coordinate axes ([BIO.md](BIO.md#genomic-coordinate-axes)) |
| `hierarchy` | on | Trees, dendrograms, fish and Muller plots |
| `tracks` | on | Tracks docked beside a plot or round a polar chart |
| `tile_matrix` | on | Tile matrices (needs `bar`) |
| `ribbon` | on | Ribbons, arcs, Sankey and chord diagrams (needs `bar`) |
| `polygon` | on | Polygon series |
| `network` | on | Edge series |
| `sequence` | on | Letter glyphs from the sans face's outlines |
| `annotation-image` | on | Picture annotations (PNG decoding) |
| `region_select` | on | Lasso and box selection (`ChartMut::select_region`) |
| `bio` | on | The one-call biology builders, `renderer::bio` ([BIO.md](BIO.md#one-call-per-chart-figgy_rendererbio)) |
| `map` | off | The map chart ([MAP.md](https://github.com/shim9610/figgy/blob/master/crates/model/MAP.md)) |
| `test-internals` | off | Test support for the renderer's own tests; no semver promise |

The renderer re-exports model types. Enable its `serde` feature to serialize
those types; consumers do not need to name `figgy-model` merely to enable serde.
The crate has no GUI dependency, optional or not: the egui examples live in the
separate [egui example crate](https://github.com/shim9610/figgy/blob/master/examples/egui) of the source repository. Default features do not
require a windowing or GUI framework. The `figgy` WASM wrapper, figgy's browser
product, is a separate consumer and has `publish = false` for the Rust registry.

Rust 1.99 is the declared support floor (`rust-version`), not a claim that
earlier toolchains cannot compile the code. CI tests with the toolchain pinned
in the source repository's `rust-toolchain.toml` (1.99.0). Direct host
device/queue/render-pass sharing requires wgpu 30; a host on another wgpu major
must adapt or upgrade its integration. The crate re-exports the wgpu it is
built against as `renderer::wgpu`, so a host can name figgy's wgpu types
exactly (`renderer::wgpu::Device`, `renderer::wgpu::TextureFormat`) without
keeping its own `wgpu` dependency on the same version.

For a complete headless Cartesian program, run the shipped `line` example
(`cargo run --locked -p figgy-renderer --example line -- line.png` in a source
checkout). The source repository's [example index](https://github.com/shim9610/figgy/blob/master/crates/renderer/examples/README.md)
maps each chart to its input, output and command. Gallery images are repository
assets; they are not runtime resources required by the crate.

macOS / Metal support is **experimental and not yet stable**: physical Apple GPU
coverage is outstanding. The source repository's opt-in precompiled Metal shader
probe is not a Cargo feature, does not change the default renderer and is not a
precision guarantee; applications need no dependency patch or precompiled shader.
Tested revisions and results are in the
[backend status](https://github.com/shim9610/figgy/blob/master/ci/STATUS.md).

## Fonts

Text resolves its face in this order: the `RichText.font` family among the
fonts registered with `renderer::register_font_bytes` (TTF, OTF
or TTC bytes; every target), then among the installed system fonts (native
only; WASM has none), then the default face. A character the face cannot
draw falls back per character to the registered faces, the bundled
Liberation Sans and, on native, the system faces. `font_family_available(name)`
says whether a name resolves.

Three fonts are bundled through Cargo features, all on by default
([#525](https://github.com/shim9610/figgy/issues/525)):

| Feature | Face | Role | Size |
| --- | --- | --- | --- |
| `font-sans` | Liberation Sans, four styles (SIL OFL 1.1) | The default face of every text | about 1.65 MB |
| `font-math` | New Computer Modern Math (GUST Font License) | Formulas (`RichText::from_tex`, `$…$` labels) | about 1.3 MB |
| `font-handwritten` | Dewdrop Pen v0.105, four styles (MIT) | The text of sketch charts (`DrawStyle::Sketch`) | about 390 KB |

`bundled-fonts` enables all three and is part of `default`. The features are
additive, so a dependency that keeps the defaults keeps the fonts. A host
that ships its own fonts turns them off and enables the subset it wants:

```toml
[dependencies]
renderer = { package = "figgy-renderer", version = "0.19", default-features = false, features = ["helpers", "font-math"] }
```

and registers its faces before it draws:

```rust,ignore
renderer::register_font_bytes(std::fs::read("Inter-Regular.ttf")?)?;
```

A font that lives for the whole program (built in with `include_bytes!`, or
kept by the host for its own interface) registers without a copy through
`renderer::register_font_static(bytes: &'static [u8])`, with the same rules
and errors (#833):

```rust,ignore
static NOTO_KR: &[u8] = include_bytes!("NotoSansKR-Regular.otf");
renderer::register_font_static(NOTO_KR)?;
```

In a browser the bytes come from JavaScript and are copied into wasm memory
once by `registerFont`; that copy cannot be avoided.

Without `font-sans`, an empty or unresolvable family draws with the first
registered family, then, on native, the system's sans-serif face. Without
`font-math`, a formula draws from the family's face when it has an OpenType
MATH table, otherwise from the first registered face that has one. Without
`font-handwritten`, a sketch chart draws its text with the standard chain;
that is not an error.

In sketch charts each (bold, italic) style of a segment draws with its own
Dewdrop Pen face, italic included; a character Dewdrop Pen lacks (Hangul,
CJK, Cyrillic) falls back per character to the standard chain.

One more font is optional, off by default and not part of `bundled-fonts`
([#527](https://github.com/shim9610/figgy/issues/527)):

| Feature | Face | Role | Size |
| --- | --- | --- | --- |
| `font-dashboard` | Figgy Dashboard Sans v0.102, four weights (MIT) | The texts of the `dashboard` and `dashboard-dark` theme families; any text that names it | about 350 KB |

With it, the family lookup resolves `"Figgy Dashboard Sans"` to Regular
(Bold for a bold segment), and `"Figgy Dashboard Sans Medium"` and
`"Figgy Dashboard Sans SemiBold"` to those weights, after the registered
fonts and before the system fonts. The font has no italic, so an italic
segment draws upright. Its figures are tabular: every digit, `+` and `−`
advances 620/1000 em in every weight, so tick labels line up. Without the
feature the three names fall back like any unknown family, which is not an
error. Registering the font files instead (`register_font_bytes`) gives
`"Figgy Dashboard Sans"` Regular and Bold; the registry names a face by its
typographic family, so the Medium and SemiBold names resolve only with the
feature.

```toml
renderer = { package = "figgy-renderer", version = "0.19", features = ["font-dashboard"] }
```

A theme names its faces through `ChromeTheme::typeface` (and
`RadialTheme::typeface`), a `theme::Typeface` with one family per role: the
chart's and the panels' titles, the headings inside a chart (an energy-level
chart's term columns and group headers), the other texts (axis titles, the
colourbar title, legend entries, series labels) and the tick labels. A theme
without one writes `ChromeTheme::font` into every chrome text.
`Typeface::dashboard_sans()` is the `dashboard` and `dashboard-dark`
families': SemiBold titles, Medium headings, Regular otherwise. The other
families name no typeface.

When no face can draw a text at all (no bundled face of its role, no
registered font and, on native, no system font) or a formula has no math
face, the call that draws it returns `FiggyError::NoFont { role }`, with
`role` a `FontRole` (`Sans`, `Math` or `Handwritten`, the text of a sketch
chart), instead of drawing `.notdef` boxes: exports, frames and the
decoration rasters. Measurement (`measure_rich_text`, `CpuTextMeasure`)
never fails; it lays such text out empty. The browser wrapper keeps the
default features; its error code for this variant is `no_font`.

## Entry points and input contracts

| Chart | Input | Frame preparation |
| --- | --- | --- |
| Cartesian chart of a `Renderer` | `Config`, ordered `SeriesConfig`, registered numeric columns | `prepare` or `prepare_registered` |
| Radial chart of a `Renderer` (`register_radial_chart`, `RadialChartId`) | `RadialChart` the renderer stores, slice values in the model | `radial_chart(id)?.prepare` |
| Monotonic chart of a `Renderer` (`register_monotonic_chart`, `MonotonicChartId`) | `MonotonicLine` series, samples lent through a `MonotonicSource` on every call ([MONOTONIC.md](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md)) | `prepare_monotonic` |
| Map chart of a `Renderer` (`register_map_chart`, `MapChartId`, `map` feature) | A map document and vector tiles lent through a `MapSource` ([MAP.md](https://github.com/shim9610/figgy/blob/master/crates/model/MAP.md)) | `map_chart(id)?.prepare` |

One `Renderer` draws them all: a host needs one renderer per device and target
format (#512). A radial, monotonic or map chart is reached only through its own id;
the Cartesian chart calls take a `ChartId` and cannot be given one.

The radial chart is a DataLess chart: every value lives in the chart model
instead of registered columns, up to fixed limits such as 64 slices. It takes
no `ColumnSource` or streamed input, and its values are the slice values
themselves, not statistics of raw samples. Limits, missing
values, style inheritance and picking identities are documented in its module.
Radial targets use group/index positions, so a host that reorders slices must
update interaction targets too.

A polar plot is not a renderer of its own: `config.set_polar(Some(PolarOptions))`
makes `Renderer` draw the same columns and `SeriesConfig` in (angle, radius),
with `bottom_x` as the angle axis and `left_y` as the radius axis. One turn
always spans 360° (or 2π) from `zero_angle_degrees`: the angle mapping ignores
`bottom_x.min` / `max`, which only choose the angle ticks, spokes and labels
drawn. Preparation, picking, export and subplots use the same calls as a
rectangular chart. Decorations follow polar rules: the outer ring registers no
hit region, and the radius ray turns around the centre when dragged.
Annotations draw only ratio-anchored text and arrows; reference lines, spans
and data-anchored items are skipped and reported as
`RenderWarning::AnnotationSkipped`.
Scatter, line and scatter-line series are drawn, including fills and steps.
Histograms, fields, contours, error bars, vectors, overlay layers, a
logarithmic or inverted angle axis, an arc interpolation on a step line and
streamed sources are rejected with explicit errors. See the
[polar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/POLAR.md).

A radar chart is a polar chart with a categorical angle axis
(`bottom_x.categories`) and `DataRenderType::Radar` series: closed outlines
through the category spokes, with an optional fill and vertex markers, picked
by vertex as `PickedData::Point`. A legacy `RadarChart` document opens through
`Config::from_radar`, which returns the `Config`, the series and the columns to
upload (category positions and one value column per series) borrowed from the
document. Radar series reject streamed sources. See the
[radar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/RADAR.md).

A source writes every value as a pair of `f32`s: an `f32` source as
`(value, 0)`, an `f64` source, through `ColumnSource` or `HiLoColumnSource`
alike, as its `(hi, lo)` split (about 48 bits), which preserves sub-f32 deltas
for large coordinates such as Unix timestamps. The pool stores what the
source's `lanes()` declares (#630): a `ColumnLanes::Single` source (`[f32]`,
a `Float32Array`) keeps 4 bytes per value, a `ColumnLanes::Pair` source (the
default, every `f64` source) 8 bytes; streamed and ranged uploads store pairs.

Where a value goes on its way to the pool, and what stays:

| Path | Source to pool | Transient | Kept |
|---|---|---|---|
| Rust, native | The source writes into the writer's 512-value block on the stack, which is copied into a mapped staging buffer; the GPU copies staging into the pool | The block, the staging buffer | The pool |
| Rust in wasm | The same writer, but each block goes to `Queue::write_buffer` (`PairDst::Queued`) into an unmapped staging buffer, because wgpu's WebGPU backend copies a whole mapped range into the wasm heap and back | The block, the browser's copy for `write_buffer`, the staging buffer | The pool |
| Web wrapper (`crates/web`) | JS typed arrays are read in place, value by value (#722), then as Rust in wasm | As above; the array is never copied whole into wasm memory | The pool |

The CPU keeps scalar statistics only (minimum, maximum, smallest positive
value), recorded by the writer as it writes.
Upload with `Renderer::add_column`, `add_columns` or `upsert_column`, and with
`add_hilo_column` or `upsert_hilo_column` for hi/lo sources. A source is
borrowed for the call only.

A triangle mesh's triangles are a triangle index column:
`Renderer::upsert_triangles(id, &TriangleSource { indices })` uploads three
vertex rows per triangle from a `Vec<u32>` (or any `ColumnSource` whose
values are integers up to `u32::MAX`), refusing a count that is not a
non-zero multiple of three, and `remove_triangles` removes it; a `TriMesh`
series names it in `triangles`. See the
[triangle mesh guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/TRIMESH.md).

Streaming is an experimental feature. A streamed line is drawn segment by
segment, so where its pieces overlap a dense line looks thicker and a
translucent line darker than the same data uploaded as columns, which is
drawn as one shape (#1028).

Streamed columns (`StreamColumn`) declare `StreamReplay::Sequential` or
`RandomAccess`. `Unavailable` is rejected: the renderer keeps a bounded working
set, so exact redraws, zooms and queries read the source again. Every replay
must return the same encoded values for the same source revision. The host owns
and retains the replayable source for the operations it enables.

Automatic streaming renders the registered range unless explicitly asked to fit.
Use `request_stream_auto_fit(chart_id, padding)` for the next automatic execution
when the initial range is unknown, or when the user requests a fresh fit. Do not
call it for every chunk, repaint, tab switch or aspect-ratio change. Manual streaming
and resident drawing do not consume that request. Initial fit previews can be
approximate. In `StreamingStatus`, `status` reaches `StreamingState::Complete`
with the final render, while `AllSubmitted` only means that every input primitive
has been submitted; `auto_fit_pending` stays true until a requested fit is final.

A monotonic-x line series (`DataRenderType::MonotonicLine`, #271) is fed by
its own calls, never by `ColumnSource` uploads or streaming: a host lends a
group's samples through a `MonotonicSource`, which carries the values, their
`start` and `interval` (`MonotonicSlices::new(start, interval, channels)`,
`MonotonicInterleaved::new(start, interval, values, stride, columns)`, or its
own impl, such as a ring buffer lending two runs; elements `f64`, `f32`,
`i32`, `i16`, `u16`, `u8`) on every call that reads it. The source is not
retained after the call: the renderer keeps an M4 envelope (the first, last,
minimum and maximum sample of each pixel column), whose size depends on the
plot width and the channel count, not on the number of samples.

A chart with monotonic series is a monotonic chart:
`register_monotonic_chart(config, series) -> MonotonicChartId`. Only that
handle reaches it; the general chart calls take a `ChartId`, which it never
hands out (monotonic charts are not in `chart_order`), so no general call
can change its config, view, display, fit or stream. A monotonic line series
lives only there: `register_chart`, `ChartMut::set_series`, `ChartMut::set_state`
and `ChartMut::begin_replace_columns` / `ChartMut::begin_replace_sources` refuse it with
`FiggyError::InvalidSeriesConfig { kind: RuleKind::MonotonicGeneralChart, .. }`.
A monotonic chart takes no Feynman series: `register_monotonic_chart` and
`MonotonicChart::set_series` refuse one with `RuleKind::MonotonicFeynman`
(#468).
`monotonic_chart(id) -> MonotonicChart` lends its calls:

| `MonotonicChart::` | Contract |
| --- | --- |
| `set_monotonic(group, &source, range)` | The full call: supplies the source of every series naming `group` and reduces it at the mapping each series is drawn at. Reads only the visible samples and one on each side. The only call that sets the x range: `MonotonicRange::X { min, max }` writes it to the x axis the series are drawn against (the rest of the axis stays; not finite and increasing: `FiggyError::InvalidConfig { kind: RuleKind::MonotonicRange, .. }`); `MonotonicRange::Autoscale` fits it to `start ..= start + (len - 1) × interval` and each y axis the group draws on, padded by 5 %, to the values every monotonic series on that axis keeps (this group's and any other's). |
| `append_monotonic(group, &new, MonotonicAppend::new(sliding))` | Takes only the new samples; samples past the x range are counted but not kept. They continue the full call's grid: `new`'s `start` and `interval` are not read. A slide moves the x range in the document by exactly the new samples' span and never reads old samples. |
| `resize(chart_area, plot_area, surface, &[MonotonicGroupRef])` | The resize: the chart area, the plot (data area) a plot-area resize proposes (`None` keeps the margins), the display surface (`None`: no display). A group whose series move to other device pixels is reduced again from its source in the same call. Atomic: without a source a moved group needs, refused with `FiggyError::MonotonicSourceRequired`, and nothing changes; a plot rect the margins cannot place: `RuleKind::NoFeasibleLayout`. |
| `fit_layout(&[MonotonicGroupRef])` | Applies `layout::auto_layout`, measured with the chart's font. It can move the plot's edges, so it takes the sources of the groups it moves, refused as `resize` is without them. |
| `edit_config(\|editor\| ..) -> R` | Edits the document through a `MonotonicConfig` (read access to the whole `Config`; editors for the legend, titles, grid, annotations, selection, active layer, backgrounds, axes' titles, labels, ticks and lines, y ranges, overlays and subplots; `nudge` and `drag` for decorations; `assign` for a whole document). No setter writes the x range, x scale, breaks, direction or the chart or plot area; an edit that would move them (`monotonic::same_mapping` is false) is refused with `FiggyError::InvalidConfig { kind: RuleKind::MonotonicMappingEdit, .. }` and changes nothing. |
| `set_series(series)` | Replaces the series; a style or width edit needs no source. A Feynman series is refused (`RuleKind::MonotonicFeynman`). |
| `id()`, `config()`, `series()` | The handle, the document and the series, read only. |
| `step_selection(dx, dy)`, `set_selection(hit)`, `set_snap_guides(guides)` | The selection: a monotonic point steps over the kept points. The snap guides of a decoration drag are chrome only. |
| `pick_data(request)`, `pick(request)`, `pick_nearest(request)`, `prepare_picking()` | GPU picks; a monotonic series reports the logical sample index of a kept point. |
| `remove()` | Removes the chart, its envelopes and their columns. |

Reads take `&Renderer`: `MonotonicChartRef::config`, `MonotonicChartRef::series`,
`MonotonicChartRef::needs_source` (the series whose group was never supplied,
`MappingChange::NotBuilt`), `MonotonicChartRef::kept_point`, `MonotonicChartRef::selection`,
`MonotonicChartRef::display_config`, `MonotonicChartRef::render_stamp` and
`MonotonicChartRef::series_draw_info`. `prepare_monotonic(&mut
[MonotonicChartDrawItem])` (and `WindowedRenderer::draw_monotonic`) draws
monotonic charts. `MonotonicGroupRef::new(group, &source)` lends a group's
source to `resize`, `fit_layout` and an export at another scale,
`ExportSource::Monotonic { chart, monotonic: &[MonotonicGroupRef] }` (`&[]`
at the screen's mapping). The envelope keeps a fixed 64 pixel columns beyond
each plot edge, so a line width is a style edit; strokes wider than about
120 device pixels may miss ink at the plot's edges. Frames and picks never
fail for a missing source.
A call refused for a group (for example an invalid grid, an x axis that is not
linear and unbroken, or an append before the first full call) returns
`FiggyError::Monotonic { group, error }` with a `MonotonicError`; a group that
no series names returns `FiggyError::UnknownMonotonicGroup`. Picks report the logical
sample index of a kept point. The series' `x_column` / `y_column` are the
renderer-owned envelope columns: writing or removing them is
`FiggyError::ReservedColumnId`. See
[MONOTONIC.md](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md).

A resident column can also arrive in chunks (#311):
`begin_column_upload(id, len, encoding, expected_revision) -> ColumnUpload`
creates one mapped staging buffer of the column's size (refused by the
device buffer limit or the memory budget with `FiggyError::Pool`), each
`ColumnUpload::write_range(start, StreamColumnSource)` writes a chunk through
a `ColumnPairWriter` into the mapped range at `start == written()` (an
overlapping, gapped, empty, past-the-end or mistyped chunk is
`FiggyError::InvalidColumnUpload` and changes nothing), and
`commit_column_upload(upload)` installs it as one failure-atomic upsert.
`expected_revision` is the `column_revision(id)` the upload replaces
(`None` for a new id); a different one, at begin or at commit, and an upload
begun on another renderer are `FiggyError::StaleStateToken`. Dropping the
upload cancels it. Several uploads and a chart's next config and series
install together with `chart_mut(chart).commit_column_uploads(uploads, state)` (#334):
each upload is a `BatchSource::Staged(&ColumnUpload)` source of the
`ChartMut::begin_replace_sources` transaction, checked at commit as
`commit_column_upload` checks one (`check_column_upload`, revision
included), so one stale or incomplete upload refuses all of them and
nothing changes. Without a state the chart keeps its config and series,
validated against the new columns. `Renderer::inspect_streaming_candidate(&config, &series)`
applies the rules of `inspect_streaming_capability(chart)` to a candidate
that no chart holds.

## Direct SSOT edits and convenience helpers

`Config` is the single source of truth (SSOT). For precise control, start from
the current config and change only the fields you intend to change. Direct
edits do not run range fitting, choose tick spacing or enlarge the title band.
For example, change an axis's `min` and `max` to pan or zoom while preserving
its `major_spacing`, `minor_count` and label format. Update both axes of a pair
only when they should share the new range; they remain independent fields.

`Chart` convenience helpers perform the related adjustments documented by each
method. They are useful for automatic setup and fitting, and are not all simple
field setters:

| Operation | Config changes |
| --- | --- |
| `config_mut()` / `with_axis_range_change(...)` / `with_decoration_change(...)` | Only the fields the caller writes. `config_mut` and `with_axis_range_change` also set the chart's `data_dirty()` and `raster_dirty()` flags; `with_decoration_change` sets only `raster_dirty()`. |
| `set_x_range(...)` / `set_y_range(...)` | Set both axes in the pair, give the partner (`top_x`, `right_y`) the `scale` of the main axis (`bottom_x`, `left_y`), and choose each axis's major spacing, minor count, label format and precision from that scale, so a logarithmic `left_y` puts decades on both edges. The auto-fits and subplot setters do the same. A categorical partner keeps its scale, and on a 3D or ternary chart, where `right_y` is the z or c axis, the partner keeps its own scale and gets the ticks of it. A second value axis with its own scale is an overlay layer (`Config::overlays`); a view state applies each axis's scale as it carries it. The spacing is `tick::axis_major_spacing`: 0.2, 0.5 or 1 × 10^k of the span on a linear axis (5 to 10 major intervals), and on a logarithmic axis 1 decade per major tick up to 6 decades, 2 up to 12, then `ceil(decades / 6)`. On a linear axis an existing timestamp format is kept and any other format, including a polar `Degrees` or `Radians` format, becomes `Decimal`. On a polar chart `set_x_range` only chooses the angle ticks, spokes and labels drawn. Every range helper keeps `log_ticks`: an `Adaptive` logarithmic axis plans its majors from the new range and does not draw the written decade step. |
| `auto_fit_x*` / `auto_fit_y*` / `auto_fit_colorbar*` | Derive a range from data or supplied extents with padding, then apply the associated tick and label adjustments. These leave a categorical axis (`categories` set) unchanged; `set_x_range` / `set_y_range` set its `category_window` ([#205](https://github.com/shim9610/figgy/issues/205)), the categories it shows, and the full range clears it. |
| `Renderer::fit_config(&config, &series, padding)` / `fit_y_axes_config(...)` | Return a copy of the candidate `config`, the input and every chart untouched, with the ranges `fit_ranges` would give each layer, by the same code and at the padding given ([#312](https://github.com/shim9610/figgy/issues/312)). The Y variant returns every X axis (`bottom_x`, `top_x`, overlay `x_axis`, in subplots too) as given. A layer naming a series not in `series` is `LayerSeriesUnknown`; a bad padding `FitPadding`; streamed sources and monotonic series are refused as in `fit_ranges`. |
| `Renderer::fit_config_scoped(&config, &series, padding, &scope)` | `fit_config` for one layer's chosen axes ([#334](https://github.com/shim9610/figgy/issues/334)): only the `FitScope::axes` (`FitAxes { x, y, z }`, `z` a 3D chart's `right_y`, parallel axes as `y`) of `FitScope::layer` move, with their link groups; every other axis comes back as given. `LinkedFitData::Group` reads every series drawn against a linked axis' group; `Target` only the target panel's (the group still shares the range). An axis in `keep` (`FitAxisRef { layer, axis }`), or linked to one, holds its range. Column statistics only, apart from the stacks of stacked category bars (see Categorical bars below) and error-bar ends, which are measured as in `fit_ranges` ([#1039](https://github.com/shim9610/figgy/issues/1039)); heatmap cell half-widths and arrow tips are not included. The refusals are `fit_config`'s, plus `InvalidConfig { field: "fit_scope", kind: FitScopeLayer }` for a scope or kept layer the candidate does not have. |
| `Renderer::fit_point_size_domain(&mut series)` / `fit_vector_scale(&config, &mut series, target)` | Write one series' `PointSizeMap` domain (`fit_domain`) or `VectorStyle` scale (`fit_scale`, `fit_scale_3d` for a point field `config` draws in 3D) from its columns' cached statistics, nothing read back ([#312](https://github.com/shim9610/figgy/issues/312)). An empty, non-finite or degenerate extent, a missing map, a non-vector series, a bad target and a streamed column are errors that leave the series unchanged. |
| `with_title(...)` | Replace the title text and grow its band when the measured text is taller than the current band. The band never shrinks. `$…$` spans are TeX ([math in labels](USAGE.md#math-in-labels)). |
| `with_x_title(...)` / `with_y_title(...)` | Replace the bottom/left axis title text, `$…$` spans as TeX; these helpers do not fit margins. |
| `FeynmanSeries::place_vertices()` / `chart_mut(chart).place_feynman_vertices(series_id)` | Write the automatic layout's place into the `at` of every vertex without one (#234), as an auto-fit writes a range into the config; the host reads it back through `ChartRef::series`. Placed vertices are untouched. Returns an error when the layout's solver stops converging or its working memory cannot be allocated. `drag_vertex` (`ChartMut::drag_feynman` with `FeynmanHit::Vertex`) commits the layout on the first drag, `drag_bend` sets a line's `bend`, and `drag_label` moves a label's offset in logical pixels, the value-label drag. See [Feynman diagrams](FEYNMAN.md). |
| `layout::auto_layout(&config, &measure)` | Returns a copy of the config, the input untouched, whose `out_margin`s, axis title `offset_y`s, label formats, chart title band, legend corner and colourbar band are chosen so labels, titles, legend and colourbar do not overlap as `measure` (for example `CpuTextMeasure::for_style(&config.draw_style)`) lays them out. Every band is set to exactly what it holds, smaller or larger: the labels (with the category group headers and the end labels of the perpendicular axes that run past the plot), a title gap of half the labels' font (at least `LABEL_GAP`), the title and an edge padding of half the font of what sits at the band's edge (at least 8 px), or the padding alone on a side without text (half the axis' label font beside a drawn frame, 8 px where nothing is drawn); the chart title band is the title's line (its font's line ascent and descent, or its ink where that reaches further) with 0.3 em of its font (at least the padding) above and below, 0 without a title, and the titles of a grid row share one band and one baseline. A title that does not clear its labels gets the offset that puts it beside them, and so does every title whose band the fit resizes, so an offset placed beside other labels does not carry over (#897); and a long `Decimal` axis becomes `Power` (a `Plain` axis keeps its format and its band grows, #891). Ranges, ticks, series and annotations are never written. Apply the result with `ChartMut::set_config`; call it again after an auto-fit or a zoom. The browser wrapper's `autoLayout(config)` is the same call, taking and returning the config as an object. |

Fit padding is an explicit caller argument: `0.05` adds 5% on each side of a
linear range, while `0.0` adds no padding. The renderer does not impose a global
5% default; a binding or UI may choose its own convenience default.

To change only the X range while keeping the current tick settings:

```rust
use renderer::{Chart, default::default_config};

let mut chart = Chart::new(default_config());
let ticks = chart.config().bottom_x.major_spacing;
chart.with_axis_range_change(|cfg| {
    for axis in [&mut cfg.bottom_x, &mut cfg.top_x] {
        axis.min = 20.0;
        axis.max = 80.0;
    }
});
assert_eq!(chart.config().bottom_x.major_spacing, ticks);
```

Use `with_axis_range_change` for range/scale edits, `with_decoration_change` for
decoration edits, or `config_mut` for general edits. For a title change that must
keep the exact margin, assign `cfg.chart_title.text.segments` inside a decoration
edit instead of calling `with_title`. Renderer-owned charts require submitting
the edited config through `ChartMut::set_config`; changing a detached
copy does not update the registered chart.

Keeping tick settings does not keep ticks at the same screen coordinates or
guarantee the same number of visible labels: those depend on the new range and
available space. Raster safety limits can still substitute unusable tick settings
without rewriting the config; read `ChartView::render_warnings()` after refresh.
Numeric tick labels may use a coarser display stride to avoid overlaps, without
changing tick/grid positions or the config. A logarithmic axis with
`log_ticks: LogTickPolicy::Adaptive` ([#42](https://github.com/shim9610/figgy/issues/42))
labels inside a decade: its majors are whole decades, 1, 2 and 5 × 10^k or
1 to 9 × 10^k, whichever the range needs for at least four majors
(`tick::log_ladder`, a function of the range alone, so linked charts and
every output scale place the same ticks), and crowded labels are first
demoted 1..9 → 1, 2, 5 → decades while at least two remain, then strided. Number format and requested precision
are controlled by `label_style.format` and `label_style.significant_digits`,
including colorbar labels; unusually long labels still need explicit margin space.
Where two axes meet, and beside an axis' break mark, a tick label whose box
comes within a small visual gap of the other axis' corner label or a
slash is dropped
(`label_style.clearance: LabelClearanceMode::Auto`, the default,
[#272](https://github.com/shim9610/figgy/issues/272)): one axis yields at a
corner (a y axis to the x axis, an x axis only to a categorical y axis, a 3D
chart's z axis to the floor's labels) and its setting alone decides there;
two boxes count as overlapping when they come closer than the visual gap
both across and along the screen (2 px in total between two labels in the
default 18 px tick label font, each box's half read as that share of its own
font, so `(a + b) / 18` px between an `a` px and a `b` px label and it
scales with the display or export), so boxes 1 px apart at 18 px count and
labels the gap apart or more stay; the decision is made at rest (a drag moves
the kept set as one), a 2x export keeps the labels of 1x, and an axis keeps
at least two labels. `LabelClearanceMode::Keep` keeps every label of that
axis; `Chart::with_label_clearance(mode)` (`helpers`) sets every axis.
An axis prints its values in another unit with `unit: Some(AxisUnit {
scale, offset })` ([#273](https://github.com/shim9610/figgy/issues/273)):
its labels read `scale * value + offset` (ADC counts as volts, kelvin as
°C), the ticks planned in those shown units so the labels are round
numbers, each placed at `(shown - offset) / scale`, while `min`, `max`, the
data and the picks stay in data units. `major_spacing` is then read in shown
units, and the range helpers above choose it for the shown range:

```rust
use renderer::{Chart, config::AxisUnit};

let mut chart = Chart::new(renderer::default::default_config());
chart.config_mut().left_y.unit = Some(AxisUnit::new(5.0 / 32768.0, 0.0));
chart.set_y_range(0.0, 32768.0); // 0 to 5 V
assert_eq!(chart.config().left_y.major_spacing, 1.0);
let axis = &chart.config().left_y;
let volts: Vec<f64> = renderer::tick::major_ticks(axis)
    .map(|counts| renderer::tick::shown_tick_value(axis, counts))
    .collect();
assert_eq!(volts, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
```

A log axis takes only `offset = 0` and `scale > 0`; a probability axis, an
axis with `Timestamp` labels and a categorical axis refuse a unit.
With the `helpers` feature, `Chart::with_x_unit(scale, offset)` and
`Chart::with_y_unit(scale, offset)` set `bottom_x.unit` / `left_y.unit` and
choose `major_spacing` for the shown range as the range setters do
(`AxisOptions::unit`), so `Chart::sized(640, 400)` after `set_y_range(0.0,
32768.0)` and `.with_y_unit(5.0 / 32768.0, 0.0)` ticks at 0 to 5 V. Like
`with_label_format` they write the bottom and left axes alone: `top_x`,
`right_y` and overlay axes keep their own units. A unit the axis refuses is
stored as given and `Config::validate_chart` names it; neither panics.
Calendar-based timestamp ticks follow their own layout policy. The renderer
still validates a directly edited config when it registers, refreshes, prepares
or exports the chart. After any edit, refresh the derived view as described below.

A Cartesian axis becomes categorical when its `categories` is set: with `n`
categories it maps the data range `[-0.5, n - 0.5]`, category `i` sits at
x (or y) `i`, every category has a major tick (and a grid line when that
axis' major grid is on), and the tick label is `categories[i].label` in the
axis' `label_style`, staggered over rows when neighbours crowd ([#205](https://github.com/shim9610/figgy/issues/205)),
never thinned. Upload
the data of a categorical axis as category indices `0..n`. `min`, `max`,
`major_spacing`, `minor_count` and `label_style.format` are ignored there;
the `auto_fit_*` helpers leave the axis unchanged, and `set_x_range` /
`set_y_range` and view states set its `category_window`, the categories it
shows (#205). A categorical axis must be linear and have at least one
category, with unique ids; there is no upper limit on the count. `inverted`
walks its categories from the far end (the first category at the top of a
`left_y`). A polar chart's angle axis can be categorical (a radar chart), but
its radius axis and the colourbar axis cannot, and streamed series are
rejected on a chart with a categorical axis.

Categorical bars are `DataRenderType::CategoryBars` series over the
categorical axis of their direction (`bottom_x` for vertical bars, `left_y`
for horizontal ones), laid out by `Config.bar_groups` (grouped, stacked or
percent, the group width and the gap). Each reads a positions column
`0..n` and a values column of one value per category; NaN is a missing
bar. `AxisOptions::cross_at` puts the category axis line at a value of the
value axis. A fit spans the value axis from zero to the bars' values: a
grouped series by its value range, a percent group to 0–100, and a stacked
group by its tallest positive and deepest negative stack (#466). The
renderer measures those stacks on the GPU and reads back only the two sums:
natively `Renderer::fit_ranges`, `fit_config`, `fit_y_axes_config`,
`fit_config_scoped` and `register_chart`'s first fit wait for them, and on
every target `begin_auto_fit_all` resolves them with its ticket. A browser's
synchronous fits cannot wait, and `Chart::auto_fit_layer_union` and
`category_bar_value_extent` have no device: these use the sum of
each series' largest positive and most negative value, which can be wider
than the tallest stack. A bar is picked as
`PickedData::HistogramBin` with the category row, and selected through
`PickedDataRef::HistogramBin`. `Config::from_categorical` opens a legacy
`CategoricalChart` document as such a chart; see the
[bar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/CATEGORICAL.md).

Box plots are `DataRenderType::BoxPlot` series over the same categorical
axes and grouped `Config.bar_groups`. Each reads a positions column `0..n`, a
record of box statistics (`Renderer::upsert_record` with the
`BOX_PLOT_RECORD` schema: median, quartiles, whiskers and the optional mean,
count and median CI, one row per category) and, optionally, a ragged column of
outliers (`Renderer::upsert_ragged`, one group per category). The host
computes the statistics; their order is not checked, and values out of order
are drawn clamped.
`auto_fit_layer_union` fits the value axis to the records' and outliers'
statistics. Every part of a box (body, whiskers, caps, median, mean,
outliers) picks the box as `PickedData::HistogramBin` with the category row.
A box plot series can also draw violins from the host's density curves
(`BoxPlot.violin`: one curve mirrored, or a curve per side) and its raw
points jittered across the category's width (`BoxPlot.points`, a raincloud with a
one-sided violin); a violin answers its category as its box does, a raw
point `PickedData::Point`. The host computes the density curves; they are
drawn as given.
`Config::from_boxplot` opens a legacy `BoxPlotChart` document as such a
chart; see the
[box plot guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/BOXPLOT.md).

Range bars are `DataRenderType::RangeBars` series: a bar per row from a
start to an end value at a position, with optional whiskers, direction,
total or state colours, progress and connectors, over a categorical or a
numeric (time) position axis. Every value, including a total, change or
duration, is a host column. Every part of a bar picks it as
`PickedData::HistogramBin` with the row; see the
[range bar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/RANGEBARS.md).

Category bar, box plot, range bar and radar series draw value labels: the
strings of `labels.text`, drawn as given. `format_labels`,
`format_box_plot_labels` or `format_radar_labels` writes them into the
series; call it again after editing the values or the format. A label sits
at the bar end, past the top of the box or outside the vertex, moved by
`labels.offsets`. A label is picked by `ChartMut::pick_data` as
`PickedData::ValueLabel` (series and category), selected through
`PickedDataRef::ValueLabel` (its frame is outlined) and dragged with
`SeriesConfig::drag_value_label`; its id for hosts is
`data_config::value_label_id(series_id, index)`. See Value labels in the
[interaction guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/INTERACTION.md).

```rust
use renderer::config::Category;
use renderer::default::default_config;

let mut cfg = default_config();
cfg.bottom_x.categories = Some(vec![
    Category::new("north", "North"),
    Category::new("south", "South"),
].into());
assert_eq!(cfg.bottom_x.data_range(), (-0.5, 1.5));
assert_eq!(cfg.bottom_x.validate_categories(), Ok(()));
```

## Column kinds and row sets

Per-point data enters only through `ColumnSource` (rule 5). Besides plain
columns (`add_column`, `upsert_column`) and records (`upsert_record`), the
pool holds these column kinds, each registered by its own call, resident
only (a streamed id is refused), and refused by a build without its feature:

| Call | Source | Drawn by |
|---|---|---|
| `upsert_ragged(id, &RaggedSource { values, offsets })` | Groups of values with offsets | Box plot outliers and violins, polygon series (`polygon`) |
| `upsert_triangles(id, ..)` | Triangle vertex indices | Triangle meshes |
| `upsert_tree(id, &TreeSource { parent })` | One row per node in pre-order, its parent's row or `TREE_ROOT` | Tree series (`hierarchy`) |
| `upsert_fish(id, &FishSource { rows, times })` | One row per clone: its parent and its fraction at each time | Fish series (`hierarchy`) |
| `upsert_flow(id, &FlowSource { from, to, weight })` | One link per row | Sankey and chord ribbons (`ribbon`) |
| `upsert_row_set(id, &RowSetSource { rows })` / `remove_row_set(id)` | Row indices of a series, any order | `SeriesConfig::highlight_rows`, `SeriesConfig::draw_order` |

Each call reads its sources once, in row order, and keeps on the CPU only
what its rustdoc names (a tree's and a flow's layout record live in the
pool too). [BIO.md](BIO.md) shows each kind in use.

Rows leave and enter charts without a copy kept by the renderer:

- `ChartRef::selected_rows(series)` (and `MonotonicChartRef::selected_rows`)
  yields the rows a series has selected, borrowed from `picked_data`.
- `ChartMut::select_region(RegionSelectRequest::new(series, region,
  display_panel_px, display_scale))` (feature `region_select`) tests every
  row of one series against a `SelectionRegion::Lasso` or `Box` in canvas
  pixels on the GPU and resolves (`resolve`, `resolve_blocking`,
  `try_resolve`) to a `RowSelection` the host owns: one bit per row, with
  `len`, `contains`, `rows`, `step`, `from_rows` and `combine`
  (`SelectionMode::Replace`, `Add`, `Subtract`, `Intersect`). A
  `RowSelection` is a `ColumnSource` and uploads as a row set. The cost
  grows with rows times vertices and is not capped (rule 10).
- The `bio` builders (`renderer::bio`) write a `Config` and its series from
  registered column ids; they read only the columns' cached statistics and
  return `(Chart, Vec<SeriesConfig>)` for the calls above
  ([BIO.md](BIO.md#one-call-per-chart-figgy_rendererbio)).

## Native edit, pick and export workflow

1. Create one `RendererDevice` from the host's matching wgpu device/queue handles
   and one `Renderer` from it (`Renderer::try_new`). Register a radial chart on it
   with `register_radial_chart(chart)`, which stores its document.
   Window helpers are optional; a headless application does not need a window.
2. For Cartesian charts, upload columns, build `Chart`/`SeriesConfig`, create a
   `ChartView` and a `ChartStyle` for each series, then use `prepare` +
   `paint_prepared`, or the panel export helpers. Renderer-managed chart
   IDs instead use `register_chart`, `ChartMut::set_config`/`ChartMut::set_series` and
   `prepare_registered`; editing an unrelated local `Config` does not edit that ID.
   For the radial chart, edit the stored document with `radial_chart(id)?.set_chart` or `edit_chart`, then `prepare`. Normal edits do not require `clear_cache`.
3. Hit-test the frame currently displayed. The radial chart picks its slices
   on the GPU (`frame.pick(p)` returns a ticket, `resolve()` reads the slice
   back). Its title, slice labels and plot area use `frame.decorations()`, a
   `HitMap<RadialChart>` queried with the chart it was prepared from
   (`frame.decoration_at(&chart, p)`). All take chart-local logical pixels. Cartesian decorations use
   `HitMap::for_active_layer(&config)`, or `ChartView::hit_test_active_layer` to
   include annotations, in the pixels of the config the view was refreshed with.
   Cartesian data picks address a registered chart ID: `ChartMut::pick` /
   `ChartMut::pick_data` take a `GpuPickRequest` with a physical canvas position,
   the physical display panel, the display scale and `max_distance_px`. Do not
   mix these coordinate conventions.
4. Store the target in the model and edit its values/styles or decoration layout.
   A registered chart's decorations are dragged on its stored document: copy
   `renderer.chart(id)?.config()`, hit-test it with
   `HitMap::for_active_layer(&config)`, apply the element's `drag_by` or
   `resize_by` to the copy, and store it with `ChartMut::set_config`
   (`examples/winit_simple.rs` drags the same way on a `Chart` it owns).
   For Cartesian charts, refresh the view's changed axes/decorations and rebuild
   affected caller-owned styles as described below, then prepare, draw and submit.
   A radial chart updates its derived resources in `prepare`.
   A stored frame is not a live view of the model.
   For a resize that may fail layout validation, prepare a trial model before
   replacing the displayed model. The host requests frames and advances animations.
5. Export the same model state to RGBA/PNG. Selection and hover emphasis are model
   state; clearing them or exporting another copy changes the output. A
   radial raster export reads the document the renderer stores and draws the
   selected decoration's selection box (and a selected annotation's handles)
   as the screen does; its SVG and PDF exports never draw them. To hide only
   the handles in a raster export, take `decorations.selected` with
   `radial_chart(id)?.edit_chart(|c| c.decorations.selected.take())?`, export,
   then put it back with `edit_chart`; data selection, offsets and `data_area`
   stay as they are. Cartesian exports never draw decoration selection boxes.
   The caller stores PNG bytes.
6. Release obsolete frame references. Custom render-pass hosts prepare inside
   `Renderer::begin_frame()` and drop the `FrameGuard` after submitting or
   discarding their commands (or call `end_gpu_frame`). A
   `prepare*` outside a frame, a radial chart's included, retires what earlier frames left, so a
   missed boundary keeps about one frame of retired resources instead of
   leaking them (USAGE "Frames").
   Cartesian window drawing and panel export handle their own submission boundary;
   submit pending external commands before invoking those helpers. Native hosts
   poll the device to process completion callbacks. Retained frames retain resources.

### Cartesian edits: update the derived inputs before preparing

`ChartView` holds rasterized axes, grid and decorations. `ChartStyle` holds GPU
style data derived from a `SeriesConfig`. `prepare` redraws a view's raster
itself when its chart changed (#265); it does not rebuild the caller's styles.

| Change | Required work before the next `prepare` |
| --- | --- |
| Axis range, ticks, grid, title, legend, decoration layout or panel size | Nothing: edit the `Chart` (its setters or `config_mut`) and `prepare` redraws the view, because every such edit moves the chart's raster stamp. To show a selection, `chart.select(Some(element_id))`: the renderer draws the box from the element's own placement, and `selection_box(chart, element_id)` returns the same box for host UI. `refresh_axis` serves a host that draws the raster itself. |
| Series appearance, mapped styles or series identity | Recreate the affected `ChartStyle` with `create_style_for_series`, or its scaled variant at the display scale. Refresh decorations too if labels or legend appearance changed. |
| Column values | Finish the upload/upsert before preparing. Refresh axes/decorations if the edit also changes their config. |
| Annotation items or annotation selection only | Call `refresh_annotations(view, chart, panel_rect, selected)`; it leaves the axis and decoration textures alone. A `refresh_axis*` call redoes the annotation layer too. Toggling `annotations.visible` only skips the composite and needs no raster refresh. |
| Renderer-owned chart ID | Commit edits with `ChartMut::set_config` / `ChartMut::set_series` (and the selection with `ChartMut::set_selection`), then call `prepare_registered`: it redraws the caller-owned view from the stored chart, its display placement and its selection, and maintains the series-style cache itself. |

`prepare` updates transforms and derived GPU data and redraws a stale view; it
does **not** recreate the `ChartStyle` values supplied by the caller. A view is
stale when its chart's raster stamp, panel rectangle, scale or the font
generation differ from the ones it was drawn with; an unchanged frame reuses
the view and uploads nothing. `update_transform` alone leaves axis labels and
the grid unchanged.

After a prepare that redrew the view, read
`view.render_warnings()`. It lists, as `RenderWarning`s, the annotations the new
raster skipped and the tick settings it could not draw as written: for example a
`major_spacing` drawn at automatic spacing or a clamped `minor_count` (limits in the
[configuration reference](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md)).
`create_chart_view` and every successful refresh re-derive the list from the
chart they rasterized, so it changes on dirty-driven raster refreshes and never
per frame. To report only changes, compare it with the list read after the
previous refresh; a NaN `requested` value compares unequal to itself.

This helper shows the caller-owned path after a series-style edit at scale 1.
It rebuilds every style; `prepare` redraws the decorations if the chart
changed. A host can rebuild only the affected styles; an axis-only edit can
reuse them all. Submit or discard commands using the previous frame
**before** calling it.

```rust,no_run
use renderer::{
    Chart, ChartDrawItem, ChartStyle, ChartView, FiggyError, PreparedFrame,
    Renderer, Series, SeriesConfig,
};

fn prepare_after_series_edit(
    renderer: &mut Renderer,
    chart: &Chart,
    view: &mut ChartView,
    configs: &[SeriesConfig],
) -> Result<(Vec<ChartStyle>, PreparedFrame), FiggyError> {
    let styles = configs.iter()
        .map(|config| renderer.create_style_for_series(config, renderer::StyleOptions::new()))
        .collect::<Result<Vec<_>, _>>()?;
    let series: Vec<_> = configs.iter().zip(&styles)
        .map(|(config, style)| Series { config, style })
        .collect();
    // Redraws the view's raster first when the chart changed since it was
    // drawn.
    let frame = renderer.prepare(&mut [ChartDrawItem {
        view,
        chart,
        series: &series,
    }])?;
    // Store the styles for later frames, paint this token, then submit.
    Ok((styles, frame))
}
```

Panel export helpers build their own scaled view and styles from the supplied
configs. A correct PNG does not establish that a separately displayed view has
been refreshed. Apply the same model edits to both paths. A `Config` with
`overlays` is exported as a whole by the `export_*` methods with `ExportScope::Document` (every
layer composited in order, every layer's decoration above every layer's data). A document with `subplots` (more charts, each with
its own axes) exports the union of every chart area (`Config::document_area`),
and a display fits that union with `display_config_for_surface`. The
panel exports (`ExportScope::Panel`) render only the parent chart's own base layer in its
`chart_area`; the two are byte-identical for a document without overlays or
subplots. See the
[overlay layer contract](https://github.com/shim9610/figgy/blob/master/crates/renderer/INTERACTION.md#overlay-layers) and
[subplots](https://github.com/shim9610/figgy/blob/master/crates/renderer/INTERACTION.md#subplots).

### Radial chart example

This radial example accepts the host GPU pair, selects from a displayed frame,
changes a slice color and exports the resulting model. It is compiled as a doctest;
the [`radial_editor`](https://github.com/shim9610/figgy/blob/master/examples/egui/examples/radial_editor.rs)
example in the egui example crate demonstrates render-pass submission and pointer
events.

```rust,no_run
use renderer::{Color, RadialChart, RadialSlice, Renderer, RendererDevice};

async fn edit_and_export(
    gpu: RendererDevice,
    pointer: [f32; 2], // chart-local logical pixels
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    // The column pool holds Cartesian data; a radial chart uses none.
    let mut renderer = Renderer::try_new(gpu, wgpu::TextureFormat::Rgba8Unorm, 64 * 1024)?;
    let mut chart = RadialChart::new().with_slices(vec![
        RadialSlice::new("A", 30.0, Color::from_rgb8(40, 140, 200)),
        RadialSlice::new("B", 70.0, Color::from_rgb8(220, 160, 60)),
    ]);
    // The drawn label strings are written at edit time.
    chart.format_labels();
    // The renderer stores the document (#512).
    let id = renderer.register_radial_chart(chart)?;
    let displayed = renderer.radial_chart(id)?.prepare((800, 600), 1.0)?;
    // The radial chart picks on the GPU: request, then resolve.
    let picked = displayed.pick(pointer)?.resolve().await?;
    renderer.radial_chart(id)?.edit_chart(|chart| {
        chart.interaction.selected = picked;
        chart.slices[0].color = Color::from_rgb8(50, 180, 150);
    })?;
    // Export prepares the edited document at the requested resolution (1600 x 1200).
    let image = renderer
        .radial_chart(id)?
        .export_rgba((800, 600), renderer::ExportOptions::document(2.0))
        .await?;
    drop(displayed);
    renderer.end_gpu_frame();
    Ok(renderer::encode_png(&image)?)
}
```

## Errors

Every operation returns `FiggyError`, the radial chart's included: its own
refusals are `FiggyError::Radial(RadialError)` (an invalid chart, a budget
refusal, a GPU failure reported as text), and a lost device is
`FiggyError::DeviceLost` as for every chart. Handle validation/layout/budget errors before replacing the
last valid display.

A refused rule is a value, not a string ([#215](https://github.com/shim9610/figgy/issues/215)):
`FiggyError::InvalidConfig { field, kind }`, `FiggyError::InvalidSeriesConfig
{ series_id, kind }`, the model's `ConfigError { series_id, field, kind }`,
`FiggyError::Radial(RadialError::Invalid(kind))` and every model `validate` method carry a
`RuleKind`, one `#[non_exhaustive]` enum for the model and the renderer. A
host matches the rule it reacts to, for example
`Err(FiggyError::InvalidSeriesConfig { kind: RuleKind::PolarImage, .. })`;
rules that report ids, counts or lengths carry them as fields
(`RuleKind::CategoryBarColumnLength { column, len, categories }`).
`RuleKind`'s `Display` is the error's message sentence, and
`RuleKind::code` is the variant's name, the stable string the
browser product puts in a thrown error's `code`. A rule checked while JSON is
deserialized surfaces as the deserializer's error, whose text is the same
sentence followed by the position.

`WindowedRenderer::pick_window_point`, `pick_window_data`,
`compile_window_pick_pipelines` and `compile_window_data_pick_pipelines` place the
chart as its draws do ([#469](https://github.com/shim9610/figgy/issues/469)):
the display set with `ChartMut::set_display` (fitted to that surface, or held by
`ChartMut::hold_display`), or the stored document at scale 1 when no display is
set, as `ChartRef::display_config` returns it. The window's own surface size
plays no part, so a cursor on drawn ink picks that datum.

Every `Renderer`, `WindowedRenderer` and `MonotonicChart` call returns
`FiggyError` ([#497](https://github.com/shim9610/figgy/issues/497)). The
errors of the parts it is built from are its sources: `FiggyError::Pool`
(`AllocError`), `GpuPick` (`GpuPickError`), `GpuExtent` (`GpuExtentError`)
and `Radial` (`RadialError`), each with a `From` impl, so `?` converts them.
The pick and fit tickets (`GpuPickTicket`, `NearestPickTicket`,
`GpuDataPickTicket`, `AutoFitAllTicket` and the extent tickets) keep their
own error, which `?` converts the same way.

Picking enables itself on the first pick that needs it (#498): a host that
never called `enable_gpu_picking` gets no `GpuPickError::PickerDisabled`.
A pick that reads the drawn ink before the chart's first on-screen prepare
(`prepare_registered`, `prepare_monotonic`, `draw_registered`,
`draw_monotonic`) is refused with `FiggyError::NotPrepared { id }` instead of
hitting nothing: `ChartMut::pick`, `MonotonicChart::pick` and
`WindowedRenderer::pick_window_point` always read it, and `pick_data` /
`pick_window_data` read it when the chart has a line or scatter series. A
typed pick of bars, boxes, fields, meshes or a 3D chart answers before the
first prepare; `pick_nearest` reads no ink.

A lost device is one typed variant on every call
([#469](https://github.com/shim9610/figgy/issues/469)): `FiggyError::DeviceLost
{ reason }` from the renderer's calls, the picks included (`ChartMut::pick`,
`pick_window_point`), and `GpuPickError::DeviceLost { reason }` from a pick
ticket's `try_resolve`, `resolve` and `resolve_blocking`. A pick error
converted into a `FiggyError` (`From<GpuPickError>`) is
`FiggyError::DeviceLost` again, so a host handles the loss in one place: it
recreates the device and the renderer. The radial chart's calls report the
loss the same way ([#512](https://github.com/shim9610/figgy/issues/512)):
each checks the device health first, and a radial pick or export readback
that finds the device lost returns `FiggyError::DeviceLost`, not
`RadialError::Gpu`.

`WindowedRenderer::draw` and its siblings return
`FiggyError::SurfaceAcquireFailed { kind, reason }` when no surface texture
can be acquired. `kind` (`SurfaceAcquireKind`) says what the host does:

| `kind` | wgpu status | Host action |
| --- | --- | --- |
| `Skip` | `Timeout`, `Occluded`, or `Validation` (an error the device has not reported otherwise) | Skip the frame; the next draw tries again. |
| `Reconfigure` | `Outdated` after one reconfiguration | The draw already reconfigured the surface once at its configured size and acquired again; call `resize` with the window's current size and draw again. |
| `Lost` | `Lost` | Call `replace_surface(window, size)` with the window and its current size, then draw again. The device, the column pool, the charts, their views and caches are kept. If it fails, drop the `WindowedRenderer` and build a new one for the window (`Renderer::for_window`), then register its columns and charts again. |

A lost device reports `FiggyError::DeviceLost` instead, before any acquire;
the host then rebuilds the renderer.

`WindowedRenderer::replace_surface(target, size)`
([#474](https://github.com/shim9610/figgy/issues/474)) creates a surface
from `target` on the renderer's `instance()`, checks that the renderer's
`adapter()` can present to it, and configures it at `size` as `resize`
does: the MSAA target and the pipelines' target follow the new surface's
format, so a different format rebuilds the pipelines. It fails with
`FiggyError::DeviceLost` on a lost device, `SurfaceCreationFailed` when the
surface cannot be created or the adapter cannot present to it, and
`SurfaceConfigurationFailed` when it cannot be configured; on each of these
the renderer is left as it was, the old surface in place. The old surface is
dropped only after the new one is configured. Chart areas are the host's, as
after `resize`.
`examples/winit_simple.rs` handles each kind.

## Construction and prewarming

Construction and full Cartesian prewarming are separate operations:

| Entry point | Work performed |
| --- | --- |
| `Renderer::try_new` | Validate device capabilities and create the initial column pool, shared layouts/sampler, shader modules, unit quad and axis pipeline. The optional resident data and style, path-length (dash) scan, fit reduction, contour-label and picking pipelines are created on first use. |
| Native `for_window(target, size, WindowOptions)` / `for_window_blocking` | Create and retain instance/adapter/device/queue, configure a surface and optional MSAA target, then initialize the same base renderer resources. `WindowOptions` holds the column pool's initial size, the shader set, the adapter preference and the startup observer. |
| Browser `for_window` with `FirstFrame::AfterWarmup` (the default) | In addition to window setup, await temporary JavaScript warmup pipelines for the Cartesian render entries. Those temporary pipelines are discarded; they do not populate the renderer's retained optional caches. |
| Browser `for_window` with `FirstFrame::Immediately` | Start on `WindowOptions::shader_set` and await no pipeline compile: create the fullscreen textured pipeline directly, issue the asynchronous compile of every resident render pipeline at once and return while the browser compiles them. Native ignores `FirstFrame`. It installs no preparation group. |
| `headless(HeadlessOptions)` / `headless_blocking` | A renderer with its own device and no window (`helpers` feature). |
| `prewarm_all(PrewarmOptions)` / `prewarm_all_blocking` | Compile and retain the resident Cartesian graphics/style pipelines, contour-label compute, path-length scans, fit reduction and GPU picking machinery for the current renderer/target generation. |

### Sample counts

Each constructor fixes the sample count of the pass the host draws into
(`Renderer::target_sample_count`). The charts are antialiased on every
constructor ([#986](https://github.com/shim9610/figgy/issues/986)):

| Constructor | Host's pass | Charts drawn at |
| --- | --- | --- |
| `Renderer::try_new`, `try_new_async`, `headless`, `headless_blocking` | 1 sample | The device's preferred count for the format: 4 where the format can multisample and resolve at 4, else 2, else 1. Above 1, every chart a prepare returns is drawn offscreen at that count, resolved, and `paint_prepared_to` blits it into the host's pass at its place, cut by the target and the clip. At 1 the charts are drawn directly. |
| Native `for_window` / `for_window_blocking`, browser `for_window` | The preferred count, chosen the same way, for the surface's format; the window keeps a multisampled target at it | The same count, directly into the window's pass. |

A host that draws into its own surfaces makes them at
`target_sample_count()` (1 for the `try_new` family). On an Apple GPU the
data of a flat panel is drawn in four 1-sample passes instead of at 4x
([#978](https://github.com/shim9610/figgy/issues/978)), on both rows.
Exports choose their own count the same way and do not depend on the
constructor. Radial and map frames are drawn into the host's pass at its
count. A renderer whose streaming runtime is configured draws its charts at
the host's count, as before, because the runtime draws into the host's
targets (rule 8).

Drawing offscreen costs, per chart of a 1-sample host, a multisampled twin
of each panel's cached composite and the chart-sized resolved texture a
held `PreparedFrame` keeps; the multisampled draw target is shared by every
chart of the same size. A host that prepares every frame redraws that
offscreen texture each time; one that paints a `PreparedFrame` again does
not.

Normal preparation creates missing pipelines lazily. To move that work before
first use, await `prewarm_all`, or compile and install the required detached
preparation groups described below. Repeating prewarm reuses installed caches
while they remain valid; changing the target format or sample count can require
new target pipelines. Shader-module creation and temporary browser warmup can
still involve driver compilation work during construction.

Full prewarm does not prepare future chart data, views, series styles, label
atlases or result buffers, and is not a guarantee of allocation-free or
compilation-free first drawing. The radial pipelines are outside this prewarm
scope: the renderer creates them with its first `register_radial_chart` (or
`register_radial_chart_async`, which compiles them through the browser's
asynchronous compiler). The nonresident matrix/tile streaming pipelines are
outside it too.

## Async calls and their blocking twins

One rule covers every call that waits for the GPU (#498): it is an `async fn`
on every target, and native has one `_blocking` twin of it, with the same
arguments and result, where a host needs one. No call carries an `_async` or
`_observed` suffix: the startup observer is a field of the call's options
struct. A call that never waits (a prepare, a draw, an edit, a pick
submission) is a plain `fn`; its result is awaited through the ticket it
returns.

| Async (every target) | Native twin |
| --- | --- |
| `Renderer::for_window(target, size, WindowOptions)` | `for_window_blocking` |
| `Renderer::headless(HeadlessOptions)` | `headless_blocking` |
| `Renderer::try_new_async`, `register_radial_chart_async` (the browser's async compile) | `Renderer::try_new`, `register_radial_chart` |
| `RendererDevice::request(&adapter)` | none: `RendererDevice::new` / `blocking` bundle a device the host requested |
| `gpu::request_adapter`, `gpu::request_adapter_for_surface`, `gpu::request_device` | `request_adapter_blocking`, `request_adapter_for_surface_blocking`, `request_device_blocking` |
| `prewarm_all(PrewarmOptions)` | `prewarm_all_blocking` |
| `enable_gpu_picking(PickingOptions)` (a warm-up: the first pick enables picking) | `enable_gpu_picking_blocking` |
| `ensure_errorbar_extent_engine()` | `ensure_errorbar_extent_engine_blocking` |
| `export_rgba` / `export_png` / `export_svg` / `export_pdf` / `export_bytes` | each `_blocking`, plus `save_blocking` and `save_as_blocking` |
| `release_unused_pool_memory`, `read_column_words`, `wait_submitted_work` | each `_blocking` |
| `WindowedRenderer::first_frame_ready` | `first_frame_ready_blocking` |
| `ticket.resolve()` (pick, nearest, data pick, extent and fit tickets) | `resolve_blocking`; `try_resolve` checks without waiting |
| `PipelinePreparation::compile` | `compile_blocking`; `series_ready` and `pipelines_ready` wait for the browser's background compiles |
| `ChartMut::compile_pick_pipelines` / `compile_data_pick_pipelines`, `WindowedRenderer::compile_window_pick_pipelines` / `compile_window_data_pick_pipelines` | none: browser only, they move compiles off the page's thread |

**Which device bundle answers an async wait.** `RendererDevice::new` and
`RendererDevice::request` start a poll thread on native, so both forms work
on every renderer built from them. `RendererDevice::blocking` starts no
thread: on it the `_blocking` twins work and an awaited wait fails with
`FiggyError::AsyncWaitUnavailable` instead of never completing. The split is
documented rather than typed: a renderer type per bundle kind would double
every signature for a choice a host makes once, at startup.

## Chart handles

A registered chart is read and edited through a handle (#498), the way
`MonotonicChart` groups a monotonic chart's calls:

- `renderer.chart(id)?` is a `ChartRef<'_>`. `config()`, `series()`,
  `selection()`, `render_stamp()`, `view_state()` and `display_config()`
  return plain values, since the handle exists only for a chart the renderer
  holds; `series_draw_info(series_id)`, `active_layer()`,
  `begin_fit_commit()` and `begin_auto_fit_all(padding)` return `Result`.
  The reads borrow the renderer, not the handle:
  `let config = renderer.chart(id)?.config();` is a `&Config`.
- `renderer.chart_mut(id)?` is a `ChartMut<'_>`: `set_config`, `set_series`,
  `set_state`, `set_display`, `hold_display(DisplayHold)`,
  `set_view_state`, `set_selection`, `set_snap_guides`, `step_selection`,
  `set_active_layer`, `place_feynman_vertices`, `drag_feynman`,
  `fit_link_exits`, `fit_radial_labels`, `prepare_picking`, `pick`,
  `pick_nearest`, `pick_data`, the browser's `compile_pick_pipelines` /
  `compile_data_pick_pipelines`, `remove_column_with_config`,
  `begin_replace_columns`, `begin_replace_sources`, `commit_column_uploads`
  and `remove`.
- `renderer.monotonic_chart(id)?` (a `MonotonicChart`) edits a monotonic
  chart and `renderer.monotonic_chart_ref(id)?` (a `MonotonicChartRef`)
  reads it: `config`, `series`, `selection`, `needs_source`, `kept_point`,
  `display_config`, `render_stamp`, `series_draw_info`.
- `WindowedRenderer::pick_window_point(id, ..)` and `pick_window_data(id, ..)`
  stay on the windowed renderer: they place the chart in the window's own
  pixels.

Both handles refuse an unknown chart with `FiggyError::UnknownChart` when
they are made; every call on them validates, reports and invalidates as the
registry always has.

**The streaming calls are not part of the chart handle.**
`begin_streaming_chart`, `request_auto_streaming_chart*`,
`auto_stream_chart_step`, `stream_chart_step`, `cancel_streaming_chart*`,
`stream_status`, `view_residency_status`, `set_stream_chunk_budget`,
`interrupt_render`, `request_stream_auto_fit` and the `begin_stream_*`
operations take a `ChartId` on `Renderer` on purpose: streaming is frozen
(rule 8), and #498 changed only the streaming signatures it names.

## Input structs: constructors and literals

The options structs a call takes (`WindowOptions`, `HeadlessOptions`,
`PrewarmOptions`, `PickingOptions`, `ViewOptions`, `StyleOptions`,
`AxisRefresh`, `AnnotationRefresh`, `ExportOptions`, `GpuPickRequest`,
`StreamedAdmission`, `AutoFitCommit`) are `#[non_exhaustive]`: a host builds
them with `new()` (or a named constructor) and `with_*` setters, so a new
field never breaks it. `FitScope::new(layer)` (with `with_axes`,
`with_linked`, `with_keep`) and `FitAxisRef::new(layer, axis)` construct
the scoped fit's inputs. These stay plain structs built with a literal, on
purpose:

| Struct | Why a literal |
| --- | --- |
| `ChartDrawItem`, `RegisteredChartDrawItem`, `MonotonicChartDrawItem`, `Series` | A frame's borrow bundle: every field is required and names what the frame draws, and a new field would be an input every host supplies anyway. |
| `RaggedSource`, `RecordSource`, `TriangleSource` | A borrowed view of host data, field for field; no field has a default. |
| `FitExtent`, `FitAxes` | Values the fit reads and returns, compared and folded by the host (`FitExtent::EMPTY`, `FitAxes::ALL`); their fields are their meaning. |
| `FitScope`, `FitAxisRef` | Literals keep working; the constructors above are the form that survives a new field. |
| `GpuSeriesExtentColumnIds`, `ResidentAdmissionRequest` | Every field is required by the call that takes them. |
| `StreamingChartOptions`, `StreamingLimits`, `StreamSourceBinding`, `StreamRangeSourceBinding`, `StreamColumn`, `AutoStreamRange`, `AutoStreamSourceVersion` | Streaming inputs, frozen by rule 8. |

## Pipeline cache (native)

A native host can keep the pipelines' compiled form between runs, so a
second run creates them faster (#478). figgy never reads or writes a file:
the host saves and loads bytes.

| Call | Effect |
| --- | --- |
| `gpu::request_device` / `request_device_blocking` | Ask for `Features::PIPELINE_CACHE` whenever the adapter has it. `RendererDevice::request` and the window constructors open their device this way. |
| `RendererDevice::new` / `blocking` | Start the bundle with an empty pipeline cache when the device has the feature, none otherwise. Every renderer built from the bundle creates its pipelines through it. |
| `RendererDevice::with_pipeline_cache(Some(bytes))` | Load a cache an earlier run saved for the same adapter and driver. Bytes wgpu cannot use (another adapter, driver or wgpu version, truncated, not a cache) are discarded and the cache starts empty. No effect without the feature. |
| `RendererDevice::without_pipeline_cache()` | Create the pipelines with no cache. |
| `RendererDevice::pipeline_cache_data()` | The cache's current bytes to save, or `None`. |
| `RendererDevice::pipeline_cache_key(&adapter_info)` | A file name per adapter and driver (`wgpu::util::pipeline_cache_key`), `None` where the backend has no pipeline cache. |

```rust,ignore
let key = RendererDevice::pipeline_cache_key(&adapter.get_info());
let saved = key.as_ref().and_then(|k| std::fs::read(dir.join(k)).ok());
let gpu = RendererDevice::new(device, queue)?.with_pipeline_cache(saved.as_deref());
let mut renderer = Renderer::try_new(gpu.clone(), format, pool_bytes)?;
// ... draw ...
if let (Some(k), Some(bytes)) = (key, gpu.pipeline_cache_data()) {
    std::fs::write(dir.join(k).with_extension("tmp"), &bytes)?;
    std::fs::rename(dir.join(k).with_extension("tmp"), dir.join(k))?; // atomic
}
```

- **Effect on pictures:** none. The cache decides how fast a pipeline is
  created, never what it draws. `tests/pipeline_cache.rs` exports the
  catalogue scenes at 1x and 2x with no cache, an empty one, a saved one and
  unusable bytes, and compares them byte for byte.
- **When to save:** the cache grows as pipelines are created, so save it once
  the charts have drawn (after a first frame, on exit). A renderer keeps the
  cache of the bundle it was built from. A renderer's
  `renderer_device()` returns that bundle, so a window renderer's cache is
  saved through `renderer.renderer_device().pipeline_cache_data()`.
- **Host devices:** a host that opens its own device adds
  `adapter.features() & wgpu::Features::PIPELINE_CACHE` to its descriptor's
  `required_features`. `examples/egui/examples/egui_embed.rs` does this for
  eframe's device and loads and saves the cache.
- **Platforms:** wgpu implements pipeline caches on Vulkan only. DX12, Metal
  and the browser keep their drivers' and browser's own caches, and the calls
  above have no effect there. On DX12 a run therefore compiles every pipeline
  it creates again, through DXC or, when wgpu finds no DXC, the much slower
  FXC: see [Windows (DX12) shader compiler](USAGE.md#windows-dx12-shader-compiler). How much a driver stores varies: Mesa's
  lavapipe stores only a header in its Vulkan pipeline cache (it relies on
  Mesa's own disk cache), so lavapipe gains nothing from it.
- **Not cached:** streaming pipelines (rule 8), the exact pick pipelines that
  only streamed screens use, the standalone column pool's expansion kernel
  (`GpuAllocCtx` carries no cache), and the standalone public constructor that
  takes a bare `wgpu::Device` (`GpuErrorbarExtentEngine::new_observed_async`).

## DX12 shader packs (native, `dxil-pack`)

On DX12 every run compiles every pipeline it creates (see above). An app
developer can compile the shaders their app uses once and ship them (#975,
[DXIL_PACK.md](DXIL_PACK.md)). Off by default; figgy ships no compiled
shaders.

| Call | Effect |
| --- | --- |
| `dxil_sources(\|\| { ... })` | Record the stages figgy creates on the calling thread inside the closure, as HLSL written exactly as wgpu-hal writes it. Returns the source file's bytes. Run it in a development program or test, on DX12 for a complete pack. |
| `figgy-dxil build app.dxilsrc -o app.dxilpack [--dxc <path>]` | The `figgy-dxil` command: DXC compiles every recorded stage; the pack holds the signed DXIL. |
| `RendererDevice::with_dxil_pack(pack)` | Create every stage the pack holds from its DXIL. `pack: &'static [u8]` is read in place. No effect (one `log::warn!`) off DX12, without `Features::PASSTHROUGH_SHADERS` or for a pack of another release. |

- **Effect on pictures and picks:** none. A stage the pack does not hold, a
  damaged entry and a stage D3D12 refuses compile from WGSL.
  `tests/dxil_pack.rs` compares exports at 1x and 2x and picks byte for byte.
- **Host devices:** `Features::PASSTHROUGH_SHADERS` is experimental in wgpu
  30. figgy's own device requests ask for it on DX12 with the feature on; a
  host device adds it and `ExperimentalFeatures::enabled()` to its own
  descriptor.
- **Releases:** a pack is used only by the figgy and wgpu-hal releases it
  was recorded with; record and build again after an upgrade.

## Ownership and frame validity

`RendererDevice` holds `Arc` handles to a device and queue created together.
The host may share them across renderers. Their originating device must match;
wgpu exposes no general parent-device identity check for a queue. Window helpers
also retain the instance, adapter and surface needed for their own lifetime.

`Renderer::begin_frame()` returns a `FrameGuard<'_>` that derefs to the
renderer and ends the frame (`end_gpu_frame`) when dropped. Inside it,
`prepare*` retires nothing; outside one, each `prepare`, `prepare_registered`,
`prepare_monotonic` and radial chart `prepare*` first retires the batch earlier
calls left. A guard
opened through an open frame's guard ends nothing. `end_gpu_frame` is
idempotent and closes only this renderer's frame.

The open frame belongs to the device bundle, not to one renderer (#512):
while any renderer built from the same `RendererDevice` holds a guard open,
no renderer of the bundle retires anything, neither through its `prepare*`
or its exports, nor through its own `end_gpu_frame`.
The batch waits for the last open frame on the bundle to end. A guard that is
never dropped (`std::mem::forget`) therefore holds retired memory for the
whole bundle until `end_gpu_frame` is called on its renderer or the renderer
is dropped.

`Renderer::frame_held_prepares()` reports how many prepares inside the open
frame found retired resources still waiting for a boundary, and 0 when no
frame is open on the bundle. A frame open on another renderer of the bundle
(a forgotten guard, for instance) makes this renderer's prepares count too. A frame retires nothing until it ends, so a host that keeps a guard
open across frames sees the count grow with every redraw, and its retired
bytes with it. One frame that prepares each panel on its own reaches at most
its panel count. Opening a frame, dropping its guard, `end_gpu_frame` and a
prepare that retires reset it. It is a report, not a limit: no prepare is refused at any count.

Cartesian `PreparedFrame` validity depends on captured renderer resources and
revisions. If painting returns `StalePreparedFrame`, rebuild the inputs and
prepare again. A radial chart frame (`Arc<RadialFrame>`) owns an immutable GPU snapshot:
keeping it alive keeps its resources alive even after the current model changes.
Do not retain every historical frame in a live-edit loop.

## GPU memory accounting and budget scope

`gpu_memory_usage()` reports the ledger of the device bundle a renderer was
built from: its radial charts and its Cartesian charts alike. Every `Renderer`
and `WindowedRenderer` built from one `RendererDevice` or its clones charges
that one ledger, column pools included, so each of them reports the same
total. Live and retired bytes both
count.
Dropping the final tracked owner retires its resources; a submission boundary
captures them, and GPU completion releases their handles and byte credits.
`end_gpu_frame()` (or dropping a `FrameGuard`, or a `prepare*` outside a
frame) alone does not make those bytes available for reuse.

`set_memory_budget` sets the device bundle's budget: one allocation policy,
shared by every renderer built from the bundle, used by checked allocation and
admission paths, including pool growth, and the radial charts' frames and
exports. It is **not a hard ceiling on all GPU
memory** or an interception of every device allocation. The initial pool is
created before a budget is set. Lowering the budget does not shrink or evict
resources: the setter applies the policy and returns `Some(current_total)` if
the tracked total already exceeds it, otherwise `None` (also when disabling it).

The regular ledger excludes the lazy `DrawStyle::Milkyway` / `DrawStyle::Constellation`
textures (PSF, planet atlas, blackbody LUT and ring strip); streaming export admission separately
checks their known payload size. CPU allocations, final RGBA/PNG bytes, host-owned
GPU targets, renderers built from another `RendererDevice` and shader/pipeline/driver internals are
also outside this report. Counts describe requested tracked bytes, not measured
physical VRAM residency. Admission checks do not reserve future allocations.

Build one `RendererDevice` per device and one `Renderer` from it: it draws
the Cartesian and the radial charts, so one budget and one frame boundary
cover them all. A host that needs a second renderer on the device (another
target format, say) clones the bundle, and the one budget bounds both. When a device also serves other bundles or host
allocations, leave headroom for them and for untracked resources. Device limits and a passing budget check do not
guarantee driver allocation success; handle allocation failure and device loss.
A host that holds only a built renderer, such as a `WindowedRenderer` from
`Renderer::for_window`, gets its bundle back with `Renderer::renderer_device()`
(#313): a renderer built from it shares the device, the queue, the
device-loss record, the ledger, the budget and the open frame (#512). `WindowedRenderer::instance()`
and `adapter()` give the handles another surface on that device is created
and configured from. Dropping any of these renderers or bundles never destroys
the device while another of them holds it. In the browser, the last holder of
a device figgy requested itself (`RendererDevice::request`, a windowed or
headless renderer) destroys it on drop, after the work submitted on it (#322);
a device from `RendererDevice::new` stays the host's and is never destroyed.

## Render targets, coordinates and output

Radial chart frames require a target with the prepared physical size, the renderer's
format and sample count 1. `draw` sets viewport/scissor to that target. For a host
UI subregion or a multisampled host pass, draw to a matching offscreen texture and
composite it. Supported formats are RGBA8/BGRA8, linear or sRGB.

Radial chart `prepare` takes logical size and scale; picking takes logical
coordinates. The radial chart draws the label strings of its slices'
`text` and formats nothing: write them with `RadialChart::format_labels`
after editing values or formats (`normalize_labels` fills a loaded document
that has none). Frame sizes and data geometry rectangles are physical pixels;
`frame.decorations()` exposes its hit bounds and selection boxes in logical pixels.
Prepare at the actual output scale to rasterize labels at that resolution.
Each module documents its accepted size/scale bounds; the Cartesian export scale
contract differs from the radial chart contract.

RGBA export returns pixels; PNG encoding returns bytes. The SVG export
(`export_svg`, `RadialChartMut::export_svg`) returns a
`String` and the PDF export (`export_pdf`,
`RadialChartMut::export_pdf`) bytes: decorations as vector content, the
data layer as images of the PNG export's pixels (see the
[usage guide](USAGE.md#svg-and-pdf-export)). The caller decides where
to send or store them. Native blocking helpers and async variants are both
available. No project file persistence or application event loop is required.

## Compatibility policy

The enums and result structs that grow are `#[non_exhaustive]` (#497), so a
new variant or field is not a breaking change; a `match` on one of them
outside the crate has a wildcard arm, and a result struct is read, not built
with a literal. `RasterImage` is the exception and stays a plain struct: a
host builds one to pass to `encode_png`. Lists that grow (`ThemeFamily::ALL`,
`ChartKind::ALL`, `ColorCycle::ALL` and `PRESETS`, `PreparationFeature::ALL`,
`GpuResourceKind::ALL`) are `&'static` slices, so a new entry does not change
their type. Removing or changing fields or variants and changing trait
requirements can break consumers. Incompatible changes require a new 0.x
minor version and migration notes; patch updates must preserve the supported
contract.

After #551 the document types are sealed for growth as well. The document
structs (`Config`, `SeriesConfig`, the series kinds such as `XySeries`, the
axis, legend, title and annotation options, the layers and subplots,
`RadialChart`, `RichText`) are `#[non_exhaustive]` and built with `new` and
`with_*` setters, and the enums that may grow (`Material`, `LayerRef`,
`AxisScale`, `LineInterpolation`, `DecorationId`, …) are `#[non_exhaustive]`,
so a `match` on one outside the crate has a wildcard arm. A patch release
(0.19.x) may therefore add a field to a sealed document type and a variant to
a `#[non_exhaustive]` enum, besides bug fixes, new items, new theme families
and new Cargo features. Only the open value types (`Color`, `Rect`, `RectF`,
`TextExtents`, `RadialTarget` and the other plain values hosts build with
literals) and the closed enums, whose variants are complete by nature
(`Side`, `CategoryBarDirection`, `BarOrientation`, `MatrixOrientation`,
`AnnotationAxis`, `MathClass`, `VectorPivot`, `ViolinSide`, `Limits`,
`AccentKind`, `NudgeResult`, `UnicodeScript`, `BarAlign`,
`FractionalSecondDigits`, `MomentumSide`, `NoteAlign`, `ResizeHandle`,
`TickVisibility`, `VertexRole`, `Weekday`), stay fixed: a change to them ships
in a new 0.x minor. The low-level `gpu` module (device and surface setup) follows the
same policy. `axis_render` carries no compatibility promise: it holds the
chrome layer kinds and the snap guide colour, and its CPU raster entry points
are test support. The `test-internals` feature, which makes the renderer's
machinery public for its own tests (`data_render`, `gpu_contour`, `raster`,
`shader_assembly`, the chart chrome placement, the canvas text draws, the
axis raster entry points, the CPU twins, the vector export's written parts
and the GPU ledger's constructor and tracked buffers), is unstable and
carries no compatibility promise. Moving to a new
wgpu major changes public wgpu types such as the `RendererDevice` handles, so it
ships in a new 0.x minor.

The crates.io releases are figgy-renderer / figgy-model 0.16.1 / 0.10.0 (the
first, 2026-10-13), 0.17.0 / 0.11.0 (2026-10-16), 0.18.0 / 0.12.0
(2026-10-20), 0.18.1 / 0.12.1 (2026-10-21), 0.19.0 / 0.13.0 (2026-12-03), 0.19.1 / 0.13.1, 0.19.2 / 0.13.2, 0.19.3 / 0.13.2, 0.19.4 / 0.13.3, 0.19.5 / 0.13.3, 0.19.6 / 0.13.3, 0.19.7 / 0.13.4 and 0.19.8 / 0.13.4.
Published registry artifacts are immutable.

Version 0.16.0 / model 0.10.0 added plot-area decoration state and targets:
fully specified `DecorationLayout` literals need `data_area: None`, and exhaustive
`DecorationId` matches need `DataArea` and `DataAreaEdge`. See the
[interaction guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/INTERACTION.md#트레잇-상태-타입-마이그레이션-웹-연결)
for migration details. Version 0.17.0 / model 0.11.0 added `RichText.align`;
JSON without it parses as `Left`, but fully specified `RichText` literals need
`align: TextAlign::Left`.

Version 0.18.0 / model 0.12.0 is also an incompatible minor. JSON written by
0.17.0 still parses, but fully specified literals need new fields, exhaustive
matches need new enum variants, `RenderWarning::axis()` returns an `Option`,
and some low-level `data_render` signatures change.
[Migrating from 0.17.0](https://github.com/shim9610/figgy/blob/master/CHANGELOG.md#migrating-from-0170)
lists every change and the value to write for each new field. Version 0.18.1 /
model 0.12.1 is a patch: it adds items without changing a signature or a
serialized field. Version 0.19.0 / model 0.13.0 is an incompatible minor with
the public API overhaul; the
[0.19.0 entry of the changelog](https://github.com/shim9610/figgy/blob/master/CHANGELOG.md#release-0190)
gives the migration for each breaking change.

The optional serde representation is not an application file-format version.
Serialized fields added since the first crates.io release (0.16.1 / 0.10.0) are
optional or defaulted and omitted at their defaults, so a document written by one
of those releases parses and re-serializes unchanged on a later one. Arbitrary
cross-version migrations are not promised: an older release ignores fields it
does not know and rejects enum variants it does not know.

## Detached Cartesian pipeline preparation

`Renderer::for_window` starts the temporary browser render
warmup without waiting for it, as described above. A host using detached preparation to gate first use
must compile and install `PreparationFeature::Basic` (which also includes path-length
scans and fit reduction), plus the groups needed by its charts. Construction
alone does not mark Basic ready.

`begin_preparation(feature)` returns an owned `PipelinePreparation`, or `None`
when that group is already ready. Its consuming `compile(observer).await` owns
GPU handles and the originating renderer's memory ledger, **not a renderer borrow**.
Frames and config edits may proceed on the renderer while it awaits compilation.
`install_preparation(result)` merges the actual prepared caches synchronously,
rejecting another renderer/device/target generation. It never publishes chart data,
config, selection, view ranges, or a render revision. Dropping an unfinished job
or an uninstalled result releases its handles. Hosts deduplicate concurrent requests
per renderer and feature, serialize installation with other renderer calls, and
ignore results after their renderer has been disposed.

**Background compiles in a browser** ([#299](https://github.com/shim9610/figgy/issues/299)).
A renderer built by `for_window` compiles the
render pipelines of its
shader set in the background, at most as many at once as the browser reports cores
(`navigator.hardwareConcurrency`, four when it reports none), and issues what a screen
frame needs before the rest. The vector, 3D surface and ternary region modules are
not compiled at creation: a frame that first needs one of their pipelines schedules
the module then, ahead of the rest. The compute passes a frame's preparation
dispatches go through the same queue (`createComputePipelineAsync`), scheduled when a
series first needs them: the arc prefix scan (dashed lines, streamline arrowheads,
sketch and milkyway lines), the ternary ring-start scan, the contour label anchors
and the histogram envelope. The series waits for them like for its render pipelines,
and the preparation then creates them from the browser's cache, so the page's
thread does not compile them. Frame preparation of registered charts
(`prepare_registered`, `WindowedRenderer::draw_registered`) leaves out a series whose
pipelines have not compiled and draws everything else; `Renderer::frame_complete()`
tells whether the last screen frame drew every series, `Renderer::compile_redraw_due()`
whether a compile has resolved since a frame left one out (draw again), and
`Renderer::pipeline_status()` returns a `PipelineStatus` snapshot: `screen` and `all`
`PipelineCounts` (`total`, `ready`, `compiling`, `failed`) and `frame_complete`.
`screen` counts what the last screen frame needed; its `total` changes only with the
chart. `all` grows when a chart first needs a module compiled on demand.
`Renderer::pipeline_failures()` lists each compile that failed as a `PipelineFailure`
(`label`, `kind`: `Validation`, `Internal`, `Rejected`, `DeviceLost` or `Cancelled`,
`message`). `Renderer::series_ready()` resolves once every compile the last screen frame
needed has ended (a frame drawn then is complete) and `Renderer::pipelines_ready()` once
every scheduled compile has; each returns the first `PipelineFailure` among them as its
error. `Renderer::pipeline_readiness()` returns a `PipelineReadiness` that holds the
compile queue weakly and does not borrow the renderer
([#315](https://github.com/shim9610/figgy/issues/315)): its `series_ready()` and
`pipelines_ready()` wait like the renderer's (without drawing), its `status()` is a
`ReadinessStatus` (`screen`, `all`, `renderer_dropped`), and once the renderer is
dropped a wait ends with `ReadinessError::RendererDropped` (a failed compile is
`ReadinessError::Failed`). A renderer with no background compiles gives a handle whose
waits resolve at once. Exports, host-owned `prepare` and the picks create what they need and are always
complete. A browser export first compiles, in the background, the pipelines the last
screen frame needed for its own target (`Rgba16Float`, its sample count) through a
second queue, and waits for them before it prepares; its creations then find the
browser's cache. It also waits for the compute passes the screen's queue has
scheduled, which do not depend on the target. A pipeline the screen did not draw is created by the export as before.
A chart a screen frame draws also queues what its first pick needs (#363, #381),
ahead of the waiting draw compiles and outside the screen's counts, waits and
failures: the picker's gate and reduce pipelines while picking is off, the
nearest-datum kernel of the chart's projection, and the typed data pick kernels of its
series' families. Each is scheduled once per chart revision and shader set, and the
frames that follow create each in the picker's cache as its compile resolves. A
monotonic chart and a chart with a streamed series are not warmed.
`enable_gpu_picking`, `WindowedRenderer::compile_window_pick_pipelines` (or
`ChartMut::compile_pick_pipelines`) and `compile_window_data_pick_pipelines` wait for
a scheduled compile instead of starting their own, and otherwise compile, through
`createComputePipelineAsync`, what a pick at that position needs and has not created
yet, then create it from the browser's cache. The web `pickPoint` and `pickData` call
them before they submit, so a first pick compiles nothing on the page's thread. Fit needs nothing of this: in a
browser `fit_ranges` reads column statistics only (error-bar ends and stacks take their statistics bound), and the GPU auto-fit awaits its compute
pipelines through `createComputePipelineAsync` already. Natively every frame is complete,
the counts are zero and both waits resolve at once.

Every background compile ends, and a wait on one ends with it: the browser settles
each `createRenderPipelineAsync` promise (it resolves on success and on device loss,
and rejects with a `GPUPipelineError` otherwise); the device's `lost` promise ends
every open compile as device lost; moving to the full set ends the basic compiles not
issued yet as superseded by their full twins; dropping the renderer cancels the rest.
A compile that ended other than ready counts as `failed`, and the draw that needs its
pipeline creates it, which reports the error through the usual path.
`Renderer::compile_progress()` (browser only) resolves at the next change, and
`Renderer::compiles_pending()` tells whether a compile is waiting or in flight;
`first_frame_ready()` waits on these changes, never on animation frames.

**Shader sets** ([#299](https://github.com/shim9610/figgy/issues/299);
ARCHITECTURE.md, "Shader sets"). A renderer starts on the basic shader set
(`ShaderSet::Basic`), which draws rectangular charts with linear and
logarithmic axes and compiles faster than the full set. The full set (`ShaderSet::Full`) adds
the cut remap of a broken axis, the probability scale and polar coordinates.
`Renderer::shader_set()` reports which one a renderer is on.

- **Upgrade on demand.** The first chart with an axis break, a probability
  axis or polar coordinates on any layer moves the renderer to the full set,
  one way. That empties the retained pipeline caches once: the render groups
  report not ready again (picking, if it was enabled, is rebuilt at once),
  `prewarm_all` and new preparations compile the full pipelines, and a
  preparation begun before it is rejected by `install_preparation` like one
  for another target generation. A `PreparedFrame` prepared before it stays
  valid. In a browser, a renderer that started its pipelines' asynchronous
  compiles when it was built (`for_window`) starts
  the full set's the same way at the upgrade.
- **`Renderer::require_shader_set(ShaderSet)`** asks for the upgrade early,
  before such a chart arrives. It only moves up and is idempotent: asking
  for `Basic`, or for the set the renderer is on, does nothing.
- **At creation.** A host that knows it needs the full set builds the
  renderer on it, so no basic module is created or compiled:
  `RendererDevice::with_shader_set(ShaderSet::Full)` for the constructors
  that take a device bundle (`Renderer::try_new` and its siblings), and
  `Renderer::for_window(target, size, WindowOptions::new()
  .with_shader_set(ShaderSet::Full)).await` for a window or canvas (add
  `.with_column_pool_bytes(bytes)` and `.with_observer(observer)` as needed;
  `.with_first_frame(FirstFrame::Immediately)` returns before any pipeline
  compile). Constructors given no shader set start on the basic set.

`PreparationFeature::ALL`, `for_chart(config, series)` and `preparation_ready`
provide the host's feature inventory and gating contract. Background compilation
can start for all groups after Basic is installed. Before calling a render path,
the host must ensure the current declarations' required groups are ready; before
picking, also ensure Picking. The groups cover the same Cartesian resident
pipelines as `prewarm_all`. GPU-driver contention can still delay frames; detached
ownership is not a frame-time guarantee.

## Line picking

A line's distance to the pointer is the perpendicular distance to the nearest
segment, or the distance to an endpoint beyond the segment's ends; a pointer on
the centerline is a hit even at zero tolerance. The pick reports the nearer
endpoint of that segment. When the two endpoints are equally near within f32
rounding of the projected coordinates, it reports the earlier one, so a pick at
the exact midpoint gives the same answer on every backend.

## Radial chart decoration interaction

Radial frames expose `decorations()`, a hit map using the shared `HitMap` / `Selectable` / `Draggable` / `Resizable` contracts: a `HitMap<RadialChart>` covering the title, the plot area and the slice labels (an outside label together with its leader line), each exactly where it is drawn. See [interaction workflow](https://github.com/shim9610/figgy/blob/master/crates/renderer/INTERACTION.md) for selection, logical-pixel dragging, saving edits in the chart model and host integration.

## Pointer position in drags

Every drag takes a `&dyn MeasureText` (the renderer's `CpuTextMeasure::for_style(&config.draw_style)`): a move is contained on the element's drawn parts, so it is rejected when none of them would keep its centre inside the chart area, or when the measure cannot place the element. Hosts that know the pointer position pass it through `Draggable::drag_from(cfg, measure, at, dx, dy)`; the default forwards to `drag_by`, and only a polar chart's axes and tick labels read the position (the ray turns around the centre, the angle labels move along the spoke under the pointer). `Config::nudge_from(element, measure, Some(at), dx, dy)` is the model-level entry; `nudge` is `nudge_from` without a position.

## Annotation layer

Every chart family carries `annotations: AnnotationLayer` (reference lines,
spans, text boxes, arrows). A Cartesian `ChartView` draws it with its axes:
`refresh_axis*` redraws it together with the axes, and
`Renderer::refresh_annotations(view, chart, panel_rect, selected)` redraws it
alone, which a host does when `ChartRenderStamp::needs_annotation_raster_since`
reports a change or the annotation selection changed; `ChartView::annotation_map()` is the layer's hit map. The
radial chart returns the layer as `radial_chart(id)?.prepare_annotations(size, scale)` →
`Arc<BoundedAnnotationFrame>`, drawn after the frame with `draw_overlay` (the
radial chart has no value axes, so it draws no span below the slices). Items
the raster could not place are `RenderWarning::AnnotationSkipped` on
`ChartView::render_warnings()` (Cartesian) or
`BoundedAnnotationFrame::render_warnings()` (radial). An editor previews an item
that is not in the layer yet with `preview_annotation(&item, space, scale, policy)`,
the raster's own placement without drawing (#312). See the
[annotation section of the interaction guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/INTERACTION.md#annotation-layer)
and the [configuration reference](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#layerref--annotationlayer).

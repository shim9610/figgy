# figgy-renderer

A native Rust chart renderer for scientific plots, styled dashboards and small
data charts. Draw lines, scatter plots, error bars, histograms, heatmaps, contours,
vector fields, triangle meshes, polar and ternary plots, plus pies, donuts, categorical bars, boxplots and
radar charts, and biology and genomics charts (genomic axes, trees, tracks, tile
matrices, ribbons, polygons, networks and one-call builders such as volcano and
Manhattan plots); edit their models and export PNGs.
Embed charts in an existing wgpu application or render without a window.
The default library has no GUI framework dependency.

[Quick start and gallery](https://github.com/shim9610/figgy#quick-start) ·
[Runnable chart examples](https://github.com/shim9610/figgy/tree/master/crates/renderer/examples) ·
[Native usage](https://github.com/shim9610/figgy/blob/master/crates/renderer/USAGE.md) ·
[API contracts](https://github.com/shim9610/figgy/blob/master/crates/renderer/API.md) ·
[Configuration](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md) ·
[Biology charts](https://github.com/shim9610/figgy/blob/master/crates/renderer/BIO.md) ·
[Architecture](https://github.com/shim9610/figgy/blob/master/crates/renderer/ARCHITECTURE.md).

## Install and run

Use Rust **1.99 or later** and a working graphics adapter/driver.
Add this dependency to your application's `Cargo.toml`:

```toml
[dependencies]
renderer = { package = "figgy-renderer", version = "0.19" }
```

The default features bundle three fonts (about 3 MB): Liberation Sans for text
(`font-sans`), New Computer Modern Math for formulas (`font-math`) and Dewdrop
Pen for sketch charts (`font-handwritten`); `bundled-fonts` enables all three.
A host that ships its own fonts sets `default-features = false`, enables the
features it keeps (`helpers` for the `Default` impls the examples use) and
registers its faces with `renderer::register_font_bytes`. Text that no face can
draw then fails with `FiggyError::NoFont { role }` instead of drawing boxes; see
[fonts](https://github.com/shim9610/figgy/blob/master/crates/renderer/API.md#fonts).

```toml
renderer = { package = "figgy-renderer", version = "0.19", default-features = false, features = ["helpers", "font-math"] }
```

The Cargo package is **`figgy-renderer`**; the Rust import is **`renderer`**.
This README describes 0.20.0-beta.2 (with figgy-model 0.14.0-beta.2), which is
not on crates.io: the latest release there is 0.19.8 (with figgy-model 0.13.4). To build against the
repository's default branch, `master`, replace `version` with
`git = "https://github.com/shim9610/figgy"`, or, for a local checkout, with
`path = "../figgy/crates/renderer"`. The 0.20 parts below (genomic axes, trees,
tracks, tile matrices, ribbons, polygons, networks, lasso selection and the
`bio` builders) exist only there until 0.20 is published. Code written for 0.18
needs the changes listed in the 0.19 entry of the
[changelog](https://github.com/shim9610/figgy/blob/master/CHANGELOG.md).

Copy the complete [line example](https://github.com/shim9610/figgy/blob/master/crates/renderer/examples/line.rs)
into `src/main.rs` and run `cargo run`. It creates a headless renderer, uploads two
columns, draws axes and a sine wave, and writes a 960 × 600 `line.png` without opening
a window. The example sets its ranges by hand; `Renderer::fit_ranges(&mut chart,
&mut series)` fits every axis the series use to the registered columns in one call,
as the [quick start](https://github.com/shim9610/figgy#quick-start) does. A chart
starts at a `0..1` placeholder range, so a first plot needs one or the other.
The crate root page of the API documentation shows the example after this
README. From a source checkout, run
`cargo run --locked -p figgy-renderer --example line -- line.png`.

The example needs no async executor and no `wgpu` dependency of its own: it
uses the `helpers` feature (on by default), whose `Renderer::headless_blocking`
makes the instance, adapter and device, and whose `save_blocking` exports and
writes the file in the format its extension names. A host with an async executor
awaits `Renderer::headless` and the `export_*` calls instead; on native targets
these futures complete without the host polling the device.
Hosts that already own a matching wgpu 30 device/queue can share them through
`RendererDevice` and add their own `wgpu = "30"` dependency. They do not need a
second device or a particular GUI toolkit. On native, a `RendererDevice` creates
its renderers' pipelines through a wgpu pipeline cache whenever the device has
`Features::PIPELINE_CACHE` (wgpu implements it on Vulkan only).
`with_pipeline_cache(Some(bytes))` loads one an earlier run saved with
`pipeline_cache_data()`, and `without_pipeline_cache()` turns it off; see
[pipeline cache](https://github.com/shim9610/figgy/blob/master/crates/renderer/API.md#pipeline-cache-native).

## Choose a renderer

| Charts | Entry point | Input and guide |
| --- | --- | --- |
| Lines, scatter, error bars, histograms, heatmaps, contours | `Renderer` | Numeric columns and `SeriesConfig`; [native usage](https://github.com/shim9610/figgy/blob/master/crates/renderer/USAGE.md) |
| Monotonic-x lines: large, evenly spaced signals reduced per pixel column | `Renderer::register_monotonic_chart`, then `MonotonicChart` | `MonotonicLine` series, one per channel; the samples (`start + i × interval`) are lent through a `MonotonicSource` to `set_monotonic`, `append_monotonic`, `resize` and `fit_layout` and not retained after the call; each pixel column draws its first, lowest, highest and last sample; [monotonic-x lines](https://github.com/shim9610/figgy/blob/master/crates/renderer/USAGE.md#monotonic-x-lines), [core and rules](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md) |
| Hexbins: host-binned counts on a hexagonal grid | `Renderer` | A `Heatmap` whose `MatrixRef.grid_layout` is `Hexagonal`, shaded flat on linear axes; [hexagonal grids](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#hexagonal-grids-hexbins) |
| Colour images (imshow) | `Renderer` | An `RgbImage` series: three channel grids on one lattice mapped from a `range`, no colourbar; [colour images](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#colour-images-imshow) |
| Parallel coordinates | `Renderer` | A `Parallel` series on a chart with `Config.parallel`: one column per axis, one polyline per row, each axis its own range; [parallel coordinates](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#parallel-coordinates) |
| Pies and donuts, including 3D/material styles | `Renderer::register_radial_chart` | `RadialChart` with its slice values in the model; [radial guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/RADIAL.md) |
| Sunbursts (nested rings) | `Renderer::register_radial_chart` | A flat `RadialChart` whose slices carry `children`, each ring over its parent's span; [radial guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/RADIAL.md#sunbursts-nested-rings) |
| Individual, grouped and stacked bars | `Renderer` | `CategoryBars` series over a categorical axis, or a legacy `CategoricalChart` read by `Config::from_categorical`; [bar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/CATEGORICAL.md); on a polar chart the bars fan around the centre as a [rose](https://github.com/shim9610/figgy/blob/master/crates/renderer/POLAR.md#roses-polar-bars) |
| Grouped/notched boxes and outliers | `Renderer` | `BoxPlot` series over a categorical axis, reading a record of supplied statistics and a ragged outlier column, or a legacy `BoxPlotChart` read by `Config::from_boxplot`; [boxplot guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/BOXPLOT.md) |
| Radar (spider) charts | `Renderer` with `Config.polar` | `Radar` series over a categorical angle axis, one value column per series, or a legacy `RadarChart` read by `Config::from_radar`; [radar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/RADAR.md) |
| Polar plots: lines, scatter, areas, heatmaps and contours in (angle, radius) | `Renderer` with `Config.polar` | The same columns as rectangular charts with scatter, line and scatter-line `SeriesConfig`; heatmaps and contours draw their cells as annular sectors ([polar heatmaps](https://github.com/shim9610/figgy/blob/master/crates/renderer/POLAR.md#heatmaps-and-contours)); histograms, images, error bars, stems, vectors, overlay layers and streamed sources are rejected; [polar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/POLAR.md) |
| Ternary plots: markers, lines and region fills of three-component samples | `Renderer` with `Config.ternary` | Three columns per `Ternary` series (`x_column`, `y_column`, `c_column`), unnormalized; a `region` fills the polygons the samples outline (even-odd); line fills, step lines, overlay layers and streamed sources are rejected; [ternary guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/TERNARY.md) |
| Feynman diagrams: vertices, propagators and particles, laid out automatically and dragged into place | `Renderer` with a `Feynman` series | No columns: the diagram is part of the series configuration; vertex positions are optional and `place_feynman_vertices` fills in the missing ones; SVG and PDF export write the strokes as vector curves; [Feynman guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/FEYNMAN.md) |
| Triangle meshes: a colour field, contour lines and, in a 3D box, a surface over triangles the host gives | `Renderer` with a `TriMesh` series | Vertex coordinate and value columns (`x_column`, `y_column`, `values`) and a triangle index column (`Renderer::upsert_triangles`), coloured through `Config.colorbar`; on a 3D chart `z_column` is the height; streamed sources are rejected; [triangle mesh guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/TRIMESH.md) |
| Molecules: atoms as spheres and the host's bonds as cylinders in a 3D box, as ball-and-stick, spacefill or licorice | `Renderer` with `Config.view_3d` and a `Molecule` series | Atom coordinate (`x_column`, `y_column`, `z_column`) and element columns, optional radius, chain, residue and value columns, and two bond index columns; colours by element, chain, residue, value or one colour; streamed sources are rejected; [molecule guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/MOLECULE.md) |
| Cartoons: the backbone trace of proteins and nucleic acids as a coil tube, helix ribbons or cylinders, strand arrows and a nucleic tube in a 3D box | `Renderer` with `Config.view_3d` and a `Cartoon` series | One trace atom per residue (`x_column`, `y_column`, `z_column`), the host's secondary-structure codes and optional chain, residue and value columns; colours by structure, chain, residue, value or one colour; streamed sources are rejected; [cartoon guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/MOLECULE.md#cartoon) |
| 3D surfaces: a heatmap's grid as a lit surface, contours on the floor, points and trajectories (a scatter or line series with a `z_column`), vector fields (a point vector with a `z_column` and `w`) | `Renderer` with `Config.view_3d` | The heatmap's own columns; overlays, line offsets and streamed sources are rejected; [surface guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/SURFACE.md) |
| Biology and genomics: genomic axes, trees and dendrograms, docked tracks, tile matrices (oncoprints, UpSet, MSA), ribbons and arcs (Sankey, chord, synteny), polygons and fish/Muller plots, networks, channel images (fluorescence), Hi-C and PAE maps | `Renderer` | New column kinds (`upsert_ragged`, `upsert_tree`, `upsert_fish`, `upsert_flow`, `upsert_row_set`) and segment columns beside the usual columns; streamed sources are rejected; [biology guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/BIO.md) |
| Volcano, Manhattan, Kaplan-Meier, PAE and 30 more biology charts in one call | `renderer::bio` builders (`bio` feature) | Registered column ids and options; `build(&renderer, w, h)` returns the `Chart` and its series, computing no statistics; [one call per chart](https://github.com/shim9610/figgy/blob/master/crates/renderer/BIO.md#one-call-per-chart-figgy_rendererbio) |
| Linked, lasso and box selection | `ChartMut::select_region`, `upsert_row_set` | A `RowSelection` of row indices a host passes to other charts as a row set (`SeriesConfig.highlight_rows`); [selection](https://github.com/shim9610/figgy/blob/master/crates/renderer/BIO.md#linked-lasso-and-box-selection) |

The renderer re-exports model types: most applications do not need a separate
`figgy-model` dependency. Pies and donuts are drawn from one validated
`RadialChart` model with at most 64 slices per ring; they take no column
sources or streamed data. Categorical bars and box plots are `Renderer`
series over a categorical axis, and radar series over the categorical angle
axis of a polar chart; the legacy `CategoricalChart`, `BoxPlotChart` and
`RadarChart` documents are kept as readers for documents written before 0.13.
A radial chart is a chart kind of the same `Renderer`
(`register_radial_chart`, reached through its `RadialChartId`), so it shares
the renderer's device, resource budget and frames. Vector fields, point
colour and size maps, area fills, step lines, overlay axes and subplots are
`Renderer` features declared in `SeriesConfig` and `Config`; see the
[configuration reference](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md). Budgets apply to checked
allocation paths, not total device VRAM; see the
[accounting scope](https://github.com/shim9610/figgy/blob/master/crates/renderer/API.md#gpu-memory-accounting-and-budget-scope).

## Edit, pick and export

Prepare and draw the current model, pick against the displayed frame, then edit
the model. For Cartesian charts, refresh changed axes/decorations and recreate
affected caller-owned `ChartStyle` values before preparing again. A radial
chart updates its derived resources in `radial_chart(id)?.prepare`.
Export that same model to preserve selection, moved
labels and the drawing area. Data picking and decoration hit maps are separate;
use the renderer's measured bounds when selecting titles, labels, axes or handles.
Reference lines, shaded spans, text boxes and arrows live in each chart's
`annotations` layer, which has its own hit map: spans are drawn below
the data and the other items above every decoration; see the
[interaction guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/INTERACTION.md#annotation-layer).

The [API workflow](https://github.com/shim9610/figgy/blob/master/crates/renderer/API.md#native-edit-pick-and-export-workflow)
includes Cartesian refresh and radial edit/export examples, and explains frame lifetime and coordinate
units. The [interaction contracts](https://github.com/shim9610/figgy/blob/master/crates/renderer/INTERACTION.md)
cover shared selection, dragging and area handles (in Korean) and titles,
layers, subplots and annotations (in English). Runnable editors are
`winit_simple` and `radial_editor`; the second is in the repository's
[egui example crate](https://github.com/shim9610/figgy/blob/master/examples/egui).

Streaming is an experimental feature: a streamed line is still drawn segment by segment, so where its pieces overlap a dense line looks thicker and a translucent line darker than the same data uploaded as columns, which draws each line as one shape (#1028).

Automatic Cartesian streaming fits the axes only on request: call
`Renderer::request_stream_auto_fit(chart_id, padding)` when the initial range is
unknown or the user asks for a fit, not on every chunk, repaint or tab switch.
Treat the image as exact only when `Renderer::stream_status` reports
`StreamingState::Complete`; `AllSubmitted` means every chunk was submitted, not
that the final image is drawn. A registered stream source must be replayable:
it returns the same encoded values for the same source revision; see the
[input contracts](https://github.com/shim9610/figgy/blob/master/crates/renderer/API.md#entry-points-and-input-contracts).

## Features and platform support

| Feature | Purpose |
| --- | --- |
| `helpers` (default) | Host conveniences: `Default` on the document types, the `default` builders and series constructors, `theme`, `Renderer::headless`/`headless_blocking` and `save_blocking`. The library itself builds without it. |
| `bundled-fonts` (default) | The three bundled fonts, `font-sans`, `font-math` and `font-handwritten` together. |
| `font-sans` | Liberation Sans, four styles (SIL OFL 1.1): the default text face. |
| `font-math` | New Computer Modern Math (GUST Font License): the math face of formulas. |
| `font-handwritten` | Dewdrop Pen, four styles (MIT): the handwritten face of sketch charts. |
| `font-dashboard` | Optional, off by default and not in `bundled-fonts`: Figgy Dashboard Sans, four weights (MIT, about 350 KB, tabular figures), the face of the `dashboard` and `dashboard-dark` theme families. `RichText.font` names it as `"Figgy Dashboard Sans"` (Regular, Bold for a bold segment), `"Figgy Dashboard Sans Medium"` and `"Figgy Dashboard Sans SemiBold"`; without the feature those names fall back like any unknown family. |
| `bar` (default) | Histograms, category bars, box plots (with violins and points), range bars and range links: their preparation, drawing, picking, fits and pipelines. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)), as `feynman`: without it a series of these kinds is refused by name. The bar shader module stays, as radar value labels share it. |
| `energy_levels` (default) | Energy-level (Grotrian) diagrams: their placement, drawing, picking and slot fits. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)), as `feynman`: without it `LevelHit` and `LevelLayout` are absent and an energy-level series is refused by name. |
| `field` (default) | Heatmaps (hexbins included), contours and their labels, RGB images, and fields drawn as 3D surfaces: their preparation, drawing, picking and pipelines. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)), as `feynman`: without it a field or RGB image series is refused by name. |
| `feynman` (default) | Feynman diagrams: their layout, drawing, picking and drags. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)): a build without it refuses a Feynman series by name (`RuleKind::FeatureDisabled`), and a document naming one still parses. |
| `monotonic` (default) | Monotonic-x line charts (#271): the monotonic chart handle, its sources and the M4 envelope. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)), as `feynman`: without it the monotonic chart and its types are absent and a monotonic line series is refused by name. |
| `radial` (default) | The radial chart (pie, donut, sunburst: `register_radial_chart` and its handles and frame) and radar series. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)), as `monotonic`: without it the radial chart's handles are absent and a radar series is refused by name. Polar charts stay. |
| `three_d` (default) | 3D charts (`Config.view_3d`): surfaces, 3D points and lines, the box, camera and lighting. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)): without it a 3D chart is refused by name and `Config::view_3d` is `None`. |
| `molecule` (default) | Molecule and cartoon series on a 3D chart; needs `three_d`. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)): without it these series are refused by name. |
| `vector` (default) | Vector fields (point and grid quivers) and streamlines. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)): without it these series are refused by name. |
| `errorbar` (default) | Error bars on xy series. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)): without it a series with `errors` is refused by name. |
| `parallel` (default) | Parallel coordinates charts. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)): without it a parallel chart and a parallel series are refused by name. |
| `ternary` (default) | Ternary charts. A series kind ([#620](https://github.com/shim9610/figgy/issues/620)): without it a ternary chart and a ternary series are refused by name. |
| `streaming` (default) | Experimental. Streamed sources and streaming charts ([#620](https://github.com/shim9610/figgy/issues/620)); a streamed line keeps its pieces' own blending, so dense lines look thicker and translucent lines darker where they overlap than the same data uploaded as columns ([#1028](https://github.com/shim9610/figgy/issues/1028)). Without it the streaming calls are refused by name; the types stay. |
| `genomic` (default) | Genomic coordinate axes ([#645](https://github.com/shim9610/figgy/issues/645)): segment columns and the genomic entries of the scatter, line and range bar modules. |
| `hierarchy` (default) | Trees and dendrograms ([#646](https://github.com/shim9610/figgy/issues/646)) and fish/Muller plots: the tree and fish columns and their layout records. |
| `tracks` (default) | Annotation tracks docked beside a plot ([#647](https://github.com/shim9610/figgy/issues/647)). |
| `tile_matrix` (default) | Tile matrix series ([#648](https://github.com/shim9610/figgy/issues/648)): oncoprints, clustered heatmaps, dot plots, UpSet matrices and alignments; needs `bar`. |
| `ribbon` (default) | Ribbons and arcs between intervals ([#649](https://github.com/shim9610/figgy/issues/649)), Sankey and chord diagrams; needs `bar`. |
| `polygon` (default) | Polygon series from ragged columns ([#650](https://github.com/shim9610/figgy/issues/650)): fill, outline and pick. |
| `network` (default) | Edge series between the rows of a node scatter series ([#669](https://github.com/shim9610/figgy/issues/669)). |
| `sequence` (default) | Letter glyphs from the bundled sans face's outlines (sequence logos, alignment letters); needs `font-sans`. |
| `annotation-image` (default) | Picture annotations: PNG decoding and the image pieces of the annotation layer. |
| `region_select` (default) | Lasso and box selection ([#684](https://github.com/shim9610/figgy/issues/684)): `ChartMut::select_region`, its kernel and `RowSelection`. |
| `vector-text` (default) | Text written as selectable text in the PDF export (`VectorText::Text`): each face embedded as a subset. |
| `bio` (default) | One call per biology chart ([#946](https://github.com/shim9610/figgy/issues/946)): `renderer::bio` builders such as `Volcano` and `Manhattan`. Plain Rust, no shader; each builder also needs the features of the parts it uses; [biology guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/BIO.md). |
| `map` | Optional, off by default: map charts ([#699](https://github.com/shim9610/figgy/issues/699)). `register_map_chart` and its `MapChartId`, `MapChartMut` and `MapFrame` draw a pyramid of FGM tiles lent through a `MapSource` (for example `figgy-geo`'s `PmTilesSource`) on their own pipelines; [format and renderer side](https://github.com/shim9610/figgy/blob/master/crates/model/MAP.md). |
| `serde` | Serialization of re-exported model types; no application file format |
| `test-internals` | Unstable test support, not for applications: makes the renderer's machinery public for its own tests (the GPU drawing internals, the shader assembly, the CPU raster, the CPU twins of the shader coverage in `renderer::pick::cpu_twin`, …). No semver promise covers it. |

Direct GPU sharing requires **wgpu 30**. CI covers native Linux/Vulkan,
Windows/DX12 and macOS/Metal, plus WASM compilation. Software Vulkan/WARP and
virtualized Metal results do not certify every physical GPU driver. Lower Rust
versions have not been validated. WASM is an integration path; the separate web
wrapper and figgyplot.com Studio are not part of this Rust registry package.

**macOS / Metal support is experimental, not stable.** Coordinate precision,
picking and render-path comparison regressions are still being investigated.
The source repository contains a separate, opt-in precompiled Metal shader probe;
it is not an enabled renderer feature or a completed precision fix. See the
[backend status](https://github.com/shim9610/figgy/blob/master/ci/STATUS.md).

API documentation builds without a GPU. docs.rs is configured for native Linux
and WASM with `serde`.
To browse locally, run `cargo doc --locked -p figgy-renderer --features serde --no-deps --open`.
The [source repository](https://github.com/shim9610/figgy) contains the gallery and
full native integration examples.

## License and verification

Code is licensed under MIT OR Apache-2.0. Bundled fonts retain their respective
notices in `fonts/`: Liberation Sans under the SIL OFL 1.1, Dewdrop Pen, the
handwritten face, under the MIT License, New Computer Modern Math, the math
face, under the GUST Font License (shipped unmodified), and Figgy Dashboard
Sans, embedded only with the optional `font-dashboard` feature, under the MIT
License. The package includes source, shaders, fonts, guides,
runnable examples, tests and test fixtures. Gallery PNG/GIF assets and the egui
examples (a separate crate) stay in the Git repository and are not installed
with the crate. Architecture illustrations link to a fixed public source revision.

Native package tests run with `cargo test --features serde,test-internals`; without
`test-internals` the tests that compare with the CPU twins drop out. They include GPU
pixel, cache and memory regressions and require a working adapter and device;
initialization errors fail the tests. Software Vulkan can be used on machines
without a GPU. No window is required. Large stress/probe tests marked `#[ignore]`
are opt-in.

CI runs these tests on the platforms listed above; see the
[CI guide](https://github.com/shim9610/figgy/blob/master/ci/README.md) for the
commands and artifacts.

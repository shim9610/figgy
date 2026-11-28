# figgy-model

Chart settings and data definitions for figgy: Cartesian axes and series
(including polar coordinates, vector fields, point colour and size maps, area
fills, step lines, category bars, box plots and radar series), overlay axes,
subplots, annotations, interaction policies, the radial (pie and donut)
model, and the readers of the categorical bar, box plot and radar documents
that releases up to 0.12 wrote.
This crate has no GPU or windowing dependency. The optional `serde` feature adds
serialization and deserialization.

Applications using the renderer normally only need `figgy-renderer`, which
re-exports these model types. Use this package directly when working with chart
definitions without a renderer. Rust 1.99 is the declared support floor; lower
versions have not been validated.

## Install

The Cargo package is **`figgy-model`**; its Rust import is **`model`**.

```toml
[dependencies]
model = { package = "figgy-model", git = "https://github.com/shim9610/figgy" }
```

This README describes 0.13.0-beta.3, which is not on crates.io: the latest
release there is [figgy-model](https://crates.io/crates/figgy-model) 0.12.1,
which lacks types listed below, such as the monotonic-x line types. Until
0.13.0 is published, depend on the repository's default branch, `master`, as
above, or, for a local checkout, replace `git` with
`path = "../figgy/crates/model"`. Code written for 0.12, the release that
shipped with figgy-renderer 0.18, needs the changes listed in the 0.19 entry
of the [changelog](https://github.com/shim9610/figgy/blob/master/CHANGELOG.md).

| Feature | Purpose |
| --- | --- |
| `helpers` (default) | Host conveniences: `Default` on the document types, the `default` builders, the series constructors (`SeriesConfig::line`, …) and `theme`. The example below uses `Default`. The crate itself builds without it. |
| `serde` | Serialization and deserialization of the model types. Add `features = ["serde"]` only when it is needed. |

## Create and edit a chart model

This example runs without a GPU. It creates a donut model, changes one value and
validates it. A renderer consumes this same model to prepare pixels and hit maps.

```rust
use model::{Color, RadialChart, RadialKind, RadialSlice};

let mut chart = RadialChart {
    kind: RadialKind::Donut { inner_radius: 0.55 },
    slices: vec![
        RadialSlice::new("Control", 30.0, Color::from_rgb8(40, 140, 200)),
        RadialSlice::new("Treatment", 50.0, Color::from_rgb8(220, 160, 60)),
    ],
    ..Default::default()
};
chart.slices[1].value = 70.0;
assert!(chart.validate().is_ok());
assert_eq!(chart.slices.iter().map(|slice| slice.value).sum::<f64>(), 100.0);
```

## Find the relevant types

| Data | Types |
| --- | --- |
| Cartesian axes, ticks, legends and styles | `Config`, `default::default_config`, `SeriesConfig` |
| Numeric input columns | `Vec<T>` or a slice, uploaded through the renderer's `ColumnSource` |
| Triangle meshes over host-given triangles | `data_config::DataRenderType::TriMesh`, `tri_mesh::TriMeshSeries`, `MeshValues`, `MeshValueLocation`; the triangle index column itself is uploaded to the renderer (`Renderer::upsert_triangles`) |
| Large, evenly spaced signals drawn as lines (monotonic x) | `data_config::DataRenderType::MonotonicLine`, `MonotonicLineSeries`, `SeriesConfig::monotonic_line`; in `monotonic`: `MonotonicSource` (`MonotonicSlices`, `MonotonicInterleaved`), the per-pixel-column `MonotonicEnvelope` and the document editor `MonotonicConfig`; see [MONOTONIC.md](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md) |
| Pie/donut slice values and presentation | `RadialChart`, `RadialSlice` |
| Category/series bars | `data_config::DataRenderType::CategoryBars` over a categorical axis (`AxisOptions::categories`), `Config::bar_groups`; legacy documents: `CategoricalChart`, read by `Config::from_categorical` (`bounded_sources`) |
| Supplied statistical summaries | `data_config::DataRenderType::BoxPlot` over a categorical axis, reading a record and a ragged outlier column, `BoxPlotSeriesLabels`, `format_box_plot_labels`; legacy documents: `BoxPlotChart`, `legacy::BoxPlotSeries`, read by `Config::from_boxplot` (`bounded_sources`) |
| One value per category and series on shared spokes | `data_config::DataRenderType::Radar` on a polar chart with a categorical angle axis (`polar::GridShape`, `polar::AngleMap`), `RadarSeriesStyle`, `RadarSeriesLabels`, `format_radar_labels`; legacy documents: `RadarChart`, `legacy::RadarSeries`, read by `Config::from_radar` (`bounded_sources`) |
| A Cartesian chart drawn in (angle, radius) | `polar::PolarOptions` on `Config.polar`, `polar::PolarGeometry` |
| Arrows, point colour and size maps, area fills and step lines | `data_config::DataRenderType::Vector`, `PointColorMap`, `PointSizeMap`, `LineFill`, `LineInterpolation` |
| Selection, dragging and area handles | `Selectable` (an element's one placement, `emit`, into a `sink::Sink`), `SelectionGeometry`, `Draggable`, `Resizable`, `DecorationLayout` |
| Overlay layers (own or linked X and Y axes), subplots and the layer that receives pointer input | `OverlayLayer` on `Config.overlays`, `Subplot` on `Config.subplots`, `LayerRef` on `active_layer` |
| Reference lines, spans, text boxes and arrows | `AnnotationLayer` on `annotations`, `Annotation`, `AnnotationKind`, `Anchor` |
| Rich titles | `ChartTitleOptions` on `Config.chart_title` and `RadialChart::chart_title`; `BoundedTitleOptions` on the legacy documents' `chart_title`, which the readers turn into the `Config`'s title |

## How data enters a chart

A chart's per-element data enters in one of three ways.

- **Values stored in the model.** The radial chart (`RadialChart`: pie,
  donut and the detail circle of a split) has no `ColumnSource` and no
  streaming: each slice is named, coloured, exploded and labelled by the
  host, and its `value` is a field of the slice. A ring holds at most 64
  slices (`MAX_RADIAL_SLICES`, checked by `validate` with the other size
  limits). The label strings it draws are stored too
  (`RadialSlice::text`), written by `RadialChart::format_labels` when the
  host edits the chart; the renderer draws them as written.
  Two series kinds of `Config` work the same way. The energy-level series
  (`DataRenderType::EnergyLevels`) holds its levels, ionization limits and
  transitions as records following the NIST ASD exports, drawn on the
  chart's categorical axis and value axis, with any number of levels and
  transitions. The Feynman series (`DataRenderType::Feynman`) holds its
  vertices, propagators and particles; vertex positions are optional, and
  `place_vertices` writes positions for the vertices that have none. Neither
  takes columns or streamed sources.
- **Columns.** Every other series kind of `Config` reads its per-point data
  through the renderer's `ColumnSource`. Category bars (`CategoryBars`, one
  series per bar series over a categorical axis), box plots (`BoxPlot`,
  whose statistics are a record and whose outliers a ragged column) and
  radar series (`Radar`, on a polar chart with a categorical angle axis)
  are series kinds like lines, markers and fields, and so is a triangle
  mesh (`TriMesh`, whose triangles are a triangle index column and whose
  values a column per vertex or per triangle).
- **A lent source.** Monotonic-x lines (`DataRenderType::MonotonicLine`)
  take their samples neither from the model nor through `ColumnSource`:
  the host lends a `MonotonicSource` to each call that reads it, and the
  renderer keeps only each pixel column's first, lowest, highest and last
  sample (`monotonic::MonotonicEnvelope`). Their guarantees are in
  [MONOTONIC.md](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md).

### Document readers

The categorical bar, box plot and radar documents of releases up to 0.12
(`CategoricalChart`, `BoxPlotChart`, `RadarChart`) are kept as readers for
documents written before 0.13.
They parse, validate and turn into a `Config` with columns to upload:
`Config::from_categorical`, `Config::from_boxplot` and `Config::from_radar`
(in `bounded_sources`) return the `Config`, its series and the
`SeriesUpload`s whose views borrow the document's values. Their decoration state
(`DecorationLayout`) and title (`BoundedTitleOptions`) are read into the
`Config`'s offsets and chart title.

GPU resources, frame caches and the `ColumnSource` trait belong to the
renderer, not to this model crate. See the
[renderer interaction guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/INTERACTION.md)
for applying model edits to displayed frames.

## Serialization and documentation

Serialization represents model state, not a versioned application file format.
Validate externally supplied state before rendering. File storage, migrations and
the meaning of supplied statistical summaries belong to the consuming application.

docs.rs documents the published release, including the optional `serde`
implementations. Build the same feature set for this source with
`cargo doc --locked -p figgy-model --features serde --no-deps --open`.

Code is licensed under MIT OR Apache-2.0.

Run `cargo test --features serde` to check the model contracts and optional
serialization. These tests require neither a GPU nor other source checkouts.

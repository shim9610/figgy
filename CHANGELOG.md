# Release history

`figgy-renderer` and `figgy-model` are the Rust library packages. `figgy` in this
history is the browser product in `crates/web` (the wasm-bindgen wrapper and the
`<figgy-chart>` element), built from this repository with its own version; earlier
entries call it the browser integration example. Its version does not imply a
deployment of the separate [figgyplot.com Studio](https://figgyplot.com/) application.

Publication statements in older source-release entries describe those releases
at the time. The first crates.io publication is recorded below.

[Usage and gallery](README.md) · [Backend verification](ci/STATUS.md)

## Unreleased — renderer 0.20.0

- **SVG and PDF at a size on paper; radial charts below 160 x 160** ([#904](https://github.com/shim9610/figgy/issues/904)). `ExportOptions::paper: Option<PaperSize>` (`with_paper`) sets a PDF's `MediaBox` and an SVG's `width` and `height` in points; the `viewBox` stays the export's physical pixels. `PaperSize::points(w, h)`, `millimetres(w, h)`, and `width_points(w)` / `width_millimetres(w)`, whose height follows the chart's aspect (a journal's column width). A paper of another aspect than the chart centres the chart, uniformly scaled, and leaves the rest of the page empty: never stretched or cut, as an SVG viewer places a `viewBox` (`xMidYMid meet`). A side that is not finite or not above zero fails the export with the new `FiggyError::InvalidPaperSize` (web code `invalid_paper_size`). Without a paper the bytes are unchanged. The web page's `exportSvg` / `exportPdf` take `paper: { width, height?, unit: "pt" | "mm" }`. Radial charts lose their fixed 160 x 160 floor (the logical size must be at least 1 x 1, `scale` still at least 0.5): from 160 in each dimension the layout is unchanged, and below it the layout's fixed reserves (edges, title band floor, the outside labels' room, the smallest radius) shrink in proportion. Below 160 outside labels that would be cut fail with the new `RuleKind::RadialLabelsNoRoom`; inside labels behave as on every canvas. The web page's own 160 check goes too. No WGSL, pipeline or binding changes.
  - *Migration.* None: `ExportOptions`, `FiggyError` and `RuleKind` are `#[non_exhaustive]`. The `RadialCanvasSize` message now reads "at least 1x1".

- **Markers drawn whole at the plot edge** ([#895](https://github.com/shim9610/figgy/issues/895)). Every mark of the data was clipped to the data area, so a point at an axis end showed half its marker and a corner point a quarter; widening the range is no substitute when the axis must end at the data's limits. `Config::clip_markers: Option<bool>` (read with `Config::clips_markers`) set to `Some(false)` draws a marker whose centre lies inside the axis ranges whole, past the data area into the axis band or a broken axis' gap, and keeps a marker centred outside the ranges hidden. Lines, fills, error bars, stems and value labels stay clipped. On a broken axis the rule holds per piece. The picked ring follows its marker, a pick reaches the part drawn past the edge and never a hidden marker, and PNG, SVG and PDF exports (also with `VectorData::Marks`) draw the same; the marker stays inside the panel and the host's region. Rectangular charts only (new `RuleKind::WholeMarkersChart`); a streamed series refuses it (new `RuleKind::StreamedWholeMarkers`, rule 8). Overlays and line offset members follow their chart; a subplot has its own value. JSON: the key is omitted while unset; the web types gain `clip_markers`.
  - *Shaders.* The data transform uniform (`Transform`, every data module's group 0) grows from 304 to 320 bytes with `marker_window`, the NDC rectangle a marker's centre must lie in; all zero keeps every marker. The marker vertex entries (plain, mapped, genomic, sketch, Milkyway, Constellation and the picked rings), the vector marks' marker emit and the point pick test it. No binding, bind group layout, entry point or pipeline is added; the prewarm contract is regenerated (source keys only). On a broken axis with the setting, each piece draws its markers through a transform of its own (one 320-byte uniform per piece) whose window is the piece; the markers draw under the panel's scissor. No data is copied. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#markers-drawn-whole-at-the-plot-edge-895).
  - *Compatibility.* `Config` and `RuleKind` are `#[non_exhaustive]`, so no literal or match outside the crates breaks. Older documents read, save and draw as before.

- **A series drawn a few pixels beside its data** ([#903](https://github.com/shim9610/figgy/issues/903)). `SeriesConfig::pixel_offset: [f32; 2]` (logical pixels, +x right, +y down) moves an xy series' markers, line, error bars, stems and picked ring together, so overlapping data sets can be told apart; the data, the fitted ranges and the reported rows do not move, and picks find the series where it is drawn. Exports scale the offset like other lengths. New rules `PixelOffsetValue`, `PixelOffsetKind`, `PixelOffsetCoordinates`, `PixelOffsetFill`, `PixelOffsetStreamed`.
  - *Renderer.* An offset series binds its own copy of the panel's transform uniform (and of each broken-axis piece's), moved by the offset; a panel with no offset series allocates nothing more.
  - *Compatibility.* The field is skipped when zero, so older documents read and write unchanged; `SeriesConfig` and `RuleKind` are `#[non_exhaustive]`. `figgy-types.d.ts` gains `pixel_offset?`.

- **Box plots at numeric positions, slots on logarithmic axes** ([#900](https://github.com/shim9610/figgy/issues/900)). `BoxSeries::slot_width: Option<f64>` places boxes (with their violins and raw points) at the numbers of their positions column on a linear numeric axis, the slot in data units as `RangeBarSeries::slot_width` has it; `slot_decades: Option<f64>` on `BoxSeries` and `RangeBarSeries` places them on a logarithmic position axis, a slot of `d` decades spanning `x·10^(−d/2)..x·10^(d/2)` so every slot is equally wide (a ratio `r` is `log10(r)` decades). A categorical axis takes neither, a linear one `slot_width`, a logarithmic one `slot_decades` (`RuleKind::BoxPlotSlotAxis`, `BoxPlotSlotWidth`; the range bar rules' sentences widen). On a numeric axis the boxes are the rows of the positions column: labels are one per row, and a box override names its box by the new `BoxPlotOverride::row` with an empty category id. Auto-fit grows the position axis by half a slot. Picks, the highlight, `step_selection`, value labels and the vector export follow the drawing; the web selection details report a numeric box's position.
  - *Shaders.* `category_slot_edge` (`common/category_bars.wgsl`) scales the position by `2^(±slot_half.x)` under the new `CATEGORY_FLAG_LOG_SLOT`; no binding, layout or pipeline is added (`ci/shader-compilation.md`).
  - *Migration.* Rust struct literals of `BoxSeries`, `RangeBarSeries` and `BoxPlotOverride` inside the crates need the new fields (all three are `#[non_exhaustive]`). JSON: none, the keys are optional and omitted while unset.
- **Marker outlines, grounds and a tick** ([#821](https://github.com/shim9610/figgy/issues/821)). `DataScatterStyleConfig` and every style table row and override (`DataScatterPointStyleConfig`) gain `outline_color: Option<Color>` (default: the point colour), `outline_width: Option<f32>` (logical px, default 1.5) and `ground: Option<Color>` (the inside of an open closed shape, drawn under its stroke). A filled shape draws an outline over its fill when either outline field is set; a dot plot can now draw white-filled circles with dark outlines, or outlined markers over dense data. The fill or ground and the outline come from one signed distance in one fragment, so a translucent outline does not double over the fill. `ScatterShape::Tick` is an upright stroke the marker's height (never filled), for rug and strip plots. A width must be finite and at least 0 (new `RuleKind::MarkerOutlineWidth`). The pick reaches the outline's outer edge, the picked ring stands outside it, the size legend draws the series' outline and ground, and the SVG/PDF data marks write the fill or ground and the outline. Builders `with_outline_color`, `with_outline_width`, `with_ground` on both structs. JSON: the three keys are omitted while unset; `"Tick"` is a new shape name. Precise draw style only (sketch, Milkyway and Constellation ignore them, as they ignore the style map). A streamed series that uses any of them is refused (new `RuleKind::StreamedMarkerPaint`; streaming is not extended).
  - *Shaders.* `common/marker.wgsl` gains `marker_paint` (fill, ground and outline from one distance), `marker_hit_edge` and `marker_quad_margin(half)` (the quad grows with a wide outline; byte-identical at the default stroke), and the tick's distance. The scatter style slot grows from 32 to 64 bytes and the override from 48 to 80 (outline and ground colours; the outline half-width in the slot's free fourth lane); error bar slots keep their 32/48-byte layout as their own types. Vector-emit records grow from three to five `vec4`s (outline and ground), and the marker outline table gains the tick's slot. No binding, bind group layout, entry point or pipeline is added; the prewarm contract is regenerated (source keys only). Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#marker-outlines-821-822).
  - *Compatibility.* `DataScatterStyleConfig`, `DataScatterPointStyleConfig`, `ScatterShape` and `RuleKind` are `#[non_exhaustive]`, so no literal or match outside the crates breaks. Older documents read, save and draw as before (the released-document tests pass byte for byte).
- **The marker stroke follows the export and display scale** ([#822](https://github.com/shim9610/figgy/issues/822)). Open markers, plus and cross arms and the edges the picker tests were stroked a fixed 1.5 device pixels (`STROKE_HALF_PX = 0.75` in the shaders) at every scale, so a 2x export drew lines twice as wide and markers' strokes at the same width, and a small display scale left them heavy. The stroke is now 1.5 logical pixels times the scale the draw carries, as lines are: the 1x picture is unchanged byte for byte, a 2x export doubles the stroke, and a display scale of 0.5 halves it. The pick, the picked ring, box plot outliers, violin points and the SVG/PDF data marks use the same width. Present since the outline markers were written (every release up to 0.19.8). Tile matrix glyphs keep the 1x stroke.

- **Staggered category labels restart after an empty category** ([#898](https://github.com/shim9610/figgy/issues/898)). When crowded category (or genomic) labels were staggered over rows, the row was the category's index modulo the row count, empty labels included, so in a chart whose groups are separated by blank categories the same names stood on different rows from group to group. The row count now starts again after an empty label, and each label is checked against the previous named label of its row, so every group begins on the first row and its names stand on the same rows as the last group's. Charts without empty categories draw as before. Present since the staggered rows came in (#205, renderer 0.19.0).
- **A column pool growth that a browser cannot allocate no longer loses columns** ([#869](https://github.com/shim9610/figgy/issues/869)). In a browser, a buffer that cannot be allocated is reported only when its error scope resolves, after the call; a pool growth (relayout or batch upsert) took the new buffer as created, released the old one, and every resident column was lost (Chromium with SwiftShader: the growth to 1 GiB). A browser growth now keeps the last confirmed buffer and layout until the growth's error scopes resolve. Several growths in one synchronous run are allowed and keep only the last confirmed state, so a chain of growths can hold one extra buffer: 256 -> 512 -> 1024 MiB peaks at 1.75 GiB instead of 1.5 GiB, and a page whose double growth only just fits may now get the rollback below. When a growth failed, the next call that reaches the pool restores the confirmed buffer and layout and returns `GpuResourceAllocationFailed` for "column pool growth", naming every column that is no longer resident so the host can register it again; the columns resident before the growth keep drawing and picking. Native behaviour is unchanged.
- **A large raster export in a browser falls back to one sample** ([#862](https://github.com/shim9610/figgy/issues/862)). A browser learns that a texture could not be created only when its error scope resolves, after the call; the export took the four-sample target as created and failed with an out-of-memory error (Chromium with SwiftShader: 6900 x 5175 pixels). Before a browser export of a new target size draws, its readiness step (`ExportReadiness`, the `NotReady` step that already waits for compiles) now creates the one-sample and the four-sample target in awaited error scopes, destroys them, and the export draws with the sample count that fit. When even one sample does not fit, the export fails with `GpuResourceAllocationFailed` whose reason names the target's size, sample count and bytes, on native too.
  - *Migration.* None: no public item changes. A browser export of a size not exported before returns `NotReady` once more, or waits once more when awaited; the awaited vector export now also waits for its background compiles, as the stepped one did.

- **Number formats and log bases** ([#820](https://github.com/shim9610/figgy/issues/820)). `PlainNumberFormat` gains `thousands` (a separator between groups of three digits), `decimal` (the decimal sign), `prefix` and `suffix` (`NumberAffix`, at most 16 bytes, held inline so the format stays `Copy`; a minus sign comes before the prefix: `-$5`) and `duration` (`DurationUnit::Seconds`, `Minutes`, `Hours`: the value as elapsed time, `h:mm:ss` from an hour on and `m:ss` below it). They apply wherever a `Plain` format writes a number: tick labels, value labels and the other plain labels. `AxisOptions::log_base` (`LogBase::Ten` default, `Two`, `E`) makes a logarithmic axis tick whole powers of its base, with no minors for 2 and e, and write its `Power` (and `Auto` exponent) labels as `2³` or `e²`. Positions do not change, so no shader, pipeline or binding changes, and the GPU mapping stays log10. Every new field is serde-defaulted and omitted while unset, so older documents read, save and draw unchanged; the web types gain `thousands`, `decimal`, `prefix`, `suffix`, `duration` and `log_base`.
  - *Migration.* A Rust struct literal of `AxisOptions` (inside the crates only; it is `#[non_exhaustive]`) needs `log_base`. None for hosts.
- **Tick interval per piece of a broken axis** ([#831](https://github.com/shim9610/figgy/issues/831)). `AxisBreak::interval_after: Option<f64>` (and `AxisBreak::with_interval_after`) sets the major tick interval of the piece above a cut, in shown units. Once any cut of a linear axis sets one, each piece walks its own grid, through the per-piece tick path of #205: the lowest piece walks the axis' `major_spacing`, a piece without an interval a nice step for its own span, and an interval the piece cannot walk falls back the same way. Grid lines, minors and labels follow the pieces. An axis whose cuts set no interval keeps its tick plan, so older documents draw unchanged. No WGSL changes; the web types gain `interval_after`.
  - *Migration.* A Rust struct literal `AxisBreak { from, to }` needs `interval_after: None`; `AxisBreak::new` is unchanged. JSON: none (the key is optional and omitted while unset).
- **Bar baseline, superimposed bars and a gap as a share** ([#826](https://github.com/shim9610/figgy/issues/826)). `BarGroups::baseline: Option<f64>` is the value bars start from: grouped and superimposed bars run from it, up or down, stacks stack away from it, and the fitted range takes it in (refused on a percent stack, `BarBaselinePercent`, and on a polar chart, `RoseBaseline`). `CategoryBarMode::Superimposed` draws every series over the whole slot from the baseline in series order, a later series in front and winning the pick where bars overlap. `BarGroups::bar_gap_fraction: Option<f32>` gives the gap as a share of a bar's slot, `0..1` (`BarGapFraction`), and replaces `bar_gap` when set. The category bar params grow from 80 to 96 bytes (baseline pair, gap fraction, flags); the draw, pick, value labels and the vector export's bars read them through `category_bar`, so no new pipeline or binding. Older documents draw unchanged: every new field is serde-defaulted and omitted while unset.
  - *Migration.* A Rust `match` over `CategoryBarMode` needs the `Superimposed` arm (the enum is `#[non_exhaustive]`, so hosts already have a wildcard). Struct literals of `BarGroups` exist inside the crates only (it is `#[non_exhaustive]`).
- **Translucent fills for bars, range bars, boxes and violins** ([#823](https://github.com/shim9610/figgy/issues/823)). The fill colours of category bars, range bars (single, direction, state and row colours and overrides), box plots and violins accept an alpha in `0..=1`; strokes, whiskers and contrast inks stay opaque. The bar and range bar bodies now composite as boxes already did (`category_body_color`): each covered sample is the fill at its alpha and the outline band is the outline over that fill, so an outline never doubles on its own translucent fill, and stack segments that touch keep one pixel owner per shared edge, so no darker seam. The vector export writes the bodies at their fill's alpha. An opaque fill draws as before (the same composite). Picks are unchanged. The rule messages of `BarColor`, `BoxColor`, `RangeBarColor` and `RangeBarStateColors` no longer say "opaque".
  - *Migration.* None: documents that validated before draw the same.
- **Register a font without copying it** ([#833](https://github.com/shim9610/figgy/issues/833)). `register_font_static(bytes: &'static [u8])` registers a font that lives for the whole program, such as one built in with `include_bytes!` or shared with the host's interface, and every face reads that slice in place; `register_font_bytes(Vec<u8>)` keeps (and leaks once) its vector as before. Same rules, errors and idempotence; the same bytes registered through either call are one registration. A host with CJK faces holds them once instead of twice. No WGSL, wire form or existing signature changes.
  - *Migration.* None: additive.

- **Linked selection across charts** ([#651](https://github.com/shim9610/figgy/issues/651)). The renderer exports and imports row sets; the host wires the charts. `ChartRef::selected_rows(series)` (and `MonotonicChartRef::selected_rows`) yields the rows a series has selected, borrowed from `picked_data` without allocating. `Renderer::upsert_row_set(id, &RowSetSource { rows })` registers a row set column (a `u32` lane per row, any order, duplicates allowed) and `remove_row_set` frees it; a series that names it in `SeriesConfig::highlight_rows` (serde-defaulted and omitted while `None`) draws those rows as its picked selection draws them, under the picked selection; a monotonic line, which keeps only its envelope, draws a highlighted sample as the envelope span of its pixel column. A row is a point's, an atom's, a parallel row's, a tile matrix entry's or a tree node's index, a category, a bin, a ribbon's link, a network edge, a polygon, a triangle, a matrix cell's `y * x_cells + x` or a monotonic sample index; a highlighted tree node draws its own edge, where a picked one draws its subtree. Every family that draws a picked selection draws a highlight; energy levels and Feynman diagrams, drawn from the configuration, refuse `highlight_rows` (`RuleKind::HighlightRowsNotDrawn`), and streamed sources refuse it (`RuleKind::StreamedHighlightRows`). New rule kinds for row sets: `RowSetOrder`, `RowSetRange`, `RowSetOverflow`, `NotRowSet`. The browser page gains `upsertRowSet`, `removeRowSet` and `selectedRows` (a `Uint32Array`), forwarded by `<figgy-chart>`. Example: `linked_selection`. The SVG and PDF exports with `VectorData::Marks` write a highlight as they write the same rows picked: a point's ring, a histogram bin's outline, a category or range bar's, a box's or a violin's ring over its emphasis, and a heat map cell's outline, from the same emit entries, one instance per row of the set (`SHADER_COMMON.md` §5.30); a series the marks do not cover is refused as before.

- **Lasso and box selection** ([#684](https://github.com/shim9610/figgy/issues/684)). `ChartMut::select_region(RegionSelectRequest::new(series, SelectionRegion::Lasso(&path) | SelectionRegion::Box([x0, y0, x1, y1]), display_panel_px, display_scale))` tests every row of one series against a region in canvas pixels on the GPU and resolves (`resolve`, `resolve_blocking`, `try_resolve`) to a `RowSelection`: a bit mask, one bit per row, owned by the host (1M rows are 125 KB). A lasso is a closed polygon under the even-odd rule, with any vertex count; a box is the same test with four vertices. Each row is placed by the nearest-datum pick's own projection, so a row is selected exactly where the draw puts it (Cartesian, logarithmic, broken, probability and polar axes, ternary charts, a box plot's raw points), and a row outside its panel's data area, where the draw clips it, never is. The region is routed to the layer group under its first vertex, so overlays and subplots select on their own axes. `RowSelection` counts (`len`), tests (`contains`), lists its rows in ascending order without allocating (`rows`), steps through them in data order (`step`), is built from rows a host holds (`from_rows`) and combines with another (`combine` with `SelectionMode::Replace`, `Add`, `Subtract` or `Intersect`); as a `ColumnSource` it uploads as a row set (`upsert_row_set`), which a series draws through `highlight_rows` (#651). The renderer keeps no selection. Flat xy series only, on rectangular, polar and genomic axes (a row on a genomic axis is inside where its segment's start plus its position draws it, #645): a 3D series and every family the nearest pick does not place are refused with `GpuPickError::RegionNotSupported`, a vertex that is not finite with `GpuPickError::InvalidRegion`, a streamed source with `ColumnNotResident` (rule 8). The cost grows with rows times vertices and is not capped: on lavapipe one million rows take 40 ms with a 64-vertex lasso and 0.5 to 0.7 s with a 1024-vertex one. The browser page gains `selectRegion(chart, series, points, { mode, base, rowSet })`, answering the selected rows as a `Uint32Array`. Cargo feature `region_select` (default on) in `figgy-renderer` and `figgy`.
  - *Shaders.* One new module (`gpu_pick/region_entry.wgsl` after the nearest pick's 2D fragments) and one compute pipeline per shader set, created by the first region selection and never prewarmed. No new bind group or pipeline layout: the kernel runs in the point picker's registry slot on the exact pass's layout, its mask where the gate masks sit and its vertices where the arc pairs sit. The prewarm contract lists the new pipeline. A series on a genomic axis selects through a second module, `pick_select_region_genomic` (the genomic nearest pick's fragments with the same entry, no new fragment), with one more lazy pipeline per set and one bind group layout of its own (group 2: the region beside the start table and the segment columns, two storage buffers as the arc group it replaces), created by the first selection of a genomic series only.
  - *Copies.* No column is copied. Per selection: a GPU mask and its readback (n/8 bytes each, dropped with the ticket) and the vertices (8 bytes each); the web page copies a lasso path from JS once.
  - *Migration.* None: additive. `GpuPickError` is `#[non_exhaustive]`.
- **egui_figure: lasso and box selection drags** ([#684](https://github.com/shim9610/figgy/issues/684)). `DragAction::Lasso` and `DragAction::BoxSelect` draw the lasso or box while you drag (widget chrome, never exported) and, on release, select the rows of the plot's point and line series drawn inside it, through `select_region`, and highlight them through a row set column and `highlight_rows`. Shift adds, Alt subtracts, Shift + Alt intersects, and Escape clears. `Interaction::region_selected` reports a change; `FiggyContext::region_selection(id, series_id, |rows| ..)` lends a series' `RowSelection` (re-exported with `SelectionMode`) without a copy. Series the selection does not take hold none. New data uploaded for the plot, or the plot forgotten, drops the selection and frees its row sets. A `MonotonicPlot` selects nothing. The toolbox gains no button, so existing plots draw as before.
  - *Copies.* The widget keeps one `RowSelection` per selected series (n/8 bytes) and its row set column (4 bytes per selected row, the highlight's input). The lasso path is kept in points while dragging.
  - *Migration.* A `match` over `DragAction` needs a wildcard (it is `#[non_exhaustive]`, so hosts already have one). `Interaction` gains a field (also `#[non_exhaustive]`).

- **Linked selection across charts** ([#651](https://github.com/shim9610/figgy/issues/651)). The renderer exports and imports row sets; the host wires the charts. `ChartRef::selected_rows(series)` (and `MonotonicChartRef::selected_rows`) yields the rows a series has selected, borrowed from `picked_data` without allocating. `Renderer::upsert_row_set(id, &RowSetSource { rows })` registers a row set column (a `u32` lane per row, any order, duplicates allowed) and `remove_row_set` frees it; a series that names it in `SeriesConfig::highlight_rows` (serde-defaulted and omitted while `None`) draws those rows as its picked selection draws them, under the picked selection; a monotonic line, which keeps only its envelope, draws a highlighted sample as the envelope span of its pixel column. A row is a point's, an atom's, a parallel row's, a tile matrix entry's or a tree node's index, a category, a bin, a ribbon's link, a network edge, a polygon, a triangle, a matrix cell's `y * x_cells + x` or a monotonic sample index; a highlighted tree node draws its own edge, where a picked one draws its subtree. Every family that draws a picked selection draws a highlight; energy levels and Feynman diagrams, drawn from the configuration, refuse `highlight_rows` (`RuleKind::HighlightRowsNotDrawn`), and streamed sources refuse it (`RuleKind::StreamedHighlightRows`). New rule kinds for row sets: `RowSetOrder`, `RowSetRange`, `RowSetOverflow`, `NotRowSet`. The browser page gains `upsertRowSet`, `removeRowSet` and `selectedRows` (a `Uint32Array`), forwarded by `<figgy-chart>`. Example: `linked_selection`.
  - *Shaders.* One new bind group layout (`highlight_rows.wgsl`: style, pool, `HighlightRows`) and 11 pipelines (the ring kinds, the histogram bin outlines and the monotonic line's column spans), each created by the first frame that draws a highlight and never prewarmed. Every other family reuses its selection entry through a style flag (`SELECTION_ROWS_SHAPE`, `selection_rows.wgsl`). `SurfaceOut` gains a flat `picked` (location 4). See `SHADER_COMMON.md` §5.38 and §5.39. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#linked-selection-across-charts-651).

- **Arrow ends: open, barbed, round, flat and none, at either end** ([#830](https://github.com/shim9610/figgy/issues/830)). `ArrowStyle` gains `head: ArrowHead` (at `to`, default `Filled`) and `tail: ArrowHead` (at `from`, default `None`), both serde-defaulted and omitted while default, so every arrow written before draws as before. `ArrowHead` is `Filled`, `Open`, `Barbed`, `Round`, `Flat` (an inhibition bar) or `None`; every kind is `head_length` deep and `head_width` wide in the shaft's colour, and with both ends set each takes at most half the shaft. The ends go through the existing parts (triangle, polygon, stroke), so the raster, the GPU annotation layer, the SVG and PDF exports and the hit bounds draw them alike. No WGSL, pipeline or binding change.
- **Picture annotations** ([#830](https://github.com/shim9610/figgy/issues/830)). `AnnotationKind::Image { from, to, image }` stretches a PNG file over the rectangle between two anchors, clipped to the plot area: a logo, a micrograph, a gel photo or a structure drawn beside the data. The file lives in the document (`image: Arc<[u8]>`, base64 in JSON), so a saved document carries its pictures; cloning or editing a config shares the bytes. It is hit, dragged, resized by its eight compass handles and selected as a `Rect`, and drawn on the overlay.
  - *Drawing.* The GPU annotation layer decodes the file once per atlas build into the layer's atlas, with a chain of box-filtered half-size levels beside it; a new piece kind samples the level whose texels are nearest the screen's pixels without being fewer, bilinearly. Pans, zooms and drags do not decode again. The PNG export draws through that layer; the SVG and PDF exports resample the same level at the export's resolution and embed it as an image. A file that does not decode draws nothing.
  - *Memory.* The document keeps the encoded file once. The GPU keeps the decoded picture and its levels (at most 1.5 × width × height × 4 bytes) in the atlas, charged as before; a picture whose block exceeds the device's texture size starts its chain at the first level that fits. Nothing decoded stays on the CPU.
  - *Rules.* Bytes that do not start as a PNG file are refused as `RuleKind::AnnotationImage`. The picture's size is not capped (rule 10).
  - *Feature.* `annotation-image` (model, renderer and web; on by default). A build without it refuses an image annotation as `FeatureDisabled`.
  - *Shaders.* `annotation_marks.wgsl` gains piece kind 3 (`image_sample`): no new module, pipeline or binding; measured in `ci/shader-compilation.md`.
  - *Web.* The kind's JSON key is `Image`, its `image` a base64 string (`figgy-types.d.ts`, SCHEMA.md).

- **Turned tick labels, axis titles and text notes** ([#819](https://github.com/shim9610/figgy/issues/819)). `LabelStyle::angle_degrees`, `AxisTitleOptions::angle_degrees` and `AnnotationKind::Text { angle_degrees }` turn text clockwise on screen by up to a quarter turn either way (`-90..=90`); `None` keeps today's look. A turned tick label turns about its end nearest the tick, moved so it reaches no closer to the axis than a level label: under an x axis `-45` reads up toward its tick, the usual look for long category names. A y axis label turned a quarter turn runs along its axis and stands centred on its tick ([#893](https://github.com/shim9610/figgy/issues/893)). An axis title turns about its centre, and its offsets keep the side's frame, so a drag moves it as before. A text note turns with its box about its anchor (the point `align` names). Numeric and timestamp labels are thinned, and category and genomic labels staggered into rows, by the room two parallel turned labels need, so turned labels can stand closer than level ones; a second row steps past the turned block's depth ([#892](https://github.com/shim9610/figgy/issues/892)), and a timestamp axis plans its step by the same room. A turned text note is kept when its turned box lies on the panel, whatever its level box does ([#896](https://github.com/shim9610/figgy/issues/896)). The fitted layout, the colourbar title's clearance, hit regions, selection boxes and drags use the turned block's bounding box; SVG and PDF write a rotate transform. The angles are drawn on a rectangular chart's axes and the colourbar's tick labels; a polar, ternary, 3D or parallel chart, and a colourbar title angle, are refused with `RuleKind::TextAngleChart`, and an angle outside the range or not finite with `RuleKind::TextAngle`.
  - *Copies.* None: the turn is computed per draw from the borrowed configuration; a turned note's box is a four-corner array.
  - *Migration.* The three fields are `Option` with `skip_serializing_if`, so older documents read, save and draw unchanged. `LabelStyle` and `AxisTitleOptions` are `#[non_exhaustive]`. A Rust literal or exhaustive pattern of `AnnotationKind::Text { .. }` without `..` adds `angle_degrees: None` (or `angle_degrees: _` in a pattern).

- **Shape annotations take fill patterns** ([#830](https://github.com/shim9610/figgy/issues/830)). `ShapeStyle::pattern: Option<FillPattern>` (`with_pattern`) draws the line and dot patterns of bars (#790) inside a rectangle, ellipse or polygon, over its fill: in the pattern's colour, or the same automatic contrast of the fill that bars use, or dark grey over a shape without a fill. Each band and dot is the shape's outline cut to it, so a pattern never crosses the edge, a concave notch included, and the lines keep their places on the chart's logical pixel grid as on bars. The pattern is serde-defaulted and omitted from JSON while `None`, so older documents read, save and draw unchanged; an invalid pattern is refused as `RuleKind::AnnotationPattern`. The parts are ordinary filled polygons, so the GPU annotation layer, the SVG and PDF exports and the hit test (unchanged: the shape's outline) need nothing new. On a web page the field is `pattern?: FiggyFillPattern | null`. No WGSL, pipeline or binding change; no data copy.
- **Edge series: pathway and interaction networks** ([#669](https://github.com/shim9610/figgy/issues/669)). `DataRenderType::Edges(EdgeSeries)` draws the edges of a node-link diagram: a signalling pathway, a protein interaction network or any graph whose layout the host computed. The series' `x_column` and `y_column` hold each edge's source and target node rows, as `u32` columns or as `f32` columns of whole numbers, and `nodes` names an xy scatter series in the same layer whose markers are the nodes. Each edge reads its ends from the node columns on every draw, so a moved node moves its edges and nothing per edge is copied: an edge costs its two rows, 8 bytes as `f32` or 16 bytes as `u32` (STRING 12.5's whole human network, 5,413,027 links, is 43 MB as `f32`). An edge stops at its nodes' markers (their size, mapped size included, plus `gap_px`), ends in `EdgeHead::None`, `Arrow` or `Bar` (an inhibition), and `bend` bows it to the right of its direction, so a pair of opposite edges separates. A colour column through `Config.colorbar` (`color_map`) and a width column (`width_map`) map one value per edge. Hover and click answer `PickedData::Edge { edge_index, .. }` (a node's marker wins over an edge under it), the picked highlight redraws the edge in the selection style, and `step_selection` moves over edges. No count limit (six million edges are tested). Edges do not take part in the axis fit. Precise draw style only; a streamed column is refused, and the SVG and PDF exports with data marks refuse the series (`VectorDataUnsupported`). New rules: `EdgeNodes`, `EdgeColumns`, `EdgeSize`, `EdgeBend`, `EdgeColorColumn`, `EdgeColorbar`, `EdgeWidthMap`, `EdgeCoordinates`, `EdgeAxis` and `StreamedEdges`. On a web page, the series is set through the series JSON (`"Edges"`), a pick reports kind `"edge"`, and `selectionDetails` reports the edge's row, its source and target node rows and its mapped values. The example `pathway_network` draws the EGFR pathway and a 19,700-protein interactome. Cargo feature `network` (default on) in `figgy-model`, `figgy-renderer` and `figgy`.
  - *Shaders.* A fifth form of the vector module, `vector_edges` (`vector/vector_input_edges.wgsl`, `vector/edge_entry.wgsl`; rule 9: the glyph and projection fragments are the vector module's), compiled when a panel first draws an edge series: a draw and a selection pipeline per target, and a pick kernel with its reduction. No new bind group layout: the edge table lives in the vector grid table.
  - *Compatibility.* `DataRenderType`, `PickedData` and `PickedDataRef` gain an `Edges` / `Edge` variant; all three are `#[non_exhaustive]`, so no match outside the crates breaks. Older documents read, save and draw as before.

- **Hi-C contact maps: a heatmap turned 45°** ([#663](https://github.com/shim9610/figgy/issues/663)). `FieldSeries::projection` (`FieldProjection::Grid` by default, `Diagonal`) draws the upper triangle of a matrix whose x and y coordinates are positions on one axis, such as the bins of a chromosome region: cell `(i, j)` is the diamond centred at `((x_i + y_j) / 2, y_j − x_i)`, so the diagonal lies along the genomic x axis, the height is the distance between the two bins, and docked genome tracks share the x axis. The mirror half is not drawn. The host uploads the matrix as it is; the renderer maps each pixel back to its cell, so nothing is resampled or copied. The fill (flat or interpolated, continuous or bands), the cell pick (the matrix indices), the picked outline (the diamond's edges), `step_selection` and the auto-fit (x from `(x_min + y_min) / 2` to `(x_max + y_max) / 2`, y from 0 to `y_max − x_min`) read the same cell. New rules: `DiagonalContours`, `DiagonalHexagonalGrid`, `DiagonalAxes` (linear, unbroken, not categorical), `DiagonalChart` (no 3D or polar chart) and `StreamedDiagonal`. JSON: `"projection": "Diagonal"` on a `Heatmap`, omitted while `Grid`. The example `hic_contact_map` draws both views.
  - *Shaders.* The field grid's `field_lookup` (`common/field_grid.wgsl`) gains the diagonal back-mapping behind a new flag bit, `FIELD_DIAGONAL` (512), and the y coordinate column is located on the x axis when it is set. No binding, bind group layout, entry point or pipeline is added or removed; the prewarm contract is regenerated (source keys only). Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#diagonal-fields-663).
- **Multichannel fluorescence images** ([#662](https://github.com/shim9610/figgy/issues/662)). `DataRenderType::ChannelImage(ChannelImageSeries { channels, shading, opacity })` draws one grayscale matrix per channel (a DNA stain, a membrane marker, a probe), each in its own colour and added, as a microscope viewer does. Each `ImageChannel { name, matrix, color, window, gamma, visible }` adds `color · clamp((v − lo) / (hi − lo), 0, 1)^gamma` per pixel; the sum is clamped to 1. A non-finite value adds nothing, and a pixel no visible channel covers is unpainted and not picked. The channels share the series' lattice as an `RgbImage`'s do, and there is no channel count limit. A window, gamma, colour or visibility edit rewrites a 32-byte channel entry; the matrices are never copied. Hover, click, `step_selection` and the picked outline are the heatmap's cell interactions; `selectionDetails()` reports every channel's value as `channels`. Builder: `SeriesConfig::channel_image`. New rules: `ImageNoChannels`, `ImageChannelWindow`, `ImageChannelGamma` (the lattice, opacity, 3D, polar and streaming rules are the RGB image's). Model accessors `DataRenderType::image_grid_count` and `image_grid` count and name an image's grids. The example `fluorescence_channels` draws three of four channels with a channel legend.
  - *Shaders.* The image path of the field fill (`common/field_paint.wgsl`) is generalized: `image.z` channels are read from the grid table at the channel stride, their windows from the `levels` binding and their colours and gammas from `level_colors`, so no binding, bind group layout, entry point or pipeline is added. An `RgbImage` is three channels in pure red, green and blue with its range as every window, drawn with the same arithmetic as before. The prewarm contract is regenerated (source keys only). Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#channel-images-662).
  - *Compatibility.* `FieldSeries` and `RuleKind` are `#[non_exhaustive]`, so no literal or match outside the crates breaks. Older documents read, save and draw as before.

- **The field contour pick compiles in seconds on SwiftShader again** ([#837](https://github.com/shim9610/figgy/issues/837)). Since #701 (#630) the contour cell sample read its four corners through two `GridColumnRef` structs, and the contour pick inlines that sample in every step of its walks: Chromium's SwiftShader took about 80 s to compile the full set's contour pick (0.19.8: 9 s), past `ci/shader_compile.cjs`'s 30 s budget, and a contour chart on a Web Mercator, probability or broken axis waited that long for its first frame and first pick in the browser. The sample reads each corner directly with its column's header; values, picks and images are unchanged.
  - *Shaders.* `field_grid.wgsl`: `grid_value_in` and `contour_sample_cells` read through `pool_pair`; no binding, layout or pipeline changes. Measured in `ci/shader-compilation.md`: the pipeline 79.3 s to 9.8 s, the browser contour scene's first frame 91.0 s to 16.6 s and GPU process peak 1,224 MiB to 712 MiB; lavapipe within spread.
  - *Migration.* None.

- **Fix: dashes of axis, grid and frame lines in a scaled export** ([#829](https://github.com/shim9610/figgy/issues/829)). A config carried to another scale (`scaled_config`, the 2x PNG and the vector exports of it) drew the decoration dashes at the 1x length while the series' dashes doubled. `CanvasSink` and the vector sink now scale a dash pattern by the sink's scale times the carried one. Since the carried-scale sinks (#357, 0.19).
- **Fix: the legend's border in a scaled export** ([#860](https://github.com/shim9610/figgy/issues/860)). The legend box was stroked one output pixel wide at every scale (1 against 6.25 for a 1 px gridline at 600 dpi), so a print showed a hairline. The chrome pass now draws it one logical pixel wide at the scale the config carries, as the size legend's border; both borders are now stroked inside the box at every scale (they were centred on its edge), so no border ink reaches past the legend's hit region into a neighbouring axis line's. At 1x the border moves half a pixel inward. Since the carried-scale chrome (#357, 0.19).
- **Fix: dashes of annotation lines, arrows and shape borders in a scaled export or display** ([#861](https://github.com/shim9610/figgy/issues/861)). The annotation layer of a scaled Cartesian document scaled the widths but kept the dash pattern at its 1x length in the PNG and on screen. The layer now takes the scale the config carries (`RasterRequest::carried`, internal) and scales dashes as the chrome does (#829); its text is hinted only at 1x, as the chrome's and the vector export's. Since #357 (0.19); the GPU marks of #603 kept it.
- **Tests: the decoration oracle judges strokes as strokes** (#860, #861). I5 also compares a strokes-only palette (glyphs and the legend fill transparent), so the stroke parts of text elements are held to the stroke limit, and the annotation items' export ink at 1x and 2x, in full and strokes only. `export_stroke_scale` checks every stroke width and dash of 14 scenes and of dashed annotations in SVG at 2x and 4x (6.25x does not fit in WARP on the dx12 CI).
- **Fix: `fit_layout` kept an axis title offset placed beside other labels** ([#897](https://github.com/shim9610/figgy/issues/897)). A title offset the fit placed beside two rows of category labels stayed when the labels went to one row, in a later pass of the same call or a later call, since the title still cleared them inside the narrower band: the title sat on the chart's lower edge (0.82 px below it against 11.82 px for the same chart fitted fresh). When the fit resizes a band, its title is now placed as from no offset, on every side and for the colourbar; a band that keeps its width keeps a title the host or a drag offset, as before. No state is stored. Since #357 (0.19). The `auto_layout` tests fitted each chart once from its defaults; they now refit a chart whose labels shrank, which fails on the old rule.
  - *Migration.* None. Refitting a chart whose bands change re-places their titles.
- **Fix: `fit_layout` replaced a chosen `Plain` number format with powers of ten** ([#891](https://github.com/shim9610/figgy/issues/891)). `auto_layout` switched an axis or colour bar to `Power` when its labels printed more than five digits or ran past five ems, for `Plain` as for `Decimal`, so the decimals, thousands separator, prefix and suffix the host chose (#820) were lost: `$80,000.0` became `8×10⁴`. Only `Decimal`, the default, switches now; a `Plain` axis keeps its format and its band grows to hold its labels. Since #357 (0.19), which treated `Plain` as a default; #820 gave it the options that made the loss visible. The `auto_layout` test covered `Decimal`, `Timestamp` and categories but no `Plain` axis; it now does, and fails on the old rule.
  - *Migration.* None. A fitted `Plain` axis with long labels keeps its labels and takes a wider band.
- **Fix: selection outlines four times as wide in a 2x export or display** (polygons and fish plots, edges, trees, parallel rows). `picked_data` widths arrive scaled with the config (`Config::scale_in_place`), and these highlights multiplied them by the display scale again; a row set highlight without `picked_data` took the default look unscaled on polygons. Every highlight now reads its look from one place, scaled once. Since the parallel row highlight (0.19, Nov 2026), and in 0.20 the tree (#646), edge (#669), polygon (#650) and row set (#651) highlights. `tests/*_render.rs` and `linked_selection` compare each kind's highlight ink at 1x and 2x (`harness::check_highlight_scales`), which failed at 7 to 9 times on the old code.
  - *Migration.* None. Scaled exports of dashed decorations change: the dashes are as long as the 1x pattern doubled.
- **Fix: open triangles and line colours in legend marks** ([#824](https://github.com/shim9610/figgy/issues/824)). An open triangle's legend sign is now `△ ▽ ◁ ▷` (it was the filled sign), drawn from the bundled math face through the per-character fallback, after Liberation Sans. A line series with markers gives its rules the line colour and its sign the point colour. A build without `font-math` draws the open signs only from a registered or (native) system face that has them.
  - *Migration.* None.
- **Fix: pale rim beside images in PDF and SVG** ([#828](https://github.com/shim9610/figgy/issues/828)). The transparent pixels of an image written into a vector export (a heat map's data pass, a raster stand-in) take the colour of a near kept pixel, keeping alpha 0, so a viewer that smooths the image no longer mixes black into its edge. Visible pixels do not change.
  - *Migration.* None. The bytes of the written images change at transparent pixels only.

- **Spatial omics view and chromosome ideograms from existing series** ([#661](https://github.com/shim9610/figgy/issues/661), [#679](https://github.com/shim9610/figgy/issues/679)). Two new examples, no new API. `spatial_omics` draws a stained tissue image (`RgbImage`), the segmented cells as one polygon series coloured by cluster through a category table, and every transcript as one scatter series coloured by gene through the point style table; `--bench` measures registration, export and pick and doubles the section until the column pool refuses it. `ideogram` draws the 24 human chromosomes with their 862 GRCh38 cytogenetic bands from a bundled UCSC table (`examples/data/ucsc/`) as polygons on a categorical x axis and an inverted y axis, with the round ends and the centromere's narrowing computed by the host, and copy-number calls beside them. Tests: `spatial_omics_render` (layer order at 1x and 2x, picks across the layers) and `ideogram_render` (polygons on a categorical, inverted axis).
- **Heat map cell borders, gaps and outlined cells** ([#827](https://github.com/shim9610/figgy/issues/827)). `FieldFillConfig` gains `cell_border` (`CellBorder { color, width }`: a line centred on every cell edge), `cell_gaps` (`CellGaps { after_x, after_y, width }`: a clear band after each listed cell index along x and along y, taken half from each neighbouring cell so no cell moves on its axes) and `outlined_cells` (`CellOutlines { cells, color, width }`: a stroke inside each listed `[x, y]` cell), in logical pixels scaled with the export. A heat map with a cell style draws and picks through its own fragment and pick entries (`fs_field_cell_style`, `pick_field_cell_style`), compiled only when one is drawn, so a plain heat map's pipelines are unchanged; the pick reads the same test as the draw, so a pointer in a gap picks nothing and a border or outline picks its cell. The lists are configuration, copied once into the series' grid table and binary-searched per fragment: any number of indices (4,000 gaps and 8,000 outlined cells are tested), no column copy. Only a `Flat` heat map of `Edges` or `Centers` cells on a flat, rectangular chart draws them (`RuleKind::HeatmapCellStyleLattice`); widths are `0..=64` and lists strictly increasing (`HeatmapCellStyle`); a streamed source is refused (`StreamedHeatmapCellStyle`). `FieldParams` grows from 80 to 144 bytes; one draw pipeline and one pick kernel are added, no binding or layout (measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#heat-map-cell-style-827)).
  - *Migration.* A Rust struct literal of `FieldFillConfig` needs `cell_border: None, cell_gaps: None, outlined_cells: None` (or `..FieldFillConfig::new()`). JSON documents are unchanged.

- **Polygon series: many filled polygons from columns** ([#650](https://github.com/shim9610/figgy/issues/650)). `DataRenderType::Polygons(PolygonSeries)` draws the cell boundaries of a segmented tissue image, regions of interest or any set of closed shapes. `x_column` is a ragged column (`upsert_ragged`) whose values are every vertex's x and whose group `p` is polygon `p`; `y_column` holds every vertex's y. A NaN vertex starts another ring of the same polygon, and the fill follows the even-odd rule, so a ring inside another is a hole. Polygons draw in order, each over the ones before. `PolygonColor` colours them singly, by one value per polygon through `Config.colorbar`, or by one category index per polygon with a table of `PolygonCategory` (any number of categories). `fill_opacity` 0 with a `PolygonOutline` draws boundaries only; the outline strokes in its own colour or each polygon's. Hover and click answer `PickedData::Polygon { polygon_index, .. }`, the picked highlight strokes the polygon's rings, and `step_selection` moves over polygons and polygon series. The renderer computes the pixel coverage and the outline on every draw and stores nothing per polygon: no data copy, no triangulation, no count limit (2,000,000 polygons and a polygon of 1,000,000 vertices are tested). Precise draw style only; a streamed column is refused (`StreamedPolygons`), and the SVG and PDF exports with data marks refuse the series (`VectorDataUnsupported`). New rules: `PolygonVertices`, `PolygonColumnLength`, `PolygonNeedsColorbar`, `PolygonColorColumn`, `PolygonFillOpacity`, `PolygonOutlineWidth`, `PolygonOutlineOpacity`, `PolygonNothingDrawn` and the chart-kind refusals. On a web page, the series is set through the series JSON (`"Polygons"`), and `selectionDetails` reports the polygon's index and its value or category. Cargo feature `polygon` (default on) in `figgy-model`, `figgy-renderer` and `figgy`.
  - *Shaders.* A new module, `polygon` (`polygon.wgsl`), compiled when a panel first draws a polygon series: a draw and a highlight pipeline per target, and a pick kernel with its reduction. `edge_cover` and `ramp_integral` moved unchanged from `annotation_marks.wgsl` into the shared `common/area_coverage.wgsl`. No existing pipeline or bind group layout changes. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#polygon-series-650).
  - *Edge index.* A pixel walks only the edges near it: every draw and pick of a series with a polygon of more than 33 vertices first builds, on the GPU in its own pixel frame, the pixel box of each run of 32, 1,024 and 32,768 vertices (32 B per run, about one byte per vertex, dropped after the draw). A fragment skips each run that lies wholly inside its polygon and misses the square around it, adds a run wholly left of it from its two ends (an exact integer count of its row crossing), and draws a run under 1/16 pixel as its chord (area error under 1/256 pixel). The image is the full walk's, bit for bit, except at those chords, within one level. On an Apple M4 a polygon of 100,000 vertices over the plot took 5.5 s to export at 1x and now 19 ms; one of 1,000,000 was not drawn (Metal reset the GPU) and now takes 31 ms. A series whose polygons all have at most 33 vertices uses plain pipelines without the index code, so a chart of small polygons compiles as before; measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#polygon-edge-index-650).
  - *Compatibility.* `DataRenderType`, `PickedData` and `PickedDataRef` gain a `Polygons` / `Polygon` variant; all three are `#[non_exhaustive]`, so no match outside the crates breaks. Older documents read, save and draw as before.

- **Shape annotations can reach into the margin** ([#799](https://github.com/shim9610/figgy/issues/799)). Rectangles, ellipses and polygons were always clipped to the plot area, while texts and arrows may use the whole panel, so a frame round an axis label or a shape running from the plot into the margin could not be drawn. `ShapeStyle::area` (`ShapeArea::Plot`, the default, or `ShapeArea::Panel`; `with_area`) chooses the rectangle the shape is clipped to. It is serde-defaulted and omitted from JSON while `Plot`, so older documents read, save and draw unchanged. The hit test, the selection box, drags, the PNG export and the SVG/PDF marks all read the same clipped geometry; a `below` shape in the margin is drawn under the axes. On a web page the field is `area?: "Plot" | "Panel"` (`FiggyShapeArea`). The 6..160 px limit of an annotation text is unchanged: it applies on paper, and display and export scales draw a 9 px text at 0.3x without refusing it; this is now documented on `Config::scaled`, `AnnotationLayer::validate` and in `CONFIG.md`. No WGSL, pipeline or binding changes; no data copy.

- **SVG and PDF text as text** ([#793](https://github.com/shim9610/figgy/issues/793)). `ExportOptions::with_text(VectorText::Text { embed_fonts })` writes an SVG or PDF export's labels as text a reader selects, searches and copies (Hangul included), each glyph at the pen the layout computed. PDF: each face is embedded as a subset of the glyphs the page draws (TrueType `FontFile2` or bare CFF `FontFile3`, through `subsetter`) behind a Type0 font with `Identity-H` and a `ToUnicode` CMap, shown with `Tj`. SVG: `<text>` runs with an `x` and a `y` per character; with `embed_fonts` each face is that subset made into a web font (a `cmap` and the face's `OS/2` added) in an `@font-face` data URI, without it the runs name the face's family. Math layout glyphs stay outlines. New errors: `FiggyError::FontEmbeddingRestricted { family }` for a face whose OS/2 `fsType` forbids embedding, and `FiggyError::VectorTextUnsupported { reason }` for a build without the new default feature `vector-text` (renderer and web). On a web page, `exportSvg(scale, { text: "text", embedFonts })` and `exportPdf` (new page step `_beginExportVector`; codes `font_embedding_restricted`, `vector_text_unsupported`). `VectorText::Outlines`, the default, writes the same bytes as before. Additive: `ExportOptions` is `#[non_exhaustive]`.
- **Heat maps and radial slices as vector marks** ([#792](https://github.com/shim9610/figgy/issues/792)). With `VectorData::Marks`, a heat map (`Field`) on a rectangular lattice with a flat continuous fill is written as rectangles instead of being refused: a GPU emit next to the field draw (`vector_emit_field_cells`) places and colours every cell with the draw's own functions, the writer merges each row's runs of one colour into one rectangle, snaps edges to output pixels and lets an opaque cell reach half a pixel under its right and lower neighbours, so viewers show no seams. A picked cell's outline is written as four rectangles inside it (`vector_emit_field_selection`). Interpolated shading, a banded fill, a hexagonal lattice and contour lines are still refused with `FiggyError::VectorDataUnsupported`. A radial chart's flat slices (the `Flat` material, level, without depth, shadow or rounded corners, as `RadialStyle::sunburst()`) are written as paths: two arcs and two edges per slice (a ring for a whole turn), moved by its explode, in its colour brightened by its hover or selection emphasis, with its fill pattern and its outline bands; slices that are not flat are refused as before, and the stepped export of a flat chart finishes at once (`VectorExportStep::Done`). The file's outline band is one width all round where the frame's narrows to 1/√2 of it on diagonals (under a pixel at the usual widths). On a web page, `exportSvg(scale, { vectorData: "marks" })` and `exportPdf` of a radial chart write the paths; map charts still reject it. No cell or slice limit; the file grows with the runs of cells (about 60 bytes each in SVG).
  - *Shaders.* The field module's entry points moved unchanged into `field_entry.wgsl`; `field_paint.wgsl` splits `field_continuous_color` and `field_ramp_color` out of `field_value_color` (same colours). One new module, the field emit, compiled by the first heat map export with marks. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#heat-maps-and-radial-slices-as-vector-marks-792).
  - *Compatibility.* No public item changes. An SVG or PDF export with marks that failed for a flat heat map or a flat radial chart now succeeds; the default `VectorData::Image` writes the same bytes as before.

- **Legend line height, outlined swatches and a radial legend** ([#825](https://github.com/shim9610/figgy/issues/825)). `RichText::line_height_em: Option<f32>` (0.8 to 4 font sizes, serde-defaulted and omitted while `None`) sets the least baseline-to-baseline distance between lines in the one rich text layout, so it spaces a legend's entries and the lines of any title or annotation; a line whose ink reaches further never overlaps its neighbour, and `None` keeps the earlier spacing, so released documents draw the same. `RichSegment::swatch_outline: Option<SwatchOutline { color, width_em }>` draws an outline inside a legend swatch's square; `series_symbol_segments` sets it from an outlined category bar, range bar or box, and a legend built before the outline was set is reported as `LegendMismatch::MarkDiffers`. `RadialChart::legend: Option<Legend>` draws the shared legend box in its corner of the canvas below the title; `radial_legend_content(&chart)` writes one entry per drawn slice of the main ring (visible, value above zero) in its colour, fill pattern and outline. It is selected, dragged (its offset kept in `decorations` under `DecorationId::Legend`, as the title's), redrawn on edit, exported at every scale and serialized; its own offsets must be 0 (`RuleKind::RadialLegend`). A line height or swatch outline out of range is refused with the chart (`RuleKind::TextLineSpacing`). New public items: `SwatchOutline`, `RichSegment::with_swatch_outline`, `RichText::spacing_and_swatches_valid`, `legend_rect_in`, `emit_legend_in`, `radial_legend_content`, `RadialChart::with_legend`. The exhaustive `internal::fields` views of `RichText` and `RadialChart` gain `line_height_em` and `legend`.
- **Fill patterns for bars, boxes and radial slices** ([#790](https://github.com/shim9610/figgy/issues/790)). `CategoryBarStyle`, `BoxPlotStyle` and `RadialStyle` gain `pattern: Option<FillPattern>` (serde-defaulted, omitted while `None`). `FillPattern { kind, spacing, line_width, color }` draws `Diagonal`, `AntiDiagonal`, `Horizontal`, `Vertical`, `Cross`, `DiagonalCross` or `Dots` lines over the fill and any material, under the outline, with spacing and width in logical pixels (the same at 1x, 2x and 3x) and an analytic one-pixel coverage ramp; `color: None` darkens the fill, or lightens one darker than luminance 0.2. Category bars, range bars (their per-bar overrides too), box bodies and radial slices draw it in the fragment that shades the fill; violins do not. The pattern is appearance only: picks, extents, labels and highlights do not move. A legend swatch of a patterned series draws the pattern as geometry (`RichSegment::swatch_pattern`, serde-defaulted and omitted while `None`; the same paths in the PNG, SVG and PDF), and a legend built before the pattern was set is reported as `LegendMismatch::MarkDiffers`. With `VectorData::Marks`, a patterned flat fill is written as an SVG `<pattern>` or a PDF coloured tiling pattern (one per distinct pattern, colour and origin) instead of being drawn flat. GPU cost: the bar style slot, the bar override record and the category bar params grow from 80 to 112 bytes (96 to 128 for the override), a radial sector from 176 to 208 bytes, and the bar emit's category bar and range bar records gain a shape record (records per bar 2 to 3, 4 to 5); no new binding, pipeline or entry point. Measurements in `ci/shader-compilation.md`. `Material::Hatch` is unchanged.
  - *Migration.* A Rust struct literal of `CategoryBarStyle`, `BoxPlotStyle` or `RadialStyle` (in-crate, as all three are `#[non_exhaustive]`) needs `pattern: None`. JSON documents are unchanged; one saved with a pattern carries `"pattern"` on the style and `"swatch_pattern"` on its legend symbol.

- **Markers sized by a column follow the display scale on screen** ([#788](https://github.com/shim9610/figgy/issues/788)). The on-screen prepare built a scatter's value map (`point_size_map`) at a scale of 1, so mapped markers kept their document size on a display scaled by `set_display` or `ViewOptions::with_display_scale` while fixed sizes scaled; a small preview of a bubble chart was covered by its markers, and a 3D pick looked for markers of another size than the ones drawn. The screen now uses the display scale of each series' style, as the vector arrows do; exports were already right and are unchanged. Present since value maps were added (#24). No public item, wire form, shader, pipeline or binding changes.
- **`ColorMap::RdBu` is white in the middle** ([#789](https://github.com/shim9610/figgy/issues/789)). Its eight stops put the neutral colour at 4/7 of the ramp, so with `min = -max` zero was drawn slightly red and a value at +14 % of the range white. RdBu is now ColorBrewer's eleven-class RdBu, whose sixth stop (247, 247, 247) lies at exactly 0.5; the ends are unchanged. Every heat map, contour, colour bar and mapped colour that uses RdBu changes colour between the ends (released documents in `tests/` use no RdBu). No public item or wire form changes; `ColorMap::RdBu.stops()` returns 11 colours.
- **Every piece of a broken axis keeps a label** ([#791](https://github.com/shim9610/figgy/issues/791)). Since #769 the labels of a broken linear axis follow one stride over the whole axis and a label after a cut that meets the one before it is dropped, so a short piece could lose every number. Now a piece with no label on the stride keeps its middle label, and when two labels meet over a cut the piece with more labels gives one up (the later one on a tie, as before). The issue's axis (-9.3 to -3.7, -4.4 to -4.1 cut) shows -4.0 after the cut instead of -4.4 before it. Hit tests and drags read the same labels. No public item or wire form changes.

- **Annotation tracks docked beside a plot** ([#647](https://github.com/shim9610/figgy/issues/647)). `Subplot::dock` (`Option<TrackDock>`, serde-defaulted and omitted while `None`) makes a subplot a track that stands beside one side of another panel's plot and shares its rows or columns through the axis link it requires (`link_y` for `DockSide::Left` / `Right`, `link_x` for `Top` / `Bottom`), so a heatmap's side annotations line up with its rows without a copy of the categories or their order. `TrackDock { parent, side, gap, thickness }`; `Subplot::docked(config, parent, side, thickness)` sets the dock and the link. Tracks on one side stack outward in subplot order; the track's frame is derived from the parent's data area on every call that moves the parent's plot and on every read (`Config::subplot_frame`), the parent's ticks, labels and axis title on a docked side are drawn past the stack (a derived shift, never stored), and `auto_layout` counts the stack. A track's frame drags only across its side (gap, thickness). New rules `SubplotDockParent`, `SubplotDockLink`, `SubplotDockAnchor`, `SubplotDockSize`, `SubplotDockChart` and `SubplotDockMonotonic` (a monotonic chart has no tracks); streaming stays refused for every subplot. On a web page, `setSubplotDock(index, dock)` and `subplotDock(index)`. No WGSL, pipeline or binding change; no data copy. The placement, the decoration shift and the drags are behind the `tracks` feature of `figgy-model`, `figgy-renderer` and `figgy` (on by default); without it a document with a dock is refused with `RuleKind::FeatureDisabled { feature: "tracks" }` (`feature_disabled` in the browser), and `figgy.wasm` (release, fat LTO, one codegen unit) has 5.7 KB less code. **One shared order table, and ordered category bars.** A category order is now kept once on the GPU: the column pool holds one inverse order table (a `u32` column, 4 bytes per category) per `category_order` allocation, keyed by the `Arc`'s identity and freed once no configuration holds it, and every tile matrix, category bar series and track drawn on the order reads it; before, each tile matrix series copied the inverse into its own lane table. Ten tracks on 20,000 ordered genes keep one 80 KB table instead of ten. A reorder (a new `Arc`) uploads that one table and no column. Category bars may now be drawn on an axis with a `category_order` (the rule `CategoryOrderSeries` allows them): a bar at category position `c` stands in the order's slot for `c`, so a bar track follows a clustered heatmap's rows; a position that is not a category of the axis draws nothing. A tree (#646) may be drawn with the order on its leaf axis: leaf `r` already stands in slot `r`, so a dendrogram track beside a clustered heatmap lines up with its rows; a tree with another leaf count than the axis' categories is refused with the new `RuleKind::TreeCategoryOrderLeaves`. `Chart::new` places docked tracks as the renderer places a registered chart's, so an export of a chart that was never registered draws a track whose margins reach past the document's left or top edge beside its parent (it drew in its stored frame before). `CategoryBarParams` (80 bytes) names the table in a reserved word: no binding, bind group layout or pipeline is added; the `bar` modules grow by 2,039 WGSL bytes and `tile_matrix` by 178 (`ci/shader-compilation.md`).
- **Radial charts: hidden slices and a layout query** ([#832](https://github.com/shim9610/figgy/issues/832)). `RadialSlice::visible` (`true` by default, omitted on the wire while `true`) hides a slice and keeps its place empty: it keeps its value, so its angle and every other slice's stay, and the percentages do not change. A hidden slice draws no surface, label or leader line, is not picked, and `step_selection` passes over it; on a sunburst it hides its own sector only, and a split whose parent is hidden draws its detail circle without the connectors. `RadialChartRef::layout(size)` returns a `RadialLayout { center, inner_radius, outer_radius, labels }` in logical pixels: the main circle at rest (a sunburst's whole circle) and each drawn slice label's bounds with its leader line and drag offset, with its `RadialTarget`, from the same layout the frames draw with, computed on the CPU and kept nowhere. On a web page, `radialLayout(chart)` returns it in physical canvas pixels, and a slice's JSON takes `"visible": false`. The `labels` vector (one entry per drawn label) is the one new `Vec`. No WGSL, pipeline or binding change; no data copy.
  - *Migration.* A Rust struct literal of `Subplot` needs `dock: None`. JSON documents are unchanged.
- **Exports keep their pipelines, and can be prepared ahead** ([#795](https://github.com/shim9610/figgy/issues/795)). The renderer keeps the export target's pipeline set (the export format at its sample count, of the renderer's shader set) after an export instead of dropping it, so a second export compiles no pipeline; a change of shader set or sample count builds a new set. `Renderer::prepare_export(source, options)` (async) and its step form `begin_prepare_export` (`None` once prepared, or `Some(ExportReadiness)` in a browser while compiles run) compile and keep what the export draws with, without drawing it. `Renderer::release_export_pipelines()` drops the kept set. On a web page, `prepareExport(chart, scale)` and `releaseExportPipelines()` (and on the element and page chart objects); a map or radial chart's export draws with its own pipelines, so preparing it does nothing. Streaming is not extended: a streamed series is refused as by the export. Cost: the kept pipelines' driver memory until released. No WGSL, binding or layout change.
  - *Migration.* None: additive.
- **Rings docked round a polar chart** ([#666](https://github.com/shim9610/figgy/issues/666)). `DockSide` gains `Outer` and `Inner`: a polar subplot docked with them is a ring round a polar parent's outer ring or inside its hole, for a Circos plot's tracks. `Subplot::docked` links `link_x`, so the ring shares the parent's angle axis (a genomic axis included). Rings on one side stack outward (`Outer`) or inward (`Inner`) in subplot order, `gap` and `thickness` in logical pixels along the radius; the ring's square frame and its annulus are derived from the parent's ring on every read, and the ring's own `inner_radius_fraction` is not read (a thin ring may need more than its 0.9 cap). The parent's ring shrinks by the outer stack so its angle ticks and labels stand past the outermost ring where they stood before. A ring drags radially: a move changes its gap, an edge its thickness. On the base layer a pointer belongs to a ring only inside its annulus (`Config::subplot_at`), so the parent's ring, the gaps and the hole stay the parent's though the ring's square frame holds them. `RuleKind::SubplotDockChart` now also refuses a ring on a rectangular chart and a rectangular track on a polar one. On a web page, `setSubplotDock` takes `"Outer"` and `"Inner"`. Behind the `tracks` feature. No WGSL, pipeline or binding change; no data copy.
- **Range bars on polar charts: Circos interval rings** ([#666](https://github.com/shim9610/figgy/issues/666)). Range bars, refused on polar axes until now, are drawn as annular sectors: horizontal bars run along the angle between their start and end in a radial slot (a Circos plot's cytobands, a heatmap ring of genome bins, CNV segments, genes; on a genomic angle axis each row's segment is added as on a rectangular chart), vertical bars run along the radius in an angular slot. Each sector draws, picks as its row (`PickedData::HistogramBin`), is ringed when picked and steps at 1x and 2x, on subplots and docked rings too; a million intervals draw. Whiskers, connectors, progress and value labels have no polar form and are refused with `RuleKind::PolarRangeBars`, whose text now says so; range links stay refused (`PolarRangeLinks`), as do streamed sources (`StreamedRangeBars`). The `circos` example now draws its ideogram as cytobands and adds a heatmap ring, every ring docked inside the ideogram (`tests/circos_render.rs`). No new public item or binding; nothing is stored per bar. A colour-mapped ribbon in a subplot now reads its subplot's colour bar in the model's series rules as the renderer already did; `Config::validate_series` read the root's and refused it with `RibbonColorbar` (since #649).
  - *Shaders.* Polar range bars draw, ring and pick through a fragment and entries of their own (`range_bars_polar.wgsl`, `range_bars_polar_entry.wgsl`) in two new lazily compiled modules, `bar_range_polar` and `bar_range_polar_genomic`, with pipelines of their own (two precise, two genomic and two pick kernels), built on the rose wedge's sector (`radial_sector.wgsl`). A renderer that draws no range bars on a polar chart compiles none of them; the bar module and its pipelines are as before (a shared helper moved: +893 bytes, 0.3%). No binding or bind group layout is added. SHADER_COMMON.md §5.18. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#polar-range-bars-666).
- **Export fixes: hatch at every scale, radial marks refused, fewer compiles** ([#790](https://github.com/shim9610/figgy/issues/790), [#792](https://github.com/shim9610/figgy/issues/792), [#795](https://github.com/shim9610/figgy/issues/795)).
  - *Hatch (#790).* The limit that keeps `Material::Hatch` stripes apart read the unit in output pixels, so a 2x export had twice the stripes of the screen at 1x (a 3x export as many as 2x). It reads logical pixels now: every scale draws the 1x stripes, on a high-DPI screen too, and a 1x image is unchanged. On a fill darker than luminance 0.2 the stripes lighten the fill instead of darkening it, so black and very dark fills show them. Present since the material was shared by bars, boxes and sectors.
  - *Radial marks (#792).* A radial chart's SVG or PDF export with `VectorData::Marks`, whole or in steps, embedded the slices as an image without an error, against the option's documentation; it now fails with `FiggyError::VectorDataUnsupported` with an empty `series_id`. A panel group without series writes no data image and waits for no readback, with marks or without. Present since #752.
  - *Compiles (#795).* The vector marks' bar emit compiles only the entries the exported layers use instead of all 13 on the first bar, an export builds its pipelines over the renderer's own shader modules, and the modules an export compiles are kept for the screen and the next export. Export pipelines are still created per export.
  - *Shaders.* `material_surface` and `material_texture` take the display scale; a sector carries it in its reserved `effects.x` lane and a surface in `SurfaceParams.display_scale` (a former padding word). No binding, layout, entry point or pipeline is added or removed. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#export-fixes-790-792-795).
  - *Migration.* None: no public item or wire form changes. A 2x or larger export of a hatched chart, and any image of a hatched dark fill, changes as described.

- **A radial chart larger than the texture limit draws the part it shows** ([#615](https://github.com/shim9610/figgy/issues/615)). `RadialChartMut::prepare_visible(size, scale, visible, guides)` lays the chart out whole and rasters its labels for `visible` alone, a rectangle in the chart's physical pixels, so only `visible` has to fit the device's `max_texture_dimension_2d`; `RadialFrame::window` names it, and picks, the hit map and decorations still answer for the whole chart. `prepare_frame_annotations(&frame, guides)` gives the annotation layer for the same window (`BoundedAnnotationFrame::window`). The egui `PieChart` uses a window only past the limit, so smaller pies draw as before. `prepare` of the whole chart draws byte for byte as before. A size past the limit is refused with the new `RadialError::TextureLimit { size, limit }`, which names both, and a bad window with `RuleKind::RadialVisibleWindow`.
  - *Shaders.* `radial.wgsl` reads the window's corner from the two unused lanes of `Globals.shadow` (the uniform stays 112 bytes): the frame pixel adds it, the label texture is read at the pixel minus it. No binding, layout or pipeline changes.
  - *Migration.* The texture-limit refusal was `RadialError::Invalid(RuleKind::RadialTextureLimit)`; it is now `RadialError::TextureLimit { .. }`. A match on the former moves to the new variant.
- **A monotonic chart can follow its newest samples** ([#587](https://github.com/shim9610/figgy/issues/587)). `MonotonicRange::Trailing { span }` sets the x range to the last `span` units of the samples (with several groups, of the latest group's), and the group then follows: every later append slides the window by the new samples' span, whatever its `sliding` option says. A full call with `X` or `Autoscale` stops the follow; `Trailing` again resumes it at the newest samples. The follow is stored on the group's series, `MonotonicLineSeries::follow: Option<MonotonicFollow>` (`{"follow": {"span": ..}}`, absent while the group does not follow, so older documents read and re-serialize unchanged). New rules: `MonotonicFollowSpan` (the span is finite and positive) and `MonotonicFollowMixed` (the series of one group follow alike). The web page's `setMonotonic` and `setMonotonicGroups` take `{ trailing: span }`. Migration: a struct literal of `MonotonicLineSeries` needs `follow: None` (or use `MonotonicLineSeries::new`), and an exhaustive `match` on `MonotonicRange` outside the crate cannot exist (the enum is `#[non_exhaustive]`).
- **egui_figure: `Capacity` counts columns at the width they are stored** ([#592](https://github.com/shim9610/figgy/issues/592)). Since #630 the column pool stores an `f32` value in 4 bytes and an `f64` value in 8, but `FiggyContext::capacity()` still divided by 8 bytes, so it reported half the `f32` values a device holds. `Capacity::values` and `values_in_use` now count `f32` values (4 bytes): an `f64` value counts twice. On eframe's default limits (128 MiB) that is 33.5M `f32` values or 16.7M `f64` values. The pool keeps one buffer bound as one storage binding (the maintainer's decision on #592); a host that needs more raises the limits with `raise_data_limits`. *Migration:* a host that compared `values_in_use` with a count of `f64` values divides it by two. No renderer change.
- **Several monotonic groups on one x axis** ([#618](https://github.com/shim9610/figgy/issues/618)). A monotonic chart whose groups are sampled at other rates or starts can now move its x mapping: `MonotonicChart::set_monotonic_groups(&[MonotonicGroupRef], MonotonicRange)` sets one x range (or autoscales to the union of the groups' spans) for every group in one call, and `MonotonicChart::append_monotonic_groups(&[MonotonicGroupRef], MonotonicAppend)` merges each group's new samples and, when sliding, moves every group by the same x distance: the largest span of new samples among the entries (a group with no new samples is lent with an empty source). Both return one `MonotonicUpdate` per entry, in order; a group named twice is refused (`RuleKind::MonotonicGroupRepeated`), an unknown group with `UnknownMonotonicGroup`, and a failed call leaves every group as it was. The single-group calls are unchanged and still refuse a chart whose mapping moves another group (`MonotonicSourceRequired`). In `figgy-model`, `MonotonicEnvelope::append_monotonic_by` (and `_by_ref`, `append_monotonic_ref`) slide by an x distance instead of a sample count, so groups at other intervals keep one mapping; a single group's results are unchanged. On a web page, `setMonotonicGroups(sources, range)` and `appendMonotonicGroups(samples, options)` on the chart object and `<figgy-chart>` return `FiggyMonotonicUpdate[]`. `egui_figure`'s `MonotonicPlot` draws every group it is given and slides them together; `Error::SeveralLiveGroups` is removed. No WGSL, pipeline, binding or serialized field changes; no data copy (each source is lent to the call and not kept).
  - *Migration.* `egui_figure::Error::SeveralLiveGroups` is gone: a match arm on it no longer compiles; remove it.

- **A column value outside f32's range is refused instead of changed** ([#609](https://github.com/shim9610/figgy/issues/609)). The column pool holds each value as an f32 `(hi, lo)` pair, so a finite f64 past about 3.4e38 (such as 1e300) used to upload as ±infinity and one below about 1.4e-45 (such as 1e-300) as zero: the upload succeeded, the statistics recorded the changed value, and the chart drew and picked something other than the host's data. Every upload that splits an f64 now refuses such a value: `add_column`, `add_hilo_column`, `upsert_column`, `upsert_hilo_column`, `add_columns`, records, ragged columns, batch uploads (`begin_replace_sources`) and the monotonic envelope fail with `FiggyError::Pool(AllocError::AllocationFailed { resource: "column source", .. })`, whose reason names the column, the first index written and the value, and nothing changes; a chunk of `ColumnUpload::write_range` is refused with `FiggyError::InvalidColumnUpload` and the upload continues; a streamed chunk fails as a failed source write does (`FiggyError::InvalidStreamSource`), and a streamed promotion with the pool error. f32's own range, from its smallest subnormal to `f32::MAX`, zeros, NaN and the infinities upload as before (NaN and the infinities are gaps). *Migration:* a host that uploaded such values got a wrong chart and now gets an error; scale the values into f32's range. A source writing `(hi, lo)` pairs itself (`write_pair`) is unchanged. Present since column uploads began splitting f64 values (#107). No public item, wire form, shader, pipeline or binding changes.

- **Bars on the left and the right Y axis stand side by side** ([#770](https://github.com/shim9610/figgy/issues/770)). Category bars of an overlay layer used to take the whole group width over the base layer's bars, so a series on the right axis covered the one on the left. `BarGroups::across_layers` (`with_across_layers`; serde-defaulted and omitted from JSON while `false`) counts the bars of a chart's overlays into the same slots as its base layer's: a series' slot is its place among the series of its kind (category bars, box plots, range bars, each with slots of its own) in the series list, whichever layer owns it; stacked and percent stacked bars take one slot per layer, ordered by each layer's first bar series, and each layer stacks only its own series. Every bar keeps its layer's value axis. `Config::bar_slot(series, series_id)` answers the rule. An overlay with an X axis of its own (`link_x` off) holding bars is refused with `RuleKind::BarLayersOwnX`. The draw, the pick, the picked highlight, value labels and the SVG and PDF marks read the same slots; with the switch off (the default) every image is unchanged.
  - *Shaders.* `CategoryBarParams` gains `slot` and `slots` (64 → 80 bytes, the reserved word included); the category bar, wedge and box geometry reads them instead of `member` / `members`, which still index the lane table and the stack. No binding, layout or pipeline is added. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#bar-slots-across-layers-770).
- **Reference lines can be drawn below the data** ([#771](https://github.com/shim9610/figgy/issues/771)). `AnnotationKind::ReferenceLine` gains `below: bool` (serde-defaulted and omitted while `false`): with `below` on, the line is drawn under the series, so symbols and bars cover it, in the PNG, SVG and PDF exports alike; its label stays above the data. On a web page the host decides what a press over such a line selects, from `hitAnnotation` and `pick`; the egui wrapper creates no below lines and is unchanged.
  - *Migration.* A Rust struct literal of `AnnotationKind::ReferenceLine` needs `below: false` for the former drawing. JSON documents are unchanged.
- **Tables of text beside the plot: number-at-risk and forest columns** ([#655](https://github.com/shim9610/figgy/issues/655), [#676](https://github.com/shim9610/figgy/issues/676)). `AnnotationKind::Table(TableAnnotation)` lays host-written, single-line cells along one axis outside the plot, as one annotation item whatever its size: `TableAnnotation { axis, side, offset, positions, lines, title, style }` with `TableLine { label, cells }` (one cell per position) and `TableStyle { font, font_size, color, line_gap }`. An `X` table puts its lines as rows under (`DockSide::Bottom`) or over (`Top`) the plot, each cell centred on its position and the labels left of the plot; a `Y` table puts them as columns right (`Right`) or left (`Left`) of the plot, each cell on its position's row and the labels as headers over the plot. The table keeps `offset` logical pixels from the plot edge, a cell whose position is outside the drawn span is not drawn, a fitted layout keeps room for the table and keeps the axis title beside its labels, a drag moves the offset only, and the vector export writes the cells as text. No count is capped. New rule `AnnotationTable`. On a web page the kind is `Table` in `annotations()` and `annotationPreview` (shape `table`). The new example `survival_forest` draws a Kaplan-Meier plot with its at-risk table and a forest plot with its estimate columns. No WGSL, pipeline or binding change; no data copy (the cells are SSOT text; the measured cell widths live with the placed item for one frame).
- **Axis ticks at chosen values, with text of their own** ([#772](https://github.com/shim9610/figgy/issues/772)). `AxisOptions::extra_ticks` (a list of `ExtraTick`, serde-defaulted and omitted while empty) adds a major tick at each value: its own text (`with_text`), or the axis' own number format when it has none, and an empty text hides the label of that value alone while keeping its tick and grid line. `with_mark(false)` and `with_grid(false)` leave out the tick mark or the grid line. A walked tick at the same value is replaced; walked labels that would touch an extra's label are dropped, and the extras' labels are kept. The labels are drawn, hit and dragged like the walked ones, and `fit_layout` measures them. Extras are refused on a categorical, genomic, probability, Web Mercator or time axis (`ExtraTicksAxis`), with a non-finite value (`ExtraTickValue`), with text past the label limits (`ExtraTickText`), on a colour bar and on non-Cartesian charts, and a streamed series on a chart with extras is refused (`StreamedExtraTicks`, rule 8).
- **Many columns removed in one call** ([#794](https://github.com/shim9610/figgy/issues/794)). `Renderer::remove_columns(&[&str]) -> Result<usize>` removes a batch of resident columns as one pool transaction: one validation, one picker update, one generation step, and the series that referenced any of them are dropped once. It is all or nothing: a duplicate id (`AllocError::DuplicateId`), a record member or monotonic envelope (`ReservedColumnId`) or a streamed source (`ColumnNotResident`, rule 8) refuses the whole batch and changes nothing; an id that is not registered is skipped and not counted. On lavapipe, removing 2,048 columns took 2.9 ms in one call against 576 ms one at a time. The web page gains `removeColumns(ids)` (`<figgy-chart>`, `figgy-chart.d.ts`), which updates the automatic legend once.
- **Per-group outline and fill for violins and range bars** ([#796](https://github.com/shim9610/figgy/issues/796)). `BoxPlotOverride::violin: Option<ViolinStyle>` (with `with_violin`) restyles one category's violin: its fill and outline, falling back to the override's colour and box outline as before. `RangeBarSeries::overrides: Option<Vec<RangeBarOverride>>` restyles single rows: `RangeBarOverride { row, color, style }` with a `CategoryBarStyle` (fill pattern, outline, material). An override colour needs `RangeColor::Single` (`RuleKind::RangeBarOverrideColor`), because direction, state and row colours stay the series' own. Both use the existing per-row style table of the bar shaders; no shader changes. Both fields are serde-defaulted and omitted while `None`.
  - *Migration.* A Rust struct literal of `BoxPlotOverride` adds `violin: None` and one of `RangeBarSeries` adds `overrides: None`.
- **Ticks, labels and titles that follow `cross_at`** ([#797](https://github.com/shim9610/figgy/issues/797)). `AxisOptions` gains `tick_place` and `label_place` (`AxisPlace::Edge` or `Line`), `title_place` (`AxisTitlePlace::Edge` or `End`) and `crossing_label` (`CrossingLabel::Omit` or `Keep`), all serde-defaulted and omitted at their defaults. With `cross_at` set, `Line` draws the ticks or the labels on the moved line's outer side, and `End` puts the title unrotated at the line's far end; the label the other axis' moved line runs through is left out, or with `Keep` moved past that line (when both axes keep it, the x label stands for both). Labels keep clear of the other axis' labels with the corner clearance of #272. The margins stay what the edge needs, so the data area does not move. Hit testing, selection and drag, PNG and SVG follow the drawn places. A streamed series on a chart that uses them is refused (`StreamedAxisPlace`, rule 8).
  - *Migration.* An `AxisOptions { .. }` struct literal or exhaustive pattern adds the four fields (`AxisPlace::Edge`, `AxisPlace::Edge`, `AxisTitlePlace::Edge`, `CrossingLabel::Omit`, or `_`).
- **A legend for marker size** ([#798](https://github.com/shim9610/figgy/issues/798)). `Config::size_legend: Option<SizeLegend>` (serde-defaulted, omitted while `None`) draws sample markers with the radius the series `series_id`'s `point_size_map` gives their values, in the series' marker shape and colour (or `color`), each with its value: the host's `values`, or `count` (2 to 5) round values inside the map's domain. The size map is not copied into the legend: drawing, hit testing, selection and drag borrow the chart's series (`&[SeriesConfig]`) and read it, so a series edit redraws the legend (the panel raster key holds the size map, shape and colour it drew). A legend marker is the size the series draws the same value, at 1x and 2x, in PNG and SVG; its shape sizing is the marker shaders' (`size_legend::MARKER_SHAPE_SCALE`, held equal to `visual_shape_radius` by a shader consistency test). Vertical or horizontal; it stands in its corner, after the ordinary legend when both share one. The box and the title hit (`LayerHit::SizeLegend(SizeLegendRef)`, element ids `size_legend` and `size_legend_title`, `subplot_<i>:`-prefixed for a subplot's own legend), select (`ChartMut::set_size_legend_selection`, `ChartRef::size_legend_selection`, and the same on monotonic charts) and drag (`Config::nudge_size_legend`); the web wrapper's `hitTest`, `onPress`, `onMove` and `decorationBounds` and egui_figure's pointer handling follow them. Validation: `SizeLegendCount`, `SizeLegendValues`, `SizeLegendGeometry`; each subplot draws, hits, selects and drags its own size legend; a streamed series on a chart with one is refused (`StreamedSizeLegend`, rule 8). No shader, pipeline or binding changed.
  - *Migration.* `ChartView::hit_test_active_layer(config, hit_map, position)` takes the chart's series: `hit_test_active_layer(config, series, hit_map, position)` (`&[]` for a host without series, which then never hits a size legend). `LayerHit` gains `SizeLegend(SizeLegendRef)`: an exhaustive `match` on it adds the arm. The hidden `internal::chrome::emit_chart_chrome` takes the series after the config. A view of a held `Chart` (`create_chart_view`, `refresh_axis`) has no series and draws the size legend at the first `prepare` that is given them.

- **A 3D chart's colour bar sits next to its box** ([#578](https://github.com/shim9610/figgy/issues/578)). The layout anchored the colour bar to the data area's edge, while a 3D chart fits its box by its projected size and centres it, so on a panel wider than the box the bar stood far from the chart it explains (about 226 px in a 760 × 360 panel). The drawn strip now moves along its side's normal toward the box until its inner edge is `gap_px` past the box's ink at the current camera: the eight projected corners grown by the band the camera's fit keeps for the box axes' ticks, labels and titles. It never moves outward of its layout place, so the band stays reserved and the data area does not reflow when the camera orbits; `offset_x` / `offset_y` stay the user's offset on top, and every drawn, hit-tested, dragged and laid-out strip reads the same rectangle. The public `layout::colorbar_rect` keeps its signature and its 2D placement. 2D charts are unchanged. Migration: a 3D chart with a colour bar draws the bar closer to the box; a document that moved the bar toward the box by hand with a negative `offset_x` (as `egui_figure` 0.1's widget did in memory) should reset it to 0. `egui_figure` drops its own placement (`fit_box_inset`).
- **Crowded category axes stroke about one line per pixel** ([#589](https://github.com/shim9610/figgy/issues/589)). The CPU raster of the grid and decoration drew one grid line and one tick mark per category, so 10,000 categories on a 1,280 px chart stroked over 20,000 lines on every axis raster. The canvas sink now draws a run of consecutive strokes of one slot and style whose ends both lie within half a device pixel of the run's first stroke as one line: across the strokes' direction it spans their offsets plus the stroke width, and its alpha is what their mean overlap of lines of alpha `a` composites to, `1 - (1 - a)^m`. Strokes half a pixel or more apart are drawn on their own, byte for byte as before; only the precise stroker merges (the sketch stroker keeps each stroke's own wobble), and the vector export, hit testing and selection still receive every stroke. Where categories crowd, the image changes only in antialiasing, pinned by a tolerance test against stroking each line (mean colour difference at most 7.3 of 255 and 99th percentile at most 16, at 3,000 to 40,000 categories with opaque and translucent dashed grids). Chrome raster of a 1,280 × 720 chart, test profile, median of 7: 10,000 categories 2,186 → 785 ms (20,088 → 4,088 lines), 40,000 categories 10,413 → 756 ms (80,088 → 4,534 lines); 100 and 1,500 categories unchanged. No public API, wire form, shader or pipeline change.
- **egui_figure: a scroll moves a plot without laying it out again** ([#586](https://github.com/shim9610/figgy/issues/586)). Every widget prepared its chart at its place in the window, so each frame of a `ScrollArea` scroll edited the document's chart area, laid the chart out again and rastered its grid and decoration on the CPU. A `Plot`, `MonotonicPlot`, `PolarPlot`, `RadarChart` and `Plot3D` now prepare their chart at the corner (0, 0) of its own size and pass their whole position as the paint offset (`PaintTarget::with_offset`), so a scroll changes only the offset: no document edit, no layout, no raster, no texture upload. The offset is snapped to whole pixels, as the corner was, so the drawn image is the same; the chart's size is the widget's rounded size, independent of its corner. The scroll test of #581 (`a_clipped_widget_is_cut_by_the_clip_and_keeps_its_place`) passes unchanged. lavapipe, 15 plots (3 × 5 of 300 × 240 pt) in a 960 × 600 window, 60 frames scrolled 4 pt each, median of 3 runs: 34.1 → 9.3 ms a frame, and 1,452 → 0 grid and decoration rasters. No renderer, wire or public API change.
- **Five reported defects fixed** ([#712](https://github.com/shim9610/figgy/issues/712), [#713](https://github.com/shim9610/figgy/issues/713), [#714](https://github.com/shim9610/figgy/issues/714), [#720](https://github.com/shim9610/figgy/issues/720), [#769](https://github.com/shim9610/figgy/issues/769)).
  - *Vector pivot in the fit (#712).* The extent of a `Data`-scaled point vector series now covers each arrow from its tail to its tip after the pivot shift, so `Middle` and `Tip` arrows are no longer cut by an automatic fit; a 3D arrow's z bound does the same. `Tail` arrows and pixel-scaled or grid vectors fit as before. The fit token carries the pivot, so a pivot edit refits.
  - *Oversized strokes (#713).* A finite grid, axis or any other CPU-drawn stroke width that validation accepts no longer panics inside tiny-skia while a view is built: the raster stroke bounds the width to four times the reach of the canvas and the path, past which a wider stroke covers no other pixel. Widths below that bound draw exactly as before.
  - *Grouped rose labels (#714).* An automatic (`CategoryBarLabels::Auto`) label of a grouped rose wedge that would reach past the ring, onto the angular category labels, goes inside its wedge when it fits there and the tick label colour reads on the fill (a light fill), and is hidden otherwise. Other automatic labels, explicit `Outside` and `Inside` placements, and dragged labels keep their place.
  - *Feynman subplots (#720).* A Feynman diagram is validated against the projection and X axis of the panel that owns it: a numeric subplot under a categorical root holds one, and a categorical subplot under a numeric root refuses one.
  - *Broken axis labels (#769).* On a broken linear axis the label stride was tested on the list of labels, from which the majors inside a cut are missing, and applied on the unbroken walk, so two labels either side of a cut could overlap. The stride is now tested on the labels it keeps; a pair that meets only across a cut keeps the stride, and the label after the cut is left out. Labels away from the cuts are unchanged.
  - *Shaders.* `gpu_errorbar.wgsl` reads the tail factor from the tips mode's unused x lower offset word; the bar module's wedge label placement checks the ring. No binding, layout, entry point or pipeline is added or removed; the prewarm contract is regenerated.

- **Ribbons and arcs between intervals** ([#649](https://github.com/shim9610/figgy/issues/649)). `DataRenderType::Ribbon` (a `RibbonSeries`) draws one link per row between a source and a target interval: a filled band (`RibbonMode::Band`) or a stroke between their midpoints, or their starts when an end has no `end` column (`RibbonMode::Stroke`, solid or dashed). Each end (`RibbonEnd`) names its start column, an optional end column, an optional segment column on a genomic axis, and its lane (`RibbonLane::Fixed` or a column); `along` (`RibbonAxis::X` or `Y`) says which axis the intervals run along. Ends on two lanes join by an S curve (synteny bands, Sankey-like links), ends on one lane by an arc to `arc_side` (arc diagrams, splice junctions), and on a polar chart by a curve bowed toward the centre (chords, Circos links); `curvature` sets how far. An interval whose start is past its end draws twisted. A band can have an `outline`; `weight` is an optional column the selection reports; `color_map` and `size_map` colour links through the colourbar and set stroke widths from columns. Bands and strokes draw, pick (the topmost link wins), show the picked highlight and step on rectangular, polar and genomic axes, in overlays and subplots, at any export scale; the auto-fit spans the intervals and the lanes. A web selection reports each end's values, the weight and the mapped values. The renderer stores nothing per link: every vertex rebuilds its link from the columns. Refused with an explicit error: streamed sources (`RuleKind::StreamedRibbon`), 3D, ternary and parallel charts and axis breaks, a colour map without a colourbar (`RuleKind::RibbonColorbar`), and `VectorData::Marks` exports of a chart with ribbons (`FiggyError::VectorDataUnsupported`; the image export draws them). Behind the `ribbon` feature (default on in `figgy-model`, `figgy-renderer` and `figgy`). New serialized types only; older documents read and write as before.
  - *Shaders.* New fragments `common/ribbon.wgsl`, `ribbon_place.wgsl`, `ribbon_place_genomic.wgsl` and `ribbon_entry.wgsl`, assembled into a ribbon module and a genomic ribbon module, each compiled when a chart first draws or picks ribbons; they draw through the category bar data layout and add no binding. No existing module, pipeline or layout changes. SHADER_COMMON.md §5.36. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#ribbons-and-arcs-649).
- **Sankey and chord diagrams from a flow column** ([#678](https://github.com/shim9610/figgy/issues/678), [#677](https://github.com/shim9610/figgy/issues/677)). `Renderer::upsert_flow` registers a flow column from a `FlowSource` (the `from` and `to` node of each link and its `weight`, all `ColumnSource`s). Two ribbon series draw it: `RibbonSeries::flow_nodes` lays the nodes out (`FlowLayout::Sankey`: a bar per node at its `FlowNode::stage`, `node_width` in stage units, `gap_fraction` between nodes; `FlowLayout::Chord`: a ring sector per node between `inner` and `outer` on a polar chart, filling one turn of the angle axis) and draws them in each node's colour; `RibbonSeries::flow_links` draws a band per link between its nodes, stacked in them, coloured by the series, the source or the target node (`FlowColor`). `RibbonSeries::with_flow_names` names the nodes; the names are the node series' value labels (`FlowPart::Nodes::labels`): beside a Sankey bar (flipping to its left at the plot's right edge) or past a chord sector's rim, or inside the node, pickable, selectable and draggable like bar value labels. Nodes and links pick, highlight and step, export at any scale, and fit their layout. Layout is the maintainer's exception to rule 1 (#678): the renderer sums the weights per node once at upload (`FlowStats`, two `f64` per node on the CPU) and writes one 32-byte layout record per link in the column pool, its only copy of the links; the node table (72 bytes per node) is rebuilt in the series' lane table at prepare. No count limits. Refused with an explicit error: streamed sources, a link to a node past the node series' list (`RuleKind::FlowNodeCount`), non-finite or negative weights, a node series whose names break `RuleKind::FlowLabels`. New serialized fields are optional; older documents read and write as before.
  - *Shaders.* New fragment `common/ribbon_place_flow.wgsl`, assembled into a third ribbon module (`ribbon_flow`) compiled when a chart first draws a flow; the plain and genomic ribbon modules fold the flow hooks away. The node names add `VALUE_LABEL_KIND_FLOW` and two pipelines (`ValueLabelFlow`, `ValueLabelFlowSelection`) and a pick kernel (`pick_value_labels_flow`) to the bar module. SHADER_COMMON.md §5.36 and §5.17. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#flow-layout-stacked-rows-and-compressed-introns-678-668-670).
- **Tile matrices: oncoprints, clustered heatmaps, dot plots and UpSet matrices** ([#648](https://github.com/shim9610/figgy/issues/648)). `DataRenderType::TileMatrix` (a `TileMatrixSeries`) draws one glyph per entry in a cell of two axes: the entry's column and row come from `[u32]` index columns (`x_column`, `y_column`; a category index on a categorical axis, an integer position on a numeric one), several entries of one cell stack in entry order, and a glyph table (`TileGlyph`: a rectangle or a marker shape, its fraction of the cell, its colour and outline) is chosen per entry by an optional glyph column. A dense layout (`dense_columns`) places entry `i` at row `i / n`, column `i % n` from its value column alone, for a clustered heatmap. A colour column maps through `Config.colorbar` (range, scale, ramp and `nan_color`), a size column scales the glyph box (`TileSizeMap`), and `background` fills every empty cell of a categorical grid. `AxisOptions::category_order` reorders a categorical axis' categories (a dendrogram's leaf order, a sort by frequency) by configuration: the data, picks and tick labels follow it and no column is uploaded again; in this release only tile matrices are drawn on an ordered axis. Every column of a series holds one value per entry (`RuleKind::TileMatrixColumnLength`). Picks report `PickedData::Point` with the entry's index (the later entry of a stacked cell); the picked entry is ringed; `step_selection` walks the entries; a web selection reports the cell, its categories, the glyph and the mapped values. No count is capped (rule 10): 2,000,000 entries over 100,000 categories and 10,000 glyphs register, draw and pick in the tests. Refused with an explicit error: streamed sources (`RuleKind::StreamedTileMatrix`), `VectorData::Marks` exports (the image export draws it), and draw styles other than Precise draw nothing, as category bars. New serialized fields are optional and skipped when unset. Behind the `tile_matrix` feature (default on in `figgy-model`, `figgy-renderer` and `figgy`).

- **Tile matrices: oncoprints, clustered heatmaps, dot plots and UpSet matrices** ([#648](https://github.com/shim9610/figgy/issues/648)). `DataRenderType::TileMatrix` (a `TileMatrixSeries`) draws one glyph per entry in a cell of two axes: the entry's column and row come from `[u32]` index columns (`x_column`, `y_column`; a category index on a categorical axis, an integer position on a numeric one), several entries of one cell stack in entry order, and a glyph table (`TileGlyph`: a rectangle or a marker shape, its fraction of the cell, its colour and outline) is chosen per entry by an optional glyph column. A dense layout (`dense_columns`) places entry `i` at row `i / n`, column `i % n` from its value column alone, for a clustered heatmap. A colour column maps through `Config.colorbar` (range, scale, ramp and `nan_color`), a size column scales the glyph box (`TileSizeMap`), and `background` fills every empty cell of a categorical grid. `AxisOptions::category_order` reorders a categorical axis' categories (a dendrogram's leaf order, a sort by frequency) by configuration: the data, picks and tick labels follow it and no column is uploaded again; tile matrices and (#647) category bars are drawn on an ordered axis. Every column of a series holds one value per entry (`RuleKind::TileMatrixColumnLength`). Picks report `PickedData::Point` with the entry's index (the later entry of a stacked cell); the picked entry is ringed; `step_selection` walks the entries; a web selection reports the cell, its categories, the glyph and the mapped values. No count is capped (rule 10): 2,000,000 entries over 100,000 categories and 10,000 glyphs register, draw and pick in the tests. Refused with an explicit error: streamed sources (`RuleKind::StreamedTileMatrix`), `VectorData::Marks` exports (the image export draws it), and draw styles other than Precise draw nothing, as category bars. New serialized fields are optional and skipped when unset. Behind the `tile_matrix` feature (default on in `figgy-model`, `figgy-renderer` and `figgy`).
  - *Shaders.* One module, `tile_matrix` (`tile_matrix/tile_input.wgsl`, `tile_matrix/tile_entry.wgsl`), compiled when a tile matrix is first drawn or picked, over the category bar pipeline layout: no binding or layout is added and no other module changes. SHADER_COMMON.md §5.32. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#tile-matrices-648).
- **Genomic coordinate axes, part 1: the axis and markers** ([#645](https://github.com/shim9610/figgy/issues/645)). `AxisOptions::genomic` (a `GenomicAxis`: named segments with their lengths, an optional drawing order that reorders or hides segments, and a gap fraction) makes `bottom_x` or `left_y` of a rectangular chart, or a polar chart's angle axis, a genome coordinate axis. A series on it names a segment column (`SeriesConfig::x_segment_column` / `y_segment_column`, a `[u32]` or integer-valued column) beside its position column, and each row is drawn at its segment's start plus its position. The starts live only in a GPU table per panel, added in the shader as an exact `(hi, lo)` pair, so one base pair stays resolved at 3.1 Gbp and an order, hide, gap or length edit rewrites the table without re-uploading a column. The axis ticks the segment boundaries and names each drawn segment at its midpoint (the labels are hit-tested and dragged like any tick labels); its auto-fit spans the drawn segments; a polar chart winds the drawn genome once round the circle. Markers (plain and colour or size mapped) draw, pick, ring and step on it, in overlays that link x and in subplots. A web selection reports `x_segment` / `y_segment` and the segment's name. Refused with an explicit error: lines, fills and range bars on a genomic axis (`RuleKind::GenomicSeriesKind`; they follow in part 2), streamed sources (`RuleKind::StreamedGenomic`), draw styles other than Precise (`RuleKind::GenomicDrawStyle`), breaks, log, probability or categorical genomic axes, and `VectorData::Marks` exports of a genomic chart (`FiggyError::VectorDataUnsupported`; the image export draws it). New serialized fields are optional and skipped when unset, so older documents read and write as before. Behind the `genomic` feature (default on in `figgy-model`, `figgy-renderer` and `figgy`).
  - *Shaders.* New fragments `common/genomic.wgsl` and `common/genomic_draw_binding.wgsl`, a genomic scatter module (the scatter functions without their entries, plus `scatter_genomic_entry.wgsl`) and a genomic nearest-datum pick module (`gpu_pick/nearest_project_genomic.wgsl`), both compiled when a genomic chart is first drawn or picked. The picked ring's fragment body moves, unchanged, into `pick_ring_fragment` in `scatter_columnar.wgsl`, which both modules call. SHADER_COMMON.md §5.31. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#genomic-coordinate-axes-645).
  - *Exact on Metal and DX12.* The start and the position are added by a two-sum whose every step is an `fma` with the table's run-time 1.0 (SHADER_COMMON.md §5.31), as the axis path keeps its pair additions (§4): Metal's fast math and DXC (HLSL without `precise`) regrouped the plain sums, which rounded the error term away, and `one_base_pair_resolves_near_three_billion` failed on both CI runners while lavapipe passed.

- **Genomic coordinate axes, part 2: lines, fills and range bars** ([#645](https://github.com/shim9610/figgy/issues/645)). A line, its area fill and its dashes are drawn on one genomic axis (a coverage or copy-number track): each end is placed at its row's segment start, and a dash pattern runs in drawn pixels as on a plain axis. Range bars run along a genomic value axis (gene models and bands: horizontal bars on a genomic x, vertical ones on a genomic y), from each row's start to its end in its segment, with whiskers and connectors. Each draws, picks, rings and steps at 1x and 2x, in overlays that link the axis and in subplots, with 100,000 segments and 1,000,000 rows. A web selection of a range bar reports its `x_segment` / `y_segment` and the segment's name. Refused with an explicit error: a line or fill on two genomic axes (`RuleKind::GenomicLineTwoAxes`; two genomic axes are a dot plot of markers), range bars whose position axis is genomic (`RuleKind::GenomicRangeBarPosition`), and range bar value labels on a genomic axis (`RuleKind::GenomicRangeBarLabels`). Lines, fills and range bars were refused with `RuleKind::GenomicSeriesKind` in part 1; that rule now covers the remaining kinds. No new serialized field.
- **Stacked genomic rows** ([#668](https://github.com/shim9610/figgy/issues/668)). `GenomicAxis::rows` (a list of `GenomicRow`: a name and the segments it draws, in order) stacks genomes as rows of one `bottom_x` genomic axis, for a linear synteny view: each row lays its own segments out from the axis' start, every row with the same scale and gap, and row `r` is drawn at the y value `r`. Each row draws its own axis line, ticks and segment names (or base-pair positions when the view is inside one of its segments) on its line; the left axis names the rows at their values unless it has categories of its own. A ribbon end, range bar or marker names its segment as before and its lane or y as the row, so a block links a segment of one genome to a segment of another. The start table on the GPU holds each segment's start in its row: no new column, binding or shader code, and a rows edit rewrites the table without an upload. No count limit on rows or segments (tested with 1,000 rows of 100 scaffolds). Refused with an explicit error: rows on any axis but `bottom_x` of a rectangular chart, rows with an order, an empty row or a segment in two rows (`RuleKind::GenomicRows`), and lines or fills on a stacked axis (`RuleKind::GenomicRowLine`). New serialized field, optional and skipped when unset; older documents read and write as before.
- **Compressed introns on a genomic axis** ([#670](https://github.com/shim9610/figgy/issues/670)). `GenomicAxis::compress` (a `GenomicCompression`: the `GenomicInterval`s to keep at full scale, such as a gene's exons, and a `squeezed_fraction`) draws every other span of their segments (introns and flanks) at one small width, as sashimi plots do. Data keeps its base pairs: a position maps piecewise-linearly (`GenomicAxis::compress_position`, inverse `expand_position`), picks report base pairs, and the ticks inside a compressed segment stand only in kept intervals and print base pairs. Every series on a genomic axis (lines, fills, markers, range bars, ribbons) follows it through the one genomic placement. The kept intervals go after the starts in the existing start table (32 B a record): no new binding or column, and an edit rewrites the table without an upload. No count limit. Refused with an explicit error: unsorted, overlapping, empty or out-of-segment intervals, no interval, or a squeezed fraction outside `0..1` (`RuleKind::GenomicCompress`). The start table's header grew by one pair (the kept record counts). New serialized field, optional and skipped when unset; older documents read and write as before.
- **Filled genome rows** ([#668](https://github.com/shim9610/figgy/issues/668)). `GenomicAxis::row_scale` (`GenomicRowScale::Shared`, the default, or `Fill`) stretches each row of a stacked axis so its last segment ends where the widest row's does, gaps between its segments included, so genomes of different lengths all span the axis. Picks, hover and tick labels still report base pairs; the row axes, segment names and position ticks follow the stretch (`GenomicAxis::locate`, `compress_position` and `row_axis` include it). On the GPU a filled axis writes one zero-length record per segment of a stretched row into the start table, its scale the row's stretch, and draws through the compressed axis' pipelines (#670): no new pipeline, binding or shader code, and a chart without filled rows compiles and draws as before. A stretched position is placed to `f32` precision of the stretch. Refused with an explicit error: filled rows on a compressed axis (`RuleKind::GenomicRows`). New serialized field, skipped when `Shared`; older documents read and write as before.
- **Break marks on compressed spans** ([#670](https://github.com/shim9610/figgy/issues/670)). The axis line of a compressed genomic axis draws a pair of slashes in the middle of each squeezed span in view, as an axis break marks its gap: solid, in the line's width and colour, the default break mark's size. Decoration only (it reads the configuration and moves with the line); no serialized field. `GenomicAxis::each_squeezed_span` gives their places.
  - *Shaders.* `common/genomic.wgsl` places through the kept records only with the override constant `GENOMIC_COMPRESSED` on: compiled in, the search slowed every genomic draw on lavapipe by about a tenth even with no axis compressed. A chart with a compressed genomic axis draws, picks and measures dashes through compressed forms of the genomic pipelines (`GenomicPipeline::*Compressed`, `RibbonPipeline::GenomicCompressed*`, the `*GenomicCompressed` pick kernels, the nearest pick's and `seg_init_genomic`'s), from the same modules, created only by such a chart and never prewarmed. The flow node box and outline edge moved from `common/ribbon.wgsl` into the end placement fragments (`ribbon_edge_at`, `ribbon_flow_node_cross`), so the plain and genomic ribbon modules no longer inline them (a 1,000-chord scene peaked at 240 MiB on lavapipe with them, 199 MiB without). Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#flow-layout-stacked-rows-and-compressed-introns-678-668-670).
  - *Shaders.* No new binding: the segment column of a line or fill reads the stroke's free vertex slots 6/7, the dash scan's spare `ArcParams` word names the axis (its former padding, `genomic_axis`) with a new entry `seg_init_genomic` (`line_arc_genomic.wgsl`), and range bars read the segment lane base from `CategoryBarParams`' former reserved word (`genomic_segment`). New modules, compiled when a genomic chart first draws or picks the family: the genomic line module (`line_genomic_entry.wgsl`) and the genomic range bar module (`range_place_genomic.wgsl` with the range bar entries). The bar module and the bar emit splice `range_place.wgsl`, which returns a value unchanged; the line entry's fragment bodies move, unchanged, into `line_fragment`, `area_vertex` and `area_fragment` in `line_columnar.wgsl`, which both line modules call. SHADER_COMMON.md §5.18 and §5.31. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#genomic-lines-fills-and-range-bars-645).
- **Trees and dendrograms** ([#646](https://github.com/shim9610/figgy/issues/646)). `DataRenderType::Tree` (a `TreeSeries`, behind the default `hierarchy` feature) draws a rooted tree or forest: a phylogram, a cladogram or a clustering dendrogram, with elbow or slanted edges, tips aligned to the deepest leaf, dots on leaves or internal nodes, collapsed clades drawn as wedges, and a circular form on a polar chart. The host uploads the topology as a tree column (`Renderer::upsert_tree` with a `TreeSource`, `registerTree` in the browser): one row per node in pre-order, each its parent's row or `TREE_ROOT`. Each node's distance from the root (or merge height) is an ordinary column in the series' depth-axis slot. The renderer lays the tree out once at upload into a 32-byte record per node on the GPU (leaf `r` at slot `r`, an internal node at the midpoint of its first and last child; nothing is reordered) and keeps nothing per node on the CPU. A pick answers the node whose edge or dot is nearest; the picked node's subtree is highlighted, `step_selection` walks the rows, and `selectionDetails()` reports the row and its distance. Streamed tree columns, the vector SVG export of a tree and non-Precise draw styles are refused. Every new serialized field is defaulted and omitted while unset; older documents are unchanged.
  - *Shaders.* A new tree module (the line module's stroke functions plus `data_render/tree_columnar.wgsl`), compiled the first time a tree is drawn; four new pipelines (edges, dots, wedges, the selected subtree) and two pick kernels. Other charts compile and draw as before.

- **Manhattan and QQ plots** ([#658](https://github.com/shim9610/figgy/issues/658)). A new example, `manhattan_qq`, draws a genome-wide association study of 1,000,000 SNPs from existing parts: marker series on a genomic x axis, split by the host into two series by chromosome parity for the alternating colours, and two reference lines for the significance thresholds; the QQ plot is a marker series of the host's sorted quantiles and a two-row y = x line. `tests/manhattan_render.rs` pins the draw at 1x and 2x, picks, the picked ring and `step_selection` in either half, the QQ plot as a subplot, a JSON round trip, and 3,000,000 SNPs drawn and picked. No new API, binding or shader.

- **Oncoprint, UpSet and single-cell dot plots** ([#660](https://github.com/shim9610/figgy/issues/660), [#654](https://github.com/shim9610/figgy/issues/654)). A new example, `bio_matrices`, draws three bio charts with the tile matrix series (#648) and existing parts. The oncoprint is one tile matrix of five alteration glyphs over background cells, the host's gene and sample sorts applied by both axes' `category_order`. The UpSet plot puts the intersection sizes as category bars over the membership matrix in a subplot that follows their x, with a line series joining each intersection's members. The dot plot sizes its dots by a fraction column and colours them by a mean column through the colourbar, with a size key as a second tile matrix in a subplot. `tests/tile_matrix_render.rs` adds a sort on both axes with a pick, the UpSet bars standing over their columns of dots with a pick in the subplot, and the size key matching the plot's dots, at 1x and 2x. The oncoprint's per-sample and per-gene bars and the UpSet plot's set sizes are category bars in tracks docked to the matrix (#647), placed by the order they share with it; a test docks bars beside a reordered matrix on the right and, inverted, on the left, at 1x and 2x, with a pick of a track bar. No new API or binding.
- **Clustered heatmap** ([#659](https://github.com/shim9610/figgy/issues/659)). The `bio_matrices` example adds a clustered heatmap from existing parts: a dense tile matrix (#648) of the host's z-scores through the colourbar, the host's gene and sample clusterings as tree series (#646) in tracks docked to the left and the top (#647), and tissue and batch strips as one-row tile matrices in two more top tracks. Each axis' `category_order` is its tree's leaf order, so the value column stays in the host's gene-major order and nothing is uploaded again. `tests/tile_matrix_render.rs` checks, at 1x and 2x, that each leaf's edge meets the middle of its row slot, each strip cell has its sample's colour in the ordered column, and each ordered cell picks its own entry. No new API or binding.
- **SBS96 mutational spectrum** ([#673](https://github.com/shim9610/figgy/issues/673)). A new example, `sbs96`, draws the 96 trinucleotide contexts from existing parts: one category bar series coloured by substitution class through per-bar overrides, the class bands as a one-row tile matrix in a track docked on top (#647), context labels whose rich labels stack the three bases, and the classes named by `category_groups`. `tests/tile_matrix_render.rs` checks each bar's colour against the band cell over it at 1x and 2x and picks a bar. No new API or binding.
- **Multiple sequence alignment, without letters** ([#672](https://github.com/shim9610/figgy/issues/672)). The `bio_matrices` example adds an alignment view: a dense tile matrix whose glyph column is the host's residue code (one glyph per amino acid, a gap's code past the glyph table leaves the background cell) and the host's conservation score as a filled step line in a docked track. A test checks residues, gaps and picks at 1x and 2x. No new API or binding.
- **Letter tiles** ([#672](https://github.com/shim9610/figgy/issues/672)). `TileShape::Letter(char)` draws a character of the bundled bold sans face in a tile matrix glyph's box, as tall as the box (narrowed only where the letter would be wider), with exact antialiased coverage of its outline (the polygon series' `edge_cover`). `TileMatrixSeries::letter_min_px` (default 8 device px, omitted from JSON) hides the letters of boxes shorter than that, so a zoomed-out alignment shows its colours alone. The outline is flattened from the face on each write and appended to the series' lane table after its header: no new binding and no copy of any column. The `bio_matrices` alignment draws its residue letters as a second tile matrix over the same code column. Letters need the new `sequence` feature (on by default; it turns on `font-sans`); without it, and for whitespace or a character the face has no outline for, the series is refused (`TileGlyphStyle`). Tests: the letter's ink, gaps and centring at 1x and 2x, the threshold, the pick, refusals, the serialization round trip and validation.
- **Sequence logos** ([#671](https://github.com/shim9610/figgy/issues/671)). `CategoryBarSeries::letter: Option<char>` draws each bar of a category bar series as that character of the bundled bold sans face, stretched to the bar and filled with its colour, through its own lazily compiled module (`bar_letter`, the bar module's category bar fragments plus the exact area coverage); the bar keeps its place, pick (`HistogramBin`), highlight, labels and overrides. `BarGroups::stack_order: StackOrder` (`Series`, the default and omitted from JSON, or `Ascending`) stacks each category's bars by size, smallest magnitude nearest zero, in stacked and percent stacked groups; the shader orders them on every draw and moves no value. The outline follows the group's lanes in the series' lane table: no new binding and no column copy. A new example, `sequence_logo`, draws a binding motif with the host's information content. Letters need the `sequence` feature; whitespace, a control character, a polar chart and a character the face has no outline for are refused (`CategoryBarLetter`), and so is an SVG or PDF export with data marks. `tests/sequence_logo_render.rs` checks the order in stacked, percent and negative stacks, the stretched letter at 1x and 2x, picks, highlight and `step_selection`, the round trip, the refusals, and a logo of 30,000 positions by 20 letters. Migration: `BarGroups` and `CategoryBarSeries` gain a field each; both are `#[non_exhaustive]`, so only code inside the crates builds them with literals.
  - *Fix.* A tile matrix marker glyph was drawn upside down (a filled triangle pointed down) since the tile matrix was added (#786): the cell frame is y down and marker shapes are y up. `tile_input.wgsl` now flips the cell offset for a marker glyph; boxes are symmetric and unchanged. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#tile-matrix-marker-orientation-660).

- **Genome browser tracks, and position ticks inside one chromosome** ([#665](https://github.com/shim9610/figgy/issues/665)). A genomic axis whose range overlaps one drawn segment only now ticks positions in that segment at nice steps, labelled in Mb, kb or bp by the step, the first led by the segment's name (`chr7:55.10 Mb`); over two or more segments it ticks boundaries and names segments as before. The labels are the axis' tick-label element (they hit, drag and are measured by `fit_layout`), and crowded ones thin as on a linear axis. A genomic axis that draws one segment over its full range therefore shows positions instead of that segment's name. A new example, `genome_tracks`, builds a genome browser view from existing series: exons as horizontal range bars, introns as a line, strand arrows as triangle markers, in lanes the host packs, over a coverage subplot. `tests/genome_tracks_render.rs` covers the draw at 1x and 2x, picks, the picked ring and `step_selection`, the labels' hit, drag and layout fit, a JSON round trip, and 100,000 exons with 1,000,000 coverage bins. No new public item, serialized field or shader.

- **Tree colours by node** ([#664](https://github.com/shim9610/figgy/issues/664)). `TreeSeries::node_colors` (a `TreeColors`: a colour table and a per-node index column) colours each node's edge, its dot and its collapsed wedge by the table entry its code picks, so a host that codes its clades draws each clade in its colour. A code past the table or not a whole number, and a node past the column, keep the series' colours; an explicit `TreeNodes::color` or `wedge_color` still wins. New rules `TreeColorColumn` and `TreeColorTable`. The field is an `Option` omitted from JSON when absent, so older documents read and draw the same.
- **Tip leaders and tip names past the tips** ([#664](https://github.com/shim9610/figgy/issues/664)). `TreeSeries::tip_leaders` draws each leaf's extension to the deepest tip (the piece `align_tips` draws) in its own colour, width and dash, so dotted leaders run from each tip to its name; a click on a leader picks its leaf. New rule `TreeLeaderLine` (linear, no fill, a finite non-negative width; dashes are allowed). The names themselves need no new field: the leaf categories go on the axis opposite the root, whose `cross_at` the host sets to the deepest tip and whose `label_place` is `Line` (#797), so they keep every axis-label interaction. The host writes `cross_at` again when the tree's distances change, and the gap is the axis' tick-label gap in pixels. The field is an `Option` omitted from JSON when absent.
  - *Shaders.* The leaders draw from a new entry, `vs_tree_leader` (one more pipeline, `TreeLeader`, compiled only for a series with leaders), one instance per node under the edges; the edge entries skip the extension when the series has leaders (`TREE_LEADERS`). The dash phase starts at each tip. A tree without leaders runs no new code per vertex (measured on lavapipe: unchanged within noise); 512 dotted leaders cost about 0.25 s a frame on lavapipe for their ink, most of it the same as solid ones.
  - *Shaders.* The colour table goes after the collapsed rows in the tree's existing storage buffer (no new binding), and `TreeParams` grows from 80 to 96 bytes (the code column's lane base, rows and the table size). Coloured edges draw from a new entry, `vs_tree_colored` (one more pipeline, `TreeColored`, compiled only for a series with node colours), so an uncoloured tree runs no lookup; dots and wedges read their node's code in their own entries. The colour goes flat to the fragment.

- **Phylogenies with annotation tracks** ([#664](https://github.com/shim9610/figgy/issues/664)). A new example, `phylo_tree`, draws a dated phylogeny of 48 genomes from existing parts: a tree series (#646) with each node at its date on a calendar axis (`LabelFormat::Timestamp`), the tip names past the deepest tip with dotted leaders (below), one clade collapsed into a wedge, and two tracks docked beside the tips (#647): the sampling region as a one-column dense tile matrix and the mutation count as horizontal category bars. The same tree is drawn circular on a polar chart with the tip names round the rim and the leaders running out to it. `tests/phylo_render.rs` checks that each track cell sits in its tip's slot at 1x and 2x, that a tip's edge and its cell pick the same slot on their layers, and that a 48-tip circular tree draws with its rim names. Each branch takes its region's colour through `TreeSeries::node_colors` (below).

- **Volcano and MA plots** ([#652](https://github.com/shim9610/figgy/issues/652)). A new example, `volcano_ma`, draws a differential expression study of 20,000 genes from existing parts: three marker series that the host splits by significance class, the fold change and p thresholds as reference lines, and the most significant genes named by text annotations with leaders that the host places. `tests/volcano_render.rs` pins the draw at 1x and 2x, a named gene's label and leader, picks, the picked ring and `step_selection` in a class, the MA plot as a subplot with a JSON round trip, and 3,000,000 genes drawn and picked. No new API, binding or shader.

- **Mutation lollipop plots and annotated MS/MS spectra** ([#656](https://github.com/shim9610/figgy/issues/656), [#657](https://github.com/shim9610/figgy/issues/657)). Two new examples build both charts from existing parts. `mutation_lollipop` draws mutated samples per residue of a synthetic protein as stems (#206), one series per mutation class that the host assigns, hotspots named by host-placed text annotations, over a domain track in a subplot that follows the same x: a backbone line and the domains as range bars coloured by row and labelled. `msms_spectrum` draws a peptide's fragment spectrum as head-less stems, b ions, y ions and unmatched peaks in three series, matched peaks named, over a library spectrum mirrored below by a subplot whose intensity axis is inverted (the values stay positive). `tests/lollipop_msms_render.rs` pins the stems and heads at 1x and 2x, picks, the picked ring and `step_selection` in a class, the domain track and the mirrored spectrum as subplots (each drawn where it belongs, picked, and read back from JSON to the same pixels), and 1,000,000 stems drawn and picked. No new API, binding or shader.

- **Single-cell trajectories and gene trends along pseudotime** ([#680](https://github.com/shim9610/figgy/issues/680)). A new example, `trajectory`, draws 40,000 cells of a branching differentiation coloured by pseudotime through the colourbar, the host's fitted trajectory as line series over them with arrowhead annotations pointing the way time runs, and a second chart of three genes' expression against pseudotime with the host's kernel-smoothed trends. `tests/trajectory_render.rs` pins the pseudotime colours, the path and its arrowhead at 1x and 2x, picks, the picked ring and `step_selection`, a JSON round trip to the same pixels, a trend through its cells, and 1,000,000 cells drawn and picked. No new API, binding or shader.

- **Fish and Muller plots of clonal evolution** ([#674](https://github.com/shim9610/figgy/issues/674)). `DataRenderType::Fish(FishSeries)` draws each clone of a tumour or a population as a band inside the clone it arose from. The host registers one fish column with `Renderer::upsert_fish(id, &FishSource { rows, times })`: one row per clone in pre-order (every clone before its descendants), each `times + 1` values, the parent's row (`TREE_ROOT` for a root) and then the clone's fraction at every time, its descendants included. The series names this column as its `y_column` and a column of the times as its `x_column`. At registration the renderer reads the rows once and writes a layout record into the GPU pool, its only copy (16 bytes per clone and 16 bytes per clone and time: the fraction as given, the sum of the earlier siblings and of the children); no copy stays on the CPU. Rows out of pre-order, a fraction that is not finite and non-negative, children that hold more than their parent, fewer than two times or a length that is not a multiple of `times + 1` are refused (`FishNotPreOrder`, `FishFraction`, `FishChildrenExceed`, `FishTimes`, `FishRowsOrder` and the other new `Fish*` rules), and nothing is registered. `FishLayout::Centered` (the default) centres the children in their parent with equal gaps, the fish plot; `FishLayout::Stacked` stacks them from the parent's lower edge, the Muller plot. Between the times each edge follows a monotone cubic through the sample levels: it passes through every sample and never leaves the range of the two around it. Colour, value colouring through the colourbar, categories and the outline reuse `PolygonColor` and `PolygonOutline`. Hover and click answer `PickedData::Polygon { polygon_index }` with the clone's row, the picked highlight strokes the clone's band, and `step_selection` moves over the clones. The y range auto-fits to `0..` the largest total of the roots. A new example, `fish_plot`, draws eight clones as `gallery-fish.png` and `gallery-muller.png`. Fish bands draw from a module of their own (`fish.wgsl`) over the polygon series' bind group layout: two render pipelines and two pick kernels, compiled only when a fish series is drawn or picked, so a chart that draws polygons compiles none of the fish code. No count limit: 1,000,000 clones are tested. A streamed column is refused (`StreamedFish`). On a web page, `registerFish(id, rows, times)` and `removeFish(id)`, the series JSON `"Fish"`, and `selectionDetails` reports the clone's row and its value or category. Cargo feature `hierarchy`.
  - *Compatibility.* `DataRenderType` gains a `Fish` variant; it is `#[non_exhaustive]`, so no match outside the crates breaks. Older documents read, save and draw as before.

- **Large single-cell embeddings** ([#653](https://github.com/shim9610/figgy/issues/653)). A new example, `single_cell`, draws a synthetic embedding of 1,000,000 cells from existing parts. Its two views:
  - *By cluster.* One scatter series over `f32` coordinate columns (4 bytes a value in the pool). Each cell takes its colour from a cluster code column that picks a slot of the point style table.
  - *By expression.* The same columns, coloured by one gene's expression through the colourbar.

  `--bench` measures registration, export and the first pick at 1M and 10M cells, then doubles the count until registration fails. On lavapipe (128 MiB storage binding), 10M cells (three columns, 120 MB) register, draw and pick, and 20M fail at registration. Median of three runs on lavapipe, a CPU rasterizer:

  | Cells | Register | First export | Later export | First pick |
  | --- | --- | --- | --- | --- |
  | 1M | 64 ms | 1.46 s | 1.42 s | 1.08 s |
  | 10M | 164 ms | 14.2 s | 16.4 s | 14.9 s |

  `tests/single_cell_render.rs` covers:
  - both colourings at 1x and 2x;
  - picks, the picked ring and `step_selection`;
  - a JSON round trip of both documents;
  - 10,000,000 cells drawn and picked.

  No new API, binding or shader.

- **A pick no longer fails on an `f32` column in the back half of a full column pool** ([#653](https://github.com/shim9610/figgy/issues/653)).
  - *The bug.* The pick checked each column's range at 8 bytes a value, so a single-lane column read as running past the pool's end. Every pick of its series then failed with `DeviceLimit { resource: "pick column pair range" }`. On lavapipe, ten million cells in three `f32` columns drew but did not pick.
  - *The fix.* The check now uses each column's stored width: 4 bytes for a single lane, 8 for a pair.
  - *Origin.* Present since single-lane columns were stored at 4 bytes (95d0594f, #630, unreleased).
  - *Test.* `f32_columns_that_fill_the_pool_pick` fails on the old check.

- **Ridgeline plots and PCA biplots** ([#681](https://github.com/shim9610/figgy/issues/681), [#682](https://github.com/shim9610/figgy/issues/682)). A new example, `ridgeline_biplot`, draws both from existing parts:
  - *Ridgeline.* One gene's expression density in eight cell types. Each ridge is the host's density curve, a line series filled to its baseline; `Config::line_offsets` stacks the ridges, and text annotations name them.
  - *Biplot.* 150 samples' first two principal components in three condition series, and the genes' loadings as a point vector series. The host scales each loading into score units once; that column is both the arrow's anchor, with `VectorPivot::Tip`, and its components, so every arrow runs back to the origin with no column of zeros, and a click picks the gene whose tip is nearest (a vector's datum is its anchor, #381).

  `tests/ridgeline_biplot_render.rs` covers the ridges in a document and a panel export, an overlay's members left out of a panel export, a ridge's pick, the scores and loadings drawn and picked at 1x and 2x, the picked ring at a loading's tip, `step_selection`, a JSON round trip, and 1,000,000 scores with 100,000 loadings drawn and picked. No new API, binding or shader.

- **Swimmer and spider plots** ([#675](https://github.com/shim9610/figgy/issues/675), [#683](https://github.com/shim9610/figgy/issues/683)). A new example, `clinical_trials`, draws 28 synthetic patients from existing parts:
  - *Swimmer.* Time on treatment as one range bar series on a categorical patient axis, coloured by best response through a state column, with first response, progression, death and ongoing treatment as marker series on the patients' rows.
  - *Spider.* The change in target lesions per scan, one line series with markers per response class, its patients separated by NaN rows, over reference lines at the baseline and the +20 % and −30 % thresholds.

  `tests/swimmer_spider_render.rs` covers the bars and markers on their rows, picks, the picked outline and `step_selection` of a bar, the spider lines with a scan's pick, ring and `step_selection`, a JSON round trip, and 200,000 patients with 1,000,000 scans drawn and picked. No new API, binding or shader.

- **A panel export draws a chart's line offset members** ([#681](https://github.com/shim9610/figgy/issues/681)).
  - *The bug.* A panel export (`ExportScope::Panel`) kept only the first internal panel. The members of `Config::line_offsets` draw as panels of their own, so a panel export of an offset chart drew only the series outside the group: a ridgeline plot came out empty. A document export drew them.
  - *The fix.* A panel export keeps the base panel and the panels of the members it scales. Overlay and subplot panels, and the members an overlay scales, stay out, as before.
  - *Origin.* Present since renderer 0.19.0 (9bcbbb49), which released line offsets and their member panels.
  - *Test.* `a_panel_export_draws_every_ridge` fails on the old code.

- **Thin error bars, stems, box plot strokes, range bar whiskers and histogram borders no longer vanish in a single-sample target** ([#765](https://github.com/shim9610/figgy/issues/765)). Error bars (stems and caps), stem series (#206), box plot whiskers, caps and medians, range bar whiskers (candle wicks) and connectors, and histogram bar borders and bodies were axis-aligned quads of the exact width filled with one colour. In a host's single-sample pass, a quad narrower than a pixel that fell between two pixel centres covered no sample and was not drawn at all: of 40 error-bar stems walking across the pixel grid, 2 vanished at 0.96 px and 22 at 0.48 px, and strokes at one height (caps, medians, connectors) vanished together, so a small figure could lose a cap here and a whisker there. The multisampled export was not affected. A stroke or side thinner than one pixel is now drawn one pixel wide with its colour weighted by its width, so it always covers one pixel centre and leaves `w` px of ink wherever it falls, fainter rather than vanishing. A stroke one pixel wide or wider draws exactly as before (byte-identical in the export), and a zero width still draws nothing. The Milkyway jet keeps its own glow. Nothing moves or changes length, and picks and the SVG and PDF marks (which carry the bare quads) are unchanged. Present since at least renderer 0.15.0. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#thin-stroke-one-pixel-floor-765).

- **The annotation layer draws on the GPU** ([#603](https://github.com/shim9610/figgy/issues/603)). The annotation layer used to be rasterized on the CPU into two textures the size of the document and uploaded again whenever its anchor space moved, so every pan or zoom of a chart with annotations painted and uploaded the whole document area. The layer is now placed as GPU marks: tiny-skia outlines its strokes (with their dashes, caps and joins, as the canvas did) and the GPU fills every outline by its exact area coverage in 16 × 16 pixel tiles; each distinct text is baked once into an atlas and drawn texel for texel. A pan writes the moved marks into the buffers it already has and bakes no text. On lavapipe, a 1920 × 1080 chart with 60 data-anchored items costs 7.3 ms per pan frame for the layer instead of 26.3 ms (median of three runs; the same pan without annotations takes 29–30 ms both before and after), and the peak RSS falls from 257 to 247 MiB. The hit map, the selection box, the snap guides and the SVG and PDF exports are unchanged. The radial and map charts' annotation layers draw the same way.
  - *Appearance.* Fills and strokes cover what the canvas covered; a text may move by up to half a device pixel, because its baseline is snapped to a whole pixel so its baked texels are drawn exactly. A test pins the difference against the canvas raster at 1x and 2x (mean below 0.006, 99.5th percentile below 0.26 of a channel, over the pixels either covers); nothing the user reads as data is in the layer.
  - *Shaders.* One new module, `annotation_marks.wgsl` (4,446 bytes), and one pipeline per target format and sample count, created by the first frame that draws an annotation on the target (the radial and map charts' 1x and multisampled pair replaces their fullscreen texture pipeline). Compile time once per target: lavapipe 0.7 ms (module) + 2.3 ms (pipeline), Chromium SwiftShader 1.5 + 12.9 ms. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#annotation-marks-603).
  - *Test support.* `draw_chart_panel_columnar` (feature `test-internals`) loses its two annotation arguments: the annotation layer is the document's and is drawn by the renderer's own paint.
  - *Metal.* A coverage tile's edge whose part lies wholly right or left of a pixel now covers all or none of it without a division, and the remaining case divides by the part's positive width: on Metal one pixel row of a dotted stroke's tile could keep a winding to the tile's edge, a streak of about 0.8 coverage. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#annotation-marks-edge-coverage-on-metal-603).
- **egui_figure: annotations return** ([#603](https://github.com/shim9610/figgy/issues/603)). With the annotation layer drawn on the GPU, `Text`, `Note`, `HLine`, `VLine`, `Span` and `Arrows` are public again, added with `plot_ui.text(..)`, `note`, `hline`, `vline`, `span` and `arrows` on `Plot`, and `text`, `note` and `arrows` on `PolarPlot`, `RadarChart`, `PieChart` and `Plot3D`. `Axis` is re-exported, and `PlotResponse::selected_annotation` is public again: with `.edit_decorations(true)`, a click selects an annotation and a drag moves it. These are the same items and calls the crate had before its first release closed them; nothing else is new. The gallery's "Lines and areas" panel draws its span, reference line, arrow and note again, and the README captures are refreshed. No renderer change.
- **PDF export with vector data marks, phase 6** ([#752](https://github.com/shim9610/figgy/issues/752)). `export_pdf` (and `begin_export_pdf`) now accept `VectorData::Marks` and write the same marks as the SVG export, from the same emit dispatches and 4 MiB chunks: lines, fills, markers, error bars, stems, histograms, category and range bars, box plots, violins, raw points and their picked highlights. A marker is its outline's path; an open marker shrunk to radius 0 is its stroke's disc, as in the SVG. Each emphasis pass of a picked bar, box or violin is an isolated transparency group (a form XObject, `/Group << /S /Transparency /I true >>`) drawn inside the region's clip, so the clip's antialiased edge applies to the pass's picture once, as an SVG clips a group, instead of to each path in it. The series the marks do not cover fail with `FiggyError::VectorDataUnsupported`, as in the SVG export; a PDF with `VectorData::Image` writes the same bytes as before. `RuleKind::VectorMarksSvgOnly`, added earlier in this unreleased cycle, is removed, since nothing refuses a PDF with marks any more. On a web page, `exportPdf(scale, { vectorData: "marks" })` on the chart object and `<figgy-chart>`, and `FiggyPage.exportPdf(chart, scale, options)`, ask for it; the page step `_beginExportSvgMarks(chart, scale)` becomes `_beginExportMarks(chart, format, scale)` (`"svg"` or `"pdf"`; `"png"` fails with `invalid_argument`), and the TypeScript options type is `FiggyExportVectorOptions`. No shader, pipeline or binding changed. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#vector-data-marks-phase-6-the-pdf-writer-752).
- **SVG export with vector data marks, phases 4 and 5: box plots, violins, raw points and the web page** ([#752](https://github.com/shim9610/figgy/issues/752)). With `VectorData::Marks`, a box plot's body (rounded rect, outline, notch), whiskers, caps, median, mean and outliers, a violin (symmetric or split, with its outline and its box) and its raw points are written as SVG paths, with the picked highlight of each. A violin curve is one fill path, the union of its segments' trapezoids, and one round stroke of its edges at twice the outline's half width, which covers what the draw's distance band covers; a split half's straight side is a butt stroke. A box's notched body is clipped to its notch polygon. A raw point's ring is a round stroke clipped to the outside of the marker. A picked bar's, box's or violin's emphasis is now written as the draw adds it: the highlight opens a clip to its inside, the piece's body layers and the highlights written before it are written again inside it with every colour brightened by the emphasis (`min(c + e, 1)`, alpha kept), and the ring closes it, so a median, a mean or points drawn over a picked bar stay visible (phase 3 covered them with an opaque brightened fill) and overlapping highlights, such as a picked violin and its box, add up; this costs one more pass over the panel's layers per subset of the earlier highlights a region overlaps. A box material other than `Flat` and value labels with text fail with `FiggyError::VectorDataUnsupported`. `PathPaint::Stroke` gains `round` (round caps and joins, `stroke-linecap="round" stroke-linejoin="round"` in SVG, `1 J 1 j` in PDF); `VectorOut` gains `push_clip_path` (an SVG `<clipPath>` path, a PDF `W`/`W*` clip), `push_emphasis`, `emphasis_passes`, `emphasis_pass`, `emphasis_since` and `pop_emphasis`. On a web page, `FiggyPage.exportSvg(chart, scale, options)`, the chart object's and `<figgy-chart>`'s `exportSvg(scale, options)` take `{ vectorData: "marks" }` (step `_beginExportMarks`); map and radial charts reject it with `vector_data_unsupported`, an unknown `vectorData` with `invalid_argument`, and the default `"image"` writes the same document as before. Guides: [USAGE.md](crates/renderer/USAGE.md), [WASM.md](crates/renderer/WASM.md).
  - *Shaders.* The violin and raw point entry points move, unchanged, from `common/violin.wgsl` to `common/violin_entry.wgsl`; the marker outline table and record writers move from `scatter_emit.wgsl` to the new `common/marker_emit.wgsl`, which the marker and bar emits share. The bar emit gains six entries (box plots, violins and raw points, and their highlights) and splices `violin.wgsl`; a violin or box highlight binds the series' body style as its body (`BarHighlightStyles`). Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#vector-data-marks-phases-4-and-5-752).
- **SVG export with vector data marks, phase 3: histograms, category bars and range bars** ([#752](https://github.com/shim9610/figgy/issues/752)). With `VectorData::Marks`, a histogram's bins (fill and border quads, in the colours the bar style table resolves) and the envelope its bins narrower than a pixel draw (one column each), category bars (grouped and stacked, both directions) and range bars (whiskers, direction, total and state colours, connectors and progress) are written as SVG paths, with the picked highlight of each. A category or range bar is its rounded rect with cubic corners, the fill written opaque and the outline band mixed over it by the outline's alpha, as the flat draw shades it; the part past a progress split is clipped and written at the remaining opacity. A picked bar's ring is written in the selection's colour, and its emphasis as the body's colours brightened by the emphasis brightness, so the file needs no blend mode (past a progress split, where the backdrop shows through, the emphasis is white at its brightness as the opacity: `e · (1 − colour)` instead of `e`). A bar material other than `Flat` and value labels fail with `FiggyError::VectorDataUnsupported`. `VectorOut` gains `push_clip_rect` (a fractional clip rect). Box plots and violins follow.
  - *Shaders.* The bar module's entry points move, unchanged, to `bar_entry.wgsl`, `category_bars_entry.wgsl`, `range_bars_entry.wgsl` and `box_plot_entry.wgsl`; `bar_columnar.wgsl` gains `bar_quad`, `bar_envelope_quad` and `bar_selection_quad` and `range_bars.wgsl` `range_body_progress`, which the draw's vertex stages now call, so the draw places every bar as before. The bar emit (`bar_emit.wgsl`, seven entries) splices the bar module's functions with `common/vector_emit.wgsl` and binds a group 3 of its own; a category or range bar highlight binds the bar's body style (a new `BarHighlightStyles` handle on the highlight layer, which the draw does not read). Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#vector-data-marks-phase-3-752).
- **SVG export with vector data marks, phase 2: lines, fills, error bars and stems** ([#752](https://github.com/shim9610/figgy/issues/752)). With `VectorData::Marks`, an xy series' line, area fill, error bars and stems are now written as SVG paths too, so every part an xy series draws is vector content. A line is written in pieces, each the stroke the draw fills: solid or dashed (`stroke-dasharray` and a `stroke-dashoffset` from the draw's own arc-length dash phase), linear or stepped, with a gap where a sample is missing, and clipped where the draw clips it. An opaque solid line is one path; a translucent line writes each piece as its own path, so the joints blend twice, as they do in the PNG. Fills (to a baseline or to another series, stepped too) are one path per chunk of pieces. Error bars are their six quads in the colour and widths the style table resolves, stems their stroked quads, dashed from the baseline. The chunk loop writes each piece of the data slot in the draw's order: every series' fill, then every series' stems, error bars, line and markers, then the picked rings. `PathPaint::Stroke` gains `dash_offset`, written as SVG's `stroke-dashoffset` and as the PDF dash phase (0 everywhere before). Bars, box plots and violins follow.
  - *Shaders.* The line and error-bar modules' entry points move, unchanged, to `line_entry.wgsl` and `errorbar_entry.wgsl`; the emit modules splice the draw modules' functions with `common/vector_emit.wgsl` (the shared bindings and record writers, SHADER_COMMON.md §5.30) and `line_emit.wgsl` / `errorbar_emit.wgsl`; the marker emit uses the shared fragment too. Each emit module is compiled by the first export with marks that writes its layers. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#vector-data-marks-phase-2-752).
- **SVG export with vector data marks, phase 1: scatter series** ([#752](https://github.com/shim9610/figgy/issues/752)). `ExportOptions::with_vector_data(VectorData::Marks)` writes a scatter series' markers, and the picked rings over them, as SVG elements instead of a data image: each mark is a `<circle>` or a `<use>` of one marker outline in `<defs>` placed by a `matrix(…)`, in the colour, size and shape the draw resolves (style table, overrides, colour and size maps). The default, `VectorData::Image`, writes the same bytes as before. A compute entry places and styles every marker with the scatter module's own functions and writes fixed-size records into one buffer of `VECTOR_MARKS_CHUNK_BYTES` (4 MiB), copied into one readback buffer and read one chunk at a time, so a series of any length is written whole while the export holds those two buffers; no mark is kept after its chunk is written. The PDF export refuses marks (`InvalidConfig`, `RuleKind::VectorMarksSvgOnly`), and a series the emit does not write yet (lines, error bars, bars, box plots, violins, other kinds, polar, ternary and 3D charts, and the stylized draw styles) fails with the new `FiggyError::VectorDataUnsupported { series_id, reason }`, never with a silent image. The stepped export (#722) returns `VectorExportStep::Marks(VectorExport, VectorMarksTicket)` for each chunk; `VectorMarksTicket::resolve` reads it back without the renderer and `Renderer::continue_vector_export_marks` writes it; the web page's export steps run them. Lines, error bars, bars, box plots and violins follow in later phases; Feynman diagrams and energy levels were already vector.
  - *Shaders.* The scatter module's entry points move, unchanged, to `scatter_entry.wgsl`, so the emit (`scatter_emit.wgsl`) assembles the same functions without them; the emit's pipeline is created by the first export with marks. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#vector-data-marks-752).

- **Square markers no longer lose a diagonal line of pixels on SwiftShader** ([#751](https://github.com/shim9610/figgy/issues/751)). A filled square whose centre's x and y pixel fractions matched (a centre on a pixel corner, as a linked map's camera centre puts it) drew a line of uncovered pixels from its top-left corner to its centre on SwiftShader (Chromium's WebGPU fallback, on screen and in exports), and lavapipe drew its corner pixels without anti-aliasing. Coarse derivatives read `fwidth(d)` as exactly zero across the crease of a marker's distance, and `smoothstep` with equal edges is undefined. The marker fragments (scatter precise, mapped and sketch markers, box plot markers and violin points, and the ring of a picked box or violin point) now floor the anti-aliasing width at 0.5 px (`MARKER_AA_MIN_PX`, the floor the picked ring already used). Only anti-aliasing changes: on lavapipe, the corner pixels of some squares are now smoothed like their edges; no marker moves or changes size, and picks are unchanged. Present since at least renderer 0.15.0. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#marker-anti-aliasing-floor-751).

- **Web: a map's first view comes sooner on a slow connection** ([#699](https://github.com/shim9610/figgy/issues/699)). Measured in Chromium (SwiftShader) against a server limited to 10 Mbps with a 100 ms round trip, a Natural Earth archive (countries and roads, levels 0–7, 42 MB, 3.1 MB of metadata) at level 6 over Korea: from `addMapArchive` to the first finished frame 4.26 s before, 0.97 s after (median of three runs).
  - *The metadata waits for the first view.* `addMapArchive` used to fetch the archive's metadata, the layer table with every feature's attributes, before it resolved, so the view's tiles queued behind it (2.9 s of the 4.26). It now fetches only the header and root directory; the metadata is fetched once the first chart on the archive has its first view, or when a call reads it. `hover` and `pick` wait for it before they report a feature (on that connection the first hover after the first view took 2.7 s instead of 0.1 s); `selection()` and `stepSelection()` called before it is in ask for it and report the feature without its layer name and attributes. The selection call made last wins, whichever finishes first: a `pick` selects only if no later `pick` was begun, and no selection call (selecting a decoration or annotation, every press, `clearSelection`, `stepSelection`, `setDocument`, changed or not) or other document change but a camera move came, since it was begun, and only on the chart it was begun on; otherwise it changes nothing and resolves to the selection as it stands. The map chart keeps a selection clock whose tick the pick's step records. A failed metadata fetch now rejects the `hover` or `pick` that waits for it with `map_fetch` instead of `addMapArchive`, and the next one fetches it again.
  - *Tile ranges come in parallel.* Chrome lets one request at a time fill a URL's HTTP cache entry, so the ranges of one view on a `{ url }` archive came one round trip after another (the seven tiles of that view took 0.97 s). Tile and leaf directory ranges are now fetched with `cache: "no-store"` and come together (0.36 s); the browser no longer keeps them for a later visit. The head and the metadata stay cacheable. A `{ fetchRange }` source is unchanged.

- **Map outlines no longer draw the edges a clip made** ([#699](https://github.com/shim9610/figgy/issues/699)). A fill's outline used to stroke every ring edge, including the edges a clip had made. figgy's own tile clips lie outside the tile's pixels, so those never showed, but polygons imported from Mapbox Vector Tiles arrive already cut at their MVT tiles' edges (plus the MVT buffer): with a line style, the outline drew a grid at the MVT tile borders. Since MVT import (#700).
  - *FGM (unreleased format, still version 1).* Section table word 44 is now the kind's own stream: for a fill, the offset of optional **edge flags**, one bit per vertex (`ceil(n / 32)` words), set where the edge from that vertex to the next of its ring is not stroked. Bytes 48–55 are the label kind's (#699 phase 5) and 56–63 stay reserved. A payload without flags (word 44 = 0) reads and draws as before. `SectionData::edge_flags`, `SectionView::edge_flags` and `TileView::edge_stroked` write and read them.
  - *Import (`figgy-geo`).* The ring clip marks the edges it adds along its boundary, and deeper clips keep the marks. Each MVT ring and line is clipped to its own tile when it is read, dropping the MVT buffer, whose geometry is the neighbour tile's own (a buffered line used to draw twice). Ring edges that this clip makes, or that already lie on the MVT tile's border, are marked. An edge that only happens to lie on a tile border keeps its stroke. Natural Earth 1:10m countries: payloads 20,493,408 → 20,823,152 bytes (+1.6 %), same vertices and triangles; roads (no fills) unchanged.
  - *Renderer.* A fill outline's draw record carries the edge flags where a fill draw has its indices, so the record stays 64 bytes and no binding or pipeline is added. A flagged edge draws nothing and is no neighbour to the translucent join test. A skipped edge's quad goes to the edge's own start with no area, which keeps a CPU rasterizer off its clipping path. The Natural Earth fly-through's first and last views are byte-identical before and after, for old and new archives; frames are within the spread on lavapipe, and creating the map's pipelines costs about 23 ms more once per renderer (lavapipe and SwiftShader). Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#fill-edges-a-clip-made-699).

- **Map: new views draw faster while their tiles load** ([#699](https://github.com/shim9610/figgy/issues/699)). A browser profile split a new view's tile load (cold draw minus warm draw) on SwiftShader: fetch, copies and upload took a few milliseconds; the rest was one extra frame, the one drawn with fallback tiles before the fetch, which was also the dearest frame. Two changes.
  - *A fallback tile is drawn once for its pending tiles.* While tiles are on their way, each shows its nearest resident ancestor, cut to its own rectangle. The ancestor used to be drawn once per pending tile (up to 4 times one level up, 16 two levels up). Now the scissors of the pending tiles that show one ancestor are joined into runs and blocks, and the ancestor is drawn once per block. The scissors cover the same pixels, so the picture is unchanged (a test compares it with the ancestor drawn alone; 16 pending tiles went from 49 draws to 4). This holds for every backend and every host. Since the map renderer (#704).
  - *Web: tiles that come at once are drawn in one frame.* `frame()` and `addMapChart` now plan the view first (an internal `_mapPlan`, which prepares without drawing) and start the fetches. When every range settles within a few microtask turns, as an archive held in memory or a cache answers, the view is drawn once, complete. Otherwise the frame with fallback tiles is drawn within the same task, before the page next renders, so a slow source shows it as promptly as before (a test checks it is drawn before the next task). Since the map web wrapper (#730).
  - SwiftShader, 1920 × 1080, archive in memory, medians of 3 alternating runs: a new view's tile load went from 359 to 6 ms on the Seoul OSM set and from 121 to 2 ms on Natural Earth countries; the fly-through frames are within the spread. No WGSL, pipeline, binding, public item, format or data copy changes.

- **Map tiles, phase 6: GeoParquet input** ([#699](https://github.com/shim9610/figgy/issues/699)). `figgy-geo` gains the feature `geoparquet` (off by default; it brings the Arrow and Parquet crates) and `Importer::add_geoparquet(layer, file)`, which reads a GeoParquet 1.0 or 1.1 file: its primary geometry column, WKB or native GeoArrow, one row per feature, with its number, boolean and string columns (dictionary strings too) as attributes. Only those columns are decoded, 8192 rows at a time, into the same path as every other format, so a feature reads into the same tiles as from GeoJSON (tests compare the payloads byte for byte). The column's coordinate system must be OGC:CRS84, EPSG:4326 (or absent) or EPSG:3857; any other is refused by name. Pages compressed with Snappy, Gzip, Brotli and LZ4 decode on every target, Zstandard on native targets only. The import example reads `.parquet` with `--features geoparquet`. `deny.toml` allows `tiny-keccak` (CC0-1.0), a build-time macro under Parquet's hashing, for that crate only.

- **Map labels, phase 5 part 1: label anchors and names in the tiles** ([#699](https://github.com/shim9610/figgy/issues/699)). The importer can write label anchors, priorities and names into the tiles, so a web page that draws them does not have to fetch the archive's whole attribute table first. The renderer draws no labels yet (part 2).
  - **FGM** (`figgy-model`, feature `map`): a fourth section kind, `SectionKind::Label`, with one `LabelParams` per label (priority, `LabelPlacement`, line angle and straight run, text index) and a per-section string table of distinct UTF-8 names. String tables are the payload's last streams; the header's text offset (bytes 20–23, formerly reserved) marks them, and `TileView::gpu_len` gives the bytes before them. New readers `TileView::label` and `TileView::string`. `SectionData` gains `labels` and `strings` (empty for the other kinds) and `SectionView` gains `label_params`, `strings` and `string_count`: a breaking change for Rust literals of these unreleased types. Version stays 1; tiles without labels are byte-identical.
  - **Import** (`figgy-geo`): `ImportOptions::labels` lists `LabelOptions` (layer, text attributes tried in order, optional `LabelPriority`). Anchors for points, areas (`LABEL_X`/`LABEL_Y` or polylabel) and line candidates, thinned to one per 64-pixel cell per level and nested across levels. `ImportStats` reports `labels` and `label_text_bytes`. The `import` example takes `--label LAYER=ATTRS[:PRIORITY[:asc|desc]]`.
  - **Renderer**: the tile arena copies a payload only up to its string tables, so names never take GPU memory.

- **Map labels, phase 5 part 2: the renderer draws them** ([#699](https://github.com/shim9610/figgy/issues/699)). A map layer style with labels draws its tiles' names, placed without overlap on the GPU.
  - **Config** (`figgy-model`, feature `map`): `MapLayerStyle::label: Option<MapLabelStyle>` (`with_label`); `MapLabelStyle` holds the font family and size, colour, halo colour and width, `hide_unplaced_points` (default `true`) and `offsets` (`MapLabelOffset`, sorted by feature). New serialized fields are optional, so documents without labels serialize as before. `MapConfigError::LabelOffsets` is new.
  - **Renderer**: names are baked once into a signed-distance-field atlas from the lent payload (no text is kept), each resident tile holds its labels' cells after its payload in the arena, and a frame gathers, sorts and places the labels on the GPU and draws the kept ones with one indirect draw. Picks take a label's feature, the selected feature's label shows the highlight as its halo, and exports place labels at the export's scale. New GPU memory kind `map labels`. Label drag follows in its own change.

- **Map labels, phase 5 part 3: on the web page** ([#699](https://github.com/shim9610/figgy/issues/699)). A map document's layer `label` reaches the WASM page as it is (`FiggyMapLabelStyle` in `figgy-types.d.ts`). A page labels in a script the default face lacks by registering a face with `registerFont(bytes)` before the first frame; a face registered later bakes the names again, fetching each released labelled tile in view once more (none with `keepTiles`). The browser test `map_labels_browser` draws Korean names with a subset of Noto Sans KR (SIL OFL 1.1, test asset only, `crates/web/tests/fonts`), picks a label, exports it at 1x and 2x and round-trips the document. No Rust or wire change.

- **Map labels, phase 5 part 4: label drag** ([#699](https://github.com/shim9610/figgy/issues/699)). A host drags a map label it found with a pick.
  - **Renderer**: `MapPickTicket` resolves to `Option<MapPick>` (`feature: MapFeature`, `label: bool`, set on a label's text) instead of `Option<MapFeature>`; the 1x1 pick target is `Rgba32Uint` with the part in its third word. `MapFrame::drag_label(config, feature, dx, dy) -> Option<NudgeResult>` writes the label's offset into `MapLabelStyle::offsets` (sorted by feature, within the data area's size). Dragged labels place before the others and their text stays inside the data area. No snapping: a label's box exists only on the GPU.
  - **Web**: `hover` and `pick` answers carry `label`; `dragLabel(layer, feature, dx, dy)` (`mapDragLabel` on the wasm page). `selection()` is unchanged.
  - **Migration** (map types are unreleased): `ticket.resolve_blocking()?` gives a `MapPick`; read `.feature` where a `MapFeature` was used.

- **Web: map tile loads and decoration snapping fixed.** Found by a hunt for interaction bugs on the page object and the map charts.
  - *A map range is fetched once while it is on its way.* Frames asked for while a map chart's tiles were in flight (every move of a pan calls `frame()`) each started their own load and fetched the same ranges again: 20 frames during a 40 ms fetch made 28 requests for 4 ranges. Now such a frame draws at once and joins the chart's running load, which goes round again for its view, and the charts on one archive share a range in flight. The same pan makes 4 requests. Since the map web wrapper (#730).
  - *A failed range no longer leaves unhandled rejections.* The ranges of a round were fetched together and awaited in turn, so once one failed the others' failures were unhandled promise rejections. Every range is now awaited, the ones that came are handed in (they are not fetched again), and the frame rejects with the first failure. Since #730.
  - *Snapping reaches 6 px on screen at every scale.* A radial or map chart drawn at a surface scale above 1 (a canvas at DPR 2) snapped a dragged title, legend or annotation within 6 logical pixels, 12 screen pixels, so the element trailed the pointer by up to 12 px; a Cartesian chart snaps within 6 screen pixels. Both now pass the surface scale to the snap state. Radial charts since #465, map charts since #730.
  - *A pointer can select a map's data area.* A press over a map chart pans it, so `hitTest` and `onPress` named the data area only once something else had selected it, and a pointer could not select, drag or resize it as on every other chart (rule 6). A press within 8 pixels of the data area's edges, inside it, now selects it; a press farther in still pans. Once selected it drags and resizes as before. Since #730.

- **Exports and pool cleanup that do not hold the renderer** ([#722](https://github.com/shim9610/figgy/issues/722)). A host that shares one renderer between many charts (the coming web page object) can now read an export back, or wait for the queue during a pool cleanup, while it keeps drawing the other charts. Additive: the awaited and blocking calls are unchanged and return the same bytes.
  - `Renderer::begin_export_rgba(source, options)` returns an `ExportStep`: `Submitted(ExportTicket)` once the export is drawn and submitted, or, in a browser while the export's background compiles run, `NotReady(ExportReadiness)` to await before calling again. `ExportTicket::resolve` reads the image back without borrowing the renderer; it is the image `export_rgba` returns. `RadialChartMut::begin_export_rgba(size, options, background)` does the same for a radial chart.
  - `Renderer::begin_export_svg` / `begin_export_pdf` return a `VectorExportStep`: each data image is `Image(VectorExport, ExportTicket)`; `Renderer::continue_vector_export(export, image)` writes it and takes the next step, until `Done(VectorDocument)`. `cancel_vector_export` abandons one. A column upload or pool relocation between two steps fails the next with `FiggyError::StaleStateToken`. `RadialChartMut` has the same three calls.
  - `Renderer::begin_release_unused_pool_memory(minimum)` / `continue_release_unused_pool_memory(step)` release what `release_unused_pool_memory` releases, in its order; between steps the host awaits `PoolRelease::wait`.
  - `Renderer::target_sample_count()` reports the MSAA sample count the render pipelines target, beside `surface_format()`.
  - *Browser column uploads leave no wasm-heap copy.* wgpu's WebGPU backend copies a whole mapped range into the wasm heap and back. Because of that, every column staged through a mapped buffer used to grow wasm memory by the column's size, and that memory was never returned. On `wasm32`, column staging is now an unmapped buffer that the column writer fills one fixed block at a time with `Queue::write_buffer`. Pool contents and statistics are byte-identical to the mapped path, and native backends keep the mapped write. Measured in Chromium with SwiftShader: three 16 MiB f32 and three 32 MiB f64 registrations grew wasm memory from 8.1 MB to 58.5 MB before this change and leave it at 8.1 MB now. Upload time stays within run-to-run spread. Streamed promotion staging is unchanged (rule 8).

- **One renderer per web page: `FiggyPage`** ([#722](https://github.com/shim9610/figgy/issues/722)). **Breaking for the web package (`figgy`).** A page used to build a device, a renderer, a column pool and a compiled pipeline set for every canvas, and a column several charts drew was uploaded once per chart. Now one `FiggyPage` owns the device, the one renderer and its column pool, and every chart on the page is a row in its table, addressed by the id the host gives it. Each chart draws into its own canvas through its own surface. A column belongs to the page, so a column that several charts draw is uploaded and stored once.
  - *`<figgy-chart>` keeps its API.* Every element of a document draws on one shared page (`FiggyPage.shared()`); the element's methods, events and errors are unchanged.
  - *The raw wasm classes changed.* `FiggyChart` and `FiggyBoundedChart` are gone. `await FiggyPage.create({ shaders, onProgress })` makes the page; `page.addChart(id, canvas)` adds a chart and `page.removeChart(id)` removes it; every former `FiggyChart` method is a page method that takes the chart id first (`page.setConfig(id, config)`). Column calls (`registerColumnF32`, `removeColumn`, the uploads) take no chart id: they act on the page's pool, and `removeColumn` updates the legend of every chart that drew the column. The JS module's `FiggyPage` wraps the wasm page, and its `page.chart(id)` returns an object with the former `FiggyChart` method names, so code that held a `FiggyChart` can hold `page.chart(id)` instead.
  - *Radial charts.* `page.addRadialChart(id, canvas, "radial", document, width, height)` replaces `FiggyBoundedChart.create` and `createOn`. The JS page's `radial(id)` object keeps the `FiggyBoundedChart` method names; the wasm calls are `radial…` with the id first (`radialGetDocument`, `radialOnMove`, …). `FiggyPage.radialFamilies()` replaces `FiggyBoundedChart.supportedFamilies()`.
  - *Long calls are steps.* wasm-bindgen holds a call's borrow of the page across `await`, so no page call awaits. An export, a pick, `selectionDetails`, `autoFitAll`, a prewarm, `releaseUnusedGpuMemory` and the radial chart's GPU picks are begun by a sync page call, awaited on a step object that holds no borrow of the page (`FiggyExportStep`, `FiggyPickStep`, `FiggySelectionRead`, `FiggyAutoFit`, `FiggyPrewarm`, `FiggyPoolRelease`, `FiggyRadialHit`), and continued by the page. The JS `FiggyPage` (and `page.chart(id)` / `page.radial(id)`) runs these loops and keeps the promise-returning names, so other charts keep drawing while one waits.
  - *Streaming waits lock the page.* `cancelStreamingAndWait`, the stream operation cancel, `finishStreamExport` and a streamed chart's pick still await inside the page (rule 8). While one runs, the JS page refuses every other call with `page_busy`.
  - *New error codes.* `unknown_chart` (no chart with that id), `duplicate_id`, `wrong_kind` (a chart call on a radial chart or the reverse), `invalid_step` (a step continued out of order) and `page_busy`.
  - *Renderer additions (additive)*: `Renderer::begin_pick_preparation(id, request, data)` (the pick kernels a chart's pick needs, as a preparation job), `PreparationFeature::Meshes` (the mesh stages and ink mask `prewarm_all` creates) and `PreparationFeature::Radial` (the radial pipelines, behind `radial`; not in `ALL`), and `Renderer::begin_read_column_words(reads)` with `ColumnWordsRead::resolve`, which reads the words back without borrowing the renderer. The basic preparation group now also creates the stacked category-bar reduction a registered chart's fit needs, as `ensure_errorbar_extent_engine` does, and a picking job waits for the pick compiles the chart's frames queued instead of compiling them again.
  - *Migration.* Replace `const chart = await FiggyChart.create(canvas)` with `const page = await FiggyPage.create(); page.addChart("a", canvas); const chart = page.chart("a");` (JS module) and keep calling `chart.…`. Register a column shared by several charts once on the page. Replace `FiggyBoundedChart.create(canvas, "radial", doc, w, h)` with `await page.addRadialChart("r", canvas, "radial", doc, w, h); const radial = page.radial("r");`. Call `free()` on the object `page.chart(id)` or `page.radial(id)` returned, or `page.removeChart(id)`, to remove one chart; freeing the page frees everything.

- **Map tiles, phase 1: import and the FGM format** ([#699](https://github.com/shim9610/figgy/issues/699)). The first part of the map pipeline: standard geo files become a pyramid of GPU-ready tiles, which the renderer's map pipeline (next phase) will copy to the GPU without parsing or triangulating them. No renderer change yet.
  - **`figgy-model`, new feature `map`** (off by default): tile addresses with their PMTiles v3 ids (`model::map::TileId`), the Web Mercator projection (`model::map::mercator`), and the FGM tile payload with its writer and reader (`model::map::fgm`). An FGM tile holds tile-local `u16` vertices, pre-tessellated triangle indices, polyline runs and points, each item tagged with its feature id; every stream is 16-byte aligned. `TileView::parse` checks a payload in time that grows with its section count only. Specified in [`crates/model/MAP.md`](crates/model/MAP.md).
  - **New crate `figgy-geo`**: reads GeoJSON, Shapefile, FlatGeobuf and Mapbox Vector Tiles (one Cargo feature each, all on by default), projects to Web Mercator, and per tile clips with a buffer, simplifies below the deepest level (Douglas–Peucker importances at half a pixel), thins points to one per pixel, quantizes and triangulates (earcut). It writes a standard PMTiles v3 archive (tile type unknown, uncompressed); the metadata's layer table holds each feature's attributes once, so tiles carry only feature ids. The deepest level is chosen from the data unless given. Natural Earth 1:10m countries (13.3 MB GeoJSON) import in 0.67 s into 11 370 tiles at levels 0–7 (19.5 MB, 11.2 MB gzipped).

- **f32 columns take half the GPU memory** ([#630](https://github.com/shim9610/figgy/issues/630)). A resident column whose source declares `ColumnLanes::Single` (the built-in `f32` slice sources, `register_column_f32` in the browser) and the index lanes of ragged offsets and triangle indices now keep 4 bytes per value in the column pool instead of an 8-byte `(hi, lo)` pair; f64 columns keep 8 bytes even when every value is exact in f32. Each column region starts with a 16-byte header `[lane words, 0, value count, 0]` that every shader reads once per column. Pixels and picks are the same for the same values registered as f64, f32 or a mix (`f64_f32_and_mixed_columns_draw_and_pick_the_same`, nine scenes at 1x and 2x).
  - *Upload.* A single-lane column is staged exactly as the pool keeps it and copied in once; the compute expansion of #317, its transient buffer and `column_expand.wgsl` are gone. Ranged (chunked) uploads and streamed sources still store pairs.
  - *Drawing.* The vertex-buffer pipelines (line, area, scatter, error bars, histogram bars and their pick rings and highlights) bind a single-lane column at 4-byte stride through a lane variant created on first use; a full `prewarm_all` also compiles each family's all-f32 variant. A frame now builds its layers until no layer misses a variant, so an area fill drawn beside its line is in an f32 chart's first frame. Measurements: [`ci/shader-compilation.md`](ci/shader-compilation.md#4-byte-single-lane-columns-630).
  - *Reported numbers.* `ColumnPool::used_bytes`, `gpuMemoryStatus().pool` and the ledger count the smaller regions. `Renderer::read_column_words` still returns 8 bytes per read; a single-lane value fills the first four and the rest are zero. `resident_admission` counts every value as a pair after a 16-byte header (the header was left out before, so a column could be estimated one 256-byte block short).

- **Map tiles, phase 2: the renderer draws maps** ([#699](https://github.com/shim9610/figgy/issues/699)). A pyramid of FGM tiles draws on its own pipelines, behind the renderer's new feature `map` (off by default). Nothing else changes for a build without it.
  - **Map chart.** `Renderer::register_map_chart(MapConfig)` returns a `MapChartId`; `Renderer::map_chart(id)` gives a `MapChartMut` with `config`, `set_config`, `edit_config`, `prepare(source, size, scale)` (a `MapFrame` drawn with `draw`, `draw_in` or `draw_to`), `export_rgba`, `export_png` (and their blocking forms) and `remove`. No general chart call takes a map chart.
  - **Configuration** (`figgy-model`, feature `map`): `MapCamera` (longitude, latitude, zoom), `MapConfig` (camera, background, layers) and `MapLayerStyle` (per archive layer: visibility, fill, line colour and width, point colour and radius), serialized with defaults.
  - **Source.** Tiles are lent through the new `MapSource` trait (`max_level`, `tile` answering `TileReply::Ready`, `Pending` or `Empty`) and never retained. `figgy-geo` gains `PmTilesSource` (feature `source`, on by default), which serves an uncompressed PMTiles archive written by its importer.
  - **Drawing.** A ready payload is copied once, unchanged, into a GPU tile arena shared by the renderer's map charts, which evicts least recently used tiles that no live frame holds and grows on the GPU when needed (reported as `map tiles` GPU memory). Fills, lines and points are pulled from the arena in the shader; each tile draws only inside its own rectangle, so buffered geometry draws once at seams. A pending tile shows its nearest ready ancestor, deeper views overzoom the deepest level, and worlds repeat east and west. Exports draw at 4x MSAA.
  - **Errors.** New `MapError` (also `FiggyError::Map`) names a bad tile with its address, a budget or arena limit, or an unsupported target.
  - **Shaders.** One new WGSL module and eight pipelines, created only when a map chart is registered; measurements in [`ci/shader-compilation.md`](ci/shader-compilation.md#map-pipelines-699). The format and the renderer side are described in [`crates/model/MAP.md`](crates/model/MAP.md).
  - **Outlines and joins.** A layer's line style also strokes its fills' outlines (country borders, for example), drawn from the fill's own vertices: an FGM fill item is now one ring, in ring order (the format is unreleased; archives written before this change draw their outlines wrongly and should be imported again). A translucent line blends once at the join of two consecutive segments, where each capsule used to blend over the other. The countries archive grows by 0.9 % (one item start and feature id per ring).
  - **Faster frames.** On lavapipe at 1920×1080 (Natural Earth 1:10m, a 240-step fly-through), frames take 28.9 ms instead of 35.5 for countries with outlines, 58.9 ms instead of 65.0 for roads and 4.4 ms instead of 6.6 for places. Style colours are premultiplied on the CPU instead of in every fragment; draw records carry the section's streams, so the shader no longer reads the section table; opaque and translucent lines have their own pipelines, so an opaque line does not carry the join test's inputs; a single-sampled target drops the per-pixel clip test, which its whole-pixel scissor already does. Exports are byte-identical. The map now creates eight pipelines instead of six; measurements in [`ci/shader-compilation.md`](ci/shader-compilation.md#map-frame-optimization-699).
  - Hover, picking, the web wrapper and overlays come in the next phases of #699.

- **Map charts, phase 3: interactions and decorations** ([#699](https://github.com/shim9610/figgy/issues/699)). Everything here is behind the `map` feature and new in 0.20; a document written by phase 2 reads, draws and saves as before.
  - **Picks.** `MapFrame::pick(position)` returns a `MapPickTicket` that resolves to the `MapFeature` (archive layer and feature id) drawn on top there, or nothing; lines and points take a pick 3 px beyond their edge. Read on the GPU from the draw's own geometry.
  - **Selection.** `MapConfig::selected` and `MapConfig::highlight` (`MapHighlight`, amber, 2 px by default) draw the selected feature's lines, outlines and points again over every layer. `MapChartMut::step_selection(source, dx, dy)` steps through feature ids and layers; `MapSource::feature_count` (default `None`) lets it wrap. `MapLayerStyle::name` names a style in the legend.
  - **Decorations.** `MapConfig` gains `decorations` (`DecorationLayout`, with the new `DecorationId::ScaleBar`), `chart_title`, `legend` (`MapLegend`), `scale_bar` (`MapScaleBar`), `annotations` and `active_layer`. `MapFrame` gains `decorations`, `decoration_at`, `decoration`, `decoration_ids`, `decoration_id`, `decoration_bounds`, `drag_decoration`, `drag_decoration_snapped`, `decoration_resize_handle`, `resize_decoration`, `decoration_selection_box`, `annotation_space` and `logical_size`; `MapChartMut` gains `prepare_with_guides`, `prepare_annotations` and `prepare_annotations_with_guides`. The map draws inside its data area.
  - **Errors.** `MapConfigError` gains `Text`, `TitleOffsets` and `Decoration(RuleKind)`, and is no longer `Copy`.
  - **`figgy-geo`.** `PmTilesSource` answers `feature_count` from the archive's layer table and reads attributes back: `layer_name`, `attribute_names` and `attribute(feature, name)` (`AttributeValue`).
  - **Resident map tiles need no payload.** A tile resident in the tile arena draws from the section table the arena read when it copied the payload in, and the source is not asked for it again: a host may drop a tile's bytes once it is resident (`PmTilesRanges::release`). An evicted tile is asked for again and, while the source answers `Pending`, draws its ancestor.
  - **Map charts share an archive's tiles.** `Renderer::register_map_archive` issues a `MapArchiveId`; map charts registered on it with `register_map_chart_on` share its resident tiles in the tile arena, so a tile several charts on one page draw is copied to the GPU once. `register_map_chart` keeps a chart's tiles its own, as before.
  - **Map exports in two halves.** `MapChartMut::begin_export_rgba` draws and submits a map export and returns `ExportStep::Submitted` with an `ExportTicket` (#722) that reads it back without borrowing the renderer; the source is lent to that call only. A map chart waits for no background compile, so it never returns `NotReady`. The image equals `export_rgba`'s.
  - **Tiles over byte ranges.** `figgy-geo`'s `PmTilesRanges` reads an archive the host fetches piece by piece (HTTP range requests in a browser): built from the first 16 KiB (`HEAD_BYTES`), it names the next range a tile needs (`request` answers `Fetch::Leaf` or `Fetch::Tile` with a `ByteRange`), takes it back (`supply_leaf`, `supply_tile`, `supply_metadata`) and serves held payloads without a copy as a `MapSource`; `release` drops a payload. `MapFrame::pending_tile_ids()` lists the visible tiles a frame found pending, each once, so a host fetches exactly those; `pending_tiles()` now counts a tile shown more than once (a repeated world) once.
  - **Map charts on a web page.** The web package (`figgy`) gains the `map` feature, off by default so a page that draws no maps carries none of their code (about 372 KB of wasm; build with `--features map` to turn it on): `FiggyPage.addMapArchive(id, source, options)` reads a PMTiles archive over byte ranges (`{ url }` or the host's `{ fetchRange }`), `addMapChart(id, canvas, archive, document, width, height)` adds a map chart on it, and `page.map(id)` returns its object: frames that fetch exactly the pending ranges, hover and pick with attributes, the camera, selection, decorations, pointer gestures, the annotation layer, the document and PNG export (`exportSvg` and `exportPdf` are refused with `unsupported_export`). The charts on one archive share its reader and its tiles on the GPU; a fetched payload is released once resident unless the archive keeps its tiles (`keepTiles`). New error codes `unknown_archive`, `in_use`, `map_archive`, `map_fetch` and `feature_disabled` (a map call on a build without the feature). `Renderer::map_chart_ref` reads a map chart's document without borrowing the renderer mutably. Guide: [WASM.md](crates/renderer/WASM.md#9-map-charts).
  - **Shaders.** Two highlight pipelines per sample count and three pick pipelines, created with the map's other pipelines; the decorations use the existing fullscreen textured pipeline, created by the first frame that draws one. Measurements in [`ci/shader-compilation.md`](ci/shader-compilation.md#map-interactions-699).

- **A Web Mercator axis scale for layers over a map** ([#699](https://github.com/shim9610/figgy/issues/699), phase 4, part 1). `AxisScale::WebMercator` (wire form `"WebMercator"`) draws a latitude in degrees at `atanh(sin φ)`, the map chart's y, so a scatter, line or any Cartesian series of latitudes lines up with map tiles. Additive: a new variant of the `#[non_exhaustive]` `AxisScale`, new `RuleKind`s (`WebMercatorAxisBounds`, `WebMercatorAxis`, `AxisUnitWebMercator`, `StreamedWebMercator`) and the constant `AxisScale::MERCATOR_MAX_LATITUDE`; no existing document changes.
  - *Where it applies.* A y axis of a Cartesian chart: `left_y`, `right_y`, an overlay's `y_axis`, a subplot's. Bounds lie within ±85.0511287798°. An x axis, a colourbar, a categorical axis, a unit, polar, ternary, 3D and parallel charts refuse it, and a streamed series on it is refused (rule 8).
  - *Precision.* The GPU places a value relative to the axis' first bound, with series for the sine and `atanh`, instead of an absolute f32 `atanh(sin φ)` that is off by pixels past zoom 11. From zoom 0 to 20 at latitudes up to 84.9°, upright and inverted, every point draws and picks within 0.001 px of its f64 position on lavapipe (`web_mercator_axis_places_points_at_every_zoom`). Ticks are linear in degrees; an auto fit pads in Mercator units.
  - *Shaders.* The scale lives in the full shader set (`probability.wgsl`), which a chart with a Web Mercator axis selects as a probability axis does. `prob_in_domain` takes the scale code. Measurements: [ci/shader-compilation.md](ci/shader-compilation.md#web-mercator-axis-699).
  - *Copies.* None: the scale reads the resident columns in place. The CPU computes two f64 scalars per axis (the bound and the Mercator span) into the existing transform uniform.

- **Linking a map and a chart** ([#699](https://github.com/shim9610/figgy/issues/699), phase 4, part 2; feature `map`). `Renderer::link_map(map, chart, layer, owner, aspect)` makes one Cartesian plot of a chart (base, overlay or subplot) and a map chart show the same place: with `LinkOwner::Map` the camera sets the plot's data area and longitude and Web Mercator latitude ranges, with `LinkOwner::Chart` the plot's ranges set the camera; afterwards the side edited since the last sync leads. With `aspect` a chart-owned link keeps map pixels square by rewriting the plot's y range; without it, the map is drawn stretched to the plot (strokes and points keep their widths). `Renderer::unlink_map` removes a link. New public items: `MapLinkId`, `LinkOwner`, `MapLinkError` and `MapError::Link`. Specified in [`crates/model/MAP.md`](crates/model/MAP.md#linking-a-map-and-a-chart).
  - *Linked export.* `MapChartMut::begin_export_rgba_linked` exports the map with its linked charts laid over it.
  - *Map annotations in data coordinates.* An annotation anchored by data on a map takes longitude and latitude in degrees.
  - *On a web page* (web `map` feature, part 3). `FiggyPage.linkMap(map, chart, { owner, layer, aspect })` returns a link (`FiggyMapLink`) for `unlinkMap`; the map must have the chart's document size. `page.map(id).exportPngLinked(scale)` exports the map with its linked charts over it. New error code `map_link`. Guide: [WASM.md](crates/renderer/WASM.md#linking-a-map-and-a-chart).
  - *Shaders.* No new module or pipeline: the map vertex stage scales tile positions by the stretch. Measurements: [ci/shader-compilation.md](ci/shader-compilation.md#map-link-stretch-699).
  - *Copies.* None per point. Each sync writes the follower's view (a few scalars) into its document; a linked export holds the map's image and each chart's image once while it composites them.

- **Column uploads and renderer creation are back near 0.17** ([#692](https://github.com/shim9610/figgy/issues/692)). Reported from an offscreen host on figgy-renderer 0.19.6 (Apple M4, Metal, one 5,000,000-point line): `add_hilo_column` took about 29 ms against 17 ms on 0.17.0, and the first `Renderer` about 26 ms against 6 ms. Both causes are in this branch too; the report's third, the ink mask drawn by every on-screen prepare, was already removed here by #569. No public item or serialized field changes.
  - *Column writes.* Every value went through `ColumnPairWriter`'s per-value path, which checked the range, branched on the lane layout, set the lane flag, updated the minimum, maximum and smallest positive value, measured the uniform step (#134) and copied 8 bytes into the mapped staging, one value at a time; a host's own `HiLoColumnSource`, which calls `write_pair` or `write_value` per value, paid all of it, and so did the built-in slice sources. `write_pair` and `write_value` now only store the pair and the value its statistics record into a block of 512 inside the writer; a full block, a write that does not continue the run of indices and the end of the write encode the block into the staging layout, copy it once, and fold the statistics and the lane check over it. The uniform step is no longer measured in uploads (next item). The built-in slice sources write whole blocks the same way. The bytes, statistics and refusals are the same in any write order (`per_value_writes_land_in_any_order_through_the_block`, `the_bulk_write_matches_the_per_value_write`). On lavapipe a host source of 5,000,000 values that calls `write_pair` per value now uploads in 43–57 ms against 59–127 ms on 0.19.7 and 40–64 ms on 0.17.0. The API is unchanged. Origin: the per-value checks of #317 (6c8f770f) and #134 (first released in figgy-renderer 0.19.0).
  - *Hexagonal lattice check on the GPU.* Only a hexagonal grid (#134) reads a uniform step, but every column upload measured it, x and y alike. The check now runs on the GPU when a hexagonal grid is prepared, and again after either coordinate column is replaced (the field's signature carries the columns' allocation epochs): one compute pass reads the two columns in the pool, writes the verdict into the field's params, which the hexagonal fill, pick and outline read, and copies the first two values of each column for the fit's overhang. A lattice that is not uniform now registers, draws and picks nothing, and the frames that prepare it report the new `RenderWarning::HexagonalCoordinatesNotUniform { series_id, role, column }` once the check has been read back (in the browser, `renderWarnings()` kind `HexagonalCoordinatesNotUniform`). Uploads of any other column pay nothing for it. New WGSL module `hex_lattice_check.wgsl` and one compute pipeline, created by the first hexagonal grid; measurements in [`ci/shader-compilation.md`](ci/shader-compilation.md#hexagonal-lattice-check-692). **Migration:** `register_chart`, `ChartMut::set_series` and column commits no longer fail with `RuleKind::HexagonalCoordinatesNotUniform` (the variant stays, unused); a host that relied on that refusal reads the render warning instead.
  - *Ink drawn around the cursor.* A pick that brings a mask up to date (`refresh_ink_masks`, #569) now draws it only inside a box around the window it reads (the cursor ± its reach, widened to at least 256 × 256 device pixels and kept inside the panel): every series pass and resolve pass is scissored to the box, and a later pick whose window lies in the box draws nothing. The pick warm-up still draws whole masks. Pick results are the same as with a whole mask (`a_pick_draws_its_ink_mask_only_around_its_window`, at 1x and 2x). This removes the fragment work outside the box; each series' vertices are still processed, so a vertex-bound adapter (SwiftShader, one line of 1 M samples) gains nothing. Measured on renderer 0.19.8, where lavapipe's first pick of a 2 M-sample line went from 1.79 s to 1.15 s. No WGSL, pipeline or bind group layout changes.
  - *Shader modules.* `Renderer` creation compiled all nine data modules (line, scatter, errorbar, bar, field and four vector modules). Each is now compiled when a pipeline first needs it; a full prewarm still compiles every one, and enabling picking compiles the four its kernels splice. No WGSL, pipeline descriptor or bind group layout changes, and the prewarm contract is unchanged. Measurements are in [`ci/shader-compilation.md`](ci/shader-compilation.md#data-modules-compile-on-first-use-692).
  - *Ink before the nearest compute.* A pick now draws its stale ink masks before the nearest-datum compute instead of after it: on Apple GPUs a large render pass that starts while earlier GPU work still runs takes the driver's second parameter buffer, whose first overflow in a process replays the pass in a few hundred partial renders (one 5 M-point line on an M4: ~400 ms, once per process). A host that picks with its GPU idle no longer pays it at the first pick. A pick whose reach or cursor is not finite, which reads no ink, draws none. Pick results are unchanged.

- **Series kinds as Cargo features, starting with Feynman diagrams** ([#620](https://github.com/shim9610/figgy/issues/620)). A host that never draws a series kind can leave it out of its build: none of the kind's layout, drawing, picking or shaders is compiled in.
  - **`feynman`** is the first such feature of `figgy-model`, `figgy-renderer` and `figgy`, on by default.
  - **Without the feature:**
    - The model keeps the Feynman types and their serialization, so every document still parses.
    - Validation refuses a Feynman series with the new `RuleKind::FeatureDisabled { feature: "feynman" }` (code `feature_disabled` in the browser), so it is never dropped silently.
    - `figgy.wasm` is 136 KB smaller.
  - **`energy_levels`** follows the same rules for energy-level diagrams. Without it the model's placement module (with `LevelHit` and `LevelLayout`) is not compiled, an energy-level series is refused by name, and `figgy.wasm` is 235 KB smaller.
  - **`monotonic`** follows the same rules for monotonic-x line charts (#271). Without it:
    - The model compiles only `MappingChange` and `MonotonicError` of its `monotonic` module (the renderer's errors name them). The sources, the M4 reduction and the envelope are not compiled.
    - The renderer has no monotonic chart: `register_monotonic_chart`, `MonotonicChart`, `MonotonicChartRef`, `MonotonicChartId`, `MonotonicChartDrawItem`, `MonotonicGroupRef`, `MonotonicRange`, `MonotonicSourceNeed`, `WindowedRenderer::draw_monotonic` and `ExportSource::Monotonic` are absent.
    - The browser wrapper has no `setMonotonicDocument` and none of the monotonic calls; `fitLayout` does not read its argument.
    - A monotonic line series is refused by name at validation and at registration.
    - The monotonic chart draws through the line pipeline, so no shader or pipeline follows this feature.
    - `figgy.wasm` is 394 KB smaller.
    - `egui_figure` keeps the feature: its plots are monotonic charts.
  - **`bar`** follows the same rules for the bar kinds: histograms, category bars, box plots (with their violins and points), range bars and range links. Without it:
    - Their preparation, drawing, picking, selection, axis fits, range-link routing and pipelines are not compiled, and a browser renderer no longer compiles the histogram pipelines in the background.
    - A series of any of these kinds is refused by name at validation, and the browser's `setCategoricalDocument` and `setBoxplotDocument` refuse with `feature_disabled`.
    - No public item is removed. The bar WGSL module stays: radar value labels share it, and it is split with the radial feature.
    - `figgy.wasm` is 358 KB smaller.
  - **`field`** follows the same rules for fields: heatmaps (hexbins included), contours with their labels, RGB images, and a field drawn as a 3D surface or floor contours. Without it:
    - Their preparation, drawing, picking, selection, streamed field draws and pipelines are not compiled, and a browser renderer no longer compiles the field, contour and contour-label pipelines in the background.
    - A field or RGB image series is refused by name at validation.
    - No public item is removed. The field WGSL stays in the binary for now: shader fragments are stored once and shared (#633), and their split by feature is a later step.
    - `figgy.wasm` is 174 KB smaller.
  - **`radial`** follows the same rules for the radial chart (pie, donut and sunburst) and radar series. Without it:
    - The renderer has no radial chart: `register_radial_chart`, `RadialChartId`, `RadialChartMut`, `RadialChartRef`, `RadialFrame`, `RadialPickTicket` and `RadialExportBackground` are absent. The model keeps `RadialChart` and its serialization, so every radial document parses, and `RadialError` stays as the renderer's errors name it.
    - The browser wrapper has no `FiggyRadialChart`, and `setRadarDocument` refuses with `feature_disabled`.
    - A radar series is refused by name at validation, and the radar value label pipelines are not created.
    - Polar charts stay: polar coordinates are part of the Cartesian chart. The radial and radar WGSL stays in the binary until the shader fragments are split by feature.
    - `figgy.wasm` is 610 KB smaller.
    - `egui_figure` keeps the feature: its `PieChart` and `RadarChart` draw through it.
  - **`three_d`** and **`molecule`** follow the same rules for 3D charts and, on them, molecule and cartoon series. `molecule` needs `three_d`.
    - Without `three_d`, `Config::validate_chart` refuses a chart with `view_3d` (`RuleKind::FeatureDisabled { feature: "three_d" }`, field `view_3d`), and `Config::view_3d` is `None`. So the 3D panel, surfaces, 3D points and lines, the box, the camera, depth cue, outlines and ambient occlusion are not compiled. The model keeps `View3d` and its serialization, so every 3D document parses.
    - Without `molecule`, a molecule or cartoon series is refused by name, and `DataRenderType::molecule` and `cartoon` are `None`.
    - No public item is removed. The 3D, molecule and cartoon WGSL stays in the binary until the shader fragments are split by feature.
    - `figgy.wasm` is 107 KB smaller without `molecule`, and 224 KB smaller without both.
    - `egui_figure` keeps both: its `Plot3D` draws through them.
  - **`vector`** follows the same rules for vector fields (point and grid quivers) and streamlines. Without it, these series are refused by name, `DataRenderType::streamlines` is `None`, and the vector preparation, arrows, arrowheads along streamlines and their pipelines are not compiled. No public item is removed, and the vector WGSL stays in the binary until the shader fragments are split by feature. `figgy.wasm` is 56 KB smaller.
  - **`errorbar`** follows the same rules for error bars on xy series. Without it, a series with `errors` is refused by name, and the error bar preparation, picks and the precise and colour-mapped error bar pipelines are not compiled. Stems and the error bar extent engine, which range links and polar bars also use, stay. `figgy.wasm` is 25 KB smaller.
  - **`parallel`** follows the same rules for parallel coordinates charts. Without it, a chart with parallel axes (`Coordinates::Parallel`) and a parallel series are refused by name, `Config::parallel` and `DataRenderType::parallel` answer `None`, and the parallel row and picked-row pipelines are not compiled. The parallel data pick kernel is never dispatched. `figgy.wasm` is 71 KB smaller.
  - **`ternary`** follows the same rules for ternary charts. Without it, a ternary chart (`Coordinates::Ternary`) and a ternary series are refused by name, `Config::ternary` and `DataRenderType::ternary_c_column` answer `None`, and the ternary pipelines are neither prepared nor prewarmed. `figgy.wasm` is 40 KB smaller.
  - **`streaming`** (renderer and `figgy` only) gates streamed sources and streaming charts. Existing streaming support is unchanged with the feature on (rule 8). Without it, `configure_streaming`, `register_streamed_columns`, `replace_streamed_columns` and `demote_resident_columns_to_streamed` are refused by name (`FiggyError::InvalidConfig` with `RuleKind::FeatureDisabled { feature: "streaming" }`), so no stream runtime or streamed source ever exists and every streaming draw, pick, selection, export and replay path is compiled out. The public streaming types and calls stay, so a host compiles either way. `figgy.wasm` is 768 KB smaller.
  - Lines are not split out: a trial left the binary within a few KB of its size either way, because line drawing lives in the layer code every series kind shares.
  - The other series kinds follow one feature per change.

- **Each WGSL fragment is stored once in the binary** ([#620](https://github.com/shim9610/figgy/issues/620)). `wgsl_module!` built every assembled shader module as its own `concat!` string, so the binary held a shared fragment once per module that spliced it: about 15.5 MB of WGSL text in `figgy.wasm` from 0.92 MB of sources (`projection.wgsl` about 200 times). A module now keeps its ordered fragment list, one `static` table holds each fragment's text once, and the module's source is joined with one newline when its shader module is created, which already happens once per module, lazily. The joined text is byte-identical to the `concat!` form, so shader modules, pipelines, the browser prewarm contract, draws and picks are unchanged.
  - **Size.** `figgy.wasm` (release, before wasm-bindgen and wasm-opt): 36.23 MB → 18.74 MB raw, 10.97 MB → 6.05 MB with gzip -9. The code section is unchanged.
  - **Cost.** Joining all 82 modules takes 0.5–2.5 ms in all (natively, release), the largest (287 KB) about 0.15 ms; first frames, later frames and first picks on lavapipe and Chromium with SwiftShader stay within run-to-run spread: [ci/shader-compilation.md](ci/shader-compilation.md#wgsl-fragments-stored-once-620).
  - No public item changes; `shader_assembly::Assembled` (behind `test-internals`) has `source()` instead of the `source` field.

- **A candle's wick takes its bar's colour** ([#688](https://github.com/shim9610/figgy/issues/688)), as in renderer 0.19.7 below. The prewarm contract is regenerated on this branch; measurements: [ci/shader-compilation.md](ci/shader-compilation.md#on-integration020).

- **egui_figure blind usability test fixes** ([#686](https://github.com/shim9610/figgy/issues/686)). A tester with only the README, the rustdoc and the examples found: a `PolarPlot` zoom set the angle ticks back to automatic (0, 50, …, 350, with 350 over 0), since every view write resets the axis spacing and only the fit wrote it again; the spacing is now written after each polar view write. A polar plot's pointer readout names `angle` and `radius`, and a 3D plot shows no screen x/y readout. A 3D wheel zoom in from the first fit moved no pixel (the box is never drawn larger than that fit) yet reported `view_changed`; it is no longer a move. The `gallery` example keeps each cell at least 300 × 300 pt and scrolls on screens shorter than its 1760 pt window. The docs state the sizes radial and 3D widgets need and the pie's 160 × 160 pt minimum, the 3D zoom limit and the scroll cost, add an egui_plot porting table and the dependencies an example copied into an app needs, describe the crate as egui_plot-style instead of "the egui_plot API", and drop internal review codes from the rustdoc.

- **egui_figure second blind test fixes** ([#686](https://github.com/shim9610/figgy/issues/686)). A plot refused part of its data kept the columns uploaded before the refusal on the GPU, so other plots were refused too: a plot being created now removes them, and a shown plot frees them with itself. The default chrome (text, lines, margins) of a plot without a host style is sized for the display's `pixels_per_point`, as a styled plot's is, and is resized when the plot moves to a display of another scale. A plot shown short and then given room takes its fitted margins back, also when it was created short. A second widget shown with the same id in one frame draws nothing and reports the new `Error::DuplicateId`; the first draws. Without a host style, box outlines, medians and whiskers, histogram bar borders and single-coloured contour lines take the visuals' text ink instead of the renderer's dark default. A `MonotonicPlot` registered afresh (its style removed, or a new display scale) is read from its new chart in the same frame (it reported an unknown chart id). `Color`, `ColumnRangeWriteError`, `MonotonicElement` and `MonotonicRun`, which public signatures name, are re-exported.

## crates.io patch — renderer 0.19.8 / model 0.13.4 / figgy 0.16.1

- **An edit no longer draws the data twice; column uploads and renderer creation are back near 0.17** ([#692](https://github.com/shim9610/figgy/issues/692)). Reported from an offscreen host (the Python wrapper's `render_rgba`, Apple M4, Metal): with one 5,000,000-point line, a redraw after an axis or colour edit took 113 ms on 0.19.6 against 62 ms on 0.17.0, the first draw 788 ms against 386 ms, `add_hilo_column` about 29 ms against 17 ms and the first `Renderer` about 26 ms against 6 ms. Three causes, each fixed without a public item or serialized field change:
  - *Ink masks.* The on-screen prepare (`prepare_registered`, `prepare_monotonic`, the mixed prepare) drew every series of a changed panel a second time for the pick's ink mask (#381), whether or not the host ever picked. It now keeps the mask's new key, owners and texture and the frame's prepared series as a pending draw (shared GPU handles, no copied value), and the first pick that reads the mask draws it. Pick results are unchanged. The first pick after a display change now pays for the draw (Apple M4, one 5 M-point line: 5 → 48 ms; four lines: 8 → 167 ms); later picks are unchanged. A pending draw whose pool was laid out again or whose target pipelines were rebuilt before the pick is dropped, and that panel reports no ink until the next on-screen prepare. The pending draw holds the view's transform uniform, so a host may drop the view between the prepare and the pick. The pick submits the ink passes before its nearest-datum compute: on Apple GPUs a large render pass that starts while earlier GPU work still runs takes the driver's second parameter buffer, whose first overflow in a process replays the pass in a few hundred partial renders (one 5 M-point line on an M4: ~400 ms, once per process). A host that picks while its GPU is idle no longer pays it at the first pick (figgyplot repro with the GPU idle at the pick: first pick 470 → 150 ms); a host that picks while its own frame still renders pays it once, as 0.19.7 paid it in the first draw. Origin: ce7e7ca4 (#381, first released in figgy-renderer 0.19.0).
  - *Ink drawn around the cursor.* The pick that draws a mask now draws it only inside a box around the window it reads (the cursor ± its reach, widened to at least 256 × 256 device pixels and kept inside the panel): every series pass and resolve pass is scissored to the box, and a later pick whose window lies in the box draws nothing. Pick results are the same as with a whole mask (`a_pick_draws_its_ink_mask_only_around_its_window`, at 1x and 2x). This removes the fragment work outside the box; each series' vertices are still processed. lavapipe, one line of 2,000,000 samples (`examples/registered_bench.rs`, median of three): first pick 1.79 s → 1.15 s. Chromium with SwiftShader, one line of 1,000,000 samples: first pick 33.1 s → 33.6 s, unchanged, because that pass is bound by its vertex work there. No WGSL, pipeline or bind group layout changes.
  - *Column writes.* Every value went through `ColumnPairWriter`'s per-value path, which checked the range, branched on the lane layout, set the lane flag, updated the minimum, maximum and smallest positive value, measured the uniform step (#134) and copied 8 bytes into the mapped staging, one value at a time; a host's own `HiLoColumnSource`, which calls `write_pair` or `write_value` per value, paid all of it, and so did the built-in slice sources. `write_pair` and `write_value` now only store the pair and the value its statistics record into a block of 512 inside the writer; a full block, a write that does not continue the run of indices and the end of the write encode the block into the staging layout, copy it once, and fold the statistics, the uniform step and the lane check over it; the uniform step checks a block in one loop with no branch per value, so a uniform x column (a `linspace`) pays a subtraction and a comparison per value. The built-in slice sources write whole blocks the same way. The bytes, statistics, uniform step and refusals are the same in any write order (`per_value_writes_land_in_any_order_through_the_block`, `the_bulk_write_matches_the_per_value_write`, `a_uniform_step_run_matches_the_values_one_by_one`). On lavapipe a host source of 5,000,000 values that calls `write_pair` per value now uploads in 43–57 ms against 59–127 ms on 0.19.7 and 40–64 ms on 0.17.0. The API is unchanged. Origin: the per-value checks of #317 (6c8f770f) and #134 (first released in figgy-renderer 0.19.0).
  - *Shader modules.* `Renderer` creation compiled all nine data modules (line, scatter, errorbar, bar, field and four vector modules). Each is now compiled when a pipeline first needs it; a full prewarm still compiles every one, and enabling picking compiles the four its kernels splice. No WGSL, pipeline descriptor or bind group layout changes, and the prewarm contract is unchanged. Measurements are in [`ci/shader-compilation.md`](ci/shader-compilation.md#data-modules-compile-on-first-use-692).
  - Apple M4 (Metal), `examples/registered_bench.rs` (new: the offscreen host's calls timed one by one), 5 M points, before → after: redraw after an axis edit 84 → 46 ms, after a colour edit 83 → 46 ms, first draw 50 → 28 ms, `add_hilo_column` 27 → 13 ms, `Renderer::try_new` 25 → 0.5 ms, enabling picking 2.4 → 20 ms, an unchanged redraw 19.5 ms both.
- No public item or serialized field changes; `figgy-model` is unchanged. `egui_figure` and `figgy` pin `=0.19.8`.

## egui_figure 0.1.0 (renderer 0.19.7)

- **egui_figure: figgy charts as egui widgets** ([#566](https://github.com/shim9610/figgy/issues/566)). A new crate, `egui_figure` 0.1.0 (`crates/egui`; the package name is provisional), embeds `figgy-renderer` 0.19.7 (pinned `=0.19.7`) in egui apps that draw with egui-wgpu 0.38 (wgpu 30), in egui_plot's builder style: `Plot::new(id).show(ui, |plot_ui| plot_ui.line(Line::new(name, xs, ys)))` returns a `PlotResponse`, and each plot's state lives in egui's memory under its id. Native only (on wasm32 the library is empty); Rust 1.99. No `Config`, `SeriesConfig`, chart id, column id or renderer handle is public, and `figgy-renderer` gains no dependency. Guide: [crates/egui/README.md](crates/egui/README.md).
  - **Widgets.** `Plot` draws `Line` (with an area `fill`), `Points` (with x and y error bars), `BarChart`, `Histogram` (host-binned), `Heatmap`, `BoxPlot` (host summaries), `Candles` (OHLC) and `Band` over any `ColumnSource`; `PolarPlot` (polar lines, points, roses and annular heatmaps), `RadarChart` (`RadarPolygon`s over named categories), `PieChart` (pie, donut and sunburst `Slice`s, drawn in egui's own pass) and `Plot3D` (`Surface` heightmaps with floor contours and wireframes, `Line3D` and `Points3D`, with an orbiting camera and perspective or orthographic projection). Data is uploaded to the GPU on first use and again only when an item's `revision` or length changes. `Candles` narrower than about 3 px are summarised into power-of-two periods (`Candles::summarize(false)` turns it off).
  - **Live plots.** `MonotonicPlot` draws monotonic-x lines from the host's lent `MonotonicSource` (`MonotonicGroup`, appended samples merged per revision) at display resolution and keeps no samples. It follows the newest samples as a state of its own (`PlotResponse::following`, `MonotonicPlot::set_following`), and its x navigation stays inside the lent source. `MonotonicBuffer` is a host-owned ring that drops the oldest samples past `retain(max_samples)`; `push` returns `Error::ChannelCount` for a chunk whose channel count is not the buffer's.
  - **Interaction.** egui_plot's navigation (drag and scroll pan, zoom, box zoom, double-click reset, legend hide/show, linked axes and cursors, hover readout) and figgy's (hover and click picks, arrow-key `step_selection`, the picked highlight). Input is configurable: `DragAction` per button, a toolbox, per-axis zoom, drag and scroll, `ZoomModifiers`, and an `InputPolicy` of what a parent such as a `ScrollArea` sees; `PlotResponse::interaction` reports what the widget did. The typesetting (title, legend, axes, tick labels, colour bar, plot area, slice labels) is locked by default; `.edit_decorations(true)` makes it draggable. `.auto_fit(AutoFit::{Grow, Always, Once})` sets when a plot fits again. `.hover(bool)` and `.select(bool)` turn the hover pick and the data selection off (with both off a widget asks no pick; renderer 0.19.7 still draws its pick ink in the prepare). `PolarPlot` and `RadarChart` take `.angle_labels(AngleLabels::{Auto, Hidden, Every(k)})`.
  - **Styles and export.** `FiggyStyle` follows `egui::Visuals` or one of figgy's theme families; PNG export at 1x and 2x. A plot or pie scrolled partly out of a `ScrollArea` or of the window is cut and keeps its place.
  - **Limits.** A context holds what the device's `max_storage_buffer_binding_size` allows (8 bytes per value; 16.7M values under eframe's default limits); past it the upload fails and `PlotResponse::error` says so. `raise_data_limits` raises the two limits to the adapter's for eframe's `WgpuSetupCreateNew::device_descriptor`, and `FiggyContext::capacity` reports how many values the device lets a context hold and how many it holds. A refused upload reports `Error::UploadRefused`, drawn in the plot's rectangle (`.show_errors(false)` turns the drawing off), and is not tried again until an item's revision or length changes.
  - **Item ids.** Items take `.id(..)`, as egui_plot's do: a renamed item keeps its columns and same-named items are told apart. Linked plots keep fitting their own data after a fit elsewhere in their group.
  - **Not in this release.** Annotations (`Text`, `Note`, `HLine`, `VLine`, `Span`, `Arrows`) return once the renderer's annotation path is reworked ([#603](https://github.com/shim9610/figgy/issues/603)). The 3D publication look (`Plot3D::publication`) needs a later renderer and is not in this release. A `MonotonicPlot` draws one group: groups share the x axis, which this renderer moves for one group at a time, so a second group is not drawn and the plot reports `Error::SeveralLiveGroups`; show series sampled at other rates or starts in separate plots ([#618](https://github.com/shim9610/figgy/issues/618)). A plot inside a `ScrollArea` is laid out and its grid and labels rastered again on each scrolled frame; preparing it once and moving it is planned ([#586](https://github.com/shim9610/figgy/issues/586)).
  - **Ids and errors.** A widget's id is resolved in the parent `Ui`'s id scope (`ui.make_persistent_id`), or set with `.id(egui::Id)`; `PlotResponse::id` reads it back. `Error` is the crate's own: `Renderer`, `Fit` and `Style` wrap an opaque `RendererError` whose source is the renderer's error. `export_png` on a live plot's id is `Error::ExportNeedsSources` (`MonotonicPlot::export_png` takes the sources).
  - **GPU residency.** Plots not shown keep their GPU data; when an upload would not fit, the plots and pies not shown this frame are freed, least recently shown first, and the upload tried again. `.keep_alive(true)` exempts a plot, `FiggyContext::clear_unused()` frees every plot not shown, and a freed plot keeps its egui state and selection and reports `PlotResponse::reloaded` when it uploads again. An item that goes frees its columns. `FiggyContext::forget(ctx, id)` also clears the plot's egui memory.
  - **Review fixes.** An independent review before the release found, and this release fixes: data, summaries and selections following an item's index instead of the item (a live line's series id is `group/line`); a legend click after an empty item; a fit every frame for a changing title; a stale hover; a box zoom on a following live plot; repeated full reductions for several buffer pushes per frame; resets not reaching linked plots; a host radius label angle ignored after the first frame; the colour bar and highlight not scaling with the display; a pie too small to lay out reporting nothing; a gesture stuck after a release while hidden; a colour bar outliving its items; a refused upload never retried after room was freed.
  - **Blind usability test fixes** ([#686](https://github.com/shim9610/figgy/issues/686)). A tester with only the README, the rustdoc and the examples found: a `PolarPlot` zoom set the angle ticks back to automatic (0, 50, …, 350, with 350 over 0), since every view write resets the axis spacing and only the fit wrote it again; the spacing is now written after each polar view write. A polar plot's pointer readout names `angle` and `radius`, and a 3D plot shows no screen x/y readout. A 3D wheel zoom in from the first fit moved no pixel (the box is never drawn larger than that fit) yet reported `view_changed`; it is no longer a move. The `gallery` example keeps each cell at least 300 × 300 pt and scrolls on screens shorter than its 1760 pt window. The docs state the sizes radial and 3D widgets need and the pie's 160 × 160 pt minimum, the 3D zoom limit and the scroll cost, add an egui_plot porting table and the dependencies an example copied into an app needs, describe the crate as egui_plot-style instead of "the egui_plot API", and drop internal review codes from the rustdoc.
  - **Second blind test fixes** ([#686](https://github.com/shim9610/figgy/issues/686)). A plot refused part of its data kept the columns uploaded before the refusal on the GPU, so other plots were refused too: a plot being created now removes them, and a shown plot frees them with itself. The default chrome (text, lines, margins) of a plot without a host style is sized for the display's `pixels_per_point`, as a styled plot's is, and is resized when the plot moves to a display of another scale. A plot shown short and then given room takes its fitted margins back, also when it was created short. A second widget shown with the same id in one frame draws nothing and reports the new `Error::DuplicateId`; the first draws. Without a host style, box outlines, medians and whiskers, histogram bar borders and single-coloured contour lines take the visuals' text ink instead of the renderer's dark default. A `MonotonicPlot` registered afresh (its style removed, or a new display scale) is read from its new chart in the same frame (it reported an unknown chart id). `Color`, `ColumnRangeWriteError`, `MonotonicElement` and `MonotonicRun`, which public signatures name, are re-exported.
  - **Examples.** `gallery`, `live_dashboard`, `custom_input`, `monotonic_bench` and `realtime_bench` in the crate, and `egui_embed` in `examples/egui`.

## crates.io patch — renderer 0.19.7 / model 0.13.4 / figgy 0.16.1

- **A candle's wick takes its bar's colour** ([#688](https://github.com/shim9610/figgy/issues/688)). A range bar series with whiskers and no whisker colour (`RangeWhiskers::color` `None`) drew every whisker in the series colour, whatever the bar's own fill, so under `RangeColor::Direction` a falling candle had the rising colour's wick; `RangeWhiskers::new` already promised "the bar's colour". Such a whisker now takes its bar's fill: the up, down or total colour under `Direction`, the state's or row's colour under `State` and `ByRow`, the series colour under `Single`. An explicit whisker colour draws as before, and `Single` series draw the same bytes. The range bar vertex entry reads the bar's fill once for the body and the whisker; the prewarm contract is regenerated. Measurements are in [`ci/shader-compilation.md`](ci/shader-compilation.md#candle-wicks-take-their-bars-fill-688). Origin: the whisker slot written as `color.unwrap_or(series colour)`, d53602e1 (first released in figgy-renderer 0.19.0). No public item or serialized field changes; `figgy-model` 0.13.4 changes only the docs of `RangeWhiskers::color`, `RangeBarSeries::color` and `SeriesConfig::whiskers`. The candlestick gallery image is regenerated. `egui_figure` pins `=0.19.7`.

## crates.io patch — renderer 0.19.6 / model 0.13.3 / figgy 0.16.1

- **Value labels compile only their own label kind** ([#626](https://github.com/shim9610/figgy/issues/626)). The value label entries of the bar module branched on the series' label kind at run time, so every value label pipeline and pick kernel compiled the placements of bars, boxes, radar and range bars: in the full set the vertex entry inlined the projection 12 times. On CPU drivers this made the first frame and the first pick with value labels slow; on WARP the first labelled radar frame waited 8.8 s in its submission, and egui_kittest's 10 s frame wait was exceeded (#622). Each label kind now has its own vertex, selection box and pick entry, its own render pipelines and its own pick kernel, created when a chart first draws or picks that kind. Draws and picks are byte-identical to before (tests compare them with the replaced entries). A radar chart with labels: first frame 5.18 → 2.47 s on lavapipe and 13.15 → 6.03 s in Chromium on SwiftShader, first pick 3.37 → 1.46 s on lavapipe ([`ci/shader-compilation.md`](ci/shader-compilation.md#value-labels-per-label-kind-626)). The browser prewarm stages and pipeline labels of value labels name their kind (for example `radar value labels`, `figgy radar value label pipeline`), and the value label pick kernel labels likewise.

- **A crowded categorical axis measures and draws less after a data change** ([#589](https://github.com/shim9610/figgy/issues/589)). Each category label is measured once per placement pass (its row search, placement and resting box read the same extents), a plain label placed outside the canvas is not drawn, and a polar chart finds the angle ticks on an earlier spoke by binary search and walks its angle labels once for all the radius labels, instead of once per label and move. The images are byte-identical. On lavapipe a frame of 10,000 changing bars takes 521 ms, from 641 ms; a rose of 256 bars 38 ms, from 48 ms; of 3,600 bars 219 ms, from 1,518 ms. Grid lines and tick marks are still stroked one per category.

- **A column upsert costs what it writes** ([#588](https://github.com/shim9610/figgy/issues/588)). `Renderer::upsert_column` (and the hi/lo and chunked forms) copied the pool's slot table and allocation epoch table on every call to be able to roll back, so replacing each of a heatmap's `W` columns cost `O(W²)` per frame. An upsert that fits a free region now edits the tables in place and keeps only the entry it replaces; a dropped guard still leaves the pool exactly as it was. An upsert that has to compact the pool moves every column and keeps its snapshot. On lavapipe a heatmap rewritten every frame uploads in 37 / 172 / 408 ms at 256² / 1024² / 2048², from 48 / 457 / 1,707 ms; what remains is one staging buffer, encoder and `queue.submit` per call.
  - **Migration.** `ColumnSlot::generation` is removed: the pool's generation has one owner. Read `ColumnPool::generation()`, or `ColumnPool::handle_for(id)` and `ColumnHandle::generation()`; the value is the one the field held. A `ColumnSlot { .. }` literal drops the field.

- **The pick ink mask is drawn on demand** ([#569](https://github.com/shim9610/figgy/issues/569)). The on-screen prepare of a registered or monotonic chart no longer draws its panels' ink masks ([#381](https://github.com/shim9610/figgy/issues/381)): a frame nothing picks draws none. The pick that reads them (`ChartMut::pick`, `ChartMut::pick_data`, the monotonic chart's `pick` and `pick_data`, and through them the wrapper's and `egui_figure`'s hover and click) first draws each panel whose data layer changed since its mask was drawn, and `prepare_picking` does the same ahead of the first pick once the chart has been shown. The first pick after a change pays for the mask; a pick or hover of an unchanged chart draws nothing, as before. No pipeline, bind group layout or shader changed.
  - **What a pick reads.** The ink of the chart as it stands, at its display placement. After a frame has shown the chart's last change, the answer is the same as before. A pick made after a change and before the next frame (a host that uploads, picks and then prepares) now tests the frame about to be drawn, with the nearest datum from the same data; before, it tested the previous frame's mask. A pick before the chart's first on-screen prepare is still refused with `FiggyError::NotPrepared`. A ticket answers from the read submitted when the pick was made.
  - **How.** The pick prepares the chart with the code the on-screen prepare runs, into a renderer-owned view that holds only the panels' transform uniforms, and draws no resident display. Staleness is two generation checks: each mask's `ResidentDisplayKey`, and a per-chart stamp (the chart's revisions, the pool's allocation epoch counter and layout generation, the pipeline and font generations) that skips the preparation while nothing moved. Details: [ARCHITECTURE.md](crates/renderer/ARCHITECTURE.md#pick-hit-the-ink-mask).
  - **Tests.** `tests/pick_ink_on_demand.rs`: a counter (`test-internals`) shows no mask across changed frames with no pick and one per changed panel at the first pick; picks right after a data change, a series edit and a resize, during a sliding monotonic append, on overlays, subplots and a 3D panel; a frame prepared before a pick paints after it. The existing pick tests pass unchanged, except that `the_last_of_many_series_owns_the_ink` now also times the first pick.
  - **Measurements.** On lavapipe (1280×720, release, `egui_figure` benchmarks): a 10k scatter rewritten every frame takes 42–46 ms per frame with no pointer, against 66–74 ms before, and the same as before (67–73 against 65–73 ms) with a pointer moving every frame, where each hover pick draws the mask. A sliding 1M monotonic plot takes 64 against 69 ms with no pointer and 105 against 109 ms with a moving pointer. The figure's GPU memory with no pick is 25.8 MiB against 29.1 MiB: the mask is not allocated.

- **An empty annotation layer keeps its stamp** ([#569](https://github.com/shim9610/figgy/issues/569)). `ChartViewLayerStamps::annotations` now advances only when a refresh writes or drops an annotation texture. Before, it advanced on every grid and decoration refresh, so a slide of a monotonic chart with no annotations counted a write that never happened. The images are unchanged. A host that counted on the stamp advancing with every axis refresh should read `grid` or `decoration` instead. On lavapipe, a sliding monotonic plot's CPU raster of the grid and decoration is about 5 ms of a 60 ms frame at 1M samples. A dirty-region re-raster was measured and not adopted, because it was slower: [#569](https://github.com/shim9610/figgy/issues/569#issuecomment-7485231840).

- **egui_figure: figgy charts as egui widgets** ([#566](https://github.com/shim9610/figgy/issues/566)). A new crate, `egui_figure` 0.1.0 (`crates/egui`, unreleased; the package name is provisional), embeds the renderer in egui apps that draw with egui-wgpu 0.38 (wgpu 30), used as egui_plot's plots are: `Plot::new(id).show(ui, |plot_ui| plot_ui.line(Line::new(name, xs, ys)))` returns a `PlotResponse`, and each plot's state lives in egui's memory under its id. `Plot` draws `Line` (with an area `fill`), `Points` (with x and y error bars), `BarChart`, `Histogram` (host-binned), `Heatmap`, `BoxPlot` (host summaries), `Candles` (OHLC) and `Band` items over any `ColumnSource`; `PolarPlot` (polar lines, points, roses and annular heatmaps), `RadarChart` (`RadarPolygon`s over named categories) `PieChart` (pie, donut and sunburst `Slice`s on the radial chart) and `Plot3D` (`Surface` heightmaps with floor contours and wireframes, `Line3D` and `Points3D`, with an orbiting camera, perspective or orthographic projection and figgy's publication look) draw with every interaction their chart family supports, uploaded to the GPU pool on first use and again only when an item's `revision` or length changes; `MonotonicPlot` draws live monotonic-x lines from the host's lent `MonotonicSource` (`MonotonicGroup`, with `appended` samples merged per revision). Plots offer egui_plot's navigation (drag and scroll pan, zoom, box zoom, double-click reset, legend hide/show, linked axes and cursors, hover readout) and figgy's interactions (hover and click picks, arrow-key `step_selection`, the picked highlight, and decoration drags behind `.edit_decorations(true)`), export PNG at 1x and 2x, and follow `egui::Visuals` through `FiggyStyle` or one of figgy's theme families. No `Config`, `SeriesConfig`, chart id, column id or renderer handle is public. The crate is native only; the renderer gains no dependency. `examples/egui` moves to egui 0.38 and `egui_embed` onto the crate; new `gallery`, `live_dashboard` and `monotonic_bench` examples show the items in an eframe window, a live dashboard, and `MonotonicPlot` beside egui_plot at 1M to 100M samples (results in the crate README). `PieChart` draws in egui's own pass, placed in its rectangle with `RadialFrame::draw_to` ([#572](https://github.com/shim9610/figgy/issues/572)), and keeps no texture; every widget passes egui's clip rectangle and its signed place to the renderer ([#581](https://github.com/shim9610/figgy/issues/581)), so a plot or pie scrolled partly out of a `ScrollArea` or of the window is cut and keeps its place; a plot with box plots fits through the whole-chart fit ([#570](https://github.com/shim9610/figgy/issues/570)); the gallery's 3D plots take the renderer's label thinning ([#576](https://github.com/shim9610/figgy/issues/576)). A live `MonotonicPlot` follows its newest samples as a state of its own: a zoom or pan of y never stops it, a zoom of x keeps the right edge on the newest sample, a pan back pauses it, and it resumes when panned forward to the newest sample, on a double click or through `MonotonicPlot::set_following`; `PlotResponse::following` and `selected_in_view` report the state. A data revision that stays inside the bounds shown asks for no fit and draws no grid or decoration: `.auto_fit(AutoFit::{Grow, Always, Once})` sets when a plot asks the renderer to fit again (default `Grow`, only when the data leaves the bounds), bounds the host fixed on both axes are never fitted, a `Heatmap` is fitted tight to its cells' outer edges,. The typesetting is locked by default: the title, legend, axes, tick labels, colour bar, plot area and slice labels take no pointer, and a drag that starts on one pans as a drag on the plot does; `.edit_decorations(true)` on any plot widget makes them selectable and draggable. A live plot's x navigation stays inside the source the host lends: a zoom out stops at the retained history and a pan back at its oldest sample; a following live plot no longer reduces its whole visible range again on every append (the follow rewrote its bounds by a rounding error each frame); `MonotonicBuffer` is a host-owned ring of samples that drops the oldest past `retain(max_samples)` in place and is lent with `MonotonicGroup::from_buffer`, which merges each push as an append; `live_dashboard`, the gallery's live plot and `monotonic_bench --demo` keep 100 million samples per channel in one, filled in chunks while drawn. Zoom, drag and scroll can be limited per axis (`allow_zoom([true, false])`; a `bool` still sets both), a zoom over an axis's tick labels moves only that axis, Ctrl + Shift and Ctrl + Alt zoom only x and only y, and `.toolbox(true)` adds a Pan / Box / X / Y / Fit row that decides what a primary drag does. `Candles` takes the host's `&[f64]` slices and, when candles would draw narrower than about 3 px, summarises them in the widget into power-of-two periods (first open, max high, min low, last close) and uploads only the summary; picks of a summary candle report `DataIndex::Range`, and `Candles::summarize(false)` turns it off. Input is configurable ([#596](https://github.com/shim9610/figgy/issues/596)): `DragAction` per button (`.primary_drag`, `.secondary_drag`; `allow_boxed_zoom` is an alias), the tool set from code (`set_primary_drag`, `PlotResponse::primary_drag`) shared with the toolbox, per-widget `ZoomModifiers`, and an `InputPolicy` of `Propagation` per input kind (scroll, zoom, each drag, click, double click, keys) that decides what a parent such as a `ScrollArea` sees; `PlotResponse::interaction` reports what the widget did each frame. A drag on an axis's tick labels zooms that axis, as in egui_plot (`allow_axis_zoom_drag`); a zoom on the widget's own modifiers no longer pans with egui's smoothed remainder of the wheel; the toolbox's tools have tooltips; `DragAction::ScaleX` and `ScaleY` scale one axis continuously while a drag moves (toolbox Sx and Sy). A drag on an axis's tick labels zooms only where that axis may zoom (`allow_zoom` and `allow_axis_zoom_drag`); elsewhere it is a drag on the plot, and a secondary drag there is the secondary action. A Ctrl + scroll over the tick labels keeps its axis for the whole gesture, so a layout that grows the plot under the pointer mid-zoom (a bar chart thinning its category labels) no longer zooms both axes. A double click returns a bar chart's categorical axis to every category, and a candle plot to its data (the whole-chart fit now takes range bars, as `Chart::auto_fit_layer_union` does). A forward pan of a following live plot is dropped without reporting a move or taking the scroll. A 3D plot reports its orbit and camera zoom in `PlotResponse::interaction`, and a scroll no longer orbits its camera. `realtime_bench --demo` summarises its candles as the widget does by default (`--no-summary` draws every one); the gallery's candle panel draws 20,000 candles, summarised at its size. A paused live plot keeps the x range the user's zoom and pan set while the host drops the samples under it: a zoom stays anchored at the pointer instead of jumping into the retained history (a move may not reach further past the history than the window already does). Two live plots in one context no longer collide: each plot's envelope columns are named under its id. The examples' noise is murmur3's 32-bit finaliser (the live demo's weak hash drew a regular zigzag at sample level), and `monotonic_bench --demo --pattern ruler` draws a verification pattern checked column by column in `tests/ruler.rs`. A live plot fits its layout to the tick labels of a zoom or pan, as a general plot does, so deeper zooms' wider y labels are not cut; the hover pick is asked again when the view moves under a still pointer, so the tooltip names the sample now under it. Annotations (`Text`, `Note`, `HLine`, `VLine`, `Span`, `Arrows`) are not part of the crate's first release: the renderer's annotation layer is redrawn at the plot's full size on every pan or zoom, which stutters at large sizes, and annotations return once that path is reworked ([#603](https://github.com/shim9610/figgy/issues/603)); `PlotResponse::selected_annotation` goes with them, and the gallery's "Lines and areas" panel draws none. Stateful random sequences, edge data and lifecycle cases (`crates/egui/tests/stress.rs`) found and fixed these: an item with no rows draws nothing instead of failing the plot, and the items after it keep their series ids; a selection the data no longer has (a point past shrunk rows, a cell past a smaller grid, an item emptied) ends; one point or equal values are fitted around their value instead of leaving the axes at 0..1; candles replaced by a much shorter series are summarised at the scale of their own span, not the old view's; a live group whose every line the legend hid is left out of the renderer calls until a line returns, instead of failing each one; a `MonotonicBuffer` that replaces the one a group lent is reduced from scratch even at a revision the old one had (each buffer has an issued number), and a selection on its lines ends; a following live window that a one-sample restart left off the newest sample is placed back on it at the next append, and a move that resumes the follow keeps the right edge on the newest sample. A plot or pie id shown twice in one frame shows egui's id-clash warning in both places (the two would otherwise share one chart, silently), and `MonotonicBuffer::push` returns `Error::ChannelCount` for a chunk whose channel count is not the buffer's, instead of dropping it. Every widget takes `.hover(bool)` and `.select(bool)` (with both off it never asks a pick) and `.show_errors(bool)` (a frame's error drawn in its rectangle in egui's error colour); a refused upload reports `Error::UploadRefused` and is not tried again until an item's revision or length changes; `raise_data_limits` raises a device's two data limits to the adapter's for eframe's `WgpuSetupCreateNew::device_descriptor`, and `FiggyContext::capacity` reports how many values the device lets a context hold and how many it holds; `PolarPlot` and `RadarChart` take `.angle_labels(AngleLabels::{Auto, Hidden, Every(k)})`. An independent review before the first release found and fixed: columns, summaries and selections followed an item's index, so removing or reordering items drew one item with another's data (they follow the item's kind and name now, and a live line's series id is `group/line`); a legend click after an empty item toggled the next one; a title that changed every frame fitted every frame, even under `AutoFit::Once`; a hover outlived the data it named; a box zoom on a following live plot was dropped; more than one `MonotonicBuffer` push per frame reduced from scratch every frame; a reset or fit did not reach linked plots; a host's radius label angle after the first frame was ignored; the colour bar, legend padding and highlight widths did not scale with the display; a pie too small to lay out drew nothing and reported nothing; a release while a widget was hidden left its gesture stuck; a colour bar outlived the last item that read it; `FiggyContext::forget` (which now takes the egui context) left the plot's egui memory, and a refused upload never retried after room was freed. API: plot ids are resolved in the parent `Ui`'s id scope with an explicit `.id(..)` builder (the pre-`show` getter is gone); `Error` is self-contained (`Renderer`, `Fit` and `Style` wrap an opaque `RendererError`); plots not shown stay resident and are evicted, least recently shown first, only when an upload would not fit (`.keep_alive`, `FiggyContext::clear_unused`, `PlotResponse::reloaded`); a named theme keeps explicit colours; a still pointer over a pie asks no new pick; `export_png` on a live plot's id is `Error::ExportNeedsSources`; `MonotonicBuffer::retain` after pushes keeps the newest samples; an item that goes frees its columns; `Plot3D` camera builders hold their ranges. Items take `.id(..)` as egui_plot's do, so a renamed item keeps its columns and same-named items are told apart; linked plots keep fitting their own data after a fit elsewhere in the group. A `MonotonicPlot` draws one group in this release: groups share the x axis, which the renderer moves for one group at a time, so a second group is not drawn and the plot reports `Error::SeveralLiveGroups` ([#618](https://github.com/shim9610/figgy/issues/618)). A usability review fixed: a wheel down did not zoom a 3D plot out; a live plot with automatic bounds resumed only at the next samples instead of at once; a scale or tick-label drag faster than 50 points a frame did nothing; a plot with no host style kept black text and axes in egui's dark mode (its chrome's ink now follows `ui.visuals()`; series, sizes and layout stay); the `examples/egui` manifest and the `USAGE.md` snippets lacked eframe's `default_fonts`, so their text drew as boxes; and the README now says that one id source in one `Ui` is one id (use `ui.push_id` or `.id` in a loop). Two further reports fixed: the legend hides an item by its identity, so an item with `.id` whose label carries a live value stays hidden and two same-named items hide apart; polar, radar and 3D plots leave a plain wheel to the page under `scroll_propagation(Propagation::PassThrough)` or `allow_scroll(false)`; the toolbox reports the tool chosen on the click frame, Fit is no tool change, and the toolbox has its own band above the chart; Escape and the arrows are taken only while there is a selection to step or clear; candles too narrow to draw are summarised before their first upload; a band's explicit colour holds on its lower edge under a named theme. API: `PlotResponse::hovered` and `selected` are `hovered_data` and `selected_data` (they read as egui's `Response::hovered()` through `Deref`); items' `.id` takes any hashable value; the toolbox, drag-action, tick-label-drag and link builders are on `Plot` and `MonotonicPlot` only; `FiggyContext::pipeline_cache_key` names a pipeline cache file. The hover tooltip shows the hovered datum's values (a point's `x` and `y`, a bar's category and value, a bin, a cell, a box, a candle's OHLC, a band's edges), read from the slices the host lent that frame. Items take their columns through `PlotData` (`&xs` for a `Vec` or an array as well as a slice; `f64`, `f32`, `u32` or `Option<f64>`), and a host's own `ColumnSource` through `HostColumn(&source)`, whose datum the tooltip names without values. A review of that release candidate fixed: with both drag actions `None` a plot senses no drag at all (the tick-label zoom included, as before), so every drag reaches the parent; removing a host style brings back the default chrome; a readout keeps six significant digits (`3e-8`, not `0`); an export is what the screen shows: the same ink, and the `Ui`'s panel fill where the chart's own background is transparent, not a transparent cut-out (plots, live plots and pies); a plot shorter than the default margins allow is registered with smaller ones instead of failing its layout; the toolbox shows only on a plot at least 102 pt tall; a hidden legend row takes the new ink after a theme switch; a polar readout names angle and radius. API: items' `.id` takes an `IdSource` (an `egui::Id` as given, a string or an integer hashed once), `MonotonicLine::id` keys a live line's legend state, `PlotData` is sealed and also takes `Box<[T]>`, `Arc<[T]>` and `Rc<[T]>`, and `Source` is `HostColumn`. Guide: [crates/egui/README.md](crates/egui/README.md).

- **Molecules on a 3D chart** ([#560](https://github.com/shim9610/figgy/issues/560)). `DataRenderType::Molecule(MoleculeSeries)` draws atoms as spheres and the bonds the host gives as cylinders in the box of a 3D chart (`Config.view_3d`), as ball-and-stick, spacefill or licorice, coloured by element (CPK), chain, residue, a value through the colour bar, or one colour. The atom centres are the series' `x_column`, `y_column` and `z_column`; `MoleculeSeries::elements` holds the atomic numbers, with optional `radius`, `chain`, `residue` and `value` columns; `MoleculeBonds` names two atom index columns and an optional order column. The renderer never infers a bond and never parses a file. The spheres and cylinders are impostors ray-cast in the fragment shader with the hit's depth written, shaded with the shared material's lighting (`material_light`, split out of `material_surface` with `material_texture`; the texture is left out at an impostor's size), so they intersect each other and every other 3D series exactly. One small module (`data_render/molecule/`) and at most two pipelines (the atoms and bonds in one non-instanced draw of quads; the picked atom or bond for a selection), created only when a 3D panel draws a molecule, never prewarmed, compiled in the background in a browser. Guide: [MOLECULE.md](crates/renderer/MOLECULE.md); example: `molecule_dna`.
  - **Picks and selections.** Atoms are picked as the 3D chart's markers are (the nearest-datum kernel, #381) and answer `PickedData::Point`; bonds through a new bond placement of the same kernel, measured outside the balls at their ends, compiled on a molecule's first pick, and answer the new `PickedData::MoleculeBond { bond_index }`. `PickedDataRef::MoleculeBond` selects a bond, `step_selection` walks atoms as points and bonds by row, and the picked atom or bond is highlighted in the live slot. A 3D chart's typed pick answers a molecule that owns the ink at the cursor.
  - **Rules.** A molecule needs a 3D panel, a `z_column` and linear box axes, and a colour bar for value colours. Registration refuses a streamed column (`RuleKind::StreamedMolecule`, rule 8) and a bond endpoint column outside the atom rows (`RuleKind::MoleculeBondIndex`), from the pool's scalar statistics only. No count limit on atoms or bonds.
  - **Browser.** `pickData` reports `kind: "molecule_bond"`, `selectionDetails` reads a bond's atoms and order back, `autoFitColorbar` covers a value-coloured molecule, and the TypeScript declarations gain `FiggyMoleculeSeries`, `FiggyMoleculeBonds` and `FiggyMoleculeStyle`.
  - **Additive API.** New model items: `MoleculeSeries`, `MoleculeBonds`, `MoleculeStyle`, `MoleculeRepresentation`, `MoleculeColor`, `SeriesConfig::molecule`, `DataRenderType::molecule`, the `Molecule*` and `StreamedMolecule` rule kinds; new renderer item `PickedData::MoleculeBond` and the field `NearestDatum::bond`. Every new enum is `#[non_exhaustive]`, `DataRenderType`, `PickedData` and `PickedDataRef` already were: a `match` outside the crates already takes a wildcard arm. The serialized form of every existing document is unchanged.
  - **Measurements.** First complete frame and first pick on lavapipe and Chromium with SwiftShader, beside the 3D scatter: [ci/shader-compilation.md](ci/shader-compilation.md#molecules-560).

- **Cartoons on a 3D chart** ([#562](https://github.com/shim9610/figgy/issues/562)). `DataRenderType::Cartoon(CartoonSeries)` draws the backbone trace of proteins and nucleic acids in the box of a 3D chart: coil as a smooth tube, helices as a flat ribbon or a cylinder (`CartoonHelix`), β-strands as flat arrows and nucleic-acid backbones as a tube, coloured by structure, chain, residue, a value through the colour bar, or one colour. The trace atoms (Cα, or P or C4′) are the series' `x_column`, `y_column` and `z_column`, one row per residue; `CartoonSeries::structure` holds each residue's `SecondaryStructure` code, which the host assigns (the renderer never does), with optional `chain` (the trace never joins two chains), `residue` and `value` columns. The vertex shader builds the spline, each section's frame (from the local trace shape: the pleat normal on a strand, the curvature normal on a helix, so a helix ribbon's broad face stays turned out from the axis) and the sections from the trace in the column pool on every draw; nothing per residue is stored. A residue is 156 synthetic vertices (nine twelve-sided sections) drawn through one fixed index buffer (the grid's topology, the same for every trace) in draws of 420 residues, with no instancing and no count limit; a cartoon whose widest section spans under two output pixels is drawn at a thin level of detail, a band across the view along the same spline. One module (`data_render/cartoon/`, sharing `molecule/molecule_shared.wgsl` with the molecule module) and at most two pipelines (the residues; the picked residue for a selection), created only when a 3D panel draws a cartoon, never prewarmed, compiled in the background in a browser. Bases and ligands are a molecule series beside it. Guide: [MOLECULE.md](crates/renderer/MOLECULE.md#cartoon); example: `cartoon_complex`, the U1A–RNA complex of PDB 1URN (wwPDB data, CC0) embedded as host data.
  - **Picks and selections.** A residue is picked by its piece of the projected trace through a trace mode of the molecule bond kernel (no new kernel), and answers `PickedData::Point { point_index }` with its row; `step_selection` walks the residues, and the picked residue's span is highlighted in the live slot. A 3D chart's typed pick answers a cartoon that owns the ink at the cursor.
  - **Rules.** A cartoon needs a 3D panel, a `z_column`, linear box axes and its structure column, and a colour bar for value colours. Registration refuses a streamed column (`RuleKind::StreamedCartoon`, rule 8). No count limit on residues or chains.
  - **Browser.** The TypeScript declarations gain `FiggyCartoonSeries`, `FiggyCartoonStyle`, `FiggyCartoonHelix` and `FiggyCartoonColor`; `autoFitColorbar` covers a value-coloured cartoon; SCHEMA.md documents the `Cartoon` render type.
  - **Additive API.** New model items: `CartoonSeries`, `CartoonStyle`, `CartoonHelix`, `CartoonColor`, `SecondaryStructure`, `SeriesConfig::cartoon`, `DataRenderType::cartoon`, the `Cartoon*` and `StreamedCartoon` rule kinds. Every new enum is `#[non_exhaustive]`. The serialized form of every existing document is unchanged. The molecule module's id colour, outline, clip and cull helpers moved to the shared fragment `molecule/molecule_shared.wgsl`, unchanged.
  - **Measurements.** First complete frame, a later frame and the first pick on lavapipe and Chromium with SwiftShader, beside the molecule series and the 3D scatter: [ci/shader-compilation.md](ci/shader-compilation.md#cartoons-562).

- **Lighting of a 3D panel: depth cue, outlines and ambient occlusion** ([#564](https://github.com/shim9610/figgy/issues/564)). Three `View3d` options give a 3D panel a publication look, for every 3D series in it (molecules, cartoons, scatter, lines, surfaces and vectors): `depth_cue: Option<DepthCue>` fades far parts towards a colour (the plot's background unless set), from a start fraction of the box's depth to a strength at its far end, with the ends taken from the box so the fade never follows the data; `outline: Option<Outline3d>` draws a line along silhouettes and depth discontinuities, `width` logical pixels wide; `ambient_occlusion: Option<AmbientOcclusion>` darkens creases, pockets and packed parts from the panel's depth, reaching `radius` logical pixels. All three are appearance only: they change colour, never alpha, so no value, position, coverage edge or pick moves, and the series keep the colours the host or the colour map gives. The depth cue is a shared fragment (`common/depth_cue.wgsl`) in the existing 3D fragment entries, off at a uniform branch; outlines and occlusion are one post pass over the panel composite reading its depth (`data_render/lighting.rs`), one small module and one pipeline per target, created only when a panel turns either on, never prewarmed, and compiled in the background in a browser, where the panel draws without them until it is ready. No texture is added: the composite's depth gains `TEXTURE_BINDING` only while a panel has them on. Widths and radii are logical pixels, so an export at 2x matches 1x. Guide: [MOLECULE.md](crates/renderer/MOLECULE.md#lighting); the `cartoon_complex` and `molecule_dna` gallery images are drawn with all three.
  - **Wire form.** The three keys are `Option`s omitted when off, and each one's own keys take their defaults when omitted: a document written before reads, saves and renders as before.
  - **Browser.** The TypeScript declarations gain `FiggyDepthCue`, `FiggyOutline3d` and `FiggyAmbientOcclusion` on `FiggyView3d`; `frameComplete()` is true once the lighting pass is drawn.
  - **Additive API.** New model items: `view3d::DepthCue`, `view3d::Outline3d`, `view3d::AmbientOcclusion`, the `View3d::with_depth_cue`, `with_outline` and `with_ambient_occlusion` builders, and the `View3dDepthCueOutOfRange`, `View3dOutlineWidthOutOfRange` and `View3dAmbientOcclusionOutOfRange` rule kinds. `View3d` was already `#[non_exhaustive]`.
  - **Measurements.** First complete frame, a later frame and the first pick with each effect off and on, on lavapipe and Chromium with SwiftShader: [ci/shader-compilation.md](ci/shader-compilation.md#lighting-564).
  - **Publication preset.** `Config::apply_publication_3d(&mut series)` turns the three effects on at their defaults on the chart and each 3D subplot, and gives every surface (heatmap or triangle mesh), molecule and cartoon series a `Material::Matte` material at `preset::PUBLICATION_3D_GLOSS` (0.15), keeping their other style fields; it returns whether a 3D view was lit. The browser wrapper and the `<figgy-chart>` element expose it as `applyPublication3d()`. The existing material and gloss defaults are unchanged.

## crates.io patch — renderer 0.19.5 / model 0.13.3 / figgy 0.16.1

- **A fit puts one value, or equal values, in view.** An axis fit of an extent with no span (a single point, or values that are all equal) left the axis where it was, so a new chart of one point or of a constant series stayed at 0..1 with its data out of view; a monotonic chart's autoscale of constant samples kept its y range, and of one sample its x range. Every fit path (`Chart::auto_fit_*_extent`, the whole-chart fit, an overlay's or a subplot's axis, the colour bar and `MonotonicRange::Autoscale`) now widens such an extent around its value first, by a tenth of the value's magnitude on each side (0.5 on each side of zero), and then pads it as it pads any other extent: one point at 3 with a 5 % padding fits 2.67..3.33. An empty or non-finite extent is still not fitted. Origin: the zero-span gate of the fit, 35e06095 (first released in renderer 0.12.2), and the monotonic autoscale, f28aa77d (#271, first released in figgy-renderer 0.19.0). Found by `egui_figure`'s stress tests ([#608](https://github.com/shim9610/figgy/pull/608)). No public item or serialized field changes; `figgy-model` is unchanged.

## crates.io patch — renderer 0.19.4 / model 0.13.3 / figgy 0.16.1

- **A whole-chart fit takes range bars** ([#591](https://github.com/shim9610/figgy/issues/591)). `ChartRef::commit_auto_fit_all` had no block for range-bar series (candles, range bars), so a chart of them fitted empty extents and kept whatever ranges it had: its first bounds, even after its columns grew. It now fits them as `Chart::auto_fit_layer_union` already did: the value axis to the bars' ends and whiskers, a numeric position axis to the slots, from the columns' statistics. Origin: d53602e1 added range bars to the CPU fit but not to `commit_auto_fit_all`; first released in figgy-renderer 0.19.0. No public item or serialized field changes.
- **A zoom of a monotonic chart re-plans its ticks.** `MonotonicChart::set_monotonic` with `MonotonicRange::X` wrote the x axis' range and kept its `major_spacing`, and `MonotonicConfig`'s y `set_range` did the same, so after a zoom the axes kept the spacing of the last autoscale: a few ticks, or none once the span was narrower than one step. Both now plan the spacing for the new range as a general chart's view move does (`tick::axis_major_spacing` of the shown range). The spacing depends on the span alone, so an append or a slide keeps the ticks; a host spacing on a monotonic chart's x axis gives way to the plan at the next full call, as a general chart's does at a view move. Origin: f28aa77d (#271), first released in figgy-renderer 0.19.0 and figgy-model 0.13.0. `figgy-model` 0.13.3 carries the y side. No public item or serialized field changes.

## crates.io patch — renderer 0.19.3 / model 0.13.2 / figgy 0.16.1

- **Paint calls take a host clip and a signed placement** ([#581](https://github.com/shim9610/figgy/issues/581)). The paint paths set the pass's scissor themselves, and a pass has one scissor, so a chart drawn in a clipped region of a host's UI, such as a scroll area, painted outside it: the scissor the host set before the call was lost. And a chart area is unsigned, so a chart whose corner lay left of or above the target, a widget scrolled out through the top of a window, could not be placed. The new `PaintTarget` holds the target's size, an optional clip in physical target pixels and a signed offset, and three new calls take it: `Renderer::paint_prepared_to`, `RadialFrame::draw_to` and `BoundedAnnotationFrame::draw_overlay_to`.
  - **Clip.** Every scissor the paint sets (the panel, the data area's pieces, the annotation overlay, the radial frame and its annotation layer) is intersected with the clip and no viewport changes for it: inside the clip the pixels are those of the unclipped draw, byte for byte, nothing outside it is touched, and a clip that misses the chart records nothing.
  - **Offset.** The host prepares the chart at an unsigned place and passes the difference; the paint moves every viewport and scissor by it, so the chart keeps its place and size and is cut by the target, as it already was on the right and bottom (#573). The pixels are those of the unmoved frame, byte for byte. Picks and hit maps keep the prepared coordinates: a pointer at target pixel `p` is `p - offset`.
  - **A cut rectangular panel blits its cached bodies.** Until 0.19.1 a panel the target cut had its viewport shrunk to the visible part, so it drew its series directly instead of blitting the panel-sized cache; 0.19.2 kept the whole panel as the viewport (#573) and blitted a cut 3D panel, and a cut rectangular panel now does the same. A rectangular panel that reaches past the right or bottom of the target is therefore the uncut panel's pixels byte for byte; in 0.19.2 its direct draw rounded a few levels apart from the cached one on antialiased edges. A panel wholly on the target draws exactly as in 0.19.2.
  - **Helpers.** `PaintTarget::place(corner, size)` returns the rectangle to prepare a chart at for a signed corner, with its size untouched, and the target whose offset puts it back; `with_clip_at(corner, size)` takes a clip whose corner may be negative. USAGE has a section on pointer positions with an offset: subtract it going in, add it coming out.
  - **Additive.** `paint_prepared`, `draw_in` and `draw_overlay_in` keep their signatures and draw exactly as in 0.19.2; each is its new call with `PaintTarget::new(size)`. No serialized field changes. Guide: [USAGE.md](crates/renderer/USAGE.md).

## crates.io patch — renderer 0.19.2 / model 0.13.2 / figgy 0.16.1

- **A radial chart draws into the host's region and sample count** ([#572](https://github.com/shim9610/figgy/issues/572)). `RadialFrame::draw` set the viewport and scissor to the attachment's top-left corner, and the radial pipelines were single-sample, so a host could not place a radial chart in a region of its own pass or draw it into a multisampled pass, as every other chart family can. The new `RadialFrame::draw_in(pass, target_size, area)` and `BoundedAnnotationFrame::draw_overlay_in(pass, target_size, area)` place the frame and its annotation layer as a Cartesian chart is placed by its chart area: the viewport is `area` (a `layout::Rect` in physical pixels, of the frame's size), the scissor is `area` clipped to the target, and nothing outside it is touched; an area of another size is refused with `FiggyError::StalePreparedFrame`. Picks, hover and decorations keep their chart-local positions; a host maps a pointer through the same area. The radial pipelines now live in the renderer's target pipeline set and are built for its sample count (a multisampled target gets a second pipeline; exports stay single-sample), created by the first radial call after a target change and never by the prewarm. `draw` and `draw_overlay` are unchanged and draw at the full target, and exports and full-target draws are byte-identical to 0.19.1. At an even offset the region is the full-target image byte for byte; at an odd one a few edge antialiasing pixels round differently, because the GPU pairs its derivative quads differently. Additive only: no public item or serialized field changes.
- **A whole-chart fit takes record-backed series** ([#570](https://github.com/shim9610/figgy/issues/570)). `ChartRef::begin_auto_fit_all` refused a registered chart with a box plot whose `y_column` names a record (`unknown column id`), because the fit token stamped every series by its `y_column` as a plain column. A box plot now stamps its record, ragged outliers and violin curves, and plain columns by their upload's allocation epoch, so a re-upload of any of them makes a pending fit stale, and `commit_auto_fit_all` fits its value axis to the record's, outliers' and points' statistics, as `Chart::auto_fit_layer_union` fits it. No public item or serialized field changes.
- **A 3D chart's box-axis tick labels no longer collide on short edges** ([#576](https://github.com/shim9610/figgy/issues/576)). The box axes drew a label at every major tick of the fit's spacing, which aims for about ten intervals whatever an edge's length on screen, so in a small panel (about 425 x 335 px) the z labels of a point cloud over −0.6..3.4 and the floor labels over −2.4..2.2 ran into each other. Each box axis' labels are now thinned for its projected edge as a Cartesian axis' and a polar ray's are: where two kept neighbours' drawn boxes come closer than half an em both across and along the screen, every 2nd, 5th, 10th... label is kept. The thinning reads the camera's projection on every draw, so an orbit re-plans it, and it is the same at 1x and 2x export. The stored `major_spacing`, whether the fit or the host set it, is unchanged, and the ticks and the grid keep every major. A 3D chart whose labels did not crowd draws as before; one whose labels crowded draws fewer labels. No public item or serialized field changes. `figgy-model` 0.13.2 carries the thinning.
- **A 3D chart past the target's edge draws its data, clipped** ([#573](https://github.com/shim9610/figgy/issues/573)). A 3D panel (`Config::set_view_3d`) that reached past the right or bottom edge of the render target drew its box, axes and colour bar but no surface, 3D line or 3D marker: a panel the target clipped skipped its cached composite and drew its bodies directly, and the 3D series draw only through the composite, with its depth. The panel draw also set the viewport to the visible part of the panel, so the chrome of any clipped panel, 2D or 3D, and the bodies of a clipped 2D panel were squeezed into it rather than cut. The viewport is now the whole panel, which may reach past the target, and the panel and data-area scissors clip it; a clipped 3D panel blits its composite. Its visible pixels are those of the same chart drawn inside a larger target at the same offset, byte for byte, at even and odd offsets, 1x and 4x MSAA, and picks on the visible part resolve as before. A panel that fits in the target draws exactly as in 0.19.1, and exports do not change. No public item or serialized field changes.

## crates.io patch — renderer 0.19.1 / model 0.13.1 / figgy 0.16.1

- **Wavelength labels take their arrow's mapped colour** ([#549](https://github.com/shim9610/figgy/issues/549)). A formatted wavelength label of an energy-level transition coloured by its value through the colour bar (`TransitionArrowStyle::color_by_value`) is drawn in that mapped colour, as its arrow is, and follows a palette change. It is outlined where it reads below 4.5:1, as the labels of arrows coloured by the host or by their wavelength already were. An arrow in the style's colour keeps the labels' own ink, and a host label keeps its own style. No public item or serialized field changes.

<a id="release-0190"></a>

## crates.io release — renderer 0.19.0 / model 0.13.0 / figgy 0.16.0 (2026-12-03)

Renderer 0.19.0 and model 0.13.0 are new 0.x minor versions on crates.io;
they follow four betas on `master` (0.19.0-beta.1 f18bdd5, beta.2 b058f41,
beta.3 6fd5bed and beta.4 b1e0548), and the entries below cover all of them.
This release carries the public API overhaul (#495: model surface, renderer
surface, renderer ergonomics, web API) and the frame guard (#494); their
breaking changes are listed with migrations below. Since beta.4 it adds the
bundled fonts as Cargo features with Dewdrop Pen as the handwritten face
(#525), the optional Figgy Dashboard Sans (#527), the light and dark
dashboard theme families from one background-driven generator (#530), and
monotonic line fills to a baseline (#532). The browser product advances to
0.16.0 with the renderer dependency and is not published (`publish = false`).
The egui host examples and the playground move to egui 0.37 (still wgpu 30).
Every breaking change below carries its migration. Serialized documents
written by model 0.12 and earlier parse, read back as the same value after a
save and export the same image before and after it. A document that stored
one fact in two places (the #160 migration notes name each case) is written
in the new form on its first save and re-serializes unchanged from then on;
every other document re-serializes byte for byte. The new keys (`"math"`, `"math_node"`, `"math_parent"`, `{"Plain":{}}`,
`categories`, `cross_at`, `bar_groups`, `log_ticks`, `line_offsets`,
`grid_shape`, the radar series style's `fill_opacity`, the value labels'
`offsets`, the `value_label` selection,
the `CategoryBars`, `BoxPlot`, `Radar`, `Streamlines`, `RangeBars` and
`Ternary` series kinds, the box plot's `violin` and `points`, `ternary`,
the ternary series' `region`, `view_3d`, the heatmaps' `surface`, the
axes' `breaks`, the `EnergyLevels` series kind, a value label selection's
`part`, a category's `rich_label`, the axes' `category_groups`, the
chart's `plot_background`, the xy series' `stem`, the `TriMesh` series
kind and the `mesh_triangle` selection, the axes' `category_window`, the
breaks' `sizing`, the energy-level `bands` and `band` style, a
subplot's `marker`, the energy-level `wavelength_labels`, a text
annotation's `align`, the tick labels' `clearance`, the axes' `unit` and `category_bands`, the range bar labels' `contrast_ink`, the `RangeLinks` series kind, the
`MonotonicLine` series kind, a subplot's `text_scale`, a radial slice's
`text_generated`, the chart's `layout_state` and the categorical, box plot
and radar documents' `text_sizes`, the chart's `background`, the
`parallel` key, the `Parallel`, `RgbImage` and `Feynman` series kinds and
the `feynman_vertex`, `feynman_propagator` and `feynman_label` selections,
the `Rect`, `Ellipse` and `Polygon` annotations, a radial slice's
`children`, the radial chart's `inner_label_fallback`, the polar options'
`hide_first_radius_label`, a category's `label_offset`, a series'
`z_column`, the point vectors' `w`, the vector style's `auto_scale`, an
overlay layer's `x_axis`, `link_x` and `link_y`, a timestamp format's
`step` and `period_labels` and its `Relative` and `Custom` modes, the
parallel options' `names_on_top` and `label_backdrop`, a transition's
`color` and the transition arrows' `color_by_wavelength` and
`label_knockout`) are additive.

- **Frame boundary: a frame guard, and a missed boundary no longer leaks**
  ([#494](https://github.com/shim9610/figgy/issues/494)).
  - `Renderer::begin_frame()` returns a `FrameGuard` that derefs to the
    renderer for `prepare*` and `paint_prepared` and ends the frame when
    dropped, as `end_gpu_frame` does. Inside it, `prepare*` retires nothing.
  - A `prepare`, `prepare_registered` or `prepare_monotonic` outside a frame
    first retires the batch earlier calls left. A host that never ends a
    frame keeps about one frame of retired resources: over 200 paced frames
    that each redraw a raster, the retired bytes stay at about one raster
    (1.7 MB on lavapipe), where they grew by every frame (over 300 MB).
  - `end_gpu_frame` stays as the explicit boundary, idempotent and no
    longer needed to avoid the leak.
  - `Renderer::frame_held_prepares()` reports how many prepares inside the
    open frame found retired resources still waiting, so a guard kept open
    across frames shows as a growing count. Every boundary resets it; it
    refuses nothing.
  - The egui examples built on `Renderer` prepare each panel inside a frame
    guard instead of calling `end_gpu_frame` at the first prepare of an egui
    frame.
  - Migration: nothing is required. A host that already calls
    `end_gpu_frame` after its submit keeps working. A host that records one
    panel's token and prepares the next panel before submitting, without a
    guard, keeps each token alive until the submit or opens a guard for the
    whole frame.

- **One frame owner per device bundle**
  ([#512](https://github.com/shim9610/figgy/issues/512)).
  - The open-frame fact moved from each `Renderer` to the device bundle,
    next to its retirement ledger: an atomic count of the frames open on the
    bundle, with no lock. Every retirement goes through one function, which
    retires nothing while a frame is open on the bundle.
  - Before, while renderer A held a `FrameGuard`, a `prepare` outside a
    frame or an export on renderer B of the same `RendererDevice`, or a
    `RadialRenderer::end_frame`, retired A's pending resources in the
    middle of A's frame. A panel A prepared earlier in the frame could then
    refer to destroyed resources when A submitted it. Now the batch waits
    for the last open frame on the bundle to end.
  - `begin_frame`, `FrameGuard`, `end_gpu_frame` and `frame_held_prepares`
    keep their shape. Nested guards on one renderer still end nothing;
    `end_gpu_frame` stays idempotent and closes only its renderer's frame.
    `frame_held_prepares` also counts a renderer's prepares held by a frame
    open on another renderer of the bundle.
  - A guard that is never dropped (`mem::forget`) holds retired memory for
    the whole bundle until `end_gpu_frame` is called on its renderer or the
    renderer is dropped.
  - Migration: nothing is required for a host with one renderer per
    device. A host with several renderers on one bundle that keeps a guard
    open on one while it draws with another sees the other's retired memory
    released when the guard drops instead of at its own boundaries.

- **The radial chart is a chart kind of `Renderer`; `RadialRenderer` is
  removed** ([#512](https://github.com/shim9610/figgy/issues/512)).
  - A host needs one renderer per device and target format: the same
    `Renderer` draws Cartesian, monotonic and radial charts. A radial chart
    is registered with `Renderer::register_radial_chart()` (or
    `register_radial_chart_async()`, which compiles the radial pipelines
    through the browser's asynchronous compiler) and reached through its
    `RadialChartId` with `radial_chart(id)` (`RadialChartMut`) and
    `radial_chart_ref(id)` (`RadialChartRef`). The Cartesian chart calls take
    a `ChartId` and cannot be given a `RadialChartId`, nor the reverse.
  - The radial pipelines are the renderer's, created with its first radial
    chart and again after `ensure_target_format` changes the format. Each
    radial chart keeps its own cached frame, label raster and annotation
    layer, so several radial charts on one renderer no longer evict each
    other's caches.
  - The renderer owns the radial document, as it owns a registered
    Cartesian chart's config: `register_radial_chart(chart)` stores it,
    `radial_chart_ref(id)?.chart()` reads it, and `RadialChartMut::set_chart`
    and `edit_chart` (the pattern of `MonotonicChart::edit_config`) replace
    or edit it, validated first (`RadialChart::validate`); a refused
    document changes nothing. `prepare*` and the exports take no chart
    argument: they read the stored document. An edit invalidates the
    chart's cached frame and label raster for what it changed; a hover
    keeps the labels, as before. A frame's decoration calls still take the
    document (`chart()`), which a drag edits through `edit_chart`.
  - Frames, picks, tickets, decorations, drags, resizes, snap guides,
    annotations and exports behave as before, and draw the same pixels. A
    document that does not validate is now refused when it is stored rather
    than by each prepare and export.
  - Retirement takes the renderer's frame boundary (#494, #512): a radial
    `prepare*` outside a frame retires what earlier frames left, inside a
    `FrameGuard` it retires nothing, and `end_gpu_frame` replaces
    `end_frame`.
  - Errors are `FiggyError`, as for every renderer call: the radial
    refusals are `FiggyError::Radial(RadialError)`. A lost device is now
    `FiggyError::DeviceLost` from every radial call (it was
    `RadialError::Gpu` with the message), and other device errors keep their
    own `FiggyError` variants (`GpuValidation`, `GpuResourceAllocationFailed`).
    In the browser such an error now throws with code `"device_lost"` (or
    that variant's code) instead of `"gpu_validation"`. A radial save fails
    with `FiggyError` (`UnknownExportFormat`, `WriteFailed`), as
    `Renderer::save_blocking` does; `SaveError::Radial` is removed.
  - Browser: `FiggyBoundedChart` draws its radial chart through a
    `Renderer` of its own, registered with `register_radial_chart_async`;
    a chart made by `createOn` has its renderer on the parent's device
    bundle, which now owns the open frame for both. The wrapper keeps no
    copy of the document: it reads and edits the one its renderer stores.
    The JS API does not change.
  - `Renderer::try_new` and `try_new_async` on a device that is already
    lost return `FiggyError::DeviceLost` before any GPU call, as the radial
    constructor did; they panicked inside wgpu's `create_buffer_init`.
  - New: `Renderer::try_new_async(gpu, format, pool_bytes)`, the browser's
    constructor that awaits and blocks on no compile (on native it is
    `try_new`), and `Renderer::radial_chart_ids()`.
  - Migration:

    | Before | After |
    |---|---|
    | `RadialRenderer::try_new(gpu, format)` | `let mut r = Renderer::try_new(gpu, format, pool_bytes)?; let id = r.register_radial_chart(chart)?;` |
    | `RadialRenderer::try_new_async(gpu, format).await` | `Renderer::try_new_async(gpu, format, pool_bytes).await?` and `r.register_radial_chart_async(chart).await?` |
    | `RadialRenderer::headless(options)` / `headless_blocking` | `Renderer::headless(options)` / `headless_blocking`, then `register_radial_chart(chart)` |
    | a host-kept `RadialChart` edited between calls | `r.radial_chart(id)?.set_chart(chart)?`, or `edit_chart(\|c\| …)?`; read it back with `r.radial_chart_ref(id)?.chart()` |
    | `radial.prepare(&chart, size, scale)` | `r.radial_chart(id)?.prepare(size, scale)` |
    | `prepare_with_guides`, `prepare_annotations`, `prepare_annotations_with_guides` (with `&chart`) | the same names on `r.radial_chart(id)?`, without the chart |
    | `export_rgba`, `export_rgba_with_background`, `export_png`, `export_png_with_background`, `export_svg`, `export_pdf` and their `_blocking` forms (with `&chart`) | the same names on `r.radial_chart(id)?`, without the chart |
    | `export_bytes`, `export_bytes_blocking`, `save_blocking`, `save_as_blocking` (with `&chart`) | the same names on `r.radial_chart(id)?`, without the chart, returning `FiggyError` |
    | `frame.drag_decoration(&mut chart, hit, dx, dy)` (and `resize_decoration`, `drag_decoration_snapped`, annotation drags) | `r.radial_chart(id)?.edit_chart(\|c\| frame.drag_decoration(c, hit, dx, dy))?` |
    | a prepare or export refusing a chart that does not validate | `register_radial_chart`, `set_chart` or `edit_chart` refusing it (`FiggyError::Radial(RadialError::Invalid(kind))`) |
    | `radial.clear_cache()` | `r.radial_chart(id)?.clear_cache()?` |
    | `radial.end_frame()` | `r.end_gpu_frame()`, or prepare inside `r.begin_frame()` and drop the guard |
    | `radial.gpu_memory_usage()`, `memory_budget()`, `set_memory_budget(..)` | the same calls on `r` (bundle-wide, as before) |
    | `Result<_, RadialError>` | `Result<_, FiggyError>`; match `FiggyError::Radial(RadialError::Invalid(kind))` and `FiggyError::Radial(RadialError::Budget { .. })` |
    | `RadialError::Gpu(message)` on a lost device | `FiggyError::DeviceLost { .. }` |
    | `RadialFrame::pick`, `pick_at_rest`, `RadialPickTicket::resolve*` returning `RadialError` | the same calls, returning `FiggyError` |
    | one `Renderer` and one `RadialRenderer` built from clones of one `RendererDevice` | one `Renderer` with the Cartesian and the radial charts registered on it |

- **Host wrapper fixes from the pre-release sweep**
  ([#469](https://github.com/shim9610/figgy/issues/469), items 4–7 and
  9–13).
  - `WindowedRenderer::pick_chart_at`, `pick_chart_data_at`,
    `compile_pick_pipelines_at` and `compile_data_pick_pipelines_at` place
    the chart as its draws do (the display from `set_chart_display` or
    `hold_chart_display`, or the stored document at 1x), not letterboxed to
    the window's surface. A cursor on drawn ink now picks that datum. Later
    in this release these calls were renamed (renderer ergonomics,
    [#498](https://github.com/shim9610/figgy/issues/498)): `pick_window_point`,
    `pick_window_data`, `compile_window_pick_pipelines`,
    `compile_window_data_pick_pipelines`, `chart_mut(id)?.set_display` and
    `chart_mut(id)?.hold_display`.
  - `WindowedRenderer::draw*` reconfigures an `Outdated` surface once at its
    size and acquires again before it reports a failure, and the failure is
    typed (below).
  - The radial SVG and PDF exports on a lost device return
    `RadialError::Gpu` instead of panicking inside wgpu, and
    `RadialRenderer::try_new` on a lost device is refused the same way.
    Later in this release ([#512](https://github.com/shim9610/figgy/issues/512)) the radial chart moved onto `Renderer`,
    and both report `FiggyError::DeviceLost`.
  - A radial raster export at another size or scale builds its frame for
    itself: the frame, label texture and annotation layer cached for the
    screen stay cached, as RADIAL.md states. Pixels are unchanged.
  - `Chart::apply_theme`, `apply_theme_to`, `apply_custom_theme` and
    `apply_custom_theme_to` keep a `Fixed` layout, as every other chart
    edit does; a `Fitted` layout is still fitted.
  - Every egui example built on `Renderer` (`egui_embed`, `ssot_lab`,
    `streaming_capacity_demo`, `constellation_lab`) ends each frame (now
    with a frame guard, #494), so the bytes a redraw retires are released;
    `radial_editor` already ended its frames with
    `RadialRenderer::end_frame` (now `end_gpu_frame`, [#512](https://github.com/shim9610/figgy/issues/512)).
  - `winit_simple` handles each acquire failure and recovers its renderer
    for a lost surface or device.
  - Docs: RADIAL.md gives the radial SVG export with its size and options
    (since #512 `RadialChartMut::export_svg(size, options)`, with no chart
    argument), and the
    headless helper names the exports' own `Rgba16Float` target.
  - **Breaking:** `FiggyError::SurfaceAcquireFailed` gains
    `kind: SurfaceAcquireKind` (`Skip`, `Reconfigure`, `Lost`).
    *Migration:* a pattern `SurfaceAcquireFailed { reason }` becomes
    `SurfaceAcquireFailed { reason, .. }` or matches `kind`: skip the
    frame for `Skip`, call `resize` with the window's size for
    `Reconfigure`, and call `replace_surface` for `Lost` (#474)
    (API.md, "Errors"). A host that matched the strings `"lost"` or
    `"outdated"` matches `kind` instead.
  - **Breaking:** `GpuPickError` gains `DeviceLost { reason }`, which the
    picks return for a lost device instead of `Gpu(String)`, and
    `From<GpuPickError> for FiggyError` turns it into
    `FiggyError::DeviceLost`. *Migration:* an exhaustive `match` on
    `GpuPickError` adds the arm; a host that looked for
    `"device lost"` in `GpuPickError::Gpu`'s string matches
    `GpuPickError::DeviceLost` (or `FiggyError::DeviceLost`) instead.

- **`WindowedRenderer::replace_surface`: a lost surface no longer costs
  the renderer** ([#474](https://github.com/shim9610/figgy/issues/474)).
  `replace_surface(target, size)` creates a surface on the renderer's
  instance, checks that its adapter can present to it and configures it as
  `resize` does (MSAA target and pipelines' target follow the new format).
  The device, the column pool, charts, views and caches are kept. On
  `DeviceLost`, `SurfaceCreationFailed` or `SurfaceConfigurationFailed` the
  renderer is unchanged and the old surface stays in place.
  `SurfaceAcquireKind::Lost` now names this call as the recovery, with the
  rebuild as the fallback. `winit_simple` replaces the surface on `Lost`
  and keeps the full rebuild for `DeviceLost`. Additive.

- **The egui examples moved out of figgy-renderer; the `egui_demo`
  feature is removed** ([#459](https://github.com/shim9610/figgy/issues/459)).
  `egui_embed`, `radial_editor`, `ssot_lab`, `streaming_capacity_demo` and
  `constellation_lab` are now in `examples/egui/`, a standalone crate with
  its own lockfile, like `tools/playground`. figgy-renderer no longer lists
  `eframe`, `egui` or `egui-wgpu`, even as optional dependencies. The move
  leaves the examples' code unchanged, and they still use egui 0.36. CI checks them in the
  repository job.
  *Migration:* drop `egui_demo` from any `features = [...]` list for
  figgy-renderer. To run an example, use
  `cargo run --locked --manifest-path examples/egui/Cargo.toml --example egui_embed`
  from the repository root instead of `--features egui_demo`.

- **Faster first frames on software GPUs: contours, 3D surfaces and
  path arrows compile less shader code**
  ([#453](https://github.com/shim9610/figgy/issues/453)). lavapipe and
  SwiftShader generate code at a pipeline's first draw or dispatch, so every
  byte an entry can reach costs first-frame time even when it never runs.
  Frames, exports at 1x and 2x and picks are byte-identical; later frames are
  unchanged. No API or wire change.
  - The polar contour distance's foot-point walk (#208) moves from
    `field_columnar.wgsl` into `common/field_polar.wgsl`, and
    `common/field_polar_basic.wgsl` gets a twin that ends at once. The basic set's
    contour entries (`fs_contour`, `fs_contour_labelled`, `fs_floor_contour`,
    `pick_field_contour`), which a polar chart never uses, no longer compile
    it. The streaming field module assembles the full set and is unchanged.
  - The contour label selector (`anchor_select`) reads each kept label's
    position and radius back from `anchors` instead of 1024-entry private
    arrays: the same functions of the same record, so the same labels.
  - A 3D chart no longer creates the planar field, contour, line and scatter
    pipelines: its heatmaps draw as surfaces, its contours on the floor and
    its height-column series through the 3D entries. The legend is part of
    the CPU decoration raster and uses none of them.
  - The arc scan's `seg_init_3d` entry is created only for a 3D chart's line
    and has its own label (`figgy arc scan 3D pipeline`), so a browser frame
    with a planar dashed line or path arrows no longer waits for it. The
    prewarms, the preparations and the streaming runtime still create every
    entry.
  - A labelled contour no longer creates the plain contour pipeline next to
    the labelled one ([#465](https://github.com/shim9610/figgy/issues/465)).
    The plain pass draws a contour without labels, and a labelled series
    only when it has no label snapshot (no level, or every label string
    empty). The one pipeline-creation site of a frame and of an export now
    runs after the contour scratches, so it knows which series take that
    fallback. Streamed displays still create both.
  - First complete frame, median of three, before → after (4-core container;
    headed Chromium 158 on SwiftShader under Xvfb; native lavapipe, Mesa
    25.2.8): 2D field with labelled contours 12.8 s → 5.9 s and 8.5 s →
    1.5 s; 3D surface 9.4 s → 5.1 s and 1.7 s → 1.3 s; polar heatmap with
    contours 35.6 s → 36.3 s and 14.0 s → 7.0 s. TriSurface, the 3D quiver,
    the 2D vector field and the path-arrow lines change by less than run-to-run
    noise (at most 0.3 s). The polar contour fragment of the full set stayed
    heavy in the browser; the #465 entry below reduces it.

- **Faster first frames for polar contours: the full set's field entries
  inline the axis transform once per call site**
  ([#465](https://github.com/shim9610/figgy/issues/465), item 3). Frames,
  exports at 1x and 2x and picks are byte-identical; later frames are
  unchanged. No API or wire change.
  - `axis_t` calls `axis_pair_to_t` once with its arguments chosen per
    axis, and `boundary_t` calls `axis_t` once with the pair chosen per
    lattice. The full set's transform carries the probability scales and
    axis breaks, and a software GPU compiler inlines it at every call site.
  - `locate_sample_cells` searches the sample lattice along both axes in one
    flat loop with one call site of each search function. `contour_sample`
    uses it, and the contour pick and the floor contour pick name the cells
    it returns instead of searching again.
  - Inlined copies of the transform in the full set: `fs_contour` 56 → 12,
    `pick_field_contour` 84 → 16.
  - First complete frame in headed Chromium 158 on SwiftShader, median of
    three, before → after: polar heatmap with labelled contours 34.8 s →
    14.1 s, polar contours 23.6 s → 6.9 s, 2D field with labelled contours
    4.4 s → 2.7 s. On lavapipe: 5.95 s → 4.56 s, 6.77 s → 3.91 s and
    1.49 s → 1.11 s ([shader compilation](ci/shader-compilation.md)).

- **Pipeline cache for native hosts**
  ([#478](https://github.com/shim9610/figgy/issues/478)). A native host can
  save the compiled pipelines and load them in its next run, so the second
  run creates them faster where the driver stores them. Pictures, exports and
  picks are unchanged.
  - New on `RendererDevice`: `with_pipeline_cache(Option<&[u8]>)`,
    `without_pipeline_cache()`, `pipeline_cache_data()` and
    `pipeline_cache_key(&AdapterInfo)`. figgy never touches the file
    system; the host saves and loads the bytes (`API.md`, "Pipeline cache").
  - figgy's own device requests (`gpu::request_device_async`,
    `request_device_blocking`, `RendererDevice::request_async` and the
    window constructors) now ask for `Features::PIPELINE_CACHE` whenever
    the adapter has it, and a bundle on such a device starts with an empty
    cache that every renderer built from it uses. `without_pipeline_cache()`
    turns it off.
  - wgpu implements the cache on Vulkan only; on DX12, Metal and the browser
    nothing changes. Streaming pipelines keep no cache (rule 8).
  - `examples/egui/examples/egui_embed.rs` requests the feature for eframe's
    device, loads the cache at start-up and saves it on exit.
  - No breaking change: the new calls are additions, and a host device
    without the feature behaves as before.

- **A large categorical axis validates and places its labels in linear
  time** ([#450](https://github.com/shim9610/figgy/issues/450)). Same
  results, same errors, same pixels.
  - `AxisOptions::validate_categories` finds a repeated id in one pass
    over a hash set of the borrowed ids instead of comparing every pair; it
    returns the same `Result` (the same first failing category and rule).
    With 50 000 categories a `set_chart_config` takes 4 ms instead of
    5.7 s (lavapipe, release).
  - The staggered rows of category tick labels are searched on boxes
    measured once per placement (`each_category_tick_label`) instead of
    measuring two labels again for every candidate row count. With 50 000
    categories an axis raster takes 2.4 s instead of 29 s; the frames of
    category bars, range bars and the Grotrian scenes are byte-identical at
    1x and 2x.

- **A categorical axis shares its categories instead of copying them**
  ([#442](https://github.com/shim9610/figgy/issues/442)). A pick, a
  `step_selection`, a document edit and a resize no longer copy the
  category list: `AxisOptions::categories` is shared storage, so a
  document's clone, its display placement (`place_document`) and its pick
  inputs share one list whatever its length. The resident display cache
  compares an unchanged list by its allocation (`Arc::ptr_eq`) and keeps
  a clone of the `Arc`, not of the categories. A typed data pick reads a
  named layer from the stored document and moves its displayed panel
  instead of copying it; the browser's frame builds its display chart only
  when it redraws the annotation layer, and a drag of a range link exit or
  a value label writes the series alone (`set_chart_series`). With 50 000
  categories (lavapipe, 1200 × 700) a hover pick allocates 11.7 KB instead
  of 7.8 MB, and a click, `step_selection`, a title edit and a resize
  allocate the same as with 5 000. The wire form is unchanged.
  - **Migration:** `AxisOptions::categories` is
    `Option<Arc<[Category]>>` (was `Option<Vec<Category>>`). Build it
    with `Some(vec![..].into())` or `collect()` it; read it as a slice as
    before (`as_deref()`). To edit categories in place, take
    `Arc::make_mut(categories)`, which copies the list only while another
    document still shares it; to add or remove one, collect a new list.
    The model's `serde` feature now enables serde's `rc` feature.

- **Calendar ticks plan once per axis and stop measuring rejected
  candidates** ([#444](https://github.com/shim9610/figgy/issues/444)). On a
  date axis with automatic calendar ticks, pan and zoom spent most of each
  frame in the tick planner: every candidate step it tried had all its
  labels formatted and measured before the fit was decided, and the grid,
  the ticks, the labels, the corner labels and the tick warnings each planned
  the same axis again. The walk now rejects a candidate whose gaps alone
  overflow the axis without formatting a label, measures the other
  candidates' labels one at a time and stops as soon as the widest so far
  overflows, and builds ticks only for the candidate it takes; the plan,
  the tick values and the labels are the same (the walk before is kept as a
  test oracle over ranges from a fraction of a second to millennia). A
  chrome pass (`chrome::emit_chart_chrome`) and each element placement
  (`chrome::emit_part_of`) plan each axis once and hand the plan to
  everything that reads it, and the renderer's tick warnings read whether
  each axis has a plan from the raster pass that drew it. Frames are byte
  for byte unchanged.
  **Migration** (the `chrome` module carries no compatibility promise; these
  are its public signatures): `emit_chart_chrome` returns `[bool; 4]`,
  whether each axis in `chrome::CHART_SIDES` order has a timestamp plan
  (ignore it to keep the call as before). The plan of an axis is
  `timestamp_tick_plan(axis, side, plot, measure)`; pass `plan.as_ref()`
  where these now take it: `emit_axis(.., corners, plan, measure, sink,
  scale)`, `emit_axis_strokes(axis, side, plot, cross, across, plan, sink,
  scale)` (no measure), `emit_axis_tick_labels_clear_of(.., clearance, plan,
  measure, sink)`, `each_axis_stroke(.., across, plan, majors, scale, each)`
  (the plan in place of the measure), `each_kept_axis_tick_label(..,
  majors, plan, each)`, `each_axis_tick_label(.., majors, plan, each)` and
  `visible_timestamp_labels(.., majors, plan)`; `emit_grid(config, plot,
  [bottom_x_plan, left_y_plan], sink, scale)` takes the two plans in place of
  the measure, and a `CornerAxis { .. }` literal adds `plan`. The new
  `major_tick_values_of(axis, plan)` and `minor_tick_values_of(axis, plan)`
  are `major_tick_values_for_axis` and `minor_tick_values_for_axis` for a
  plan already made; `timestamp_plan_sides(config, plot, measure)` gives
  whether each axis has one. Tests:
  `the_early_rejecting_walk_returns_the_measuring_walks_plan`,
  `the_early_rejecting_walk_keeps_the_unreadable_ranges` and
  `a_thirty_day_plan_measures_a_bounded_number_of_labels`
  (`chrome/time.rs`), `a_chrome_pass_plans_each_axis_once` and
  `placing_an_axis_element_plans_each_axis_it_reads_once`
  (`chrome/tick_plan.rs`).

- **Auto layout plans each calendar axis once per input**
  ([#465](https://github.com/shim9610/figgy/issues/465), item 4). The
  measuring passes of one `layout::auto_layout` call (and so of
  `Chart::fit_layout` and the browser's `fit_layout`) probed the same axes
  again and again, and each probe planned their timestamp ticks anew. The
  call now keeps the plans it makes, each with its full input (the scale,
  the range, the timestamp format, the label font and size, the side's
  orientation and the axis length, compared bit for bit), and hands a probe
  a kept plan only when that input is identical. The plans are dropped when
  the call returns. Layouts, plans and frames are unchanged. On a chart
  with two calendar axes and two numeric axes a call takes 1.3 ms instead
  of 2.5 ms natively. Not breaking: `text::MeasureText` gains
  `tick_plans`, which has a default, and the cache is the new
  `chrome::TickPlanCache`, which only `auto_layout` makes. Tests:
  `the_plan_cache_hands_out_a_plan_only_for_an_identical_input`
  (`chrome/tick_plan.rs`) and `the_plan_cache_hits_and_changes_no_layout`
  (`layout/geometry/auto_layout.rs`).

- **The layout chooses each range link's exit, links draw under their bars,
  and a chart of links takes the timeline frame**
  ([#357](https://github.com/shim9610/figgy/issues/357), approved in
  [this comment](https://github.com/shim9610/figgy/issues/357#issuecomment-7077230337),
  amended in [this one](https://github.com/shim9610/figgy/issues/357#issuecomment-7077549205)).
  Range links are new in 0.19 (no earlier release had them), so the exit's
  new field is not a migration.
  - The layout writes an exit into every link whose `exit_fraction` is
    `None`: `Renderer::fit_ranges`, a `Fitted` chart's registration
    (`register_chart`'s first fit) and `commit_auto_fit_all`, and in the
    browser `fit_ranges()`, `fit_layout()`, `auto_fit_all()` and a new
    chart's first fit. The exit sits toward the predecessor's end, `inset`
    short of it (half a bar shorter than two insets), pulled back only as
    far as the successor's start needs room for the last leg and the head,
    and kept on the bar (`RangeLinkSeries::chosen_exit_offset`). A
    value that is already `Some` is never rewritten, whoever wrote it;
    clearing it to `None` (`set_link_exit_offset`, or a drag that snaps
    back) lets the next layout choose again. `Chart::fit_layout` and the
    model's `auto_layout` hold no series: a host that lays out with them
    calls `Renderer::fit_link_exits(config, &mut series)` afterwards.
  - The bars' drawn ends come from the extent engine's GPU readback
    (`gpu_extent`): a new compute entry, `gather_link_ends` in
    `gpu_errorbar.wgsl`, reads each link's predecessor and successor start
    and end from the column pool into one 48-byte record per link, written
    straight into mapped memory and read back once. The CPU keeps no row
    values (rule 2) and there is no cap on links (rule 10): more links than
    one gather holds run several gathers. 3749 links lay out in about
    0.1 s on lavapipe. The new API: `Renderer::begin_link_exit_fit`,
    `LinkExitFitTicket` (`resolve`, `resolve_blocking`, `try_resolve`),
    `ResolvedLinkExitFit::write`, `Renderer::fit_link_exits` (native),
    `Renderer::fit_chart_link_exits` and `Renderer::service_link_exit_fits`
    (a browser frame writes the exits of a gather that completed, and the
    series edit redraws the chart).
  - `RangeLink::exit_offset` (logical pixels) becomes
    `RangeLink::exit_fraction`, a fraction `0..=1` of the predecessor's
    drawn length from its start (0) to its end (1), written under that key,
    so an exit keeps its place on the bar when the chart zooms,
    resizes or exports at another scale. The draw maps it onto the bar's
    current drawn span and keeps the room rule (`range_links.wgsl`); `inset`
    (px) remains only the fallback of a link without an exit. A drag
    converts the pointer's pixels with the drawn length the pick reports
    (`extent_px`): `drag_link_exit(index, along, length)` moves the fraction
    by `along / length` between 0 and 1 and is rejected without a length.
    `set_link_exit_offset` takes a fraction and refuses one outside `0..=1`
    (`Some(0)` is now the bar's start, not the default). Validation
    (`RuleKind::RangeLinkStyle`) holds each exit to `0..=1`.
  - A `RangeLinks` series draws just before its bars whatever its place in
    the series list (`data_config::series_draw_order`), so the bars cover
    the link ends; the ink mask's owners, the data pick's paint order and
    every export follow the same order. Appearance only: a chart listing
    the links before their bars draws exactly as before.
  - `default::config_for_series` (and the browser's
    `default_config_for_series`) gives a chart that holds a range link
    series the timeline frame (`default_timeline_config`): rows top-down,
    row bands, no row axis line or ticks, horizontal bars.
  - No migration: no released or published document carries a range
    link (`tests/fixtures/released` has none), so every released document
    parses, re-serializes and exports as before. Code written against the
    beta's pixel field sets `exit_fraction: Some(0.5)` for the bar's
    middle; `drag_link_exit`'s third argument is now the drawn length
    (required) rather than an optional clamp. Tests
    (`range_bars_render.rs`):
    `the_layout_stores_each_links_exit_toward_its_predecessors_end`,
    `links_draw_and_pick_under_their_bars_in_any_order`,
    `many_links_lay_out_draw_and_pick`,
    `a_stored_exit_keeps_its_fraction_through_zoom_and_resize`, the updated
    `dragged_link_exits_move_the_trunk_and_snap_back`; model tests
    `the_chosen_exit_sits_toward_the_predecessors_end`,
    `link_exit_offsets_set_drag_snap_and_share_their_trunk`,
    `link_exit_drags_are_fractions_of_the_drawn_length`,
    `range_links_round_trip`,
    `link_series_draw_before_their_bars`,
    `a_chart_with_range_links_takes_the_timeline_frame`; the browser test
    `default_config_for_series_json_frames_each_family`.
- **Range links fit and draw without their own columns**
  ([#405](https://github.com/shim9610/figgy/issues/405),
  [#406](https://github.com/shim9610/figgy/issues/406)). No value, API or
  wire form changes.
  - A fit of a chart with a `RangeLinks` series (`fit_ranges`,
    `fit_config`, `fit_config_scoped`, `fit_y_axes_config` and the browser
    product's `fit_ranges()`) no longer fails with `unknown column id: `:
    links read no column, so they add nothing to the fit, which is the
    fit of their bars. A route leaves its bars' extents only by fixed
    pixel amounts (its chevron, lead, tip gap and stroke), as a marker
    or a stroke does, and no column statistic holds those. Tests:
    `a_fit_with_range_links_is_the_fit_of_their_bars`,
    `fit_ranges_with_range_links_is_the_fit_of_their_bars`.
  - A frame that leaves a link series' bars out while their pipelines
    compile in a browser (#299) no longer fails with `unknown column id: `:
    the links draw nothing in that frame and appear with their bars, so
    `first_frame_ready()` settles with both. Tests:
    `links_whose_bars_are_not_in_the_pass_draw_nothing_until_the_bars_draw`,
    `a_cold_frame_with_links_ready_before_their_bars_does_not_fail`.
- **Range link fixes and playground picks**
  ([#357](https://github.com/shim9610/figgy/issues/357),
  [#381](https://github.com/shim9610/figgy/issues/381)). Appearance and
  interaction only: no value or wire form changes. Two Rust signatures
  gain a field or argument (the migration is below).
  - A range link's route lengths follow the export scale: the gap before
    the chevron's tip (1.5 px), the least last leg that moves a tight
    link's exit back (4 px) and the same-row test (0.5 px) are logical
    pixels, scaled like the stroke, head, inset and corner. A link whose
    successor starts soon after its predecessor exported at 2x is now the
    1x link scaled; at 1x nothing moves. Test:
    `a_tight_link_at_2x_is_the_1x_link_scaled`.
  - Browser product: dragging a link's exit follows the pointer on an
    inverted value axis (`bottom_x.inverted` for horizontal bars,
    `left_y.inverted` for vertical ones, or the overlay's or subplot's own
    axis). Test: `range_link_drags_follow_the_value_axis_on_screen`.
  - A link exit drag stops at the predecessor's drawn end, so dragging back
    responds at once (before, the stored offset grew past the bar unseen).
    The CPU holds no row values, so the length comes from the pick: a
    range bar hit carries its drawn length and a range link hit its
    predecessor's, in display pixels, in the new
    `PickedData::HistogramBin::extent_px: Option<f32>` (`None` for every
    other bin). It is read in the existing typed pick kernels
    (`pick_range_bar`, `pick_range_links`) and returned in their existing
    result, so there is no new readback. It is a display parameter, not data.
    `RangeLinkSeries::drag_link_exit(index, along, length)` takes the length
    in logical pixels (`extent_px` divided by the display scale). Since the
    exit is stored as a fraction of that length (the `exit_fraction` entry
    above), a drag without a length is rejected.
    Browser product: `pick_data`'s `histogram_bin` hit carries
    `extent_px`, and `press_range_link(series_id, index, extent_px)` takes
    it (left out, the drag moves nothing). Tests:
    `link_exit_drags_are_fractions_of_the_drawn_length`,
    `link_picks_report_the_predecessors_drawn_length_and_the_drag_stops_there`.
    **Migration:** a `PickedData::HistogramBin { .. }` literal adds
    `extent_px: None`, and a pattern that names every field adds
    `extent_px` or `..`; `drag_link_exit(index, along)` becomes
    `drag_link_exit(index, along, Some(length))` with the hit's length.
    JavaScript callers of `press_range_link(series_id, index)` pass
    `hit.extent_px` as the third argument.
  - Playground: a Cartesian scene draws its registered chart through
    `prepare_registered` / `prepare_monotonic` into a viewport texture at
    the chart's display placement, so the ink masks a pick reads are
    recorded and point picks hit again (they always missed since #381).
    The selftest picks a point on a general and a monotonic scene.
- **Grotrian transition colours and label knockout**
  ([#357](https://github.com/shim9610/figgy/issues/357)). Appearance only:
  no value is rewritten.
  - New `Transition.color: Option<Color>`, an arrow colour set by the host.
  - New `TransitionArrowStyle.color_by_wavelength: Option<SpectralColors>`
    with `SpectralColors { unit: WavelengthUnit, ultraviolet, infrared }`
    and `WavelengthUnit { Nm, Angstrom, Um }`. Inside 380–750 nm (after
    converting from `unit`) an arrow takes the spectral colour of its
    `wavelength`: the standard piecewise approximation, gamma 0.8, falling
    off over 380–420 and 700–750 nm. Outside the band it takes the UV or
    IR colour. `SpectralColors::default()` (`helpers`) is nanometres, a
    violet-grey UV and a warm-grey IR. `wavelength` is never rewritten.
  - **Precedence:** `Transition.color`, then the wavelength, then
    `color_by_value`, then `TransitionArrowStyle.color`.
  - A label formatted from `wavelength_labels` takes its arrow's own colour
    (from the host or the wavelength) as it is. When that colour reads
    below 4.5:1 against the chart side its ink implies, the label is drawn
    with a 1 px glyph outline (near-black on a light chart, near-white on a
    dark one), so the hue stays true and the edge carries the contrast. A
    label that passes stays plain, and a host `label` keeps its colour.
  - **Glyph outlines** (new text path, approved on #357). New
    `PlacedText.outline: Option<TextOutline { color, width }>` (logical px,
    draw-time only, never serialized). The raster strokes each glyph with
    zeno under the fill, with the stroke width in the glyph-mask cache key;
    SVG writes `stroke`, `stroke-width` and `paint-order="stroke"` on the
    glyph; PDF strokes the glyph's path before filling it. Extents and hit
    boxes do not include the outline. A Rust `PlacedText { .. }` literal
    adds `outline: None`.
  - New `TransitionArrowStyle.label_knockout: bool`: every shaft is broken
    where it passes under a drawn transition label's glyph ink, each
    glyph's tight box grown by 1.5 px (a gap, not a halo); a shaft that
    only crosses a label's empty corners or spaces stays whole. The boxes
    come from the new `MeasureText::ink_boxes` (default: the block's
    rectangle), which the renderer answers from the placement it draws.
    Arrowheads are not cut. The pick keeps the whole arrow, so both sides
    of a gap hit; the picked highlight, PNG, SVG and PDF draw the gap. A
    document that omits it reads `false`; `EnergyLevelSeries::default()`
    (`helpers`) starts with it on.
  - All three fields are omitted while unset, so older documents read back
    byte for byte.
  - **Migration:** an exhaustive `Transition { .. }` literal adds
    `color: None`, and an exhaustive `TransitionArrowStyle { .. }` literal
    adds `label_knockout: false, color_by_wavelength: None`. A
    `MeasureText` implementor needs no change (`ink_boxes` has a default).
  - Tests: `transition_colours_follow_their_precedence_and_labels_knock_out_shafts`
    (`energy_levels_render.rs`), `wavelengths_map_to_spectral_colours`,
    `a_shaft_is_cut_where_it_crosses_each_box`,
    `a_stroked_glyph_has_its_own_wider_mask` (`text_render.rs`).
- **Contour ink, sunburst separators and readable labels, Grotrian limit
  labels** ([#357](https://github.com/shim9610/figgy/issues/357), round
  2). Appearance only; no value, position or pick target moves, and
  stored documents read back unchanged.
  - **Contours without a theme.** `SeriesConfig::contours` draws its
    isolines in a dark ink (`#262626`) instead of palette blue, which was
    hard to see on a chart without a theme. `.color(c)` and the themes
    recolour them as before.
  - **Sunburst and radial default.** `RadialStyle::default()` and
    `RadialChart::default()` (`helpers`) are now `RadialStyle::sunburst()`:
    the documented flat look with a 1 px white rim and separators, so the
    segments and rings of a chart without a theme stay apart.
    `RadialOutline::default()` and every serde default are unchanged, so a
    document that omits the style draws as before.
  - **Inside labels are placed where they fit, with a readable
    minimum.** An inside radial label slides along its arc (from the
    bisector towards the top or bottom of a wide segment) and, on a flat
    chart, reads upright (bottom to top) when that fits it larger. Before,
    a horizontal label on the bisector of a wide segment at the side of a
    thin ring was held to the ring's thickness ("Renewables 46%" on the
    inner ring of a three-ring sunburst drew at about 12 px; it now draws
    upright at its full size). A label is never drawn below 12 logical
    pixels (or the chart's `font_size` when that is smaller). One that
    would be moves outside with a leader when its slice is on the
    outermost ring or on a pie or donut: the circle makes room for it, and
    it is hit, selected, outlined and dragged as an outside label. On an
    inner sunburst ring no leader reaches past the outer rings, so it is
    hidden: not drawn, no hit region. Raster, SVG, PDF and the hit map
    read one placement. Before, labels such as "Oil 8%" were drawn at
    about 7 px. Documents written before draw their inside labels at the
    new places and sizes.
  - **Pulling inner-ring labels out of a sunburst.** New
    `RadialChart::inner_label_fallback: InnerLabelFallback` (`Hide`, the
    default, or `Outside`; omitted from JSON while `Hide`). With `Outside`,
    an inner-ring inside label too small to read is drawn outside instead
    of hidden: its leader crosses the outer rings, and it stacks with the
    outermost ring's outside labels in angle order without meeting them.
    It is a normal outside label for hover, selection, its outline, drag,
    export, serde and WASM. Migration: an exhaustive Rust literal of
    `RadialChart` names the field (or uses `..Default::default()`).
  - **Grotrian ionisation-limit labels.** A limit's label sits above its
    line, right-aligned. When that would leave the plot (a limit near the
    top of the energy range), it is placed just below the line, so it is
    not clipped. The level and transition labels keep clear of it as they
    do of a stroke. The host's `label_offset` still moves it from there.
  - **Grotrian transition labels stay inside the plot.** A wavelength
    label takes a spot the plot's edge would clip only when every spot
    along both sides of its arrow would be clipped; before, "728.1" in the
    He I diagram at 800 × 600 was cut at the left edge. Labels stay
    horizontal, as they always were.
  - **A crowded fan's wavelength labels stand in one aligned column.**
    Where every spot along a fan of transitions lies on another arrow or
    label (the Ar I 1s4/1s5 → 2p fan), the labels move out of the fan
    into one column beside it: one x, left-aligned, evenly spaced, in the
    order of their arrows from the top. Each label is joined to the middle
    of its own arrow by a thin leader in the arrow's colour. Before, the
    labels sat at different stops along the steep arrows and read as a
    slanted staircase on the arrows' ink. The column takes the side of
    the fan, and the height within it, where it and its leaders lie on
    the fewest strokes, labels and arrows, and only when that beats the
    labels' places along the arrows. The leader is part of its label: the
    label hits, selects and drags as before, and the leader follows it.
    A dragged label keeps its place in the column, moved by its offset.
    PNG, SVG and PDF draw the leader. No serialized field: a document
    draws its labels at the new places and reads back unchanged.
  - **Grotrian arrows spread along their levels and run parallel.** The
    transitions between the same two columns (a bundle) are ordered by
    where they lie across the bundle's mean direction, and each arrow
    takes the same offset from its level's centre at both ends. A
    bundle's arrows therefore keep one order at both ends, never cross,
    and run near-parallel, as in a textbook Grotrian diagram. Before, the
    ends meeting one level were spread only among themselves, so a bundle
    fanned out from a few points (the Ar I 2p → 1s4/1s5 fan). The ends
    stand `12` px apart, or an arrowhead plus one and a half shafts when
    that is wider, and are spread evenly over a stroke too short for that.
    Another bundle's ends on the same level are kept that far apart, and
    every end stays on its stroke. With the arrows apart, most wavelength
    labels find a free spot beside their own arrow, and the aligned column
    becomes the fallback it was meant to be. Appearance only: levels,
    labels and picks are unchanged, and each arrow is still picked as
    drawn.
  - Tests: `bundled_arrows_spread_along_their_levels_without_crossing`
    (`energy_levels_render.rs`), `contours_draw_in_dark_ink` (`helpers/series.rs`),
    `the_host_default_separates_segments_and_rings`,
    `a_document_without_an_outline_reads_no_outline` (`radial.rs`),
    `a_limit_label_stays_inside_the_plot` (`energy_levels/mod.rs`),
    `transition_labels_stay_inside_the_plot_and_off_other_labels` (He, Ar
    and Cu at their own size and at 800 × 600 in the Gallery theme, 1x and
    2x), `a_crowded_fan_sets_its_labels_in_a_column_with_leaders`
    (`tests/energy_levels_render.rs`) and
    `crowded_radial_labels_prepare_and_remain_in_the_hit_map` (crowded
    inside labels move outside and stay hit and draggable at 1x and 2x)
    `inner_sunburst_labels_read_upright_or_hide`,
    `pulled_out_inner_labels_are_full_outside_labels`
    (`tests/radial_label_layout.rs`) and
    `the_inner_label_fallback_round_trips_and_is_omitted_while_hidden`
    (`radial.rs`).
  - **Migration:** a host that relied on `RadialChart::default()` drawing
    no outline sets `style.outline = RadialOutline::default()`.
- **One palette method on the SSOT, and one-time renderer fits**
  ([#357](https://github.com/shim9610/figgy/issues/357)). With no theme,
  every series of a multi-series chart drew in the same colour (palette
  blue; black before), because a constructor cannot know its index and
  nothing in the default flow coloured the list. Quiver charts built
  through the default flow drew 2 px specks, because only an explicit
  `fit_vector_scales` or `commit_auto_fit_all` wrote the auto scale.
  - **New:** `Config::apply_palette(&mut series, palette: &[Color])`.
    Series `i` takes `palette[i % len]` in every part its kind draws in a
    palette colour: the x-y line, markers, error bars and stems, the
    histogram fill, the series colour of category bars, box plots, range
    bars and radar series, vectors, ternary series, streamlines, parallel
    rows and monotonic channels. A field or mesh, an RGB image, an
    energy-level diagram and a Feynman diagram keep their colours and
    still take their index. The legends derived from the series (the base
    chart's, each overlay's and each subplot's) redraw their symbols. The
    layout is not touched, and an empty palette changes nothing.
  - `default::config_for_series` takes `&mut [SeriesConfig]` and applies
    `ColorCycle::DEFAULT`. The browser `apply_color_cycle(cycle)` goes
    through the same method, so its legend refresh now also covers
    overlays and subplots, and it leaves the kinds above in their colours.
  - **Removed:** `ColorCycle::color_unset` (added in an earlier 0.19 beta,
    never in a release). Its rule, "only series still in the starting
    colour", could not tell an unset colour from a chosen one.
  - **One-time fits.** `Renderer::register_chart` with a new chart's
    config (`LayoutState::Fitted`: `Chart::sized`, `Chart::placed`,
    `default::config_for_series`, the family presets) fits once:
    1. the axis ranges, by the `fit_ranges` path;
    2. the layout;
    3. the scale of every auto-scaled vector series;
    4. the stroke share of every energy-level series' column slots
       (`LevelStrokeStyle::slot_fraction`).

    The results are stored in the chart's config and series, and nothing
    refits them on its own. A `Fixed` config, such as every stored
    document, is registered exactly as given, as before. A new chart over
    a streamed source cannot be fitted (rule 8): it is refused with
    `ColumnNotResident`.
  - **Opt-outs:** `Renderer::register_chart_as_given(config, series)`
    registers any config without the fit, and `Chart::as_given(config)`
    creates a chart object without the layout fit of `Chart::new`.
  - `Renderer::fit_ranges(&mut chart, &mut series)` also fits the scale of
    every auto-scaled vector series from the fitted data area, so the
    default flow (`fit_ranges`, then export) draws visible arrows. The
    browser `fit_ranges()` stores the rescaled series.
  - **Grotrian slots.** The fit narrows an energy-level series'
    `style.level.slot_fraction`, never below 0.35 and never wider than
    stored, so its level labels fit their own column's lane instead of
    moving into the neighbour's. It lays the labels out at the stored
    share and at each twentieth below it, down to the share that leaves
    the widest fitting label room before the next column's strokes. It
    keeps the share with the fewest labels on (or within a label gap of)
    another column's ink, on a limit line or on another label, then the
    fewest labels moved to the other side or onto a leader, then the
    widest. A second fit keeps the result. He I (0.65 at its own size, 0.5
    at 800 × 600 with the Gallery sizes) and Cu I at its own size (0.5)
    draw every level label beside its own stroke with room before the next
    one; Cu I at 800 × 600 keeps 0.7, where its widest ²P° labels do not
    fit the gap at any share and a narrower one draws more labels on
    other ink. A `Fixed` document
    and `register_chart_as_given` keep the stored share, and
    `fit_ranges` applies the same fit.
  - `VectorStyle::auto_scale` is consumed by the first fit.
    `fit_vector_scales`, and through it `register_chart`, `fit_ranges` and
    `commit_auto_fit_all`, turns it off after writing the scale, so the
    stored scale stays through later fits. A field of zero vectors keeps
    the flag. Before, the flag stayed on and every whole-chart fit
    rewrote the scale.
  - Documents written before this change parse, read back and draw the
    same. No serialized field is added.
  - **Migration:**
    - `ColorCycle::DEFAULT.color_unset(&mut series)` becomes
      `config.apply_palette(&mut series, ColorCycle::DEFAULT.colors())`.
      Unlike `color_unset`, it colours every palette-coloured series. Set
      a host colour after it.
    - `default::config_for_series(&series)` becomes
      `config_for_series(&mut series)`.
    - `renderer.fit_ranges(&mut chart, &series)` becomes
      `fit_ranges(&mut chart, &mut series)`.
    - A host that sets ranges on a `Chart::sized` chart and then registers
      it calls `register_chart_as_given`, or the registration fits the
      ranges to the data. A streamed chart built from `Chart::sized` is
      also registered with `register_chart_as_given`.
    - A host that relied on `auto_scale` staying on calls
      `style.auto_scale = true` before the next fit.
  - Tests: `apply_palette_gives_series_i_colour_i_and_redraws_the_legend`
    (`helpers/series.rs`), `the_series_take_the_default_palette_in_order`
    (`helpers/default.rs`), `registration_fits_a_new_chart_once`,
    `fit_vector_scales_sizes_auto_scaled_arrows_to_their_spacing`,
    `the_installed_auto_fit_sizes_auto_scaled_arrows`
    (`tests/candidate_fit.rs`), `fit_ranges_sizes_auto_scaled_arrows`
    (`tests/helpers.rs`), `registration_fits_the_level_slots_once`
    (`tests/energy_levels_render.rs`), and `palette_presets.rs` through the
    default flow.
- **Parallel coordinates and sunburst defaults** ([#357](https://github.com/shim9610/figgy/issues/357),
  items 8 and 9). Appearance only; no value, position or pick moves.
  - `ParallelOptions` gains `names_on_top` (the axis names above the plot)
    and `label_backdrop` (a box behind every parallel tick label). Both are
    additive keys, omitted while `false`/`None`, so older documents read
    back and draw unchanged. Migration: a Rust struct literal of
    `ParallelOptions` adds `names_on_top: false, label_backdrop: None` (or
    `..Default::default()`).
  - New preset `default::default_parallel_config()`: names on top, white
    label backdrops, light axes with outward major ticks and no minor
    ticks, no grid and no frame. It is `LayoutState::Fitted`, so the chart
    made from it is created with room for the names.
  - `ParallelTheme` gains `label_backdrop` and `line_opacity` (serde
    defaults `None`). The family members set the backdrop to their paper at
    0.8 and the rows to 0.5 opacity, and their colourbar grows to 0.6 of
    the plot at 14 px. Palette contents are unchanged.
  - New preset `RadialStyle::sunburst()`: flat, with a 1 px white rim and
    separators between every node and ring. The Gallery radial member
    tints descendants from their branch (`child_tint` 0.22), as cool
    slate does.
  - Fix: an inside radial label is fitted in its sector's own frame (along
    and across the bisector, corners inside the rim) instead of bounding
    both sides by the smaller of the arc and the ring thickness. Labels at
    the top and bottom of thin sunburst rings keep their size, and labels
    that ran past the rim now fit inside it.
- **A new chart is created with its layout fitted**
  ([#357](https://github.com/shim9610/figgy/issues/357)). A chart drawn
  without `fit_layout()` kept the default margins, so an 800 × 600 line
  chart with axis titles drew its y title over `-0.600` tick labels.
  `Config` has `layout_state` (`LayoutState`): `Fixed` (the default and the
  value of every document without the key, drawn exactly as stored) and
  `Fitted` (the chart keeps the layout fitted to what it holds). The
  layout is fitted when a chart object is created and when a chart edit
  changes what it holds, never when it is drawn or exported:
  - `Chart::sized`, `Chart::placed`, `default::config_for_series`,
    `default::default_parallel_config` and a categorical, box plot or radar
    document converted with `text_sizes` and no explicit data area are
    `Fitted`. `Chart::new(config)`, `Renderer::register_chart` and the WASM
    kernel fit a `Fitted` config when they create the chart
    (`layout::auto_layout` with `CpuTextMeasure`); a `Fixed` one is kept as
    given, and `Config::default()` stays `Fixed`.
  - The chart methods that edit it (`with_title`, the axis titles, ranges
    and fits, legend, overlays, units, `set_area`, themes,
    `with_axis_range_change`, `with_decoration_change`), the registered
    chart's config edits (`set_chart_config`, view and range fits) and the
    kernel's setters fit a `Fitted` layout again as part of the edit. An
    edit through `Chart::config_mut()` is not fitted: call `fit_layout()`
    after it.
  - A successful `Config::nudge` (every decoration drag and plot-area drag
    or resize) and `Config::fit_to_data_area` set `Fixed`, so no later edit
    undoes the user's layout. Monotonic charts are registered and kept
    `Fixed` (M4).
  - Draws (`prepare`, `prepare_registered`, `WindowedRenderer::draw*`, the
    kernel's `frame()`) and exports draw the stored config as it is and
    write nothing; they take `&Chart` as before.
  Documents written before the key draw and export the same image.
  Migration: an exhaustive `Config { .. }` pattern or literal names
  `layout_state`; a host that sets margins of its own on a `Fitted` chart
  sets `layout_state = LayoutState::Fixed` with them, or the next chart
  edit fits them again.
- **Documents built in Rust draw the Cartesian text sizes**
  ([#357](https://github.com/shim9610/figgy/issues/357)). The categorical,
  box plot and radar readers drew every text at their one `font_size` (14 px)
  and the title at 1.5 × it (21/14/14/14 px against the Cartesian 28/22/18/14):
  a preset difference of the converters, not of the rendering. The three
  documents have `text_sizes: Option<DocumentTextSizes>` (title, axis
  title, tick label, legend). Without it (the key absent, every document
  written before) the converters draw as before; the Rust `Default` sets
  `DocumentTextSizes::CARTESIAN`, and a converted document with
  `text_sizes` and no explicit data area is `LayoutState::Fitted`: its
  chart is created with its layout fitted. `font_size` keeps its serde default of 14. The Gallery theme's
  document chrome (category bars, box plot, radar) takes the gallery sizes
  26/18/16 and the documented 14 px legend instead of 27/18/18/18.
  Migration: an exhaustive literal of `CategoricalChart`, `BoxPlotChart`
  or `RadarChart` names `text_sizes` (`None` keeps the former sizes).

- **Text looks the same at every scale** ([#357](https://github.com/shim9610/figgy/issues/357)).
  A 2x (or any scale) export or display is the 1x drawing scaled; before,
  text was hinted or not by its pixel size, and the layout read the
  hinted outlines, so the same label sat and snapped differently at 1x
  and 2x. Appearance only; no value, data position or pick moves.
  - Glyphs are hinted only in a 1x drawing: base text up to 32 px there,
    and never a glyph at a script position (a superscript or subscript
    segment, a Unicode script character, a math leaf in script style).
    Every other display or export scale draws unhinted outlines: grid
    fitting snaps a glyph differently on each pixel grid, so hinting at
    two scales could not keep 2x the 1x drawing scaled. One decision
    (`glyph_hinting`) serves the canvas, SVG and PDF.
  - The layout measures unhinted outlines (advances, ascent, descent and
    ink extents), so label, title and band positions do not depend on the
    scale; hinting changes pixels only.
  - The math layout keeps script shifts and fraction, radical, operator
    and limit offsets fractional instead of rounding them to device
    pixels.
  - The segment font sizes of category labels and group headers now scale
    with an export or display scale, as every other rich text does.
  - What moves in pixels, documents written by earlier releases included:
    text in displays and exports at other scales than 1x is drawn
    unhinted (before, up to 32 drawn pixels was hinted), scripts render
    slightly softer (on the affected labels a mean
    colour difference over the inked pixels of at most 25 of 255, the 99th
    percentile at most 186, the script edges moving within a pixel), and
    labels whose position follows their ink extents move by a fraction of
    a pixel. A stored layout is drawn as stored; a layout fitted again
    (`fit_layout`, a `Fitted` chart's edit) may take a pixel more where a
    band holds unhinted ink (the default chart's x bands are 11 and 26 px
    instead of 10 and 25 px).
- **One layout fit is a fixed point** ([#357](https://github.com/shim9610/figgy/issues/357)).
  `layout::auto_layout` (and so `fit_layout`, a theme and every fit of a
  `Fitted` chart) now repeats laying out each chart and lining up the
  subplot grid until a round changes nothing, at most the 8 rounds its
  chart passes take. Before, the grid alignment ran once after the charts
  were laid out: a band it raised changed a plot's size and so the labels
  that chart holds, and fitting the result again could move a band or an
  axis title by a pixel (applying the `cool-slate` theme twice to a chart
  with broken axes did). Fitting twice now gives what fitting once gives,
  at every scale. A stored layout is drawn as stored; a layout fitted again
  may differ from the old fit by a pixel where the old one had not settled.
- **Grotrian (energy-level) default look** ([#357](https://github.com/shim9610/figgy/issues/357) item 10).
  Appearance only; values, positions and picks are unchanged, and a saved
  document draws as it did.
  - `AxisPreset::Grotrian` frames the energy axis alone, as NIST ASD and
    textbook term diagrams do: `left_y` keeps its line, outward ticks and
    labels; `bottom_x` keeps the term-column labels without a line or
    ticks; `top_x` and `right_y` draw nothing, unless `right_y` has a
    `unit` (a second energy unit such as cm<sup>-1</sup>), which then takes the
    energy axis' frame. It used to draw the boxed frame with outward ticks
    on the bottom and left. Migration: a host that wants the old frame
    applies `AxisPreset::BoxedOutward` and switches the grid off itself.
  - `EnergyLevelSeries::default()`, `EnergyLevelStyle::default()`,
    `LevelStrokeStyle::default()` and `TransitionArrowStyle::default()`
    (`helpers`) start with 3 px level strokes, a 2 px limit line and
    transition arrows with a 2.25 px shaft and a 13 × 10 px head (from
    2 px, 1.5 px, 1.5 px and 9 × 7 px). A series built from them writes
    its `style` in full. The serde defaults are unchanged: a document that
    omits `style` reads the earlier look. `WavelengthLabels::default()`
    writes its labels at 16 px (from 11); no document reads it.
  - `EnergyLevelTheme` gains `head_length` and `head_width`
    (`Option<f32>`, omitted when `None`): set, a theme writes the
    transition arrowheads; `None`, which a theme saved earlier reads,
    keeps each series' own. Every family's energy-level member draws
    3 px levels, a 2 px limit and 2.2 px arrows with 13 × 10 px heads, and
    sets one text scale: axis title 22, energy ticks 20, term-column
    labels 24, group headers 21, level labels 20, band and limit labels 19
    and wavelength labels 18 px (from 20/18/20/19/16/16/15). Migration: a
    Rust literal of `EnergyLevelTheme` adds the two fields.
  - The Grotrian examples (`nist_grotrian`, `nist_grotrian_gallery` and
    the playground's energy-level scenes, `support/grotrian_sets.rs`)
    write physics notation as host text: term symbols with a raised
    multiplicity, configurations with raised occupancies and J as a
    subscript, built from rich-text script segments (TeX `^{}` and `_{}`
    spans), never from Unicode super- or subscript characters, which
    figgy's own examples, presets and docs do not use (#357; #353's
    mapping stays for hosts that pass them). They derive each axis break
    from their own levels (`derived_break`: the widest empty energy
    range), as the item 13 decision keeps breaks the host's job.
- **Palette presets and a default colour cycle** ([#357](https://github.com/shim9610/figgy/issues/357)).
  `ColorCycle` gains five categorical presets from public palettes:
  `Tableau10` (d3-scale-chromatic, ISC), `Set2` and `Dark2` (ColorBrewer,
  Apache-2.0; this product includes color specifications and designs
  developed by Cynthia Brewer, http://colorbrewer.org/), `Plotly` and
  `HighContrast` (plotly.py `Plotly` and `Dark24`, MIT), beside `Balanced`
  (D3 category10 / matplotlib tab10) and `ColorblindSafe` (Okabe–Ito). New:
  `ColorCycle::DEFAULT` (`Balanced`), `ColorCycle::ALL`, `PRESETS`,
  `name()`, `from_name()`, and
  `Theme::with_palette(cycle)` / `RadialTheme::with_palette(cycle)`;
  `colors()` and `color()` are `const`. The browser `ColorCycle` enum has
  the same variants, `FiggyChart.theme_with_palette(name, cycle)` and
  `FiggyBoundedChart.apply_theme_with_palette(name, cycle)` select a preset
  through the themes, and `<figgy-chart>` forwards `theme_with_palette`.
  [USAGE.md](crates/renderer/USAGE.md#palette-presets) lists every source
  and licence.
  - **Default cycle.** The series constructors (`SeriesConfig::line`,
    `scatter`, `histogram`, `category_bars`, `box_plot`, `vectors`, ...)
    start a series in `ColorCycle::DEFAULT.color(0)` instead of black, and
    `Config::apply_palette` (above) gives series `i` the cycle's colour
    `i`. In the
    browser a new chart's cycle is `Balanced` instead of `Classic`, so
    `add_line_series` gives new series its colours in order. The colour is
    written into the series where it is created; the model has no unset
    colour, and loading or drawing a document never recolours it. Stored
    documents therefore read back and draw the same, black series included.
  - **Theme palettes.** Every family member's palette, range-bar state list
    and ternary region list holds eight or more distinct colours: a member
    designed with fewer (the Gallery line chart had 3, error bars 2,
    histogram 1, distribution 3, vector field 1, parallel 1) keeps its
    colours first and is filled from the presets, skipping colours close to
    one already in. Charts with up to the designed number of series look as
    before; further series no longer repeat colours.
  - **Migration.** A host that relied on constructors drawing black sets it:
    `.color(Color::BLACK)`. A browser host that relied on `Classic` calls
    `apply_color_cycle(ColorCycle.Classic)` first. A host that matched on
    `ColorCycle` exhaustively handles the five new variants. A test that
    compared a themed palette with its designed list compares the first
    entries. Tests: `presets_have_eight_distinct_colours_and_names`,
    `preset_values_match_their_sources` (`preset.rs`),
    `constructors_start_in_the_default_cycle` (`helpers/series.rs`), `every_member_palette_has_eight_distinct_colours`,
    `filled_palettes_keep_the_designed_colours_first`,
    `with_palette_selects_a_preset` (`helpers/theme/tests.rs`).
- **Removed unused and duplicate API** ([#341](https://github.com/shim9610/figgy/issues/341)).
  Public items with no caller, aliases and one-line twins of another entry,
  and builders only tests used are removed; serialized documents are
  unchanged (every field still parses and saves the same). Migration, by
  crate (removed name → replacement):
  - `figgy-model`:
    - `RadialMaterial`, `CategoryBarMaterial`, `BoxPlotMaterial` (also
      re-exported by the renderer) → `Material`.
    - `CategoricalChart`, `BarSeries`, `BoxPlotChart`, `BoxSummary`,
      `BoxPlotDirection`, `BoxPlotSeries`, `RadarChart`, `RadarTarget`,
      `RadarGridShape`, `RadarStyle` and `RadarSeries` lose their
      `#[deprecated]` attributes: they stay as the readers for documents
      written before 0.13, with no removal planned. An
      `#[allow(deprecated)]` that served them can go.
    - `Config::from_categorical_with_report(c)`,
      `from_boxplot_with_report(c)`, `from_radar_with_report(c)` →
      `Config::from_categorical_with_report_in(c, None)` (likewise
      `from_boxplot_with_report_in`, `from_radar_with_report_in`).
    - `FitStrategy::ProportionalScale` and `FitStrategy::Absorb(side)` →
      `FitStrategy::PreserveTitles`, the strategy every product path uses.
      An exhaustive `match` on `FitStrategy` has one arm.
    - `Config::resize_chart_area(area)` → set `config.chart_area` and check
      `config.data_area()`; `Config::resize_chart_area_scaled`,
      `Config::set_side_margin` and `Config::set_margins` →
      `Config::fit_to_data_area(target, FitStrategy::PreserveTitles)` with
      the data area the margins give.
    - `AxisOptions::data_value(shown)` → `axis.effective_unit()` and
      `unit.value(shown)`.
    - `Coordinates::from_options` and `Coordinates::is_cartesian` → build
      the variant and `matches!(c, Coordinates::Cartesian)`;
      `Config::ternary_mut` → `match &mut config.coordinates`.
    - `Config::nudge_x(e, m, dx)` / `nudge_y(e, m, dy)` →
      `Config::nudge(e, m, dx, 0.0)` / `nudge(e, m, 0.0, dy)`.
    - `resize::ALL_HANDLES` → list the eight `ResizeHandle` variants.
    - `MonotonicEnvelope::append_monotonic_ref` → `append_monotonic` on the
      typed source; `MonotonicEnvelope::aligned_mapping` → `mapping()` (the
      columns are aligned after every full call: `is_grid_aligned()`).
    - `MonotonicConfig::set_plot_background` and
      `MonotonicAxis::{set_major_spacing, set_minor_count, set_tick_lengths,
      set_line}` → edit the field on a `Config` copy and
      `MonotonicConfig::assign` it (refused when the mapping would move).
    - `default::{default_chart_title_options, default_axis_title_options,
      default_label_style_x, default_label_style_y,
      default_axis_options_colorbar, default_grid_options,
      default_chart_area}` → the field of `default::default_config()` (or
      of `default_colorbar_options().axis`, `default_config().chart_area`).
    - `chrome::axis_pixel_len(side, plot)` (public since 0.19.0-beta.1) →
      `chrome::axis_len(&side, plot)`, the same length.
  - `figgy-renderer`:
    - `data_render::{create_line_columnar_pipeline,
      create_scatter_columnar_pipeline,
      create_scatter_columnar_mapped_pipeline,
      create_errorbar_columnar_pipeline,
      create_errorbar_columnar_mapped_pipeline,
      create_bar_columnar_pipeline, create_bar_columnar_mapped_pipeline,
      create_field_columnar_pipeline, create_vector_pipeline,
      create_scatter_style_map_bind_group_layout,
      create_errorbar_style_map, create_bar_style_map,
      create_point_value_map_bind_group, render_textured, make_uv_gradient,
      update_style, line_strip_vertex_count, MESH_TABLE_HEIGHTS}` and
      `data_render::line_arc::{create_arc_scan_pipelines,
      create_arc_scan_pipelines_observed,
      create_arc_scan_pipelines_observed_async}`: no replacement. The
      renderer builds its pipelines from its own shader set; a host draws
      through `Renderer`. `create_per_point_style_map_bind_group_layout`,
      `create_scatter_style_map` and `create_bar_style_map_with_slots(device,
      layout, &[], overrides)` stay. The bar shader's `vs_main` and
      `vs_mapped` entries, which only the removed builders compiled, are
      removed with them, and `shader_pipeline_contract.json` is regenerated.
    - `Renderer::{texture_bind_group_layout, transform_bind_group_layout,
      style_bind_group_layout, line_pipeline, scatter_pipeline,
      errorbar_pipeline, bar_pipeline, bar_mapped_pipeline,
      quad_vertex_buffer}`: no replacement (renderer internals).
    - `GpuLedger::{end_submission, reset_peak}`,
      `GpuMemoryUsage::{external_bytes, total_creations}` and
      `gpu_memory::texture_desc_bytes` are test support now →
      `Renderer::end_gpu_frame`; `total_bytes() - pool_bytes()`; the sum of
      `creations_of(kind)`.
    - `Renderer::try_new_observed` → `Renderer::try_new`.
    - `WindowedRenderer::for_window_async_observed` /
      `for_window_blocking_observed` → `Renderer::for_window_async_observed`
      / `Renderer::for_window_blocking_observed`;
      `Renderer::for_window_minimal_async_observed(t, s, p, o)` →
      `Renderer::for_window_with_shader_set_async_observed(t, s, p,
      ShaderSet::Basic, o)`.
    - `WindowedRenderer::warm_up` / `warm_up_blocking` →
      `first_frame_ready` / `first_frame_ready_blocking`.
    - `axis_render::{try_raster_chart_to_rgba(c),
      try_raster_chart_layer_to_rgba(c, layer),
      try_raster_chart_layer_to_rgba_with_selection(c, layer, sel)}` →
      `try_raster_chart_layer_to_rgba_with_selection_at(c, layer, sel,
      scale)` with `AxisLayerKind::All`, `&[]` and `1.0` for the omitted
      arguments; `axis_render::draw_axes` → `draw_grid_layer` then
      `draw_decoration_layer`.
    - `PickedData::into_point` → match `PickedData::Point { .. }`;
      `Canvas::blit_mask` → no replacement (crate text path);
      `Chart::invalidate` → no replacement (the renderer tracks column
      changes itself).
    - The retained iced 0.14 / wgpu 27 integration source
      (`unsupported/iced_embed_wgpu27.rs`) is removed; USAGE.md states the
      status.
  - `figgy` (browser): `FiggyChart.warm_up()` and the element's `warm_up()`
    → `first_frame_ready()`; `FiggyChart.begin_stream_pick_point`,
    `begin_stream_pick_data`, `finish_stream_pick_point` and
    `finish_stream_pick_data` (which always rejected) are removed: stream
    picking stays disabled. The six `*-probe.html` pages are removed, and
    the unused `serde` dev-dependency.

- **Every `DataRenderType` variant wraps a struct** ([#341](https://github.com/shim9610/figgy/issues/341)).
  The ten kinds whose fields were written inline in the enum now wrap a
  named struct, as `Xy`, `Field`, `EnergyLevels`, `TriMesh`, `Feynman` and
  `MonotonicLine` already did. The fields, their docs and their defaults
  are unchanged, and the wire form is unchanged: `{"BoxPlot": {...}}` and
  the rest parse and re-serialize byte for byte. Breaking for Rust
  literals and patterns. Migration (old → new; every new struct is in
  `figgy_model::data_config` and re-exported at the crate roots):
  - `DataRenderType::Histogram { bar }` → `Histogram(HistogramSeries { bar })`.
  - `RgbImage { red, green, blue, range, shading, opacity }` →
    `RgbImage(RgbImageSeries { .. })`.
  - `Vector { components, style }` → `Vector(VectorSeries { .. })`.
  - `CategoryBars { color, style, labels, label_format, overrides }` →
    `CategoryBars(CategoryBarSeries { .. })`.
  - `BoxPlot { color, style, labels, outliers, overrides, violin, points }`
    → `BoxPlot(BoxSeries { .. })` (`BoxPlotSeries` stays the pre-0.13
    document reader).
  - `RangeBars { color, style, start, whiskers, color_by, progress,
    connector, slot_width, labels }` → `RangeBars(RangeBarSeries { .. })`.
  - `Radar { color, style, labels }` → `Radar(RadarPolygonSeries { .. })`
    (`RadarSeries` stays the pre-0.13 document reader).
  - `Ternary { c_column, scatter, line, region }` →
    `Ternary(TernarySeries { .. })`.
  - `Streamlines { line, arrows, color_map }` →
    `Streamlines(StreamlineSeries { .. })`.
  - `Parallel { columns, line, color_column }` →
    `Parallel(ParallelSeries { .. })`.
  - A pattern `DataRenderType::BoxPlot { .. }` → `DataRenderType::BoxPlot(_)`.
  - The borrowed views are removed; each accessor returns the struct:
    `render_type.category_bars()` → `Option<&CategoryBarSeries>` (was
    `CategoryBarsRef`), `box_plot()` → `Option<&BoxSeries>` (`BoxPlotRef`),
    `range_bars()` → `Option<&RangeBarSeries>` (`RangeBarsRef`), `radar()`
    → `Option<&RadarPolygonSeries>` (`RadarRef`), `streamlines()` →
    `Option<&StreamlineSeries>` (`StreamlinesRef`) and `parallel()` →
    `Option<&ParallelSeries>` (`ParallelRef`). The views' fields read the
    struct's own fields: an `Option<&T>` field is now `Option<T>` (use
    `.as_ref()` or `.as_deref()`), `overrides` is the stored
    `Option<Vec<_>>` (use `.as_deref().unwrap_or_default()` for the slice
    the view gave), and `style`, `labels`, `start` and `line` are fields,
    not references. `RadarRef::{line_style, scatter_style}`,
    `RangeBarsRef::extra_columns` and `BoxPlotRef::{ragged_columns,
    plain_columns, draws_boxes}` are methods of the structs.
  - With the `helpers` feature, `helpers::RangeBarsParts` and
    `helpers::BoxPlotParts` are removed: `SeriesConfig::style_range_bars`
    and `style_box_plot` hand the closure `&mut RangeBarSeries` /
    `&mut BoxSeries`, so `*parts.slot_width = w` becomes
    `parts.slot_width = w`.

<a id="release-0190-model"></a>

### Model (`figgy-model` 0.13.0)

- **`SeriesConfig` and the series kinds are sealed for growth** ([#551](https://github.com/shim9610/figgy/issues/551), phase 2). No wire form changes: every document parses, re-serializes and exports as before. These structs are `#[non_exhaustive]`, so a 0.19.x patch can add a field to them without breaking a host: `SeriesConfig`, `XySeries`, `ErrorBars`, `Stem`, `PointColorMap`, `PointSizeMap`, `FieldSeries`, `MatrixRef`, `FieldFillConfig`, `ContourConfig`, `ContourLabelConfig`, `RgbImageSeries`, `VectorSeries`, `StreamlineSeries`, `StreamlineArrows`, `HistogramSeries`, `CategoryBarSeries`, `CategoryBarSeriesLabels`, `CategoryBarOverride`, `BarGroups`, `RangeBarSeries`, `RangeWhiskers`, `RangeTotal`, `RangeStateStyle`, `RangeProgress`, `RangeConnector`, `RangeLink`, `RangeLinkSeries`, `BoxSeries`, `BoxPlotSeriesLabels`, `BoxPlotOverride`, `Violin`, `ViolinHalf`, `BoxPoints`, `TernarySeries`, `ParallelSeries`, `RadarPolygonSeries`, `RadarSeriesLabels`, `LineOffsets`, `MonotonicLineSeries`, `MonotonicAppend`, `TriMeshSeries`, `MeshValues`, `EnergyLevelSeries`, `EnergyLevel`, `IonizationLimit`, `LevelBand`, `EnergyLevelStyle`, `LevelStrokeStyle`, `LevelBandStyle`, `TransitionArrowStyle`, `SpectralColors`, `WavelengthLabels`, `FeynmanSeries`, `FeynmanVertex`, `Propagator`, `MomentumArrow`, `FeynmanStyle`, `FeynmanPicked` and `FeynmanLayout`.
  - Each has a `with_<field>` setter per field, taking and returning `self`, and a constructor. A type whose every field has a documented default has `new()`, which builds without the `helpers` feature and returns what `Default` (still behind `helpers`) returns. The others take the fields that have no natural default: `SeriesConfig::new(series_id, x_column, y_column, render_type)`, `XySeries::new(scatter, line)` with the shortcuts `XySeries::scatter(style)` and `XySeries::line(style)`, `ErrorBars::new(x, y, style)`, `FieldSeries::new(matrix)`, `MatrixRef::new(columns, orientation)`, `ContourConfig::new(levels, line)`, `VectorSeries::new(components)`, `HistogramSeries::new()`, `CategoryBarSeries::new(color)`, `RangeBarSeries::new(color, start)`, `BoxSeries::new(color)`, `TernarySeries::new(c_column)`, `TriMeshSeries::new(triangles, values)`, `EnergyLevel::new(id, column, energy)`, `MonotonicLineSeries::new(group, channel, line)`, `MonotonicAppend::new(sliding)` (or `MonotonicAppend::sliding()` / `growing()`), and so on; the constructors that existed (`FeynmanVertex::new`, `Propagator::new`, `RangeLink::new`, `Violin::new`, `BoxPlotOverride::new`, `CategoryBarOverride::new`) are unchanged. Column ids and other string fields take `impl Into<String>` in the constructors. The `helpers` constructors (`SeriesConfig::line`, `scatter`, `histogram`, …) and modifiers work as before.
  - Migration: a struct literal outside `figgy-model` becomes a constructor chain; a literal with a base (`..other`) chains from the base, and an exhaustive pattern adds `..`. For example

    ```rust,ignore
    // Before
    let series = SeriesConfig {
        series_id: "sin".into(),
        source_id: None,
        label: None,
        x_column: "x".into(),
        y_column: "y".into(),
        z_column: None,
        render_type: DataRenderType::Xy(XySeries {
            scatter: None,
            line: Some(line),
            errors: None,
            stem: None,
        }),
    };
    let levels = EnergyLevelSeries { levels, ..EnergyLevelSeries::default() };
    let DataRenderType::Histogram(HistogramSeries { bar }) = &series.render_type else { return };

    // After
    let series = SeriesConfig::new("sin", "x", "y", DataRenderType::Xy(XySeries::line(line)));
    let levels = EnergyLevelSeries::new().with_levels(levels);
    let DataRenderType::Histogram(HistogramSeries { bar, .. }) = &series.render_type else { return };
    ```
- **`Config`'s option structs are sealed for growth** ([#551](https://github.com/shim9610/figgy/issues/551), phase 3). No wire form changes: every document parses, re-serializes and exports as before. These structs are `#[non_exhaustive]`, with a constructor and a `with_<field>` setter per field: `DataSelectionsConfig`, `PolarOptions`, `AxisBreaks`, `SketchOptions`, `MilkywayOptions`, `ConstellationOptions`, `PlainNumberFormat`, `AutoNumberFormat`, `TimestampLabelFormat`, `ParallelOptions`, `ParallelAxis`, `TernaryOptions`, `TernaryRegionStyle`, `View3d`, `SurfaceStyle`, `SurfaceWireframe`, `Category`, `CategoryGroup`, `CategoryGroups`, `CategoryBands`, `LabelStyle`, `AxisTitleOptions`, `ChartTitleOptions`, `BoundedTitleOptions`, `DocumentTextSizes`, `ColorBarOptions`, `GridOptions`, `Legend` and `DecorationLayout`.
  - A type whose every field has a documented default has `new()`, which builds without the `helpers` feature and returns what `Default` (still behind `helpers`) returns. `ColorBarOptions::new()` is `default::default_colorbar_options()`. `LabelStyle` has `new_x()` and `new_y()`, the label styles of `AxisOptions::new_x()` and `new_y()`. The others take the fields that have no natural default: `CategoryGroup::new(label, first, last)`, `CategoryGroups::new(groups)`, `CategoryBands::new(fill)`, `BoundedTitleOptions::new(text)` and `DocumentTextSizes::new(title, axis_title, tick_label, legend)`. `Category::new` and `ParallelAxis::new` are unchanged.
  - `MonotonicUpdate` and `energy_levels::InsetMarkerParts`, results the model returns, are `#[non_exhaustive]`. `LevelPlacement`, the bundle the renderer places an energy-level series with, moved from `energy_levels` to the hidden `internal::energy_levels`: it is not a host API.
  - Migration: as for the series types above. For example, `Some(PolarOptions { clockwise: true, ..PolarOptions::default() })` becomes `Some(PolarOptions::new().with_clockwise(true))`, `Some(TernaryOptions {})` becomes `Some(TernaryOptions::new())`, and an exhaustive pattern on one of these structs adds `..`.
- **Annotations, layers, subplots, the radial chart and rich text are sealed for growth** ([#551](https://github.com/shim9610/figgy/issues/551), phase 4). No wire form changes: every document parses, re-serializes and exports as before. These structs are `#[non_exhaustive]`, with a constructor and a `with_<field>` setter per field: `Annotation`, `AnnotationLineStyle`, `ArrowStyle`, `BoxStyle`, `ShapeStyle`, `AnnotationLayer`, `OverlayLayer`, `Subplot`, `InsetAnchor`, `InsetMarker`, `RadialChart`, `RadialSlice`, `RadialSplit`, `RadialStyle`, `RadialOutline`, `RadialInteraction`, `RichText` and `RichSegment`.
  - A type whose every field has a documented default has `new()`, which builds without the `helpers` feature and returns what `Default` (still behind `helpers`) returns: `AnnotationLineStyle`, `ArrowStyle`, `BoxStyle`, `ShapeStyle`, `AnnotationLayer`, `OverlayLayer`, `InsetMarker`, `RadialOutline` and `RadialInteraction`. `RadialStyle::new()` is the host default style, `RadialStyle::sunburst()`, and `RadialChart::new()` is the documented chart in that style, as `Default` is. The others take the fields that have no natural default: `RadialSplit::new(slice_index, children, kind)`, `InsetAnchor::new(parent, frame)` and `RichText::new(segments, color, font_size, font)`. `Annotation::new(kind)`, `RadialSlice::new(label, value, color)`, `RichSegment::plain(text)` and `RichText::plain` are unchanged. `Subplot::new(config, series)` and its `with_link_x`, `with_link_y` and `with_text_scale` no longer need the `helpers` feature.
  - Results the model returns are `#[non_exhaustive]` as well: `AnnotationElement`, `MeasuredText`, `DecorationElement`, `SnapAreas`, `SnapGuides`, `TitleBand`, `TitlePlacement`, `MeasuredTitle`, `LegendWarning`, `LegendSymbolMismatch`, `SubplotIndexError`, `AngleMap`, `PolarGeometry`, `TernaryGeometry`, `BoxEdge`, `BreakKnot`, `AutoTickText`, `StyleParamSpec`, `TickPlan`, `PieceTicks`, `MathError`, `MathFrame`, `MathStep`, `TexError`, `SeriesUpload`, `ConvertedColumn`, `ConversionNote` and `ConversionReport`. Their fields stay public to read.
  - Migration: as for the series types above. For example, `RadialChart { slices, ..Default::default() }` becomes `RadialChart::new().with_slices(slices)`, `RadialStyle { material, ..chart.style.clone() }` becomes `chart.style.clone().with_material(material)`, `Subplot { config, series: vec!["a".into()], ..Subplot::default() }` becomes `Subplot::new(config, &["a"])`, and a pattern on one of these structs, such as `SubplotIndexError { index, count }`, adds `..`.
- **The enums that grow are `#[non_exhaustive]`** ([#551](https://github.com/shim9610/figgy/issues/551), phase 5). No wire form changes. A 0.19.x patch can now add a variant to them without breaking a host: `Material` (no longer documented as closed), `LayerRef`, `CellRef`, `AxisScale`, `ProbabilityScale`, `LogTickPolicy`, `DrawnPart`, `DecorationId`, `Element`, `SelectionOutline`, `ErrorRef`, `LineInterpolation`, `LineFill`, `LineStylePreset`, `SizeScale`, `CategoryBarMode`, `CategoryBarLabels`, `CategoryBarLabelFormat`, `RangeColor`, `BoxOutlierShape`, `BoxPlotLabels`, `ViolinBody`, `VectorComponents`, `VectorScale`, `VectorColorMap`, `GridLayout`, `FillMode`, `Shading`, `MeshValueLocation`, `RadarLabels`, `RadarMarker`, `RadialKind`, `RadialLabels`, `RadialLabelFormat`, `InnerLabelFallback`, `GridShape`, `PolarInterpolation`, `AngleUnit`, `Projection3d`, `LegendCorner`, `LegendEntryKind`, `TextAlign`, `CharSet`, `MathKind`, `MathStyle`, `FracStyle`, `OverUnder`, `Anchor`, `AnchorKind`, `AxisMap`, `AnnotationGeometry`, `AnnotationHandle`, `AxisBreakStyle`, `BreakMark`, `PieceSizing`, `LabelClearanceMode`, `CategoryBandEvery`, `ExponentNotation`, `CalendarStep`, `TimestampUnit`, `TimestampZone`, `TimestampLabelMode`, `TimestampTickPolicy`, `LooseRange`, `LogLadder`, `LayoutState`, `SubplotTextScale`, `ThemeScope`, `AxisPreset`, `UploadValues`, `BoxField`, `BoxColumn`, `ConversionNoteKind`, `ConvertedColumnRole`, `FeynmanHit`, `FeynmanLabelPart`, `ParticleLine`, `VertexMarker`, `TimeDirection`, `LevelHit`, `LabelPart`, `LevelRole`, `LevelView`, `LevelLabelSide`, `TransitionDirection`, `WavelengthUnit`, `PickedRow`, `MappingChange`, `MonotonicSourceRef`, `NudgeReject`, `FitStrategy`, `SnapTarget` and `PartOutline`.
  - The enums that are complete by nature stay exhaustive: `Side`, `CategoryBarDirection`, `BarOrientation`, `MatrixOrientation`, `AnnotationAxis`, `MathClass`, `VectorPivot`, `ViolinSide`, `Limits`, `AccentKind`, `NudgeResult`, `UnicodeScript`, `BarAlign`, `FractionalSecondDigits`, `MomentumSide`, `NoteAlign`, `ResizeHandle`, `TickVisibility`, `VertexRole` and `Weekday`.
  - The renderer meets a variant it does not know with the error its path already returns for an unsupported configuration, or by drawing, picking and fitting nothing for that item; it never panics.
  - Migration: a `match` on one of these enums outside `figgy-model` adds a wildcard arm (`_ => ...`). Code that matched `Material` exhaustively to notice new materials now takes a wildcard arm too.
- **Lists that grow are slices; `ColorCycle` is `#[non_exhaustive]`** (API review before the 0.19.0 tag). No wire form changes.
  - `ThemeFamily::ALL`, `ChartKind::ALL`, `ColorCycle::ALL` and `ColorCycle::PRESETS` are `&'static [Self]` instead of fixed-length arrays, as `ThemeFamily::NAMES` already was, so adding a family, a kind or a cycle no longer changes their type.
  - `ColorCycle` is `#[non_exhaustive]`, like the other enums that grow (#496).
  - `Config::expand` and `MeasureText::tick_plans` are `#[doc(hidden)]`: they name the hidden `Expansion` and `TickPlanCache`.
  - Migration: iterating one of these lists yields references: `for family in ThemeFamily::ALL` becomes `for &family in ThemeFamily::ALL` (or `ThemeFamily::ALL.iter().copied()`), and `ALL.into_iter()` becomes `ALL.iter().copied()`. A type written as `[ThemeFamily; 6]` (or `[ChartKind; 19]`, `[ColorCycle; 10]`, `[ColorCycle; 7]`) becomes `&'static [ThemeFamily]`; `len()`, indexing and `contains` are unchanged. A `match` on `ColorCycle` outside `figgy-model` adds a wildcard arm (`_ => ...`).
- **A monotonic line can fill to a baseline** ([#532](https://github.com/shim9610/figgy/issues/532)).
  - `MonotonicLineSeries` accepts `line.fill = Some(LineFill::ToBaseline(b))`; a fill to another series (`LineFill::ToSeries`) is still refused with `RuleKind::MonotonicFill`, whose message now reads "a monotonic series fills only to a baseline, not to another series".
  - The helpers `SeriesConfig::fill_to(b)` and `SeriesConfig::fill_color(c)` reach a monotonic line as well as an x-y line, and a theme's line `fill_opacity` styles its fill as it does a line's.
  - The legend mark of a filled monotonic line carries the band of its fill colour under the rule, as a filled x-y line's does.
  - Wire form: unchanged. The fill is the line's existing `fill` field, so documents written before read and write as before, and a filled monotonic series round-trips byte for byte.
  - Migration: nothing is required. Code that relied on `MonotonicFill` for a fill to a baseline now sees the series accepted.
  - Tests: `a_fill_to_a_baseline_is_accepted_and_to_a_series_refused`, `the_series_round_trips_byte_identically` (filled) and `a_filled_monotonic_line_carries_the_fill_band`.
- **Dashboard themes from one background-driven generator: light and dark** ([#530](https://github.com/shim9610/figgy/issues/530)).
  - One generator in the theme catalog derives every colour of a dashboard look from its page: the panel under the data (white on a light page, one OKLab lightness step lighter than a dark page), the ink (light or dark by the page's luminance, at least 4.5:1 against the page and the panel), the secondary text and tick labels (the ink mixed toward the page as far as 4.5:1 allows; the plan's floor is 3:1, and the theme matrix holds every `label_ink` to 4.5:1), a faint grid (the ink mixed 10 % into the panel), and a palette of eight saturated hues (blue, green, orange, purple, red, teal, pink, yellow: blue leads and yellow, which darkens to a mustard on a light panel, comes last) whose OKLCH lightness is moved until each reaches 3:1 against the panel. Rises are the green and falls the red. The colour maths (WCAG contrast, OKLab and OKLCH with gamut clipping) is a few pure functions next to the generator; no dependency is added.
  - `ThemeFamily::Dashboard` (`"dashboard"`) is now the generator on a near-white page `#F4F5F5` with white panels. Its look changes from #527: thin 1.5 px series lines without an area fill, a faint grid, smaller text (a 20 px title) and the new palette. #527 was in no release before 0.19.0, so no migration note applies.
  - New `ThemeFamily::DashboardDark` (`"dashboard-dark"`, last in `ThemeFamily::ALL` and `NAMES`): the generator on a near-black page `#111217` with panels `#191A1F`, otherwise as `dashboard`. Both families keep the Figgy Dashboard Sans roles of #527 and cover every chart kind and the radial chart.
  - The derived colours (page, panel, ink, tick labels, grid; palette blue, green, orange, purple, red, teal, pink, yellow):
    - `dashboard`: #F4F5F5, #FFFFFF, #212222, #6D6E6E, #E6E6E6; #3986E4 #2F9F3D #CA6800 #9D69D2 #E14754 #009A9A #C35AA4 #9E8400.
    - `dashboard-dark`: #111217, #191A1F, #DCDDE5, #82838B, #292A30; #6DADFF #5BC663 #FA8927 #C28EFB #FF7D80 #25C2C2 #EC7FCA #C9A800.
  - New `Theme::dashboard_on(background, kind)` and `RadialTheme::dashboard_on(background)`: the dashboard members derived from any page colour. The derivation is curated for neutral backgrounds; on a strongly saturated one the floors still hold but the result is not curated.
  - A theme does not own the title's horizontal placement (`ChartTitleOptions::offset_x` is layout it keeps) or the legend's corner (`Legend::corner`), so both dashboard families keep the centred title and the documented top-right legend.
  - Migration: `ThemeFamily::ALL` lists six families (a slice since the API review entry above), and an error message listing the family names ends with `dashboard-dark`. `ThemeFamily` is `#[non_exhaustive]`, so the new variant breaks no `match`.
  - Tests: `the_dashboard_generator_meets_its_contrast_floors` and `the_dashboard_palette_stays_distinct` (both presets and black, white, mid grey, navy and a saturated purple page), `the_dashboard_presets_are_the_generator_on_their_pages`, `the_earlier_families_keep_their_members` (digests of the four earlier families' members, taken before the change), and every test that sweeps `ThemeFamily::ALL`.
- **Themes can name a typeface, and the `dashboard` theme family** ([#527](https://github.com/shim9610/figgy/issues/527)).
  - New `helpers::theme::Typeface` (`title`, `heading`, `text`, `tick_labels`: `RichText.font` family names, `#[non_exhaustive]`, built with `new()` and `with_*`) and the optional fields `ChromeTheme::typeface` and `RadialTheme::typeface` (with `with_typeface`). A theme with a typeface writes the title family into the chart title and every subplot's title, the heading family into an energy-level chart's term columns and group headers, the text family into axis titles, the colourbar title, legend entries and the series labels the theme styles, and the tick-label family into axis and colourbar tick labels; without one, every chrome text takes `ChromeTheme::font` as before. A radial theme with one writes the text family into the chart's `font_family` and the title family into its title. `Typeface::dashboard_sans()` names Figgy Dashboard Sans: SemiBold titles, Medium headings and Regular otherwise (`Typeface::DASHBOARD_SANS`, `DASHBOARD_SANS_MEDIUM`, `DASHBOARD_SANS_SEMIBOLD`).
  - New theme family `ThemeFamily::Dashboard` (`"dashboard"`, last in `ThemeFamily::ALL` and `NAMES`), with a member for every chart kind and a radial member (#530, above, replaces the colours and sizes described here with its generated light look): an operations dashboard with white panels (`plot_background`) and a white legend card on a cool grey page (#EEF2F6), deep navy ink (#1B2430) and slate tick labels (#5B6676), one strong blue for the first series (#1F4E9A) followed by teal, amber, violet, sky and slate (filled from Tableau 10 and Dark2 as the other families are), green (#1A7F5A) rises and red (#C0392B) falls on range bars, a light hairline grid, blue colour maps, and its texts in Figgy Dashboard Sans. The other families set no typeface, so their output is unchanged.
  - Wire form: `typeface` is omitted when `None`, so a saved theme of another family serializes as before, and a theme saved before this field reads it as `None`.
  - Migration: `ThemeFamily` is now `#[non_exhaustive]`, as #496 makes the enums that grow, so a `match` on it outside `figgy-model` takes a wildcard arm and later families are not breaking; code that indexed `ThemeFamily::ALL` as a `[ThemeFamily; 4]` takes `[ThemeFamily; 5]`. An error message listing the family names now ends with `dashboard`.
  - Tests: `the_dashboard_family_sets_its_typeface_by_role`, `a_typeface_names_each_role_and_none_keeps_the_single_font`, `the_earlier_families_name_no_typeface` and `a_typeface_is_optional_on_the_wire`; every test that sweeps `ThemeFamily::ALL` covers the new family.
- **Each series is held to its own panel's 3D rules** ([#522](https://github.com/shim9610/figgy/issues/522)). `validate_series` (and the export's 3D check) read the 3D view of the figure's base panel for every series, so a stem, an image or another kind a 3D chart cannot draw was refused in a flat subplot next to a 3D base panel. Each series is now checked against the view of the panel that draws it (`Config::series_chart`): a stem in a flat subplot beside a 3D base is accepted, and one in a 3D subplot beside a flat base is still refused with `View3dStem`. No API or wire change.
- **Per-transition shaft width** ([#518](https://github.com/shim9610/figgy/issues/518)). `Transition::width_px: Option<f32>` sets one Grotrian arrow's shaft width in logical pixels, next to its `color` override (#357): finite and positive, else `validate` refuses the series with the new `RuleKind::TransitionWidth` (code `TransitionWidth`). `None`, the key absent in JSON, inherits `style.transition.width`, so every document parses, re-serializes byte for byte and draws as before. `Transition::drawn_width(&style)` is the one owner of the choice: the emit (raster and SVG/PDF export), the picked highlight (widened from it by `picked_width_scale`) and the stroke pick read it. The arrowhead and the arrows' ends keep the series' sizes, so the wavelength, the endpoints and the ordering do not move. `Transition` is now `#[non_exhaustive]` with a constructor, as #496 seals the document structs that grow: `Transition::new(id, lower, upper)` and a `with_<field>` setter per field.
  Migration: a `Transition { .. }` literal outside `figgy-model` becomes a constructor chain (`Transition::new("t", "a", "b").with_wavelength(Some(324.75)).with_width_px(Some(2.5))`), and a literal with a base (`Transition { wavelength, ..base }`) chains from it (`base.with_wavelength(wavelength)`); an exhaustive pattern adds `..`. JSON documents need nothing; the browser's `FiggyTransition` gains `width_px?: number | null`.
  Tests: `a_transition_width_override_wins_over_the_series_width`, `a_transition_width_round_trips_and_is_omitted_when_unset` and `broken_records_are_refused` (model); `a_transition_width_override_widens_only_its_shaft` (a 1 px series with two 2.5 px transitions: their shafts draw 2.5 px, the other two 1 px, every pixel away from the two is unchanged, the picked highlight widens the override, SVG strokes carry each width; 1x and 2x), `a_transition_pick_follows_its_effective_width`, `a_document_with_a_transition_width_round_trips_and_draws_the_same` and `a_transition_width_edit_redraws_a_registered_chart` (`energy_levels_render`).
- **The model's public surface is sealed for growth** ([#496](https://github.com/shim9610/figgy/issues/496), part of [#495](https://github.com/shim9610/figgy/issues/495)). No wire form changes: every document parses, re-serializes and exports as before.
  - **Enums that grow are `#[non_exhaustive]`**: `DataRenderType`, `ColorMap`, `ScatterShape`, `LabelFormat`, `AnnotationKind`, `Coordinates`, `PickedDataRef`, `DrawStyle`, `helpers::theme::ChartKind`, and the error enums `MonotonicError`, `LayoutError`, `TickError`, `ThemeError`, `MathErrorKind` and `TexErrorKind`. Closed sets whose docs say so (`Material`, sides, axis kinds and the like) stay exhaustive.
    Migration: a `match` on one of these outside `figgy-model` adds a wildcard arm (`_ => ...`); constructing and matching single variants is unchanged.
  - **Document structs that grow are `#[non_exhaustive]` and have constructors.** `Config`, `AxisOptions`, `CategoricalChart`, `BoxPlotChart`, `RadarChart`, the series sub-styles (`DataLineStyleConfig`, `DataScatterStyleConfig`, `DataScatterPointStyleConfig`, `DataErrorBarStyleConfig`, `DataErrorBarPointStyleConfig`, `DataBarStyleConfig`, `DataBarBinStyleConfig`, `CategoryBarStyle`, `BoxPlotStyle`, `ViolinStyle`, `BoxPointsStyle`, `RadarSeriesStyle`, `VectorStyle`) and every `helpers::theme` struct (`Theme`, `ChromeTheme`, `ColorBarTheme` (formerly `ColorbarTheme`), `GridTheme`, `GridLine`, `HighlightTheme`, `SeriesTheme`, `LineTheme`, `BarTheme`, `BoxTheme`, `TextLook`, `FieldTheme`, `VectorTheme`, `RadarTheme`, `RangeBarTheme`, `TernaryTheme`, `ParallelTheme`, `SurfaceTheme`, `EnergyLevelTheme`, `FeynmanTheme`, `RadialTheme`). Each has `new()`, which builds without the `helpers` feature and returns the value `Default` gives (`Config::new()` is `default::default_config()`), and a chainable `with_<field>(value)` setter per public field; `AxisOptions`, whose default depends on the axis, has `AxisOptions::new_x()` and `AxisOptions::new_y()` (`default_axis_options_x` / `_y`). Fields stay public to read and assign; the `helpers` constructors stay the documented way to build a chart. `DataScatterStyleConfig`, `DataErrorBarStyleConfig`, `DataBarStyleConfig` and `VectorStyle` defaults moved into the crate's single defaults source; their values are unchanged.
    Migration: a struct literal outside `figgy-model` (`DataLineStyleConfig { line_color, line_width: 2.0, ..Default::default() }`) becomes a constructor chain (`DataLineStyleConfig::new().with_line_color(line_color).with_line_width(2.0)`); a literal with a base (`..other`) chains from the base (`other.with_line_width(2.0)`), and an exhaustive pattern adds `..`.
  - **One owner per fact on `Config`.** The four fields with a resolving method are private: `coordinates` (read with `Config::coordinates()`, set with `set_coordinates` or the per-system `set_polar` / `set_ternary` / `set_view_3d` / `set_parallel`), `active_layer` (`active_layer()` applies the out-of-range fallback, `set_active_layer` stores the resolved layer), `bar_groups` (`effective_bar_groups()` is what draws; `bar_groups()` is the stored `Option<&BarGroups>`, `set_bar_groups` and `bar_groups_mut()` edit it) and `snap_to_guides` (`snaps_while_dragging()` and the new `set_snaps_while_dragging(bool)`). The wire form is unchanged: the keys and their omission rules are the same.
    Migration: `config.active_layer` becomes `config.active_layer()`, `config.active_layer = layer` becomes `config.set_active_layer(layer)` (or `with_active_layer(layer)` to store a layer before the overlays it names exist); `config.bar_groups = Some(groups)` becomes `config.set_bar_groups(Some(groups))`, `config.bar_groups.as_mut().unwrap()` becomes `config.bar_groups_mut()`, and a read of the stored value becomes `config.bar_groups()`; `config.coordinates` becomes `config.coordinates()` / `set_coordinates`; `config.snap_to_guides = Some(false)` becomes `config.set_snaps_while_dragging(false)`.
  - **Legacy reader types live in `legacy`.** `BarSeries`, `BoxPlotSeries`, `BoxSummary`, `BoxPlotDirection`, `RadarSeries`, `RadarTarget`, `RadarStyle` and `RadarGridShape`, the parts of the `CategoricalChart`, `BoxPlotChart` and `RadarChart` documents written before 0.13, moved to `figgy_model::legacy` (re-exported as `renderer::legacy`). The crate root no longer globs `categorical::*`, `boxplot::*` and `radar::*`: it exports `CategoricalChart`, `BoxPlotChart`, `RadarChart`, `MIN_RADAR_CATEGORIES` and the current types those modules re-export (`Category`, the `CategoryBar*` and `BoxPlot*` types, `BoxOutlierShape`, `RadarLabels`, `RadarMarker`, `RadarSeriesStyle`) by name. Released documents parse, re-serialize and export unchanged.
    Migration: `renderer::BarSeries` (or `renderer::categorical::BarSeries`) becomes `renderer::legacy::BarSeries`, and likewise for the other seven types; a `use renderer::radar::*` that needs `RadarSeries` adds `use renderer::legacy::*`.
  - **Internals are crate-private or live in the hidden `internal` module.** Items with no use outside the model are `pub(crate)`: the polygon helpers (`clip_polygon`, `polygon_area`, `polygon_contains`, `padded_polygon`, `padded_triangle`, `part_ink_distance`), the tick algorithms (`nice_linear_step`, `nice_log_step`, `minor_ticks`, `automatic_linear_spacing`, `range_in_spacing_units`, `spacing_advances_range`, `ladder_multiple`, `AxisOptions::compute_nice_ticks`, `LabelStyle::linear_tick` / `log_tick` and their siblings), the layout geometry helpers (`axis_cross`, `axis_offset`, `chart_title_placement`, `chart_title_placement_in`, `axis_title_offset_to_screen`, `screen_offset_to_axis_title`, `span_fraction`, `visible_colorbar_rect`), `PolarGeometry::spoke_direction` and `screen_angle_of`, the annotation label boxes, `ternary::component_side`, the bounded-source column-name formatters (`category_values_column`, `box_plot_record`, `box_plot_outliers`, `radar_values_column` and the `*_POSITIONS_COLUMN` names), 43 constants (`LEGEND_INSET`, `LEGEND_BORDER_WIDTH`, `INK_FRINGE`, `STROKE_GRAB_HALF_WIDTH`, `RING_GRAB_HALF_WIDTH`, `AXIS_LINEAR_TARGET`, `AXIS_LOG_TARGET`, `REFERENCE_DISTANCE`, `DISTANCE_RANGE`, `MAX_ANNOTATIONS`, the `MAX_*_CHARS` text limits and the rest) and the parts of `Config::validate_series` (`validate_category_bars`, `validate_box_plots`, `validate_radar`, `validate_range_bars`, `validate_range_links`, `validate_line_offsets`, `validate_view3d_series`, `validate_ternary_series`, `validate_parallel_series`, `validate_hexagonal_series`, `validate_tri_mesh_series`, `validate_rgb_image_series`, `validate_energy_levels`, `validate_feynman`, `validate_monotonic_series`, `validate_series_on_polar` and the per-series `validate_*_series` functions). What the renderer still needs is in one `#[doc(hidden)] pub mod internal`: `internal::chrome`, `internal::expand` and `internal::sink` (moved from the root), `internal::fields` (exhaustive borrowed views for the renderer's classifications), `internal::validate` (the series rules the renderer checks on its own paths) and `internal::LUT_LEN`. The root no longer re-exports `Sink`, `Slot`, `DrawnPart`, `PlacedText`, `ExpandedPanel`, `Expansion` or `LUT_LEN`; `renderer::sink` and `renderer::chrome` keep their paths.
    Migration: call `Config::validate_series(&series)`, which runs every sub-rule and returns a `ConfigError` (its `kind` is the `RuleKind` the sub-validator returned). A host that read one of the hidden constants keeps its own value. `model::sink::X` becomes `model::internal::sink::X`; renderer paths are unchanged.
  - **The monotonic cache is hidden behind the chart handle (rule M4).** `MonotonicEnvelope`, `MonotonicMapping`, `MonotonicGrid`, `VisibleSlice`, `MonotonicView`, `EnvelopeCell`, `CELL_POINTS` and `same_mapping` moved from `monotonic` to the hidden `internal::monotonic`; `MonotonicChartId` is the only way a host reaches a monotonic chart's envelope. `monotonic` keeps the source types, `MonotonicConfig`, `MonotonicAxis`, `MonotonicAppend`, `MonotonicUpdate`, `MappingChange` and `MonotonicError`. `MONOTONIC.md` describes the core as the renderer's.
    Migration: a host that built a `MonotonicEnvelope` itself registers a monotonic chart (`Renderer::register_monotonic_chart`) and drives it through the handle's `set_monotonic`, `append_monotonic`, `resize` and `fit_layout`.
  - **Errors.** `ConfigError` is `#[non_exhaustive]` and has accessors: `series_id()`, `field()`, `kind()` and `into_kind()` (the fields stay readable). `LayoutError` and `TickError` implement `Display` and `std::error::Error`. Every public validator that returned a bare `RuleKind` returns a `ConfigError` that names its field: the document readers (`CategoricalChart::validate`, `BoxPlotChart::validate`, `RadarChart::validate`, `RadialChart::validate`, `legacy::BoxSummary::validate`), the coordinate systems (`View3d::validate`, `Config::validate_view_3d`, `PolarOptions::validate`, `Config::validate_polar`, `TernaryOptions::validate`, `Config::validate_ternary`, `ParallelOptions::validate` / `validate_axis_count`, `Config::validate_parallel`), the axis parts (`AxisOptions::validate_unit`, `validate_breaks`, `validate_categories`, `CategoryGroups::validate`), `LineOffsets::validate`, `Config::validate_line_offset_layout`, `Annotation::validate`, `AnnotationLayer::validate`, `DecorationLayout::validate`, `BoundedTitleOptions::validate`, `TimestampLabelFormat::validate`, the series kinds and styles (`XySeries`, `Stem`, `PointSizeMap`, `FieldSeries`, `ContourLabelConfig`, `VectorStyle`, `StreamlineArrows`, `RadarSeriesStyle`, `BoxPlotStyle`, `CategoryBarStyle`, `BarGroups`, `TriMeshSeries`, `FeynmanSeries`, `EnergyLevelSeries`, `MonotonicLineSeries`) and the free `validate_streamline_series` and `validate_radar_series`, which name their series. Each error's `kind()` is the rule the validator returned before, so every sentence and `RuleKind::code` is unchanged.
    Migration: an exhaustive `ConfigError { .. }` literal or pattern adds `..` (hosts build none; the model does). A host that matched the `RuleKind` of one of these validators matches `error.kind()` (or maps with `.map_err(ConfigError::into_kind)`).
  - **Naming.** One spelling per concept. `helpers::theme::ColorbarTheme` is `ColorBarTheme`, as every other colour bar type is (`ColorBarOptions`, `ColorBarElement`); `ColorbarTheme` stays as a `#[deprecated]` alias for one release. The `boxplot` module and `data_config::box_plot` are one module, `box_plot`: it holds `BoxPlotChart` and re-exports every box plot series type, and the old `boxplot::*` paths stay as `#[deprecated]` aliases for one release. `ColorMap::sample` and `ColorMap::lut` are the only spelling of the ramp; the free `colormap::sample` and `colormap::lut` are gone. The `Column<T>` wrapper is gone: `Vec<T>` and slices already upload through `ColumnSource`. `RuleKind` variants keep their names (`FieldNeedsColorbar` and the like), since `RuleKind::code` is the stable string the browser branches on.
    Migration: `ColorbarTheme` becomes `ColorBarTheme`; `boxplot::X` becomes `box_plot::X`; `colormap::sample(&map, t)` becomes `map.sample(t)` and `colormap::lut(&map)` becomes `map.lut()`; `Column { data }` becomes `data` (a `Vec<T>`), `Column<T>` becomes `Vec<T>` and `column.data` becomes `column`.
- **Legend symbols are checked against the series they name** ([#483](https://github.com/shim9610/figgy/issues/483)). `legend::legend_symbol_mismatches(content, series, colormap)` lists each legend entry whose symbol names a `series_id` that no series has (`LegendMismatch::UnknownSeries`), draws other colours than that series' mark (`ColorDiffers`, every segment's `color` and `rule_band` against `series_symbol_segments`) or another mark in the same colours (`MarkDiffers`: glyph, rule, dash, stroke thickness, field width or segment count). Text styling is not part of the mark, and symbols that name no series are not checked. `Config::legend_warnings(series)` checks the base legend and every overlay and subplot legend and names each by its `LayerRef` (`LegendWarning`, whose `Display` is one line with the legend's `Config` path). These are warnings: `validate_series` accepts the chart as before and nothing is changed. New public types `LegendMismatch`, `LegendSymbolMismatch` and `LegendWarning`; no wire form changes.
  Tests: `legend::mismatch_tests` (a derived legend, an unknown id, a recoloured symbol, another mark, untagged and restyled symbols, 5000 entries and series, every legend of a chart, a JSON round trip of a mismatched legend).
- **Zooming a 3D chart in never pushes its box axes off the chart.** `Config::view_matrix` fitted the box at `view3d::REFERENCE_DISTANCE` (3) and then applied `View3d::distance` as a zoom about the data-area centre, so a distance below 3 magnified the box past the band reserved for the box axes' ticks, labels and titles, and the labels and titles placed past its edges left the chart area. A 1000 x 800 temperature surface with a right colourbar, camera azimuth -25, elevation 10 and distance 2.7 drew its z title ("Temperature (°C)") wholly off the left edge and cut its z labels. A distance below the reference is now fitted at that distance itself: the box keeps its fitted size, so every box-axis label and title stays inside the chart area. Zooming out (a distance above 3) is unchanged. Appearance change: a document with `view_3d.distance` below 3 draws its box at the size distance 3 gives. An orthographic view looks as it does at distance 3; a perspective view keeps the shorter distance's stronger foreshortening, within that fitted size. `Config::zoom_view` below 3 no longer enlarges the box. Documents keep their wire form and parse unchanged.
  Tests: `box_axis_text_stays_inside_the_chart_at_every_camera` (`surface_render`: azimuth -180 to 180 in steps of 5, elevation 5 to 60 in steps of 5, both projections, distances 1.2, 2, 2.7, 3 and 5; every box-axis tick label and title inside the chart area) and `the_z_title_is_drawn_at_a_short_camera_distance` (z title ink inside the chart at 1x and 2x at azimuth -25 / elevation 10 orthographic and azimuth -170 / elevation 5 perspective). `zoom_and_orbit_move_the_camera_and_clamp` now checks that zooming out shrinks the box and zooming in keeps its fitted size.
- **Decorations snap to guides while they drag** ([#440](https://github.com/shim9610/figgy/issues/440)). `HitMap::drag_snapped` moves an element through its own drag policy after snapping its drawn box, within `layout::SNAP_THRESHOLD_PX` (6 px on screen, divided by the display scale), to the chart and plot centres (`layout::SnapAreas`, `Config::snap_areas`), its own axis' centre lines (an axis title on a 2D, ternary or 3D box axis) and the edges and centres of the other snapping elements of the map that it does not carry. The snapped move is stored as the element's usual offset. The gesture state is one fixed-size `layout::DragSnap` the host keeps from press to release: it absorbs the pointer's travel while the element is held on a guide (so the element leaves the guide once the pointer moves past the reach), turns off for the gesture with `set_enabled(false)` (the Alt / Option modifier) and keeps the `layout::SnapGuides` of the last move, which `SelectionBox::with_snap_guides` hands to the selection overlay. Snapping elements (`Draggable::snaps`): the chart title, axis titles and tick label bands (not a polar chart's), the legend, the colourbar strip, labels and title, parallel axis labels, category group headers, overlay legends and titles, subplot decorations and inset frames, annotation text boxes and arrows and the radial chart's decorations. A colourbar strip and an inset frame do not snap to what they carry (`Draggable::snap_carries`). `Config::snap_to_guides: Option<bool>` turns it off (`Some(false)`); `None`, the key absent in JSON, is on (`Config::snaps_while_dragging`). Guides are never stored in the document and never exported.
  Migration: an exhaustive `Config { .. }` pattern or literal names `snap_to_guides` (`None` for the default). JSON documents need nothing.
  Tests: `layout::snap::tests` (centre snap and release past the reach, disabled gesture, display scale, edges, `the_snap_option_round_trips`), `drag::tests::{a_title_drag_snaps_to_a_centre_and_shows_its_guide, an_axis_title_snaps_to_its_axis_centre, a_held_modifier_disables_the_snap, carried_elements_are_not_snap_targets}`.
- **The radius labels' ray is the layout's until a document stores one** ([#417](https://github.com/shim9610/figgy/issues/417)). `PolarOptions::radial_label_angle_degrees` is now `Option<f64>`: `None` (the default, key absent in JSON) is drawn at `polar::DEFAULT_RADIAL_LABEL_ANGLE_DEGREES` (90, up) until a renderer fit chooses it, and a stored angle (every document an earlier release wrote, a dragged ray) is never moved. The new `PolarOptions::radius_labels_skipped: Option<u32>` (key absent while `None`) is how many of the innermost drawn radius labels are skipped because they sit over the bars; `hide_first_radius_label` still hides the first one over a count of 0 (`PolarOptions::hidden_inner_radius_labels`). `PolarOptions::ray_degrees` is the drawn angle. `chrome::choose_radial_label_ray` chooses both from the rows of a polar chart's category bars (`chrome::PolarBarRow`), handed over once by the renderer: the ray between two category slots where the fewest label boxes meet a drawn wedge, the nearest to 90 on a tie, and at a stored ray only the skip count.
  Migration: a Rust literal writes `radial_label_angle_degrees: Some(90.0)` for the old fixed ray (or `None` to let the layout choose) and adds `radius_labels_skipped: None`, or uses `..PolarOptions::default()`. Reading `polar.radial_label_angle_degrees` as an angle becomes `polar.ray_degrees()`. JSON documents need nothing: a stored angle reads as `Some`, and an omitted one, which earlier releases read as 90, is now the layout's to choose.
  Tests: `polar_is_additive_in_json` (both keys round-trip and are omitted at `None`), the renderer's `polar_radial_label_fit`.
- **External Feynman labels keep a gap from their legs** ([#411](https://github.com/shim9610/figgy/issues/411)). At the default offset a vertex label's text block sat half its size beyond the marker along the outward direction, so on a slanted leg its corner could reach the leg: in the electron–positron fixture with 25 px labels a descender touched the endpoint. The label of an external vertex (one with a single leg) now moves out along the same direction just far enough that its block, measured with its ascent and descent at the label scale, clears the leg's ink (sampled over the half nearest the vertex, so bends and waves count) and its marker by the 6 px label gap. A label that already cleared keeps its place. The host's `label_offset` still applies on top, the drag adds to it, and the pick, the picked box and SVG and PDF export use the same block. Appearance only (rule 1): no host text size changes. A document whose external label touched its leg draws that label a few pixels further out, a dragged one included; every other pixel is unchanged.
  Tests: `external_labels_clear_their_legs_at_any_size_and_slope` (`feynman/tests.rs`, sizes 8 to 40 px, slopes every 15°, straight and wavy legs) and `external_labels_keep_a_gap_from_their_legs_at_1x_and_2x` (`feynman_render`, the issue's fixture: glyph ink at least 3 px from the leg at 1x and 2x, every pixel away from the labels byte-identical to the unlabelled diagram, pick and drag at the new place).
- **Grotrian arrivals from opposite sides never cross beside a bundle** ([#413](https://github.com/shim9610/figgy/issues/413)). #411 ordered only ends that landed on one spot. A bundle's offsets spread its ends about the level's centre, so with one upper level in column A and two in column C emitting to B, the first C arrow's end fell left of the A arrow's and the A arrow crossed it just above B, its arrowhead on the other's. Now, among the arrows that meet a level from one side of it (all above, or all below), the places the ends were given are handed out again: the leftmost to the arrows from the left, then the vertical ones, then the arrows from the right, each side keeping its order. The places do not move, so the ends stay a gap apart, and the arrows on the other side of the level keep theirs; the result does not depend on the record order. A host's `x_offset` still moves its arrow on top of the layout. Arrow ends are appearance (rule 1). The Ar and U scenes draw byte for byte as before. In the Cu scene the 324.8 and 327.4 nm lines leaving the 4p levels toward 4s now leave left of the 510.6 and 578.2 nm lines toward 4s², which they used to cross just below 4p. The He scene had worked around the defect with `x_offset: 0.15` on the 492.2 and 447.1 nm lines; the fix gives those arrows that place by itself, and with the offset their heads now landed on the 667.8 and 587.6 nm heads, so the scene drops it and keeps `-0.15` on 728.1 and 706.5 nm. A document that carries the same workaround draws those two heads together and should drop it.
  Tests (`energy_levels_render`): `a_left_arrival_takes_the_left_end_beside_a_right_bundle_in_any_order` (the issue's fixture in all six record orders at 1x and 2x, and with `x_offset: -0.14` on the left arrival), `bundles_from_both_sides_take_their_own_sides_in_any_order` (two arrivals from each side, all 24 orders) and `scene_arrows_from_opposite_sides_never_cross_at_a_shared_level` (He, Ar, Cu and U at their size and at 800x600).
- **Grotrian arrows meeting a level take the side they come from** ([#411](https://github.com/shim9610/figgy/issues/411)). Two transitions from different bundles that land on one spot of a level were ordered by their transition index, so two upper levels in columns A and C emitting to B crossed just above B when C's transition was listed first. Ends on one spot are now ordered by where their arrows go (the run across per unit of rise to the other end): the arrival from the left takes the left end and the one from the right the right end, whatever the record order. The index breaks only a full tie. Arrow ends are appearance (rule 1); the He, Ar, Cu and U scenes draw as before.
  Test (`energy_levels_render`): `arrivals_at_one_level_take_the_side_they_come_from_in_any_order`.
- **A pattern label never repeats on an `AutoCalendar` axis** ([#411](https://github.com/shim9610/figgy/issues/411)). The automatic tick planner walked its steps from fine to coarse without regard to the label `Pattern`, so a `%Y-%m` axis over eight months took weekly ticks and printed each month four or five times. With a `Pattern` label it now skips every step finer than the finest field the pattern prints (`%f` sub-second, `%S` second, `%M` minute, `%H` hour, `%d` day, `%m` or `%b` month, `%Y` year); the label fit and `MAX_TIME_TICKS` still coarsen past it. A pattern with no field, a range too short to hold one tick at that step, `Auto` labels and a forced `step` walk as before. This is a display-parameter choice (tick plan), not data. Documents keep their wire form; an axis with a pattern finer than its old automatic step draws fewer, distinct labels.
  Tests (`chrome/time.rs`): `a_month_pattern_never_ticks_finer_than_a_month`, `each_pattern_floors_the_step_at_its_finest_field`, `the_floor_keeps_the_fit_and_unfloored_fallbacks`.
- **Insets follow their parent's plot** ([#392](https://github.com/shim9610/figgy/issues/392)). An inset (a subplot whose frame lies in another panel's data area, [#205](https://github.com/shim9610/figgy/issues/205)) used to keep its absolute frame when the parent's plot moved or resized, so it drifted out of place or out of the plot. An inset now remembers where it sits in its parent's plot and follows every change of that plot.
  - **New field `Subplot::anchor: Option<InsetAnchor>`**, with `InsetAnchor { parent: CellRef, frame: [[f64; 2]; 2] }`: the frame's edges as fractions of the parent's data area, `[[left, right], [top, bottom]]`. While it is `Some` it owns the inset's placement, and `config.chart_area` is a frame derived from it: the anchor mapped into the parent's current data area, rounded to whole pixels, grown about its centre to the size the inset's own plot needs (at least `layout::MIN_VISIBLE_DATA_AREA_PX` each way) and kept inside the parent's plot. The growth is never written back, so a parent shrunk below that size and grown again gives the inset exactly the frame it had. `None` (default, omitted from JSON) leaves the frame as the owner, as before.
  - **When it is written.** The first call that moves a parent's plot anchors each inset it carries from its frame; a call that leaves the plot where it was writes nothing. A frame drag or resize (`Element::SubplotFrame`, `SubplotFrameEdge`) and `Config::set_subplot_area` anchor the subplot from the placed frame, so a drag while the parent is shrunk becomes the remembered placement, and clear the anchor for a frame placed outside every plot. A host that assigns an anchored inset's `chart_area` itself places it with `set_subplot_area` instead, or clears the anchor. A view state (`ChartViewState`) that places a subplot's frame clears its anchor.
  - **The calls that carry insets**: `Config::nudge` / `nudge_from` (decoration drags, the plot-area drag and handle resize), the edits of a subplot's own elements, `Config::fit_to_data_area`, `Config::set_subplot_area` (its own insets follow the placed subplot), `layout::auto_layout` (a fit that moves an inset fits once more at the new frame, so the fit stays a fixed point), the renderer's `Chart::set_area` and a monotonic chart's `resize`. New `Config::follow_parent_areas(before, placed)` does the move for a host that edits the document itself, and `Config::has_insets()` answers whether a document has an inset. Insets nested in insets follow theirs. A window or canvas resize already scales the whole document and is unchanged.
  - **Migration.** Older documents parse with `anchor: None`, read back the same, re-serialize byte for byte and export the same images; a document gains `"anchor"` the first time a call moves an inset's parent plot. Rust struct literals of `Subplot` add `anchor: None` (or use `..Default::default()`), and an exhaustive destructuring of `Subplot` names the new field.
  - Tests: `insets_keep_their_place_when_the_parent_plot_is_placed`, `a_dragged_inset_follows_later_plot_resizes_from_where_it_was_put`, `an_inset_keeps_room_for_its_plot_when_the_parent_shrinks_far`, `shrinking_below_the_minimum_and_growing_back_restores_the_frames`, `a_drag_while_shrunk_becomes_the_remembered_placement`, `an_unanchored_inset_is_anchored_only_when_its_parent_moves`, `a_layout_fit_carries_the_insets_and_stays_a_fixed_point`, `placing_an_inset_carries_its_own_insets` (model); `the_he_inset_follows_its_parent_through_a_resize_sequence` (He I scene through six sizes including one below the inset's minimum and back to the first, which restores the frame exactly; 1x and 2x) and `a_dragged_inset_follows_later_resizes_and_keeps_its_picks` (picks at 1x and 2x, frame selection, serde round trip with the anchor) (renderer).
- **Dependency links for range bars** ([#357](https://github.com/shim9610/figgy/issues/357), item 14 D). New DataLess series kind `DataRenderType::RangeLinks(RangeLinkSeries { bars, color, width, head, inset, links })`. Each `RangeLink { from, to, exit_offset }` joins the bar of row `from` to the bar of row `to` of the range bar series `bars`, finish to start. The links are SSOT, like annotations: the series reads no column, `links` is omitted when empty and `exit_offset` when unset. Nothing caps the links. `RangeLinkSeries::set_link_exit_offset(index, offset)` sets a link's exit (`Some(0)`, `None` and non-finite values restore the default). `drag_link_exit(index, along)` drags it along the predecessor's edge, moving every link on a shared trunk and snapping to the default within 3 px (`RANGE_LINK_EXIT_SNAP`). New helper `SeriesConfig::range_links(id, bars, [(from, to), …])` in the web Gantt look: amber `#D4A24C`, 1.5 px, a 6 px open chevron, leaving 6 px from the predecessor's start. List links before their bars so the bars cover the link ends. Rules: `RangeLinkBars` (the bars must be a range bar series in the link series' layer), `RangeLinkColumns` (the series names no column), `RangeLinkStyle` (width `0..=24`, head `0..=32`, inset `0..=64`, colour channels in `0..=1`, exit offsets finite and not negative), `PolarRangeLinks` and `StreamedRangeLinks`. `step_selection` moves a picked link along `links` by `dx + dy`; a theme keeps a link's own look (its waterfall connector colour is too dark and thin for a dependency); the legend draws them as a line. The key is additive. `DataRenderType` gains a variant: an exhaustive `match` on it adds a `DataRenderType::RangeLinks(_)` arm. Tests: `range_links_name_bars_in_their_layer_and_validate_their_style`, `step_selection_walks_range_links_by_row` (3000 links), `link_exit_offsets_set_drag_snap_and_share_their_trunk`, `range_links_round_trip`.

- **Calendar header for time axes** ([#357](https://github.com/shim9610/figgy/issues/357), item 14 B). `TimestampLabelFormat` gains two serde-defaulted fields, omitted when unset:
  - `step: Option<CalendarStep>`: `Day`, `Week { start: Weekday }`, `Month`, `Quarter` or `Year`. The ticks fall at every boundary of the unit at local midnight in the format's time zone. `tick_policy` and `major_spacing` are not read, and a range of more than 1000 periods draws no ticks, as the planner's.
  - `period_labels: bool`: each label is centred on its period's part of the range, with the partial periods at both ends included. A label wider than that part (a month cut to its last days at the range's edge) is not drawn. Ticks and gridlines stay on the boundaries.

  `TimestampLabelMode` gains `Relative { origin: i64, prefix }` (`"{prefix}{n}"`, where `n` counts whole periods from the one holding `origin`, negative before it) and `Custom { origin: i64, labels }` (`labels[n]`; a period with no string draws no label, keeps its tick, and is not an error). Custom labels have no count limit.

  `Pattern` gains `%b`, the English three-letter month name. A pattern that held a literal `%b` now prints the month.

  New `TimestampLabelFormat::validate` and rules:
  - relative, custom and period labels need a step (`RuleKind::TimestampStepRequired`);
  - a prefix is one line of at most 24 characters (`TimestampRelativePrefix`);
  - a custom string is one line of at most 160 characters (`TimestampCustomLabel`).

  `validate_chart` applies them on every axis. New helper `default::default_calendar_timeline_config()`: the timeline with Monday weeks on `bottom_x` (`%d`) and a month header on `top_x` (`%b %Y`, period labels) for Unix seconds in UTC. `default_timeline_config` keeps number-neutral axes.

  Migration: a `TimestampLabelFormat { .. }` literal that lists every field adds `step: None, period_labels: false`, and an exhaustive `match` on `TimestampLabelMode` adds the two variants. Documents written before parse, read back and draw the same.

  Tests (`chrome/time.rs`): `a_month_step_ticks_every_first_and_centres_its_periods`, `every_step_walks_its_local_boundaries`, `relative_and_custom_labels_count_periods_from_the_origin`, `custom_labels_have_no_count_limit`, `b_prints_the_month_name`, `relative_custom_and_period_labels_need_a_step`, `calendar_formats_round_trip_and_older_ones_read_unchanged`.

- **One baseline per tick-label row** ([#357](https://github.com/shim9610/figgy/issues/357), item 14 B, [#376](https://github.com/shim9610/figgy/pull/376)). A top tick label sat its own descent above the gap and a bottom label its own ascent below it, so on one row of a month header "Mar 2026" sat lower than "Sep 2026". Every top and bottom tick label now takes its row's extents: those of the new `layout::TICK_ROW_REFERENCE` (`"0AHOSbdfhklgjpqy"`: capitals, digits, ascenders and round overshoots for the ascent, descenders for the descent) in the axis' label face, from the new `chrome::tick_row_extents(axis, measure)`. A label reaching farther (a subscript or a superscript) still moves away by its own extent; left and right labels are unchanged. Appearance only: a bottom label of digits sits under a pixel lower and a top label without descenders higher by the reference's descent, and the fitted axis bands grow to hold the row (the bottom band of the `auto_layout.rs` scenes from 26 to 27 px, the edited top band from 17 to 20 px), so an auto-laid chart's data area shrinks by that much. With a fixed data area no value, tick position or label string moves; a tolerance test pins the label move with a mean and a high-percentile colour difference and checks that the label strings, their places along the axis and the tick positions stay put. The timestamp tick plan gains the public field `chrome::time::TimestampTickPlan::labels: Vec<TimestampTick>`, each label at the value it is drawn at (a major's own value, or with `period_labels` the visible centre of its period; an empty string draws nothing), which the tick-label emit reads. Tests: `labels_with_and_without_descenders_share_one_baseline` (`tests/calendar_axis.rs`), `the_tick_row_baseline_moves_labels_by_appearance_only` (`tests/tick_label_drag.rs`) and the bands of `tests/auto_layout.rs`.
  **Migration:** `layout::label_origin(side, tick_position, outward, offset, extents)` takes a sixth argument, `row: TextExtents`: pass `chrome::tick_row_extents(axis, measure)` for an axis' tick label, or `extents` again for the placement before. A `TimestampTickPlan { .. }` literal adds `labels` (`majors.clone()` labels each major as before).

- **Timeline look, round 2** ([#357](https://github.com/shim9610/figgy/issues/357), item 14). The timeline helpers now draw in the look of the web Gantt charts. `default_timeline_config()`:
  - bars over 0.6 of a row (was 0.8);
  - a faint band behind every other row;
  - no `left_y` or `bottom_x` axis line;
  - task names in dark slate and time labels in muted grey;
  - pale time gridlines and a light top rule.

  `SeriesConfig::timeline_bars()`:
  - colours each row from the muted `default::TIMELINE_COLORS` (was `ColorCycle::Balanced`);
  - rounds corners by 4 px (was 3);
  - places labels with `CategoryBarLabels::InsideOrBeside`, in `default::TIMELINE_LABEL_INK` contrast ink.

  New:
  - `AxisOptions::category_bands: Option<CategoryBands { fill, every: CategoryBandEvery::Alternate }>`, a fill across the plot behind every other category of a categorical `bottom_x` or `left_y`, under the grid, for any number of categories. A fill channel outside `0..=1` is refused (`RuleKind::CategoryBandsFill`).
  - `CategoryBarLabels::InsideOrBeside`: inside the bar when the label fits with the bar padding, else beside its end.
  - `CategoryBarSeriesLabels::contrast_ink: Option<[Color; 2]>` (dark, light). Each range bar label pixel takes the ink that contrasts more with what lies under it. The colours are opaque (`RuleKind::RangeBarContrastInk`), and a category bar series refuses the field (`RuleKind::ContrastInkSeries`).
  - `SeriesConfig::with_progress(column)`: `RangeProgress` at `default::TIMELINE_REMAINING_OPACITY` (0.4).

  The new fields are serde-defaulted and omitted when unset. Documents written before parse, read back and draw the same. `range_bars`, `default_config` and every serde default are unchanged.

  Migration: an `AxisOptions { .. }` or `CategoryBarSeriesLabels { .. }` struct literal that lists every field adds `category_bands: None` or `contrast_ink: None`. An exhaustive `match` on `CategoryBarLabels` adds an `InsideOrBeside` arm.

  Tests: `every_other_row_gets_a_band_across_the_plot`, `bands_cover_every_category_with_no_limit`, `bands_round_trip_and_older_documents_have_none`, `a_band_fill_outside_the_colour_range_is_refused` (`chrome/grid.rs`); `contrast_ink_is_opaque_and_only_on_range_bars`; the updated `timeline_bars_colour_each_row_and_draw_flat` and `the_timeline_config_puts_the_first_row_on_top_with_a_light_frame`.

- **Clean tick labels by default** ([#357](https://github.com/shim9610/figgy/issues/357)). A new chart labelled its ticks `0.800`, `-3.00` and `10.0` beside a bare `0`: the helpers gave every linear axis `LabelFormat::Decimal`, whose decimals follow the significant digits. New: `LabelFormat::Auto(AutoNumberFormat { uniform_decimals, notation, exponent_low, exponent_high })` chooses the decimals from the major spacing, the fewest that write the step exactly (at most two past its first digit), the same on every tick of the axis: `0.0`, `0.2` … `1.0`; `0.00`, `0.25`, `0.50`; `-3` … `3`; `0`, `2000` … `10000`. `uniform_decimals: false` trims each tick instead (`0`, `0.5`, `1`). An axis whose largest end has an order of magnitude at most `exponent_low` (-5) or at least `exponent_high` (6), the limits of matplotlib's `ScalarFormatter`, writes each tick with its own exponent in `notation`: `ExponentNotation::Power` (`2×10⁹`, `8×10⁻⁶`, the default), `Scientific` (`2e9`) or `Engineering` (`20e-6`). A logarithmic axis rounds each tick to `significant_digits` in the same window, and a probability axis writes as `Decimal` with each tail's digits (#209). `AutoNumberFormat::DEFAULT` and `default::default_label_format()` give the default; `chrome::format_tick_auto` and `format_tick_auto_power` write a tick. Every numeric tick label goes through it: Cartesian and overlay axes, the colourbar, polar, ternary, parallel, 3D box and probability axes, in drawing, hit testing, auto layout and the PNG / SVG / PDF exports. Contour level labels, which carry their own format, are unchanged.
  - **What gets it.** The helpers: `Config::default()`, `default::default_config()`, `default_axis_options_x` / `_y`, `default_colorbar_options`, `ColorBarOptions::default()`, `AxisOptions::overlay_x` / `overlay_y` and so `Chart::sized` / `placed`, and the browser `default_config`. The renderer's range and fit helpers (`set_x_range`, `auto_fit_*`, `fit_ranges` and the rest) now reset a linear axis to `Auto` where they reset it to `Decimal`; an axis already on `Auto` keeps its options, and `Timestamp` is kept as before.
  - **What does not.** The serde defaults are unchanged: `LabelStyle::format` has no default, and the documented defaults in `crate::defaults` keep `Decimal`, so a stored document parses, reads back as the same value and draws the same image. `{"Auto":{}}` is additive (keys at their default are omitted); figgy-model 0.12.1 and earlier refuse it.
  - **Migration.** A host that wants the old labels sets `label_style.format = LabelFormat::Decimal` after the range helpers (or `Chart::with_label_format(LabelFormat::Decimal)`). An exhaustive `match` on `LabelFormat` adds `LabelFormat::Auto(_)`. A test that pinned the helpers' tick label text (`"0.800"`) expects the new text (`"0.8"`).
  Tests: `auto_linear_ticks_print_the_decimals_the_step_needs`, `auto_linear_switches_to_an_exponent_outside_the_window`, `auto_log_ticks_use_significant_digits_and_the_window`, `auto_power_ticks_typeset_the_exponent`, `auto_format_serde_writes_only_what_differs_from_the_default` (`src/format.rs`).

- **Timeline look for range bars** ([#357](https://github.com/shim9610/figgy/issues/357), item 14). `RangeColor::ByRow { colors }` colours row `i` of a range bar series with `colors[i % colors.len()]` (no colours draw the series colour); it reads no column and the list cycles, so every row draws. Its colours must be opaque (`RuleKind::RangeBarStateColors`, whose message now names row colours too). New helpers: `SeriesConfig::timeline_bars(id, positions, start, end)` (row colours from `ColorCycle::Balanced`, the cycle's first as the series colour, flat bars with 3 px corners) and `default::default_timeline_config()` (horizontal bars over 0.8 of a row, `left_y.inverted` so the first row is at the top, value gridlines only, the open frame in light grey without tick marks, and `LayoutState::Fitted` so the chart made from it is created with its layout fitted to the row labels). A theme recolours a row-coloured series from its palette, and a `RangeBars` theme no longer draws gridlines along a categorical position axis; the gallery's range bars take the open frame without tick marks. `SeriesConfig::range_bars`, `default_config` and every serde default are unchanged, and documents written before parse, read back and draw the same. `RangeColor` gains a variant: an exhaustive `match` on it adds a `RangeColor::ByRow { .. }` arm. Tests: `row_colours_validate_read_no_column_and_step_by_row`, `timeline_bars_colour_each_row_and_draw_flat`, `the_timeline_config_puts_the_first_row_on_top_with_a_light_frame`, `a_series_coloured_by_row_takes_the_palette`, `range_bar_themes_keep_only_the_value_gridlines_on_a_category_axis`.

- **Legend line marks take their series' stroke width** ([#357](https://github.com/shim9610/figgy/issues/357), item 11). A legend rule was always 0.09 em thick (about 1 px at the 14 px legend), so a 3 px Gallery series showed a 1 px sample. New: `RichSegment::rule_thickness_em: Option<f32>`, the rule's bar thickness in em (× effective font size), with the builder `RichSegment::with_rule_thickness` and the constant `text::RULE_THICKNESS_EM` (0.09), the thickness drawn when the field is `None`. `series_symbol_segments` stores the series' stroke width at the nominal 14 px legend (`width / 14` em, as dash patterns are stored), never thinner than 0.09 em, so a 1 px series keeps the mark it had and a 3 px series gets a 3 px mark. Every line-drawn mark takes it: xy lines (with or without markers), contours, meshes, energy levels, Feynman diagrams, monotonic lines, streamlines, parallel and ternary lines, radar outlines and vector shafts. `RichText::within_limits` holds the field to 0.01..4 em. The mark's length is unchanged: `SYMBOL_FIELD_EM` stays 2.0 em, matplotlib's default `handlelength`. Older documents keep their stored legend: a segment without the key parses as `None` and draws and re-serializes exactly as before, and the legacy converters (`Config::from_categorical`, `from_boxplot`, `from_radar`) store `None` too. The thickness changes only when a legend symbol is rebuilt from its series (`with_legend_from`, applying a theme, the browser's automatic legend updates). Migration: a `RichSegment { .. }` struct literal that lists every field adds `rule_thickness_em: None`.

- **A default config in the frame of its series** ([#357](https://github.com/shim9610/figgy/issues/357)). New: `default::config_for_series(&series) -> Config` returns `default_config()` with the frame the series' family draws by default: `AxisPreset::Hidden` (no axes, ticks, tick labels or grid) for a chart that draws a Feynman series, `AxisPreset::Grotrian` for one that draws an energy-level series, and `default_config()` unchanged otherwise. The first Feynman or energy-level series decides, as a theme's frame does; the theme code now shares that choice (`Theme::family_frame`). The frame is written into the returned document when the chart is made, never decided at draw time, so a host that applies another preset keeps it. Additive. Tests: `a_chart_takes_the_frame_of_its_family`, `the_axes_turn_back_on_explicitly`, `the_framed_config_round_trips` (`helpers/default.rs`).

- **Feynman diagrams look right by default.** `FeynmanStyle`'s defaults are sized for a chart of a few hundred pixels: width 1.5 → 2.6, wave `{4, 12}` → `{7, 24}`, coil `{5, 9}` → `{8, 13}`, arrowheads 9 × 7 → 12 × 9, dots 3 → 4 and loops 18 → 24 logical pixels. New field `FeynmanStyle::label_scale` (`0.25..=4`, default `1.5`): every vertex, propagator and momentum label is measured, placed, drawn, picked, boxed when picked, dragged and exported at that many times its stored `RichText` size; the stored labels keep their sizes. It is serde-defaulted and written only when it differs from the default, and a value out of range is refused with `RuleKind::FeynmanSizes`. New variant `TextRef::ScaledRich { text, scale }` carries such a label to a sink without copying it, and `TextRef::rich()` returns a rich text with its factor. `FeynmanTheme` gains `label_scale`, and the four families' Feynman members scale up with the default (width 2.2 → 3.0, wave `{8, 26}`, coil `{9, 14}`, arrowheads 13 × 10, dots 4.5, labels stored at 15/14 px (gallery 13/12 px) and drawn at 1.5×, so they read about as large as before). Appearance only: a document without a style, or with the default style, draws in the new look; its data and JSON are unchanged. Migration: a `match` over `TextRef` needs an arm for `ScaledRich` (draw it as `Rich` with every size multiplied by `scale`), and a `FeynmanStyle` or `FeynmanTheme` struct literal needs `label_scale` (or `..Default::default()`). Tests: `the_label_scale_round_trips_and_defaults_when_omitted`, `the_label_scale_is_validated`, `labels_are_measured_drawn_and_picked_at_the_label_scale` (`feynman/tests.rs`).

- **Readable field defaults** ([#357](https://github.com/shim9610/figgy/issues/357)). Appearance only; stored documents read back and draw unchanged.
  - **Vector arrows fit their spacing.** New `VectorStyle::auto_scale: bool`: a whole-chart fit may rewrite `scale` so the longest vector the component columns' statistics allow draws about as long as the spacing between arrows, `VectorStyle::auto_scale_target_px(arrows, width, height)` (`sqrt(width × height / arrows) × VectorStyle::AUTO_SCALE_SPACING`, 0.9, and at least `head_length_px`). The arrows always draw at the stored `scale`; the flag only says a fit may write it. The series constructors (`VectorStyle::default()`) turn it on, so a 25 × 17 grid of unit vectors on an 800 × 600 chart draws about 23 px arrows after the fit instead of 1 px specks; an explicit scale (`fit_scale`, `fit_scale_3d`, the `vector_scale` builder) turns it off. Only a `Pixels` scale auto-fits. On the wire the field is omitted while `false`, so a document written before it reads `false` and re-serializes byte for byte.
  - **Contour labels on a plate.** `ContourLabelConfig::default()` puts a translucent white plate behind its black text (`bg_color: Some(white at 0.75)`), so labels read on the dark end of a map. A document that omits `bg_color` still reads `None`.
  - **Theme field inks.** `FieldTheme` gains `contour_label_background` (the label plate; the documented look's is the default plate, the designed field themes draw labels without one), `unfilled_contour_color` and `unfilled_contour_label_color` (the ink of contour lines and labels on a field or mesh without a fill, drawn on the plot background; `None` takes the filled ink). The Gallery field theme keeps white isolines and labels over a fill and draws a line-only contour in its navy ink, so it no longer vanishes into the white paper; the Gallery mesh theme does the same for its isolines.
  - **Migration:** an exhaustive `VectorStyle { .. }` literal adds `auto_scale: false` (the earlier behaviour) and an exhaustive pattern names the field; an exhaustive `FieldTheme { .. }` literal adds the three fields. A host that builds labels with `ContourLabelConfig { .., ..Default::default() }` and wants the text alone sets `bg_color: None`.

- **The Unicode script table is public** ([#353](https://github.com/shim9610/figgy/issues/353)). New, additive: `text::unicode_script_char(c) -> Option<(char, UnicodeScript)>` returns the base character and position (`UnicodeScript::Superscript` or `Subscript`) of a Unicode superscript or subscript character, `None` for any other. It is the one table `rich_segments_from_text` and `rich_segments_from_label` split strings with and the renderer draws segments with; their output is unchanged.

- **Legacy conversions on a host chart area** ([#334](https://github.com/shim9610/figgy/issues/334)). `Config::from_categorical_with_report_in`, `from_boxplot_with_report_in` and `from_radar_with_report_in` take `Option<&ChartArea>`: the converted config takes that chart area once the rest of the conversion is done and an explicit `decorations.data_area` is fitted to it (noted as dropped when it cannot hold it). `None` is the existing `_with_report` conversion on the placeholder chart area. Additive.
- **The legacy converters carry an explicit data area** ([#334](https://github.com/shim9610/figgy/issues/334)). `Config::from_categorical`, `from_boxplot` and `from_radar` (and their `_with_report` variants) used to drop a document's `decorations.data_area` and keep the automatic layout. They now carry it: the converted chart's data area is the rectangle, set through the margins with `Config::fit_to_data_area` and `FitStrategy::PreserveTitles` on the converted config's chart area, so the chart title and tick marks keep their room and each axis band takes the rest. The legacy rectangle is `f32` and a data area whole pixels: each edge is rounded to the nearest pixel (`round(x)`, `round(x + width)`, likewise vertically). A document without the field converts exactly as before. A rectangle the converted layout cannot hold (outside the chart area, empty after rounding, or tighter than the title and tick bands) keeps the automatic layout and is still reported as `dropped`, now with the reason, and its note comes after the other notes. New: `Config::fit_legacy_data_area(&RectF)` places a legacy rectangle on a config, unchanged on refusal; a host that sets another chart area on a converted config calls it on a config converted without the field.
- **A subplot's series are validated against that subplot** ([#325](https://github.com/shim9610/figgy/issues/325)). Energy-level, ternary and parallel series drawn by a subplot (or one of its overlays) are now held to the subplot's own coordinates: its categorical `bottom_x`, `ternary` or `parallel` options, and for a parallel colour column its `colorbar`. Before, they were held to the root chart's, so a subplot with the right configuration was refused under an ordinary Cartesian root (`set_chart_state`, `register_chart`, the browser `set_config`). A series the root draws is still held to the root. New: `Config::series_chart(series_id)` returns the config a series is drawn on.

- **Legacy conversions report what they drop** ([#314](https://github.com/shim9610/figgy/issues/314)). `Config::from_categorical_with_report`, `Config::from_boxplot_with_report` and `Config::from_radar_with_report` return what `from_categorical`, `from_boxplot` and `from_radar` return plus a `ConversionReport`: `columns`, one `ConvertedColumn { series_id, role, column }` per upload in upload order (`ConvertedColumnRole::Positions`, `Values`, `BoxRecord`, `BoxOutliers`; `series_id` is `None` for the positions), and `notes`, one `ConversionNote { path, kind, reason }` per field the document set that the chart does not carry as set. `path` is the field's JSON path (`decorations.offsets[2]`); `kind` is `ConversionNoteKind::Dropped` or `Changed`. A field counts as set when it is present or differs from its documented default. The notes cover `hovered`, `background`, a `decorations.data_area` the converted layout cannot hold (#334), `decorations.selected`, a legacy `title` that `chart_title` hides, an overlay or subplot `active_layer` (changed to the base layer), a selection naming a category the document does not hold (or, for a radar document, a whole series), each decoration offset without a counterpart or whose value label offset is refused, each override naming no series and the radar `style.emphasis_brightness`. The return type is `ConvertedDocument<'a>`. The report types derive `Serialize` with the `serde` feature. The plain converters are unchanged and build no report. Tests: `a_categorical_document_reports_every_field_it_drops`, `a_box_plot_document_reports_every_field_it_drops`, `a_radar_document_reports_every_field_it_drops` (`bounded_sources.rs`).

- **JSON numbers round-trip bit for bit** ([#314](https://github.com/shim9610/figgy/issues/314)). The model's tests and the web package build `serde_json` with `float_roundtrip`, so every finite `f64` reads back as the bits it was written from; a native host that parses documents with its own `serde_json` enables the feature there. JSON has no NaN or infinity: a non-finite `f64` is written as `null`, which a plain `f64` field refuses to read, while an optional value (`Option<f64>`) reads `null` as missing. Tests: `every_finite_f64_round_trips_bit_for_bit`, `a_non_finite_value_is_written_as_null_and_refused_by_a_plain_f64`.

- **Rules for the editor fits** ([#312](https://github.com/shim9610/figgy/issues/312)). `RuleKind` gains `LayerSeriesUnknown` (a candidate's overlay or subplot names a series the chart has not registered), `PointSizeFitNoMap`, `PointSizeFitExtent`, `VectorFitNotVector`, `VectorFitTarget` and `VectorFitExtent`, the refusals of the renderer's candidate and style domain fits. `RuleKind` is `#[non_exhaustive]`, so this is additive.

- **Rule for scoped fits** ([#334](https://github.com/shim9610/figgy/issues/334)). `RuleKind::FitScopeLayer` ("a fit scope names a layer the chart does not have"): a scoped candidate fit's target layer or kept layer names an overlay or subplot the candidate does not have.

- **Editor helpers for annotations and the legend** ([#312](https://github.com/shim9610/figgy/issues/312)). `Annotation::converted_anchors(space, kind)` returns the item with every anchor (a text box's anchor, an arrow's or a box shape's two ends, a polygon's vertices) converted to `AnchorKind::Data` or `Ratio` at the screen position it has in `space`, or `None` when one has no position there; reference lines and spans are returned unchanged. `Annotation::validate()` is now public: the rules `AnnotationLayer::validate` checks for one item. `legend::series_legend_entry(cfg, colormap)` (also `config::series_legend_entry`) is the one legend row the auto legend appends for a series: its symbol naming the series, a space, the `'\t'` separator and its label. Tests: `converted_anchors_keep_every_drawn_position` (`annotation.rs`), `series_legend_entry_is_the_auto_row` (`legend.rs`).

- **Generated slice labels are told apart from a host's own** ([#313](https://github.com/shim9610/figgy/issues/313)). `RadialSlice::text_generated: bool` marks a `text` the model wrote: `format_labels`, `normalize_labels` and the new `RadialChart::regenerate_labels` set it on every text they write. `regenerate_labels()` rewrites every generated text and fills every missing one from the values, the label format, the decimals and the suffix, and keeps a text the host wrote (`text_generated` false); after a value edit every generated percentage of the ring follows the new total (siblings, a sunburst node's children, a split's detail children). `RadialSlice::set_text(Option<String>)` writes the host's text (or clears it, so the next call writes the automatic label). `format_labels` stays the explicit rewrite of every text. On the wire `text_generated` is omitted while false: a document written before it parses with every stored text read as the host's and re-serializes byte for byte. Tests: `regenerate_labels_rewrites_generated_texts_and_keeps_the_hosts`, `regenerate_labels_follows_a_sunburst_parent_value`, `the_generated_marker_is_additive_and_survives_a_save` (`src/radial.rs`).
  - **Migration:** an exhaustive `RadialSlice { .. }` literal adds `text_generated: false` (or builds on `RadialSlice::new`), and an exhaustive `RadialSlice { .. }` pattern names the field.

- **Polar category labels move one by one, and a ring moves them together** ([#309](https://github.com/shim9610/figgy/issues/309)). A legacy radar document's moved spoke label (`DecorationId::SpokeLabel`) was dropped by `Config::from_radar`, since the polar angle labels had only one shared offset. New: `Category::label_offset: [f32; 2]` (default zero, omitted from JSON): on a polar angle axis it moves that category's label alone, `[along, across]` its spoke (outward, then a quarter turn counter-clockwise on screen), after the shared radial offset, so the label keeps its place beside the spoke when the chart turns; straight axes do not read it. `Element::CategoryLabel(i)` and `select::CategoryLabelElement { index }` (hit id `category_label_<i>`) make each label of a polar chart's categorical angle axis its own element, registered by `HitMap::for_active_layer` over the angle labels as a whole (and in polar subplots, `subplot_<n>:category_label_<i>`); a drag writes only its offset. A selected category label's `SelectionBox::ring()` is the circle where the labels start (`chrome::polar_angle_label_ring`); `Selectable::selection_ring` supplies it, and the label's `Resizable` handle is that ring: `hit_resize_handle` answers within `select::RING_GRAB_HALF_WIDTH` of it and `resize_from` drags `Element::AxisLabel(Side::Bottom)`, moving every label along its spoke with each label's own offset kept. `polar::spoke_offset_to_screen` and `polar::screen_to_spoke_offset` convert between the spoke frame and the screen. `Config::polar_category_label_counts()` gives the number of these elements on the chart and then on each subplot, for a host that keeps a hit map. A linked axis (`link_x`) shares the categories but each chart keeps its own category label offsets, and an offset edit is not a range edit. `Config::from_radar` now maps a spoke label's screen offset into that category's `label_offset`. **Migration:** a `Category { .. }` struct literal adds `label_offset: [0.0, 0.0]` or uses `..Category::new(id, label)`; an exhaustive match on `layout::Element` handles `CategoryLabel(_)`. Tests: `tests/polar_category_labels.rs` (the label alone moves at 1x and 2x, hit and drag, the dashed ring drawn at 1x and 2x and dragged, a polar subplot, PNG at 1x and 2x and SVG, the serde round trip, the released radar fixture), the `from_radar` test, an SSOT case, and the decoration oracle's registration set.

- **A polar angle axis draws a category's rich label** ([#308](https://github.com/shim9610/figgy/issues/308)). A categorical angle axis (polar charts and radar series) drew `Category.label` and ignored `Category.rich_label`. The rich label is now measured, drawn, hit and exported in place of the plain one, as on a straight categorical axis. Test: `a_rich_category_label_replaces_the_plain_one_on_the_angle_axis` (`tests/radar_series_render.rs`, 1x and 2x, and the hit map on the drawn box).

- **A theme scope names any chart** ([#297](https://github.com/shim9610/figgy/issues/297)). `ThemeScope<'a>` is the scope every scoped theme call takes (`Theme::apply`, `apply_chrome`, `apply_named`): `All` (the base chart and every subplot), `Base` (the base chart alone), `Subplots(&[usize])` (those subplots alone, without the base chart) and `BaseAnd(&[usize])` (the base chart and those subplots). A subplot in scope takes the theme with its own overlays, as under `All`. A custom theme therefore reaches an inset of another kind than the base chart through `ThemeScope::Subplots(&[0])`. `includes_base()`, `includes(index)` and `includes_layer(layer)` answer for a chart. An index past the subplots is `ThemeError::SubplotIndex` for both indexed variants. The `ThemeError::WrongKind` text names a scope that leaves the refusing chart out: `ThemeScope::Subplots` for the base chart, `Base` or indices without it for a subplot. The unscoped calls (`apply_to_its_kind`) keep their behaviour.

- **Error texts state the limit** ([#297](https://github.com/shim9610/figgy/issues/297)). `RuleKind::AnnotationCount` and `RuleKind::DecorationOffsetCount` say that a chart holds at most 1024 of each; the sets are unchanged.

- **Subplot text scales with its cell** ([#292](https://github.com/shim9610/figgy/issues/292)). A subplot's `config` stores its text sizes in logical pixels, as a full-size chart would, so a small cell used to draw full-size text unless the host shrank every font by hand. A subplot's text is now drawn at its stored size times one factor chosen from its cell: `r` is the smaller of cell width / parent chart width and cell height / parent chart height (the two `chart_area`s), and the factor is the cube root of `r` held to `0.5..=1` (`expand::subplot_text_factor(r)`, `expand::SUBPLOT_TEXT_SCALE_MIN`; `Config::subplot_text_factor(index)` gives a subplot's). A cell half the parent's size draws at 0.79, a quarter at 0.63, an eighth or smaller at 0.5, and a cell as large as the parent or larger as stored. The one factor covers the subplot's chart title, axis titles, tick labels, legend text and symbols, colourbar labels and title, category labels and group headers and value labels, on the subplot and on its overlay layers. Bands, offsets, line widths, tick lengths, annotation text and text a series carries (contour labels, energy-level labels) are not scaled, and neither is the parent chart's own text. Insets ([#205](https://github.com/shim9610/figgy/issues/205)) are subplots and follow the same rule.
  - **Not stored.** The factor is a display parameter chosen from the layout, like the tick plan. `Config::subplot_config(index)` resolves a subplot with the scaled sizes, so `Config::expand` (drawing), `layout::auto_layout` (which fits a subplot's bands to its drawn text), the hit map's `subplot_<i>:` elements, drags and resizes read the same sizes; a drag stores what its policy moves and the stored text sizes back. `subplots[i].config` keeps the sizes it was written with. The factor follows the cell when the cell or the parent chart is resized and is the same at every `Config::scaled` scale.
  - **Opting out.** `Subplot::text_scale: SubplotTextScale` is `Auto` (the default, omitted from JSON) or `Fixed`, which draws the stored sizes; with the `helpers` feature, `Subplot::with_text_scale(SubplotTextScale::Fixed)`. `SubplotTextScale` is exported from `figgy-model` and `figgy-renderer`.
  - **Behaviour change for existing documents.** A document written before the field parses to `Auto` and re-serializes byte for byte, but a subplot of it that is smaller than its parent chart (an inset, a side panel) now draws its text smaller than 0.12 drew it; a subplot as large as the parent, as in a grid of the parent and equal cells, draws exactly as before. Its bands keep the widths they were stored with until the next `auto_layout` / `Chart::fit_layout`, which fits them to the smaller text. To keep the former drawing, set `text_scale: SubplotTextScale::Fixed` on the subplot (`"text_scale": "Fixed"` in JSON); a host that had shrunk a subplot's fonts by hand either does that or writes the full sizes back and lets the cell scale them.
  - **Migration.** An exhaustive `Subplot { .. }` literal adds `text_scale: SubplotTextScale::Auto` (or ends with `..Default::default()`), and an exhaustive `Subplot { .. }` pattern names the field.

- **Monotonic-x line series** ([#271](https://github.com/shim9610/figgy/issues/271)).
  - **The core** (`model::monotonic`): fast, large, evenly spaced data (`x = start + i × interval`) reduced on the CPU to its **M4** envelope per pixel column (first, lowest, highest and last sample; a column of at most 4 keeps them all). The host lends its samples through the `MonotonicSource` trait on every call, as contiguous runs (`MonotonicRun`; a ring buffer lends two); a source carries the values, their `start` and `interval` (sample `i` at `start + i × interval`), and no call takes those separately; `MonotonicSlices::new(start, interval, channels)` (one slice per channel) and `MonotonicInterleaved::new(start, interval, values, stride, columns)` (one sample-major buffer with a stride and the frame columns its channels read) are built in; elements are `f64`, `f32`, `i32`, `i16`, `u16` or `u8` (`MonotonicElement`, sealed). `MonotonicEnvelope` holds the envelope: `set_monotonic(&source, &MonotonicMapping)` reduces in full on the source's grid, `append_monotonic(&new, MonotonicAppend { sliding })` merges only the new samples (continuing the full call's grid; it reads neither `start` nor `interval`) and, sliding, moves the window by exactly their span on the anchored column grid (`pixel_offset`), without the old samples; `check_mapping` refuses another mapping with `MonotonicError::SourceRequired { change: MappingChange }`. `MonotonicSourceRef` erases the element type for calls that take several sources. `MonotonicConfig` (with `MonotonicAxis`) edits a monotonic chart's document: everything but the x-to-pixel mapping, which `same_mapping` checks; new rules `MonotonicGeneralChart`, `MonotonicMappingEdit`, `MonotonicRange`. The envelope's size depends on the plot width and the channel count, not on the sample count; a `MonotonicMapping` keeps `margin_px` whole columns beyond each edge of the plot, fixed when it is built. A NaN gap narrower than one column is drawn joined. Rules M1–M7 in `MONOTONIC.md`.
  - **The series**: `DataRenderType::MonotonicLine(MonotonicLineSeries { group, channel, line })`, one channel of a group drawn as a line; its `x_column` and `y_column` name the renderer-owned envelope columns (the helper `SeriesConfig::monotonic_line(id, group, channel)` names them `<id>.monotonic.x` / `.y`; `SeriesConfig::monotonic_column_ids`). `Config::validate_monotonic_series` holds the rules: a named group, a linear unfilled line, two distinct envelope columns no other series reads, a linear, numeric, unbroken x axis on a rectangular 2D chart. New rules: `MonotonicGroupEmpty`, `MonotonicInterpolation`, `MonotonicFill`, `MonotonicColumns`, `MonotonicColumnsShared`, `MonotonicChartKind`, `MonotonicXAxis`, `PolarMonotonic`, `StreamedMonotonic`, `MonotonicChannel { channel, channels }`, `MonotonicColumnTaken { column }`. The legend shows its line; `ColorCycle` and the themes recolour and restyle it. The wire form `{"MonotonicLine": {..}}` is a new variant: older documents read and write as before. **Migration:** an exhaustive `match` on `DataRenderType` adds a `MonotonicLine` arm.

- **Series constructors and modifiers** ([#265](https://github.com/shim9610/figgy/issues/265)). With the `helpers` feature, `SeriesConfig` gains one constructor per chart family (`line`, `scatter`, `scatter_line`, `stem`, `histogram`, `heatmap`, `contours`, `hexbin`, `rgb_image`, `vectors`, `streamlines`, `category_bars`, `box_plot`, `range_bars`, `radar`, `ternary`, `parallel`, `tri_mesh`, `energy_levels`, `feynman`, and `of_kind`), each naming its columns and drawing with the host style defaults. A constructor is named after its kind (`ChartKind`, the `DataRenderType` accessor) and none takes a colour ([#297](https://github.com/shim9610/figgy/issues/297)): `category_bars`, `box_plot`, `range_bars` and `radar` series are black, like a line or a marker, until `.color(c)` or a theme's palette colours them. The kind accessors `tri_mesh()`, `energy_levels()`, `energy_levels_mut()`, `feynman()` and `feynman_mut()` are methods of `DataRenderType` (`series.render_type.feynman()`), beside `category_bars()`, `box_plot()`, `range_bars()`, `radar()` and `parallel()`, so each constructor can carry its kind's name. Chainable modifiers set the common fields: `label`, `color`, `width`, `dash`, `marker`, `fill_to`, `x_errors`, `y_errors`, `horizontal` and `z`. `MatrixRef::columns_are_x`, `columns_are_y` and `with_layout` name a matrix. They build and edit an ordinary `SeriesConfig`.

- **More series modifiers and chart parts** ([#265](https://github.com/shim9610/figgy/issues/265)). With the `helpers` feature, `SeriesConfig` also takes one-line modifiers for what most charts of a kind set: `with_line` (a line through the markers of an x-y or ternary series), `no_markers`, `fill_to`, `fill_between`, `fill_color`, `interpolation`, `with_stem`, `error_bars`, `error_color`, `color_by` (markers, parallel, streamline and point vector series), `size_by`; `bar_border` and `bar_gap` (histograms); `range_colors`, `whiskers`, `connector` and `bar_labels` (range bars; `bar_labels` also category bars); `violin` and `outliers` (box plots); `shading`, `opacity`, `filled` (a fill under contours), `contour_levels` and `contour_labels` (fields and meshes); `vector_scale`, `arrow_head` and `pivot` (vectors); `region` (ternary). Every other field is set in a closure on its sub-style: `style_line`, `style_markers` (a size map's scale, for one), `style_stem` (a stem's own colour), `style_bars`, `style_vectors` (the minimum length), `style_contours`, `style_surface`, and `style_range_bars` and `style_box_plot`, which hand over every field of their family as `RangeBarsParts` and `BoxPlotParts` (`&mut` references; progress, slot width, raw points, per-box overrides). `horizontal()` also turns a stem sideways; a horizontal histogram names its columns swapped. New constructors `vectors_grid` (matrix components) and `vectors_3d`, and `RadialChart::with_title`, a title the radial chart accepts. Chart parts: `Color::with_alpha`; `Annotation::reference_line`, `span`, `text` and `text_rich` with `with_label`, `with_line_style`, `with_box` and `with_align`; `AxisOptions::overlay_y`; `Subplot::new` with `with_link_x` and `with_link_y`; and on the renderer's `Chart`, `with_annotation`, `with_label_format`, `without_grid`, `with_colorbar_title`, `with_polar` and `with_subplot`. A modifier or closure that does not apply to a series' family leaves it as it is.

- **`RuleKind::StreamedHistogram`** ([#284](https://github.com/shim9610/figgy/issues/284)): "histogram series require GPU-resident columns; streamed sources are not supported". The enum is `#[non_exhaustive]`, so the new variant breaks no match.

- **Overlay layers link or unlink X and Y** ([#283](https://github.com/shim9610/figgy/issues/283)). `OverlayLayer` gains `link_x: bool` (default `true`), `x_axis: AxisOptions` and `link_y: bool` (default `false`), each omitted from JSON at its default, so existing documents read and write unchanged.
  - With `link_x` off the overlay's series are scaled by `x_axis`, drawn on the top side, so series recorded on another grid or clock share the plot with an X axis of their own. With `link_y` on they are scaled by the parent's `left_y` and the overlay draws no Y axis. A linked side keeps its own axis in the document.
  - The top band is group geometry like the right one: `Config::margins`, fits, the data-area drag and handles and `auto_layout` count every overlay X axis that is drawn, and a linked Y axis adds no right band.
  - Both own axes are validated like the parent's, linked or not (`overlays.x_axis`, `overlays.y_axis`); breaks are allowed on `x_axis` (`RuleKind::BreaksAxis` now names it), group headers are not.
  - `Config::series_fit_roles` follows the links: an unlinked overlay's series leave the parent's X axis and fit its own; a linked-Y overlay's series join `left_y`. Category bars, boxes, range bars and monotonic lines on an overlay read the axes it scales by (`Config::scaling_axes`, `Config::overlay_of_layer`, `OverlayLayer::own_x` / `own_y`).
  - The hit map registers an active overlay's own X axis on the top side (`OverlayXAxisElement`, `OverlayXAxisLabelElement`, `OverlayXAxisTitleElement`; ids `overlay_<n>:axis_top`, `tick_labels_top`, `axis_title_top`) in place of the parent's top axis, and the parent's left axis while it follows `left_y`; a drag writes back into `x_axis`.
  - `AxisOptions::overlay_x(title, color)` (`helpers`), `MonotonicConfig::overlay_x_axis(index)` (its range is the monotonic calls'), and `monotonic::same_mapping` compares an overlay's own X axis.
  - `Config::apply_axis_preset` and the themes give every overlay's own axes the bottom/left frame of the preset (they are data axes), so `Minimal` and the themes built on it (the scene themes such as the line kind's `cool-slate` and `midnight`) draw no line or tick on an overlay's right or top axis either, and `Hidden` hides them.
  - `RuleKind::ViewStateOverlayRanges` and `ViewStateSubplots` now read "…one Y and one X range per overlay layer", since a view state carries both (`ChartViewState::overlay_x`).
  - **Migration:** a Rust literal of `OverlayLayer` names the three new fields or ends with `..OverlayLayer::default()`.
- **Math in labels, as matplotlib writes it** ([#272](https://github.com/shim9610/figgy/issues/272)). `text::rich_segments_from_label(&str)` and `RichText::from_label(text, color, size, font)` read a label the way matplotlib does: `$…$`, `\(…\)` and `$$…$$` spans are TeX (the segments `RichText::from_tex` gives), `\$` is a dollar sign, text outside math maps Unicode super- and subscripts as `rich_segments_from_text` does, and a string whose TeX does not parse is shown as written, with each `\$` as `$` (no panic, no error). Every convenience function that takes text as `&str` converts it through this one function: `SeriesConfig::label`, `Annotation::text`, `AxisOptions::overlay_y` and `RadialChart::with_title`. The text types' own constructors stay explicit: `RichText::plain` is plain text and `RichText::from_tex` is math. Breaking for text that holds a `$`: see the renderer entry for the migration.

- **Tick labels make way at corners and break marks** ([#272](https://github.com/shim9610/figgy/issues/272)). Where two axes of a rectangular chart meet, one axis' tick labels yield to the other's (a y axis to the x axis, an x axis only to a categorical y axis; a categorical axis never yields), and on a 3D chart the z labels yield to the floor's labels: a label whose box (its width by its digits' height, 0.7 em) overlaps the other axis' label nearest the corner is dropped. A label whose box overlaps a slash of its axis' own break mark is dropped too. Two boxes overlap here when they come within a small visual gap of each other, closer than it both across and along the screen: 2 px in total between two labels in the default 18 px tick label font, each box's half read as that share of its own font, so `(a + b) / 18` px between an `a` px and a `b` px label, scaling with the display or export scale. Boxes 1 px apart at 18 px count and labels the gap apart or more stay, so labels that look separate are kept; the kept labels are chosen with the chart at rest, so a drag moves them as one; a 2x export keeps the labels of 1x; and an axis never drops below two labels. Drawing, hit testing, selection and auto layout see the same labels. The new `LabelStyle::clearance: LabelClearanceMode` chooses it per axis: `Auto` (the default, omitted from JSON, so older documents parse and re-serialize byte for byte) as above, `Keep` drops no label for a corner or a break mark. At a corner the yielding axis' setting alone decides: a `Keep` y axis keeps its corner label, a `Keep` x axis does not stop the y label from yielding. **Migration:** a `LabelStyle { .. }` struct literal or exhaustive pattern adds `clearance`: `LabelClearanceMode::Auto` for the default, `Keep` to draw every label as model 0.12 did.

- **A click goes to the element the pointer is on** ([#272](https://github.com/shim9610/figgy/issues/272)). `HitMap::hit_test` no longer takes the topmost element whose padded hit region holds the point: where the padded regions of several elements overlap, an element whose own, unpadded geometry holds the point wins over one that reaches it only with its selection padding, among padding-only hits the one whose geometry is nearest wins, and ties keep the topmost registration. A point within one pixel of an element's geometry (`select::INK_FRINGE`, the reach of an antialiased edge or a border straddling its box) counts as on it. Backgrounds (`Selectable::is_background`: the data area, a subplot's frame, a decoration map's plot region) take no part: one answers only where no element above it holds the point, so a label's padding still grabs the label over the plot. Hit testing, selection and the start of a drag all follow this rule. New, both additive: `Selectable::is_background` (default `false`) and `SelectionGeometry::hit_distance`, how far the point stands from the element's own geometry where its hit region holds it.

- **Axis units: an axis prints its values in another unit** ([#273](https://github.com/shim9610/figgy/issues/273)). `AxisOptions::unit: Option<AxisUnit>`, with `AxisUnit { scale, offset }`, makes the axis print `shown = scale * value + offset` without the host converting the data: 16-bit ADC counts as volts (`scale = 5/32768`), kelvin as degrees Celsius (`offset = -273.15`), seconds as milliseconds. The data, `min`, `max`, `breaks`, `cross_at`, annotations and picks stay in data units. The ticks are planned in shown units over the shown range (`AxisOptions::shown_range`), so the labels are round numbers after the conversion (`0, 0.5, 1.0 V`, not converted counts), and each tick is placed at its data position `(shown - offset) / scale`: `tick::major_ticks` and `minor_ticks` walk the shown grid, still in increasing data order for a negative scale, and `tick::shown_tick_value` gives the walked value a label prints, so `0.1 + 0.2` noise never reaches a label. `major_spacing` is read in shown units; `auto_ticks`, `auto_significant_digits` and the range helpers plan for the shown range. The label format (`Decimal`, `Percent`, `Power`, `Plain` and the rest) applies to the shown value. A logarithmic axis walks decades of the shown value. Drawing, grid lines, auto layout, hit testing, selection and drag, the corner and break-mark clearance, and SVG / PDF / PNG export, all use the same ticks, on the Cartesian axes, overlay axes, the colourbar axis, the polar radius (and angle) axis, ternary and 3D box axes. A linked subplot axis takes its target's unit with its spacing. `Config::validate_chart` refuses a scale that is not finite and non-zero (`RuleKind::AxisUnitScale`), an offset that is not finite (`AxisUnitOffset`), a logarithmic axis' unit unless `offset == 0` and `scale > 0` (`AxisUnitLog`), and a unit on a probability axis (`AxisUnitProbability`), an axis with `Timestamp` labels (`AxisUnitTimestamp`) or a categorical axis (`AxisUnitCategorical`); `AxisOptions::validate_unit` and `effective_unit` apply the same checks. With the `helpers` feature, `AxisOptions::unit(scale, offset)` sets it and chooses the spacing for the shown range. `None` is the default and is omitted from JSON, so older documents parse and re-serialize byte for byte. **Migration:** an `AxisOptions { .. }` struct literal or exhaustive pattern adds `unit: None` (or `unit: _`).

- **Themes per chart kind** ([#265](https://github.com/shim9610/figgy/issues/265), [#291](https://github.com/shim9610/figgy/issues/291)). With the `helpers` feature, `model::theme` holds `Theme`: a look written into the document once, never stored as a name, and made for one kind of chart.
  - **Kinds.** `ChartKind` names the 19 kinds a theme is made for: `Line`, `Scatter`, `ErrorBars`, `Histogram`, `CategoryBars`, `Distribution`, `RangeBars`, `Stem`, `Field`, `VectorField`, `Surface3d`, `TriMesh`, `Polar`, `Radar`, `Parallel`, `Ternary`, `Probability`, `EnergyLevels` and `Feynman` (`ChartKind::ALL`; `name()` and `Display` give `line`, `error-bars`, … as the browser API and error messages spell them). `ChartKind::of(&config, &series, layer)` reads the kind of the base chart or of a subplot from its coordinates, its axes and the series drawn on it and its overlays, and is `None` for a chart that draws no series yet. The coordinates decide first (3D, ternary, parallel, then radar or polar); a rectangular chart that mixes families takes the most specific one, in the order Feynman, energy levels, a probability axis, vectors, a triangle mesh, a field, range bars, boxes, category bars, a histogram, stems, error bars, then scatter when no x-y series draws a line and line otherwise.
  - **The default look.** `Theme::default()` is the documented default look of a line chart; with another `kind` it is that kind's, and applying it to a default document changes nothing. Themes have no names: the named looks are the theme families of #295, and any other look is a `Theme` value the host builds or edits.
  - **Applying.** `Theme::apply(&mut config, &mut series, ThemeScope)` writes the chrome of the charts in scope and their overlays, and styles the series drawn there; the legend symbols follow the new series look. `apply_chrome(&mut config, &series, ThemeScope)` writes the chrome alone and `style_series(&mut series, index)` styles one series. `apply` and `apply_chrome` return `Result<(), ThemeError>` and a refusal changes nothing: `ThemeError::WrongKind { theme, chart, layer }` when the base chart or a subplot in scope is of another kind than `Theme::kind` (a chart without series takes any theme), and `ThemeError::UnsupportedDrawStyle { series_id }` for a draw style that cannot draw a series, which the renderer and the browser wrappers check before applying.
  - **The chrome** (`ChromeTheme`): `background`, `plot_background`, `draw_style`, `axis_preset`, `ticks` (`false` hides the ticks of every side the frame gives some and keeps their length, so the tick labels stay where they are: an open frame without ticks), `ink`, `frame_ink`, `label_ink`, `legend_ink`, `axis_width`, `major_tick_length`, `minor_tick_length`, `font`, `title_size`, `axis_title_size`, `tick_label_size`, `legend_size`, `grid` (`GridTheme`: a `GridLine { show, color, width, style }` each for `major_x`, `major_y`, `minor_x`, `minor_y`), `legend_fill`, `legend_border`, `legend_padding`, `colorbar` (`ColorbarTheme`: `border`, `border_width`, `thickness`, `length`, `gap`, `ticks`, `label_size`, `title_size`) and `highlight` (`HighlightTheme`: `color`, `outline_width_px`, `point_radius_extra_px`, `contour_width_extra_px`).
  - **The series parts** (`SeriesTheme`). `palette`: series `i` takes `palette[i % len]`, an empty palette keeps every colour. Then one part per family, where an `Option` field that is `None` keeps each series' own value:
    - `lines` (`LineTheme`): `line_width`, `fill_opacity`, `marker_size`, `marker_opacity`, `stem_width`, `stem_opacity`, `error_bar_width`, `error_cap_width`, `error_cap_size`;
    - `bars` (`BarTheme`): `border_color`, `border_width`, `gap`, `material`, `corner_radius`, `texture_strength`, `gloss`, `outline`, `outline_width`, `outline_color`, `color_by_category`;
    - `boxes` (`BoxTheme`): `material`, `gloss`, `ink`, `outline`, `outline_width`, `median_width`, `whisker_width`, `caps`, `violin_outline`, `mean_color`, `outlier_color`, `point_size`, `point_opacity`, `color_by_category`;
    - `fields` (`FieldTheme`): `colormap`, `nan_color`, `fill_opacity`, `contour_color`, `contour_width`, `contour_shade`, `contour_label_color`, `contour_label_size`, `contour_label_padding`;
    - `vectors` (`VectorTheme`): `width_px`, `head_length_px`, `head_width_px`;
    - `radar` (`RadarTheme`): `line_width_px`, `marker_size_px`, `fill_opacity`;
    - `range_bars` (`RangeBarTheme`): `up`, `down`, `total`, `states`, `whisker_width`, `connector_color`, `connector_width`, `remaining_opacity`;
    - `ternary` (`TernaryTheme`): `regions`, `region_opacity`, `region_outline`;
    - `parallel` (`ParallelTheme`): `name_size`;
    - `surfaces` (`SurfaceTheme`): `material`, `gloss`, `wireframe`, `wireframe_color`, `wireframe_width`;
    - `energy_levels` (`EnergyLevelTheme`): `axis_preset`, `level_width`, `limit_color`, `limit_width`, `transition_color`, `transition_width`, `band_fill`, the label looks `level_labels`, `transition_labels`, `limit_labels`, `band_labels`, `group_headers` and `column_labels` (`Option<TextLook { color, size }>`), and `continuum_fill`;
    - `feynman` (`FeynmanTheme`): `axis_preset`, `width`, `wave`, `coil`, `head_length`, `head_width`, `dot_radius`, `label_scale`, the particle colours `photon`, `gluon`, `boson` and `scalar`, and the label looks `vertex_labels` and `line_labels` (the stored label size, drawn `label_scale` times as large).
  - **Per-category colours.** With `bars.color_by_category` or `boxes.color_by_category`, a chart that draws exactly one category-bar series, or exactly one box plot series, takes one palette colour per category in reading order, written as the series' per-category overrides by `Theme::apply`.
  - **Contour shading.** `fields.contour_shade: Some(factor)` colours every contour level in the colourbar's colour at that level multiplied by `factor`; only `Theme::apply` writes it, to a chart that has a colourbar.
  - **Energy-level continua.** `energy_levels.continuum_fill` fills the continuum spans of the energy-level series in scope, found by `EnergyLevelSeries::is_continuum_id(series_id, annotation_id)` (new).
  - **Radial themes.** The radial chart has its own: `RadialTheme`, applied with `RadialTheme::apply(&mut RadialChart)`; `RadialTheme::default()` is the documented look. Fields: `palette` (the top-level slices), `child_tint` (the slices below them, each ring paler than the one inside it), `background`, `label_color`, `font_size`, `title_size`, `material`, `gloss`, `roughness`, `texture_strength`, `texture_scale`, `shadow`, `tilt_degrees`, `depth`, `bevel`, `gap_degrees`, `inner_corner`, `outer_corner` and `outline`. Values, labels, the slice structure, the kind, the light, the hover response, the font family and a slice's own style stay. A sunburst keeps its flat view under a tilted theme, since a sunburst with a tilt or a depth is not a valid document.
  - **What stays.** A theme keeps ranges, scales, tick spacing, label formats, categories, axis breaks, the chart area, offsets, all text, the annotation layer, the layer structure, series ids, columns and labels, and the selection's refs. Energy-level and Feynman charts take a frame of their own (`Grotrian`, `Hidden`). Every field of a theme is public: a host edits a copy before applying it.

- **Theme families: one name themes every chart kind** ([#295](https://github.com/shim9610/figgy/issues/295)). With the `helpers` feature, `theme::ThemeFamily` is a named look with a member `Theme` for every `ChartKind` and a member `RadialTheme`: `gallery` (white paper, navy ink, a slate frame, a pale grid), `cool-slate` (a light dashboard), `midnight` (a dark screen) and `warm-paper` (cream paper and brown ink). Every member draws in the Precise style. The families are the only theme names: a look outside them is a custom `Theme` value.
  - **Members.** Each member is designed in the family's chrome and colours for its kind; on `midnight` every colour map starts at a blue that stands off the screen and every label of the energy-level and Feynman members is set in a pale ink. The radial members are a ceramic donut (`gallery`), a flat donut (`cool-slate`), a pearl donut (`midnight`) and an outlined toon pie (`warm-paper`).
  - **Lookup.** `ThemeFamily::ALL`, `ThemeFamily::NAMES`, `ThemeFamily::named(name)` (an `Option`), `ThemeFamily::parse(name)` (a `Result` that refuses with `ThemeError::UnknownName`), `name()`, `theme(kind)` and `radial()`.
  - **Applying by name.** `Theme::apply_named(name, &mut config, &mut series, ThemeScope)` applies the family `name` to each chart in scope, the base chart and every subplot, as the member of that chart's own kind (`ChartKind::of`), so a dashboard whose subplots mix kinds takes one name; a chart without series takes the `line` member. Every chart is checked before any is written, so a refusal changes nothing.
  - **`Theme::for_chart(name, &config, &series, layer)`** returns the member of the family `name` that one chart takes, to edit and apply as a custom theme.
  - **`RadialChart::apply_theme(name)`** applies a family's radial member by name; any other name is refused with `ThemeError::UnknownName` and changes nothing.
  - **`Theme::apply_to_its_kind(&mut config, &mut series, draws)`** applies a custom theme to the charts of its kind: the base chart and every subplot of `Theme::kind` or without series, leaving charts of another kind as they are; it is refused only when no chart is of its kind. `draws(style, render_type)` is the renderer's `draw_style_supports`, which the model cannot answer.
  - **Typed errors.** `ThemeError` is `WrongKind { theme, chart, layer }` (a custom theme applied to a chart of another kind), `UnsupportedDrawStyle { series_id }` (a custom theme's draw style cannot draw a series in scope), `UnknownName { name, names }` (not a family name; `names` is `ThemeFamily::NAMES`) and `SubplotIndex(SubplotIndexError)` (a `ThemeScope::Subplots` or `BaseAnd` past the subplots). `SubplotIndexError { index, count }` (`RuleKind::SubplotIndex`, `SubplotIndexError::check(index, count)`) is an error of its own, which the subplot setters return. Every message says what to do next: the family names, a family, the Precise style or the scope.
  - **Themes as values.** Behind the `serde` feature, `Theme`, its parts, `RadialTheme`, `ChartKind` (as its name, `"line"`, `"surface-3d"`, …) and `AxisPreset` serialize, for a host that edits a theme as JSON. Every field of `Theme`, its parts and `RadialTheme` has a default, the documented look's value (`Theme::default()`, `RadialTheme::default()`, and `Default` on every part), so a theme saved before a field was added still parses. Themes are not part of the document format.

- **A fill for the whole chart area** ([#265](https://github.com/shim9610/figgy/issues/265)). `Config::background: Option<Color>` paints the chart area under everything the chart draws: the plot fill, the grid, the data and the decorations. `None` (key absent in JSON) is the transparent chart area every document had, so older documents read and write as before. A subplot fills its own chart area from its own `background`; overlay layers and line-offset members draw none. In the Milkyway style the deep-space backdrop takes its place, as it takes the plot fill's. An exhaustive `Config { .. }` literal or pattern adds `background`.

- **Host defaults for the series styles and the chart frame** ([#265](https://github.com/shim9610/figgy/issues/265)). With the `helpers` feature, `Default` now covers `Config`, `ChartTitleOptions`, `AxisTitleOptions`, `GridOptions`, `ColorBarOptions`, `Legend` and `ChartArea` (each the value `default` builds), and the series styles a document always spells out: `Stem`, `DataScatterStyleConfig`, `DataErrorBarStyleConfig`, `DataBarStyleConfig`, `VectorStyle`, `FieldFillConfig`, `ContourLabelConfig`, `RangeConnector` and `SurfaceWireframe`. Strokes take the black, 1 px ink of the line default; bars fill with the first colour of the balanced palette. `AxisOptions` and `LabelStyle` have none, since their default differs by axis.

- **One source per document default; `Default` for hosts only** ([#266](https://github.com/shim9610/figgy/issues/266)).
  - **One value per default.** The value a field takes when a document omits it is now defined once for every serialized type, so `Default`, the `default` module and the parser always agree. `Violin::DEFAULT_BOX_WIDTH` keeps its value. Documents parse and serialize exactly as before.
  - **New `helpers` feature (on by default).** The host conveniences sit behind it: `impl Default` on those types and the `default` module (now `figgy_model::helpers::default`, still reachable as `figgy_model::default`). The model and the renderer do not use them.
  - **Named functions in place of defaults.**
    - `AnnotationLayer::empty()` and `DataSelectionsConfig::empty()` mean "nothing".
    - `Config::effective_bar_groups()` resolves an omitted `bar_groups` once. `BarGroups` is now `Copy`.
    - `SurfaceStyle::resolved(Option<&SurfaceStyle>)` gives the surface look an unset style draws with.
    - `RadialStyle::label_raster_key` and `RadialInteraction::label_raster_key` neutralize what the radial label raster ignores.
  - **Migration:** a build with `default-features = false` adds `features = ["helpers"]` to keep `Default` and `figgy_model::default`.

- **Wavelength labels written by the renderer, and corner notes** ([#258](https://github.com/shim9610/figgy/issues/258)).
  A `Transition` holds one wavelength, `wavelength: Option<f64>` and
  `wavelength_uncertainty: Option<f64>`: the host writes the NIST column
  it chose (observed or Ritz). `EnergyLevelStyle.wavelength_labels:
  Option<WavelengthLabels>` gives every transition with a wavelength and
  no host `label` a drawn label: the value in a `PlainNumberFormat` (at
  most `MAX_WAVELENGTH_DECIMALS` = 17 fixed decimals), then ` {unit}` when
  the labels' own `unit: Option<String>` is set (the host's text: `nm`,
  `Å`, `nm (air)`; `None` writes the number alone), in the font, size and
  colour of its `text`. The labels own their unit. A host `label` wins.
  `Transition::drawn_label` returns the label that is drawn. A formatted
  label is placed, drawn, picked, dragged and exported as a host label is.
  The renderer only formats the host's value: it converts no unit.
  `AnnotationKind::Text` gains `align: NoteAlign` (nine points: corners,
  edge middles, centre; `TopLeft`, the old placement, by default and
  omitted), the point of the block that sits on the anchor.
  `AnnotationLayer::add_corner_note(text, corner)` adds a text item at a
  corner or edge of the plot, its block inside it, and returns its index:
  a note that owns its text, such as the unit of the chart's values, and
  is hit, selected, dragged, hidden, serialized and exported as any text
  item. New rules: `WavelengthLabels`, `WavelengthUnit`. Energy levels are
  new in this cycle, so no released document or code names a wavelength
  field.
  **Migration:** an `AnnotationKind::Text { .. }` literal names
  `align` (`NoteAlign::TopLeft` keeps the old placement).

- **Energy-level labels keep off other columns** ([#248](https://github.com/shim9610/figgy/issues/248)).
  After stacking, a level or band label that lies on another column's level
  stroke or band fill, on a limit line, or on another label moves: its
  stacked group (or collapsed run) as one, or a single label taken out of
  its stack, to its column's other side, above its stroke (a lone label),
  or up or down by quarters of a label height (a stack by at most one
  height, a lone label by two and a half), wherever it overlaps least
  inside the plot, with a leader line when it moved. A label the host
  dragged keeps its place. No API or serialized field changes.
- **Break gaps in pixels; two broken axes meet as a cross** ([#249](https://github.com/shim9610/figgy/issues/249)).
  `AxisBreaks.gap` (a fraction of the axis length) is replaced by
  `gap_px: f32`, the gap's width in logical pixels (default 8, at most
  `MAX_AXIS_BREAK_GAP_PX` = 200; `Config::scaled` scales it), so the x and
  y gaps of one chart are the same width whatever the plot's aspect.
  Axis breaks are new in this cycle (#200), so no released document
  carries `gap`. Placing a value now needs the axis' drawn length:
  `layout::BreakMap::of(axis, len)` and `layout::axis_fraction(value,
  axis, len)` take it (the data area's width for x, its height for y), and
  `chrome::line::axis_fraction(value, axis, side, plot)` and
  `chrome::line::axis_len(side, plot)` give it from the plot;
  `BreakMap::cuts(axis)` is the gap-free map for questions that need no
  length (is a value in a cut, the per-piece tick plan). When both axes
  are broken and frame their pieces, each frame stops at the other axis'
  gap, so the gaps meet as a cross instead of one frame running across the
  other's gap: `chrome::line::emit_axis`, `emit_axis_strokes` and
  `each_axis_stroke` take the perpendicular axis (`across:
  Option<&AxisOptions>`). Each frame now stands inside its own piece at
  the piece's pixel edge, so the clear space between two frames is the
  gap's own width; the axis line's pieces and their slashes end on the
  same pixel edge, a tick at a piece's end stands on that piece's frame
  row, and a grid line on a gap edge stays inside its piece
  (`chrome::grid::emit_grid` takes the display or export `scale`), so a 2x
  export stays the 1x one doubled.
  **Migration:** replace `gap: f` with `gap_px: f * axis_length_px` (or
  drop it for the 8 px default), and pass the axis length to `BreakMap::of`
  and `layout::axis_fraction`.
- **Typed validation reasons** ([#215](https://github.com/shim9610/figgy/issues/215)).
  A refused rule is a `RuleKind` value (new module `rule`, re-exported at the
  crate root): one `#[non_exhaustive]` enum for the model's and the
  renderer's rules, a unit variant per rule (`PolarImage`,
  `StemsWithoutMarkers`, `HexagonalShading`, …) and variants with fields for
  the rules that report ids, counts or lengths
  (`CategoryBarColumnLength { column, len, categories }`,
  `InvalidMath { error }`, …). Its `Display` is the sentence the error
  carried before, byte for byte, and `RuleKind::code` the variant's name.
  `ConfigError` carries `kind: RuleKind` in place of `reason: &'static str`
  (`ConfigError::reason()` returns the sentence), and every model
  `validate` method and validation helper that returned
  `Result<_, &'static str>` returns `Result<_, RuleKind>`: the axes,
  categories, breaks, series kinds, styles, annotations, layers, polar,
  ternary, parallel, 3D, energy-level and Feynman rules, the legacy
  document readers and `RadialChart::validate`. The `*_REASON` constants
  (`ContourLabelConfig::INVALID_SPACING_REASON`, …) are `RuleKind` values.
  Errors are not serialized, so documents are unchanged. Migration: match
  `err.kind` (or `Err(kind)`) against a `RuleKind` variant instead of
  comparing strings; code that wants the text calls `to_string()` on it.

- **Feynman diagrams** ([#234](https://github.com/shim9610/figgy/issues/234)).
  A DataLess series kind, `DataRenderType::Feynman(FeynmanSeries)`: the
  topology is the data (vertices with an incoming, outgoing or internal
  role, propagators naming two vertices and a `ParticleLine`: plain,
  fermion, antifermion, photon, charged boson, gluon, scalar, charged
  scalar, ghost, Majorana, graviton, double line), with optional vertex
  positions, markers, bends, labels and momentum arrows.
  `FeynmanSeries::positions` places every unplaced vertex by a deterministic
  layout (legs on the early and late edges of the frame, the rest at the
  mean of their neighbours; bubbles on a circle), and `place_vertices` commits it into `at`, the auto-fit pattern; a
  layout whose solver stops converging is an error, and so is working
  memory that cannot be allocated; `positions`, `extent`, `place_vertices`,
  `emit`, `pick`, `drag_vertex` and `drag_bend` return it. `FeynmanSeries::emit`
  and `pick` place, draw (through `Sink::path` for arcs, waves and coils)
  and pick a diagram from one placement. Only the part of each line inside
  the plot is sampled, so drawing and picking cost the same at any zoom. A pick outside the plot answers nothing; a
  vertex answers within the pick distance of its marker and there wins over
  its own lines, so a leg end picks. Parallel lines fan within 170
  degrees, each on its own arc, however many. The picked part is drawn in
  `style.picked` (`color`, `width_extra_px`), a picked label boxed.
  `drag_vertex` (which commits the layout on the first drag), `drag_bend`
  and `drag_label` (by list and row) edit it;
  `Config::validate_feynman` holds a series to a rectangular chart with a
  numeric `bottom_x`. Vertex and propagator ids are held to be unique. `PickedDataRef` gains `FeynmanVertex`,
  `FeynmanPropagator` and `FeynmanLabel` (serde kinds `feynman_vertex`,
  `feynman_propagator`, `feynman_label`), stepped by `step_selection` over
  the rows and the Feynman series. `SeriesConfig::is_dataless` names the
  energy-level and Feynman kinds. A diagram may have any number of vertices
  and propagators. Migration: an exhaustive
  match on `DataRenderType` or `PickedDataRef` adds the new arms.
- **A hidden axis preset** ([#234](https://github.com/shim9610/figgy/issues/234)).
  `AxisPreset::Hidden` switches off every axis line, tick and tick label
  and the grid, keeping titles, ranges and margins: the frame of a figure
  that is its own picture, such as a Feynman diagram. The web wrapper's
  `AxisPreset` mirror gains it. Migration: an exhaustive match on
  `AxisPreset` adds the arm.
- **Stroked paths in the sink** ([#234](https://github.com/shim9610/figgy/issues/234)).
  `Sink::path(slot, &[PathSegment], &StrokeStyle)` places a stroked path of
  straight and cubic segments, stroked as one path so a dash runs along it
  without restarting: the Feynman propagators' arcs, waves and coils.
  `PathSegment` (`Move`, `Line`, `Cubic`, `Close`) is public in
  `model::sink`, and `DrawnPart::Path { points, width }`
  records every point a path names, control points included, so its
  extent bounds the curve. The canvas sink strokes it, the
  vector export writes it as one SVG `<path>` or PDF path with its cubics
  kept, and the geometry sinks bound it. Migration: an implementation of
  `Sink` adds `path` (a sink that ignores strokes adds an empty one, or
  forwards each segment to `stroke`); an exhaustive match on `DrawnPart`
  adds the `Path` arm.
- **Too many explicit contour label anchors is an error** ([#107](https://github.com/shim9610/figgy/issues/107)).
  `ContourLabelConfig::validate` rejects an `anchors` list longer than the new
  `MAX_CONTOUR_LABEL_ANCHORS` (1024) with
  `ContourLabelConfig::TOO_MANY_ANCHORS_REASON`. Registration, series edits,
  prepare and export report it as `InvalidSeriesConfig`. Before, the renderer
  kept the first 1024 valid anchors and dropped the rest silently. The limit
  is unchanged. Migration: a host that passed more than
  1024 anchors keeps at most 1024 itself.

- **A legend symbol names its series** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `RichSegment` gains `series_id: Option<String>`, and
  `series_symbol_segments` sets it on the symbol it makes.
  `update_legend_symbols_preserving_text` pairs each entry with the series
  its symbol names. Before, it paired the i-th entry with the i-th series.
  So an entry now keeps its own mark when series are reordered or when a
  series has no entry; before, a series without a label shifted every later
  entry onto its neighbour's mark. New `legend_entry_of_series(content,
  series, id)` and `legend_entry_series_id(content, index)` find an entry
  by its series. The key is additive (written only when set); a symbol
  without it, from an older document, still pairs by position and names
  its series once it is restyled. Migration: code that builds a
  `RichSegment` with every field listed adds `series_id: None`.
- **`Column` holds values only** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `Column<T>` loses its `min` and `max` fields: the renderer measures a
  column's statistics when it uploads the values. The upload helpers `UploadValues::min`/`max` and
  `BoxColumn::min`/`max`, which existed to supply them, are removed.
  Migration: write `Column { data }`; drop the code that computed the two
  bounds.
- **The model places the axis chrome** ([#160](https://github.com/shim9610/figgy/issues/160)).
  Tick planning, formatting and label pruning, the timestamp ticks, and the
  placement of the grid, the axes with their ticks and tick labels and the
  colourbar's axis and labels (rectangular, polar, ternary, 3D box and
  parallel charts) moved from the renderer into the model's
  `chrome` module, measured through `MeasureText` alone. Under any measure
  the drawn tick labels and axis strokes now have bounds, hit tests and drag
  containment; before, only the renderer's measure placed them and any
  other left tick labels without bounds. The renderer paints the same
  placement, so its raster, hit tests and exports are unchanged.
  `MeasureText::emit` is removed; `MeasureText::measure_plain(text, family,
  size)` is new, with a default that measures the text as a plain
  `RichText`. Migration: a `MeasureText` implementation drops its `emit`;
  one whose plain-text measurement differs from its rich-text one
  overrides `measure_plain`.
- **The readers' companion types** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `BarSeries`, `BoxSummary`, `BoxPlotDirection`, `BoxPlotSeries`,
  `RadarTarget`, `RadarGridShape`, `RadarStyle` and `RadarSeries` exist only
  inside `CategoricalChart`, `BoxPlotChart` and `RadarChart`, the readers for
  documents written before 0.13 ([#341](https://github.com/shim9610/figgy/issues/341)
  dropped their `#[deprecated]` attributes).
- **Unused items removed** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `DataConfig` (a lone `data_id`), `DataCell` (a bundle of columns nothing
  built), `default::default_rich_text` (an empty black 12 px `RichText`) and
  `BoundedTitleOptions::has_text` had no user. A host that used one writes
  it in place: `RichText { segments: Vec::new(), color: Color::BLACK,
  font_size: 12.0, font: String::new(), align: TextAlign::Left }`, and
  `title.visible && !title.text.segments.is_empty()`.
- **One radial title** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `RadialChart::title`, the plain string drawn in the chart's font when
  `chart_title` was absent, is removed with `normalize_title`:
  `chart_title` is the chart's only title. `RadialChart::set_title_text`
  makes a plain title in the chart's current font at 1.5 × `font_size` and
  in `label_color`, keeping an existing title's visibility; an empty text
  removes the title. A document that still carries `title` is read into
  `chart_title` in the document's font when it has none (an empty `title`
  reads as no title, and a `title` beside a `chart_title` is dropped, as it
  was never drawn), and only `chart_title` is written. Behaviour change: a
  plain title no longer follows a later edit of `font_family`, `font_size`
  or `label_color`; call `set_title_text` again. Migration:
  - `chart.title = text.into()` → `chart.set_title_text(text)`;
  - `RadialChart { title: text.into(), .. }` → build the chart, then
    `set_title_text(text)` once its font is set;
  - `chart.normalize_title()` → nothing (the title is already rich).
- **One selection per chart** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `Config::picked_points` (`PickedPointsConfig`, `PickedPointRef`), the
  point-only selection drawn beside `picked_data`, is removed:
  `Config::picked_data` holds every selection, points as
  `PickedDataRef::Point`. A document that still carries `picked_points` is
  read into `picked_data`: its refs become `point` refs after the ones
  `picked_data` lists, and when the document has no `picked_data` its
  `visible`, `ring_color`, `ring_width_px` and `radius_extra_px` become
  `visible`, `highlight_color`, `outline_width_px` and
  `point_radius_extra_px`. Beside a `picked_data`, the points take its look,
  and hidden points (`visible: false`) are dropped. Only `picked_data` is
  written, so such a document re-serializes in the new form. Migration:
  - `PickedPointsConfig { visible, refs, ring_color, ring_width_px,
    radius_extra_px }` → `DataSelectionsConfig { visible, refs,
    highlight_color, outline_width_px, point_radius_extra_px,
    ..Default::default() }`;
  - `PickedPointRef { source_id, series_id, point_index }` →
    `PickedDataRef::Point { source_id, series_id, point_index }`;
  - a `Config { .. }` literal or pattern drops `picked_points`.
- **One coordinate system per chart** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `Config`'s four optional systems (`polar`, `ternary`, `view_3d`,
  `parallel`), whose exclusivity three validators checked, are one field,
  `Config::coordinates: Coordinates` (`Cartesian`, `Polar`, `Ternary`,
  `View3d`, `Parallel`). `Config::polar()` / `polar_mut()` /
  `set_polar(Option<..>)` and their `ternary`, `view_3d` and `parallel`
  siblings read and set one system; `set_*(None)` makes a chart of that
  system rectangular and leaves another system alone. On the wire nothing
  changes: the system is written as the one key it always was, at its
  place among the chart's keys; a document naming two systems, which no
  renderer drew, is now refused when it is read. Migration:
  - `config.polar` → `config.polar()` (an `Option<&PolarOptions>`);
    `config.polar.as_mut()` → `config.polar_mut()`;
  - `config.polar = Some(p)` → `config.set_polar(Some(p))` or
    `config.coordinates = Coordinates::Polar(p)`;
  - a `Config { .. }` literal names `coordinates` instead of the four
    fields; `Coordinates::from_options(polar, ternary, view_3d, parallel)`
    builds it from the four options.
- **Composed render types** ([#160](https://github.com/shim9610/figgy/issues/160)).
  The nine marker / line / error-bar combinations of `DataRenderType`
  (`Scatter`, `Line`, `ScatterLine`, `ScatterErrorbarX`, `ScatterErrorbarY`,
  `ScatterErrorbarXY`, `LineScatterErrorbarX`, `LineScatterErrorbarY`,
  `LineScatterErrorbarXY`) are one set, `DataRenderType::Xy(XySeries {
  scatter, line, errors, stem })` (`stem`: #206, `None` for these), with
  `ErrorBars { x, y, style }`; the three
  field combinations (`Heatmap`, `Contour`, `HeatmapContour`) are
  `DataRenderType::Field(FieldSeries { matrix, fill, contour, surface })`.
  `XySeries::validate` and `FieldSeries::validate` hold the combinations a
  series can draw (markers or a line; error bars with markers; a fill or
  contours; a surface look with a fill), and `Config::validate_series`
  checks them. On the wire nothing changes: documents keep the
  one-variant-per-combination form and parse and re-serialize byte for
  byte; serializing a combination with no written form fails. Migration:
  - `DataRenderType::Scatter { scatter }` →
    `DataRenderType::Xy(XySeries { scatter: Some(scatter), line: None, errors: None, stem: None })`;
    `Line { line }` → `line: Some(line)`; `ScatterLine` → both;
  - `ScatterErrorbarX { scatter, err_x, err_style }` →
    `Xy(XySeries { scatter: Some(scatter), line: None, errors:
    Some(ErrorBars { x: Some(err_x), y: None, style: err_style }), stem: None })`, and
    likewise the `Y`, `XY` and `LineScatterErrorbar*` forms;
  - `Heatmap { matrix, fill, surface }` →
    `Field(FieldSeries { matrix, fill: Some(fill), contour: None, surface })`;
    `Contour { matrix, contour }` → `fill: None, contour: Some(contour),
    surface: None`; `HeatmapContour` → both;
  - a `match` reads the parts instead of listing combinations, for example
    `DataRenderType::Xy(xy) => xy.line.as_ref()`.
- **Stem and lollipop plots** ([#206](https://github.com/shim9610/figgy/issues/206)).
  `XySeries` gains `stem: Option<Stem>`: stems from a baseline to each
  point, drawn with the series' markers. `Stem { baseline, direction,
  color, width, line_style }`: the baseline in data units of the value
  axis, `direction` (`CategoryBarDirection`, `Vertical` along y by
  default, `Horizontal` along x for a lollipop), the stroke colour, width
  in logical pixels and dash (`Solid` by default). The column roles never
  swap. On the wire the eight marker variants (`Scatter`, `ScatterLine`,
  `ScatterErrorbar*`, `LineScatterErrorbar*`) carry an optional `stem`
  key, omitted when `None`, with `direction` and `line_style` omitted at
  their defaults. `XySeries::validate` refuses stems without markers, a
  non-finite baseline and a width that is negative or not finite; polar
  charts refuse stems ("stems are not drawn on polar axes"), and so do 3D
  charts ("stems draw flat: not on a 3D chart"). `ColorCycle` recolours a
  stem with the rest of the series. Migration: an `XySeries { .. }`
  literal adds `stem: None`, and a pattern that names every field adds
  `stem` or `..`.
- **Heatmaps and contours on polar charts** ([#208](https://github.com/shim9610/figgy/issues/208)).
  `Config::validate_series_on_polar` accepts a field series. It refuses a
  hexagonal lattice ("a hexagonal grid is drawn on a rectangular chart")
  and a field on a `GridShape::Polygon` grid ("a polar heatmap's cells
  follow circular rings: not on a polygon grid"). An image keeps its
  refusal under its own reason, "images are not drawn on polar axes"
  (previously "field and contour series are not drawn on polar axes").
  No type or serialized key is added: a polar heatmap document parses and
  re-serializes byte-identically.
- **Probability axis scales** ([#209](https://github.com/shim9610/figgy/issues/209)).
  `AxisScale::Probability(ProbabilityScale)` places a probability `p` in
  `(0, 1)` at `F⁻¹(p)`: `Normal` (probit, Wichura's AS241 `PPND16`, its
  inverse through Cody's `erfc`), `Weibull` and `Logistic`, in the new
  module `probability`. `AxisScale::forward` / `inverse` map a value to
  and from its scale; the geometry (`axis_fraction`, `axis_cross`, the break
  map), the annotation space (`AxisMap::Probability`), `shift_axis` (line
  offsets in units of `F⁻¹(p)`) and the ticks use them.
  `guarded_probability_range` and `PROBABILITY_RANGE_FALLBACK` (0.001 to
  0.999) guard an unvalidated range. Ticks come from the range: the tail
  `min(p, 1 − p)` walks the log ladders (decades, 1-2-5, 1 to 9) mirrored at
  0.5, with 0.5 on every ladder, the sparsest with four majors, then a linear
  grid in `p` for a narrow window (`ProbabilityTicks`); minors are the next denser ladder; label pruning
  demotes along the tails (`ladder_multiple`). `compute_nice_ticks` widens a
  probability range to the next tail decade and returns the new
  `TickError::OutsideProbability` for a range outside `(0, 1)`. The new
  `LabelFormat::Percent` writes `25%`, and on a probability axis `0.1%`,
  `50%`, `99.9%` with the decimals each tail needs. Validation: bounds and
  cut ranges strictly inside `(0, 1)`; a categorical axis, a colourbar axis,
  a parallel axis, the polar radius, the value axis of category bars and
  box plots and the position axis of range bars refuse the scale; polar angle, ternary, 3D and
  hexagonal grids already accepted only linear axes. JSON:
  `"scale": {"Probability": "Normal"}`; the unit variants stay strings, so
  older documents parse and re-serialize byte-identically. Migration: a
  `match` on `AxisScale`, `AxisMap`, `LabelFormat` or `TickError` adds the
  new variant; `layout::span_fraction(value, min, max, logarithmic: bool)`
  takes `&AxisScale` (`false` → `&AxisScale::Linear`, `true` →
  `&AxisScale::Logarithmic`).
- **3D vector fields** ([#211](https://github.com/shim9610/figgy/issues/211)).
  `VectorComponents::Points` gains `w: Option<ColumnId>`, the z component.
  On a 3D chart a point vector draws when it names its anchor height in
  `SeriesConfig.z_column` and its z component in `w`;
  `Config::validate_view3d_series` refuses each missing one with its own
  reason ("a vector series on a 3D chart names its anchor height column
  (z_column)", "... names its z component (w)") and a grid vector ("a grid
  vector draws flat: not on a 3D chart"). On a flat chart both are kept and
  unused. `Config::drawn_z_column` names a 3D point vector's height, the
  step count includes the height and `w` on a 3D chart, and
  `SeriesConfig::visit_columns` visits `w`.
  `VectorStyle::fit_scale_3d(u_bounds, v_bounds, w_bounds, target)` sizes the
  longest vector the bounds allow, `hypot(max |u|, max |v|, max |w|)`. On the
  wire `w` is omitted when `None`, so older documents parse and re-serialize
  byte-identically. Migration: a `VectorComponents::Points { u, v }` literal
  becomes `Points { u, v, w: None }`, and a pattern that names every field
  adds `w` or `..`.
- **A box axis title clears its widest tick label** ([#211](https://github.com/shim9610/figgy/issues/211)).
  The title of a 3D box axis sat a fixed band (about 1.4 label heights)
  past its edge. On a near-vertical edge a wide label (`3.00` on the z
  axis) reaches farther along the normal than that, and the title ran into
  it. The band is now at least the widest drawn label's extent along the
  edge's normal. `Config::box_title_placement(k, offset, extents,
  label_reach)` takes that reach (`None` keeps the fixed band); the
  renderer passes the measured one, so drawing and hit testing agree.
  Migration: a direct caller adds
  `None`, or the reach of its own labels.
- **The columns a series reads are public** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `SeriesConfig::visit_columns` visits every plain column a series reads
  (coordinates, marker, error-bar, grid, component, colour and further axis
  columns) and `SeriesConfig::visit_composite_columns` a box plot's record
  and ragged columns. The renderer and the browser product both use this
  list; in 0.18 they disagreed on a box plot's record. Additive.
- **One home for the chart and series rules** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `Config::validate_chart` holds every rule on the chart itself (a non-empty
  target, finite and increasing axis ranges positive on a log scale, the
  colourbar, overlay and subplot rules, the layout, the math in titles and
  legends, the annotations, the line offset layout), which the renderer
  kept before. `Config::validate_series` holds every rule on a series list
  that needs no column data: the series ids, the category bar, box plot,
  range bar, radar, ternary, parallel, 3D, hexagonal, image and line offset
  rules, and `Config::validate_series_on_polar` per series. Both return a
  `ConfigError { series_id, field, reason }`; a chart-wide rule names the
  first series whose addition breaks it.
  Additive; nothing on the wire changes.
- **No panic paths** ([#152](https://github.com/shim9610/figgy/issues/152)).
  The TeX parser bounds group nesting at 64 levels and answers deeper input
  with `TexErrorKind::TooDeep` instead of overflowing the stack.
  `ParallelOptions::validate_axis_count` refuses a parallel chart with fewer
  than two axes; `ParallelOptions::validate` and the renderer's config
  check call it, so such a chart is refused when it is set instead of
  failing at draw time. Migration: code that set a
  one-axis parallel chart now gets the reason. Nothing on the wire changes.
- **Shape annotations**
  ([#138](https://github.com/shim9610/figgy/issues/138), #58).
  `AnnotationKind::Rect { from, to, style }`, `Ellipse { from, to, style }`
  and `Polygon { vertices, style }` with `ShapeStyle { fill, border, below }`:
  the shape's screen polygon clipped to the plot area
  (`AnnotationGeometry::Polygon`, `annotation::clip_polygon`), a rectangle's
  eight box handles (`AnnotationHandle::Box`), a polygon's vertex handles
  (`AnnotationHandle::Vertex`, `AnnotationElement::hit_vertex`), the hit
  test anywhere inside the polygon (`PartOutline::Polygon`, non-zero
  winding, `select::polygon_contains`). `Sink` gains `polygon(slot, points,
  fill, border)` and `DrawnPart` / `PartOutline` a `Polygon(Vec<[f32; 2]>)`
  variant; both lose `Copy` (they are `Clone`). Migration: every `Sink`
  implementation adds `polygon`; code that copied a `DrawnPart` or a
  `PartOutline` clones it; an exhaustive match on `AnnotationKind`,
  `AnnotationGeometry`, `AnnotationHandle`, `DrawnPart` or `PartOutline`
  adds the new arms. Additive on the wire.
- **Roses: category bars on a polar chart**
  ([#133](https://github.com/shim9610/figgy/issues/133), #58).
  `Config::validate_category_bars` accepts `CategoryBars` series on a polar
  chart with a categorical angle axis (`bottom_x`) and a linear radius axis:
  the bars are wedges, a rose. The group direction stays `Vertical`; a
  `Horizontal` group on a polar chart is refused ("a rose fans its bars
  around the centre: the group direction on a polar chart is vertical").
  Migration: code that relied on "category bars are not drawn on polar
  axes" now gets a drawn rose or the horizontal reason. Nothing on the
  wire changes.
- **Parallel coordinates**
  ([#141](https://github.com/shim9610/figgy/issues/141), #58).
  `Coordinates::Parallel(ParallelOptions)` (`Config::set_parallel`;
  `ParallelOptions { axes }`,
  `ParallelAxis { min, max, inverted, scale, label_offset }`, module
  `parallel`): one vertical axis per category of `bottom_x`, each with its
  own range; `ParallelAxis::fraction` places a value on its axis and
  `axis_options` gives the tick planner its options.
  `DataRenderType::Parallel { columns, line, color_column }` draws one
  polyline per row across the axes; `DataRenderType::parallel()` answers
  `ParallelRef`. `Config::validate_parallel` (two or more axes with finite
  ordered ranges, a categorical `bottom_x` with one category per axis,
  `left_y` linear over `0..1`, not polar, ternary or 3D, no overlays or
  line offsets, the `Precise` style, no subplot axis links) and
  `Config::validate_parallel_series` (only parallel series on a parallel
  chart and vice versa, one column per axis with `x_column` / `y_column`
  the first two, a solid linear unfilled line, a colour column with
  `Config.colorbar`); `validate_view3d_series` rejects it too.
  `Element::ParallelAxisLabel(usize)` and `ParallelAxisLabelElement`
  (`parallel_axis_labels_{i}`) are each axis's tick labels, registered by
  `HitMap::for_active_layer` on a parallel chart and dragged into the
  axis's `label_offset` (`nudge`). `step_selection` walks the rows bounded
  by every axis column; the legend symbol is the line's. Additive on the
  wire (the `parallel` key, `"Parallel"`); an exhaustive `DataRenderType`
  or `Element` match adds the arm.
- **Sunbursts** ([#140](https://github.com/shim9610/figgy/issues/140), #58).
  `RadialSlice.children: Vec<RadialSlice>` (omitted when empty): a chart
  whose slices have children is a sunburst, its tree's rings drawn outward
  from the centre, each node over its share of its parent's span.
  `RadialTarget { group, index }` is then the ring and the node's position
  on it in document order; `slice()`, `slice_mut()`, `step_selection`
  (ring by ring outward), `format_labels` (a node's percentage is its share
  of its parent) and `labels_have_text` walk the tree, and `group_count()`,
  `group_len()`, `node_count()` and `node_span()` are new. The rules
  (`validate`): a flat chart, no `split`, children summing to at most the
  parent, at most `MAX_SUNBURST_DEPTH` (8) rings of at most
  `MAX_RADIAL_SLICES` (64) nodes. Additive on
  the wire; a `RadialSlice` literal adds `children`.
- **Colour images (imshow)**
  ([#139](https://github.com/shim9610/figgy/issues/139), #58).
  `DataRenderType::RgbImage { red, green, blue, range, shading, opacity }`:
  three `MatrixRef`s on one lattice drawn as a colour image, each channel
  mapped linearly from `range` (`[0, 1]` by default) to 0..1 and clamped,
  no colourbar. `DataRenderType::rgb_image()` answers the three grids;
  `Config::validate_rgb_image_series` holds the channels to one lattice
  (the same column count, orientation and grid layout), a finite ordered
  `range`, an `opacity` in `0..=1` and a flat chart, and
  `validate_view3d_series` rejects it too. `range`, `shading` and `opacity`
  are defaulted on the wire. Additive (`"RgbImage"`); an exhaustive
  `DataRenderType` match adds the arm.
- **Hexagonal grids (hexbins)**
  ([#134](https://github.com/shim9610/figgy/issues/134), #58).
  `GridLayout::Hexagonal`: a field series' grid as `n` columns by `m` rows
  of flat-topped hexagons centred at `(x[c], y[r] + (c mod 2) · py / 2)`,
  the odd columns raised by half the row pitch; `MatrixRef::coordinate_cells`
  counts one cell per coordinate. `Config::validate_hexagonal_series`
  holds it to a flat-shaded fill on linear axes of a flat chart (a
  contour, an interpolated fill, a grid vector and a 3D view read a
  rectangular lattice), and `validate_view3d_series` rejects it too.
  Additive on the wire (`"Hexagonal"`); an exhaustive `GridLayout` match
  adds the arm.
- **No count caps on column-backed series**
  ([#107](https://github.com/shim9610/figgy/issues/107)).
  A series backed by `ColumnSource` has no count limit; the only failure
  left is allocation when its columns are registered.
  `AxisOptions::validate_categories` takes any nonzero number of
  categories (ids, text and the linear scale are still checked), and a
  categorical axis walks one tick per category however many there are.
  `Config::validate_category_bars` and `validate_box_plots` no longer cap
  the series, bars or boxes of a group, `Config::validate_radar` no longer
  caps the radar series of a layer, and `LineOffsets::validate` no longer
  caps its members. The legacy readers follow, so a document they accept is one
  the series draws: `CategoricalChart::validate` and
  `BoxPlotChart::validate` take any number of categories and entries,
  `BoxPlotChart::validate` any number of outliers (each still finite and
  outside its whiskers), and `RadarChart::validate` any number of spokes
  from three up; all three take any number of series. Migration: the public
  constants `categorical::MAX_CATEGORIES`, `categorical::MAX_CATEGORY_BARS`,
  `categorical::MAX_BAR_SERIES`, `boxplot::MAX_BOX_SERIES`,
  `radar::MAX_RADAR_SERIES`,
  `boxplot::MAX_BOX_CATEGORIES`, `boxplot::MAX_BOXES`,
  `boxplot::MAX_BOX_OUTLIERS`, `boxplot::MAX_BOXPLOT_OUTLIERS`
  and `radar::MAX_RADAR_CATEGORIES` are removed; code that named them picks
  its own bound if it wants one. Code that matched the legacy readers'
  "limits" error strings no longer sees them: they now read "at least 1
  category and 1 series" and "at least 3 categories and 1 series". An empty
  categorical axis fails with "a categorical axis needs at least one
  category".

- **Violins and rainclouds** ([#53](https://github.com/shim9610/figgy/issues/53),
  #58). `DataRenderType::BoxPlot` gains `violin: Option<Violin>`
  and `points: Option<BoxPoints>`. A `Violin` is
  `ViolinBody::Symmetric(ViolinHalf)` (one curve mirrored) or
  `ViolinBody::Split { low, high }` (a curve per side, at least one), with
  `box_width`, the box's share of the slot (default 0.25, 0 hides it). A
  `ViolinHalf` names the host's density curve as a ragged column (one group
  per category, ascending) and an index-aligned density column, its
  `density_scale` (`fit_density_scale` sets it from the density maximum)
  and a `ViolinStyle`. `BoxPoints` names two plain columns, each point's
  category position and value, with a `BoxPointsStyle` (colour, size,
  shape, filled, `jitter` and `offset` shares of the half slot). A violin
  without boxes leaves `y_column` empty. `validate_box_plot_series` holds
  the shares, sizes and widths in range, the scales finite and positive and
  the column ids distinct. `step_selection` walks a box plot's raw points
  by row, bounded by the shorter point column. `BoxPlotRef` gains
  `ragged_columns`, `plain_columns` and `draws_boxes`. The host
  supplies the density curve; any number of curve points, categories and
  raw points is drawn. Both fields are omitted from a document when unset. Code that
  builds `DataRenderType::BoxPlot` by struct literal adds `violin: None,
  points: None` (`BoxPlot` is new in 0.19).
- **A picked split violin names its half**
  ([#53](https://github.com/shim9610/figgy/issues/53)).
  `PickedDataRef::HistogramBin` and the renderer's
  `PickedData::HistogramBin` gain `half: Option<ViolinSide>`: `Some(Low)`
  or `Some(High)` for a split violin's half under the cursor, `None` for
  every other bin, a box and a symmetric violin. Selecting a half outlines
  that half alone; selecting the category (`None`) outlines the whole
  violin and its box. `step_selection` moves to a whole category
  (`None`). `ViolinSide` gains serde. The key is omitted when `None`, so
  documents parse and re-serialize byte for byte. Migration: a
  `HistogramBin { .. }` literal adds `half: None`, and a pattern that names
  every field adds `half` or `..`.
- **3D surfaces** ([#49](https://github.com/shim9610/figgy/issues/49)).
  `Coordinates::View3d(View3d)` (`Config::set_view_3d`) turns a chart into
  a box seen through a
  camera (`azimuth_degrees`, `elevation_degrees`, `distance`, `projection`
  and `box_aspect`), with x on `bottom_x`, y on `left_y` and z on
  `right_y`. A field series on it draws its fill as a surface and its
  contours on the box floor: the series is the same as on a flat chart, so
  a chart switches between 2D and 3D by its view alone.
  `FieldSeries::surface: Option<SurfaceStyle>` sets the surface look (a
  colour grid, a wireframe, a material and its parameters, the highlight's
  brightness). `Config::view_matrix` gives the camera matrix; `Config::project_3d`,
  `Config::box_axis_edge`, `Config::box_title_placement` and
  `Config::box_back_panes` place the box chrome; `Config::orbit_view` and
  `Config::zoom_view` turn and zoom the camera, and a data-area drag
  orbits it. `Config::validate_view_3d` and
  `Config::validate_view3d_series` hold the rules (linear or logarithmic
  axes, no overlays or line offsets, Precise only; for a field series,
  continuous fills and no floor labels). Box axes drag along their edge's
  outward normal, tick labels in the edge frame and titles in screen space.
  `view_3d`, `surface` and `box_aspect` are omitted when `None`.
- **3D scatter and line series** ([#132](https://github.com/shim9610/figgy/issues/132)).
  `SeriesConfig` gains `z_column: Option<ColumnId>`, the height column an
  x-y series (markers, a line or both) draws with on a 3D chart
  (`right_y`); `Config::validate_view3d_series` accepts such a series with it
  (linear, no area fill) and rejects them without it, and
  `Chart::auto_fit_view_3d_z` unions the z columns. `z_column` is omitted
  when `None` and kept and unused on a flat chart. Migration: a
  `SeriesConfig { .. }` literal adds `z_column: None`, and a pattern that
  names every field adds `z_column` or `..`.
- **A 3D series' height column is one of its columns**
  ([#207](https://github.com/shim9610/figgy/issues/207)).
  `SeriesConfig::visit_columns` visits `z_column` when it is set, so every
  column check covers it. New
  `Config::drawn_z_column(&series)` answers the height column that bounds a
  series' draw: its `z_column` when it is a scatter or line series on the 3D
  panel that owns it (the chart or its subplot), `None` on a flat one.
  `step_selection` stops at the shortest of x, y and that column.
- **Ternary region fills** ([#49](https://github.com/shim9610/figgy/issues/49),
  [#55](https://github.com/shim9610/figgy/issues/55)).
  `DataRenderType::Ternary` gains `region: Option<TernaryRegionStyle>`
  (`color`, `opacity`): the series' samples are the vertices of closed
  polygons, a NaN row separating them, filled under every series' markers
  and lines in series order. Within one series polygons combine by
  even-odd (a polygon inside another is a hole, an overlap is unfilled);
  regions that should overlap go in separate series. A ternary series now
  draws markers, a line, a region fill or any of them;
  `Config::validate_ternary_series` checks the fill's colour and opacity.
  The legend swatch carries the fill as a band. `region` is omitted when
  `None`. Migration: a `Ternary { .. }` literal adds `region: None`, and a
  pattern that names every field adds `region` or `..`.
- **Ternary plots** ([#55](https://github.com/shim9610/figgy/issues/55),
  #58). `Coordinates::Ternary(TernaryOptions)` (`Config::set_ternary`)
  turns a chart into a triangle, and `DataRenderType::Ternary { c_column, scatter, line }`
  draws samples of three components named by `x_column`, `y_column` and
  `c_column`, unnormalized. The convention is fixed: x on `bottom_x` with
  its 100 % at the bottom-left corner, y on `left_y` at the top, c on
  `right_y` at the bottom-right, each increasing clockwise; `top_x` is not
  drawn. `Config::ternary_geometry` gives the triangle, and
  `Config::ternary_title_placement` places the axis titles along the edges.
  `Config::validate_ternary` holds the axis rules (linear, not inverted, not
  categorical, `min` 0 and the same `max`), excludes overlays, line
  offsets, styles other than Precise and subplot links;
  `Config::validate_ternary_series` holds the series rules (only ternary
  series on a ternary chart, three distinct columns, markers or a line, a
  linear line with no fill). Edges drag along their outward normal
  (`line_offset`), tick labels in the edge frame, titles in screen space,
  and the slanted parts hit on their drawn shape. `step_selection` walks the
  points up to the shortest of the three columns. `scatter` / `line` are
  omitted when unset. Migration: an exhaustive `DataRenderType` match adds a
  `Ternary` arm.
- **Range bars** ([#54](https://github.com/shim9610/figgy/issues/54),
  [#52](https://github.com/shim9610/figgy/issues/52), #58).
  `DataRenderType::RangeBars` draws a bar from a start to an end value at a
  position: waterfalls, candlesticks, state timelines and Gantt charts and
  floating ranges in one kind. `x_column` holds the positions, `y_column`
  the ends and `start` the starts; `RangeWhiskers` adds a low-to-high
  stroke, `RangeColor` colours by the series, the direction of the given
  ends (with a `RangeTotal` flag column) or a state index into
  `RangeStateStyle`s, `RangeProgress` shades the unfinished share,
  `RangeConnector` joins each end to the next bar and `slot_width` sizes a
  slot on a numeric (time) position axis. The host supplies every value,
  totals, changes and durations included. `validate_range_bar_series`
  and `Config::validate_range_bars` hold the rules: a grouped layer of its
  own, a categorical or linear numeric position axis (`slot_width` exactly
  on a numeric one), a numeric value axis, linear or logarithmic, a
  connector only on a series alone in its layer. `step_selection` walks the
  rows and the range series of a layer. Every option is omitted from a
  document when unset. Labels reuse `CategoryBarSeriesLabels`, one host
  string per row.
- **Streamlines** ([#51](https://github.com/shim9610/figgy/issues/51), #58). `DataRenderType::Streamlines { line, arrows, color_map }`
  declares host-integrated field lines: every streamline of the series in
  its `x_column` / `y_column`, one after another, separated by a NaN row.
  `arrows: Option<StreamlineArrows { spacing_px, head_length_px,
  head_width_px }>` puts an arrowhead every `spacing_px` along the drawn
  path; `color_map: Option<PointColorMap>` colours the line and the heads by
  a host column through `Config.colorbar`. The host integrates the field and
  supplies any magnitude. Both options are
  skipped when `None`, so the variant is additive on the wire.
  `validate_streamline_series` holds a series to a linear line without a
  fill and finite arrows with `spacing_px >= head_length_px`;
  `DataRenderType::streamlines()` borrows the fields. `step_selection`
  walks the vertices, NaN separators included; the legend shows an arrow in
  the line colour; `ColorCycle` recolours the line. Migration: an exhaustive
  `match` on `DataRenderType` needs a `Streamlines` arm.
- **`layout::auto_layout`** ([#44](https://github.com/shim9610/figgy/issues/44),
  #58). `auto_layout(&cfg, &measure) -> Config` returns the configuration with
  axis bands, axis title offsets and tick-label formats chosen so its tick
  labels, axis titles, chart title, legend and colourbar do not overlap, as
  `measure` lays them out (the labels the renderer draws, after pruning). It
  is an explicit call, the shape of `fit_chart_title_margin`: pure,
  idempotent, and it writes only display parameters, never a range, a tick
  setting, a series, an annotation or a pick. A `Decimal` or `Plain`,
  non-categorical axis whose labels print more than five digits (`0.00300`)
  or are wider than five ems switches to `LabelFormat::Power`; each band's
  `out_margin` is set to exactly what it holds, smaller or larger
  ([#270](https://github.com/shim9610/figgy/issues/270)): the labels' reach,
  the title gap, the title's thickness and the edge padding, or the
  padding alone on a side that holds nothing, where the labels include the
  side's category group headers and the end labels of the perpendicular
  axes that run past the plot; a title that does not
  clear its labels by the gap inside its band gets the `offset_y` that
  puts it the gap past them, and one that already clears, centred or
  offset by the host, stays; overlay axes and the colourbar's axis follow the
  same rule, the chart title band is the title's height and 0.3 em of its
  font (at least the edge padding) above and below it, 0 without a title, a
  legend over the colourbar goes to the first corner that clears it, and
  each subplot is laid out as its own chart, then lined up with the cells
  of its grid row and column. No serialized field is added.
  Not covered: overlay axes drawn over each other, polar angle labels against
  radius labels, and labels that collide along an axis or at a corner. Call
  it again after an auto-fit or a zoom: the range helpers reset a linear axis
  to `Decimal`.
- **`auto_layout` fits bands both ways**
  ([#270](https://github.com/shim9610/figgy/issues/270)). Bands shrink as
  well as grow, end half the font of what sits at their outer edge (the
  title, else the labels, else beside a drawn frame the axis' labels; at
  least 8 px) past what they hold, with an axis or colourbar title half its
  labels' font (at least `LABEL_GAP`) past them, and hold the overhang of the
  perpendicular end labels and the category group headers; the chart title
  band is padded by 0.3 em above and below, 0 without a title; the plots
  of subplot cells that share a grid row or column (same chart-area y and
  height, or x and width) are lined up and sized alike, the titles of
  widened bands placed beside their labels again; a legend the host placed
  past the plot keeps its corner and offsets, each band it crosses grows to
  hold it and the edge padding of its font, and that side's axis title moves
  past it, the title gap from the legend, when beside its labels it would
  overlap it. Chart titles sit on a
  baseline: the new `MeasureText::font_line(family, size)` (by default a
  reference measurement, in the renderer the face's own line metrics) gives
  the font's line, which the placement centres in the band with the ink
  where it reaches further, so titles of one font and size share a baseline
  whatever their letters; `auto_layout` fits the band to that line, gives a
  grid row's titles one band and the `chart_title.offset_y` that puts them
  on one baseline, and `fit_chart_title_margin` (`with_title`, `set_title`)
  grows a band lower than the line. Migration: `layout::chart_title_placement`
  and `chart_title_placement_in` take a `MeasuredTitle`
  (`MeasuredTitle::of(&text, measure)`) instead of the title's
  `TextExtents`.
- **One placement per element, interchangeable sinks**
  ([#38](https://github.com/shim9610/figgy/issues/38),
  [#46](https://github.com/shim9610/figgy/issues/46)). Every chart
  element has one placement function, its `emit`, which hands the parts it
  draws to a `Sink` (`model::sink`): the renderer's canvas sink paints them,
  the model's sinks answer bounds, hit tests and selection boxes from the
  same parts, and drag containment reads the same parts. The renderer
  and browser sides are under [Renderer](#release-0190-renderer) and
  [Browser product](#release-0190-web). Migration:
  - `Selectable` requires `emit(&self, cfg, measure, sink) -> bool` instead of
    `bounds`; `bounds`, `contains` and `selection_box` are provided by the
    blanket trait `SelectionGeometry` (import it next to `Selectable`) and
    cannot be overridden. `MeasureText::drawn_parts` is replaced by
    `MeasureText::emit(cfg, element, sink)`; `DrawnPart` moved to
    `model::sink` (still re-exported from `layout`) and gained `Rect` and
    `Triangle`.
  - `SelectionBox` has private fields: read `rect()`, `handles()`, `color()`,
    `stroke_width()`, `outline()`; `SelectionOutline::TickLabels(side)` is
    `SelectionOutline::Parts(Vec<DrawnPart>)`, which polar tick labels, the
    polar ray and annotations use (an arrow's shaft is outlined as its thin
    oriented box).
  - `Config::nudge` / `nudge_from` / `nudge_x` / `nudge_y`, `Draggable::drag_by`
    / `drag_from`, `Resizable::resize_by` and `DragConfig::nudge` / `nudge_at`
    take a `&dyn MeasureText`. A move is contained on the drawn parts: it is
    rejected unless one of the element's parts keeps its centre inside the
    chart area, and when the measure cannot place the element or it draws
    nothing. `Resizable::resize_handles` reports its handles through a
    callback.
  - `AnnotationElement.text_size` is `text: Option<MeasuredText>`;
    `AnnotationShape`, `annotation_shapes`, `shapes`, `label_rect` and
    `geometry_bounds` are gone (`emit_annotation` and
    `AnnotationElement::emit` place the parts). An annotation's bounds are its
    drawn parts without grab slack; it hits inside the outlines its selection
    draws (`part_outline`: a stroke's box is half its width plus 2 px, at
    least 3 px, either side (`segment_grab_half_width`) and 2 px beyond the
    ends; a triangle grows 2 px outward (`padded_triangle`); a rectangle
    2 px). `ARROW_LABEL_GAP` and `LINE_LABEL_INSET` (pixels) are gone: the
    label gaps are `ARROW_LABEL_GAP_EM` and `LINE_LABEL_INSET_EM`, relative
    to the label font, so they scale with the display scale.
  - Every element hits inside its padded selection box (2 px outside its
    bounds): the data area, the legend, the colourbar strip, the chart and
    axis titles and every bounded chart decoration, like the axes and tick
    labels did before. An element that outlines its parts hits inside each
    part's outline (`select::part_outline`, the shape the hit test, the
    canvas highlight and a host's outline share): a text block or rectangle as
    its box grown by 2 px, a stroke as the box `max(width / 2 + 2, 3)` px
    either side of its line and 2 px beyond its ends (the polar ray
    is grabbed within 3 px, was 4), an
    arrow head as its triangle grown 2 px outward. A text annotation is one
    box.
  - On a layered document, hit tests and drags place each element on the
    base panel the renderer draws (`select::on_drawn_panel`).
  - Removed: `LineInterpolation::piece_count`,
    `PolarInterpolation::piece_count`, `layout::axis_visibility_extent` /
    `axis_visibility_rect` / `rect_axis_visibility_rect`, which nothing in
    the workspace called any more; an axis's or tick band's drawn box is its
    element's `SelectionGeometry::bounds`. Added:
    `model::sink` (`Sink`, `Slot`, `PlacedText`, `DrawnPart` and the types
    they carry),
    `select::PartOutline`, `part_outline`, `segment_grab_half_width`,
    `padded_triangle`, `on_drawn_panel`, `layout::axis_fraction`,
    `span_fraction`, `guarded_log_range` (moved from the renderer),
    `visible_colorbar_rect`, `Config::title_band`.
- **Character sets.** `RichSegment.greek: bool` becomes
  `char_set: CharSet` (`Text`, `Greek`, `Math`), so a segment cannot be
  Greek and math at once
  ([#45](https://github.com/shim9610/figgy/issues/45)). The JSON is
  unchanged for every existing document: `Text` writes `"greek": false`,
  `Greek` writes `"greek": true`, and `Math` writes `"greek": false`
  followed by the new `"math": true`, which is written only for `Math`.
  Documents written by model 0.12 and earlier parse and re-serialize byte
  for byte; a segment with both `"greek": true` and `"math": true` is
  rejected with an error. `Math` draws the character as given from the
  bundled math face (see the math layout below). Model 0.12.1 and older
  ignore `math` and read such a segment as text. The browser
  product's `get_config` / `set_config`, `get_series` / `set_series`
  and annotation calls carry the new key. Migration: write
  `char_set: CharSet::Text` for `greek: false` (or start from
  `RichSegment::plain`), `char_set: CharSet::Greek` for `greek: true`, and
  `seg.char_set == CharSet::Greek` for reads of `seg.greek`; `CharSet` is
  `model::text::CharSet` (`renderer::text::CharSet`), and
  `CharSet::glyph_char` gives the character a set draws.
- **Math nodes and `RichText::from_tex`**
  ([#45](https://github.com/shim9610/figgy/issues/45), #58). A
  formula is a tree over the flat segment list, encoded by two additive
  `RichSegment` fields: `math_node: Option<MathNode { id, kind }>` on a
  segment that governs a layout and `math_parent: Option<MathSlot { id,
  slot }>` on every segment inside one. A node comes first and its
  descendants follow it contiguously, slot by slot. `MathKind` is
  `Math(MathStyle)` (a root: math mode, `MathStyle::Text` by default or
  `MathStyle::Display`, written `{"Math":"Text"}` / `{"Math":"Display"}`),
  `Frac` / `Binom` (`FracStyle::{Auto, Display,
  Text}`), `Sqrt`, `Scripts` (also a text-mode root), `BigOp` / `OpName`
  (`Limits::{Auto, Limits, NoLimits}`), `Delim { open, close }`, `Middle`,
  `Sized { level, class }`, `Accent` (`AccentKind::{Fixed, Wide}`) and
  `Over` / `Under` (`OverUnder::{Line, Brace, Arrow, Set}`), all in
  `model::text::math` and re-exported from `model::text`. A formula nests
  at most `MAX_MATH_DEPTH` = 16 nodes deep; `MathCursor` walks a tree and
  `RichText::validate_math` reports a `MathError { at, kind }` for twelve
  kinds (duplicate or out-of-order ids, an unknown or closed parent, a slot
  out of range or order, nesting past 16, a node outside `Math`, nested
  `Math`, `Middle` outside `Delim`, a break inside math, a script flag
  inside a node, a bad delimiter). Ids increase within a cell and are
  unique only there, so two legend labels that each start at id 0 stay
  valid. `math_class` (Unicode `MathClass.txt`) and `math_alphanumeric`
  (the bold, italic and bold-italic alphabets) look up a character's math
  class and styled form. `RichText::from_tex(tex, color, font_size, font)` and
  `rich_segments_from_tex` convert text with `$…$` / `\(…\)` math spans
  (text style) and `$$…$$` spans (display style; a leading `\displaystyle`
  or `\textstyle` sets a span's style) in the TeX subset of #45 (`model::text::tex`; errors are `TexError { at,
  kind }` with the byte range); the source is not stored. A negative
  `field_em` (`\!`) is allowed on a space inside `Math` only. The JSON is
  additive: both keys are written last and only when set, so every older
  document re-serializes byte for byte, and parsing a `RichText` rejects a
  malformed tree. Annotation texts,
  bounded titles and the radial title validate the tree. Model 0.12.1 and
  older ignore both keys and draw a formula's characters flat. Migration:
  a `RichSegment` struct literal that lists every field adds
  `math_node: None, math_parent: None`; literals built with
  `..RichSegment::plain(c)` need no change.
- **Plain number labels.** `LabelFormat::Plain(PlainNumberFormat {
  decimals, trim_zeros })` writes a value alone, ignoring scale, spacing
  and significant digits: `decimals: None` (`PlainNumberFormat::AUTO`) is
  the bounded value axes' tick form (`2.5`, `1000`, `1.23e6`), `Some(d)`
  exactly `d` decimals, trailing zeros trimmed with `trim_zeros`. The
  categorical, radial, box plot and radar data labels and the value-axis
  tick labels of the categorical, box plot and radar charts use it, with
  the same text. The JSON is additive (`{"Plain":{}}`, both fields omitted at
  their defaults); model 0.12.1 and older reject it. Migration: a Rust
  `match` over `LabelFormat` adds a `LabelFormat::Plain(_)` arm.
- **One tick plan.** The Cartesian spacing rule (`Chart::set_x_range`,
  `set_y_range` and the fits), `AxisOptions::compute_nice_ticks`, the tick
  marks, labels and grid lines of Cartesian axes and the colourbar, the
  radar rings, the box plot and categorical value ticks and the contour
  levels of `ContourConfig::nice_levels` now share one spacing rule and
  one walk in `model::tick` (`renderer::tick`)
  ([#58](https://github.com/shim9610/figgy/issues/58)). New public
  items: `AXIS_LINEAR_TARGET` (10), `AXIS_LOG_TARGET` (7), `LooseRange`,
  `nice_linear_step`, `nice_log_step`, `axis_major_spacing`, the walkers
  `LinearGrid`, `LogDecades`, `LogMinors`, `major_ticks`, `minor_ticks` and
  their iterator types, the guards `walkable_range`,
  `range_in_spacing_units`, `spacing_advances_range`,
  `automatic_linear_spacing`, `effective_major_spacing`,
  `major_spacing_rejection`, `drawn_minor_count` and
  `effective_log_decade_step`, and the walk limits. Migration:
  `SpacingRejection` moves to `model::tick` and stays exported as
  `renderer::SpacingRejection`. Output changes:
  1. a linear spacing that `set_x_range` / `set_y_range` or a fit writes
     can differ in its last bits (at most 2 ulp; `2·10^(k-1)` where it was
     `0.2·10^k`), and a step below `f64::MIN_POSITIVE` can be rounded
     differently. Tick labels are unchanged except Decimal labels of
     values past 2^53, which print every integer digit, and of steps below
     1e-15, where the 15-decimal cap already merges neighbouring labels;
  2. a span above about 1e308 keeps its 1·2·5 step class instead of
     falling back after the loose range overflowed (`compute_nice_ticks`
     of `0..1.05e308` at target 5 steps `5e307`, not `2e307`;
     `set_x_range` steps `2e307`, as below the overflow);
  3. radar rings and box plot value ticks keep a ring or tick that
     rounding put just past a range end, through the walk's 1e-9 step
     slack (`value_range [0, 0.3]` with `ring_spacing 0.1` draws the 0.3
     ring). Fitted ranges gain it most: in a seeded sample, 0.7 % of
     fitted radar axes gain the outer ring and 7 % of fitted box plot axes
     gain an end tick; fixed ranges rarely change;
  4. categorical value ticks are `k · step` instead of `min + i · step`:
     about one value in ten moves by an ulp, and a label changes only on a
     rounding tie of the exponent form (28 of 525,313 in the sample);
  5. the log decades of Cartesian axes, grid lines and the colourbar are
     computed with `powf` instead of `powi`, as contour levels already
     were: a decade value can move by up to 7 ulp at large exponents, and
     an axis reaching subnormal decades gains the ticks `powi` lost;
  6. `nice_levels` returns the level-limit error for ranges whose level
     indices passed `i64` (the walk saturated and returned no levels), and
     no levels for a step that moves neither range end at `f64` precision
     (the walk repeated the few representable values).
- **One material enum.** Bars, boxes and sectors take one `Material`
  (`Flat`, `Matte`, `Ceramic`, `BrushedMetal`, `Paper`, `Wood`,
  `SatinMetal`, `Toon`, `Enamel`, `Hatch`, `Pearl`), and a name has one
  look in every family
  ([#46](https://github.com/shim9610/figgy/issues/46)).
  - Bars and boxes are shaded like a flat pie top under the default light,
    with uniform lighting and highlights. **The look of Matte, SatinMetal,
    Enamel and Paper bars and of Matte and SatinMetal boxes changes**: no
    vertical gradient (Matte) and no highlight band (SatinMetal, Enamel).
    Boxes default to Matte, so a default box plot changes too. `gloss` has
    no visible effect on an Enamel bar, and at 1x a `texture_scale` above
    0.13 none on a metal bar.
  - Bars and boxes gain `Ceramic`, `BrushedMetal`, `Wood` and `Hatch`
    (boxes also `Enamel` and `Paper`). `Toon` and `Pearl` need a curved
    surface: `Material::supported_on_flat_body` is false for them, and bar
    and box validation rejects them ("material not supported by bars" /
    "material not supported by boxes"). Sectors accept every material.
  - Per-family defaults are unchanged (bars Flat, boxes Matte, sectors
    Flat). Serialized documents are unchanged: the variant names are the
    strings the three old enums wrote.
  - Migration: replace `RadialMaterial`, `CategoryBarMaterial` and
    `BoxPlotMaterial` with `Material` (the aliases are removed, #341); the
    sets are the same. `Material::default()` is `Flat`;
    `BoxPlotStyle::default()` still uses `Matte`. An exhaustive `match` on
    the former bar or box enum needs the new variants.
- **The polar label band scales with the chart**
  ([#47](https://github.com/shim9610/figgy/issues/47)). `Config::polar_geometry`
  reserved a fixed 6 px beside the tick length and the label line (2 px
  beside the tick length with the angle labels hidden), which
  `Config::scaled` could not scale: a 2x
  display or PNG export of a polar chart put the ring, its ticks and both
  label sets 2.5 to 4 px (1x) off the 1x layout doubled. The clearance is now
  a third of the angle-label font size (a ninth with the labels hidden), so
  2x is the 1x layout doubled. **Behaviour change:** at the default 18 px
  label font the layout is unchanged to the bit; a polar chart with another
  `bottom_x.label_style.font_size` changes its ring radius at 1x by
  `(18 - font_size) / 3` px (`(18 - font_size) / 9` px with the labels
  hidden), for example 2 px larger at 12 px and 1 px smaller at 21 px. No API
  or serialized field changes.

- **The bounded group, classified per chart**
  ([#40](https://github.com/shim9610/figgy/issues/40)).
  The four charts the 0.12 releases grouped as "bounded" are classified on
  their own. The radial chart is the DataLess chart, defined by its
  configuration alone. Category bars and box plots are Cartesian series kinds and radar
  series a polar one, their per-point data entering through `ColumnSource`.
  `CategoricalChart`, `BoxPlotChart` and `RadarChart` stay only as
  readers of the documents of releases up to 0.12, and every
  document model 0.12.1 wrote still reads. Every migration is under
  [Migrating from the bounded group](#release-0190-bounded-migration).
  - **The radial chart is the DataLess chart**
    ([#40](https://github.com/shim9610/figgy/issues/40)). The model
    documents two chart classes: a DataLess chart is defined by its
    configuration alone, with no `ColumnSource` and no streaming, and the radial
    chart is its only member; the series kinds of `Config` are the
    column-backed class.
  - **Radial label strings in the document.** `RadialSlice` gains `text:
    Option<String>` (additive, omitted when absent): the drawn label, at most
    two lines joined by `'\n'`, each at most 400 characters without control
    characters. `RadialChart::format_labels()` writes every slice's and detail
    child's text from the label format, `label_decimals`, `value_suffix` and its
    circle's total at edit time; `normalize_labels()` fills only the missing
    ones, so a document written before the field draws the strings it drew;
    `labels_have_text()` says whether a frame can draw every shown label.
    `label_lines` gives the lines of one slice's label.
  - **Radial title through the shared chart title.** `RadialChart.chart_title`
    is `Option<ChartTitleOptions>` instead of `Option<BoundedTitleOptions>`,
    written and read as the same `{"visible", "text"}` object in the same order,
    so documents keep their bytes. The position stays in `decorations`: the
    offsets and `top_margin` read as 0 and `RadialChart::validate` rejects other
    values. `resolved_title()` returns a `ChartTitleOptions` built by the new
    `ChartTitleOptions::from_legacy_plain(title, font, label_size, color)`.
    `select::emit_chart_title_in(title, chart_area, top_margin, measure, sink)`
    places a title in any chart area (the Cartesian title's pixels do not
    change), and `layout::chart_title_placement_in` gives its rectangle.
    `RichText::within_limits()` checks the rich-text limits of titles and
    annotations. `CategoricalChart`, `BoxPlotChart` and
    `RadarChart` keep `BoundedTitleOptions`.
  - **`RadialChart` is a drag state.** `impl DragConfig for RadialChart`
    (`Element = DecorationElement`): a decoration of the radial frame's
    `HitMap<RadialChart>` moves in `decorations` by `DecorationLayout`'s rule.
    `SelectionBox::clipped_to(area)` intersects a selection box with a canvas.
    `RadialChart::step_selection(backwards)` is the radial step of the web
    wrapper's `step_selection`, now callable from Rust; the wrapper's
    behaviour is unchanged.
  - **Categorical axes** ([#40](https://github.com/shim9610/figgy/issues/40)). `AxisOptions` gains `categories: Option<Vec<Category>>`; a
    categorical axis with `n` categories maps the data range `[-0.5, n - 0.5]`
    with category `i` at `i`, a major tick at every category, no minors and
    `categories[i].label` as tick text, thinned by the numeric labels' stride
    rule when they crowd. `min`, `max`, `major_spacing`, `minor_count` and the
    label format are ignored on it. New items: `AxisOptions::category_count`,
    `data_range` (the range the ticks, data placement, annotations, overlays
    and subplots use) and `validate_categories` (at least one
    category, unique non-empty single-line ids, single-line labels of at most
    80 characters, `MAX_CATEGORY_TEXT_CHARS`, a linear scale; an inverted
    categorical axis walks its categories from the far end, the ticks, labels,
    grid, data and picks following the same `axis_fraction`);
    `PolarOptions::validate` rejects a categorical radius axis (a categorical
    angle axis carries roses and radar series). A linked subplot axis follows its
    target's categories. `Category` moves to `model::config` beside the axis;
    `categorical::Category` (and the crate-root path) re-export it. The JSON key
    is additive (omitted when `None`); model 0.12.1 and older ignore it.
  - **Axis anchors take the plot rectangle.** `layout::axis_anchor(side, plot:
    &RectF)` replaces `axis_anchor(side, &DataArea)`, so a plot that is not
    integer-aligned is anchored too; an integer data area gives the same
    endpoints bit for bit.
  - **Categorical bars are a Cartesian series kind**
    ([#40](https://github.com/shim9610/figgy/issues/40)).
    `DataRenderType::CategoryBars { color, style, labels, label_format,
    overrides }` draws one bar per category of the chart's categorical axis
    (`bottom_x` for vertical bars, `left_y` for horizontal ones): the positions
    column holds `0..n-1`, the values column one value per category (NaN for a
    missing bar). The category bar series of one layer form its bar group, laid
    out by the new `Config.bar_groups: Option<BarGroups>` (`mode` `Grouped` /
    `Stacked` / `PercentStacked`, `direction`, `group_width`, `bar_gap`; `None`
    reads as the default). `CategoryBarMode`, `CategoryBarDirection`,
    `CategoryBarLabels`, `CategoryBarLabelFormat`, `CategoryBarStyle`,
    `CategoryBarTarget` and `CategoryBarOverride` move to `model::data_config`;
    `model::categorical` re-exports them, so existing paths keep working. New
    items: `BarGroups`, `CategoryBarSeriesLabels` (placement, decimals, suffix
    and `text`, one drawn string per category), `CategoryBarsRef` /
    `DataRenderType::category_bars`, `SeriesConfig::category_bar_columns`,
    `validate_category_bar_series`, `Config::validate_category_bars` (a
    categorical axis in the bar direction, a linear value axis, distinct
    value columns, horizontal groups on the base panel only),
    `Config::bar_groups_of` and `format_labels`, which writes `labels.text` from
    the host's values at edit time. The renderer draws `labels.text` as given
    (value labels, below). `AxisOptions`
    gains `cross_at: Option<f64>`: the value of the perpendicular axis the axis
    line crosses at (`layout::axis_cross`; `axis_anchor(side, plot, cross)`
    takes it); only the line moves, the labels and the title stay at the plot
    edge. The overlay panels of `Config::expand` keep their categorical axes'
    categories and carry `bar_groups`. Every new key is additive and omitted at
    its default; model 0.12.1 and older documents parse and re-serialize byte
    for byte.
  - **The categorical chart is a document reader**
    ([#40](https://github.com/shim9610/figgy/issues/40)).
    `CategoricalChart` stays the serialized document of releases up to 0.12;
    `Config::from_categorical(&chart) -> (Config, Vec<SeriesConfig>,
    Vec<SeriesUpload<'_>>)` (`model::bounded_sources`) turns it into a
    Cartesian chart with a categorical axis, `bar_groups` and one
    `CategoryBars` series per document series. The uploads borrow the
    document's values (`UploadValues`, a `ColumnSource` in the renderer):
    the positions column `categorical.positions` first, then one value
    column `categorical.values.<series id>` per series.
    The titles, grid, legend, font, colours, chart title, annotations,
    active layer, selection and decoration offsets map onto their Cartesian
    options; the hover state, the background colour, the explicit
    `decorations.data_area` and the data label offsets are not carried. A
    horizontal document's category axis is inverted, so its first category
    stays at the top and its `Y` annotations land on the same categories.
    Removed: `CategoricalChart::segments`, `CategoryBarSegment` and
    `CategoricalChart::label_text` (a bar's label text comes from
    `format_labels`).
  - **Box plots are a Cartesian series kind**
    ([#40](https://github.com/shim9610/figgy/issues/40)).
    `DataRenderType::BoxPlot { color, style, labels, outliers, overrides }`
    draws one box per category of the chart's categorical axis (`bottom_x` for
    vertical boxes, `left_y` for horizontal ones) with its median, whiskers and
    caps, mean and outliers. `x_column` is the positions column `0..n-1`,
    `y_column` the id of the series' record of box statistics (the renderer's
    `BOX_PLOT_RECORD` schema: `median`, `q1`, `q3`, `whisker_low`,
    `whisker_high` and the optional `mean`, `sample_count`, `ci_low`, `ci_high`;
    a missing box is a row of NaN), `outliers` an optional ragged column with
    one group per category; the roles do not swap with the direction. The box
    plot series of one layer form its box group, laid out by `Config.bar_groups`
    (`direction`, `group_width`, `bar_gap` as the box gap; the mode must be
    `Grouped`). `BoxPlotTarget`, `BoxPlotLabels`, `BoxOutlierShape`,
    `BoxPlotStyle` and `BoxPlotOverride` move to `model::data_config`;
    `model::boxplot` re-exports them, so existing paths keep working. New items:
    `BoxPlotSeriesLabels` (placement, decimals, suffix and `text`, one drawn
    string per category, at most `MAX_BOX_PLOT_LABEL_CHARS` each), `BoxPlotRef`
    / `DataRenderType::box_plot`, `SeriesConfig::box_plot_columns`,
    `BoxPlotStyle::validate`, `validate_box_plot_series`,
    `Config::validate_box_plots` (a categorical axis in the box direction, a
    linear value axis, a grouped mode, one kind per layer: a layer draws either category bars or box
    plots, no horizontal boxes on an overlay, no polar chart) and
    `format_box_plot_labels`, which writes `labels.text` from the host's medians
    and counts at edit time; a host that uploads its own records writes the
    text itself. The renderer draws `labels.text` as given (value labels,
    below). Every new key is
    additive and omitted at its default; model 0.12.1 and older documents parse
    and re-serialize byte for byte.
  - **The box plot is a document reader**
    ([#40](https://github.com/shim9610/figgy/issues/40)).
    `BoxPlotChart` stays the serialized document of releases up to 0.12 and
    keeps its `validate` (ordered statistics, outliers outside the whiskers, a
    CI around the median, the limits). `Config::from_boxplot(&chart) -> (Config,
    Vec<SeriesConfig>, Vec<SeriesUpload<'_>>)` (`model::bounded_sources`) turns
    it into a Cartesian chart with a categorical axis (top-down for horizontal
    boxes, as before), a grouped `bar_groups` and one `BoxPlot` series per
    document series. The uploads borrow the document's summaries: the positions
    column `boxplot.positions` (`BOX_PLOT_POSITIONS_COLUMN`) first, then per
    series its record `boxplot.record.<series id>` (`UploadValues::BoxRecord`,
    whose nine field adapters `UploadValues::box_fields` gives as `BoxColumn`s)
    and, when any of its boxes has an outlier, its ragged column
    `boxplot.outliers.<series id>` (`UploadValues::BoxOutliers`, values and
    offsets from `UploadValues::box_outliers`). `value_range` becomes the fixed
    value axis; the titles, grid, legend, font, colours, chart title,
    annotations, active layer, selection, label settings (with the text written
    from the medians and counts), overrides and decoration offsets map onto
    their Cartesian options; the hover state, the background colour, an explicit
    `decorations.data_area` and the data label offsets are not carried. Removed:
    `BoxPlotChart::label_text` (a box's label text comes from
    `format_box_plot_labels`).
  - **Categorical angle axis and polygon grid**
    ([#40](https://github.com/shim9610/figgy/issues/40)). A polar
    chart's angle axis (`bottom_x`) may now be categorical
    (`AxisOptions::categories`), which `Config::validate_polar` rejected before:
    category `i` of `n` sits at `i / n` of the turn (or of `sector`) from
    `zero_angle_degrees`, in the `clockwise` direction, so the angle column
    holds the category positions `0..n`. `polar::AngleMap`
    (`Config::polar_angle_map`, `PolarOptions::angle_map`) maps an angle value
    to the screen for both axis kinds; a numeric angle axis places its values
    exactly as before.
    `PolarOptions.grid_shape: Option<GridShape>` (`Circle`, the default, or
    `Polygon`) joins every ring and the outer ring with chords at the
    categories; a `Polygon` grid needs a categorical angle axis (`InvalidConfig
    { field: "polar" }` otherwise). The key is additive and omitted at its
    default.
  - **Radar is a polar series kind**
    ([#40](https://github.com/shim9610/figgy/issues/40)).
    `DataRenderType::Radar { color, style, labels }` draws a closed outline
    through one value per category of a polar chart's categorical angle axis:
    `x_column` the positions column `0..n`, `y_column` the values. The closing
    segment joins the last category to the first; a NaN value breaks the outline
    and the fill there. `RadarSeriesStyle`, `RadarMarker` and `RadarLabels` move
    to `model::data_config`; `model::radar` re-exports them, so existing paths
    keep working. `RadarSeriesStyle` gains the optional `fill_opacity` (the
    default fill is the colour at 25 %), omitted when unset, and the `DEFAULT_*`
    constants, `resolved_from(&RadarStyle)` and `validate`. New items:
    `RadarSeriesLabels` (placement, decimals, suffix and `text`, one drawn
    string per category, at most `MAX_RADAR_LABEL_CHARS` each), `RadarRef` /
    `DataRenderType::radar` (with the line and marker styles the series draws
    with), `validate_radar_series`, `Config::validate_radar` (a polar chart with
    a categorical angle axis and `Chord` interpolation) and
    `format_radar_labels`, which writes `labels.text` at edit time. The
    renderer draws `labels.text` as given (value labels, below). Every new key
    is additive and omitted at its default; model 0.12.1 and older documents
    parse and re-serialize byte for byte.
  - **The radar chart is a document reader**
    ([#40](https://github.com/shim9610/figgy/issues/40)). `RadarChart`
    stays the serialized document of releases up to 0.12 and keeps its
    `validate`. `Config::from_radar(&chart) -> (Config, Vec<SeriesConfig>,
    Vec<SeriesUpload<'_>>)` (`model::bounded_sources`) turns it into a polar
    chart whose angle axis holds the categories and one `Radar` series per
    document series, each with its style's unset fields read from the chart
    style. The uploads borrow the document's values: the positions column
    `radar.positions` (`RADAR_POSITIONS_COLUMN`) first, then one value column
    per series, `radar.values.<series id>` (`radar_values_column`,
    `UploadValues::Dense`). `start_angle_degrees` becomes
    `zero_angle_degrees` (negated: the document measured with y down) and the
    ring labels' ray, `clockwise` and `grid_shape` the polar options,
    `value_range` the fixed radius axis with `ring_spacing` as its spacing
    (without a `value_range` the range is the host's to fit); the grid, ring and
    spoke colours, font, colours, legend, chart title, annotations, active
    layer, a selected vertex, label settings (with the text written from the
    values) and the title, legend and ring label offsets map onto their polar
    options; the hover state, a selected whole series, the chart style's
    `emphasis_brightness`, the background colour, an explicit
    `decorations.data_area`, the spoke and value label offsets and the
    decoration selection are not carried. Removed: `RadarChart::label_text` (a
    vertex's label is `format_radar_labels`').
  - **Value label offsets, the label hit id and the label selection**
    ([#40](https://github.com/shim9610/figgy/issues/40)). The value
    labels of `CategoryBars`, `BoxPlot` and `Radar` series are drawn (see
    [Renderer](#release-0190-renderer)); their strings stay `labels.text`, written
    at edit time. `CategoryBarSeriesLabels`, `BoxPlotSeriesLabels` and
    `RadarSeriesLabels` gain `offsets: Vec<[f32; 2]>`: the drag offset of each
    label in logical pixels (x right, y down), one per category, empty (and
    omitted from JSON) until a label is dragged; validation takes it empty or
    one finite offset per category of at most `MAX_VALUE_LABEL_OFFSET` (4096) px
    along either axis. `SeriesConfig::drag_value_label(index, categories, dx,
    dy)` writes it (the first drag fills one zero offset per category; a move
    past the bound, a non-finite delta or an index past the categories is
    rejected unchanged), with `value_label_offsets`, `value_label_offset` and
    `value_label_text`. `value_label_id(series_id, index)` /
    `parse_value_label_id` name a label `"series:<series_id>:label:<index>"` for
    hosts. `PickedDataRef::ValueLabel { source_id, series_id, category_index }`
    is a selected label (`{"kind":"value_label", …}` in `picked_data`). The
    readers carry a legacy document's `DataLabel` offsets into `labels.offsets`.
  - **Readers kept, their dead helpers removed**.
    `CategoricalChart`, `BoxPlotChart` and `RadarChart` are the readers for
    documents written before 0.13, opened with `Config::from_categorical`,
    `Config::from_boxplot` and `Config::from_radar`. The helpers of the removed
    renderers and editors that no reader needs are gone:
    `CategoricalChart::bar_override`, the three types' `reorder_categories`,
    `set_active_layer` and `normalize_title`, and `RadarChart::is_emphasized`
    and `resolved_style`; `active_layer()`, `resolved_title()`, `validate()`
    and the lookups `validate` uses stay. `DecorationElement.followers` (the
    followers of the removed bounded axes, always empty on the radial chart)
    is removed with the follower check of `DecorationLayout`'s drag rule.
    Kept, because the radial chart or a reader needs them: `DecorationLayout`,
    `DecorationOffset`, `DecorationElement`, every `DecorationId` variant
    (documents carry them), `BoundedTitleOptions` (the documents'
    `chart_title`) and the `bounded_title` and `bounded_sources` modules. The
    model README names the two chart classes and the readers.
  - **Cartesian selection stepping in the model**.
    `Config::step_selection(series, dx, dy, column_len) -> Result<bool,
    RuleKind>` is the web wrapper's Cartesian `step_selection`, now callable
    from Rust, with the same order and clamp rule: a point along its series
    and across the point-drawing series (lines, markers, radar vertices, point
    vectors), a category bar or box along its categories and across its
    layer's group (the category axis taking its pointer direction), a
    histogram bin along its bins and across the histograms of its
    orientation, a matrix cell over its grid (a grid vector's `u` grid); a
    contour level and a value label do not step. `column_len` gives the
    registered columns' lengths.
- **Adaptive log-axis ticks**
  ([#42](https://github.com/shim9610/figgy/issues/42),
  [#58](https://github.com/shim9610/figgy/issues/58)).
  `AxisOptions::log_ticks: LogTickPolicy` decides a logarithmic axis'
  majors. `Decades`, the default, is the walk every log axis took before:
  every `major_spacing`-th decade. `Adaptive` ignores `major_spacing` and
  plans from the range alone: `tick::log_ladder` returns
  `LogLadder::Decades(n)` over more than six decades (`n` is
  `tick::axis_major_spacing`), otherwise the first of whole decades,
  `LogLadder::OneTwoFive` (1, 2 and 5 × 10^k) and
  `LogLadder::AllMantissas` (1 to 9 × 10^k) that puts at least
  `tick::LOG_LADDER_MIN_MAJORS` (4) majors inside the range, else
  `AllMantissas`. `major_ticks` and `minor_ticks` walk the ladder, the minors
  being the multiples 2 to 9 that are not majors (`minor_count` 0 still
  hides them), so the strokes, grid, labels, polar rings and ray, colourbar
  and hit geometry follow it. `tick::LogMultiples::new(min, max, mask)`
  walks any set of multiples and `LogMinors` is its 2..9 set;
  `tick::log_multiple(value)` names the multiple of a walked value and
  `tick::log_label_ladders(axis)` lists the ladders crowded labels are
  thinned along. A subplot link copies the policy with the tick spacing
  (`copy_axis_range`), and the range helpers and a view state keep it. The field is additive: only
  `Adaptive` is written, so released documents re-serialize byte for byte.
  Migration: an `AxisOptions { .. }` literal or exhaustive destructuring
  names `log_ticks` (`LogTickPolicy::Decades` keeps the former ticks).
- **Offset spectra: `Config::line_offsets`**
  ([#50](https://github.com/shim9610/figgy/issues/50),
  [#58](https://github.com/shim9610/figgy/issues/58)). The
  additive `line_offsets: Option<LineOffsets { series, step_y, step_x }>`
  draws line series stacked: member `k` (stacking order) shifted by
  `k * step_y` and `k * step_x`, in data units or decades on a logarithmic
  axis. A subplot's chart has its own field. `Config::line_offset_of(id)`
  returns a member's shift; `LineOffsets::validate`,
  `Config::validate_line_offset_layout` and
  `Config::validate_line_offsets(series)` reject non-finite steps, unknown or
  duplicate ids, members without a line (any x-y series with a line is
  accepted), members another chart draws, polar
  charts and a `ToSeries` fill
  across members. `Config::expand` appends one panel per member after the
  overlay panels (the panel of the layer that scales it with `bottom_x` and
  the transform's `left_y` moved by the shift, every axis element hidden,
  the title, grid, legend and colourbar hidden, only the member's picks);
  the base and overlay panels draw no member. A member panel is not a layer:
  `panel_layers()` reports its owner's layer for it, `panel_member(index)`
  names the member a panel draws, `panel_of_series(id)` routes a series to
  its panel and `has_offset_members()` says whether a chart has any.
  `scale_in_place` keeps the steps. The field and `step_x` are omitted at
  their defaults, so released documents re-serialize byte for byte.
  Migration: a `Config { .. }` literal or exhaustive destructuring names
  `line_offsets` (`None` keeps the former drawing); a subplot's chart is a
  `Config` and does the same. A caller that zipped `panel_layers()` with
  `Expansion::panels` keeps working; one that assumed each layer appears
  once checks `panel_member(index)`.

- **Broken axes** ([#200](https://github.com/shim9610/figgy/issues/200)).
  `AxisOptions` gains `breaks: Option<AxisBreaks>`: ranges cut out of a
  value axis. `AxisBreaks { ranges: Vec<AxisBreak { from, to }>, style,
  gap_px, mark, frame_each_panel }` with `AxisBreakStyle::{Continuous, Panels}`
  and `BreakMark::{None, Slash { size, color: Option<Color>, width }}`
  (`None` draws in the axis line's colour); `MAX_AXIS_BREAKS`
  (3) cuts per axis and gaps up to `MAX_AXIS_BREAK_GAP_PX` (200 logical
  pixels, #249). `AxisOptions::validate_breaks` (called by `Config::validate_chart`)
  refuses non-finite, empty, unsorted or overlapping ranges, non-positive
  ones on a log axis and an out-of-range gap; breaks on `top_x`,
  `right_y` or a colourbar axis, and on polar, ternary, 3D or parallel
  charts, are refused too, and a hexagonal grid on a `Continuous` broken
  axis. `layout::BreakMap` (`of`, `remap`, `unmap`, `pieces`,
  `raw_pieces`, `knots`, `scale`) lays out the pieces: they split the axis
  in proportion to their spans at one scale, each cut drawn as its gap. `layout::axis_fraction`,
  `AxisSpace` (gains `breaks`; `fraction` is `None` inside a cut, new
  `fraction_across_gaps`) and `value_in_cut` follow it, so ticks, grid
  lines and labels skip the cuts, and grid lines are drawn per piece;
  `tick::effective_major_spacing` steps a broken linear axis' spacing down
  the 1, 2, 5 × 10^k ladder while a piece would hold fewer than two majors,
  and crowded labels are thinned on the unbroken grid, so each piece keeps
  round values. The
  axis line is drawn per piece with the mark's slashes
  (`AxisStroke::Break`) and, with `frame_each_panel` (default `true`, in
  both styles), each piece's edges along the gaps (`AxisStroke::Frame`),
  all part of
  the axis element: they move with its `line_offset`, and an axis that
  frames its pieces is hit per part, so its frames do not make the plot
  select it.
  `layout::mirrored_breaks` gives `top_x` and `right_y` their partner's
  cuts at the same fractions when drawn. Spans and reference lines across
  a gap are emitted per piece. `scale_in_place` scales the mark;
  `copy_axis_range`, the hidden overlay axis and the line offset members
  carry the cuts (a member's move with its range). Migration: an
  `AxisOptions { .. }` literal or exhaustive destructuring names `breaks`
  (`None` keeps the former drawing); an `AxisSpace` literal names
  `breaks: BreakMap::IDENTITY`; an exhaustive `match` on `AxisStroke`
  adds `Break(..)` and `Frame(..)` arms.

- **Energy-level (Grotrian) diagrams** ([#203](https://github.com/shim9610/figgy/issues/203)).
  `DataRenderType::EnergyLevels(EnergyLevelSeries)` is a DataLess series:
  its `levels` (`EnergyLevel`: id, term column, NIST configuration, term,
  J, g, prefix, energy, suffix, uncertainty, reference, a `LevelRole` of
  `Level`, `Centroid` or `Component { multiplet }`, a rich label and its
  drag offset), `limits` (`IonizationLimit`) and the `transitions` the host
  lists (`Transition`: lower and upper level ids, a label, a colour value,
  a slot offset and the NIST line fields) are part of the chart's
  configuration, not columns, with
  `style`, `show` (`LevelView::Main` or `Components`) and an optional
  `source` naming the series whose records a view draws. Each list may
  hold any number of entries. `Config::validate_energy_levels` (in `validate_series`)
  needs a categorical `bottom_x` on a rectangular chart and refuses
  columns and a self source. `LevelPlacement` places and emits every part
  through the `Sink` (strokes, limit lines, arrows, labels) and picks over
  the same placement (`LevelHit`); `step_selection` walks the rows a view
  draws; `continuum_annotations` / `write_continuum` write a span per
  limit; `Config::inset_marker` writes an inset's window and connectors;
  `Config::nested_subplot_at` finds the inset under a point.
  `PickedDataRef::ValueLabel` gains `part: Option<LabelPart>`.
  `Category` gains `rich_label: Option<RichText>` (drawn and measured in
  place of `label`) and `AxisOptions` gains `category_groups:
  Option<CategoryGroups>` (headers over runs of categories with an
  optional bracket and a drag offset, on a categorical `top_x` or
  `bottom_x`), drawn past the tick labels and selected and dragged as
  `Element::CategoryGroupLabel` / `CategoryGroupLabelElement` (registered
  by `HitMap::standard_chart`). `Config` gains `plot_background:
  Option<Color>`, a fill under the grid. Migration: an exhaustive `match`
  on `DataRenderType` adds `EnergyLevels(_)`, one on `Element` adds
  `CategoryGroupLabel(_)`; a `PickedDataRef::ValueLabel { .. }` literal
  adds `part: None`; a `Category { .. }` literal adds `rich_label: None`;
  an `AxisOptions { .. }` literal adds `category_groups: None`; a
  `Config { .. }` literal adds `plot_background: None`.

- **Grotrian diagrams at atlas scale** ([#205](https://github.com/shim9610/figgy/issues/205)).
  A crowded categorical axis staggers its labels over rows instead of
  thinning them (as many rows as the stride would have thinned by, each one
  label extent further out), so every category keeps its name; group headers
  sit past the outermost row. `AxisOptions` gains `category_window:
  Option<[f64; 2]>`, the slots a categorical axis shows, which the view
  helpers (`set_x_range` / `set_y_range`, the subplot and overlay setters, a
  view state) set in place of `min` / `max`; `data_range` follows it, so
  ticks, grid, data, picks and annotations do, and the `auto_fit_*` family
  leaves a categorical axis as before. `AxisBreaks` gains `sizing:
  PieceSizing` (`ByValue`, the default; `Equal`; `Weights(Vec<f32>)`): with
  `Equal` or `Weights` each piece has a scale of its own (`BreakMap::scale_at`,
  `per_piece`) and walks its own tick spacing (`tick::piece_ticks`,
  `PieceTicks`); a `Panels` axis refuses any but `ByValue`, and a view whose
  end falls inside a cut leaves no zero-span piece. `EnergyLevelSeries` gains
  `bands: Vec<LevelBand>` (`id`, `column`, `first`, `last`, `label`,
  `label_offset`), each a light fill with one label over thin inner levels
  (`EnergyLevelStyle::band: LevelBandStyle { fill, inner_width }`), picked
  as its first level on the fill and as `LabelPart::Band` on the label.
  Level labels (`LevelLayout`) stack per column with leader lines, a column whose labels would leave
  the plot draws them on the other side, a level outside the plot draws no
  label, a dense run of four or more labels collapses to its first and last
  joined by a bracket, a crowd (a stack that would move a label more than one
  and a half label heights) collapses its dense runs and is stacked again,
  arrows meeting one end of a level spread across its slot, and each
  wavelength label takes the first clear spot along its arrow.
  `Subplot` gains `marker: Option<InsetMarker>` (`window`, `line`,
  `connectors`): the window an inset magnifies, derived from the inset
  (`Config::inset_window`) when `None`, drawn on the parent's annotation
  layer (`Config::inset_marker_parts`, `emit_inset_markers`) so it follows
  the inset; it supersedes the static `Config::inset_marker` annotations.
  `layout::inset_parent` and `inset_paint_order` give the tree order insets
  are painted in; `Config::insets` lists them bottom to top,
  `Config::nested_subplot_at` answers the inset drawn on top, and
  `Config::subplot_at` the subplot drawn on top at a point, inset or not.
  `AxisPreset::Grotrian` is the diagrams' preset: the boxed frame with
  outward ticks and labels on the bottom and left, the grid off, and a
  continuous `left_y` break sized `1 : 9 : …` (one weight per piece, the
  lowest thin); a `Panels` break or an unbroken axis keeps its sizing.
  Subplot frames: `Config::set_subplot_area` places a subplot anywhere, and
  `Element::SubplotFrame(i)` / `SubplotFrameEdge(i, side)` move and resize
  it by whole pixels through `Config::nudge_from`, shifting the document
  when a frame passes its top or left edge. `HitMap::for_active_layer(Base)`
  now also registers every subplot's frame (`SubplotFrameElement`,
  `subplot_<i>:frame`, selected by a press on the subplot's plot) and its
  decorations over the parent's, each answering only where its subplot is
  drawn on top (new `Selectable::owns_point`, with a default), so a
  base-layer `hit_test` can answer a `subplot_<i>:…` id; new
  `Resizable::resize_from` carries the pointer into a resize (default
  `resize_by`). Migration: an exhaustive `match` on `Element` adds
  `SubplotFrame(_)` and `SubplotFrameEdge(..)`, one on `LabelPart` adds
  `Band` and one on `AxisPreset` adds `Grotrian`; an `AxisOptions { .. }`
  literal adds `category_window: None`, an `AxisBreaks { .. }` literal
  `sizing: PieceSizing::ByValue`, an
  `EnergyLevelSeries { .. }` literal `bands: Vec::new()`, an
  `EnergyLevelStyle { .. }` literal `band: LevelBandStyle::default()` and a
  `Subplot { .. }` literal `marker: None`; a host that keys on the base
  layer's hit ids sees the new `subplot_<i>:` ids only on a document with
  subplots. Documents written before these fields parse and re-serialize
  unchanged. The chrome emit takes the display or export scale the config's
  pixels carry: `chrome::emit_chart_chrome(config, measure, sink, scale)`,
  `chrome::emit_part_of(config, element, measure, sink, scale)`,
  `chrome::line::emit_axis` / `emit_axis_strokes(.., sink, scale)` and
  `each_axis_stroke(.., majors, scale, each)`. Only a broken axis reads
  it: with `frame_each_panel` each piece frame is snapped to whole logical
  pixels and then scaled, so it is one crisp row at 1x and 2x is 1x
  doubled; hit testing places the frames at scale 1, within a logical pixel
  of the drawn frame and inside the stroke grab width. Migration: a caller of any of these
  passes `1.0` for a config drawn as stored, or the scale it scaled the
  config by.

- **Triangle mesh series** ([#210](https://github.com/shim9610/figgy/issues/210)).
  `DataRenderType::TriMesh(TriMeshSeries)` (new module `tri_mesh`) is a
  field over host-given triangles: `triangles` names a triangle index
  column, `values: MeshValues { column, at }` the value column and whether
  its values sit at the `MeshValueLocation::Vertices` or `Faces`, and
  `fill`, `contour` and `surface` are a field series' `FieldFillConfig`,
  `ContourConfig` and `SurfaceStyle`; `x_column` / `y_column` are the
  vertex coordinates and `z_column` the vertex height on a 3D chart.
  `TriMeshSeries::validate` and `Config::validate_tri_mesh_series` (in
  `validate_series`) hold the rules: vertex values shaded `Interpolated`,
  face values `Flat`, contour lines only over vertex values and without
  labels, no surface `color_matrix`, not on polar, ternary or parallel
  charts, and on a 3D chart a `z_column` and a continuous fill. A picked
  triangle is `PickedDataRef::MeshTriangle { source_id, series_id,
  triangle_index }` (serde tag `mesh_triangle`); `step_selection` moves it
  by `dx` over the triangles (the triangle index column's `column_len` over
  three) and by `dy` across the mesh series. The legend mark and the colour
  cycle treat a mesh as a field. `Config::drawn_z_column` names a mesh's
  `z_column` on a 3D panel, as it names a scatter, line or point vector
  series' (the trisurf), so `step_selection` and the renderer
  bound the draw by the height column too. Migration: an exhaustive `match`
  on `DataRenderType` adds `TriMesh(_)`, one on `PickedDataRef` adds
  `MeshTriangle { .. }`.

<a id="release-0190-renderer"></a>

### Renderer (`figgy-renderer` 0.19.0)

- **Result types that grow are `#[non_exhaustive]`, lists are slices, and `renderer::wgpu`** (API review before the 0.19.0 tag). No wire form changes and no rendered image changes.
  - `PreparationFeature::ALL` and `GpuResourceKind::ALL` are `&'static [Self]` instead of fixed-length arrays. `GPU_RESOURCE_KIND_COUNT` stays the number of rows in a `GpuMemoryUsage` report, and a compile-time check keeps `GpuResourceKind::ALL` that long.
  - The result structs a host reads but never builds are `#[non_exhaustive]`, as the compatibility policy in `API.md` states: `PipelineStatus`, `ReadinessStatus`, `PipelineFailure`, `NearestPick`, `InkOwner`, `GpuSeriesExtent`, `GpuErrorbarExtent`, `ResidentAdmission`, `ChartViewState`, `AxisViewState`, `AnnotationPreview`, `LinkExitWrite` and `MonotonicSourceNeed`. `RasterImage` stays a plain struct: a host builds one to pass to `encode_png`.
  - The enums that grow are `#[non_exhaustive]`: `PreparationFeature`, `ColumnRangeWriteError`, `FontPolicy` and `gpu::RenderOutcome`.
  - New: `renderer::wgpu` re-exports the wgpu crate figgy is built against, so a host that shares a device, queue or render pass names figgy's wgpu types exactly (`renderer::wgpu::Device`) without keeping its own `wgpu` dependency on the same version.
  - The root re-exports of the sink types (`DrawnPart`, `PlacedText`, `Sink`, `Slot`) are `#[doc(hidden)]`, like the `sink` module; `SelectionOutline::Parts` names `DrawnPart`, documented as `renderer::layout::DrawnPart`.
  - The `winit_simple` example makes its sample curves itself instead of calling the hidden `renderer::demo` module, so it uses only the public API.
  - The package's `license` field names the bundled fonts' licenses: `(MIT OR Apache-2.0) AND OFL-1.1 AND LPPL-1.3c` (Liberation Sans under the SIL Open Font License 1.1, New Computer Modern Math under the GUST Font License, which is the LaTeX Project Public License 1.3c or later). The root `LICENSE` file now reproduces the New Computer Modern Math notice and license text too.
  - Migration: a struct literal or an exhaustive pattern of one of the structs above outside `figgy-renderer` no longer compiles; read the fields of the value a call returns, and end a pattern with `..`. A `ChartViewState` to restore is one `view_state()` returned, with its fields edited, not a literal. A `match` on one of the enums above adds a wildcard arm (`_ => ...`); constructing a variant, such as `ColumnRangeWriteError::InvalidRange` in a `ColumnSource` implementation, is unchanged. Iterating `PreparationFeature::ALL` or `GpuResourceKind::ALL` yields references: `for &kind in GpuResourceKind::ALL`, or `ALL.iter().copied()` in place of `ALL.into_iter()`.
- **Monotonic line fills** ([#532](https://github.com/shim9610/figgy/issues/532)). A monotonic series filled to a baseline draws its fill through the ordinary line fill path (`issue_series_fill`), from the envelope columns (`<id>.monotonic.x` / `.y`) the line already draws: no new shader, pipeline, cache or path. The fill composites like any series fill (every fill first, then every body), follows full calls, appends, slides, `resize`, `fit_layout` and exports at any scale as the line does, and keeps M1–M7: the CPU holds only the envelope, picks report kept points (a pointer inside the fill hits the series, as on a filled x-y line), and nothing is capped.
  - Accuracy (M2), against an ordinary line of every sample with the same fill: a sparse view is byte-identical, and dense, mixed, gapped and slid views paint within one pixel at 1x and 2x, with the baseline below, inside or above the data.
  - Tests (`monotonic_render`): `a_filled_dense_view_paints_within_one_pixel_of_the_full_fill`, `filled_sparse_and_mixed_views_match_the_full_fill`, `a_filled_view_with_nan_gaps_matches_the_full_fill`, `a_filled_view_follows_appends_and_slides`, `a_filled_view_follows_resize_and_fit_layout`, `dashboard_themed_fills_match_the_full_fill` (the `dashboard` and `dashboard-dark` presets), `filled_overlays_and_subplots_match_the_full_fill`, `a_filled_series_picks_and_highlights_its_kept_points`, `a_filled_document_round_trip_draws_the_same_image` and `a_fill_to_another_series_is_refused`.
- **Light and dark dashboard themes** ([#530](https://github.com/shim9610/figgy/issues/530)). `Chart::apply_theme("dashboard-dark", ..)` and `RadialChart::apply_theme("dashboard-dark")` take the new family (model entry above), and `theme_names()` lists it. The `dashboard` family draws its new look. No other family's output changes.
  - Tests: `tests/dashboard_font.rs` exports a chart in each dashboard family as PNG at 1x and 2x, with and without `font-dashboard`; `theme_matrix` draws, round-trips and contrast-checks both families on every scene.
- **Figgy Dashboard Sans as an optional bundled font** ([#527](https://github.com/shim9610/figgy/issues/527)).
  - New Cargo feature `font-dashboard`, off by default and not part of `bundled-fonts`: it bundles Figgy Dashboard Sans v0.102 (MIT, `fonts/LICENSE-FiggyDashboardSans.txt`), four weights of about 88 KB each. The family lookup of `RichText.font` resolves `"Figgy Dashboard Sans"` to Regular (Bold for a bold segment), and `"Figgy Dashboard Sans Medium"` and `"Figgy Dashboard Sans SemiBold"` to those weights; the font has no italic, so an italic segment draws upright. A host's registered fonts still win over the bundled faces. `font_family_available` reports the three names with the feature. Without it they fall back like any unknown family, which is not an error. A host can register the font files with `register_font_bytes` instead; the registry names a face by its typographic family, so registered files resolve `"Figgy Dashboard Sans"` (Regular and Bold) but not the Medium and SemiBold names, whose texts then fall back. Its figures are tabular (620/1000 em in every weight), so tick labels line up.
  - The `dashboard` theme family (model entry above) names these families: `Chart::apply_theme("dashboard", ..)` draws its texts in them with the feature, and in the default face without it.
  - Tests: `tests/dashboard_font.rs` (a dashboard-themed chart as PNG at 1x and 2x, drawn in the dashboard faces with the feature and in the fallback face without it; the four weights by family name; one advance for every figure, `+` and `−`; the radial member) and `dashboard_faces_resolve_by_family_name` in `text_render`'s unit tests. `ci/verify.py static` checks the library with `font-dashboard` alone and beside `bundled-fonts`, the unit tests with it, and the web crate's `font-dashboard`.
  - Migration: none. The feature is off by default, so no binary grows and no image changes.

- **Dewdrop Pen is the handwritten face, and the bundled fonts are Cargo features** ([#525](https://github.com/shim9610/figgy/issues/525)).
  - Sketch charts (`DrawStyle::Sketch`) draw their text in the bundled Dewdrop Pen v0.105 (MIT, `fonts/LICENSE-DewdropPen.txt`), which replaces Comic Neue. The face is picked by each segment's (bold, italic) style from four faces, so an italic segment is now drawn in Dewdrop Pen Italic instead of the upright face. Dewdrop Pen covers Latin, Greek (`σ`, `μ`) and the Unicode scripts; a character it lacks (Hangul, CJK, Cyrillic) still falls back per character to the standard chain. Comic Neue and its license are removed.
  - New default features: `bundled-fonts = ["font-sans", "font-math", "font-handwritten"]` is part of `default`, next to `helpers`. `font-sans` gates Liberation Sans (about 1.65 MB), `font-math` New Computer Modern Math (about 1.3 MB) and `font-handwritten` Dewdrop Pen (about 390 KB). The features are additive; a host that registers its own fonts sets `default-features = false` and enables the subset it keeps. Without `font-sans`, an empty or unresolvable family draws with the first registered family, then, on native, a system face; without `font-math`, a formula draws from a face with an OpenType MATH table (the family's, then the first registered one); without `font-handwritten`, a sketch chart draws its text with the standard chain, which is not an error. `font_family_available("")` reports whether any default face resolves (always with `font-sans`), and `"Liberation Sans"` is always available only with `font-sans`.
  - New error `FiggyError::NoFont { role }` with `FontRole` (`Sans`, `Math`, `Handwritten`, `#[non_exhaustive]`): a draw or export of text that no face can draw (no bundled face of its role, no registered font, no system font on native), or of a formula without a math face, returns it instead of drawing `.notdef` boxes. Measurement never fails; it lays such text out empty. With the default features it cannot occur.
  - Tests: `sketch_text_draws_each_style_in_its_own_handwritten_face` (`tests/sketch_render.rs`, four styles, PNG at 1x and 2x), the per-style face checks in `text_render`'s unit tests, and `tests/no_bundled_fonts.rs` (`--no-default-features --features helpers,test-internals`: `NoFont` for sans, sketch and math text without a face, text after a registration, math after a math face's registration). `ci/verify.py static` checks the library with no font feature and with each alone, and runs that test.
  - Migration: nothing is required for a host on the default features; its binary keeps the three fonts. Images of sketch charts change: their text is drawn in Dewdrop Pen, its italic segments in an italic face. A released document in the sketch style still parses, reads back as the same value after a save and exports the same image before and after the save; that image is drawn in the new face. A host that matched `FiggyError` exhaustively already had a wildcard arm (`#[non_exhaustive]`); it can add `NoFont`. A host that registered `fonts/ComicNeue-Regular.ttf` from the crate's sources ships its own copy of the font.

- **Renderer ergonomics: options structs, chart handles, lazy picking** ([#498](https://github.com/shim9610/figgy/issues/498), part of [#495](https://github.com/shim9610/figgy/issues/495)). No wire form changes and no rendered image changes. Behaviour is unchanged except for the two pick fixes below.
  - **One constructor per job, configured by an options struct.** Each call that had positional twins (`_async`, `_observed`, `_with_shader_set`, `_with`, `_at`, `_scaled`, `_with_selection`, `_with_guides`) is one call that takes an options struct; each options struct is `#[non_exhaustive]` and built with `new()` and `with_*` setters. `WindowOptions` holds the column pool size, the shader set, the adapter preference, `FirstFrame` (whether a browser renderer returns after the pipeline warmup or at once, compiling in the background) and the startup observer. `PrewarmOptions` and `PickingOptions` hold an observer; `ViewOptions` and `StyleOptions` a display scale; `AxisRefresh` the selected element; `AnnotationRefresh` the selected item and the snap guides.
  - **One `_blocking` rule.** A call that waits for the GPU is an `async fn` on every target, and native has one `_blocking` twin of it where a host needs one. No call has an `_async` or `_observed` suffix. API.md documents the rule and lists the twins.
  - **Chart handles.** `Renderer::chart(id)` returns a `ChartRef` with a registered chart's reads and `Renderer::chart_mut(id)` a `ChartMut` with its edits, fits, picks, column replacements and removal, the way `MonotonicChart` groups a monotonic chart's calls. A handle exists only for a chart the renderer holds, so a read that could fail only for an unknown chart returns its value: `renderer.chart(id)?.config()` is a `&Config`. `Renderer::monotonic_chart_ref(id)` returns a `MonotonicChartRef`, the read-only twin of `MonotonicChart`. The streaming calls stay on `Renderer` (rule 8).
  - **Pick fixes.** Picking is enabled lazily by the first pick (and by `ChartMut::prepare_picking`), so a host that never called `enable_gpu_picking` no longer gets `GpuPickError::PickerDisabled`; `enable_gpu_picking` is a warm-up. A point pick (`ChartMut::pick`, `WindowedRenderer::pick_window_point`, `MonotonicChart::pick`) before the chart's first on-screen prepare, and a typed pick (`pick_data`, `pick_window_data`) of a chart with a line or scatter series before it, are refused with the new `FiggyError::NotPrepared { id }` (browser code `not_prepared`) instead of hitting nothing: the ink those picks read is drawn by the prepare. A typed pick of a chart of bars, boxes, fields and meshes answers before the first prepare, as before.
  - **Named parameters for streaming calls.** The signatures change and the behaviour does not (rule 8): `resident_admission_for_streamed_columns` and `promote_streamed_columns_to_resident` take a `StreamedAdmission`, `next_view_point_index` a `StepDirection`, `commit_auto_fit_all_if_current` an `AutoFitCommit`, and `ChartMut::hold_display` a `DisplayHold`.
  - **A native example picks.** `examples/winit_simple.rs` registers its panels, draws them with `draw_registered`, picks the point or bar under a click with `pick_window_data` and highlights it.

  Migration (old → new):

  | Before | After |
  | --- | --- |
  | `Renderer::for_window_async(t, size, pool)` | `Renderer::for_window(t, size, WindowOptions::new().with_column_pool_bytes(pool)).await` |
  | `for_window_async_observed(t, size, pool, &mut obs)` | `for_window(t, size, WindowOptions::new().with_column_pool_bytes(pool).with_observer(&mut obs)).await` |
  | `for_window_with_shader_set_async_observed(t, size, pool, set, &mut obs)` | `for_window(t, size, WindowOptions::new().with_column_pool_bytes(pool).with_shader_set(set).with_first_frame(FirstFrame::Immediately).with_observer(&mut obs)).await` |
  | `for_window_blocking(t, size, pool)` / `for_window_blocking_observed(.., &mut obs)` | `for_window_blocking(t, size, WindowOptions::new().with_column_pool_bytes(pool))` (`.with_observer(&mut obs)`) |
  | `Renderer::headless_blocking()` / `headless_blocking_with(options)` | `Renderer::headless_blocking(HeadlessOptions::new())` / `headless_blocking(options)`; the same for `RadialRenderer` (removed in #512; see the #512 migration table) |
  | `prewarm_all()` / `prewarm_all_observed(&mut obs)` | `prewarm_all(PrewarmOptions::new())` / `prewarm_all(PrewarmOptions::new().with_observer(&mut obs))` |
  | `prewarm_all_blocking()` / `prewarm_all_observed_blocking(&mut obs)` | `prewarm_all_blocking(PrewarmOptions::new())` (`.with_observer(&mut obs)`) |
  | `enable_gpu_picking()` (sync) | `enable_gpu_picking_blocking(PickingOptions::new())` on native, or nothing: the first pick enables picking |
  | `enable_gpu_picking_async()` / `enable_gpu_picking_observed_async(&mut obs)` | `enable_gpu_picking(PickingOptions::new()).await` (`.with_observer(&mut obs)`) |
  | `RendererDevice::request_async(&adapter)` | `RendererDevice::request(&adapter).await` |
  | `gpu::request_adapter_async`, `gpu::request_adapter_for_surface_async`, `gpu::request_device_async` | `gpu::request_adapter`, `gpu::request_adapter_for_surface`, `gpu::request_device` |
  | `create_chart_view(chart, rect)` / `create_chart_view_at(chart, rect, scale)` | `create_chart_view(chart, rect, ViewOptions::new())` / `ViewOptions::new().with_display_scale(scale)` |
  | `create_style_for_series(s)` / `create_style_for_series_scaled(s, scale)` | `create_style_for_series(s, StyleOptions::new())` / `StyleOptions::new().with_display_scale(scale)` |
  | `refresh_axis(view, chart, rect)` / `refresh_axis_with_selection(view, chart, rect, sel)` | `refresh_axis(view, chart, rect, AxisRefresh::new())` / `AxisRefresh::new().with_selected(sel)` |
  | `refresh_annotations(view, chart, rect, sel)` / `refresh_annotations_with_guides(.., sel, guides)` | `refresh_annotations(view, chart, rect, AnnotationRefresh::new().with_selected(sel))` (`.with_guides(guides)`) |
  | `WindowedRenderer::pick_chart_at(id, p, d)` / `pick_chart_data_at(id, p, d)` | `pick_window_point(id, p, d)` / `pick_window_data(id, p, d)` |
  | `compile_pick_pipelines_at(id, p, d)` / `compile_data_pick_pipelines_at(id, p, d)` | `compile_window_pick_pipelines(id, p, d)` / `compile_window_data_pick_pipelines(id, p, d)` |
  | `chart_config(id)?` / `chart_series(id)?` / `chart_selection(id)?` | `chart(id)?.config()` / `.series()` / `.selection()` |
  | `chart_render_stamp(id)?` / `chart_view_state(id)?` / `chart_display_config(id)?` | `chart(id)?.render_stamp()` / `.view_state()` / `.display_config()` |
  | `series_draw_info(id, s)` / `active_layer(id)` | `chart(id)?.series_draw_info(s)` / `.active_layer()` |
  | `begin_fit_commit(id)` / `begin_auto_fit_all(id, padding)` | `chart(id)?.begin_fit_commit()` / `.begin_auto_fit_all(padding)` |
  | `set_chart_config(id, c)` / `set_chart_series(id, s)` / `set_chart_state(id, c, s)` | `chart_mut(id)?.set_config(c)` / `.set_series(s)` / `.set_state(c, s)` |
  | `set_chart_display(id, surface)` / `hold_chart_display(id, true / false)` | `chart_mut(id)?.set_display(surface)` / `.hold_display(DisplayHold::Held / Released)` |
  | `set_chart_view_state(id, v)` / `set_chart_selection(id, s)` / `set_chart_snap_guides(id, g)` | `chart_mut(id)?.set_view_state(v)` / `.set_selection(s)` / `.set_snap_guides(g)` |
  | `step_chart_selection(id, dx, dy)` / `set_active_layer(id, l)` | `chart_mut(id)?.step_selection(dx, dy)` / `.set_active_layer(l)` |
  | `place_feynman_vertices(id, s)` / `drag_feynman(id, s, hit, dx, dy)` | `chart_mut(id)?.place_feynman_vertices(s)` / `.drag_feynman(s, hit, dx, dy)` |
  | `fit_chart_link_exits(id)` / `fit_chart_radial_labels(id)` | `chart_mut(id)?.fit_link_exits()` / `.fit_radial_labels()` |
  | `prepare_gpu_picking_for_chart(id)` | `chart_mut(id)?.prepare_picking()` |
  | `pick_chart(id, r)` / `pick_chart_nearest(id, r)` / `pick_chart_data(id, r)` | `chart_mut(id)?.pick(r)` / `.pick_nearest(r)` / `.pick_data(r)` |
  | `compile_pick_pipelines_async(id, r)` / `compile_data_pick_pipelines_async(id, r)` (browser) | `chart_mut(id)?.compile_pick_pipelines(r).await` / `.compile_data_pick_pipelines(r).await` |
  | `remove_column_with_chart_config(col, id, c)` | `chart_mut(id)?.remove_column_with_config(col, c)` |
  | `begin_replace_chart_columns(id, cols, f)` / `begin_replace_chart_sources(id, up, rm, f)` | `chart_mut(id)?.begin_replace_columns(cols, f)` / `.begin_replace_sources(up, rm, f)` |
  | `commit_column_uploads(id, uploads, state)` | `chart_mut(id)?.commit_column_uploads(uploads, state)` |
  | `remove_chart(id)` | `chart_mut(id)?.remove()` |
  | `monotonic_config(id)?` / `monotonic_series(id)?` / `monotonic_selection(id)?` | `monotonic_chart_ref(id)?.config()` / `.series()` / `.selection()` |
  | `monotonic_needs_source(id)` / `monotonic_kept_point(id, s, i)` / `monotonic_series_draw_info(id, s)` | `monotonic_chart_ref(id)?.needs_source()` / `.kept_point(s, i)` / `.series_draw_info(s)` |
  | `monotonic_display_config(id)?` / `monotonic_render_stamp(id)?` | `monotonic_chart_ref(id)?.display_config()` / `.render_stamp()` |
  | `resident_admission_for_streamed_columns(src, resident, derived, headroom, limit)` | `resident_admission_for_streamed_columns(src, StreamedAdmission::new(limit).with_already_resident_working_set_bytes(resident).with_derived_buffer_sizes(derived).with_transition_headroom_bytes(headroom))`; the same for `promote_streamed_columns_to_resident` |
  | `next_view_point_index(chart, source, series, i, true / false)` | `next_view_point_index(chart, source, series, i, StepDirection::Forward / Backward)` |
  | `commit_auto_fit_all_if_current(&token, &x, &y, padding)` | `commit_auto_fit_all_if_current(&token, AutoFitCommit::new(&x, &y).with_padding(padding))` |

  A host that branched on `GpuPickError::PickerDisabled` for a forgotten enable drops that branch; `FiggyError` is `#[non_exhaustive]` already, so the new `NotPrepared` needs no new arm. `FitScope::new(layer)` and `FitAxisRef::new(layer, axis)` are new constructors; their literals keep working. API.md's "Input structs: constructors and literals" lists the structs that stay literals and why.
- **The renderer's public surface is sealed for growth** ([#497](https://github.com/shim9610/figgy/issues/497), part of [#495](https://github.com/shim9610/figgy/issues/495)). No wire form changes and no rendered image changes: every document parses, re-serializes and exports as before.
  - **Enums that grow are `#[non_exhaustive]`**: `FiggyError`, `GpuPickError`, `PickedData`, `SurfaceAcquireKind`, `GpuExtentError`, `RadialError`, `SaveError`, `ExportFormat`, `ExportScope`, `ExportSource`, `AllocError`, `ReadinessError`, `PipelineFailureKind`, `MonotonicRange`, `ResidentAdmissionStatus`, `GpuResourceKind`, `FitAxis`, `LinkedFitData`, `ShaderSet`, `AxisLayerKind` and `InitPhase`.
    Migration: a `match` on one of these outside `figgy-renderer` adds a wildcard arm (`_ => ...`); constructing and matching single variants is unchanged.
  - **Result and option structs are `#[non_exhaustive]`**: `GpuPickRequest`, `ExportOptions`, `HeadlessOptions`, `PickResult`, `PickedPoint`, `NearestDatum`, `DataPickResult`, `SeriesDrawInfo`, `PipelineCounts` and `InitEvent`. Their fields stay public and their constructors stay (`ExportOptions::panel` / `document`, `InitEvent::new`, `HeadlessOptions::default`). New constructors: `GpuPickRequest::new(canvas_position_px, display_panel_px, display_scale, max_distance_px)` with `with_canvas_position_px` and `with_max_distance_px`; `ExportOptions::with_scope` and `with_scale`; `HeadlessOptions::new` with `with_column_pool_bytes` and `with_power_preference`; `PickedPoint::new` and `NearestDatum::new` (for hosts that build expected picks in tests).
    Migration: `GpuPickRequest { canvas_position_px, display_panel_px, display_scale, max_distance_px }` becomes `GpuPickRequest::new(canvas_position_px, display_panel_px, display_scale, max_distance_px)`, and `GpuPickRequest { canvas_position_px: p, ..request }` becomes `request.with_canvas_position_px(p)`; `HeadlessOptions { column_pool_bytes: n, ..Default::default() }` becomes `HeadlessOptions::new().with_column_pool_bytes(n)`; an exhaustive pattern on a result struct adds `..`.
  - **One error type.** Every `Renderer`, `WindowedRenderer` and `MonotonicChart` method returns `FiggyError` (`renderer::Result`). The calls that returned another error now return it as a source: `enable_gpu_picking` (and `_observed`, `_async`, `_observed_async`), `prepare_gpu_picking_for_chart`, `pick_chart`, `pick_chart_nearest`, `compile_pick_pipelines_async`, `compile_data_pick_pipelines_async`, `WindowedRenderer::pick_chart_at`, `compile_pick_pipelines_at`, `compile_data_pick_pipelines_at`, `MonotonicChart::pick`, `pick_nearest` and `prepare_picking` (`GpuPickError` → `FiggyError::GpuPick`); `ensure_errorbar_extent_engine` (and `_blocking`), `begin_errorbar_extent`, `begin_series_extent`, `begin_series_fit_extent` and `begin_auto_fit_all`, on the renderer and on a column upsert (`GpuExtentError` → `FiggyError::GpuExtent`); `series_ready` and `pipelines_ready` (`PipelineFailure` → `FiggyError::PipelineFailed`); `save_blocking` and `save_as_blocking` (`SaveError` → `FiggyError::UnknownExportFormat` / `WriteFailed`, or the export's own error). `FiggyError` gains those variants and `Radial(RadialError)`, and implements `From<GpuExtentError>`, `From<RadialError>` and `From<PipelineFailure>` (next to `From<AllocError>` and `From<GpuPickError>`); `Error::source` returns each wrapped error. The pick and fit tickets keep their own errors (`GpuPickError`, `GpuExtentError`), which `?` converts. Two refusals are typed more precisely: a lost device or a GPU error found by a pick call's health check is `FiggyError::DeviceLost` / `GpuValidation` (it was `GpuPickError::DeviceLost` / `Gpu`), and `begin_auto_fit_all`'s padding, unknown chart and allocation refusals are `FiggyError::InvalidConfig` / `UnknownChart` / `StateAllocationFailed` (they were `GpuExtentError::Gpu` with the message). The browser's `Error.code` strings are unchanged; the new variants take `gpu_extent`, the radial error's own code, `pipeline_failed`, `unknown_export_format` and `write_failed`. `RadialRenderer` and `RasterImage::save_png` keep `RadialError` and `SaveError`. Later in this release ([#512](https://github.com/shim9610/figgy/issues/512)) `RadialRenderer` was removed: the radial chart's calls return `FiggyError` and `SaveError::Radial` is gone; `RasterImage::save_png` keeps `SaveError`.
    Migration: `Err(GpuPickError::X)` from a renderer call becomes `Err(FiggyError::GpuPick(GpuPickError::X))`, `Err(GpuExtentError::EngineNotReady)` becomes `Err(FiggyError::GpuExtent(GpuExtentError::EngineNotReady))`, `Err(failure)` from `series_ready` becomes `Err(FiggyError::PipelineFailed(failure))`, and `SaveError::UnknownFormat(_)` / `SaveError::Write { .. }` from `Renderer::save_blocking` become `FiggyError::UnknownExportFormat { .. }` / `FiggyError::WriteFailed { .. }`. A host that matched `GpuPickError::DeviceLost` on `pick_chart` matches `FiggyError::DeviceLost`.
  - **Two fixes.** `InkOwner`, the type of `PickResult::owner`, is exported at the crate root (it lived in a private module, so a host could read the field but not name its type). `GpuPickError::TraversalOverflow` is never returned, as its documentation says: a pick candidate whose validity word is neither 0 nor 1, which no shader writes, is `GpuPickError::InvalidGpuResult`.
    Migration: none; a host that matched `TraversalOverflow` on a corrupt result matches `InvalidGpuResult`.
  - **`ColumnHandle` cannot be forged.** Its fields (`generation`, `offset`, `byte_size`, `len_values`) are private; only the pool issues handles. The getters of the same names read them; `byte_range()` is unchanged.
    Migration: `handle.offset` becomes `handle.offset()`, and likewise for the other three; a host that built a `ColumnHandle { .. }` itself takes the one the pool hands out (`ColumnPool::handle_for`).
  - **Root re-exports: one path per item.**
    - The root no longer re-exports the column pool's machinery from the hidden `data_render` module. It keeps the sources a host registers (`BatchSource`, `RaggedSource`, `RecordSource`, `TriangleSource`, `RecordSchema`, `BOX_PLOT_RECORD`, `MAX_RECORD_FIELDS`), the policies (`DefragPolicy`, `GrowthPolicy`), and the pool types that public signatures name (`ColumnPool`, returned by `Renderer::pool`; `ColumnHandle`; `AllocError`, the payload of `FiggyError::Pool`; `ColumnId`). `GpuAllocCtx`, `RecordStats`, `RaggedStats`, `TriangleStats`, `RecordRef`, `RaggedRef`, `TriangleRef`, `RecordSlot`, `RaggedSlot` and `TriangleSlot` are left in the renderer's machinery. The zero-user `RecordId`, `RaggedId`, `TriangleId`, `ColumnStaging`, `ColumnStagingError` and `ColumnPool::begin_upsert_staged_column` are crate-private, as is the zero-user `LUT_LEN` re-export.
    - The renderer modules whose public items all sit at the root are private: `renderer::renderer`, `annotation`, `chart`, `data`, `error`, `init`, `pick`, `radial`, `gpu_extent`, `streaming_source` and `helpers`. The items that were reachable only through one of them are exported at the root: `AutoFitAllTicket`, `ResolvedAutoFitAll`, `LinkExitFitTicket`, `ResolvedLinkExitFit`, `LinkExitWrite`, `RadialLabelFitTicket`, `ResolvedRadialLabelFit`, `RendererColumnUpsert`, `MonotonicGroupRef`, `MonotonicRange`, `MonotonicSourceNeed`, `GpuErrorbarExtentEngine`, `AnnotationGeometry`, `pixel_space_for_config`, `box_plot_value_extent`, `category_bar_value_extent`, `range_bar_extents`, `COLUMN_VALUE_BYTES`, `COLUMN_VALUE_F32S`, `split_f64_to_f32_pair`, `RadialExportBackground`, `MAX_RADIAL_SLICES`, `MAX_SUNBURST_DEPTH`, `check_theme_draw_style` and (in a browser) `wait_browser_submitted_work`. The zero-user `annotation::MeasuredText` and `annotation::emit_annotation` re-exports are gone (they stay in `model::annotation`). The radial guide (`RADIAL.md`) moved from the `radial` module page to `RadialRenderer`'s (since [#512](https://github.com/shim9610/figgy/issues/512) it is on `RadialChartMut`'s page).
    - The guide modules no longer glob their model modules. `polar`, `ternary`, `view3d`, `parallel` and `energy_levels` list only the items that are not at the root (for example `polar::MAX_POLAR_ARC_PIECES`, `view3d::Projection3d`, `energy_levels::LevelPlacement`); `radar` and `feynman` keep their guides and no items, and the item-less `tri_mesh` module is gone.
    - `sink` is hidden (renderer machinery). `DrawnPart`, `PlacedText`, `Sink` and `Slot` stay at the root for the renderer's own tests, hidden too since the API review entry above; `SelectionOutline::Parts` names `DrawnPart`, documented as `renderer::layout::DrawnPart`.
    Migration: a module path to an item that is at the root drops the module: `renderer::renderer::MonotonicGroupRef`, `renderer::annotation::PixelSpace`, `renderer::data::ColumnSource`, `renderer::chart::Chart`, `renderer::error::FiggyError`, `renderer::radial::RadialChart`, `renderer::polar::PolarOptions`, `renderer::tri_mesh::TriMeshSeries`, `renderer::helpers::check_theme_draw_style` and the like become `renderer::MonotonicGroupRef`, `renderer::PixelSpace`, …; `use renderer::radial::*` becomes an explicit `use renderer::{RadialChart, RadialSlice, ...}`. A host that named `GpuAllocCtx`, a `*Stats`, `*Ref` or `*Slot` type uses the value a pool call returns without naming it.
  - **The renderer's machinery is test support behind an unstable feature.** The `cpu-twin` feature is renamed `test-internals`, documented as unstable and not for applications. Without it these are private: `data_render`, `shader_assembly`, `gpu_contour`, `raster`, `chrome`, `text_render` (its canvas draws `draw_plain_text` / `draw_rich_text`), `gpu_memory` (`GpuLedger::new`, `Default for GpuLedger` and the tracked-buffer types `TrackedBuffer`, `TrackedTexture`, `GpuByteCharge`, `SharedCharge`, `ChargeTally`, `charged_buffer`, …), the axis raster entry points (`axis_render::try_raster_chart_layer_to_rgba_with_selection_at`, `draw_grid_layer`, `draw_decoration_layer`, `draw_selection_box`, `draw_selection_boxes`), `pick::cpu_twin`, `radial::written_vector_parts` and `written_document_parts`. `axis_render` keeps `AxisLayerKind` and `SNAP_GUIDE_COLOR` and no longer carries a compatibility promise (API.md). The host's text calls move to the root: `register_font_bytes`, `font_family_available`, `measure_rich_text`, `measure_plain_text` and `TextMetrics`, next to `CpuTextMeasure` and `FontPolicy`; `GpuLedger` (returned by `RendererDevice::ledger`) is exported at the root. `crates/web` and `tools/playground` no longer name `data_render` paths in product code; the web's unit tests enable `test-internals` as a dev-dependency.
    Migration: `--features cpu-twin` becomes `--features test-internals`. `renderer::text_render::register_font_bytes` becomes `renderer::register_font_bytes` (likewise `font_family_available`, `measure_rich_text`, `measure_plain_text`, `TextMetrics`, `CpuTextMeasure`, `FontPolicy`), and `renderer::gpu_memory::GpuMemoryUsage` / `GpuResourceKind` / `ResidentAdmission*` / `GpuLedger` drop the `gpu_memory::`. A host that drew text, chrome or selection boxes onto a CPU canvas, built a `GpuLedger` or read `data_render` directly uses the renderer's exports (`Renderer::export_png` and the frame calls) instead; tests that need the machinery enable `test-internals`.
  - **Fewer wgpu types in signatures.** `Renderer::service_gpu_completions` returns the new `GpuCompletions` (`Idle` when no submission was in flight, `Pending` otherwise) instead of `wgpu::PollStatus`. `HeadlessOptions::power_preference` is the new `PowerPreference` (`None`, `LowPower`, `HighPerformance`; behind `helpers`, as `HeadlessOptions` is) instead of `wgpu::PowerPreference`. `GpuPickError::MapFailed` carries wgpu's reason as a `String` (its message is unchanged) instead of a `wgpu::BufferAsyncError`. `Renderer::axis_pipeline` and `Renderer::sampler`, which nothing called, are gone. `ColumnPool::buffer` is crate-private (test support under `test-internals`): a host reads pool values with `Renderer::read_column_words` (below). `RendererDevice::new(Device, Queue)`, `paint(RenderPass)`, `SurfaceTarget` and `TextureFormat` stay as the documented wgpu 30 coupling.
    Migration: `matches!(r.service_gpu_completions()?, wgpu::PollStatus::QueueEmpty)` becomes `r.service_gpu_completions()? == GpuCompletions::Idle`; `wgpu::PowerPreference::HighPerformance` in `HeadlessOptions` becomes `renderer::PowerPreference::HighPerformance`; `GpuPickError::MapFailed(error)` binds a `String`.
  - **Crate-private internals and fits through the renderer.** Made crate-private (none had a use outside the crate): `Renderer::visual_stamp` (with its `RendererVisualStamp`, no longer exported), `Renderer::is_valid_handle` and `ColumnPool::is_valid_handle`, `Renderer::enable_gpu_picking_observed` (`enable_gpu_picking_observed_async` stays), `GpuPickTicket::try_resolve_full`, `GpuDataPickTicket::try_resolve_full` and `ColumnPool::defragment`; `Renderer::refresh_axis_with_selection_at`, which nothing called, is gone, and `Renderer::defragment` is test support (`test-internals`; the renderer defragments on its own after a removal). `Renderer::pool()` keeps returning the pool, for its read-only queries only: `capacity`, `used_bytes`, `free_bytes`, `largest_free_region`, `backup_bytes`, `generation`, `handle_for`, `slot`, and the existence and statistics lookups `record`, `ragged`, `triangles` (their `slot()` and the `RecordSlot`, `RaggedSlot` and `TriangleSlot` types are crate-private). The mutators (`clear`, `add_column`, `add_columns`, `add_hilo_column`, `upsert_column`, `upsert_hilo_column`, `remove_column`, `grow_to`, `upsert_record`, `upsert_ragged`, `upsert_triangles`, `remove_record`, `remove_ragged`, `remove_triangles`, `begin_add_columns`, `begin_upsert_column`, `begin_upsert_hilo_column`, `begin_remove_column`, `begin_relayout`, `begin_defragment`), `buffer` and `new` are crate-private, and public only under `test-internals` for the renderer's own tests; a host registers columns through the `Renderer` calls of the same names. New: `Renderer::read_column_words(&[(ColumnHandle, usize)])` (async, every target) and `read_column_words_blocking` (native) read back the 8-byte value words at those handles and indices, one per read and in order (a scalar column's `(hi, lo)` f32 pair, a triangle index column's `u32`): only the requested words are copied out of the pool, into a readback buffer sized by the request, nothing is cached, and there is no cap on the request length (a request past the device's largest buffer is read in several copies). A stale handle is refused with `FiggyError::StaleHandle` and an index past the column's end with the new `FiggyError::ColumnIndexOutOfRange` (browser code `column_index_out_of_range`), both before any GPU work. `Renderer::record_field_handle(record_id, field)` and `Renderer::triangle_indices_handle(id)` name the columns of a record field and a triangle mesh's indices. The browser wrapper's selection details and the playground's value readout use them instead of copying out of `pool().buffer()`. The fits of `Chart` (`auto_fit_x`, `auto_fit_y`, `auto_fit_x_union`, `auto_fit_y_union`, `auto_fit_overlay_x_union`, `auto_fit_overlay_y_union`, `auto_fit_subplot_x_union`, `auto_fit_subplot_y_union`, `auto_fit_colorbar_union`, `auto_fit_layer_union`, `auto_fit_parallel_axes`, `auto_fit_view_3d_z`, `Chart::slot_extent`) and `category_bar_value_extent`, `range_bar_extents` and `box_plot_value_extent` take the renderer: their pool parameter is `&impl AsRef<ColumnPool>`, which `Renderer`, `WindowedRenderer`, `FrameGuard` and `ColumnPool` implement, so a fit against a replacement's provisional pool (`guard.pool()`) still works.
    Migration: `chart.auto_fit_x(r.pool(), "x", 0.05)` becomes `chart.auto_fit_x(&r, "x", 0.05)`, and likewise for the other fits; `r.defragment()` is left to the renderer (`process_pending_maintenance`); `try_resolve_full()` becomes `try_resolve()` or `resolve_full()`. A copy out of `r.pool().buffer()` becomes `r.read_column_words(&[(handle, index), ...]).await` (or `read_column_words_blocking`), with handles from `r.pool().handle_for(id)`, `r.record_field_handle(record, field)` or `r.triangle_indices_handle(id)`; `pool.record(id)?.slot().fields[k]` becomes `r.record_field_handle(id, name)` and `pool.triangles(id)?.slot().indices` becomes `r.triangle_indices_handle(id)`.
  Tests: `tests/column_word_readback.rs` (a record field read, async and blocking; a triangle index read; a stale handle and an index past the end refused; 600,000 reads of one column in one call).
- **A readback on a lost device reports the loss** ([#521](https://github.com/shim9610/figgy/issues/521)). A loss destroys the readback buffers, so a pick or export whose map completed just before the device was lost could fail when its bytes were read: Metal reported a `Gpu(String)` error naming the destroyed buffer instead of the loss. A failed map or mapped range (`GpuReadback::finish`) now polls the device once on native, which delivers a pending loss callback, and reads as the loss when the device is lost: `FiggyError::DeviceLost` from the renderer's calls and `GpuPickError::DeviceLost` from a pick ticket. Other failures keep their errors. No API or wire change.
- **A Feynman fit keeps the labels inside the plot** ([#517](https://github.com/shim9610/figgy/issues/517)). A Feynman diagram fitted only the bounding box of its vertices, so a label beyond an external vertex, sized in pixels and placed with the diagram, could fall outside the plot and be clipped after a vertex moved, in PNG, SVG and PDF alike. Every fit that fits a diagram (`fit_ranges`, `fit_config`, `fit_y_axes_config`, `fit_config_scoped`, `Chart::auto_fit_layer_union` and the whole-chart auto-fit, `begin_auto_fit_all` / `commit_auto_fit_all` and the browser's `auto_fit_all`) now places the diagram in the fitted panel with the placement it is drawn with (the same label measure, `label_scale`, offsets and #411 leg clearance) and widens the axes the diagram moves until every vertex, propagator and momentum label is inside the plot, 2 logical pixels from its edges. A diagram whose labels already fit keeps the vertex fit; an axis the fit does not move, and labels wider than the plot, are left as they were. The range is the SSOT every export reads, so the three formats show the same fit. No API or wire change.
- **Energy-level series fit their value axis** ([#500](https://github.com/shim9610/figgy/issues/500)). An energy-level series reads no column, and every fit skipped it, so `fit_config`, `fit_y_axes_config`, `fit_config_scoped`, `Chart::auto_fit_layer_union` and the whole-chart auto-fit (`begin_auto_fit_all` / `commit_auto_fit_all`, the browser's `auto_fit_all`) left its Y range as it was. They now fit the axis to the energies of the levels the series draws, read from its SSOT (rule 1, a display parameter, as a Feynman diagram fits its vertices): its own records or its `source`'s, in its view (`show`), in a column on its panel's categories, so an inset fits its window's components. Ionization limits do not widen the fit, as reference lines do not; the categorical X axis and a configured break are kept. `fit_ranges`, the registration fit, keeps the energy range the host chose (and derived its break from), so the level-slot fit (#357) still holds on a second fit. No API or wire change.
  Tests: `tests/energy_levels_render.rs` (`every_fit_covers_the_drawn_levels_and_keeps_the_break`: the He I scene from a −100..100 range through every fit path, with the break kept and a 1x/2x export; `an_inset_fit_covers_only_its_window`), and `crates/web/tests/auto_fit_all_browser.rs` (`energy_levels_fit_their_drawn_levels_and_keep_the_break`: `fit_config`, `fit_y_axes_config` and `auto_fit_all` in Chromium).
- **A registered chart's view reports mismatched legend symbols** ([#483](https://github.com/shim9610/figgy/issues/483)). `RenderWarning` gains `LegendSymbolMismatch { layer, entry, series_id, reason }`, from `Config::legend_warnings` of the chart's config and series. It is derived when `prepare_registered` redraws a registered chart's view (a config or series edit does) and listed after the tick and annotation warnings in `ChartView::render_warnings`. A view of a held `Chart` has no series and never reports it; such a host calls `Config::legend_warnings`. `LegendMismatch` is re-exported at the crate root. Drawing, picks and exports are unchanged.
  - **Migration:** an exhaustive match on `RenderWarning` outside the crate already needs a wildcard arm (`non_exhaustive`); nothing else.
  Tests: `tests/legend_warnings.rs` (a recoloured symbol, a removed series and a fixed legend on a registered chart; no warning on a held chart's view; 600 entries and series).
- **A monotonic chart refuses Feynman series** ([#468](https://github.com/shim9610/figgy/issues/468)). `register_monotonic_chart` and `MonotonicChart::set_series` refuse a Feynman series with `FiggyError::InvalidSeriesConfig` and the new `RuleKind::MonotonicFeynman` ("a monotonic chart takes no Feynman series"). A diagram's drags and `place_feynman_vertices` are general chart calls, which cannot reach a monotonic chart.
  - **Migration:** a monotonic chart that held a Feynman series moves the diagram to a general chart (a subplot or a separate chart).

- **Refused monotonic calls and exports leave no state behind** ([#469](https://github.com/shim9610/figgy/issues/469)). Four fixes on the monotonic chart handle (#271):
  - An export at another mapping (`ExportSource::Monotonic` at another scale, as PNG, SVG or PDF, async or blocking) that failed at a later series (no source lent, a channel the source lacks, a refused reduction, a transient column id already taken) left the earlier series' transient envelope columns and export group in the pool. Every later rescaled export was then refused with `MonotonicColumnTaken`, and the GPU memory was never freed. Every error path now removes them, so a retry with every source succeeds.
  - A sliding `append_monotonic` refused because the slide would move another group's x axis (`MonotonicSourceRequired { change: XRange }`) still slid the appended group's envelope, so draws, picks and exports then failed for a missing source. The append now runs on copies of the group's envelopes (sized by the plot width and channel count, never by the data, M3), the slid x range is reconciled against them first, and the copies replace the group's envelopes only once it succeeds: a refused append changes nothing. A refused append of a later panel's envelope also leaves the group as it was (before, the group was dropped).
  - A monotonic export past the device's texture limit reduced and uploaded the export's envelopes before the size check, and at very large or infinite scales returned a pool growth or `InvalidMapping` error instead. The export target size is now checked first, so the export fails with `GpuResourceLimit` before anything is allocated, as USAGE.md states.
  - A general series could read a monotonic envelope column (`<id>.monotonic.x`) as ordinary data, drawing the renderer's reduction as data (rule 1, M1). Any series other than the monotonic series that owns it is now refused with `ReservedColumnId` by `register_chart`, `register_chart_as_given`, `set_chart_series`, `set_chart_state`, `begin_replace_chart_columns`, `register_monotonic_chart` and `MonotonicChart::set_series` (a reader in the same document as the owning series was already refused with `MonotonicColumnsShared`). **Behaviour change:** such a series registered before and drew the envelope rows, with NaN join markers, at its own chart's mapping; it now fails to register. *Migration:* such a series names a column the host registered itself.
  No API or wire change. Tests (`monotonic_render`): `a_failed_rescaled_export_leaves_no_transient_state`, `a_refused_sliding_append_changes_nothing`, `an_export_past_the_texture_limit_allocates_nothing`, `a_general_series_cannot_read_an_envelope_column`, `a_slid_out_selection_draws_nothing_and_steps_back_in`.
- **Stacked category bars fit their actual stacks** ([#466](https://github.com/shim9610/figgy/issues/466)). A stacked group's value axis was fitted to `[Σ min(0, min_i), Σ max(0, max_i)]` over its columns' statistics, a bound that is wider whenever the series peak in different categories: A = (100, 1) and B = (1, 100) both stack to 101 and fitted 0–200. The renderer's fits now measure the stacks on the GPU: a new compute entry of the bar module, `reduce_category_stacks` (next to `reduce_bar_envelope` in `bar_columnar.wgsl`), stacks each category with the draw's own arithmetic (`category_stack` in `common/category_bars.wgsl`, which the draw now calls too: positive values up, negative values down, missing cells skipped) and folds the largest positive and the smallest negative sum atomically into a two-word buffer; only those two values are read back, and the values stay in the column pool (rule 2). The axis spans them, then the padding applies as before, so the example fits 0–101. On native, `Renderer::fit_ranges`, `fit_config`, `fit_y_axes_config`, `fit_config_scoped` and `register_chart`'s first fit wait for the readback; on every target `begin_auto_fit_all` submits the reduction with its ticket, which resolves asynchronously (`resolve`) or on the thread (`resolve_blocking`), and `commit_auto_fit_all` now fits the category-bar value axis (all three modes) where it used to leave it. In a browser the synchronous fits cannot wait and keep the statistics bound. Percent stacks keep `0..=100` and grouped bars their columns' union, and neither dispatches. The pipeline is created lazily by the first fit of a stacked group (`ensure_errorbar_extent_engine`, which a whole-chart fit asks for with `EngineNotReady`, or a native fit) or by the full prewarm, never by a draw; the draw and pick entries are unchanged. There is no cap on categories or members (rule 10): past 65535 workgroups the dispatch is two dimensional. `Chart::auto_fit_layer_union` and `chart::category_bar_value_extent`, which have no device, keep the bound. First compile of the new pipeline: about 7–11 ms on lavapipe and 48–80 ms on SwiftShader in Chromium 158. The shader prewarm contract gains its pipeline. Appearance unchanged: the stack refactor draws byte for byte as before. Tests (`category_bars_render`): `a_stacked_fit_reaches_the_tallest_actual_stack` (the issue's case in both directions, through `fit_config` and `begin_auto_fit_all`, drawn at 1x and 2x), `a_stacked_fit_encloses_both_signs_from_different_categories`, `a_stacked_fit_ignores_missing_cells`, `percent_stacks_and_grouped_bars_fit_as_before`, `a_stacked_fit_reads_past_one_dispatch_dimension` (4,194,243 categories); `the_stacked_fit_reduction_is_created_by_a_fit_only` (renderer unit tests).
- **Radial decorations snap to guides while they drag** ([#465](https://github.com/shim9610/figgy/issues/465), follow-up to [#440](https://github.com/shim9610/figgy/issues/440)). `RadialFrame::drag_decoration_snapped` moves the title or a slice label through the common `HitMap::drag_snapped` with the host's `layout::DragSnap`: its drawn box snaps to the centres of the canvas and the plot area and to the edges and centres of the other decorations, and the plot area does not snap. `RadialRenderer::prepare_with_guides` and `prepare_annotations_with_guides` (on `RadialChartMut` since #512, without the chart) draw the gesture's guides with the selected decoration's or annotation's selection box; `prepare` and `prepare_annotations` are the same calls with `SnapGuides::NONE`. Guides are not part of the chart, the frame and label-raster caches key on them, and every export prepares without them, so PNG at 1x and 2x and SVG never draw them. `RadialFrame::drag_decoration` is unchanged. No serialized form changes. Tests: `radial::snap_tests::{a_radial_title_drag_snaps_shows_its_guide_until_release_and_no_export_draws_it, a_radial_label_snaps_to_another_decoration_and_the_modifier_turns_it_off}`.
- **Typed data picks spread over the rows and reuse their buffers** ([#445](https://github.com/shim9610/figgy/issues/445)). The typed body picks of histograms, category bars, box plots, range bars, range links, violins, value labels, parallel coordinates and triangle meshes each ran one 64-lane workgroup that walked every row. Each is now dispatched over `ceil(N / 64)` workgroups, one row per lane (two dimensions past the per-dimension limit; no row is skipped and nothing is capped, rule 10): each workgroup reduces its rows to one candidate in a partials buffer, and a second pass per series (`pick_reduce_data` in the bar module, `pick_reduce_parallel`, `pick_reduce_tri_mesh`, which also runs the mesh's contour test once) folds them into the series' answer. Every comparator is a total order on valid candidates, so the answers are those of the single-workgroup kernels, ties included. A pick's prepared work (its series' bind groups, style maps, kernels, query templates and scratch buffers) is kept by the picker per chart layer while the chart's desired revision, the renderer's visual revision, the pool layout, the font generation, the shader set and the display scale and panel are unchanged, and a pick writes only the transform and its cursor; the readback buffers are a ring of two. The field and grid vector kernels are unchanged, and streamed sources keep their own path (rule 8). The shader prewarm contract is regenerated. Timings (debug build, a 480 × 360 range bar chart, median of ten picks): native on lavapipe 0.69 → 0.44 ms at 5k rows, 2.57 → 2.07 ms at 50k, 30.6 → 26.0 ms at 50k with value labels; in headed Chromium on SwiftShader under Xvfb the pick's CPU encode drops to about 0.2 ms, but its GPU wait is unchanged (about 9 ms at 5k, 55 ms at 50k), since SwiftShader's cost there grows with the rows whatever the split. Tests: `parallel_typed_picks_answer_as_the_single_workgroup_kernels` (range bars, category bars and value labels at 1, 63, 64, 65, 5k and 70k rows with ties and missing rows, against the replaced kernels compiled as a test oracle, the 2D dispatch forced by a lowered per-dimension limit) and `repeated_typed_picks_reuse_their_buffers` (no readback buffer after the first two picks, the prepared work kept across cursors, prepared again after an edit or while a ticket holds it, dropped by the host's memory release).
- **A registered chart's value labels bake once** ([#443](https://github.com/shim9610/figgy/issues/443)). A registered chart's value label atlas is keyed by its `ChartId`, the series id, a per-chart labels revision (it moves only when some series' label text or the categories the labels follow change), the device font size, the face, the colour and the font policy. The key holds no copy of the strings. The draw and the pick keep one entry each, share one at the same font size, and no longer evict each other, so a pan, a resize or a pick no longer bakes the labels again. The label uniform, the 16 B cell per label and their bind group stay in the atlas entry while the series and selection revisions, the scale and the uniform are unchanged. The typed pick borrows the chart's config and series instead of cloning them. An idle frame, a pick and a pan allocate nothing that grows with the label count. Host-held charts and exports keep the string-compare key. Pixels and picks are unchanged; no API or wire change. Tests: `registered_value_labels_bake_once_across_pans_resizes_and_picks`, `registered_charts_with_equal_series_ids_keep_their_atlases` (renderer unit tests), `value_label_frames_picks_and_pans_do_not_allocate_per_label` (`cpu_allocation_scaling`, 5k and 50k labels).

- **Snap guides on the selection overlay** ([#440](https://github.com/shim9610/figgy/issues/440)). `Renderer::set_chart_snap_guides` (and `MonotonicChart::set_snap_guides`, `Chart::set_snap_guides`) shows the guides of a decoration drag in progress with the chart's selection box, drawn by `draw_selection_box` as thin magenta lines (`axis_render::SNAP_GUIDE_COLOR`) one device pixel wide; `SnapGuides::NONE` removes them, and a changed selection drops them. `Renderer::refresh_annotations_with_guides` does the same for the selected annotation, and `AnnotationMap::drag_snapped` snaps a text box or arrow. Guides are selection chrome: they redraw the selection overlay only, are not part of the document, and no PNG, SVG or PDF export draws them. Tests: `snap_guides::a_drag_shows_its_guide_until_release_and_no_export_draws_it` (PNG at 1x and 2x and SVG byte-equal with and without guides), `snap_guides_are_drawn_only_with_the_selection_box`, `annotation_snap_guides_draw_with_the_selection_box`.
- **Polar bars choose a radius label ray they do not cover** ([#417](https://github.com/shim9610/figgy/issues/417)). On a 16-sector stacked wind rose the default ray ran through the N and NNW wedges and the innermost labels, the zero label included, sat over the bars. The renderer's fits now choose it where the document leaves it `None`: `Renderer::fit_ranges`, a `Fitted` chart's registration, `commit_auto_fit_all` and the new `Renderer::fit_radial_labels` (native) / `fit_chart_radial_labels` (a registered chart; a browser's frame writes it when its gather completes, `service_radial_label_fits`) gather each row's drawn stack of every polar cell's category bars on the GPU (the extent engine's new `gather_polar_bar_rows` entry, 16 bytes per row, read back once by the layout and kept nowhere) and store the ray and the innermost labels to skip in `PolarOptions` (model). A stored angle or count is kept; only the skip count is chosen at a stored ray. A streamed source is refused with `ColumnNotResident` (rule 8). There is no cap on rows, members or categories (rule 10): the choice's walk grows with the square of the categories (2000 categories: under a second in a debug build). `Renderer::begin_radial_label_fit` and `RadialLabelFitTicket` are the parts for a host that waits on its own.
  Tests (`polar_radial_label_fit`): `the_wind_rose_draws_no_radius_label_over_a_bar` (the issue's fixture after `fit_ranges` and `fit_layout`: no label box covers a bar pixel at 1x or 2x, at least four labels drawn; at the old ray with every label shown, labels do), `explicit_values_win`, `registration_fits_the_ray`, `the_fitted_document_round_trips`, `a_streamed_source_is_refused`, `a_two_thousand_category_rose_is_fitted`.
- **A range fit keeps an explicit label format on a linear axis** ([#417](https://github.com/shim9610/figgy/issues/417)). `Renderer::fit_ranges`, the candidate `Renderer::fit_config` (and the scoped and Y-only fits), `Chart::auto_fit_*` and the range setters replaced every linear-axis label format other than `Timestamp` and `Auto` with `Auto`, so a wind rose whose radius axis was set to `LabelFormat::Percent` lost its `%` labels (`0.04` in place of `4%`) on its first fit. They now replace only `Decimal` (the serde default) and `Power` (the logarithmic fit's own format) with `Auto`, as before with three significant digits. `Percent`, `Scientific`, `Degrees`, `Radians` and `Plain` are kept with their `significant_digits`, while the range and the major spacing still move; `Auto` and `Timestamp` behave as before. No serialized form changes.

- **Annotation text boxes and arrows can sit over sibling subplots** ([#418](https://github.com/shim9610/figgy/issues/418)). The anchor space of a Cartesian chart (`pixel_space_for_config`) now takes the document area (`Config::document_area`) as its panel instead of the root `chart_area`, so a text box or an arrow endpoint may be placed, drawn, selected, dragged and resized anywhere the #414 overlay covers, including over a subplot beside the chart area, on the display, in PNG export at every scale and in SVG and PDF. Data and ratio anchors keep resolving against the root's plot and axes; reference lines, spans and shapes stay clipped to the root's plot. A document without subplots is unchanged, and an item that was drawn before keeps its place; an item that was skipped as `OutOfRange` because it left the root chart area but stays inside the document area is now drawn. No serialized field changes.

- **A layered document whose inset is too small for a data area draws every panel** ([#419](https://github.com/shim9610/figgy/issues/419)). `Config::expand` (model) failed the whole document when one subplot had no data area at its size, and the renderer's fallback then drew the root panel alone: the other subplots, their overlays and the inset were dropped from the display, the PNG export at every scale and the SVG and PDF, with no error. Now a subplot with no data area expands to the same panels as before, one per entry of `panel_layers` (its base, each overlay layer and each line offset member), each unaligned: its frame and decorations without data, as a single-layer chart that small draws. The rest of the document expands as before, and layer indices never depend on the layout. A subplot like that which holds an inset of its own (#392) cannot place it, so the expansion is refused by name: `LayoutError::InsetHostWithoutDataArea { subplot, inset }` (model), which the renderer reports as `FiggyError::InvalidConfig { field: "subplots", kind: RuleKind::InsetHostWithoutDataArea { subplot, inset } }` on the display and in every export, instead of drawing the root panel alone. A nested inset whose host has a data area is unchanged. Registration still refuses a subplot without a data area with `LayoutDataAreaEmpty`; the change reaches documents drawn or exported without registering. A document whose every subplot has a data area expands byte for byte as before. A parent chart squeezed below its own margins still draws its base panel alone, as it did. **Migration:** `LayoutError` gains the variant `InsetHostWithoutDataArea { subplot, inset }`; an exhaustive `match` on `LayoutError` adds an arm for it. `RuleKind` is `#[non_exhaustive]` and needs no change.

- **The annotation layer is the document's top layer, and inset markers land in their parent panel** ([#414](https://github.com/shim9610/figgy/issues/414)). An inset whose parent is a subplot (`InsetAnchor.parent: CellRef::Subplot(_)`, or a frame inside a subplot's plot) had its marker window projected with the root's axes and drawn on the root plot, and its connectors could cross into the neighbouring panel. `Config::inset_marker_parts` and `Config::inset_window` (model) now find the parent with the lookup frame placement uses, then project the window with that panel's axes, derive it from that panel's categories and clip it to that panel's plot. In the renderer, the annotation layer's raster now covers the document area (`Config::document_area`), not the root `chart_area`. Its overlay (lines, arrows, text, the selection box and the inset markers) is composited after every panel, subplots and insets included: on the display, in PNG export at every scale, and in SVG and PDF (the `Overlay` pass now comes after every `Above` pass and is clipped to the document area). The underlay (spans) keeps its place under the base panel's data, clipped to the base panel. The annotation hit map answers over the whole document area.
  - **Visible changes:** an annotation item over an inset now draws over the inset instead of under it, and an inset marker draws over an inset that covers its own window. An inset marker whose parent is a subplot moves from the root plot to that subplot. Annotation items are still placed inside the root's chart area, as before. A document without subplots draws exactly as before. The released documents (`tests/released_documents*.rs`) export the same images; none has an annotation over a subplot or a subplot-parented inset marker. No wire form or API changes.
  - Tests: `the_marker_is_projected_on_the_parent_subplot` and `the_derived_window_uses_the_parent_subplot` (model, the issue's reproduction), `an_inset_marker_lands_in_its_parent_subplot` (`energy_levels_render`: window and connectors in the subplot panel, no marker ink on the root, at 1x and 2x), `an_annotation_over_a_subplot_draws_and_selects_over_it` (display, export at 1x and 2x, pointer route, selection box and drag over an inset), `an_inset_covers_its_parent_and_takes_the_pointer` (now checks the parent's reference line over the inset) and `every_pass_indexes_its_panels_and_the_data_passes_partition_them` (the vector overlay pass comes last and covers the document).

- **A subplot's colour-mapped series read the subplot's colourbar** ([#401](https://github.com/shim9610/figgy/issues/401)). Registration (`register_chart`, `set_chart_state`, `set_chart_series`, `set_chart_config`, `commit_column_uploads` and the other column transactions, the browser `set_state` + `commit`) held every colour-mapped series to the root chart's `colorbar`: a colour-mapped scatter, a field, a colour-mapped parallel series, a triangle mesh, colour-mapped streamlines and a colour-mapped vector. A subplot that carried its own colourbar was refused under a root without one, and a root colourbar let through a subplot series whose own chart had none, which the draw then refused. Each series is now held to the colourbar of the chart that draws it (`Config::series_chart`, #325): the root's for a root or overlay series, the subplot's own for a subplot's series. The draw and the pick already read the subplot's colourbar; the refusal keeps its rule kind (`ScatterColorMapNeedsColorbar`, `FieldNeedsColorbar`, `ParallelColorMapNeedsColorbar`, `TriMeshNeedsColorbar`, `StreamlineColorMapNeedsColorbar`, `VectorColorMapNeedsColorbar`; a parallel series is refused first by the model's `ParallelSeriesColorbar`, as before). A root or sibling without colour mapping still needs no colourbar.

- **Nearest-datum pick** ([#381](https://github.com/shim9610/figgy/issues/381), phase 1 of the picking redesign). New `Renderer::pick_chart_nearest(id, request)` and `MonotonicChart::pick_nearest(request)` return a `NearestPickTicket` that resolves to a `NearestPick`: every series' datum nearest to the cursor (`NearestDatum`: layer, source and series ids, logical index, screen distance), in drawing order, and the nearest of them. There is no pick reach (`request.max_distance_px` is not used) and no style is read: each datum is placed with the projection its panel draws it with and measured to its centre. One pick covers every pickable layer at the cursor (the base layer and its overlays, or the subplot under the cursor and its overlays), each series on its own axes, line offset members on their own panels and 3D charts through their camera; an exact tie between layers goes to the active layer, then to the series drawn later. One compute kernel per column kind (`gpu_pick/nearest_entry.wgsl`, the xy kind) is assembled with one placement fragment per projection (`nearest_project_2d.wgsl`, `nearest_project_3d.wgsl`, which splices the shared `common/project_3d.wgsl`), and runs in the point picker's registry slots and per-series reduction: two pipelines per shader set, whatever the styles, and no render target. A monotonic series answers the logical sample index of the kept point through its envelope. A streamed source is refused (`ColumnNotResident`). `Renderer::pick_chart`, the typed data picks and the DataLess picks are unchanged in this step. Tests: `tests/nearest_pick.rs` (`one_pick_covers_every_layer_with_its_own_axes`, `an_exact_tie_between_layers_goes_to_the_active_layer`, `there_is_no_pick_reach`, `a_subplot_under_the_cursor_is_picked_on_its_own_axes`, `a_3d_chart_is_picked_through_its_camera`, `a_monotonic_chart_answers_the_logical_sample_index`, `a_streamed_source_is_refused`; 1x and 2x) and `gpu_pick::nearest::tests` (`a_series_past_the_direct_scan_size_answers_its_original_index`, past the exact pass's direct-scan size over a 2D dispatch, rule 10; `unplaced_data_never_answer_and_ties_go_on_top`).

- **A registered chart's pick hits drawn ink and answers the nearest datum** ([#381](https://github.com/shim9610/figgy/issues/381), phase 2 of the picking redesign). `Renderer::pick_chart` (and `WindowedRenderer::pick_chart_at` and `MonotonicChart::pick`) now runs the nearest-datum pick of phase 1 and decides the hit from what is drawn: the cursor hits when the chart's data layer has ink (a texel above 1/255 in any channel) within `request.max_distance_px` canvas pixels of it, and the hit is then the nearest datum of every pickable layer. The ink is read from a renderer-owned **ink mask** per panel and layer: `R8Unorm`, one sample, panel-sized at the display scale, coverage only. The chart's on-screen prepare (`prepare_registered`, `prepare_monotonic`, `draw_registered`) draws it again only when the panel's data layer changes (the resident display's key), for every draw style (Precise, Sketch, Milkyway, Constellation), overlays, subplots and line offset members; an export never touches it, and a pick reads a (2r+1)² window of it and redraws nothing. It is keyed by the chart and panel, not by the view: a chart shown in several views at once has the mask of its most recent on-screen prepare. It costs one byte per panel pixel, charged to the device ledger as a panel texture, and goes with its chart (`remove_chart`). (Its format and lifetime changed later in this release: see the series-owner mask and the release entries above.) New `GpuPickTicket::resolve_full` (with `resolve_full_blocking` and `try_resolve_full`) resolves to a `PickResult`: the hit and every series' `NearestDatum`, whether or not the cursor hits; `resolve` answers the hit alone. In the browser, `pick_point`'s JSON adds `nearest` (each series' nearest datum with its layer in the form `active_layer` answers), and the async pick compile compiles the nearest-datum kernel. A streamed display's pick (`pick_chart_view_cache_at`) is unchanged; the typed data pick follows in phase 4 (below). A box plot's or violin's raw points are now placed by the nearest-datum pick where they are drawn, jittered in their slot, with the jitter placement (`pick_category_jitter_px`) the exact marker pick uses; phase 3 (below) moves it into the shared fragment `gpu_pick/category_place.wgsl`.
  - **Migration:** `GpuPickRequest::max_distance_px` keeps its field and type and changes meaning for `pick_chart`: it was the reach around the picked marker or line, and is now the reach around drawn ink; the answer is the nearest datum, whose `distance_px` may exceed it (the distance to the datum, not to the ink). A pick before the chart's first on-screen prepare hits nothing (`resolve` returns `None`) and still answers each series' nearest datum through `resolve_full`. A host that picks a chart it never draws reads `resolve_full().nearest` instead. Code that matched on `GpuPickTicket`'s resolved types is unchanged; `PickResult` is new.

- **The typed data pick answers the nearest datum and the typed hit separately** ([#381](https://github.com/shim9610/figgy/issues/381), phase 4 of the picking redesign). `Renderer::pick_chart_data` (and `pick_chart_data_at`, `MonotonicChart::pick_data`) no longer runs an exact point query, and a datum no longer competes with a body, bar or cell by distance. Its new `GpuDataPickTicket::resolve_full` (with `resolve_full_blocking` and `try_resolve_full`) answers a `DataPickResult`: `point`, the registered chart's pick (`PickResult`: the ink hit and every series' nearest datum), `data`, the typed hit (bin, body, bar, cell, contour level, value label, DataLess element) exactly as before, and `picked`, the element selected: the nearest datum (as `PickedData::Point`) when the cursor hits drawn ink and the chart has a series with point data, the typed hit otherwise. `resolve` answers `picked`. On a violin with raw points a click on a point selects that point and a click on the body selects the nearest point, the body staying the typed hit; a violin without points, a bar chart or a heatmap selects as before. The registered chart's exact point pass (`pick_with_arcs` and its arc and ring inputs) is now test support for the exact kernels the streamed pick dispatches, and the browser's warm-up of a chart's exact keys (#363) is removed with its compile-queue pick entries and `tests/pick_warmup_browser.rs`. In the browser, `pick_point` reads a value label or DataLess element from the typed hit.
  - **Migration:** `pick_chart_data(...).resolve()` returns the selection above: where a point series is drawn, the nearest datum replaces a body, bar or fill hit that used to win by distance. Read `resolve_full().data` for the typed hit itself (a value label, a violin body, a bar). A fill under the cursor now selects the nearest datum: the area fill is not a typed hit.

- **The exact pick variant table is removed** ([#381](https://github.com/shim9610/figgy/issues/381), phase 3 of the picking redesign). With a registered chart's pick on the nearest-datum kernel, the table of every exact pick pipeline a chart could reach (`crates/renderer/tests/support/pick_variants.csv`), its static check (`ci/test_pick_variants.py`), its lib test and the `--pick-variants` mode of `ci/shader_compile.cjs` are gone; an exact module's WGSL change no longer fails `verify.py static`. The exact query stays for streamed displays, and its modules are measured with every other module in the shader capture. The raw-point jitter placement (`pick_category_jitter_px`) moves from `gpu_pick/marker.wgsl` into the shared fragment `gpu_pick/category_place.wgsl`, spliced by the exact marker modules and the nearest-datum module, which no longer splices the marker pick's fragments.

- **The ink mask names the series that drew each pixel** ([#381](https://github.com/shim9610/figgy/issues/381), [approved design](https://github.com/shim9610/figgy/issues/381#issuecomment-7059272495)). A panel's ink mask was `R8Unorm` coverage, so on a bar chart with a line over it a click on a bar selected the nearest line point. The mask is now `R32Uint`: each texel holds the slot of the topmost series that inked it, and 0 for no ink. The on-screen prepare draws each series on its own into the transient target with its existing pipelines, in the frame's order (every series' fill, then every series' body), and after each pass the resolve pass (`ink_mask.wgsl`, the only shader that changes) writes that series' slot where any channel is above 1/255, so later passes overwrite earlier ones and a marker over a later series' fill keeps the marker's series. A 3D panel keeps its depth from series to series. The data pipelines get no variants or branches, and the mask is still recorded only when the resident display's key changes. The pick takes the inked texel nearest to the cursor within `max_distance_px`; its owner decides (an exact tie goes to the active layer, then to the panel and series drawn later):
  - New `PickResult::owner: Option<InkOwner>` (`layer`, `source_id`, `series_id`).
  - `PickResult::hit` is the owner's nearest datum when the owner has point data (line, scatter, vector, ternary region, box plot points), and `None` for a body or fill owner (bars, bins, cells, boxes).
  - `DataPickResult::picked` is the owner's nearest datum for a point-datum owner and its typed hit for a body owner; with no ink in reach the typed hit answers as before (value labels and DataLess series are not in the masks). A body owner on a layer other than the active one selects its typed hit too: the group's other layers with body or fill series are encoded at submission and not run (`EncodedDataPick`), and the ticket submits the owner layer's alone while it resolves ([approved](https://github.com/shim9610/figgy/issues/381#issuecomment-7062589668)); no other layer's kernels run and no shader is added. With an overlay active, a click on a base-layer bar selects the bar.
  - Cost: 4 bytes per panel pixel instead of 1, and one panel pass and one resolve pass per series (one more of each for a series with a fill) when the mask is recorded, never per pick or hover. Neither is capped. On lavapipe with a 96×72 panel the first prepare took 391–401 ms for 300 series and 3.36–3.46 s for 5,000, against 333–361 ms and 1.10–1.35 s before (about 0.45 ms per series); 1 series is unchanged.
  - Tests: `tests/pick_owner.rs` (`a_bar_under_a_line_picks_the_bar_and_the_line_picks_its_point`, on one layer and with the line on an overlay layer, with the base layer and with the overlay active; `the_topmost_of_a_line_and_a_scatter_owns_the_ink`, in either order; `the_last_of_many_series_owns_the_ink`, 1, 300 and 5,000 series, printing the first prepare's time and the mask's bytes; all at 1x and 2x where they place by the display) and `the_resolve_pass_writes_any_slot_where_the_series_inked` (slots 70,001 and `u32::MAX - 1`).
  - **Migration:** a `PickResult { .. }` literal or exhaustive pattern names `owner`. A host that read `hit` as "the nearest datum whenever ink is hit" reads `owner` for the series that was hit; on a body series `hit` is now `None` and `pick_chart_data`'s `picked` is the body.
- **The ink mask records in batches of command buffers** ([#381](https://github.com/shim9610/figgy/issues/381)). The series-owner mask recorded every series' passes (a panel pass and a resolve pass each) into one command buffer, so its length grew with the series count: on macOS 15 / Metal (Apple Paravirtual device) the 5,000-series first prepare of `the_last_of_many_series_owns_the_ink` lost the device. The recording now submits a command buffer every 64 series passes (`INK_MASK_PASSES_PER_SUBMIT`), a batching parameter: every series is still recorded, whatever the count (rule 10). The test now draws every series once without a mask first (an export), so a plain draw that fails is told apart from the recording. On lavapipe with a 96×72 panel the 5,000-series first prepare took 2.39–2.63 s before and 2.62–2.85 s after (the export 1.25 s both times), the same within the runs' spread.

- **A pick right after releasing unused GPU memory hits** ([#381](https://github.com/shim9610/figgy/issues/381)). `release_unused_pool_memory` dropped every ink mask, and nothing marked the charts for another prepare, so the browser's `frame()` stayed clean and every pick missed until something else redrew. A live chart's mask is in use: the release now keeps the masks, which still go with their chart (`remove_chart`). Tests: `the_mask_lives_from_the_first_prepare_to_its_chart` (`pick_ink.rs`) and the release step of `raw_figgy_prewarm_is_idempotent_and_pick_reuses_it` (`gpu_pick_pipeline_browser.rs`), which fails without the fix.
- **A squeezed layered chart plans each series once** ([#381](https://github.com/shim9610/figgy/issues/381)). When a layered document has no data area at its size, `expand_for_render` draws its base panel alone with every series on it, and the nearest pick planned every series once per layer. Each layer is now planned only when it is drawn as a panel of its own, and the group's first layer as the panel that draws it. Registration and config edits refuse such a document and a display placement scales its margins with it, so the public entries do not reach this state; `a_squeezed_layered_chart_plans_each_series_once` (`overlay_layer_tests.rs`) writes it past them.

- **A drawn chart's first pick compiles nothing on the page's thread** ([#381](https://github.com/shim9610/figgy/issues/381), follow-up to [#363](https://github.com/shim9610/figgy/issues/363)). In a browser, a chart a screen frame draws now queues on the renderer's compile queue, ahead of the waiting draw compiles, what its first pick needs and the picker has not created: the picker's gate and reduce pipelines while picking is off, the nearest-datum kernel of the chart's projection (flat, or 3D for a 3D chart), and the typed data pick kernels of its series' families (`data_pick_kernels_of_chart`). It is scheduled once per config and series revision and shader set, so an edit that changes the needed set schedules what is new; the frames that follow create each pipeline in the picker's cache as its compile resolves, which stays the only store (no copy, no second compile; unused typed kernels still go only with `release_unused_pool_memory`). `enable_gpu_picking_async`, `compile_pick_pipelines_async` and `compile_data_pick_pipelines_async` wait for a scheduled compile instead of starting their own. These compiles stay out of the screen's counts, waits and failures. No exact variant is warmed, and a monotonic chart or a chart with a streamed series is not warmed (rule 8). Natively nothing changes. Tests: `a_drawn_charts_first_pick_compiles_each_pipeline_once` (`compile_queue_browser`, replacing the exact-pipeline test that phase 4 left stale) and `a_pick_compile_goes_first_and_stays_out_of_the_screen_counts` (`compile_schedule`).

- **A registered chart shown at a display scale draws its vectors at that scale** ([#381](https://github.com/shim9610/figgy/issues/381)). The on-screen prepare built every vector series' scratch (point vectors, grid vectors and streamline arrowheads) at scale 1 whatever the display scale, so a registered chart shown at 2x drew its arrows with 1x pixel sizes (a test scene inked 191 pixels where its 2x export inks 768). Each vector series is now built at the display scale its style was built at, as its pick already was; the screen and the export draw the same arrows at 1x and 2x (`point_vectors_draw_alike_on_screen_and_in_an_export`). Exports are unchanged.

- **Violin, box, range bar, category bar and value label picks compile much faster on SwiftShader** ([#363](https://github.com/shim9610/figgy/issues/363)). Their shared placement helpers (`box_slot`, `box_along`, `category_bar`, the range bar's ends, the violin's curve ends, the value label's radar spoke and member search) call the projection once inside short loops instead of inlining it per branch and per end. Calls and arguments are unchanged, so picks and drawn pixels are the same. With the full shader set the violin pick kernel fell from 53.1 s to 1.6 s and the value label kernel from 12.2 s to 4.0 s ([`ci/shader-compilation.md`](ci/shader-compilation.md#data-pick-kernel-compile-times-363)).

- **Releasing unused GPU memory also drops unused typed data pick kernels** ([#363](https://github.com/shim9610/figgy/issues/363)). `release_unused_pool_memory` (and its blocking form, which the web wrapper's `release_unused_gpu_memory` calls) drops each typed data pick kernel that no registered chart can dispatch, over every layer a pick can reach. Removing a chart frees nothing by itself, so the same or a similar chart registered again reuses its kernels without compiling; a live chart's are never dropped, and while any chart draws from a stream every kernel is kept.

- **Dependency links for range bars** ([#357](https://github.com/shim9610/figgy/issues/357), item 14 D). The bar module splices a new input fragment, `common/range_links.wgsl` (approved on #357), after `range_bars.wgsl`. A link series binds the group 3 of the range bar series it names, with a lane-table head (the count, and the width, head and inset in render pixels) followed by three entries per SSOT link (`from`, `to`, exit offset), written into the mapped buffer when the series is prepared, so a link always meets the bars as they are drawn and takes no pool column. Each link is routed on every draw in the web Gantt convention: out of the predecessor's edge facing the successor, a small inset from its start, across to the successor's centre line through one rounded corner, and into its start with an open chevron. When the successor starts first, the exit moves back, so a route never turns back through a bar. Links from one bar share their trunk. One quad per link covers the route by distance, and nothing per link is stored. Two new precise pipelines (`RangeLink`, `RangeLinkSelection`) and a pick kernel (`pick_range_links`) answer `PickedData::HistogramBin` for the link's own series and row. The picked highlight redraws the route wider in the selection colour: `data_render::ColumnBarSelectionLayer` gains `vertices: u32`, the vertices per instance (`CATEGORY_BAR_VERTICES` for a bar or box, `RANGE_LINK_VERTICES` for a link, `BAR_SELECTION_VERTICES` for a histogram bin); a `ColumnBarSelectionLayer { .. }` literal names it. Links draw on overlays and subplots and export to PNG at any scale and to SVG and PDF. A streamed source is refused. The `timeline` scene of `examples/range_bars.rs` draws its links with this series in place of `Arrow` elbows, and the `gantt` scene and `gallery-gantt.png` gain dependency links. Tests (`range_bars_render.rs`): `range_links_route_between_their_bars_and_keep_every_interaction` (routes, pick, highlight, `step_selection`, 1x and 2x, SVG, PDF, serde), `range_links_draw_on_overlays_and_subplots`, `dragged_link_exits_move_the_trunk_and_snap_back` (a registered chart edited in place, 1x and 2x, the pick at the moved trunk, the snap back to the default image, serde) and `three_thousand_links_draw_and_pick` (3749 links; `series_draw_info` reports a link past its bars as `truncated`); the `range links` row of `streamed_series_are_rejected_per_family`.

- **Calendar headers** ([#357](https://github.com/shim9610/figgy/issues/357), item 14 B). The tick-label emit places a timestamp axis' labels at the plan's label positions, so period labels and the host's relative or custom strings draw, hit, select and drag as the axis' tick-label element, in PNG at any scale and in SVG and PDF. No shader or new path changes. The `timeline` scene of `examples/range_bars.rs` uses the calendar header. Tests (`tests/calendar_axis.rs`): `the_month_header_centres_each_month_and_the_weeks_start_on_monday`, `period_labels_hit_select_and_drag_as_tick_labels`, `relative_and_custom_labels_follow_the_origin` (10 000 custom strings), `the_header_draws_at_1x_and_2x_and_round_trips`.

- **Row bands and contrast-ink labels for timelines** ([#357](https://github.com/shim9610/figgy/issues/357), item 14).
  - **Category bands.** The grid emitter draws `category_bands` as plot-wide rectangles under the grid lines, in the same sink, so PNG at any scale, SVG, PDF, subplots and the hit-free chrome all follow.
  - **Inside-or-beside placement.** The value label shader places `InsideOrBeside` labels with the bar rule (the same fit test as `Auto`), and the draw, the selection box and the pick share that placement.
  - **Contrast ink.** For a range bar series with contrast ink, the atlas is baked in white (alpha as coverage). `fs_value_label` paints each pixel in whichever ink has the higher WCAG contrast with what lies under it, computed on every draw from the bar's rect, `range_fill` and the progress split; nothing per label is stored. The value label uniform grows from 128 to 192 B: `data_render::ValueLabelParamsGpu` gains `ink_dark`, `ink_light`, `ink_back` and `ink_base` (`[f32; 4]`, zero when contrast ink is off), and a `ValueLabelParamsGpu { .. }` literal names them.
  - **Example.** `examples/range_bars.rs` gains a `timeline` scene: the default look with progress, `DiamondFilled` milestones, a today `ReferenceLine` and its dependency links.
  - Tests: `inside_or_beside_labels_take_contrast_ink_and_keep_every_interaction` (placement, per-pixel ink across a progress split, pick, outline and drag at 1x and 2x, SVG, PDF, serde round trip), `contrast_labels_draw_on_every_row` (3000 rows), `the_timeline_look_bands_every_other_row_under_the_bars` (1x, 2x, pick over a band, a subplot, serde), and the `category_bands` cases of the SSOT invalidation table.

- **Range bars coloured by row** ([#357](https://github.com/shim9610/figgy/issues/357), item 14). The range bar shader draws `RangeColor::ByRow`: a fourth colour mode (`RANGE_COLOR_ROW`) whose row colours fill the state style slots, written straight into the mapped slot buffer, and `range_fill` takes slot `row % count` on every draw. Picks, the picked highlight, `step_selection`, the legend swatch (the series colour), PNG at any scale and the SVG and PDF exports work as for the other colour modes. No other pixel changes. Test: `rows_take_their_colours_and_keep_every_interaction` (`range_bars_render.rs`); `overlays_and_subplots_draw_their_own_range_groups` and `three_thousand_rows_draw_pick_and_highlight` now colour by row.

- **Feynman labels drawn at the style's label scale.** The canvas, SVG and PDF sinks draw a `TextRef::ScaledRich` label at its scale times the export scale, so a Feynman series' `style.label_scale` (default `1.5`, see the model entry) applies on screen, in PNG export at any scale and in vector export. Diagrams without a style draw with the new, larger default look. Tests: `labels_draw_pick_drag_and_export_at_the_label_scale`, `a_document_with_a_label_scale_round_trips_and_draws_the_same` (`feynman_render.rs`).

- **Vector scales fit with the chart** ([#357](https://github.com/shim9610/figgy/issues/357)). New `Renderer::fit_vector_scales(&config, &mut series)`: every vector series with `VectorStyle::auto_scale` on and a `Pixels` scale gets the scale `fit_vector_scale` writes for the target `auto_scale_target_px` chooses from its arrow count (the `u` columns' registered length) and the config's data area, and turns `auto_scale` off: the first fit consumes the flag (see "One palette method on the SSOT, and one-time renderer fits" above; when this entry was first written the flag stayed on). It reads column statistics only, refuses streamed (`ColumnNotResident`) and unknown (`UnknownColumn`) columns before any write, and skips a field of zero vectors. `commit_auto_fit_all` (the browser `auto_fit_all`) runs it on the installed series and writes the result into the chart's series, so the SSOT states the drawn length; a host that fits with `fit_ranges` calls it with the fitted config. Tests: `fit_vector_scales_sizes_auto_scaled_arrows_to_their_spacing`, `the_installed_auto_fit_sizes_auto_scaled_arrows` (`tests/candidate_fit.rs`).

- **Unicode superscript and subscript characters always draw as styled base characters** ([#353](https://github.com/shim9610/figgy/issues/353)). A `RichSegment` whose `text` is a Unicode superscript or subscript character (`⁰`–`⁹`, `⁺`, `⁻`, `⁽`, `⁾`, `ⁿ`, `ᵗ`, `₀`–`₉`, `₊`, `₋`, `₍`, `₎`) now draws as its base character at the superscript or subscript position, the same pixels as a base-character segment with the `superscript` or `subscript` flag, whatever fonts are installed. Before, it drew the character from the font: the bundled faces have no U+207A or U+207B, so in the browser a Feynman label written `e⁻` or `μ⁺` as literal segments showed a .notdef box on the canvas and in PNG, and a native host drew whatever face it had installed. The mapping is the table the string conversions already used, now public as `text::unicode_script_char` (with `text::UnicodeScript`), applied where segments are measured, drawn and exported (canvas, label rasters, SVG, PDF and math formula leaves), so the pen after a mapped character sits where measurement ends it and selection boxes follow. A character in a segment that is already a script combines with its flags (a `⁻` in a superscript segment is raised once; superscript wins over subscript). In a TeX formula such a character is a script of an empty base, as `{}^-`. The stored segments and the serialized document are unchanged. Tests: `unicode_script_characters_draw_as_styled_base_characters`, `drawn_char_maps_every_unicode_script_character` (`text_render.rs`), `unicode_script_characters_in_a_formula_are_scripts` (`math_layout.rs`), `literal_unicode_charges_draw_as_superscript_signs` (`tests/feynman_render.rs`, PNG at 1x and 2x, SVG and PDF), `literal_unicode_charges_draw_without_the_notdef_box` (`crates/web/tests/feynman_browser.rs`, canvas and PNG).

- **One ray per pixel for radial material charts** ([#454](https://github.com/shim9610/figgy/issues/454)). A radial chart with a material, tilt, depth, bevel or shadow took its 2 × 2 samples at every pixel, each marching every slice, so on a software GPU every frame cost about as much as the first (on Chromium's SwiftShader, about 15 s at 1200 × 800 for a Ceramic donut, and an eleven-material donut lost the device). Each pixel now first measures every slice once, at its centre, on the plane of the slice's top face, and settles from one ray wherever that is exact: a pixel no slice can reach takes the background and its floor shadow, a pixel whose samples all land on one slice's flat top takes that one material evaluation, and a chart whose slices are flat tops (no depth, or level with no bevel) takes the analytic edges of the Flat path over those planes, each slice shaded once. Bevels, creases, tilted side walls and slices that may overlap keep the samples. Appearance only: in the gallery's material scenes, the Ceramic donut and the eleven materials, every chart with a bevel or a side wall draws the same bytes, and the flat-top charts change only within two pixels of an edge (a mean of at most 0.17 and a 99th percentile of at most 3 levels of 255); slice angles, radii, colours, ink, labels and picks are unchanged. No API or wire change. Test: `one_ray_material_pixels_stay_within_the_pinned_difference` (`radial.rs`).
- **Smooth Flat radial edges.** A Flat, level radial chart (pie, donut, sunburst) antialiased the pixels near a slice edge with a fixed 2 × 2 grid, so a slanted edge, an angular gap or a separator line stepped in quarters and showed 1 px stairs. Those pixels now take each slice's analytic coverage: the distance to its arcs and radial edges (after the gap, explode and rounded corners) and to its ink band (rim, separators, emphasis), in physical pixels, smoothed over its own `fwidth`. Touching slices and sunburst rings measure complementary distances, so no background shows through a shared edge. Charts with a 3D material, tilt, depth or shadow keep the supersampled path of #349. Appearance only: slice angles, radii, colours, ink, labels and picks are unchanged, and every pixel more than one pixel from an edge draws the same bytes; at edges the gallery sunburst, a donut and a pie move by a mean of at most about 0.2 and a 99th percentile of at most 3 levels of 255. No API or wire change. Tests: `analytic_flat_edges_stay_within_the_pinned_difference` and `a_slanted_flat_separator_has_a_smooth_monotonic_edge_profile` (`radial.rs`).
- **Faster radial shading** ([#349](https://github.com/shim9610/figgy/issues/349)). A 3D radial chart shaded every sector that became the nearest so far, in each of a pixel's four antialiasing samples, and took each sector's ray-march normal inside the march loop. It now shades only the nearest sector, takes the normal once after the march, and supersamples coverage only: each sample still finds the slice it hits (or the background) and that slice's outline at its own position, while the lit material is evaluated once per surface a pixel's samples hit (one slice, one normal), and the floor shadow once per pixel. Edges, slice geometry, labels, picks and the Flat fast path are unchanged, and Flat charts without a shadow draw the same bytes; a material chart's pixels move by a mean of at most about 0.2 and at most 14 levels of 255 inside a textured face. No API or wire change. Test: `shading_once_per_surface_stays_within_the_pinned_difference` (`radial.rs`).

- **`RendererDevice::request_async` and figgy-owned devices** ([#322](https://github.com/shim9610/figgy/issues/322)). New, additive: `RendererDevice::request_async(&adapter)` requests a device with figgy's descriptor (`gpu::request_device_async`) and bundles it as `RendererDevice::new` does, recording that figgy owns the device; the windowed and headless constructors build their bundles this way. In the browser, the drop of the last holder of such a bundle (a renderer, a radial renderer, a clone or a pending ticket) destroys the device after its submitted work (see the browser entry for the Chromium deadlock this avoids). Behavior change for browser hosts that keep the raw `wgpu::Device` of a windowed or headless renderer (`device()`) after dropping every figgy holder of it: keep a `renderer_device()` clone as long as the device is used. `RendererDevice::new` and `RendererDevice::blocking` bundles stay the host's and are never destroyed. Native drops are unchanged.

- **A typed data pick compiles only the kernels its chart dispatches** ([#327](https://github.com/shim9610/figgy/issues/327)). Enabling GPU picking (`enable_gpu_picking`, `enable_gpu_picking_async`, `prewarm_all` and the `Picking` preparation) created all 13 typed data pick kernels: histogram, field contour and cell, vector grid, category bar, box plot, range bar, violin, parallel, triangle mesh, value label and the two streamed-pick reducers. In a browser, the first pick of a small radar chart waited for every one of them; on SwiftShader that took minutes. The data pick bundle now holds only its layouts and placeholders. Each kernel is created by the first pick that dispatches it and kept by the renderer's picker (`DataPickKernels`, next to the exact point pipelines of [#299](https://github.com/shim9610/figgy/issues/299)); a pick of a kind whose kernel does not exist yet creates it, so a pick never fails for that reason. A radar or XY line pick creates none of them. New, browser only: `Renderer::compile_data_pick_pipelines_async` and `WindowedRenderer::compile_data_pick_pipelines_at` compile, through `createComputePipelineAsync`, only the kernels a typed pick of that chart at that position dispatches, then create them from the browser's cache; a streamed typed pick compiles its two reducers the same way. As with `compile_pick_pipelines_at`, a compile the browser rejects is left to the creation, which reports its error as before. `prewarm_all` and the `Picking` preparation no longer create the data kernels, matching the exact point pipelines. Native picks create the kernels they need when they run; a data pick returns the same results as before.
- **A browser renderer prepared a chart's first pick before it happened** ([#363](https://github.com/shim9610/figgy/issues/363); removed in [#381](https://github.com/shim9610/figgy/issues/381), whose nearest-datum pick has no exact keys to warm: "A drawn chart's first pick compiles nothing on the page's thread" above replaces it, and the rest of this entry describes the #363 step). On each screen frame, a chart whose config or series revision moved since it was last warmed schedules the exact pick pipelines its picks can need, and, while the picker is not enabled, the picker's gate and reduce pipelines, on the renderer's existing compile queue, ahead of the waiting render compiles. Only the chart's own keys compile, read from its stored config and series; the variant-table test checks they are exactly what the pick needs. A later frame creates each pipeline once its compile has resolved, in the caches the pick already uses: it enables the picker when gate and reduce are ready and creates each ready exact key, so the result survives the browser dropping its compile cache. `enable_gpu_picking_async` and `compile_pick_pipelines_at` wait for a scheduled compile and then create as before, so a pick is never slower and never depends on the warm-up having worked. These compiles stay out of `pipeline_status`, `series_ready`, `pipelines_ready` and `pipeline_failures`. When a chart admits the full shaders, a browser renderer with a compile queue no longer re-creates a ready picker synchronously: the next frame's warm-up enables it again once the full set's gate and reduce pipelines compile, and an enable before that waits for them. **Migration:** a wasm Rust host on such a renderer calls `enable_gpu_picking_async` before picking after a shader-set switch, as `FiggyChart` already does; a synchronous pick right after the switch reports `PickerDisabled`. No cache or lock is added; a native renderer is unchanged. In headless Chromium with SwiftShader, a radar chart picked right after its first frame went from about 10–13 s to about 7 s, and picked 8 s or 20 s later from about 15 s and 26 s to about 10–40 ms ([`ci/shader-compilation.md`](ci/shader-compilation.md#exact-pick-warm-up-363-removed-in-381)).
- **The first radar pick compiles its exact pipeline about 3.6 times faster on SwiftShader** ([#363](https://github.com/shim9610/figgy/issues/363)). The first pick of a radar chart waited for `pick_exact_candidates`, whose compile time on Chromium's SwiftShader grew with every inlined copy of the projection and validity helpers and with long short-circuit `&&` chains. Those helpers are now called once inside short loops over the corners, ends, quads or axes, and the validity tests use the non-short-circuit `&` / `|`, in the picker and in the shared `sample_valid`, `area_segment_drawn`, `area_corner_ndc`, `axis_baseline_ndc` and `stem_end_ndc` fragments. Calls and arguments are unchanged, so picks and drawn pixels are the same. Measured alone, the radar variant fell from 9.8 s to 2.7 s and the slowest measured variant (a dashed, styled line with a fill) from 231 s to 0.8 s; [`ci/shader-compilation.md`](ci/shader-compilation.md#exact-point-picker-compilation-363) has the table. No pipeline, module or cache is added and the exact pipelines stay lazy. The generated table of every exact pick pipeline a chart could reach, with its measured SwiftShader compile time and a budget, that this step added is removed in #381 with its static check and measuring mode ("The exact pick variant table is removed" above).

- **Candidate fits and style domain fits** ([#312](https://github.com/shim9610/figgy/issues/312)). `Renderer::fit_config(&config, &series, padding) -> Result<Config>` returns a candidate configuration with the ranges of every layer fitted as `fit_ranges` fits an installed chart, through the same code (`Chart::auto_fit_every_layer` now calls the shared pure fit), but with the padding given (finite, at least 0, else `FitPadding`) and without changing any chart. `Renderer::fit_y_axes_config` is the same fit with every X axis given back exactly as it came (`bottom_x`, `top_x`, each overlay's `x_axis`, in every subplot too); the Y axes, a 3D chart's z axis and parallel axes are fitted. A candidate whose overlays or subplots name a series that is not in `series` is refused (`LayerSeriesUnknown`), as are invalid overlays, subplots or line offsets, unregistered columns, streamed sources (`ColumnNotResident`, rule 8) and monotonic series. `Renderer::fit_point_size_domain(&mut series)` fits a scatter's `PointSizeMap` domain to its size column's cached statistics (`PointSizeMap::fit_domain`), and `Renderer::fit_vector_scale(&config, &mut series, target)` fits a vector series' scale so the longest vector the U/V columns' statistics allow draws `target` long (`VectorStyle::fit_scale`; a grid unions its columns, a point field drawn in 3D uses `fit_scale_3d`). Both change only that series' map or scale, read nothing back, and refuse an empty, non-finite or degenerate extent with the series unchanged.

- **Scoped candidate fits** ([#334](https://github.com/shim9610/figgy/issues/334)). `Renderer::fit_config_scoped(&config, &series, padding, &scope) -> Result<Config>` is `fit_config` for one layer's chosen axes: `FitScope { layer, axes: FitAxes { x, y, z }, linked, keep }` moves only the selected axes of `layer` (`z` is a 3D chart's `right_y`; on a parallel chart the parallel axes are `y`), and every other axis of every layer comes back exactly as given. A moved linked axis moves its link group. `LinkedFitData::Group` (the default) reads every series drawn against the group, as `fit_config` does; `LinkedFitData::Target` reads only the series drawn in the target's panel (the parent chart or one subplot, its overlays included), and the group still shares the range. `keep: &[FitAxisRef { layer, axis: FitAxis }]` holds axes: a target axis linked to a kept one is not moved, since a link group has one range. Statistics only, as `fit_config`: error bar ends, heatmap cell half-widths and arrow tips are not included (`begin_series_fit_extent` measures drawn extents). The refusals are `fit_config`'s, plus a scope layer or kept layer the candidate does not have (`InvalidConfig { field: "fit_scope", kind: FitScopeLayer }`). The candidate and every installed chart are untouched. `Chart::auto_fit_layer_union`, `auto_fit_parallel_axes` and `auto_fit_view_3d_z` now call shared filtered fits; their behaviour is unchanged.

- **Preview an annotation without a layer** ([#312](https://github.com/shim9610/figgy/issues/312)). `preview_annotation(item, space, scale, policy) -> Result<AnnotationPreview, AnnotationSkip>` places one `Annotation` the way the annotation raster places an item of a layer, measuring its text at `scale` with `policy`, and draws or registers nothing. `AnnotationPreview { geometry, bounds }` is the item's `AnnotationGeometry` and the union of everything the raster paints for it (the bounds its hit map entry gets once drawn); an item the raster would skip returns the `AnnotationSkip` it reports. The raster and the vector export now place each item through the same private function, so a preview cannot disagree with them. Test: `preview_matches_the_rasterized_item` (`annotation.rs`, 1x and 2x).

- **A readiness handle that does not borrow the renderer** ([#315](https://github.com/shim9610/figgy/issues/315)). New, additive: `Renderer::pipeline_readiness()` returns a `PipelineReadiness` that holds the renderer's background compile queue weakly (allocation identity: it keeps nothing alive). Its `series_ready()` and `pipelines_ready()` wait like `Renderer::series_ready()` / `pipelines_ready()` for the queue's current shader set, waking on each compile's ending and never holding the queue or a `RefCell` borrow across an await; its `status()` returns a `ReadinessStatus` (`screen`, `all`, `renderer_dropped`). Once the renderer is dropped (or stops compiling in the background) a pending or later wait ends with `ReadinessError::RendererDropped`; a failed compile is `ReadinessError::Failed(PipelineFailure)`. A renderer without background compiles (native, or one that compiles as it draws) gives a handle whose waits resolve at once. The renderer's own waits are unchanged.

- **Chunked resident column upload** ([#311](https://github.com/shim9610/figgy/issues/311)). `Renderer::begin_column_upload(id, len, encoding, expected_revision) -> ColumnUpload` creates one mapped staging buffer of the column's size, held to the device buffer limit and the memory budget (`FiggyError::Pool(AllocError::BudgetExceeded { .. })` and the other pool errors) and charged to the ledger while the upload is open. `ColumnUpload::write_range(start, StreamColumnSource)` writes one chunk through a `ColumnPairWriter` straight into the mapped range, so per-point data still enters only through a `ColumnSource` / `HiLoColumnSource` and the CPU keeps only the statistics; chunks arrive in index order, and an overlapping, gapped, empty, past-the-end or mistyped chunk is refused with the new `FiggyError::InvalidColumnUpload { id, reason }` without changing the upload. `Renderer::commit_column_upload(upload)` installs it as one failure-atomic upsert (`ColumnPool::begin_upsert_staged_column`, the upsert path with the staging step supplied), refusing an incomplete upload, a stale `expected_revision` (`column_revision`) or an upload begun on another renderer (`StaleStateToken`). A streamed or reserved id is refused at both ends. The pool type is `ColumnStaging` with `ColumnStagingError`. **Migration:** an exhaustive `match` on `FiggyError` adds an `InvalidColumnUpload` arm. Tests: `tests/column_upload_chunks.rs`.

- **Several chunked uploads and a chart's state in one commit** ([#334](https://github.com/shim9610/figgy/issues/334)). `Renderer::commit_column_uploads(chart_id, uploads: Vec<ColumnUpload>, state: Option<(Config, Vec<SeriesConfig>)>)` installs every upload and, when given, the chart's next config and series in one `begin_replace_chart_sources` transaction: the pool, the chart and the picker publish together, or nothing changes. Each upload is the new `BatchSource::Staged(&ColumnUpload)` source, whose already written staging buffer the batch copies into the candidate pool (no value is written again, and its staging is not charged twice against the budget). Every upload is checked at commit as `commit_column_upload` checks one, through the new public `Renderer::check_column_upload(&upload)`: another renderer's upload or a revision that is no longer the column's is `StaleStateToken`, an incomplete one `InvalidColumnUpload`, a streamed or reserved id refused (rule 8), so one stale column refuses every column. Without a state the chart keeps its config and series, which are validated against the candidate pool (a kept hexagonal series refuses coordinates that are no longer uniform). The number of uploads is not limited. A batch that holds a staged upload and is dropped before its commit leaves the upload installable; its staging is unmapped only once the batch can no longer fail, and `ColumnUpload::write_range` on an unmapped staging is refused (`ColumnStagingError::Unmapped`) instead of reaching the device. **Migration:** an exhaustive `match` on `BatchSource` adds a `Staged` arm. Tests: `tests/column_upload_chunks.rs` (`staged_columns_and_the_chart_state_commit_together`, `a_stale_revision_on_one_column_refuses_every_column`, `a_budget_below_the_peak_refuses_the_staged_columns_at_commit`, `a_dropped_transaction_changes_nothing_and_leaves_its_uploads_usable`, `a_state_that_does_not_hold_against_the_staged_columns_changes_nothing`, `without_a_state_the_kept_series_must_hold_against_the_new_columns`, `a_column_transaction_stages_any_number_of_columns`).

- **One transaction for columns, records, ragged columns, removals and a chart** ([#311](https://github.com/shim9610/figgy/issues/311)). New, additive: `Renderer::begin_replace_chart_sources(chart_id, uploads: &[(&str, BatchSource)], removals: &[&str], prepare_state) -> Result<ChartSourcesReplacement>` extends `begin_replace_chart_columns` to a runtime-length set of uploads, each a `BatchSource::Column(&dyn ColumnSource)`, `BatchSource::Record(RecordSource)` or `BatchSource::Ragged(RaggedSource)` inserted under its id or replacing what the id holds of the same kind, and a set of ids to remove (plain columns, records, ragged or triangle index columns). The pool side builds one complete candidate pool: survivors packed, then every upload, the record and ragged rules applied while their members are written (the checks, member ids and statistics are shared with `upsert_record` / `upsert_ragged`), single-lane columns staged compact and expanded on the GPU (#317). `prepare_state` fits from the candidate; the series are validated against it, the chart plan and the active picker prepared, and `ChartSourcesReplacement::commit` publishes everything at once. Every failure before the commit, a memory budget below the peak included (`AllocError::BudgetExceeded`, checked before any buffer is made), leaves the pool, the charts, the picker and the ledger's live bytes as they were. Streamed ids are refused in both lists (rule 8), as is removing an id another chart reads. Peak memory: the live slab, the uploads' staging and transient buffer, and a candidate slab of the live capacity (grown, under `GrowthPolicy::OnAllocFailure`, when the survivors and the uploads need more). `Renderer::require_shaders_for(&config)` admits the shader set a candidate config needs, as `set_chart_state` does when it stores one, so a host can call it before the transaction. **Behaviour change:** `begin_replace_chart_columns` keeps its signature and now runs on the same body, so (1) it grows the pool under `GrowthPolicy::OnAllocFailure` when the surviving and new columns do not fit the current capacity (before, such a batch failed with `AllocError::OutOfSpace`) and refuses a transaction whose peak exceeds the memory budget with `AllocError::BudgetExceeded` before any buffer is made (before, no budget check); and (2) it applies the same chart plan as `set_chart_state`: the active layer is normalized, subplot links are synced, and an element selection ends when the registration it was made in changes. Tests: `tests/column_upload_chunks.rs`.

- **Candidate streaming check** ([#311](https://github.com/shim9610/figgy/issues/311)). `Renderer::inspect_streaming_candidate(&config, &series)` applies the rules `inspect_streaming_capability(chart)` applies to a registered chart to a candidate, without reading renderer state; the chart check now calls it.

- **A radial export over another background, and a radial renderer on a Cartesian renderer's device** ([#313](https://github.com/shim9610/figgy/issues/313)).
  - `RadialRenderer::export_rgba_with_background` / `export_png_with_background` (native `export_rgba_with_background_blocking`) take a `RadialExportBackground`: `Document` (the chart's own, as `export_rgba`), `Transparent` (the slices, their shadows, labels and annotations over transparent pixels) or `Color(c)` with components in `0..=1` (else `RadialError::Invalid`). The override is the export's alone: the export binds a 112-byte copy of the frame's globals with the background replaced next to the frame's own sectors and label texture, so the chart, the frame `prepare` returns and the renderer's cache are unchanged. Test: `an_export_background_override_leaves_the_chart_and_its_frame_unchanged` (`tests/radial_render.rs`, 1x and 2x). (`RadialRenderer` was removed in [#512](https://github.com/shim9610/figgy/issues/512); see the #512 migration table.)
  - `Renderer::renderer_device()` returns the bundle a renderer was built from (device, queue, device-loss record, GPU ledger and budget), and `WindowedRenderer::instance()` / `adapter()` the handles its surface came from, so a `RadialRenderer` (or another surface) shares a Cartesian renderer's device and budget. Dropping either never destroys the device; a lost device fails both. Test: `a_radial_renderer_on_a_cartesian_renderers_device_shares_it` (`tests/radial_render.rs`). Since [#512](https://github.com/shim9610/figgy/issues/512) one `Renderer` draws both charts.

- **Single-lane columns upload at half the bytes** ([#317](https://github.com/shim9610/figgy/issues/317)). The pool still stores every value as an 8-byte `(hi, lo)` pair and no shader changes; only the resident upload is split. `ColumnSource` has a new provided method `lanes(&self) -> ColumnLanes` (new public enum `ColumnLanes { Single, Pair }`, also `renderer::ColumnLanes`), `Pair` by default. The built-in f32 sources (`[f32]`, `Vec<f32>`, `&[f32]`, `Column<f32>`, and the browser's f32 columns) return `Single`: their values are staged at 4 bytes each (the first lane only), copied into one transient storage buffer per upload, the upload's compact columns are placed as one contiguous run of the pool after its pair columns, and one compute pass (`column_expand.wgsl`) writes `(value, 0)` over each column's whole pool region, padding included, so the pool bytes equal a pair upload's. A ragged column's offsets and a triangle column's indices are index lanes and are always staged this way; f64 sources, `HiLoColumnSource` and the converted documents' sources stay pairs. Every resident upload site takes the path (`add_column`, `upsert_column`, `add_columns`, the batch upserts, records, ragged and triangle columns, each in one encoder and one submission as before); relayout, growth and defragmentation stage nothing, and streamed sources and streamed promotion stage pairs as before. A compact column's staging is half its padded region (10M f32 values: 40 MB instead of 80 MB of mapped staging and host-to-GPU transfer); the transient buffer holds the same half again on the GPU, with one bind group and one dispatch per run (split into windows only past one storage binding or one 2D grid, never per column, so a batch's host allocations do not grow with its compact columns), and is charged to the ledger as `ColumnPool` like staging. The expansion pipeline is created on the first compact upload and cached on the pool. A source that returns `Single` and writes a second lane whose bits are not zero fails its upload with `AllocError::AllocationFailed { resource: "column source", .. }` and leaves the pool as it was. A device without the compute the pass needs, or a column whose region exceeds one storage binding or one 2D dispatch grid, is staged as pairs: a fallback, not a limit. **Migration:** custom `ColumnSource` implementations keep working unchanged and upload as pairs; implement `lanes()` returning `ColumnLanes::Single` to stage an f32 source compact, provided `write_pairs` writes every value as `(value, 0)`.

- **The selection highlight draws a polar category label's ring** ([#309](https://github.com/shim9610/figgy/issues/309)). `decoration_render::draw_selection_box` strokes `SelectionBox::ring()` as a faint dashed circle (the selection colour at 55 % alpha, 4/3 px dashes); exports pass no selection and never draw it. A change in the number of polar category labels on the chart or any subplot drops the registry's stored selection `HitId`, as a layer change does.
- **A plain chart does not compile the cut remap, the probability scale or polar coordinates** ([#299](https://github.com/shim9610/figgy/issues/299)). The cut remap of a broken axis ([#200](https://github.com/shim9610/figgy/issues/200)), the probability scale ([#209](https://github.com/shim9610/figgy/issues/209)) and polar placement (with the polar half of the field grid's cell lookup, [#208](https://github.com/shim9610/figgy/issues/208)) were compiled into every data pipeline and were most of its compile time in a browser. Each is now its own shader fragment with a basic twin that declares the same functions without that code (`common/axis_cuts.wgsl`, `probability.wgsl`, `axis_scale.wgsl`, `polar.wgsl`, `field_polar.wgsl` and their `*_basic.wgsl` twins; `shader_assembly::SET_FRAGMENTS`), and every module that places data is assembled twice from one fragment list, full and basic (`shader_assembly::assembled_by_set!`, `AssembledBySet`, `ShaderSet`, `MODULES_BY_SET`, `module_by_set`). A renderer compiles the basic modules until it is first handed a chart with an axis break, a probability axis or polar coordinates on any layer (the base chart, an overlay, a subplot or a subplot's overlay), and the full modules from then on; `Renderer::shader_set()` reports which. Nothing else selects the full modules: logarithmic axes, ternary and 3D charts, step lines, value maps, draw styles, selection highlights and value labels are in both.
  - **One read of the transform per function.** A draw function that handed the whole `transform` uniform to several shared functions made the compiler build one copy of the 304-byte struct per call. Each such function now reads it once (`let tf = transform;`) and passes that, and the line stroke helpers take it as a parameter; the arithmetic is unchanged.
  - **Compile time.** One pipeline's asynchronous compile in Chromium on SwiftShader, replayed on a fresh device from the descriptors and modules each build issues, 15 runs, median in ms as 0.18.1 → before this change (every feature in every module) → the basic set now: histogram bars 89 → 274 → 81, category bars (not in 0.18.1) 483 → 253, line 100 → 276 → 141, heatmap 488 → 1030 → 471, error bars 32 → 80 → 42, scatter 84 → 129 → 71. The first three runs alone give 103 → 269 → 81, 508 → 223, 133 → 289 → 148, 544 → 1070 → 587, 32 → 85 → 44 and 79 → 131 → 93; a single run varies by a quarter on this machine. By step, on the same pipelines: leaving out the probability scale took a quarter to a half off every pipeline, the plain axis functions a further 10 to 20 % off the bar and heatmap pipelines, one read of the transform per function 10 to 25 % off bars, lines and scatter, the polar half of the field lookup 25 % off the heatmap, and polar placement 14 % off the line. The line pipeline stays above 0.18.1: what remains is spread over features added since (the step and arc pieces and their exact end points, the dash phase's arc arithmetic), none of which a chart-level choice can leave out. The hexagonal lattice lookup would take another 17 % off the heatmap, but it is chosen by a series, which the renderer does not know when it picks a set, so it stays in both. Prewarming every pipeline of a new renderer (`prewarm_all`) takes 68 to 71 s there, down from 126 s; the full set takes 345 to 386 s.
  - **The switch.** Registration, `set_chart_config`, `set_chart_state`, `prepare`, `prepare_registered`, the exports and the picks hand their charts to the renderer first, so the first chart with a break, a probability axis or polar coordinates replaces the target's pipeline set with an empty one of the full set, drops the contour label and arc scan pipelines and rebuilds the picker's bundles if picking was enabled; each pipeline is compiled again by the draw or pick that first needs it. The renderer stays on the full modules when the feature is removed: with no cut, no probability code and no polar flag in a transform they compute what the basic ones do, so a chart with none of the three draws the same picture through either set. The two sets are two shader programs, and a compiler may round an edge's coverage differently in each (DX12 and Metal measure up to one level, and more only in partly covered edge pixels; `tests/shader_set_scenes.rs`). A `PreparedFrame` prepared before the switch stays valid. A detached preparation (`begin_preparation`) begun before it is refused by `install_preparation` with `StaleStateToken`, as after a target change; the host begins another.
  - **Choosing the set.** New public API: `ShaderSet { Basic, Full }` (also `renderer::ShaderSet`), `Renderer::shader_set()`, and `Renderer::require_shader_set(ShaderSet)`, which makes the move early (upgrade only, idempotent, callable at any time). A host that needs the full set from the start builds the renderer on it, so no basic module is created or compiled: `RendererDevice::with_shader_set(ShaderSet::Full)` for the constructors that take a device bundle, and `Renderer::for_window_with_shader_set_async_observed(target, size, pool_capacity_bytes, set, observer)` for a window or canvas (it replaces 0.18.1's `for_window_minimal_async_observed`, which #341 removed: pass `ShaderSet::Basic`). Every existing constructor keeps its signature and starts on the basic set.
  - **The upgrade warms the full set.** In a browser, a renderer that started its render pipelines' asynchronous compiles when it was built starts the full set's the same way when it moves up, all at once, so a pipeline first drawn later is not compiled cold.
  - **Never the basic modules for such a chart.** Besides the switch, resolving a frame's items (frames and exports), the arc scan, the contour label anchors and both pick entries refuse a chart with an axis break, a probability axis or polar coordinates on basic shaders with an internal error, and the basic twins draw no sample of a probability axis and no sample or fragment of a polar chart. Streaming is not extended to any of the three: a break added to a streaming chart ends its stream and the restart is refused with `StreamedBreak`, as before.
  - **Unchanged API.** The `*_SHADER` constants, `shader_assembly::MODULES`, `module` and `vector::assemble` name the full assembly, as before; its fragment list now has `axis_cuts.wgsl`, `probability.wgsl`, `axis_scale.wgsl` and `polar.wgsl` before `projection.wgsl`, and `field_polar.wgsl` after `field_grid.wgsl`. The single-pipeline builders (`create_line_columnar_pipeline`, `create_vector_pipeline`, `create_arc_scan_pipelines`, `ContourLabelPipelines::new` and the others) compile the full module, since a host may draw any transform through them. New: the `*_SHADER_BY_SET` constants beside the public `*_SHADER` ones and `vector::assemble_by_set`. The browser prewarm contract (`shader_pipeline_contract.json`) stores each pipeline once, under the basic source, and is the same size.

- **Background compiles are throttled, and a frame leaves out a series that is not compiled** ([#299](https://github.com/shim9610/figgy/issues/299)). A renderer built by `for_window_with_shader_set_async_observed` keeps a compile queue (`browser_compile::CompileQueue`, its order in `compile_schedule`): the render pipelines of its shader set, issued through `createRenderPipelineAsync` at most `navigator.hardwareConcurrency` at a time (four when the browser reports none), a pipeline a screen frame needs moved ahead of every one not issued yet; an issued compile is never cancelled, and moving to the full set drops the basic compiles still waiting. Frame preparation of registered charts (`prepare_registered`, `WindowedRenderer::draw_registered`) leaves out a series whose pipelines are still waiting or compiling, and draws everything else; a resolved pipeline is then created from the device's compilation cache (measured at 0 to 1 ms in Chromium, against 190 to 530 ms cold). New: `Renderer::frame_complete()` (whether the last screen frame drew every series), `Renderer::compile_redraw_due()` (a compile has ended since a frame left a series out), `Renderer::pipeline_status()` (a `PipelineStatus` of `screen` and `all` `PipelineCounts` and `frame_complete`), `Renderer::pipeline_failures()` (each failed compile as a `PipelineFailure`: `label`, `kind`, `message`), the waits `Renderer::series_ready()` and `Renderer::pipelines_ready()` (each returns the first `PipelineFailure` as its error), and `Renderer::compile_progress()` / `Renderer::compiles_pending()` for a host loop. Every background compile ends in exactly one outcome (compiled, rejected, device lost, superseded by an upgrade, or cancelled when the renderer is dropped), and the waits wake on those endings, never by polling. A browser export compiles the pipelines the last screen frame needed for the export target (`Rgba16Float`) in the background through a second queue and awaits them before its synchronous preparation, so it no longer compiles them on the main thread. The compute passes a frame's preparation dispatches (the arc prefix scan, the ternary ring-start scan, the contour label anchors and the histogram envelope) are scheduled in the same queue through `createComputePipelineAsync` when a series first needs them, and the series waits for them like for its render pipelines (`browser_on_demand_compute_source`, `CompileQueue::schedule_compute`); an export waits for those the screen's queue scheduled. New: `Renderer::compile_pick_pipelines_async` and `WindowedRenderer::compile_pick_pipelines_at` (browser only) compile the pick pipelines a pick at a position needs through `createComputePipelineAsync` and then create them from the browser's cache (the exact pick variants when this step landed; since #381 the nearest-datum kernel of the chart's projection, with `compile_data_pick_pipelines_async` / `compile_data_pick_pipelines_at` for the typed data pick kernels, #327); the web picks call them before they submit. `prewarm_all`, detached preparations and the upgrade to the full set use the queue instead of issuing compiles of their own. Exports, host-owned `prepare` and the picks create what they need as before and are always complete. Native behaviour is unchanged.
- **Browser startup does not wait for pipeline compiles** ([#299](https://github.com/shim9610/figgy/issues/299)). `Renderer::for_window_with_shader_set_async_observed` (0.18.1's `for_window_minimal_async_observed`, which #341 removed) now awaits no pipeline compile in a browser: it creates the fullscreen textured pipeline directly, schedules every resident render pipeline in its background compile queue, and returns while the browser compiles them. Before, it awaited the Basic entries. **Migration:** in 0.18.1 `for_window_minimal_async_observed` returned after the Basic entries had compiled; it is now `for_window_with_shader_set_async_observed(t, s, p, ShaderSet::Basic, o)`. A browser host that relied on that wait compiles and installs `PreparationFeature::Basic` through `begin_preparation` before its first data frame, or awaits `prewarm_all`; a host that only draws needs no change, since a frame creates the pipelines it needs. A pipeline whose compile has resolved is created from the device's compilation cache by the draw that first needs it; one that has not is compiled by that creation, as before, so a frame is complete either way. `for_window_async` still awaits every compile, but issues the calls together and awaits them as a set instead of one await per pipeline; the `renderer.prewarm.async` stages keep their names, order and started/finished pairing. The compute prewarms are unchanged: one entry at a time. `prewarm_all` first compiles the groups that are not installed yet through the browser's asynchronous compiler, so on a minimally built renderer it reports `renderer.prewarm.async` stages too. The box plot, violin, value label and selected triangle mesh pipelines are now compiled with their own groups (`Bars`, `Fields`) by that compiler. Native behaviour is unchanged.


- **One-call range fit** ([#297](https://github.com/shim9610/figgy/issues/297)). `Renderer::fit_ranges(&mut chart, &series)` fits every axis the series use to their registered columns: the x and y axes of the base chart, of each overlay and of each subplot and its overlays, and a 3D chart's z axis. A chart starts at a `0..1` placeholder range, so this is the call for a first plot; the README quick start uses it. It runs the existing layer fit (`Chart::auto_fit_layer_union`) on every layer at `FIT_RANGES_PADDING` (5%), from the columns' cached statistics: nothing is read back, a linked axis fits its link group, a parallel chart fits each of its axes, and a ternary chart and a categorical axis are left as they are. A layer without series keeps its ranges and a fit that moves nothing does not mark the chart changed. A refused fit leaves the chart as it was: `UnknownColumn` for a column that is not registered, `ColumnNotResident` for a streamed source, `MonotonicMappingEdit` for a monotonic series. Error bar ends, heatmap cell half-widths and arrow tips are not in the column statistics; `begin_auto_fit_all` measures those on a registered chart. `Chart::auto_fit_layer_union` now skips an energy-level series and fits a Feynman series to its vertices, as `commit_auto_fit_all` does, where it used to fail with `UnknownColumn` for the empty column id.
- **Small API fixes before the release** ([#297](https://github.com/shim9610/figgy/issues/297)).
  - `Chart::with_colorbar_title` adds the default colour bar to a chart without one, where it used to do nothing.
  - `RadialRenderer::save_as_blocking(chart, size, options, path, format)` saves under any file name, as `Renderer::save_as_blocking` does; `SaveError::UnknownFormat` names the call. (`RadialRenderer` was removed in [#512](https://github.com/shim9610/figgy/issues/512); see the #512 migration table.)
  - Error texts say what to do next; the sets are unchanged. `FiggyError::UnknownColumn` names `add_column`, `AdapterUnavailable` names the driver and `WGPU_BACKEND`, `AllocError::DuplicateId` names `upsert_column` and `remove_column`.

- **Subplot text scales with its cell** ([#292](https://github.com/shim9610/figgy/issues/292)). The renderer draws every subplot panel from `Config::expand`, so a subplot's text is rasterized at its stored sizes times `Config::subplot_text_factor` on screen and in the PNG export at every scale, and written at the same sizes by the SVG and PDF exports; hit regions, selection outlines and drags of a subplot's title, legend, axes, tick labels and axis titles use the drawn sizes. `Chart::fit_layout` fits a subplot's bands to its drawn text. `Subplot::text_scale` moves the `raster` revision only; a resize of the cell or of the parent chart, which moves the `view` revision already, draws the subplot's text again at the new factor. `renderer::SubplotTextScale` is re-exported. `examples/subplots.rs` no longer shrinks the `cool-slate` theme's text by hand: `small_multiples` makes the document's own chart the whole 1200 × 800 figure, drawing only its background, with the four sensors as subplots half its size, which draw the theme's sizes at 0.79; `gallery-subplots.png` and its thumbnail are regenerated. See the model entry for the rule, the opt-out and what changes for existing documents.

- **Streamed histograms are removed** ([#284](https://github.com/shim9610/figgy/issues/284)). A histogram's columns are the host's bins, one row per bin, so they never need streaming. A histogram series in a streamed (nonresident) display is now refused with `FiggyError::InvalidSeriesConfig { kind: RuleKind::StreamedHistogram }`. The refusal is reported by `inspect_streaming_capability`, the browser's `streaming_capabilities()`, `begin_chart_stream_draw` and the stream export preflight, before anything is allocated. Resident histograms are unchanged: draw, subpixel envelope, pick, selection, fit and export. Streamed lines, scatter, error bars and heatmaps are unchanged. The streamed histogram reduction, its six GPU pipelines and its streamed pick and selection paths are gone, so `bar_envelope::Pipelines` builds two pipelines instead of six. **Migration:** register histogram edges and values as resident columns (`add_column`, `register_column_f32`), not as a streamed source.

- **Monotonic-x line series** ([#271](https://github.com/shim9610/figgy/issues/271)).
  - **A monotonic chart is its own registered chart** (`Renderer::register_monotonic_chart(config, series) -> MonotonicChartId`). Only that handle reaches it: the general chart calls take a `ChartId`, which a monotonic chart does not have, so no general call (config, state, view, display, hold, auto-fit, streaming) can move its x-to-pixel mapping. A monotonic line series lives only in a monotonic chart: `register_chart`, `set_chart_series`, `set_chart_state` and `begin_replace_chart_columns` refuse it at registration (`RuleKind::MonotonicGeneralChart`). A monotonic chart draws, picks and exports like any other chart.
  - `Renderer::monotonic_chart(id) -> MonotonicChart` lends the chart's calls. Four move the mapping, and each takes the source: `set_monotonic(group, &source, range)` (the full call; `MonotonicRange::X { min, max }` writes the x range, the only call that does, `MonotonicRange::Autoscale` fits x to `start ..= start + (len - 1) × interval` and each y axis the group draws on, padded by 5 %, to the values every monotonic series on it keeps), `append_monotonic(group, &new, MonotonicAppend { sliding })` (only the new samples; a slide writes the moved x range to the document), `resize(chart_area, plot_area, surface, &[MonotonicGroupRef])` (the chart area, the plot a plot-area resize proposes, the display surface; atomic: a refusal changes nothing, and a plot rect the margins cannot place is `RuleKind::NoFeasibleLayout`) and `fit_layout(&[MonotonicGroupRef])` (`layout::auto_layout` applied). Without a source a moved group needs, the resize and the fit are refused with `FiggyError::MonotonicSourceRequired { series_id, change }` before anything is written. The other calls need none: `edit_config`, `set_series`, `step_selection`, `set_selection`, `pick_data`, `pick`, `prepare_picking`, `remove`. Reads take `&Renderer`: `monotonic_config`, `monotonic_series`, `monotonic_needs_source`, `monotonic_kept_point`, `monotonic_selection`, `monotonic_display_config`, `monotonic_render_stamp`, `monotonic_series_draw_info`. `prepare_monotonic(&mut [MonotonicChartDrawItem])` and `WindowedRenderer::draw_monotonic` draw monotonic charts; `ExportSource::Monotonic { chart, monotonic: &[MonotonicGroupRef] }` exports one (`&[]` at the screen's mapping; at another scale each group is reduced again from its source for that export).
  - **The document editor** (`MonotonicChart::edit_config(|editor| ..)`, over a `model::monotonic::MonotonicConfig`): read access to the whole `Config`, and editors for the legend, titles, grid, annotations, selection, active layer, backgrounds, axes (`MonotonicAxis`: title, labels and their format, ticks, line, a y axis' range), overlays and subplots; `nudge` and `drag` for decoration drags; `assign` for a whole document. No setter writes the x range, x scale, breaks, direction or the chart or plot area, and an edit that would move them (`model::monotonic::same_mapping`) is refused with `RuleKind::MonotonicMappingEdit` and changes nothing.
  - The envelope draws as an ordinary line of 8 vertices per pixel column. It keeps a fixed 64 whole pixel columns beyond each edge of the plot at the scale it is drawn at, set when it is built: a stroke width is a plain style edit, and strokes up to about 120 device pixels wide draw their edges as the full line's after a zoom; a wider one may miss ink at the plot's edges.
  - Frames and picks never fail for a missing source; a series whose group was never supplied has no columns and draws nothing, and removing its envelope columns does not remove the series from the document. The core's refusals are `FiggyError::Monotonic { group, error }`; a group no series names is `FiggyError::UnknownMonotonicGroup`; writing or removing an envelope column is `FiggyError::ReservedColumnId`.
  - Interactions: picks on the drawn envelope report the logical index of a kept point, the picked highlight rings it, `step_selection` walks the kept points, the legend, decoration drags and a plot-area drag through the editor, a plot-area resize through `resize`, the annotation layer, PNG, SVG and PDF export at any scale, overlays and subplots. Streamed displays refuse the series (`StreamedMonotonic`, M5). `renderer::monotonic` re-exports the model's core; `MonotonicChartId`, `MonotonicChart`, `MonotonicChartDrawItem`, `MonotonicAppend`, `MonotonicSlices`, `MonotonicInterleaved`, `MonotonicSource`, `MonotonicSourceRef`, `MonotonicUpdate`, `MonotonicError`, `MappingChange` and `MonotonicLineSeries` are at the crate root; `renderer::renderer` holds `MonotonicGroupRef`, `MonotonicRange` and `MonotonicSourceNeed`.
  - **Migration:** exhaustive matches on `FiggyError` add `MonotonicSourceRequired`, `Monotonic` and `UnknownMonotonicGroup`; on `ExportSource`, `Monotonic`.

- **Overlay layers link or unlink X and Y** ([#283](https://github.com/shim9610/figgy/issues/283)). An overlay panel scales by and draws the axes its links choose (see the model entry), and every interaction follows: picks, highlights, `step_selection`, decoration drags, PNG at 1x and 2x, SVG and PDF, overlays of subplots and the SSOT revisions.
  - `Chart::set_overlay_x_range`, `auto_fit_overlay_x_extent` and `auto_fit_overlay_x_union` mirror the Y functions; `set_overlay_y_range` and the Y fits on a linked-Y overlay set the parent's Y axes, and the X functions on a linked overlay set the parent's X axes. `auto_fit_layer_extent` / `auto_fit_layer_union` on an overlay layer fit its own X axis too while `link_x` is off.
  - `ChartViewState::overlay_x` carries each overlay's own X range, one entry per overlay like `overlay_y`. **Migration:** a literal `ChartViewState` adds `overlay_x`.
  - `WarningAxis::OverlayX(index)` and `SubplotAxis::OverlayX(index)` tag the warnings of an overlay's own X axis.
  - Changing the active overlay's links clears the element selection, as a layer change does.
  - A monotonic group on an overlay with its own X axis is reduced at that axis: its full call, append and Autoscale move only that axis and need only its own source, so two groups on different clocks zoom and slide independently.
  - `Chart::with_overlay_xy(x_axis, y_axis, series)` adds an overlay with both axes of its own.
- **Exports blend in half floats** ([#271](https://github.com/shim9610/figgy/issues/271)). Every export now blends (PNG from a resident or a streamed chart, SVG and PDF from a resident one) in half floats (`Rgba16Float`) and is rounded to straight-alpha RGBA8 once, at readback; in 0.18 every blend was rounded to 8 bits. The PNG export and a vector file's data image (the data alone, placed over the grid) drifted apart by up to about 3/255 where many antialiased strokes stack, as on a dense line or a monotonic envelope; they now agree within about 1.3/255. A streamed and a resident export stay byte-identical. Exported pixels move by up to 2/255 where partial-alpha fragments stack; on-screen frames are unchanged.
- **A line segment between two equal points draws nothing on every backend** ([#271](https://github.com/shim9610/figgy/issues/271)). On Metal, a repeated sample, or a step riser between equal values, could draw a stroke-wide square cap, because two projections of the same point can land an ulp apart there. Such a segment now has exactly zero length on every backend, in every draw style and in line picks. Ternary and 3D lines keep the previous 1e-6 px tolerance.

- **`prepare` redraws a stale raster itself; the chart holds its selection** ([#265](https://github.com/shim9610/figgy/issues/265)). Breaking.
  - `ChartDrawItem` is now `{ view: &mut ChartView, chart: &Chart, series }` (was `view: &ChartView, chart_config: &Config`), and `RegisteredChartDrawItem.view` is `&mut ChartView`. `Renderer::prepare`, `prepare_registered`, `paint`, and `WindowedRenderer::draw`, `draw_registered`, `first_frame_ready(_blocking)` and `warm_up(_blocking)` take `&mut [..]`.
  - `prepare` redraws a view's text and axis raster first when it is stale: its chart was edited, or its panel rect, scale or fonts changed since it was drawn. An unchanged view is left alone.
  - `Chart::select(Option<&str>)` / `Chart::selected()` hold the element the raster draws selected, by element id. `prepare_registered` draws a registered chart's stored selection (`set_chart_selection`) at its display placement.
  - `refresh_axis*` stay for a host that draws the raster itself; a refresh of the chart as `prepare` would draw it is not repeated.
  - A failed `prepare_registered` (an unknown chart) redraws no view.
  - A view made with `create_chart_view` and drawn by `prepare_registered` is not redrawn on its first frame when the stored chart matches, and a registered chart's annotation edit redraws only the annotation layer. A view with fewer overlay layers than the stored chart grows on the next prepare instead of failing with `StaleStateToken`.
  - **Migration:** build the item with `view: &mut view, chart: &chart` (wrap a bare `Config` in `Chart::new`), pass `&mut [..]`, set the selection with `chart.select(..)` instead of `refresh_axis_with_selection`, and drop the host's dirty-flag `refresh_axis` branch.

- **Chart placement, overlays, swatches, a headless radial renderer and a PNG save** ([#265](https://github.com/shim9610/figgy/issues/265)). With the `helpers` feature: `Chart::placed(x, y, width, height)` and `with_area(..)` (resize a chart built from a document), `set_area(..)` (move an existing chart's area in place, as on a window resize), `with_overlay(y_axis, &series_ids)`, `with_legend_swatch(label, color)` for a legend entry that is not a series, `RadialRenderer::headless` / `headless_blocking`, and `RasterImage::save_png(path)` for a host that checks pixels before writing them. (`RadialRenderer` was removed in [#512](https://github.com/shim9610/figgy/issues/512); see the #512 migration table.)

- **The examples use the helpers and the built-in themes** ([#265](https://github.com/shim9610/figgy/issues/265), [#291](https://github.com/shim9610/figgy/issues/291)). The headless examples make their renderer with `Renderer::headless_blocking`, pass plain `Vec`s to `add_column`, build series with the `SeriesConfig` constructors and modifiers, take legends from their series (`with_legend_from`) and save with `save_blocking` where they need no image check. The quick start (`examples/line.rs` and the README) is 30 lines. `winit_simple` and `constellation_lab` leave the raster redraw to `prepare` and set the selection on the chart.
  - Every gallery example takes its look from a theme family (`ThemeFamily::theme(kind)`, `ThemeFamily::radial()`) or from a custom theme built in its support code (`examples/support/looks.rs`: `editorial`, `milkyway`, `constellation`, `revenue`, `deep_space`, `topographic`, `ocean`, `warm_terrain`, `warm_diverging` and the radial `sunburst`) and applies it with `Chart::apply_custom_theme` (`support/gallery.rs`: `themed`); `GALLERY.md` and the gallery pages name the theme of each image. An example edits a copy where its image needs it (a palette order, a fill opacity, a text size). `examples/line.rs` uses `Theme::default()` with a blue, heavier line.
  - Gallery images whose pixels changed, because the values a scene once set by hand are now one value per theme: `gallery-broken-axes.png` (0.87 % of its pixels), `gallery-twin-axes.png` (1.26 %), `gallery-colormap.png` (4.46 %), `gallery-shapes.png` (2.80 %), `gallery-probability.png` (3.98 %), `gallery-thermostat.png` (0.75 %), the frames of `gallery-wave.gif` and `gallery-orbit.gif` (under 1 %), `gallery-stem.png` (0.06 %), `gallery-ternary.png` (0.20 %), `gallery-contours.png` (0.03 %), `gallery-sunburst.png` (8.17 %: the outer rings take the sunburst look's `child_tint` steps of their group colour in place of hand-picked colours) and the `polar_plot` cases 02 to 04 (under 1 %; case 02 is `gallery-polar-compass.png`). `gallery-rose.png` changes by 1.7 %: the palest bar of the polar `warm-paper` member is darker (`rgb(247, 196, 112)`, was `rgb(253, 212, 140)`) so that it reaches a contrast of 1.5 against the paper. Those images and their thumbnails are regenerated; every other image is the same picture.

- **Chart themes** ([#265](https://github.com/shim9610/figgy/issues/265), [#291](https://github.com/shim9610/figgy/issues/291)). With the `helpers` feature: `renderer::theme` re-exports the model's themes, and `Chart::apply_custom_theme_to(&theme, &mut series, ThemeScope) -> Result<(), ThemeError>` (named so since [#295](https://github.com/shim9610/figgy/issues/295)) applies one to the chart and its series and refits the layout to the new text sizes. It refuses, changing nothing, a theme of another kind than a chart in scope (`ThemeError::WrongKind`) and a theme whose draw style cannot draw a series in scope (`ThemeError::UnsupportedDrawStyle`, by `draw_style_supports`); `renderer::helpers::check_theme_draw_style(&theme, &config, &series, scope)` is that second check for a host that applies a theme to a bare `Config`. `tests/theme_matrix.rs` checks the themed scenes (see #295 below).

- **Themes by family name** ([#295](https://github.com/shim9610/figgy/issues/295)). `Chart::apply_theme(name, &mut series)` takes a theme family (`gallery`, `cool-slate`, `midnight`, `warm-paper`) and themes the whole document, each chart, the base chart and every subplot, in the family's member for its own kind (`Theme::apply_named`), so a chart whose subplots mix kinds is themed in one call. `Chart::apply_theme_to(name, &mut series, ThemeScope)` takes a scope. Both refuse a name that is not a family (`ThemeError::UnknownName`) and a scope past the subplots (`ThemeError::SubplotIndex`), changing nothing. `Chart::theme_names()` is `ThemeFamily::NAMES`, `Chart::chart_kind(&series)` the base chart's kind, and `Chart::theme(name, &series)` and `Chart::subplot_theme(index, name, &series)` the member the base chart or a subplot takes, to edit as a custom theme. `Chart::apply_custom_theme(&theme, &mut series)` applies a custom theme to the charts of its kind and leaves the others (`Theme::apply_to_its_kind`); `Chart::apply_custom_theme_to(&theme, &mut series, ThemeScope)` applies it to a scope, every chart of which must be of its kind. Both also refuse a draw style that cannot draw a series in scope (`ThemeError::UnsupportedDrawStyle`). `Chart::subplot_text_scale(i)`, `set_subplot_text_scale(i, mode)` and `subplot_text_factor(i)` read and set a subplot's text mode ([#292](https://github.com/shim9610/figgy/issues/292)) under the browser's names. The two getters return `Option` (`None` for an index past the subplots); only the setter returns a `SubplotIndexError` for one. The examples build the looks they used before as custom themes, so the gallery images do not change. `tests/theme_matrix.rs` applies every family by name to every playground scene, and the documented look and the example looks as custom themes to the scenes of their kind, at 1x and 2x: the themed document validates, serializes unchanged once saved, exports, draws its data and is not drawn as the theme before it; the subplot scene's cells each take their own kind's member, a second application changes nothing, and every family member is held to the contrast floors (4.5 for text, 1.5 for a series colour).

- **Radial inside labels stand off a light slice under a light label colour** ([#291](https://github.com/shim9610/figgy/issues/291)). An inside label without a colour of its own takes white on a dark slice and the chart's `label_color` on a light one. When `label_color` is itself light (a chart on a dark background, as the `midnight` radial member styles it), a light slice now takes black, where the label was drawn pale on pale. Charts with a dark `label_color` draw as before.

- **Math in the text wrappers** ([#272](https://github.com/shim9610/figgy/issues/272)). Breaking. `Chart::with_title`, `with_x_title`, `with_y_title`, `with_legend_entry`, and with the `helpers` feature `with_colorbar_title` and `with_legend_swatch`, read their text through `text::rich_segments_from_label`: `with_y_title(r"$\sin(2\pi f t)$")` draws a formula, and a title's band and `fit_layout` measure it as drawn. `with_legend_from` carries each series' label as it is, math included. The examples that built TeX segments by hand (`line`, `error_bars`, `area_step`, `vector_field`) use the wrappers. **Migration:** a `$` in a string passed to these wrappers (and to `SeriesConfig::label`, `Annotation::text`, `AxisOptions::overlay_y`, `RadialChart::with_title` and the browser text setters) now opens math; write `\$` (in Rust, `r"Price (\$)"` or `"Price (\\$)"`) for a dollar sign. A lone `$` with no closing one still shows as written, since its TeX does not parse. Text set on the document directly (`RichText::plain`, a JSON `RichText`) is unchanged.

- **Axis units** ([#273](https://github.com/shim9610/figgy/issues/273)). The renderer draws, hits, selects, lays out and exports the tick labels of an axis with a `unit` in its shown units (see the model entry); the data and the picks stay in data units. `Chart::set_x_range`, `set_y_range`, the `auto_fit_*` family and a view state choose `major_spacing` for the shown range of an axis with a unit. A contour label still prints its level in data units. A unit edit redraws the axes only. The renderer formats no cursor or hover readout of an axis value; the playground's hover readout prints the shown values, and its Chart section has a scale and offset per axis pair. With the `helpers` feature, `Chart::with_x_unit(scale, offset)` and `with_y_unit(scale, offset)` set the unit of `bottom_x` / `left_y` (the paired `top_x` / `right_y` keep theirs, as with `with_label_format`) and choose the spacing for the shown range as the range setters do; a unit the axis refuses is stored, and `Config::validate_chart` reports it. The scene catalogue gains the `AxisUnits` scene (counts printed as volts, samples as milliseconds, an overlay's kelvin as °C).

- **Tick label clearance** ([#272](https://github.com/shim9610/figgy/issues/272)). The renderer draws, hits, selects and lays out the tick labels the model keeps at axis corners and break marks (see the model entry). With the `helpers` feature, `Chart::with_label_clearance(LabelClearanceMode)` sets `label_style.clearance` on every axis (`bottom_x`, `top_x`, `left_y`, `right_y`, which is a 3D chart's z axis). A clearance edit redraws the axes only. The playground's Chart section has "keep X labels" and "keep Y labels".

- **Radar value labels stay next to their vertices** ([#272](https://github.com/shim9610/figgy/issues/272)). A radar value label sits outside its vertex along the spoke, `max(4, 0.25 em)` past the marker (was 9 px from the vertex), and still flips inward at the outer ring or the data area's edge. Only labels that would touch move, and only next to their own vertex: of two labelled series on one spoke, the larger value's label stays outside and the smaller value's goes inside its own vertex; equal or nearly equal values that would still touch split to the two sides of the spoke at the vertices' radius; a label that would touch the ring labels goes inside or beside its vertex. More series on a spoke, any number of them, are placed the same way from the outermost vertex inward. Drawing, picking and the selection box agree.

- **Chart conveniences** ([#265](https://github.com/shim9610/figgy/issues/265)). With the `helpers` feature: `Chart::sized(width, height)` (the documented default look with that chart area), `with_legend_from(&series)` (one entry per labelled series, its symbol from the series through `legend::series_symbol_segments`, so a colour is written once) and `fit_layout()` (`layout::auto_layout` with the chart's own font measure).

- **A headless renderer in one call and one save call by format** ([#265](https://github.com/shim9610/figgy/issues/265)). With the `helpers` feature: `Renderer::headless(HeadlessOptions)` (async, browser too), `Renderer::headless_blocking()` and `headless_blocking_with(options)` (native) make the instance, adapter and device (honouring `WGPU_BACKEND`) and an `Rgba8Unorm` renderer. `ExportFormat { Png, Svg, Pdf }` with `from_path` and `extension`; `Renderer::export_bytes` / `export_bytes_blocking`, `save_blocking` (format from the extension) and `save_as_blocking`, and the same on `RadialRenderer`. A save fails with `SaveError` (`Export`, `Radial`, `UnknownFormat`, `Write`). (`RadialRenderer` was removed in [#512](https://github.com/shim9610/figgy/issues/512); see the #512 migration table; the radial saves now fail with `FiggyError` and `SaveError::Radial` is gone.) `renderer::helpers` re-exports the model's helpers and holds these, with the host `Default` for `ExportOptions` and `ExportScope`.

- **`Vec`s and slices upload as they are** ([#265](https://github.com/shim9610/figgy/issues/265)). `ColumnSource` is implemented for `[T]`, `&[T]` and `Vec<T>` with `T` = `f64`, `f32`, `u32` and `Option<f64>`, and `HiLoColumnSource` for the `f64`, `f32` and `Option<f64>` ones, so `add_column("x", &xs)` takes the host's vector without a `Column` wrapper. Arrays are not implementors: pass a slice (`&xs[..]`).

- **The renderer's `helpers` feature** ([#266](https://github.com/shim9610/figgy/issues/266)).
  - The renderer forwards its own `helpers` feature, on by default, to the model.
  - `impl Default` for `ExportOptions` (`document(1.0)`) and `ExportScope` (`Document`) sit behind `helpers`; `ExportOptions::panel` and `document` work without it.
  - `renderer::default` and the new `renderer::helpers` re-export the model's helpers and exist only with the feature.
  - **Migration:** a build with `default-features = false` adds `features = ["helpers"]` to keep `Default` on the model types, `renderer::default` and `ExportOptions::default()`.

- **Wavelength labels and corner notes** ([#258](https://github.com/shim9610/figgy/issues/258)).
  The energy-level raster and the SVG and PDF export draw the labels
  `wavelength_labels` writes, through the same placement as host labels.
  The annotation layer places a text block by its `align`. `NoteAlign` and
  `WavelengthLabels` are re-exported. The NIST examples and the
  energy-level scenes label their lines from `wavelength` to one decimal
  and show the unit once, in a corner note.

- **Gallery findings** ([#259](https://github.com/shim9610/figgy/issues/259)).
  - A 3D floor contour (a heatmap's or a mesh's) is `line_width` wide on
    screen whichever way it runs. It was measured in floor-plane pixels, so
    the strokes running across the view thinned out and broke up below
    about 2 px.
  - A colourbar title that the band's centre would lay over the tick labels
    sits a third of the label font past them instead, as far as its band
    reaches; `auto_layout` places it from the same base.
  - A hexagonal grid takes the nearest centre in the lattice's own metric,
    so a lattice stretched along one axis draws stretched hexagons rather
    than slabs. A lattice regular in data units draws the same cells.
  - The default `AxisBreaks::gap_px` is 8 px.
  - `PolarOptions.hide_first_radius_label` (default `false`, omitted from
    JSON) skips the innermost radius ring's label, as on a wind rose's calm
    circle.

- **Typed validation reasons** ([#215](https://github.com/shim9610/figgy/issues/215)).
  `FiggyError::InvalidConfig { field, kind }` and
  `FiggyError::InvalidSeriesConfig { series_id, kind }` carry the model's
  `RuleKind` (re-exported as `renderer::RuleKind`) in place of
  `reason: &'static str` and `reason: String`; the renderer's own rules
  (registered columns and their lengths, records, ragged and triangle
  columns, streamed sources, GPU index spaces, colourbars, line fills, the
  radial chart) are variants of the same enum, so a host matches one type.
  `RadialError::Invalid` carries a `RuleKind`. Every message reads as
  before, byte for byte. Migration:
  replace `InvalidSeriesConfig { reason, .. }` with
  `InvalidSeriesConfig { kind, .. }` and compare `kind` with a variant (or
  call `kind.to_string()` for the text); code that built these errors builds
  them from a `RuleKind`.

- **Feynman diagrams are picked and dragged** ([#234](https://github.com/shim9610/figgy/issues/234)).
  A typed data pick answers for a Feynman series on the CPU over the drawn
  placement: `PickedData::FeynmanVertex`, `FeynmanPropagator` and
  `FeynmanLabel` (and `to_ref` into the `PickedDataRef` variants). The
  picked part is drawn in the series' picked style.
  `Renderer::drag_feynman(chart, series_id, FeynmanHit, dx, dy)` moves a
  vertex (the first drag commits the layout) or bends a propagator in the
  series' panel space; a label moves in logical pixels through
  `FeynmanSeries::drag_label`, the value-label drag, and the panel drag
  refuses it. Migration: an exhaustive match on `PickedData` adds the three
  arms.
- **Feynman diagrams are drawn** ([#234](https://github.com/shim9610/figgy/issues/234)).
  A `DataRenderType::Feynman` series is drawn on the CPU, as an
  energy-level series is, at the layout's positions until they are committed, and is
  written as vector parts in SVG and PDF. `Renderer::place_feynman_vertices(chart,
  series_id)` commits the layout into the registered series, which the host
  reads back through `chart_series`. `auto_fit_all` fits the diagram's
  vertices, and also runs on a chart with an energy-level series. A
  5,000-rung ladder (10,004 vertices, 15,002
  propagators) lays out in about 0.5 s and draws at 1x in about 0.8 s in
  the debug test profile.
- **DataLess series are vector content in SVG and PDF** ([#234](https://github.com/shim9610/figgy/issues/234)).
  An energy-level series is written as vector parts (levels, limits,
  transitions, arrowheads, labels and the picked row), clipped to each data
  piece of its panel, instead of inside the data image. It keeps its place
  in the drawing order, between the panel's other data and its value
  labels, so the data of a panel group with a DataLess series is written
  as one image per run of other series between DataLess series, and a run
  with nothing in it writes no image. The PNG export is unchanged. Migration: the SVG
  and PDF of a document with an energy-level series hold vector parts where
  they held its pixels; a reader of the file that expected one data image
  per panel group finds one per run.
- **Triangle index columns** ([#210](https://github.com/shim9610/figgy/issues/210)).
  A fourth kind of column, for triangle mesh series:
  `Renderer::upsert_triangles(id, &TriangleSource { indices })` and
  `remove_triangles(id)` (also on `ColumnPool`, with `triangles(id)` and
  `triangle_stats(id)`), three vertex indices per triangle, exact up to
  `u32::MAX`. The upload rejects an empty column, a length that is not a
  multiple of 3, an index that is not an integer in `0..=u32::MAX` and
  indices written out of order before anything is stored, and records
  `TriangleStats { triangles, min_index, max_index }`. The id shares one id
  space with columns, records and ragged columns. Triangle columns are
  GPU-resident only: a streamed id is refused both ways.
  `Column<u32>` implements `ColumnSource`, exactly for every value. The streaming refusal for composite ids now reads
  "streaming is not extended to records, ragged and triangle columns".

- **Triangle mesh series: the flat draw** ([#210](https://github.com/shim9610/figgy/issues/210)).
  A `TriMesh` series draws its fill and its contours on a flat chart with
  the colour map and contour levels of a field series (heatmap pixels are
  unchanged). Registration
  checks the triangle column, the value column, the colourbar, the contour
  level count and that every index names a vertex; the fit covers the
  vertex columns; `series_draw_info` counts the triangles and reports a
  column shortened after registration. A streamed display refuses the kind
  ("triangle mesh series require GPU-resident columns; streamed sources are
  not supported"). The model's `TriMesh` series kind and `MeshTriangle` selection are
  re-exported (`renderer::tri_mesh`); `PickedData::MeshTriangle { source_id,
  series_id, triangle_index, vertex_index, distance_px }` is the pick result,
  `to_ref` dropping the hover-only `vertex_index`. Migration: an
  exhaustive `match` on `PickedData` adds `MeshTriangle { .. }`.

- **Triangle mesh series: picking and the picked highlight** ([#210](https://github.com/shim9610/figgy/issues/210)).
  The typed data pick answers a mesh's triangles: `PickedData::MeshTriangle` with the
  triangle and its vertex nearest the cursor, at distance 0 inside the
  triangle and within one output pixel of its edge, only where the fill
  paints, the later triangle on overlap. A contour stroke within the pick
  distance answers first as `PickedData::ContourLevel` with the triangle in
  `x_index`. The picked triangle is outlined inside its edges at
  `outline_width_px`, and a picked level redrawn `contour_width_extra_px`
  wider; `ColumnFieldSelectionLayer` gains `vertices` and `instances` for it. A
  million triangles pick in about 50 ms on lavapipe.
  Migration: code that builds a `ColumnFieldSelectionLayer` sets `vertices:
  FIELD_VERTICES, instances: 0..1` for a field.

- **Triangle mesh series: the 3D surface (trisurf)** ([#210](https://github.com/shim9610/figgy/issues/210)).
  On a 3D chart (`Coordinates::View3d`) a `TriMesh` series draws as a
  surface over its triangles, each vertex placed by `x_column`, `y_column`
  and the series' `z_column` through the camera, coloured by its values as
  the flat fill is, with `TriMeshSeries.surface` as the look and the
  triangle's own normal for a lit material; its contours draw on the box
  floor. The grid surface's pixels are unchanged, and a new height upload
  redraws the surface. A pick on the surface answers
  `PickedData::MeshTriangle`, one on a floor contour `ContourLevel {
  x_index: triangle, y_index: 0 }`; the picked triangle is outlined and
  brightened over anything in front of it. Registration checks the height
  column and counts it in the vertex count, `series_draw_info` too, and
  `auto_fit_view_3d_z` spans it. `ColumnSurfaceLayer` carries
  `vertices` and `instances` (a grid's `SURFACE_QUAD_VERTICES` and quads, a
  mesh's `TRI_MESH_VERTICES` and triangles); `SurfacePass::label` and
  `create_surface_pipeline` take the `SurfaceInput`; `TargetPipelines`
  gains `tri_surface`. Any number of triangles is drawn. Migration: code
  that built a `ColumnSurfaceLayer` sets `vertices: SURFACE_QUAD_VERTICES`
  and renames `quads` to `instances`.

- **Triangle mesh scenes and guide** ([#210](https://github.com/shim9610/figgy/issues/210)).
  The playground scenes `SceneKind::TriMesh` (potential flow past a
  cylinder on a graded annulus mesh, a mesh with a hole: the host's pressure
  coefficient per node, interpolated across the triangles, with nice
  contour levels) and `SceneKind::TriSurface` (the same mesh as a matte,
  wireframed surface in a 3D box, its contours on the floor) join
  `SceneKind::ALL`. The
  new [triangle mesh guide](crates/renderer/TRIMESH.md) covers the input,
  the series, the drawing, the 3D surface and the interactions;
  the interaction and API guides, the READMEs and the model README name the
  kind.

- **A frame of more than 256 series of one kind draws them all.**
  A frame with more than 256 heatmaps, images, vector series,
  colour-mapped scatter, streamline or parallel series (or triangle
  meshes) failed with an internal error and drew nothing. It now draws
  every series.

- **Shaders compile on the renderer's own thread** ([#222](https://github.com/shim9610/figgy/issues/222)).
  A backend's shader compiler can need more stack than the calling thread
  has: on Windows WARP the largest pipelines need 2 to 4 MiB, and a Windows
  main thread has 1 MiB, so pipeline creation could overflow the host's
  stack. Natively the renderer now creates every shader module and pipeline
  on a thread of its own with a 16 MiB stack (reserved, not committed).
  Errors still reach the caller's error scope. No API change; the browser
  build is unchanged.

- **A field picks in two compute dispatches** ([#222](https://github.com/shim9610/figgy/issues/222)).
  On Windows WARP, picking a field overflowed the stack of a thread that WARP
  creates with the 1 MiB default, which the compile thread above does not
  cover. The field pick now runs in two stages, `pick_field_contour` and
  `pick_field_cell`; the result is unchanged. A host that observes
  initialization (`InitEvent::stage`) sees these two stages in place of
  `pick_field_data`.

- **The partner axis takes the main axis's scale.** `Chart::set_x_range`,
  `set_y_range`, the `auto_fit_*` helpers (and the renderer's fit applied
  to a registered chart) and the subplot range setters write the range to
  both axes of a pair. They kept each axis's `scale` and chose both axes'
  major spacing, minor count, label format and precision from the main
  axis's (`bottom_x`, `left_y`). Beside a logarithmic `left_y`, a linear
  `right_y` over 1..1000 therefore got a one-unit spacing with eight
  minors, about 8000 ticks drawn as a solid bar down the right edge, and a
  logarithmic partner beside a linear main axis drew no decade inside the
  range. The helpers now give `top_x` and `right_y` the main axis's scale
  first, then each axis the ticks of its scale, so a logarithmic `left_y`
  puts decades on both edges. A categorical partner keeps its scale, and a
  3D or ternary chart's `top_x` and `right_y` (the z and c axes) keep their
  own scales and get the ticks of them. View states apply each axis's scale
  as they carry it. Migration: a chart that wants a second value axis with
  a different scale on the right uses an overlay layer (`Config::overlays`);
  a `right_y` or `top_x` scale that differs from its main axis's is
  replaced by the next range helper call.

- **Probability axes are drawn** ([#209](https://github.com/shim9610/figgy/issues/209)).
  `ScatterTransform` gains `scale_prob: [f32; 4]` (the struct grows from
  288 to 304 bytes): the probability code of x and y (0 none, 1 normal,
  2 Weibull, 3 logistic). On a probability axis `scale_log` is 0 and
  `data_min` / `data_max` hold `F⁻¹` of the bounds. A sample is placed at
  `F⁻¹(p)` from its full-precision value, so the upper tail's `1 − p`
  survives. A value at or past 0 or 1 is neither drawn nor picked; an area
  or stem baseline there is clamped to the axis end on its side. The range
  helpers write `LabelFormat::Percent` and `minor_count = 1` on
  a probability axis; an auto fit keeps its ends in `(0, 1)` (an end at 0 or
  1 takes the mirror of the other) and pads in `F⁻¹` units; line offsets
  shift fit extents in `F⁻¹` units; a view state checks the bounds. A
  streamed series on a probability axis is refused ("probability axes
  require GPU-resident columns; streamed sources are not supported").
  Annotations and the render warnings handle the new scale.
  Migration: a `ScatterTransform` literal adds
  `scale_prob: renderer::data_render::NO_PROBABILITY` (`[0.0; 4]`).
  The `probability_paper` example (`gallery-probability.png`) draws normal
  paper and Weibull paper over a log time axis; the playground has the same
  scene and an axis scale menu in place of its log checkboxes.

- **Stems** ([#206](https://github.com/shim9610/figgy/issues/206)). A
  series' stems run from the baseline to each point (in the Milkyway style,
  as jets). They draw under the series' error bars, line and markers,
  exactly where the marker's sample is valid, and every stem's dash starts
  at its baseline. On a logarithmic value axis a baseline at or below zero
  is drawn at the axis minimum, as an area fill's is. A stem picks as its
  point (a dash gap does not pick), and the marker wins a tie. The baseline
  joins the value axis' auto-fit, as a histogram's does, before a line
  offset member's shift. The Constellation style drops a stem series, as it
  drops an error-bar series. Streamed sources are refused for stems
  (`RuleKind::StreamedStem`). Every row draws a stem: 1,000,001 rows draw in
  about 1.2 s and pick their last row in about 4.7 s on lavapipe.

- **Polar heatmaps and contours** ([#208](https://github.com/shim9610/figgy/issues/208)).
  A field on a polar chart draws each cell as the annular sector between
  its angle and radius boundaries. The fill, the cell pick, the picked
  cell's outline, the contour strokes (as wide on screen in every
  direction), the contour pick and highlight and the contour labels all
  follow the polar placement. Rectangular charts are unchanged.
  Edges and centres, both orientations, flat and interpolated shading, log
  and inverted radius axes, a categorical angle axis, the hole and the
  sector work; an interpolated full circle closes its seam when the host
  names the first column again one turn on. Streaming stays refused for
  every polar chart. Any grid size draws: 65,537 angle cells by 64 rings draw
  in about 0.4 s and a 2,048 by 2,048 grid in about 0.5 s on lavapipe. The `PolarHeatmap` scene is
  a weather radar sweep and `polar_plot` writes a fifth image, an antenna
  gain heatmap.

- **3D vector fields** ([#211](https://github.com/shim9610/figgy/issues/211)).
  A point vector on a 3D chart draws one arrow per row from `(x, y, z)`
  along `(u, v, w)`, depth tested against the surfaces, the 3D marks and
  the other arrows. The arrow stays camera-facing in logical pixels, and
  2D vector series draw byte-identical pixels.
  `Data` tips are placed through the axes and the camera, and an arrow
  whose anchor or tip leaves the box is not drawn; `Pixels` length is the
  screen-plane length at the anchor. `VectorParamsGpu` grows from 128 to
  144 bytes (`height_base`, `height_len`, `w_base`, `w_len`) and
  `VECTOR_FLAG_THREE_D` (64) selects the height and `w` reads.
  `View3dPipeline` gains `Vector` and `VectorPick` (`VIEW3D_PIPELINES` 10).
  A pick answers an arrow's row where its shaft or head covers at
  least half the pixel, the picked ring sits at the anchor at half the head
  width, and the z fit adds `[z_min + f·w_min, z_max + f·w_max]` for a
  `Data` arrow. `SeriesDrawInfo` counts the height and `w`, and
  registration checks `w` on a 3D chart. Changing a series' `z_column`
  redraws its data. Streamed sources are refused. Any number of
  arrows draws, picks and steps. The `Quiver3d` scene draws an
  Arnold-Beltrami-Childress flow coloured by a host-computed speed.

- **Flat radial charts shade most pixels once** ([#41](https://github.com/shim9610/figgy/issues/41)).
  A radial chart whose sectors are all Flat, level (no tilt or depth),
  unlit and unoutlined shaded every pixel once per antialiasing sample (4).
  A pixel at least 0.75 px from every sector edge is now shaded once;
  pixels near an edge, and every other style, still take all the samples.
  The image is byte-identical. The #41 benchmark's donut on lavapipe (Mesa
  25.2.8, 4 CPUs), warm pass, median of 15 frames in each of three runs:
  480×300 with 3 slices fell from 14.1–19.4 to 4.1–4.6 ms, 960×600 with 3
  slices from 60.5–63.5 to 14.7–19.3 ms, and 480×300 with 12 slices from
  38.5–46.4 to 11.6–14.0 ms. A chart whose first sector is not Flat skips
  the check: on Apple M4 (Metal) the check alone cost a Ceramic donut 5–8%
  per pass. No API changes.
- **A stream retry waits for its staging slot** ([#154](https://github.com/shim9610/figgy/issues/154)).
  When a chunk's `ColumnSource` failed its write, an immediate retry of the
  same ticket could fail with `StaleStateToken("…WrongState")`; it now
  returns `StreamingProgress::Backpressure`, the answer a fresh request gets
  when no staging slot is free, and succeeds once the slot is ready again.
  No API changes.
- **Native GPU waits: awaited, blocking or checked** ([#160](https://github.com/shim9610/figgy/issues/160)).
  On native an awaited readback no longer polls the device on the awaiting
  thread: `RendererDevice::new` starts one poll thread per device bundle,
  which completes every awaited wait, so the future returns `Pending` until
  the work is done. The thread parks while nothing is pending and exits once the bundle's
  clones, its renderers and engines and every pending ticket are gone.
  Each wait now
  comes in three forms with the same result:
  - awaited: `resolve`, `export_rgba` / `export_png` / `export_svg` /
    `export_pdf`, `wait_submitted_work`, as before;
  - blocking (native): `GpuPickTicket::resolve_blocking`,
    `GpuDataPickTicket::resolve_blocking`,
    `GpuSeriesExtentTicket::resolve_blocking`,
    `GpuErrorbarExtentTicket::resolve_blocking`,
    `RadialPickTicket::resolve_blocking`,
    `Renderer::export_rgba_blocking` / `export_png_blocking` /
    `export_svg_blocking` / `export_pdf_blocking`, the same four on
    `RadialRenderer` (on `RadialChartMut` since #512), and
    `Renderer::wait_submitted_work_blocking`. They poll
    the device on the calling thread; no executor is needed;
  - checked: `try_resolve(self)` on each of the five tickets returns the new
    `TryResolve::Ready(result)` or `TryResolve::Pending(ticket)` without
    waiting, for a UI that checks a hover pick each frame.

  A streamed series' pick resolves by `resolve` only: its blocking and
  checked forms fail with the new `GpuPickError::Streamed`.

  Every other call that waited for the GPU or initialized pipelines
  asynchronously gains a native `_blocking` form:
  `AutoFitAllTicket::resolve_blocking` and `try_resolve`,
  `Renderer::release_unused_pool_memory_blocking`,
  `WindowedRenderer::first_frame_ready_blocking` / `warm_up_blocking`,
  `Renderer::prewarm_all_blocking` / `prewarm_all_observed_blocking`,
  `PipelinePreparation::compile_blocking`,
  `Renderer::ensure_errorbar_extent_engine_blocking`,
  `Renderer::for_window_blocking` / `for_window_blocking_observed` (and
  `WindowedRenderer::for_window_blocking_observed`), and
  `gpu::request_adapter_blocking`, `gpu::request_adapter_for_surface_blocking`,
  `gpu::request_device_blocking` and `gpu::request_device_with_blocking`
  (a host's own `DeviceDescriptor`). The asynchronous initializers keep
  their browser waits; on native nothing in them waits. The repository no
  longer depends on `pollster`: examples, the playground and the guides use
  the blocking forms.

  *Migration:* `RendererDevice::new(device, queue)` returns
  `Result<RendererDevice>`: add `?` (it fails with the new
  `FiggyError::PollThreadStartFailed` when the OS cannot start the thread).
  A native host that makes blocking calls only can build the bundle with
  the new `RendererDevice::blocking(device, queue)`, which starts no thread;
  an awaited wait on such a bundle fails with the new
  `FiggyError::AsyncWaitUnavailable` instead of never completing. A native
  caller that blocked on an export, a `resolve`, a prewarm, a window
  constructor or an adapter or device request with `pollster::block_on`
  can call the `_blocking` form instead and drop the executor dependency. `FiggyError` and `GpuPickError`
  gain the sets above, so an exhaustive `match` on them needs the new
  arms.

- **The renderer owns the column statistics** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `ColumnSource` and `HiLoColumnSource` no longer ask the host for `min()`
  and `max()`. The renderer records the finite minimum, maximum and
  smallest positive value as `ColumnPairWriter` writes the pairs, so the
  statistics always match the values (a wrong host `min` used to reach
  auto-fit and the bar validation's refusal of negative shares). A streamed source is measured
  the same way, one chunk at a time. `ColumnPairWriter::write_value(index,
  f64)` writes the `(hi, lo)` split and records the f64 itself, so a host's
  `0.3` fits an axis to `0.3`; `write_pair` records `hi + lo`, and a value
  the GPU reads as zero or infinite is recorded as it reads it. Each trait is now
  `len`, `is_empty`, `write_pairs(&self, &mut ColumnPairWriter)` and
  `write_pair_range(&self, start, &mut ColumnPairWriter) -> Result<(),
  ColumnRangeWriteError>` (default `Unsupported`). Removed: `min`, `max`, the
  legacy byte encoders `write_f32_le_into`, `write_f32_zero_lo_pair_le_into`
  and `write_f32_pair_le_into`, and `ColumnUploadStats`. Migration: rename
  `write_f32_pair_le_into_with_stats` to `write_pairs` and
  `write_f32_pair_range_into_with_stats` to `write_pair_range`, take the
  writer as `&mut`, and delete the statistics code, `min`, `max` and the
  legacy encoders. The browser wrapper no longer scans each array for its
  bounds before an upload.
- **Names that say what they serve** ([#160](https://github.com/shim9610/figgy/issues/160)).
  The `gpu_errorbar` module, which computes every series' GPU extents and
  not only error bars', is `gpu_extent`, and its error `GpuErrorbarError`
  is `GpuExtentError` (the error bar's own `GpuErrorbarExtent` and
  `GpuErrorbarExtentTicket` keep their names). `text_render::register_font_bytes`
  returns `renderer::Result` instead of a `String` error: bytes without a usable
  face are `FiggyError::InvalidFont`, an exhausted generation counter is
  `FiggyError::CounterExhausted`. Migration: `renderer::gpu_errorbar::` →
  `renderer::gpu_extent::`, `GpuErrorbarError` → `GpuExtentError`, and match
  `FiggyError` (or format it, as before) from `register_font_bytes`.
- **One replacement transaction instead of the demo loader** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `Renderer::begin_load_demo`, which uploaded four fixed `demo_*` columns
  and replaced one chart as one commit, is
  `Renderer::begin_replace_chart_columns(chart_id, columns, prepare_state)`:
  any number of `(id, &dyn ColumnSource)` columns (new or replacing
  resident ones) and the chart's config and series, published together by
  `ChartColumnsReplacement::commit`, which returns the columns' handles in
  order; dropping the guard changes nothing. `RendererLoadDemo` is
  `ChartColumnsReplacement<'_, N>`. The sample data of `renderer::demo` and
  the model's document expansion (`expand`, `Expansion`, `ExpandedPanel`)
  are hidden from the documentation, with no compatibility promise; the
  renderer no longer
  re-exports `expand`. Migration:
  `begin_load_demo(chart, &x, &sin, &t, &rc, f)` →
  `begin_replace_chart_columns(chart, [("demo_x", &x as &dyn ColumnSource),
  ("demo_sin", &sin), ("demo_t", &t), ("demo_rc", &rc)], f)`.
- **Device setup in `renderer::gpu`; the GPU internals hidden** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `create_instance`, `request_adapter_async`,
  `request_adapter_for_surface_async`, `request_device_async`,
  `create_surface_for_window`, `try_configure_surface`, `configure_surface`,
  `reconfigure_surface`, `render_clear` and `RenderOutcome` are the public
  `renderer::gpu` module. `data_render`, `gpu_contour` and `raster` are
  hidden from the documentation: they are the renderer's drawing internals,
  with no compatibility promise; the column pool types a host names stay at
  the crate root. `WebDerivedSnapshot`, `WebDerivedStamp` and
  `Renderer::web_derived_snapshot` are removed.
  Migration: `renderer::data_render::{create_instance, request_adapter_async,
  request_device_async}` → `renderer::gpu::{..}`, and likewise for the
  surface helpers.
- **Every path checks the same rules** ([#160](https://github.com/shim9610/figgy/issues/160)).
  Registration, chart edits, the export of a held chart and the registered
  draw read the model's `validate_chart` / `validate_series`, and the
  host-owned `prepare` now refuses a series its polar axes do not draw, as
  the other paths always did. The renderer adds only the checks that need
  the registered columns. Errors keep their variants (`InvalidChartArea`,
  `InvalidConfig`, `InvalidSeriesConfig`); a chart-wide series rule now names
  the series that breaks it (the first whose addition to the list fails the
  rule) rather than the first series of its kind. `ConfigError` and the
  `validate` module are re-exported.
- **One export API** ([#160](https://github.com/shim9610/figgy/issues/160)).
  The eighteen `export_panel_*` / `export_document_*` methods (RGBA, PNG,
  SVG, PDF, each with and without a clear colour) are four:
  `Renderer::export_rgba`, `export_png`, `export_svg` and `export_pdf`, each
  taking an `ExportSource` and `ExportOptions`. `ExportSource::Chart {
  chart, series }` (or `ExportSource::chart(&chart, &series)`) exports what
  the caller holds; `ExportSource::Registered(id)` exports a registered
  chart's stored config and series, so a host no longer clones them to
  export. `ExportOptions { scope, scale, clear }` picks the panel or the
  whole document (`ExportScope`), the scale and the background
  (`ExportOptions::panel(scale)`, `ExportOptions::document(scale)`,
  `.with_clear(color)`; transparent by default). A vector export renders the
  whole document and refuses `ExportScope::Panel` with
  `FiggyError::InvalidConfig`. `RadialRenderer` has the same four,
  `export_rgba(chart, size, options)` and so on; its exports now honour
  `options.clear` instead of always clearing to transparent. Migration:
  - `export_panel_rgba_async(&chart, &series, s)` →
    `export_rgba(ExportSource::chart(&chart, &series), ExportOptions::panel(s))`;
    `export_document_*` → `ExportOptions::document(s)`;
  - `*_with_clear_async(.., c)` → `.with_clear(c)` on the options;
  - `*_png_bytes_*` → `export_png`, `*_svg_*` → `export_svg`,
    `*_pdf_*` → `export_pdf`;
  - `RadialRenderer::export_rgba_async(&chart, size, s)` →
    `export_rgba(&chart, size, ExportOptions::document(s))`, and likewise
    `export_svg_async` / `export_pdf_async`.
  (`RadialRenderer` was removed in [#512](https://github.com/shim9610/figgy/issues/512); see the #512 migration table.)
- **Every `Renderer` call reports its own GPU error; `WindowedRenderer` keeps only the surface** ([#160](https://github.com/shim9610/figgy/issues/160)).
  The trailing device-health check that only `WindowedRenderer` ran after
  each call (#158) now runs inside `Renderer`'s own methods, so a host that
  embeds `Renderer` directly (egui, iced) gets a call's GPU error from that
  call, not from the next one. `WindowedRenderer` keeps what the surface
  owns (`resize`, `draw`, `draw_registered`, `draw_prepared`,
  `first_frame_ready`, `warm_up`, `pick_chart_at`, `pick_chart_data_at`,
  `surface_size`, `surface_format` and the constructors) and implements
  `DerefMut<Target = Renderer>` beside `Deref`; its hand-written
  forwarding methods are gone. Migration: none for calls written as
  `windowed.method(...)`, which now resolve to the `Renderer` method through
  auto-deref; code that named a forwarder as a path
  (`WindowedRenderer::add_column`) names the `Renderer` method instead.
  `Renderer::ensure_target_format` changes the pipelines' format only;
  `WindowedRenderer::resize` sets it back to the surface's.
- **Radial exports are guarded like every other export** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `RadialRenderer`'s exports (`export_rgba`, `export_svg`, `export_pdf`)
  check the device health before and after the export, and a GPU error
  during a radial export now fails it with `RadialError::Gpu` instead of
  surfacing on a later call. The radial constructors are named like
  `Renderer::try_new`, since they return a `Result`. Migration: `RadialRenderer::new` is
  `RadialRenderer::try_new`, and `RadialRenderer::new_async` is
  `RadialRenderer::try_new_async`; the arguments are unchanged.
  (`RadialRenderer` was removed in [#512](https://github.com/shim9610/figgy/issues/512); see the #512 migration table; a lost device is now `FiggyError::DeviceLost`.)
- **One GPU ledger and budget per device bundle** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `RendererDevice::new` creates the ledger, and every `Renderer`,
  `WindowedRenderer` and `RadialRenderer` built from the bundle or its clones
  charges it and spends its one budget. `RendererDevice::ledger` returns it.
  Every column pool buffer is charged to the ledger, so a budget check sees
  every pool on the device. Behaviour changes: `gpu_memory_usage` and the
  budget cover the whole bundle, so two renderers built from one bundle report
  the same total; `RadialRenderer` starts with no budget instead of 256 MiB.
  Migration:
  - `GpuAllocCtx` is `{ device, queue, ledger }`, built with
    `GpuAllocCtx::new(device, queue, ledger)`; pass `gpu.ledger()` or an
    `Arc<GpuLedger>` of your own. `GpuBudget` and `GpuAllocCtx::unbudgeted`
    are removed: the pool reads the budget from the ledger.
  - `ColumnPool::retired_bytes`, `clear_retired_bytes`, `peak_bytes`,
    `reset_peak_bytes` and `buffer_creations` are removed. Read the
    `GpuResourceKind::ColumnPool` row of `GpuLedger::snapshot()` and
    `GpuLedger::peak_bytes` / `reset_peak`.
  - `GpuMemoryUsage::with_kind`, `with_creations` and `with_peak_at_least`
    are removed; build a report from a `GpuLedger`.
  - `RadialRenderer::set_memory_budget` takes `Option<u64>` and returns the
    current total when the new ceiling is already below it, as
    `Renderer::set_memory_budget` does; `RadialRenderer::memory_budget` reads it.
    (`RadialRenderer` was removed in [#512](https://github.com/shim9610/figgy/issues/512); see the #512 migration table.)
  - `GpuErrorbarExtentEngine::new` and `new_observed` take a
    `&RendererDevice` and use its ledger and health record;
    `new_tracked` and `new_observed_tracked` are no longer public.
  - `GpuLedger` gains `budget`, `budget_limit` and `set_budget`.
- **The column registry is readable** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `Renderer::logical_column_ids` lists every column a host registered,
  streamed or resident (record and ragged member columns excepted), and
  `Renderer::column_revision(id)` returns a streamed column's declared
  revision or the allocation epoch of a resident column's latest upload, so a
  host reads the registry from the renderer instead of keeping its own.
- **Registered charts drawn on a display** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `Renderer::set_chart_display(chart, Some((width, height)))` makes
  `draw_registered` draw the chart scaled and letterboxed onto that surface,
  as `display_config_for_surface` places it, with the series' styles at the
  display scale; `None` draws the document as stored. The stored config is
  unchanged, so a fit token stays current. The placed config and the styles
  are rebuilt only when the config, the series or the surface change.
  `chart_display_config` returns the config, panel rect and scale it draws
  with, and `preflight_chart_styles` checks a series list's styles against the
  memory budget and the device's storage limits without creating them.
  Behaviour change: `draw_registered` skips a series whose source is not
  resident (a cancelled or unpublished stream) instead of failing the frame,
  and draws the rest of the chart. A 3D chart's point picks use the styles
  at the display scale when the pick is made in that display.
- **Whole-chart auto-fit on the renderer** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `Renderer::begin_auto_fit_all(chart, padding)` returns an
  `AutoFitAllTicket`; `AutoFitAllTicket::resolve` awaits its reductions
  without borrowing the renderer, and `Renderer::commit_auto_fit_all`
  applies the result unless an axis, the fit geometry or a source column
  changed in between (`StaleStateToken`). It fits the active layer as the
  browser product did: a ternary layer is left as it is, a parallel chart
  fits each axis to its columns, histograms fit from their columns'
  statistics, every other series from its drawn GPU extent (moved by its
  line offset), and a 3D layer's z axis to its height columns; the
  annotation layer fits the base axes. Each series' extent is kept with the
  chart and reused while the series' columns are unchanged, so a repeated
  fit submits no reduction. `WindowedRenderer` has the same two methods.
  Native hosts get the whole-chart fit the browser product had alone.
- **No `pollster` wrappers** ([#160](https://github.com/shim9610/figgy/issues/160)).
  The native wrappers that only ran `pollster::block_on` over an async
  method are removed: `Renderer` and `WindowedRenderer`
  `export_panel_rgba`, `export_panel_png_bytes`, `export_document_rgba` and
  `export_document_png_bytes`; `Renderer::for_window`; the blocking
  `RadialRenderer::export_rgba` (the name is now the async export); and
  `data_render::request_adapter`,
  `request_adapter_for_surface` and `request_device`. `pollster` is no
  longer a dependency of the renderer. Migration: call the `_blocking` form
  listed under native GPU waits above (`Renderer::export_rgba_blocking`,
  `for_window_blocking`, `gpu::request_adapter_blocking`, …), or block on
  the async method with an executor of your choice.
  `RadialPickTicket::resolve_blocking` stays, now polling the device
  itself. (`RadialRenderer` was removed in [#512](https://github.com/shim9610/figgy/issues/512); see the #512 migration table.)
- **Font lookups without a lock** ([#160](https://github.com/shim9610/figgy/issues/160)).
  Family lookups, per-character fallback and `font_family_available` no
  longer take a lock. A registered font file is held once and its faces are
  parsed at registration; before, every resolved face of a file leaked a
  second copy of the whole file. System faces are loaded once per font file
  on first use, so the faces of one collection (`.ttc`) share a copy. No API
  change.
- **Plain wgpu handles instead of `Arc`-wrapped ones**
  ([#160](https://github.com/shim9610/figgy/issues/160)). `wgpu::Device`,
  `wgpu::Queue` and `wgpu::Buffer` are reference-counted handles that
  implement `Clone` and compare by identity, so wrapping them in `Arc` counted
  every reference twice. `RendererDevice::new` takes `wgpu::Device` and
  `wgpu::Queue`; `RendererDevice::device()` / `queue()` and
  `Renderer::device()` / `queue()` return `&wgpu::Device` /
  `&wgpu::Queue`; the public buffer fields `ArcScratch::arc`,
  `ColumnLineLayer::arc` and `ValueLabelData::params` / `cells` are
  `wgpu::Buffer`. Migration: pass the device and queue themselves, as
  `RendererDevice::new(device, queue)`, instead of `Arc::new(device)` /
  `Arc::new(queue)`; clone a handle with `.clone()` where `Arc::clone` was
  used, and compare handles with `==` where `Arc::ptr_eq` was used.
- **A call reports its own GPU errors**
  ([#158](https://github.com/shim9610/figgy/issues/158)). Every
  `WindowedRenderer` call that records GPU work checks the device health at
  its end, as `draw` already did. So does each `begin_*_extent` on a column
  upsert guard, and each pick or extent ticket's `resolve`. On native, a GPU error a call raised is returned by that call
  rather than by the next one. None is left for `Drop`, which has no caller
  to report to; it now ignores only a device lost after the last call. In a
  browser, WebGPU reports errors asynchronously: a host that needs the last
  call's error awaits `wait_submitted_work` before dropping the chart.
  Behaviour change: an error that used to surface on the following call now
  surfaces on the call that caused it. No API change.
- **No panic paths**
  ([#152](https://github.com/shim9610/figgy/issues/152)). The renderer
  returns an error where it could panic before. GPU work that can fail
  runs inside error scopes on native, and `RendererDevice::new` registers a device-lost callback and an
  uncaptured-error handler, so a lost device or a validation error surfaces
  as `FiggyError::DeviceLost` or `FiggyError::GpuValidation` from the next
  call instead of a wgpu panic. A panic inside a host `ColumnSource` is
  contained and reported as an allocation error; an out-of-range write is
  recorded and reported instead of panicking. A failed source write into a reused stream staging slot
  no longer unmaps the slot twice, and a panel-scope export frame keeps one
  panel configuration per item.
  Memory: the glyph mask cache is held to 64 MiB and the glyph metrics cache
  to 65 536 entries, evicting the least recently used, and a glyph is
  rasterized at most 4096 px tall.
  Breaking changes and their migration:
  - `RendererDevice::wait_idle`, `wait_submitted_work` and
    `service_gpu_completions` return `Result`; callers add `?`.
  - `FiggyError` gains `Internal { invariant }`, `GpuValidation { resource,
    reason }` and `DeviceLost { reason }`; `AllocError` gains
    `Internal { invariant }`, `Gpu { resource, reason }` and
    `MemberColumn`; `GpuPickError` gains `Internal` and `Gpu`;
    `GpuErrorbarError` gains `Internal { invariant }` and `Gpu`. Exhaustive
    matches add the arms.
  - `RaggedRef::values` and `offsets` return `Option<ColumnHandle>`.
  - `charged_buffer` and `charged_buffer_init` return `Result`.
  - `draw_rich_text`, `draw_axes`, `draw_grid_layer` and
    `draw_decoration_layer` return `Result`.
  - `shader_assembly::module` returns `Option<&'static str>` for an unknown
    name.
  - `raster_chart_to_rgba` is removed; use the renderer's PNG export.
- **Shape annotations**
  ([#138](https://github.com/shim9610/figgy/issues/138), #58). The
  annotation raster and the vector export draw the shape kinds through the
  new `Sink::polygon`, each as one closed path so a dash runs around the
  corners; the selection box follows a shape's own outline; the annotation
  map gains `hit_vertex` and `drag_vertex`. The `Annotations`
  catalogue scene gains a rectangle below the data, an ellipse and a
  concave polygon.
- **Roses: category bars on a polar chart**
  ([#133](https://github.com/shim9610/figgy/issues/133), #58). A category
  bar series on a polar chart draws each bar as the wedge of its category's
  angular slot between the stack's start and end radii; the group layout,
  stack arithmetic, overrides, materials, corner rounding, value labels,
  pick, highlight and `step_selection` work as for bars. Grouped wedges sit
  side by side
  in the categories' order, `bar_gap` pixels apart along the ring. The
  `Rose` catalogue scene is a wind rose of sixteen directions and three
  stacked speed bands.
- **Parallel coordinates**
  ([#141](https://github.com/shim9610/figgy/issues/141), #58). A
  `Parallel` series draws one polyline per row across the axes; a row's
  colour is its colour column's value through the colourbar ramp, or the
  series colour. The picked row is redrawn in the selection's style over
  every row, and a pick answers the nearest segment's row as a point. Each
  axis draws its line, ticks and tick labels in `left_y`'s style over its
  range (`Element::ParallelAxisLabel(i)` places the labels); the chart's
  `left_y` and `right_y` draw nothing, and the grid is not drawn.
  `Chart::auto_fit_parallel_axes` fits each axis's range from the columns'
  statistics (`auto_fit_layer_union` on a parallel chart too); the x and y
  fits leave a parallel chart alone. Registration validates the model's
  rules, every axis column and the colour column's colourbar; a streamed
  source is rejected (`RuleKind::StreamedParallel`). `series_draw_info`
  reports the rows' segments. The `Parallel` catalogue scene is 150
  iris-like flowers over four axes coloured by species. Migration: an
  exhaustive `DataRenderType` match adds the arm.
- **Sunbursts** ([#140](https://github.com/shim9610/figgy/issues/140), #58).
  A sunburst's rings are equal bands between the hole and the rim, and
  each node is a sector that draws, picks, highlights and hovers as a pie
  sector does. Outside labels are the outermost ring's; an inner ring's
  `Outside` label draws inside its band. Every node's label is a
  decoration. The
  `Sunburst` catalogue document is a three-ring budget.
- **Colour images (imshow)**
  ([#139](https://github.com/shim9610/figgy/issues/139), #58). An
  `RgbImage` series paints each cell from its three channels (each sampled
  flat or bilinearly, mapped from the `range` pair and clamped,
  premultiplied by `opacity`) instead of a colour map; a cell with a
  non-finite channel is unpainted and not picked. No colourbar is used; the
  cell pick, the selection outline and `step_selection` work as for a
  heatmap. `FieldParamsGpu` grows from 64 to
  80 bytes (`image: [u32; 4]`). Registration validates the three grids'
  columns and the model's rules; a polar chart and a streamed source are
  rejected (`RuleKind::StreamedImage`). The `Image` catalogue scene is a 256
  by 192 test card the host composes as bytes, with markers over it.
- **Hexagonal grids (hexbins)**
  ([#134](https://github.com/shim9610/figgy/issues/134), #58). A heatmap
  on a `Hexagonal` grid draws its cells as the cells of their nearest
  centres, and the fill, the cell pick and the selection outline all follow
  them, at constant cost per pixel. Registration requires a hexagonal
  grid's coordinate columns to be evenly spaced (measured as they are
  written) besides the model's rules; streamed sources are rejected
  (`RuleKind::StreamedHexagonal`). The series fit reaches past the centres
  by the hexagons' overhang (a sixth of the column pitch each side and half
  a row pitch past the raised columns). The `Hexbin` catalogue scene bins
  a bivariate normal on the host.
- **f64 columns upload exactly.** `Column<f64>` and `Column<Option<f64>>`
  registered through `ColumnSource` (`add_column`) wrote `(v as f32, 0)`, so
  every bit past f32 was lost unless the host used `add_hilo_column`; past
  2^24 that silently moved ragged group offsets. They now write the
  `(hi, lo)` split (about 48 significant bits; integers below 2^48 exact),
  resident and streamed alike, and the web wrapper's borrowed f64 column
  does the same. Memory use is unchanged. Values that are not exact f32 now
  place a sub-ulp closer to their f64 position.

- **No export scale cap.** `MAX_EXPORT_SCALE` (8.0) is removed and
  `clamp_export_scale` only raises a scale to `MIN_EXPORT_SCALE` (0.25); the
  radial chart's 0.5..4 range keeps only its lower bound. The scaled target
  must fit the device's texture limit (`max_texture_dimension_2d`); past it
  the PNG, SVG and PDF exports fail with `FiggyError::GpuResourceLimit`
  before anything is allocated, as a target past the limit already did.
  Streamed charts keep their 8× bound.
  Migration: code that names `renderer::MAX_EXPORT_SCALE` picks its own
  bound; code that relied on a scale above 8 being clamped now gets that
  scale, or the `GpuResourceLimit` error when it does not fit the device.

- **No value label cap**
  ([#107](https://github.com/shim9610/figgy/issues/107)). A bar, box or
  radar series over more than 64 categories labelled its first 64 only.
  Every category is now labelled, drawn, picked and dragged, however many
  there are. Images of up to 64 labels are byte-identical. Value labels are
  new in this cycle, so no released code names the cap.

- **No series cap on bar, box and radar groups**
  ([#107](https://github.com/shim9610/figgy/issues/107)). A category bar
  group held at most 16 member series. A group of 40 series now stacks and
  picks like a group of two; the stack and percent modes read every member
  at each bar, so a draw costs `O(members² · categories)` column reads.
  Existing category bar, box plot and radar images are byte-identical.
  Migration: `CategoryBarParamsGpu` loses `values` and is 48 B;
  `create_category_bar_data_bind_group` takes the lane count and a writer
  (`lanes, write: impl FnOnce(&mut dyn FnMut(u32)) -> Result<()>`) before
  the style map and returns `Result<CategoryBarData>`; a custom layout
  built for the category bar group 3 adds binding 10 (read-only storage).

- **Column-backed series past the old caps draw and pick**
  ([#107](https://github.com/shim9610/figgy/issues/107)). A box plot's
  override rows past 64 categories were dropped, and a layer's pick skipped
  line offset members past the 32nd. Every override row and every member
  now counts. Migration: none.

- **No ragged value cap**
  ([#107](https://github.com/shim9610/figgy/issues/107)). A ragged
  column's offsets were exact only to 2^24, so a ragged column (a box
  plot's outliers) held at most 2^24 values. Every offset up to `u32::MAX`
  is now exact, and the `u32` index space is the only bound left; box plot
  images are byte-identical. Offsets past 2^24 need a source that writes
  the `(hi, lo)` split, as `Config::from_boxplot`'s uploads, the WASM
  `register_ragged` and `Column<f64>` (see "f64 columns upload exactly")
  do.

- **The picker measures in the draw's own pixel frame**
  ([#114](https://github.com/shim9610/figgy/issues/114)). The exact picker
  and the draw projected points apart: a step riser of 1e-5 px had zero
  length in the pick but square caps in the draw, so the caps' dash was
  painted but not picked. Picking now measures in the draw's own pixel
  frame, and a faint dash sliver at a sketch stroke's joint picks as it
  paints. Migration: none.

- **Line arcs stay exact past 2^24 px**
  ([#107](https://github.com/shim9610/figgy/issues/107)). The arc length
  along a dashed, sketched, Milkyway or streamline line was held in `f32`,
  so past 2^24 px of drawn arc (16.7 M px) its positions rounded to whole
  pixels and beyond: a dashed line drew solid, and the sketch wobble, the
  Milkyway clump noise, the star slots and the streamline arrowheads moved
  to the rounded positions. The arc is now held in 64-bit fixed point of
  1/65536 px, so the pattern far along the arc is the pattern at its
  start, and a 3.9e7 px arc stays within 0.05 px of the `f64` sum. Picking
  and streamed lines use the same values. The arc takes 8 bytes per point
  instead of 4; a dash period, noise wavelength or slot pitch is rounded to
  1/65536 px. Migration: a custom line pipeline binds the arc slots 4/5 as
  `Uint32x2` with an 8-byte stride, and a custom reader of the arc decodes
  `(low + high * 2^32) / 65536` px.

- **No star slot cap**
  ([#107](https://github.com/shim9610/figgy/issues/107)). A Milkyway star
  pass and a streamline's arrowheads stopped at 2 000 000 candidate slots
  (`STAR_MAX_SLOTS`) per series, so a series whose drawn arc ran past 1 M px
  (at the default 0.5 px pitch) drew no stars or arrowheads past that point.
  Every slot of the arc now draws, up to the `u32` instance count a draw can
  name. The cost grows with the drawn arc: one 6-vertex instance per slot,
  each a binary search over the arc (`O(slots · log n)`). Images of series
  under the old cap are byte-identical. Migration: the public
  `line_arc::STAR_MAX_SLOTS` is removed.

- **The column pool grows by default, to the device's limits**
  ([#107](https://github.com/shim9610/figgy/issues/107)). A pool
  kept the capacity `Renderer::try_new` was given unless the host chose
  `GrowthPolicy::OnAllocFailure`, the web wrapper's pool stayed at 16 MiB
  unless `set_pool_auto_growth(true)` was called, and `request_device`
  opened the device with the WebGPU baseline limits (128 MiB storage
  binding, 256 MiB buffer, 8192 px textures) whatever the hardware
  allowed. `GrowthPolicy::OnAllocFailure` is now the default, natively and
  on the web, and `request_device` / `request_device_async` request the
  adapter's supported limits. A column registers unless the device or the
  memory budget cannot hold it.
  The pool's starting capacity is still the one the host passes.
  Migration: a host that relied on `OutOfSpace` from a full pool calls
  `set_pool_growth_policy(GrowthPolicy::Fixed)` (web:
  `set_pool_auto_growth(false)`); growth relayouts the pool, which
  invalidates live `ColumnHandle`s and `PreparedFrame`s exactly as a
  defragmentation does. A host that opens its own device keeps its own
  limits.

- **Streamlines** ([#51](https://github.com/shim9610/figgy/issues/51), #58). A `Streamlines` series draws its polylines as a line (dashes,
  picking and the picked ring included) and an arrowhead centred at every
  `(k + 0.5) * spacing` of drawn arc, along the segment's tangent. The heads
  keep their pixel spacing under pans, zooms and every export scale, skip
  NaN gaps and draw under the stroke. A colour column colours the stroke and
  the heads, interpolated along each segment. Heads pick with their line,
  naming the segment's nearer endpoint. Precise draw style only; polar
  charts and streamed sources are rejected with `InvalidSeriesConfig`.
  Placement is in data space: exact on linear axes, a sub-pixel off the
  drawn chord on a logarithmic one, the pick following the draw. Migration:
  an exhaustive `match` on `data_render::vector::VectorInput` needs a `Path`
  arm; `ColumnVectorLayer` literals gain `indirect: None`, `ColumnLineLayer`
  literals `value_map: None`; `VectorParamsGpu::pad0` is now `spacing_px`
  (zero for the point and grid forms).

- **Violins and rainclouds** ([#53](https://github.com/shim9610/figgy/issues/53)).
  A box plot's violins and raw points draw under and over its boxes. A
  long curve costs only its own segments, and the segments tile without
  seams under multisampling. A pick on a violin answers its category (and
  half) as a histogram bin; raw points pick as points where they are drawn,
  jitter included. Boxes, range bars and category bars draw as before.
  `PickQueryParamsGpu` grows from 528 to 560 bytes. A box override
  restyles its category's violin. The fit covers the curves and the
  points' values; streamed sources are rejected. The playground gains two
  scenes (Split violins, Raincloud). Picking among 600 violins of 4 096
  curve points takes about 4 ms on lavapipe, and a raw point among
  3 000 000 about 70 ms.
- **3D surfaces** ([#49](https://github.com/shim9610/figgy/issues/49)).
  A 3D panel draws with a depth buffer, on screen and in export; 2D charts
  are unchanged. A surface draws one quad per grid cell, painted as the
  heatmap is; floor contours draw before the surfaces. A pick is depth
  tested, so a hidden sample is never answered, and the picked sample's
  patch is drawn over its occluders. The box grid, axes, ticks, labels and
  titles draw, hit and export like other axes. `Chart::auto_fit_view_3d_z`
  fits `right_y` to the height columns' statistics. Annotations place ratio
  anchors only, streamed sources are rejected, and a grid past `1 << 22`
  quads draws whole.
- **A 3D series' height column is enumerated with its columns**
  ([#207](https://github.com/shim9610/figgy/issues/207)). Removing a
  series' `z_column` now removes the series, as removing any column it
  reads does, instead of failing at the next prepare with
  `UnknownColumn`. A streamed height column is refused with
  `ColumnNotResident`. Picks, cached data and the browser product's column
  list follow it too. `series_draw_info`
  counts the height column on a 3D panel, so it reports the rows the draw
  clamps to.
- **3D scatter and line series** ([#132](https://github.com/shim9610/figgy/issues/132)).
  An x-y series with a `z_column` draws on a 3D chart: markers are
  camera-facing quads of their pixel size at the depth of the front of a
  ball of their radius, and strokes keep their pixel width at the front of
  a tube of their half width, with the dashes measured along the projected
  chord. Both are depth tested against the surfaces and each other, with
  alpha to coverage on a multisampled target. They draw after the surfaces,
  pick as `PickedData::Point` (the marker or the segment's nearer end,
  never a mark behind a surface) and are ringed when picked. The `Surface`
  catalogue scene gains a trajectory. A trajectory past `1 << 20` rows
  draws whole and picks. Guide: `SURFACE.md`.
- **Ternary region fills** ([#49](https://github.com/shim9610/figgy/issues/49),
  [#55](https://github.com/shim9610/figgy/issues/55)). A ternary region
  fill uses the even-odd rule, on screen and in export, and its cost per
  vertex is bounded whatever a ring's length. A pick inside a filled region
  answers the region at distance zero, losing every tie to a mark. A
  million-vertex polygon draws and picks; the Ternary scene gains a filled
  phase field with a hole.
- **Ternary plots** ([#55](https://github.com/shim9610/figgy/issues/55)).
  `ScatterTransform` grows from 144 to 176 bytes with `ternary_lt` and
  `ternary_r`, the triangle's corners in data-area NDC. A sample with a
  negative or non-finite component, or a sum of zero or less, is not
  drawn. Cartesian and polar drawing is unchanged, and the ternary
  pipelines are compiled only for a ternary chart. Picks place markers,
  strokes and dashes as the draw does. The grid, edges, ticks, labels and
  titles draw, hit, outline and export from one placement. Fits leave a
  ternary chart's axes alone, annotations place ratio anchors only, and
  streamed sources are rejected. The playground gains a Ternary scene.
  Guide: `TERNARY.md`.
- **Range bars** ([#54](https://github.com/shim9610/figgy/issues/54),
  [#52](https://github.com/shim9610/figgy/issues/52)). Each row draws its
  whisker, body and connector, with the part colours from the series' bar
  style. `CategoryBarParamsGpu` grows from 48 to 64 bytes with `slot_half`
  (category bars and boxes draw bit-identically). The body, the whisker and
  the connector pick their bar as a histogram bin; value labels sit at the
  body's end. `Chart::auto_fit_layer_union` fits the value axis to the ends
  and whiskers without forcing zero, and a numeric position axis to the
  slots. Streamed sources are rejected. The playground gains three scenes
  (Waterfall, Candlesticks, Gantt). Guide: `RANGEBARS.md`.
- **Offset spectra** ([#50](https://github.com/shim9610/figgy/issues/50),
  #58). A document with `line_offsets` draws each member in a panel of
  its own: lines, fills, markers, error bars, dashes, the picked ring and
  the PNG, SVG and PDF exports follow the member's panel. The view counts
  member panels like overlays (`overlay_count()`,
  `layer_raster_generations()`, the refresh rule of `layer_views`), and a
  member draws no backdrop and reports no tick warnings. A pick on the
  owner layer answers with what is painted under the cursor: the last
  member with a hit at distance 0 answers first, else the nearest hit of
  any series; a typed pick lets a member's point under the cursor answer
  before the data under it. Reported indices and values are the column's,
  unshifted. `Chart::auto_fit_layer_union` fits every member's extents plus
  its shift (`Chart::line_offset_fit_extents`). A streamed member is
  rejected with `FiggyError::InvalidSeriesConfig`, and the stream request
  paths reject a document with members (`InvalidConfig { field:
  "line_offsets" }`). Editing `line_offsets` redraws the chart. Migration:
  none; the public API adds `Chart::line_offset_fit_extents`.

- **Math layout from the OpenType MATH table**
  ([#45](https://github.com/shim9610/figgy/issues/45), #58). A
  `Math` node in any rich text (titles, axis titles, legend labels,
  annotation and colourbar texts, series labels) is laid out from the MATH
  table of the math face:
  scripts, fractions and binomials, radicals with an index, big operators
  (the display variant in display style, limits by `Limits`), operator
  names, stretchy `\left`/`\middle`/`\right` and fixed `\big`…`\Bigg`
  delimiters (size variants, then glyph assemblies), fixed and wide accents,
  and over/under rules, braces, arrows and labels, with TeX's inter-atom
  spacing. A formula starts in its root's style: text by default, or
  display (`$$…$$`), where `\sum` takes its display variant and its limits
  above and below and fractions their display gaps; script styles use the face's
  `ssty` alternates. A formula's measured extents (and with them its
  bounds, hit test, selection box, drag and title band) are its ink.
  Math glyphs come from the math face in every draw style; `\text{}` keeps
  the text chain (Comic Neue in sketch mode). A cell whose tree does not
  validate draws flat. `CharSet::Math` characters outside math draw from
  the math face too. A `RichText.font` that resolves to a face with a MATH
  table is used as the math face. A malformed tree in a title, axis title
  or legend is refused with `FiggyError::InvalidConfig`, and one in a series
  label at registration with `InvalidSeriesConfig`.
- **Bundled math font.** New Computer Modern Math
  (`fonts/NewCMMath-Regular.otf`, 1,306,268 bytes, about 839 KB gzip in the
  wasm bundle) ships unmodified under the GUST Font License, its text in
  `fonts/LICENSE-NewCMMath.txt` with the LPPL it refers to. Other math faces
  can be registered with `register_font_bytes` and named in
  `RichText.font`.
- **New dependency.** `read-fonts 0.47` (`default-features = false`,
  feature `std`) reads the MATH table and the GSUB `ssty` alternates. swash
  pins read-fonts 0.41, which has no MATH table, so the lockfile
  holds both versions until it moves, when the two are unified
  ([#160](https://github.com/shim9610/figgy/issues/160)).
- **Power tick labels** write the exponent as a text-mode `Scripts` node
  instead of superscript segments. The labels' pixels, bounds and parts are
  unchanged.

- **Error bars and line fills pick where they are drawn**
  ([#37](https://github.com/shim9610/figgy/issues/37),
  [#46](https://github.com/shim9610/figgy/issues/46)). `pick_chart`
  (`pick_point` in the WASM wrapper) now hits error-bar stems and caps where
  they are drawn — per-point widths of the precise style
  map, the hashed corner wobble under Sketch, a Milkyway jet's beam and knot
  envelope; Constellation draws no error bars — and a line's area fill where
  the cursor lies inside it (distance zero, baseline or second series, every
  step mode, polar). An error-bar hit names the bar's point and a fill hit
  the filled segment's nearer endpoint by the line rule, so `PickedPoint` is
  unchanged. On a tie a marker wins over its line, the line over its error
  bars and every stroke or marker over a fill; among fills the later series
  wins. A zero-alpha bar or fill picks nothing. The draw is
  pixel-identical. Zero-size markers
  already picked. Streamed picks are unchanged. Band fills are the exception:
  a field drawn with `FillMode::Bands` decides whether a cell paints by its
  opacity alone, so a transparent ramp stop still picks. Picking needs a
  device with 7 storage buffers and 3 bind groups, and the device-limit
  check now asks for them (it asked for 6 and 2). No public API or
  serialized field changes.
- **Selection and placement, renderer side**
  ([#38](https://github.com/shim9610/figgy/issues/38); the model side is
  under [Model](#release-0190-model)). Migration:
  - `Renderer::refresh_axis_with_selection` takes the selected element's id
    (`Selectable::element_id`, `Option<&str>`) instead of boxes;
    `Renderer::selection_box(chart, id)` returns the box it draws.
  - A host element registered in its own `HitMap` (its default `element_id`
    is `"custom"`) or a map built for another layer is not highlighted by
    `refresh_axis_with_selection`, which resolves ids on the active layer's
    standard registration; a host draws such a highlight itself from the
    element's `SelectionGeometry::selection_box` with
    `axis_render::draw_selection_box(canvas, &box, origin, scale)`.
    `Renderer::selection_box` and a refresh with a selected id build the
    active layer's `HitMap` once per refresh to resolve the id.
  - Removed: `pick_nearest_point`, `PointPickOptions`, `PointColumnLookup`
    (hosts pick through `pick_chart` / `pick_chart_data`) and `errorbar_extent` (an
    error-bar fit extent comes from the resident columns on the GPU:
    `Renderer::ensure_errorbar_extent_engine`, then
    `begin_errorbar_extent(value_id, lower_id, upper_id)`).
  - `data_render::draw_chart_panel_with_bodies` moved to
    `renderer::composite`; `draw_chart_panel_columnar` is unchanged.
- **Vector shader sources are constants**
  ([#46](https://github.com/shim9610/figgy/issues/46)). No shader changes
  what it computes. Migration: `data_render::vector::assemble` returns
  `&'static str` (also exported as `VECTOR_POINTS_SHADER` /
  `VECTOR_GRID_SHADER`, each a `shader_assembly::Assembled` whose `source`
  is the WGSL and whose `fragments` are the files it is spliced from); call
  `.to_string()` where a `String` was used. `data_render::vector::fragments(input)`
  is gone: read `VECTOR_POINTS_SHADER.fragments` /
  `VECTOR_GRID_SHADER.fragments` for the file list.
- **Histogram selection outline**
  ([#46](https://github.com/shim9610/figgy/issues/46)). The outline covers
  the same pixels as before. Migration:
  `data_render::ColumnBarSelectionLayer` drops `selection_bg` and
  `selection_charge` and gains `style_map_bg: Option<&wgpu::BindGroup>`, the
  series' bar style map exactly when the bar draw binds it.
- **Contour labels** ([#46](https://github.com/shim9610/figgy/issues/46)).
  No pixel changes. Migration: the public module path
  `data_render::contour_label_atlas`, which exported nothing, no longer
  exists; remove a `use` of it.
- **Stale caches**
  ([#46](https://github.com/shim9610/figgy/issues/46)). Two renderer caches
  could keep a stale result:
  - a panel's contour labels kept the old face after an edit of the
    tick-label face (`bottom_x.label_style.label_font`);
  - a fit commit token (`begin_fit_commit` / `commit_auto_fit_all_if_current`)
    stayed valid across an edit of a `Data`-scaled vector's `factor`, a
    histogram's `baseline` or `orientation`, the series membership of an
    overlay or subplot, a subplot's links or an overlay or subplot axis range,
    so a fit computed before such an edit could be committed on top of it.

  The third, in the browser product, is under
  [Browser product](#release-0190-web). No public API or serialized field
  changes.
- **Annotation revision.** `ChartRenderStamp::needs_annotation_raster_since`
  now reports an annotation raster after a demo load whose items differ, a
  column removal whose replacement config edits the items, and a font
  registration (annotation text is drawn with the fonts). The frame was
  already right in all three cases; only this report lagged.
- **Decorations draw above data on every layer**
  ([#47](https://github.com/shim9610/figgy/issues/47)). A layered document
  drew each panel whole, grid, data and decoration, before the next, so an
  overlay panel's data covered the base panel's axes, tick labels, titles
  and legend (the pressure markers of a twin-axes chart over its left axis)
  and a subplot overlay's data its subplot's, while a single-layer chart
  draws its decoration over its data. The renderer now draws the grid and
  data of every panel in layer order, then the decoration of every panel in
  layer order, on screen (`paint`, `paint_prepared`) and in document
  exports alike; the selection boxes and
  the annotation overlay stay above every decoration. **Behaviour change:**
  overlay and subplot-overlay data no longer covers the base panel's axes and
  labels. A single-layer chart draws the same pixels, and so does
  `draw_chart_panel_columnar`. Several charts passed to one `paint` call are
  ordered the same way: every chart's data before any chart's decoration,
  which changes pixels only where the charts overlap. No API or serialized
  field changes.

- **The bounded group, classified per chart**
  ([#40](https://github.com/shim9610/figgy/issues/40)). The radial
  chart keeps its own renderer, on the shared sinks, title and hit map, with
  a GPU pick; category bars and box plots draw through the bar module and
  radar series through the polar line, area and scatter paths; the three
  legacy renderers and the bounded chrome are removed. Migrations and the
  look changes are under
  [Migrating from the bounded group](#release-0190-bounded-migration).
  - **Radial decorations on the shared sinks and hit map**
    ([#40](https://github.com/shim9610/figgy/issues/40)). The radial
    frame's title, plot area and slice labels are `Selectable<RadialChart>`
    elements of a `HitMap<RadialChart>`, so hit regions, selection boxes,
    drag containment and the drawn highlight match what is drawn. An outside label's leader line
    is a part of the label: it starts at the slice, follows the label's offset
    from its elbow, and is hit and outlined with the text part by part. **Behaviour change:** the selected
    outside label's highlight outlines each text line and the leader line
    instead of one box around the text; a drag is contained on the text it
    moves. `RadialFrame::decorations()` returns the `HitMap<RadialChart>`
    instead of a `DecorationMap`; query it with the chart the frame was prepared
    from. `decoration_at`, `decoration`, `decoration_id`, `decoration_ids`,
    `decoration_bounds`, `decoration_selection_box`, `drag_decoration`,
    `decoration_resize_handle` and `resize_decoration` wrap the trait calls as
    the `DecorationMap` methods did, and
    `BoundedAnnotationFrame::route_active_layer` routes the annotation layer
    over them.
  - **Radial title band.** The radial title is drawn through
    `emit_chart_title_in`, centred in the chart's own title band across the
    canvas. **Behaviour change:** a default title moves about 2 px down (it
    was placed on a fixed baseline); the plot area does not move. A title wider
    than the canvas is drawn clipped instead of refusing the frame with "title
    does not fit"; its hit region, selection box and drag containment are its
    drawn extent intersected with the canvas.
  - **Radial labels draw their stored text.** The radial chart draws
    `RadialSlice::text` as given. **Behaviour change:** `prepare`
    refuses (`RadialError::Invalid`, naming `format_labels`) a chart where a
    slice with a value shows a label without text.
  - **Radial slices are picked on the GPU,** with the draw's own hit rule
    and occlusion. `RadialFrame::hit_test` and `hit_test_at_rest` are
    replaced by `RadialFrame::pick(position)` and `pick_at_rest(position)`,
    which submit the pick and return a `RadialPickTicket`; `resolve().await`
    (natively `resolve_blocking()`) reads the slice back, like the Cartesian
    pick ticket.
  - **Radial label format edits**
    ([#66](https://github.com/shim9610/figgy/issues/66)). Editing
    `label_format`, `label_decimals` or `value_suffix` without writing the
    labels again no longer rebuilds the radial frame, since nothing it draws
    changed.
  - **Categorical axes** ([#40](https://github.com/shim9610/figgy/issues/40)). The four Cartesian axes and the overlay Y axes may be
    categorical (`AxisOptions::categories`). The category labels are the
    side's `AxisLabel` element, placed by the numeric labels' placement in the
    axis' label style, so hover, hit, selection, both drag offsets, the picked
    highlight and the PNG export are the existing ones; the data transform,
    the annotation space and the view state map the category range. The
    renderer applies `validate_categories` and rejects a categorical
    colourbar axis with `InvalidConfig`; a streamed series on a chart with a
    categorical axis is rejected with `InvalidSeriesConfig`. The range
    helpers (`set_*_range`, `auto_fit_*`, view states) leave a categorical
    axis unchanged. With labels "0", "1", … a categorical axis draws pixel
    for pixel what the numeric axis over the same range with a tick at every
    integer draws.
  - **Category bars are drawn**
    ([#40](https://github.com/shim9610/figgy/issues/40)). A
    `CategoryBars` series draws one bar per category, its rectangle placed
    from the positions, the group layout and, for a stack,
    the other series' values. The bars are shaded with their material, and
    per-bar overrides apply (`BarStyleSlotGpu` / `BarStyleOverrideGpu` gain
    the `material` and `finish` lanes, `BAR_STYLE_MASK_MATERIAL`). The typed
    data pick (answered as `PickedData::HistogramBin` with the category
    row), the selection outline and emphasis, `step_selection`, hover, PNG
    export and the overlay and subplot panels work as for histograms. The
    value-axis fit (`Chart::auto_fit_layer_union`,
    `category_bar_value_extent`) covers zero and each column's range for
    grouped bars, `0..100` for percent bars, and for stacked bars
    `[Σ min(0, min_i), Σ max(0, max_i)]` over the value columns' own
    statistics, an upper bound when the series peak in different
    categories. A `PercentStacked` group whose value column's minimum
    statistic is below 0 is refused when drawn or picked, with
    `InvalidSeriesConfig` naming the series and the mode, since a percent
    stack takes only positive shares. Value labels are drawn from
    `labels.text` (below). `bar_groups.bar_gap` is logical pixels, scaled
    with the display config (`Config::scaled`), and `group_width` a share of
    the slot, so a 2x export is the 1x layout doubled.
    A streamed category bar series is rejected with `InvalidSeriesConfig`.
  - **The legacy categorical renderer is removed.** `CategoricalRenderer`,
    `CategoricalFrame` (`bar_rect`, `hit_test`, `decorations`, …),
    `CategoricalError`, `categorical.wgsl` and `categorical_layout.rs` are gone;
    `renderer::categorical` is the model's document module.
  - **Axis crossing.** `AxisOptions::cross_at` moves the axis line and its hit
    area to the value of the perpendicular axis (the ticks, labels and title
    stay at the plot edge)
    (`layout::axis_cross`); a non-finite value is rejected with
    `InvalidConfig`. `None` draws every existing document the same.
  - **Look of a categorical document.** Opened through the reader, a
    document draws with the Cartesian chrome instead of the former bounded
    layout: the data area follows the Cartesian margins (the explicit
    `decorations.data_area` is not carried), the legend is the Cartesian
    legend box in its corner instead of the row below the chart (the bottom
    row legend is gone), the export clear colour replaces the document's
    `background`, and value labels are drawn as described below. The bars
    themselves shade as before: the dominant bar
    colours of the former renderer's and the new exports of the same
    documents are equal for Flat, Enamel and Paper and within 1/255 for
    SatinMetal and 2/255 for Matte, whose grain pattern differs. The
    reader inverts the category axis of a horizontal document, so its first
    category is at the top as before. No export is pixel identical to the
    former renderer's; every difference is the chrome above.
  - **Record and ragged column sources in the pool**
    ([#40](https://github.com/shim9610/figgy/issues/40)). Two
    `ColumnSource` extensions for the box plot:
    a record (`RecordSource { schema, fields }`, a fixed set of named scalar
    fields per row checked by name against a static `RecordSchema` such as
    `BOX_PLOT_RECORD`, at most `MAX_RECORD_FIELDS` = 12) and a ragged column
    (`RaggedSource { values, offsets }`, group `g` being
    `values[offsets[g]..offsets[g + 1]]`). `ColumnPool::upsert_record` / `upsert_ragged` upload the members
    in one transaction and measure
    `RecordStats` (per field: presence, finite range, finite and NaN counts)
    and `RaggedStats` (the values' range and counts, the offsets'
    `non_decreasing` flag, the longest group); a replacement takes a new epoch and frees the old members, and
    `remove_record` / `remove_ragged` delete them. `record(id)` / `ragged(id)`
    return `RecordRef` / `RaggedRef` (member handles), `record_stats` /
    `ragged_stats` the statistics. A schema mismatch, unequal field lengths,
    a non-monotone offsets column and the other rejections are
    `FiggyError::InvalidSeriesConfig` naming the id, with nothing published.
    `Renderer::upsert_record`, `upsert_ragged`, `remove_record` and
    `remove_ragged` (forwarded by `WindowedRenderer`) wrap them as
    `add_columns` wraps a column upload. Records and ragged columns are resident only: upserting onto
    a streamed id, or registering a stream onto a record or ragged id, is an
    `InvalidSeriesConfig` that names the limitation. Columns, records and
    ragged columns share one id space; a member column (internal id) cannot be
    inserted, replaced or removed as a column (`ReservedColumnId`) and a series
    cannot reference it. No serialized field changes; the
    additions are API only.
  - **Box plots are drawn**
    ([#40](https://github.com/shim9610/figgy/issues/40)). A `BoxPlot`
    series draws one box per category: its body, shaded with its material
    and notched as before, the whiskers, caps and median, the mean and the
    outliers, all read from the record and outlier columns.
    The parts' styles are three slots of the bar style map
    (`PrimitiveStyle::from_box_plot`, `create_bar_style_map_with_slots`, the
    `BAR_STYLE_MASK_FILL`, `_BORDER_*`, `_GAP` and `_WIDTH_RATIO` masks) and
    the per-box overrides its override rows (`row * 3 + part`).
    `ColumnCategoryBarLayer` gains `vertices`. The typed data pick (answered
    as `PickedData::HistogramBin` with the category row) tests the body, the
    whisker, cap and median strokes, the mean and every outlier of the box,
    each answering its box; the selection outline (an inside ring around the
    drawn body, the notch included) and emphasis, `step_selection` (the
    boxes, not the outliers), hover, PNG export and the overlay and subplot
    panels work as for category bars. The value-axis fit
    (`Chart::auto_fit_layer_union`, `box_plot_value_extent`) covers the
    statistics of every value field of the records (all but
    `sample_count`) and of the outlier columns, hidden means and outliers
    included as before.
    **Unordered statistics are clamped, not rejected**: the renderer no
    longer checks the order the former renderer checked. The body spans `min(q1, q3)..max(q1, q3)`, the median
    is clamped into it, the stems run from `min(whisker_low, body low)` and
    to `max(whisker_high, body high)`, a notch needs both CI endpoints, and a
    row with a missing required field draws nothing. A `BoxPlotChart` still
    validates the order, so a document drawn through the reader draws as
    before. A streamed box plot series (or a streamed record or outlier id)
    is rejected with `InvalidSeriesConfig`, and a polar chart rejects box
    plots.
  - **The legacy box plot renderer is removed.** `BoxPlotRenderer`,
    `BoxPlotFrame` (`hit_test`, `part_rect`, `box_rect`, `plot_rect`,
    `decorations`, …), `BoxPlotPick`, `BoxPlotPart`, `BoxPlotError`,
    `boxplot.wgsl` and `boxplot_layout.rs` are gone; `renderer::boxplot` is the
    model's document module. The `boxplot_editor` example is removed;
    `boxplot_gallery` draws through the reader.
  - **Look of a box plot document.** Opened through the reader, a document
    draws with the Cartesian chrome instead of the former bounded layout:
    the data area follows the Cartesian margins (the explicit
    `decorations.data_area` is not carried), the legend is the Cartesian
    legend box in its corner, the export clear colour (transparent in the
    gallery) replaces the document's `background`, a selected box draws the
    Cartesian inside outline, an unfilled outlier is the marker's 1.5 px ring
    (formerly at most 1.2 logical px inside the marker), and value labels are
    drawn as described below. The boxes
    themselves shade as before: the dominant box
    colours of the former renderer's and the new exports of the same
    documents are equal. No export is pixel identical to the former
    renderer's; every difference is the chrome above.
  - **Categorical polar angle axis**
    ([#40](https://github.com/shim9610/figgy/issues/40)). A categorical
    angle axis places category `i` at `i / n` of the turn or sector; a
    numeric axis draws pixel-identically. The polar axes
    draw a categorical axis' spokes at the categories with
    `categories[i].label` as spoke labels (an empty label draws nothing and
    registers nothing), the rings at the radius majors and no minor angle
    ticks, and a `Polygon` grid as chords between the category spokes. Hover,
    click selection, decoration drag (the ring labels along the ray, the
    spoke labels along their spokes, the ray turning), the plot area, the
    annotation layer, subplots and PNG export follow the polar rules
    unchanged.
  - **Radar series are drawn**
    ([#40](https://github.com/shim9610/figgy/issues/40)). A `Radar` series
    draws as a closed polar line, its fill to the inner ring (on a full
    circle; a sector leaves the closing wedge unfilled) and its vertex
    markers, all from the two columns. Picks include
    the closing segment and the closed fill, with markers over the outline
    over the fill, and answer `PickedData::Point` with the category row as
    `point_index`; a picked vertex draws the picked ring. The radius-axis fit
    (`auto_fit_layer_union`) covers the value columns. A radar series is
    drawn in the precise draw style only; a radar series on a rectangular
    chart, a numeric angle axis, an `Arc` interpolation or
    columns that do not hold one value per category are
    rejected with `InvalidSeriesConfig`, and a streamed radar series with
    "radar series require GPU-resident columns; streamed sources are not
    supported".
  - **The legacy radar renderer is removed.** `RadarRenderer`, `RadarFrame`
    (`hit_test`, `part_rect`, `vertex_position`, `plot_rect`, `plot_circle`,
    `decorations`, …), `RadarPick`, `RadarPart`, `RadarError`, `radar.wgsl`,
    `radar_layout.rs` and its `polygon_distance` are gone, with the bounded
    decoration helpers only they used; `renderer::radar` is the model's document
    module. The `radar_editor` example is removed; `radar_gallery` draws through
    the reader.
  - **Look of a radar document.** Opened through the reader, a document draws
    with the polar chrome instead of the former bounded layout: the plot is
    the polar circle inside the Cartesian margins (the explicit
    `decorations.data_area` is not carried), the legend is the Cartesian
    legend box, the export clear colour replaces the document's
    `background`, the ring labels are the radius tick labels on the ray, a
    picked vertex draws the picked ring instead of the brightened series,
    the ring labels include the centre's `0`, and value labels are drawn as
    described below. The polygons, fills and
    markers themselves keep their places. No export is pixel identical to
    the former renderer's; every difference is the chrome above.
  - **Value labels are drawn**
    ([#40](https://github.com/shim9610/figgy/issues/40)). Category bar, box
    plot and radar series draw their value labels again: each series'
    `labels.text` strings, in the value axis' tick label face and size at
    the render scale and its colour (the radius axis' for a radar series;
    white inside a dark bar), at the bar end (outside, inside, or `Auto`:
    outside grouped bars, inside stack segments that fit), past the top of
    the box (its high whisker, mean, notch and outliers), or outside the
    radar vertex along its spoke, as the former charts placed them, moved by
    `labels.offsets`. A radar series' `Emphasized` labels draw while it has
    a selected vertex or label. An empty string draws nothing; labels never
    displace each other (thinning the category axis is the only thinning).
    Labels are drawn after every series' picked highlights of their panel.
    A label that would cross the data area's edge past its anchor goes to
    the other side of it (inside the bar's end, below the box's top, inward
    along the radar spoke), for the draw and the pick alike; what still
    overflows is clipped to the data area.
  - A label is a typed pick target: `pick_chart_data` answers
    `PickedData::ValueLabel { source_id, series_id, category_index,
    distance_px }` within the pick distance of its selection box, with a
    paint order after every series of the panel, so it wins every tie
    against the data under it. A
    selected label (`PickedDataRef::ValueLabel`) draws its selection box
    around its frame, the decorations' selection policy (`SELECTION_PADDING`,
    `SELECTION_STROKE_WIDTH`, `SELECTION_COLOR`). PNG export bakes the atlas
    at the export scale; labels of overlay and subplot series draw and pick
    in their panels.
  - **Bounded leftovers removed**. `decoration::DecorationMap`, which
    had no constructor left after the radar renderer, and
    `BoundedAnnotationFrame::hit_test_active_layer`, which took one, are
    removed; the radial frame answers through `HitMap<RadialChart>` and
    `route_active_layer`. So is the annotation underlay path no chart reached:
    `FrameBackground` (`Opaque`, `HostClear`), `RadialRenderer::set_background`
    and `background`, `RadialFrame::background`,
    `BoundedAnnotationFrame::draw_underlay` and `draws_underlay`, and the
    radial export's host-clear branch. The radial chart has no value axes, so
    a span on it was always skipped with a warning; it draws its frame with
    its opaque background and the annotations above it, as before. The
    `decoration`
    module keeps the interaction guide; `BoundedAnnotationFrame` keeps its
    name. The `bounded_titles` example is `radial_titles`. The radial pixels
    and picks are unchanged.
- **Adaptive log-axis labels**
  ([#42](https://github.com/shim9610/figgy/issues/42),
  [#58](https://github.com/shim9610/figgy/issues/58)). On an axis
  with `log_ticks: Adaptive` the tick-label pruning first demotes crowded
  labels to the next sparser ladder, 1..9 → 1, 2, 5 → decades, while at
  least two labels remain, then thins what is left by the existing 1, 2, 5,
  10… stride ("every n-th decade"). The half-em gap and the box test are
  unchanged, so the labelled set is the same at every output scale; the
  ticks and grid lines are not thinned. The polar ray and the colourbar
  labels go through the same pruning. An adaptive axis raises no
  `RenderWarning::LogDecadeStepAdjusted`, as calendar ticks raise no spacing
  warning. Under the default `Decades` policy every label, pixel and warning
  is unchanged. Streamed charts accept the policy (axis chrome only). The
  playground's chart panel has "adaptive log X" and "adaptive log Y"
  switches, and the `LogAxes` catalogue scene draws its energy axis, which
  spans under one decade, logarithmic with the adaptive policy (1..9 ladder,
  Decimal labels).

- **SVG and PDF export** ([#48](https://github.com/shim9610/figgy/issues/48),
  [#58](https://github.com/shim9610/figgy/issues/58)). Additive API:
  `Renderer::export_svg(source, options) -> String` and
  `export_pdf(source, options) -> Vec<u8>`, awaited or as the native
  `export_svg_blocking` / `export_pdf_blocking`, and
  `RadialRenderer::export_svg(chart, size, options)` / `export_pdf` with the
  same blocking forms. `ExportOptions::with_clear` writes the clear colour as
  a background rectangle; a vector export renders the whole document, so
  `ExportScope::Panel` is refused. The
  decorations are vector content matching the PNG export: strokes with the
  raster's widths, width floors, dashes and sketch curves, text as glyph
  outlines (no font embedded; the text is not searchable), the annotation
  layer, polar chrome. The data layer is drawn by
  the GPU, so each panel group (a chart and its overlays, each subplot) is one
  image of its data areas, the PNG export's own pixels; the colourbar ramp and
  the Milkyway backdrop are images too. The SVG's `viewBox` is in physical
  pixels and its size, like the PDF page, the logical size in points
  (1 px = 0.75 pt); `scale` is clamped as for the PNG, and a streamed source
  is rejected with `ColumnNotResident`.
  - **Documented omissions**: the Milkyway glow is raster-only and not
    drawn; no selection box is drawn (as in the Cartesian PNG; the radial PNG
    draws the selected decoration's box, its SVG and PDF do not); the radial
    export draws every inside label above every slice, where the PNG can hide
    one under a lifted neighbour.
  - **New direct dependency**: `flate2 = "1"` (1.1.10, MIT OR Apache-2.0),
    already in the lockfile through `png`; `Cargo.lock` gains only the
    renderer's dependency line.

- **Broken axes** ([#200](https://github.com/shim9610/figgy/issues/200)).
  The renderer draws `AxisOptions::breaks` in both styles.
  `ScatterTransform` gains `breaks: [[f32; 4]; 6]` and `break_info: [f32;
  4]` (the struct grows from 176 to 288 bytes, `PickQueryParamsGpu` from
  592 to 704). Under `Continuous` the data is placed through the cuts;
  under `Panels` each shifted piece is drawn on its own, so a mark crossing
  a gap keeps its own slope in each piece. In both styles the data (fills,
  bodies, picked highlights and value labels, on screen and in exports) is
  drawn once per piece, clipped to it, so nothing is drawn in a gap. A pick
  whose cursor is in a gap answers nothing. Streamed sources on a broken
  axis are refused (`RuleKind::StreamedBreak`). Editing the cut ranges,
  style or gap redraws the data; editing the mark or frames redraws only
  the axes. Migration: a `ScatterTransform { .. }` literal adds
  `breaks: NO_BREAKS` and `break_info: NO_BREAK_INFO`
  (`data_render::NO_BREAKS`, `NO_BREAK_INFO`).

- **Energy-level (Grotrian) diagrams** ([#203](https://github.com/shim9610/figgy/issues/203)).
  An `EnergyLevels` series is drawn on the CPU into one panel-sized
  texture, in logical pixels at the series' display scale, and composited
  over the data after every picked highlight, per data piece. A typed data
  pick answers for it on the CPU over the drawn placement (a level as a
  `HistogramBin`, a transition as a `Point`, a label as a `ValueLabel`
  naming its `part`), and `PickedData::ValueLabel` gains `part`. A subplot
  nested in its parent's data area (an inset) is drawn after every other
  panel, and a base-layer pick inside it answers for the inset. A
  streamed display refuses the series (`RuleKind::StreamedEnergyLevels`).
  The SVG and PDF exports write it as vector content (#234). New
  `nist_grotrian` example: a std-only NIST ASD CSV parser over bundled He
  I exports. Migration: a `PickedData::ValueLabel { .. }` literal adds
  `part: None`; a `SeriesLayers` literal adds `energy_levels: None` (or
  starts from `SeriesLayers::empty()`).

- **Grotrian diagrams at atlas scale** ([#205](https://github.com/shim9610/figgy/issues/205)).
  Each inset is painted as one unit (data, chrome, highlights) in the tree
  order of `layout::inset_paint_order`: after the panel it is nested in and
  before that panel's next sibling, so an inset drawn on top takes the
  pointer. A base-layer pick (`pick_chart`, `pick_chart_data`) whose cursor
  lies in a subplot's frame runs on that subplot (`Config::subplot_at`), as
  if it were the active layer. `Equal` and `Weights` break sizing,
  staggered category labels, per-piece ticks, level bands and the label
  layout are drawn, picked and exported. New `Renderer::hold_chart_display(id,
  hold)`: while held, the document keeps the display scale and the position
  of its parent chart it had when the hold began, so a subplot dragged past
  the document's edge does not rescale the page under the pointer; the
  release fits the document to the surface again. The `nist_grotrian_gallery`
  example draws He I, Ar I, Cu I and U I from trimmed NIST exports, as the
  playground's `EnergyLevelsAr`, `EnergyLevelsCu`, `EnergyLevelsU` and
  `EnergyLevelsArAll` scenes. The display or export scale reaches the chrome
  emit: new
  `Renderer::create_chart_view_at(chart, panel_rect, scale)` and
  `Renderer::refresh_axis_with_selection_at(view, chart, panel_rect,
  selected, scale)` take the scale a placed or exported chart's pixels
  carry, and the view keeps it for `refresh_axis` /
  `refresh_axis_with_selection`; `create_chart_view` and the plain refresh
  stay at scale 1. `axis_render::try_raster_chart_layer_to_rgba_with_selection_at`
  is the CPU raster at a scale. The export and the vector export pass their
  scale, the web wrapper its display scale, and the playground its display's,
  so a broken axis' piece frames (`frame_each_panel`) are crisp at 1x and
  2x is 1x doubled; the Grotrian scenes draw their pieces framed.

<a id="release-0190-web"></a>

### Browser product (`figgy` 0.16.0)

- **Release fixes to the web API** (found in the 0.19.0 release audit). The betas carried no compatibility promise for these names; they are listed so a page written against a beta can follow.
  - `FiggyChart.createWithOptions(canvas, options?)` takes `{ shaders?, onProgress? }`: the progress option is camelCase like every other option object. The beta key `on_progress` is now refused like any unknown key (`code` `"invalid_options"`), and the beta's `.d.ts`, which declared `on_event` and an index signature, matches what the call accepts. `FiggyInitProgressEvent` (`{ scope, stage, phase }`) and `FiggyInitProgressCallback` type the callback of `createWithProgress`, `prewarmAllWithProgress` and `onProgress`, and the element's `figgy-init-progress` event. **Migration:** `{ on_progress: cb }` → `{ onProgress: cb }`; `<figgy-chart>` already passes the new key.
  - The generated `.d.ts` marks optional arguments optional: `validateConfig(config, series?)`, `convertCategoricalDocument` / `convertBoxplotDocument` / `convertRadarDocument(document, options?)`, `setCategoricalDocument` / `setBoxplotDocument` / `setRadarDocument(document, options?)`, `ColumnTransaction.setState(config, series?)`, `inspectDocumentLayout(config?, surfaceWidth?, surfaceHeight?)`, `fitLayout(sources?)` and `createWithOptions(canvas, options?)`. Runtime behaviour is unchanged.
  - Narrower input types: `addCornerNote(text, corner: FiggyNoteAlign)`, `convertAnnotationAnchor(item, anchorKind: "Data" | "Ratio")` and `createWithProgress(canvas, onEvent: FiggyInitProgressCallback)`. The values each call accepts are unchanged.
  - `FiggyChromeTheme` declares the theme's `typeface` (`FiggyTypeface`: `title`, `heading`, `text`, `tick_labels`), which the dashboard families write; the TypeScript samples cover all six theme families.
  - One code for an id already taken: a column id the pool already holds throws `code` `"duplicate_id"`, as a record, ragged or triangle id that is a registered column does (it was `"duplicate_column"` in the betas). `no_font` carries the font `role` it names (`"sans"`, `"math"` or `"handwritten"`).
  - Documentation: the error code table of `crates/renderer/WASM.md` lists every code the wrapper throws (layout queries, chunked uploads, TeX, subplot scopes and text modes, colour arguments, anchors and the fallback codes `theme_error`, `radial_error`, `pool_error`, `renderer_error` and `readiness`), and the wrapper's output string unions (error codes, pick kinds, pipeline failure kinds, theme kinds, render types, shader sets) are documented to gain members in minor and patch releases, so a host keeps a default branch. The browser README documents the dashboard families, the `font-dashboard` feature and monotonic line fills.

- **The `dashboard-dark` theme** ([#530](https://github.com/shim9610/figgy/issues/530)). `applyTheme("dashboard-dark")` and `themeNames()` include the new family, the radial chart's too; `dashboard` draws its new light look.

- **The `dashboard` theme and the optional Figgy Dashboard Sans** ([#527](https://github.com/shim9610/figgy/issues/527)). `applyTheme("dashboard")` and `themeNames()` include the new family, the radial chart's too. The new Cargo feature `font-dashboard`, off by default, forwards to the renderer's and bundles Figgy Dashboard Sans; without it the theme's texts draw in the default face; a page that registers the font files with `registerFont` gets Regular and Bold under `"Figgy Dashboard Sans"`, while the Medium and SemiBold names need the feature.

- **Dewdrop Pen in sketch charts** ([#525](https://github.com/shim9610/figgy/issues/525)). The wrapper keeps the renderer's default features, so it bundles Liberation Sans, New Computer Modern Math and Dewdrop Pen v0.105 (which replaces Comic Neue) as before; sketch charts draw their text in Dewdrop Pen, an italic segment in its italic face. `FiggyError::NoFont` maps to the `code` `no_font`; with the bundled fonts it does not occur. `LICENSE` carries the Dewdrop Pen MIT notice instead of the Comic Neue one.

- **Renderer ergonomics** ([#498](https://github.com/shim9610/figgy/issues/498)). The wrapper moves to the renderer's chart handles and options structs; no JS method, wire form or existing error `code` changes. A renderer refusal of a pick before the chart's first frame throws `code` `not_prepared`; the element and `FiggyChart` draw before they pick, so a page does not see it.
- **Web API overhaul, part 1** ([#499](https://github.com/shim9610/figgy/issues/499), items 1, 3, 4 and 5; part of [#495](https://github.com/shim9610/figgy/issues/495)).
  - Every value `FiggyChart`, `FiggyBoundedChart`, the column upload handles, the free functions and `<figgy-chart>` throw or reject with is an `Error` with a stable snake_case `code`. A rule refusal's code is its `RuleKind::code` variant name in snake case (`AxisBoundsOrder` is `axis_bounds_order`), on a thrown `Error` and in a `validate_config` report alike; JSON that does not parse is `json`; the wrapper's own checks name the kind of refusal (`invalid_argument`, `not_found`, `stale`, `wrong_kind`, `internal`, ...); renderer errors take a code per `FiggyError` variant. [WASM.md](crates/renderer/WASM.md#error-codes) lists them. Extra error fields are snake_case.
    - **Migration:** a host that read a thrown string (`typeof error === "string"`, `String(error)`) reads `error.message` and branches on `error.code`. A host that compared a rule's code with its Rust name compares the snake_case form: `error.code === "AxisBoundsOrder"` → `error.code === "axis_bounds_order"`, `"MonotonicGeneralChart"` → `"monotonic_general_chart"`, and the same for `validate_config`'s `errors[i].code`. The byte fields of a memory refusal are renamed: `requestedBytes` → `requested_bytes`, `limitBytes` → `limit_bytes`, `largestFreeBytes` → `largest_free_bytes`, `totalFreeBytes` → `total_free_bytes`; a column transaction error's `requested` / `limit` are gone (read `requested_bytes` / `limit_bytes`). An annotation refusal's `rule` field is the rule's snake_case code. `<figgy-chart>`'s own errors carry `busy`, `not_ready` and the other codes, and a cancelled operation rejects with an `Error` whose `name` is `"AbortError"` and `code` `"aborted"` instead of a `DOMException` (`error.name === "AbortError"` still holds).
  - `<figgy-chart>` takes and returns objects. Every config, series, annotation, document, option, layer, scope and picked-data argument is a plain value, and JSON text is refused with `code` `invalid_argument`; every result the kernel hands back as JSON text comes back parsed. The raw `FiggyChart` keeps its JSON text.
    - **Migration:** `element.set_config(JSON.stringify(config))` → `element.set_config(config)`, `JSON.parse(element.get_config())` → `element.get_config()`, and the same for `set_series` / `get_series`, `set_picked_data`, `set_colorbar_axis`, `set_active_layer`, `set_monotonic_document` (which accepted both), `fit_config` / `fit_y_axes_config` / `fit_config_scoped`, `inspect_streaming_capabilities`, `inspect_document_layout`, `annotation_preview`, `convert_annotation_anchor` and a column transaction's `set_state`. `panel_at`, `data_area_rect`, `legend_entry`, `render_warnings` and `await selection_details()` return objects: drop the `JSON.parse`.
  - `<figgy-chart>` forwards what hosts reached through `element.kernel`, through its busy gate and mutation path: the annotation layer (`annotations`, `add_annotation`, `set_annotation`, `remove_annotation`, `drag_annotation`, `hit_annotation`, `annotation_handle`, `annotation_vertex`, `add_corner_note`, `select_annotation`, `selected_annotation`, `set_annotations_visible`, `annotation_warnings`, `pointer_to_anchor`), `set_categorical_document` / `set_boxplot_document` / `set_radar_document`, `register_record` / `register_ragged` / `register_triangles` / `remove_triangles`, `set_snap_modifier`, `decoration_bounds`, `auto_fit_subplot`, `zoom_view`, `press_feynman`, `press_range_link`, `press_energy_label` and `set_link_exit_offset`. The element holds the snap modifier while Alt (Option) is down on a pointer event; `set_snap_modifier(true)` holds it regardless of the key until the host passes `false`.
    - **Migration:** `element.kernel.add_annotation(JSON.stringify(item))` → `element.add_annotation(item)`, `JSON.parse(element.kernel.set_radar_document(JSON.stringify(doc)))` → `element.set_radar_document(doc)`, and likewise for the other calls. A host that called `element.kernel.set_snap_modifier(event.altKey)` from its pointer handlers drops the call.
  - The streaming protocol between `figgy-chart.js` and the kernel is internal. Its 22 kernel methods have underscore-prefixed JS names (`request_auto_streaming_chart` → `_request_auto_streaming_chart`, `auto_stream_chart_step`, `request_resident_stream_handoff`, `auto_stream_chart_request_ranges`, `auto_stream_chart_submit_ranges`, `begin_streaming`, `stream_step`, `cancel_streaming`, `cancel_streaming_and_wait`, the selection and operation range calls, the chunk budgets, `streaming_gpu_ready`, `request_stream_auto_fit`, `begin_stream_export` and `finish_stream_export`), and the element no longer exposes `request_auto_streaming_chart`, `auto_stream_chart_step`, `request_resident_stream_handoff`, `auto_stream_chart_request_ranges`, `auto_stream_chart_submit_ranges`, `begin_streaming`, `stream_step` or `cancel_streaming`. Streaming behaves as before. The never-read `pending_latest` getters of the streaming step and request results are removed. `load_demo` and `wait_submitted_work` are built only with the new `debug-api` feature, and the element no longer has `load_demo`.
    - **Migration:** stream with `render_chart` / `render_streaming_chart`. A raw `FiggyChart` host that drove the protocol itself calls the underscore names, which may change without notice. Build with `wasm-pack build crates/web -- --features debug-api` for `load_demo` and `wait_submitted_work`.
- **Web API overhaul, part 2** ([#499](https://github.com/shim9610/figgy/issues/499), items 2 and 6–11; part of [#495](https://github.com/shim9610/figgy/issues/495)). Every export of the `figgy` package, `FiggyChart`, `FiggyBoundedChart`, the column upload and transaction handles, the free functions and `<figgy-chart>`, now has one vocabulary: camelCase names, objects in and out, option objects instead of long positional lists, ids instead of indexes, and string unions for named presets. Tests: every `*_browser` target, `tests/figgy-chart.test.mjs`, `tests/typescript.test.mjs` and the native `typescript_samples` test.
  - **camelCase names (item 6).** Every exported method, free function, getter and parameter has a camelCase JS name, and the snake_case names are gone. The rule is mechanical: split at `_` and capitalize every word after the first. The streaming protocol's internal methods keep their leading underscore. `<figgy-chart>`'s methods, properties and option keys follow the same rule.

    | Before | After |
    |---|---|
    | `set_config`, `get_config`, `set_series`, `get_series` | `setConfig`, `getConfig`, `setSeries`, `getSeries` |
    | `pick_point`, `pick_data`, `hit_test`, `step_selection`, `selection_details` | `pickPoint`, `pickData`, `hitTest`, `stepSelection`, `selectionDetails` |
    | `on_press`, `on_move`, `on_release`, `set_snap_modifier` | `onPress`, `onMove`, `onRelease`, `setSnapModifier` |
    | `export_png`, `export_png_with_background`, `export_svg`, `export_pdf` | `exportPng`, `exportPngWithBackground`, `exportSvg`, `exportPdf` |
    | `register_column_f32`, `register_column_f64`, `register_columns_f32`, `register_columns_f64`, `begin_column_upload`, `begin_columns_transaction` | `registerColumnF32`, `registerColumnF64`, `registerColumnsF32`, `registerColumnsF64`, `beginColumnUpload`, `beginColumnsTransaction` |
    | `set_categorical_document`, `convert_categorical_document` (and the box plot and radar forms) | `setCategoricalDocument`, `convertCategoricalDocument` |
    | `set_monotonic_document`, `set_monotonic`, `append_monotonic`, `resize_monotonic` | `setMonotonicDocument`, `setMonotonic`, `appendMonotonic`, `resizeMonotonic` |
    | `default_config`, `validate_config`, `normalize_config`, `auto_layout`, `rich_text_from_tex`, `color_cycle_css` | `defaultConfig`, `validateConfig`, `normalizeConfig`, `autoLayout`, `richTextFromTex`, `colorCycleCss` |
    | `_request_auto_streaming_chart`, `_stream_step`, `_begin_stream_export` (internal) | `_requestAutoStreamingChart`, `_streamStep`, `_beginStreamExport` |
    | `max_distance_px`, `source_revision` (parameters) | `maxDistancePx`, `sourceRevision` |

    Every other name follows the same rule; [WASM.md](crates/renderer/WASM.md#typescript-return-types) has the full list by area.
  - **Objects in and out (item 2).** Every JSON-shaped argument and result is a plain value: configs, series lists, annotations, documents and their reports, picks and hits, layers, scopes, colors, areas, insets, warnings, status reports, the radial chart's document and the free functions' inputs and outputs. A JSON string where an object belongs is refused with `code` `invalid_argument`. Text stays only for the document round trip: `getConfigJson()` / `setConfigJson(text)`, `getSeriesJson()` / `setSeriesJson(text)` and the radial chart's `getDocumentJson()` / `setDocumentJson(text, width, height)`. Hand-written TypeScript declarations ship with the package: `figgy-types.d.ts` is spliced into the generated `figgy.d.ts`, and `figgy-chart.d.ts` declares `<figgy-chart>`, its handles and its events. A test compiles them with `tsc --strict` against `defaultConfig()`, every series kind's defaults and real outputs.
  - **`version` in documents (item 7).** A config and each series are written with a top-level `"version": 1` as their first key; documents without it read as the current version, so every earlier document parses as before, and a document saved once re-serializes byte for byte. A version past the current one, `0`, or a non-number is refused with `code` `json` ("unsupported document version"). A subplot's nested config carries no version. The Rust types and their enum encoding are unchanged; `figgy_model::DOCUMENT_VERSION` names the version. [SCHEMA.md](crates/web/SCHEMA.md#document-version) documents the key.
  - **Option objects (item 8).** `configureStreaming(limits)` takes `{ maxActiveCharts, maxInFlightChunks, maxColumnsPerChunk, maxChunkInputBytes, maxInFlightGpuBytes }`; `beginColumnUpload(column)` and a transaction's `stage(chart, column)` take `{ id, length, encoding, sourceRevision?, maxChunkBytes? }`; `setMonotonic(source, range)` takes `{ group, start, interval, data, stride?, columns? }`; `appendMonotonic(samples, options)` takes `{ group, data }` and `{ sliding?, stride?, columns? }`; `richTextFromTex(tex, { fontSize?, font?, color? })`; `setClearColor({ r, g, b, a })`; `setSubplotArea(index, { x, y, width, height })`. `add_line_series` is removed.
  - **Annotations by id (item 9).** `setAnnotation`, `removeAnnotation`, `dragAnnotation`, `annotationHandle`, `annotationVertex` and `selectAnnotation` take the annotation's id; `addAnnotation` and `addCornerNote` return it, and `hitAnnotation` and `selectedAnnotation` answer it. An item added without an id gets a fresh one (`"annotation-<n>"`). `annotationWarnings()` entries carry the skipped item's `id` beside its `index`. `annotation_index` and `select_annotation_by_id` are removed. The ids `hitTest` answers are documented in [WASM.md](crates/renderer/WASM.md#typescript-return-types).
  - **String unions (item 10).** `ColorCycle` and `AxisPreset` are string unions (`"Balanced"`, `"Classic"`, ..., `"Box"`, `"Open"`, ...), not numeric enums; an unknown name is refused with `code` `invalid_argument`.
  - **`FiggyBoundedChart` shares the vocabulary (item 11).** Its pointer and hit coordinates are physical canvas pixels, as `FiggyChart`'s are; its document is an object; it takes `onPress` / `onMove` / `onRelease` for decoration and annotation drags (snapping inside the gesture as before); `hit_decoration` is `hitTest`, `drag` is `dragDecoration`, and its errors carry the same codes.
  - **Migration:** rename calls by the table. Drop `JSON.stringify` around arguments and `JSON.parse` around results, or use the `*Json` text forms where a string is wanted. `chart.add_line_series(id, x, y, width, label)` → push a line series onto `chart.getSeries()` and `chart.setSeries(list)`. `chart.configure_streaming(a, b, c, d, e)` → `chart.configureStreaming({ maxActiveCharts: a, ... })`; `chart.set_clear_color(r, g, b, a)` → `chart.setClearColor({ r, g, b, a })`; `begin_column_upload(id, length, encoding, rev, max)` → `beginColumnUpload({ id, length, encoding, sourceRevision: rev, maxChunkBytes: max })`; `set_monotonic(group, start, interval, data, range, stride, columns)` → `setMonotonic({ group, start, interval, data, stride, columns }, range)`; `rich_text_from_tex(tex, size, font, r, g, b, a)` → `richTextFromTex(tex, { fontSize: size, font, color: { r, g, b, a } })`. An annotation index becomes its id: `set_annotation(i, json)` → `setAnnotation(id, item)`, `select_annotation_by_id(id)` → `selectAnnotation(id)`. `ColorCycle.Balanced` → `"Balanced"`, `AxisPreset.Box` → `"Box"`. A `FiggyBoundedChart` host passes physical canvas pixels (`event.offsetX * devicePixelRatio`) and replaces `begin_drag` / `drag` / `end_drag` with `onPress` / `onMove` / `onRelease`. A Rust host of the wasm types passes `JsValue` objects (`js_sys::JSON::parse`). In `figgy-model`, `Config` and `SeriesConfig` gain associated functions `serialize(&value, serializer)` and `deserialize(deserializer)` (serde's `remote = "Self"`), which read and write the body without `version`; method calls and `serde_json` still go through the `Serialize` / `Deserialize` impls, but a path call `Config::serialize(&config, s)` now names the associated function, so write `serde::Serialize::serialize(&config, s)` there.
- **`render_warnings()` reports mismatched legend symbols** ([#483](https://github.com/shim9610/figgy/issues/483)): `{ kind: "LegendSymbolMismatch", legend, entry, series_id, reason, message }`, with `legend` the legend's `Config` path (`"legend"`, `"overlays[0].legend"`, `"subplots[1].config.legend"`) and `reason` one of `UnknownSeries`, `ColorDiffers` and `MarkDiffers`. Tests: `render_warnings_are_structured` (`src/lib.rs`).
- **Web wrapper fixes before the release** ([#468](https://github.com/shim9610/figgy/issues/468)).
  - `remove_column` edits the chart the kernel shows. On a monotonic chart it used to write the monotonic document onto the hidden general chart; now the monotonic chart's document loses the legend rows of the removed series through its editor, and the general chart keeps its own document, its legend following its own cascade. `load_demo` refuses a monotonic chart (call `clear_monotonic_document` first).
  - Every streamed call refuses a monotonic chart: `begin_streaming`, `stream_step`, `auto_stream_chart_step`, `auto_stream_chart_request_ranges` / `_submit_ranges`, `stream_selection_request_ranges` / `_submit_ranges`, `set_stream_chunk_budget`, the stream operation range calls and budget, `register_streaming_columns`, `replace_streaming_columns`, the `_column_sources` variants, `demote_auto_resident_columns`, and `request_stream_auto_fit` when the chart reads a streamed column (rule 8, M5).
  - `clear_monotonic_document` and a document load that ends a monotonic chart place the general chart on the surface again, so a resize made while the monotonic chart was shown no longer leaves it drawn (and picked) at the old size.
  - `set_series` on a monotonic chart takes monotonic series before their group's first `set_monotonic`; on the general chart it refuses them with `code` `MonotonicGeneralChart` instead of an unregistered-column message.
  - A monotonic chart takes no Feynman series: `set_monotonic_document` and `set_series` on a shown monotonic chart refuse one with `code` `MonotonicFeynman`. A Feynman drag or `place_feynman_vertices` therefore always edits the general chart, never a hidden one.
  - The annotation selection ends when the annotation list it indexed is replaced: `set_config` or a column transaction's state with another number of annotations or another id at some index, and every document load (`set_categorical_document` and the other families). An edit of an item's content keeps it.
  - `ColumnUploadHandle.commit(chart)` on another chart throws `"stale"` and closes the handle, as documented.
  - `set_clear_color` reads a non-finite component (NaN, ±Infinity) as 0.
  - `add_line_series` on an existing scatter, stem or error-bar series keeps its marker colour.
  - A monotonic call whose transfer chunk cannot be allocated is refused; it used to reduce nothing from the data and report success. A monotonic source's `columns` must be an array or a typed array; a number used to read as that many zeros.
  - `resize` and `resize_monotonic` refuse a side past the device's `max_texture_dimension_2d` before anything changes (a negative JavaScript number arrives as a huge `u32`), and a surface reconfiguration that fails puts the display back on the surface it still has.
  - `on_press` ends a Feynman part drag whose release never came.
  - `<figgy-chart>` forwards `selection_details()` (holding the operation gate while the readbacks are pending, so frames and pointer edits wait instead of racing it) and `step_selection(dx, dy)`, and its column upload and transaction wrappers forward `free()`.
  - `<figgy-chart>`: a canvas size change while the element is busy on a monotonic chart dispatches nothing and leaves the canvas as it is; one `figgy-resize` with `monotonic: true` follows when the operation settles. Both monotonic events report `cssWidth` / `cssHeight` as the element measured them.
  - `timestamp-demo.html` defers its edits while the chart is busy instead of throwing during a PNG export.
  - `crates/web` builds its wasm unit tests again (`cargo build -p figgy --target wasm32-unknown-unknown --lib --tests`).
  - **Migration:** a host that streamed while a monotonic chart was shown calls `clear_monotonic_document()` first; such calls used to drive the hidden general chart. A host that passed a non-finite clear colour component gets 0 for it. A host that kept an annotation index across `set_config` or a document load selects again by `select_annotation_by_id`. A host that relied on the second, non-monotonic `figgy-resize` during a busy monotonic operation answers the single `monotonic: true` event. A host that called `element.kernel.selection_details()` or `element.kernel.step_selection()` calls the element's methods. A host that passed `columns` as a number passes an array. A host that showed a Feynman series on a monotonic chart draws it on a general chart.

- **`auto_fit_all` fits stacked category bars to their actual stacks** ([#466](https://github.com/shim9610/figgy/issues/466)). A stacked group's value axis now spans the largest positive and the smallest negative per-category stack, measured on the GPU and read back as two values, so A = (100, 1) and B = (1, 100) fit 0–101 instead of 0–200; the fit resolves asynchronously. Its pipeline compiles on the first stacked fit (`auto_fit_all` or `ensure_extent_engine`, through `createComputePipelineAsync`), never on a draw. Grouped bars and percent stacks fit as before, now also in `auto_fit_all`. The synchronous `fit_ranges`, `fit_config` and the categorical document reader cannot wait for a readback and keep the bound of the columns' statistics. Test: `auto_fit_all_fits_stacked_bars_to_their_actual_stacks` (`auto_fit_all_browser`).
- **Radial chart drags snap to guides** ([#465](https://github.com/shim9610/figgy/issues/465)). `FiggyBoundedChart` gets the drag gesture state the Cartesian `on_press` / `on_release` path has: between `begin_drag()` and `end_drag()`, `drag` of the title or a slice label and `drag_annotation` of a text box or arrow snap within 6 px and `frame` shows the guides; `set_snap_modifier(held)` turns snapping off while the host holds Alt / Option, and `clear_selection` removes the guides. A `drag` outside a gesture moves by the pointer delta as before, and handle drags do not snap. Exports never draw the guides. Test: `radial_editor_browser::a_radial_decoration_drag_snaps_inside_a_gesture`.
- **Drags snap to guides** ([#440](https://github.com/shim9610/figgy/issues/440)). `on_move` snaps a dragged decoration or annotation to the chart and plot centres, its axis' centre line and the other movable elements, within 6 canvas pixels, and shows the guides while the drag lasts; `on_release` and `clear_selection` remove them. `set_snap_modifier(held)` turns snapping off while the host holds Alt / Option (`chart.set_snap_modifier(event.altKey)`), and a document with `"snap_to_guides": false` never snaps.
- **`pick_point` answers the nearest data on a miss** ([#381](https://github.com/shim9610/figgy/issues/381)). On a registered or monotonic chart, a pick with no drawn ink within `max_distance_px` used to resolve to `undefined` (`null` from `<figgy-chart>`). It now resolves to the hit's shape with the point fields `null` and `nearest` filled: `{ "source_id": null, "series_id": null, "point_index": null, "distance_px": null, "nearest": [{ "layer", "source_id", "series_id", "point_index", "distance_px" }, …] }`, `nearest` being every pickable series' datum nearest to the cursor, as a hit carries it; it is `[]` for a chart with no pickable series. A value label or DataLess hit keeps its own shape, and a streamed display's pick still resolves to `undefined` on a miss (rule 8). Test: `a_missed_pick_json_carries_the_nearest_data`.
  - **Migration:** a host that read any resolved `pick_point` value as a hit (`if (hit)`) tests `hit?.series_id != null` (or `hit.series_id !== null` after a non-null check) instead.

- **`pick_point` and `pick_data` answer the series that drew the ink** ([#381](https://github.com/shim9610/figgy/issues/381)). On a registered or monotonic chart both picks run the renderer's ink pick (see the renderer entries above):
  - The series that owns the inked pixel nearest to the cursor within `max_distance_px` decides. `pick_point` answers that series' datum nearest to the cursor when it has point data (line, scatter, vector, ternary region, box plot points), and its point fields are `null` when a body series (bars, bins, cells, boxes) owns the ink. `pick_data` answers the owner's nearest datum as a `point` hit, or the owner's typed hit (`histogram_bin`, a bar, a box, a cell) for a body owner. With no ink in reach, `pick_data` answers the typed hit as before, and a value label or DataLess element is still read from the typed hit.
  - A point hit's `distance_px` is the distance to the datum, not to the ink, and can exceed `max_distance_px`.
  - Picks read the ink of the last drawn frame, so before the chart's first drawn frame no point is picked: `pick_point` answers only `nearest`, and `pick_data` only a typed hit.
  - **Migration:** a host that treated `max_distance_px` as a bound on `distance_px` compares against the reach itself; a host that picks before its first `frame()` draws first. A host that wants the typed hit under a line, a bar for example, reads `pick_data`.

- **A drawn chart's first pick compiles nothing on the page's thread** ([#395](https://github.com/shim9610/figgy/pull/395), [#381](https://github.com/shim9610/figgy/issues/381)). A chart `frame()` draws queues, on the renderer's compile queue and ahead of the waiting draw compiles, what its first `pick_point` or `pick_data` needs: the picker's gate and reduce pipelines, the nearest-datum kernel of its projection and the typed data pick kernels of its series' families. The frames that follow create each from the browser's pipeline cache as its compile resolves, and a pick waits for a scheduled compile instead of compiling it again. These compiles stay out of `pipeline_status()`, `series_ready()`, `pipelines_ready()` and `pipeline_failures()`. A monotonic chart and a streamed display are not warmed (rule 8). Test: `a_drawn_charts_first_pick_compiles_each_pipeline_once` (`compile_queue_browser`).

- **Dependency links** ([#357](https://github.com/shim9610/figgy/issues/357), item 14 D). A document may name a `"RangeLinks"` series with its `"links"`; `validate_config` reports its rules, `selection_details()` of a picked link reports `index`, `from`, `to` and `exit_offset` from the SSOT, `press_range_link(series_id, index)` starts a drag of the link's exit through `on_move` / `on_release`, and `set_link_exit_offset(series_id, index, offset)` sets it. Test: `range_links_validate_in_the_browser`.

- **Calendar headers** ([#357](https://github.com/shim9610/figgy/issues/357), item 14 B). A `Timestamp` format may name `"step"`, `"period_labels"` and the `"Relative"` and `"Custom"` label modes; `validate_config` reports their rules. Test: `calendar_formats_validate_and_normalize`.

- **Timeline documents** ([#357](https://github.com/shim9610/figgy/issues/357), item 14). A document may name `"category_bands"` on an axis and `"placement": "InsideOrBeside"` and `"contrast_ink"` in a range bar series' labels; `validate_config` and `normalize_config` take them, and `selection_details()` is unchanged. Test: `timeline_documents_validate_and_normalize`.

- **Range bars coloured by row** ([#357](https://github.com/shim9610/figgy/issues/357), item 14). A document's range bar series may name `"color_by": { "ByRow": { "colors": [...] } }`; `selection_details()` of such a bar reports `position`, `end`, `start` and its category, with no colour role, since the mode reads no column. Test: the `row-coloured range bars` scene of `selection_details_answers_every_branch`.

- **`default_config_for_series(seriesJson)`** ([#357](https://github.com/shim9610/figgy/issues/357)). A free function beside `default_config()`: the JSON of `default::config_for_series` for a series list, so an editor starts a Feynman chart without axes and an energy-level chart in the Grotrian frame. Throws for a series list that does not parse. Test: `default_config_for_series_json_frames_each_family`.

- **One conversion for review and apply** ([#334](https://github.com/shim9610/figgy/issues/334)). `convert_categorical_document`, `convert_boxplot_document` and `convert_radar_document` take an optional options JSON `{ "chart_area"?: [x, y, w, h] }` (whole logical pixels, as the chart's `chart_area`): the conversion, including the explicit data-area fit, then uses that chart area, so it reports exactly what the setter installs on a chart of that area. `set_categorical_document`, `set_boxplot_document` and `set_radar_document` take an optional options JSON `{ "refuse"?: ["path", ...] | "any" }` and now return the report JSON `{ config, series, uploads, columns, notes }` (before: `undefined`), built by the same builder from the one conversion they install. When a note's path is a listed path or lies under one, or with `"any"` when there is any note, the setter throws an `Error` with `stage: "validate"`, `code: "conversion_loss"` and the refused notes as `notes`, before anything is installed. Options that are not such an object or name another field throw `code: "invalid_options"`. JS callers that pass one argument are unaffected; Rust callers of the wasm methods pass `None` for the new argument. Tests: `tests/edit_safety_browser.rs` (`a_previewed_loss_is_the_applied_loss_and_a_refused_one_changes_nothing`) and the native `lib.rs` tests `a_preview_on_the_chart_area_is_the_setters_report` and `document_options_are_parsed_strictly`.

- **Legacy documents keep their explicit plot area** ([#334](https://github.com/shim9610/figgy/issues/334)). `set_categorical_document`, `set_boxplot_document` and `set_radar_document` fit a document's `decorations.data_area` (logical pixels) to the chart's own chart area, so `data_area_rect()` returns the rectangle in document pixels, the canvas shows it scaled at any DPR, and PNG export at any scale draws the plot there. A rectangle the chart area cannot hold keeps the automatic layout, as before. `convert_categorical_document`, `convert_boxplot_document` and `convert_radar_document` no longer report the field as dropped when the converted config (on its 1000 x 800 placeholder chart area) holds it; a note that remains carries the reason.

- **Annotation preview on the radial chart** ([#334](https://github.com/shim9610/figgy/issues/334)). `FiggyBoundedChart.annotation_preview(itemJson)` has the contract and JSON of `FiggyChart.annotation_preview` (#312): it places an `Annotation` that is not in the document yet with the radial annotation layer's own placement and returns `{ kind, visible, drawn, canvas, document }`, or `drawn: false` with the `reason` `annotation_warnings` gives (a reference line, a span or a `Data` anchor reports `NoValueAxis`). `document` is in document logical pixels, the units of the radial `annotations()`, and `canvas` in physical canvas pixels, the document shape times the display scale. Malformed or invalid items are refused with the codes `annotation_json` and `annotation_invalid`. The document, the selection and the raster stay as they were. Test: `an_annotation_preview_is_where_the_layer_draws_the_item` (`tests/radial_editor_browser.rs`, DPR 1 and 2) and the native `radial_annotation_preview_scales_the_logical_placement` (`src/lib.rs`).
- **The first data pick waits only for its own chart's kernels** ([#327](https://github.com/shim9610/figgy/issues/327)). `pick_data`, and a `pick_point` on a chart with value labels or DataLess series, used to wait for every typed pick kernel the renderer has: triangle mesh, parallel, category bars, box plots, range bars, violins, value labels and more. Before the first pick resolved, all of them were compiled, even for a small radar chart; on SwiftShader that took about 300 s. Now a pick compiles only the kernels its chart dispatches, through the browser's asynchronous compiler, before it submits. The others compile when a chart that needs them is first picked. A radar or line chart's pick compiles none of them.

- **Layout at explicit surface dimensions** ([#334](https://github.com/shim9610/figgy/issues/334)). `FiggyChart.inspect_document_layout(config_json?, surface_width?, surface_height?)` takes optional physical surface dimensions: the installed document, or the candidate, is laid out as a canvas of that surface would show it, which is what the chart reports after `resize(width, height)`; the canvas and its GPU surface are not resized. Both dimensions or neither: one alone, or a dimension that is not a whole number of pixels from 1, is refused with the new code `invalid_size`. A call with only `config_json` behaves as before. The free function `inspect_config_layout(config_json, surface_width, surface_height)` returns the same JSON for a candidate without a chart (no renderer, GPU device or surface is created), with the same dimension checks; a canvas places its document by its surface size alone, so no display scale is passed. Refusals of the candidate are those of `inspect_document_layout` (`config_json`, `layout`). Every path, the installed document on the canvas included, reports through one layout function, so they cannot disagree. `<figgy-chart>` forwards the two dimensions. Tests: `config_layout_is_the_canvas_layout_at_that_surface`, `config_layout_follows_the_surface_dimensions`, `layout_queries_refuse_bad_sizes_and_candidates` (`src/lib.rs`) and `layout_at_a_surface_size_is_the_resized_canvas_layout` (`tests/editor_queries_browser.rs`, 1x and 2x).

- **Model API for editors** ([#314](https://github.com/shim9610/figgy/issues/314)). Free functions of `pkg/figgy.js` that need no chart: `default_config()` returns the default config JSON; `validate_config(configJson, seriesJson?)` returns `{ valid, errors }` with `{ stage, path, field, series_id, series_index, code, message }` errors (`Config::validate_chart`, then `Config::validate_series`; a parse error has `code: "json"` with `line` and `column`); `normalize_config(configJson)` reads and writes the config back in the renderer's form; `convert_categorical_document(json)`, `convert_boxplot_document(json)` and `convert_radar_document(json)` return `{ config, series, uploads, columns, notes }` from `Config::from_*_with_report`, the uploads as descriptors without their values. A document that does not parse throws its message, one that breaks its rules an `Error` with the rule's `code`. `serde_json` is built with `float_roundtrip`, so the JSON the package reads and writes keeps every `f64` bit. See WASM.md, "Model API for editors". Tests: `tests/model_api_browser.rs` and the native `lib.rs` tests (`validate_config_json_names_the_refused_field` and siblings).

- **Guard against an upstream Chromium WebGPU deadlock** ([#322](https://github.com/shim9610/figgy/issues/322)). Chromium 152 to 158 can deadlock the page's main thread when a `GPUDevice` is garbage collected while work submitted on it is still running (fixed upstream from Chromium 159). Freeing a chart (`free()`, `<figgy-chart>` disconnect) or a radial chart released its device at once, because a browser cannot wait for the GPU on drop. A dropped renderer now keeps its device and queue until `onSubmittedWorkDone` resolves and then releases them; a lost device is released at once. Native drops are unchanged: they already wait for the GPU.

- **Destroy a device figgy owns when its last chart is freed** ([#322](https://github.com/shim9610/figgy/issues/322)). The guard above did not close the hang: on Chromium 152 to 158 a resolved `onSubmittedWorkDone` does not mean Dawn has delivered its per-submit callbacks, which run only when the device is destroyed, and a device destroyed by garbage collection delivers them inside the GPU reply handler's lock. Measured on Chromium 153 (six runs of `tests/edit_safety_browser.rs` each), the guard hung 6 of 6 runs and destroying the device first 0 of 6. A dropped renderer or radial renderer that is the last holder of a device figgy requested itself now calls `device.destroy()` while it still holds the device, waits for `onSubmittedWorkDone` and then releases it. figgy requested the device for `FiggyChart.create`, `FiggyBoundedChart.create`, `Renderer::for_window_*`, `Renderer::headless` and `RadialRenderer::headless`. A host-supplied device (`RendererDevice::new`, `RendererDevice::blocking`) is never destroyed, nor a device another chart, renderer, `RendererDevice` clone or pending pick or export still holds: a radial chart made with `FiggyBoundedChart.create_on` keeps drawing after its parent is freed, and the device is destroyed with the last of the two. Native drops are unchanged. Tests: `tests/device_release_browser.rs` (the freed rounds, a shared device freed in either order, a radial chart's own device, a host-supplied device) and the native `renderer::device::health` tests.

- **Energy-level strokes and transitions in `selection_details`** ([#321](https://github.com/shim9610/figgy/issues/321)). On an energy-level series a `histogram_bin` selection (a level stroke) and a `point` selection (a transition) report `{ index, part: "level" | "transition", id, record }`, the row as configured; before, they took the histogram and point paths and were refused. A series that draws another's records through `source` reports that source's rows, for its labels too (#318). `renderer::energy_level_records` is now public: it resolves those records.

- **Polar category labels in the browser** ([#309](https://github.com/shim9610/figgy/issues/309)). `hit_test` answers `category_label_<i>` on a polar chart's category label and a drag moves that label alone; `decoration_bounds` returns its `ring` (`{ center, radius }`), and a press on the ring while the label is selected drags every angle label along its spoke. The hit map is rebuilt when the number of polar category labels on the chart or any subplot changes.

- **Editor fits** ([#312](https://github.com/shim9610/figgy/issues/312)). `FiggyChart.fit_config(config_json, padding)` returns the candidate config as JSON with every layer's ranges fitted from the chart's resident columns (`Renderer::fit_config`); the installed chart is untouched. `fit_y_axes_config(config_json, padding)` keeps every X axis as given. `fit_point_size_domain(series_id)` and `fit_vector_scale(series_id, target)` fit one series' size domain or vector scale from its columns' statistics, and a refusal throws with the style unchanged. `selection_details()` adds `mapped_radius_px` (logical pixels, `PointSizeMap::radius_px`; `null` for a non-finite value) and `size_hidden` for a point of a size-mapped series, from the size value it already reads. `<figgy-chart>` forwards the four calls.

- **Scoped editor fits** ([#334](https://github.com/shim9610/figgy/issues/334)). `FiggyChart.fit_config_scoped(config_json, scope_json, padding)` returns the candidate config as JSON with only the axes the scope selects fitted (`Renderer::fit_config_scoped`); every other axis comes back as given and the installed chart is untouched. The scope is `{ "layer": <layer>, "axes": ["x", "y", "z"], "linked": "group" | "target", "keep": [{ "layer": <layer>, "axis": "x" | "y" | "z" }] }`, a layer written as for `set_active_layer`; `linked` defaults to `"group"` and `keep` to none. An unknown field, axis name or `linked` value throws, a scope or kept layer the candidate does not have throws `FitScopeLayer`, and the other refusals are `fit_config`'s. `<figgy-chart>` forwards the call.

- **Editor queries on the raw `FiggyChart`** ([#312](https://github.com/shim9610/figgy/issues/312)). Read-only calls an editor needs from the renderer, none of which changes the document, the selection, the undo state or the raster:
  - `annotation_preview(json)`: where an annotation that is not added yet would be drawn, as `{ kind, visible, drawn, canvas, document }` with the shape (`line`, `span`, `text`, `arrow`, `polygon`) and its `bounds` in canvas and document pixels, or `drawn: false` with the skip `reason`.
  - `convert_annotation_anchor(json, "Data" | "Ratio")`: the item with every anchor converted at its drawn position; an anchor with no position is refused with code `anchor_unplaceable`.
  - `inspect_document_layout(config_json?)`: the document area, display scale and every panel's frame, exact data area and layer in document and canvas pixels, for the installed document or a candidate config that is not installed (code `layout` when its panels cannot be laid out).
  - `panel_at(x, y)`: the panel on top at a canvas point (subplot frames by `Config::subplot_at`, the active overlay over its chart's frame, the active annotation layer on the parent frame), with whether the point is in its data area. `data_area_rect()`: the active layer's exact data area.
  - `legend_entry(series_id)`: one legend row as the auto legend writes it, so a host adds a row without `reset_legend_from_series_labels()` rewriting the legend.
  - `render_warnings()`: every warning of the last frame (tick settings on any axis of any panel, skipped annotations) as `{ kind, ..., message }` objects.

  Tests: `tests/editor_queries_browser.rs` (1x and 2x) and the native `document_layout_and_panel_at_follow_the_placed_document`, `annotation_preview_places_the_item_in_both_spaces`, `data_area_json_refuses_a_chart_without_one` and `render_warnings_are_structured` (`src/lib.rs`).

- **Browser API usability** ([#315](https://github.com/shim9610/figgy/issues/315)). All additive:
  - `chart.readiness()` returns a `FiggyReadiness` that does not borrow the chart: its `series_ready()` and `pipelines_ready()` wait for the chart's background compiles without drawing, and `status()` returns `{ screen, all, disposed }`, readable while a wait is pending. The host can call `pipeline_status()`, `frame()`, `resize()` and `free()` meanwhile; freeing the chart rejects a pending or later wait with an `Error` whose message starts with `"chart disposed"`. `chart.series_ready()`, `pipelines_ready()` and `first_frame_ready()` are unchanged.
  - Annotations by their stable `id`: `annotation_ids()`, `annotation_index(id)` (`undefined` when no item has it; an empty or shared id throws) and `select_annotation_by_id(id)`, on `FiggyChart` and `FiggyBoundedChart`. WASM.md states how long an index stays valid.
  - The generated TypeScript declarations name each return form: `FiggyJson` (JSON text, a `string` to `JSON.parse`) for every method that returns JSON, `FiggyPipelineStatus`, `FiggyReadinessStatus`, `FiggyPipelineFailure[]` and `FiggyThemeObject` for objects, `string[]` for name lists and string unions such as `"basic" | "full"`, through `unchecked_return_type` and one `typescript_custom_section`. The doc comments copied into the `.d.ts` state each method's units (physical canvas pixels on `FiggyChart`, document logical pixels on `FiggyBoundedChart` and where a `FiggyChart` method says so).
  - `FiggyBoundedChart.supported_families()` returns `["radial"]`, and WASM.md has a migration section with one example per family that moved to a `FiggyChart` setter (categorical, box plot, radar). The Rust crate re-exports the class as `figgy::FiggyRadialChart`.

- **Column transaction** ([#334](https://github.com/shim9610/figgy/issues/334)). Additive. `chart.begin_columns_transaction(max_chunk_bytes)` returns a `ColumnTransaction`: `stage(chart, id, length, "f32" | "f64", source_revision)` begins one column's chunked upload (the arguments and codes of `begin_column_upload`; an id staged twice throws `"registration_failed"`), `push(id, offset, typedArray)` writes a chunk into that column's mapped staging with the checks of `ColumnUploadHandle.push` (`"invalid_chunk"`), `set_state(config_json, series_json?)` stages the next Config and optionally the next Series (installed as `set_config` then `set_series` would, legend included; without series the chart keeps its own), and `commit(chart)` installs every column, the state and the picker together through `Renderer::commit_column_uploads`, or nothing; `cancel()`, `is_open()`, `written(id)`, `length(id)`, `staged_count()` and `has_state()` complete it. Every error carries `stage` (`"stage"`, `"push"`, `"state"`, `"commit"`), `column` (or `null`), the refusal's `code` (`"stale"` naming the column that changed, `"invalid_chunk"`, `"budget_exceeded"`, `"pool_space"`, `"device_limit"`, `"allocation_failed"`, the setters' validation codes, `"upload_closed"` once closed, `"monotonic_chart"` for a state on a shown monotonic chart) and, for a memory refusal, `requested` and `limit` bytes. A refusal anywhere leaves values, revisions, Config, Series, selection and pixels as they were. The number of staged columns is not limited. `<figgy-chart>` forwards it with its own chart: `stage(id, length, encoding, source_revision)` and `commit()`. Tests: `a_column_transaction_refuses_a_gapped_chunk_then_commits_columns_and_state_together`, `a_stale_column_or_a_state_that_does_not_hold_refuses_the_whole_commit`, `a_budget_that_cannot_hold_the_commit_refuses_it_and_cancel_releases_the_staging` (`crates/web/tests/edit_safety_browser.rs`).

- **Edit safety for `FiggyChart`** ([#311](https://github.com/shim9610/figgy/issues/311)). All additive.
  - **`clear_selection()`** ends the decoration (`HitId`) and annotation selections, a value-label or Feynman drag, an element drag or handle resize, a pending plot-area resize proposal and a held subplot display, and redraws. The active layer, config, series and columns stay, and so does the data highlight (`picked_data`, a value label's typed selection included).
  - **Atomic document replace.** `set_categorical_document`, `set_boxplot_document` and `set_radar_document` replace the chart in one renderer transaction (`Renderer::begin_replace_chart_sources`): the new document's columns, records and ragged columns upload under their documented ids, the axes are fitted from the candidate columns, and the uploads, the removal of the previous document's columns and the config and series commit together. A failure rejects with an `Error` whose `stage` is `"validate"`, `"upload"` (with the `code` and byte fields of `register_column_f32`), `"fit"` or `"commit"` and whose message names the stage and the cause; the config, series, element and data selections, picks, image and columns are then as they were. Before, an upload or fit failure left a chart with no series. The ids stay the documented ones (`categorical.positions`, `boxplot.record.<series id>`, `radar.values.<series id>`, ...) for every document opened; a documented id that holds another kind of source, or a streamed column, is refused at `"validate"`. On a chart that shows a monotonic document, the document replaces the general chart behind it and the monotonic chart ends with the commit; a failure leaves the monotonic document shown. **Behaviour change:** a replace removes the `categorical.` / `boxplot.` / `radar.` columns the replaced series read that the new document does not upload again, of any family (before, a document of another family left them registered). Peak memory: the transaction builds a complete candidate column pool, so the GPU holds the live pool slab, the new document's staging and a candidate slab of the pool's capacity (or a grown one when the surviving columns and the new document do not fit) at once; the previous document's columns take no room in the candidate. A memory budget below that peak refuses the replace at `"upload"` with `code` `"budget_exceeded"`.
  - **Chunked column upload.** `chart.begin_column_upload(id, length, "f32" | "f64", source_revision, max_chunk_bytes)` returns a `ColumnUploadHandle` that owns one mapped GPU staging buffer of the column's size: `push(offset, typedArray)` writes a chunk straight into it (no CPU copy), `commit(chart)` installs the column as one atomic upsert, `cancel()` releases it; `written()`, `length()` and `is_open()` read it. Chunks arrive in order; an overlapping, gapped, oversized or mistyped chunk throws with `code` `"invalid_chunk"` and changes nothing. A `source_revision` that is not the column's (`chart.column_revision(id)`, `null` for a new id), a commit after the column changed or on another chart throws `"stale"`; an incomplete commit `"invalid_chunk"`; a budget or device that cannot hold the staging buffer or the column throws with the registration codes (`"budget_exceeded"`, `"pool_space"`, `"device_limit"`, `"allocation_failed"`) and byte fields. One column per transaction.
  - **`inspect_streaming_capabilities(config_json, series_json)`** returns `{ supported, reason }` for a candidate document with the renderer's streaming rules, reading nothing else and changing nothing.
  - Tests: `crates/web/tests/edit_safety_browser.rs`.

- **The radial chart: one device with a Cartesian chart, export backgrounds, regenerated labels, position reset** ([#313](https://github.com/shim9610/figgy/issues/313)). All additive.
  - `FiggyBoundedChart.create_on(parent, canvas, family, json, width, height)` returns a Promise of a radial chart drawn on the `FiggyChart` `parent`'s device and queue: no second adapter or device, one device-loss record and one GPU ledger and budget (the parent's `gpu_memory_status()` counts it). Disposing either chart never destroys the device; an async call borrows only its own chart. Rust callers use `FiggyRadialChart::create_on_device_of`; `figgy::FiggyRadialChart` is now exported for them.
  - `export_png_with_background(scale, background)` exports over `"document"`, `"transparent"` or a colour JSON; the document, the selection and the screen are unchanged; anything else throws `code` `"export_background"`.
  - `create` and `set_document` now regenerate each generated slice label (`text_generated`) from the document they read, and keep a host's text; `regenerate_labels(rewriteUserText)` asks for it explicitly, with `true` rewriting the host's texts too. A document from before keeps every stored text as before.
  - `reset_decoration_position(id)` removes a decoration's stored offset (and the explicit plot area for `"data_area"`) through `DecorationLayout::reset` and returns whether the document changed; an unknown id or an annotation throws.
  - Tests: `crates/web/tests/radial_editor_browser.rs` (shared device and ledger over three switches, the JS promise and `free()`, disposing either chart during a pending export, a device loss reaching both, the background override at DPR 1 and 2 and scales 1 and 2, regenerated labels with a save and reopen, the position reset).

- **f32 columns upload at half the bytes** ([#317](https://github.com/shim9610/figgy/issues/317)). The browser's `Float32Array` columns (and the f32 casts of generated data) declare a single lane, so a resident upload stages and transfers 4 bytes per value instead of 8 and the GPU expands them in the pool (see the renderer entry). Streamed sources are unchanged.

- **A plain chart compiles its pipelines faster** ([#299](https://github.com/shim9610/figgy/issues/299)). The renderer compiles the cut remap of a broken axis, the probability scale and polar coordinates only once a chart has one of them (see the renderer entry): on the software GPU the measurements use, a line chart is on screen 1.2 s after `create` is called and a line and heatmap chart after 3.2 s. A chart created with a break, a probability axis or polar coordinates compiles the full pipelines it draws and is on screen after about 3 s (line) or 12 to 14 s (line and heatmap: the full heatmap pipeline alone takes several seconds there, and it is created by the draw while the basic and full sets compile in the background); with `shaders: "full"` the same charts take 2.6 s and 11.5 to 12.2 s. A chart whose config gains a break, a probability axis or polar coordinates (`set_config`) moves to the full shader set: it compiles the pipelines it draws again when it next draws or picks, and issues the rest of the full set to the browser's asynchronous compiler as `create` issued the basic one. New, all additive: `FiggyChart.create_with_options(canvas, { shaders, onProgress })` creates a chart on the `"basic"` (default) or `"full"` set, so a host that knows it needs the full set never compiles the basic one; `chart.shader_set()` reads the set and `chart.require_shader_set("full")` moves up early; `<figgy-chart shaders="full">` passes the attribute at connect, and the `shaders` property reads the set and upgrades a ready chart. An unknown option or any other `shaders` value is refused with an `Error` that names it (`TypeError` from the property). `create` and `create_with_progress` are unchanged.

- **A chart fills in as its pipelines compile, the screen's first** ([#299](https://github.com/shim9610/figgy/issues/299)). A browser chart compiles its render pipelines in the background, at most as many at once as the browser reports cores (`navigator.hardwareConcurrency`, four when it reports none), and issues what the chart on screen needs before the rest; before, it issued all 61 at once, and a pipeline the screen needed waited behind every one issued before it. A frame now leaves out a series whose pipelines have not compiled and draws the rest of the chart, axes and legend included; when they resolve, `frame()` draws again on its own, so `<figgy-chart>` fills in with no host call. New: `chart.frame_complete()` tells whether the last frame drew every series; `chart.pipeline_status()` returns `{ screen, all, frame_complete }` (counts of `total`, `ready`, `compiling`, `failed` for what the screen needs and for every compile); `chart.series_ready()` and `chart.pipelines_ready()` resolve when the chart is drawn whole and when every compile has ended, rejecting with an `Error` carrying `label` and `kind` when one failed; `chart.pipeline_failures()` lists the failures. `<figgy-chart>` has the same methods (its `pipeline_status()` is the last frame's snapshot) and reports `"screen complete"` and `"all complete"` under the `renderer.pipelines` scope on `figgy-init-progress`. `first_frame_ready()` now settles with the frame that draws every series. `prewarm_all` waits for the same background compiles instead of issuing its own. A dashed line, streamline arrowheads, sketch and milkyway lines, a ternary region fill, contour labels and a histogram likewise wait for their compute passes, which compile in the background instead of on the page's thread. Exports and picks always draw the whole chart; an export compiles its pipelines and `pick_point` / `pick_data` the pick pipelines they need (since #381 the nearest-datum kernel and the chart's typed data pick kernels; the exact pick variants before it) through the browser's asynchronous compiler before they run, so neither compiles on the page's thread.
- **The first frame appears before the pipelines are compiled** ([#299](https://github.com/shim9610/figgy/issues/299)). `FiggyChart.create` / `create_with_progress` and `<figgy-chart>` no longer wait for every render pipeline: the chart presents its first frame and resolves while all the compiles run in the browser. On the software GPU the measurements use, creation takes 0.7 s (5.2 s in 0.18.1), and a second chart created while the first one's pipelines are still compiling takes 0.2 s. The host calls nothing new and waits for nothing. The startup progress events (`create_with_progress`, `figgy-init-progress`) no longer include the `renderer.prewarm.async` stages: the list is the window stages, the renderer stages, `web.create / chart resources` and `web.create / first frame`. `prewarm_all` and `prewarm_all_with_progress` still prepare everything and resolve when it is done.

- **One-call range fit** ([#297](https://github.com/shim9610/figgy/issues/297)). `FiggyChart.fit_ranges()` and `<figgy-chart>`'s `fit_ranges()` fit every axis the chart's series use from the registered columns' statistics with 5% padding (`Renderer::fit_ranges`): synchronous, independent of the active layer, and refused with nothing changed for a streamed source or a monotonic chart. `auto_fit_all(padding)` still measures the active layer's drawn extents. `<figgy-chart>` also forwards `place_feynman_vertices(series_id)`.

- **Subplot text scales with its cell** ([#292](https://github.com/shim9610/figgy/issues/292)). A subplot's text follows its cell in the browser as in the library, through `set_config`, a frame drag and `set_subplot_area`. `FiggyChart.set_subplot_text_scale(index, "Auto" | "Fixed")` sets the mode (an unknown mode or index is an error and changes nothing), `subplot_text_scale(index)` returns that mode (`"Auto"` or `"Fixed"`, [#295](https://github.com/shim9610/figgy/issues/295)) and `subplot_text_factor(index)` returns the factor the subplot draws its text with now; all three are on `<figgy-chart>` too. `subplots[i].text_scale` in the config JSON is `"Auto"` (omitted) or `"Fixed"`.

- **Monotonic-x line series** ([#271](https://github.com/shim9610/figgy/issues/271)).
  Monotonic series live only in a monotonic chart: a general chart refuses
  them, and `FiggyChart.set_monotonic_document(config,
  series)` shows a monotonic chart instead (`clear_monotonic_document()`
  goes back). Its setters edit its document through the monotonic chart's
  editor, which refuses a document that would move the x-to-pixel mapping;
  `auto_fit_all` and the streamed calls refuse it explicitly.
  `set_monotonic(group, start, interval, data, range, stride?, columns?)`
  (`range`: `[xMin, xMax]` or `"autoscale"`, the only call that sets the x
  range) and `append_monotonic(group, data, sliding, stride?, columns?)`
  take a group's samples as an `Array` of typed arrays, one per channel, or
  one interleaved typed array with a stride and the frame columns its
  channels read: `Float64Array`, `Float32Array`, `Int32Array`,
  `Int16Array`, `Uint16Array` or `Uint8Array`. Only the samples a call
  reads are copied into wasm memory, a bounded chunk at a time.
  `resize_monotonic(width, height, sources, plotArea)` (atomic) and
  `fit_layout(sources)` take each group's source, `[{ group, start,
  interval, data, stride?, columns? }]` (a chart without monotonic series
  calls `fit_layout()` with no argument, [#297](https://github.com/shim9610/figgy/issues/297)); the plain `resize` is the resize
  with no sources, refused with `MonotonicSourceRequired` when a group
  would move. `<figgy-chart>` does not resize a monotonic chart by itself:
  the canvas keeps its size and `figgy-resize` carries `monotonic: true`
  until the host calls `resize_monotonic(sources)`. A plot-area resize
  gesture applies nothing while it drags; on release the element emits
  `figgy-plot-resize` with `{ plotArea, monotonic: true }`
  (`FiggyChart.take_plot_resize_request()`), and the host applies it with
  `resize_monotonic(sources, plotArea)`. A frame drag that would move the
  mapping leaves the chart as it is and does not hold the display,
  `apply_theme` keeps the layout of a monotonic chart, and there is no
  wheel or drag zoom. `monotonic_groups()` names the groups;
  `needs_source()` lists the series whose group was never supplied;
  `export_png_monotonic(scale, sources)` and its SVG and PDF forms export
  at another scale with each group's source. `selection_details()` reads a
  monotonic point from the envelope and `step_selection` walks the kept
  points. `<figgy-chart>` forwards all of them.

- **Overlay layers link or unlink X and Y** ([#283](https://github.com/shim9610/figgy/issues/283)). The overlay JSON takes `link_x`, `x_axis` and `link_y` (omitted at their defaults). `auto_fit_overlay_x(layer, column, padding)` fits an overlay's own X axis, `auto_fit_all` on an overlay layer fits it too, `hit_test` answers `overlay_<n>:axis_top` and friends for an overlay with its own X axis, and selection details of bars, boxes and range bars on an overlay read its own category axis.
- **Themes** ([#265](https://github.com/shim9610/figgy/issues/265), [#291](https://github.com/shim9610/figgy/issues/291), [#295](https://github.com/shim9610/figgy/issues/295)).
  `FiggyChart.apply_theme(name)` applies a theme family (`gallery`,
  `cool-slate`, `midnight`, `warm-paper`) to the whole document, and
  `apply_theme_to(name, scope)` to the charts `scope` names, the pair Rust's
  `Chart` has ([#297](https://github.com/shim9610/figgy/issues/297));
  `<figgy-chart>` has both (`apply_theme_to(name, scope = "all")`, which
  also takes the array itself). They theme the charts in scope, their
  overlays and the series drawn there, then refit the layout; each chart
  takes the member of its own kind, so subplots of other kinds are themed in
  the same call. `scope` is a `ThemeScope` as a string: `"all"`, `"base"`
  (the base chart alone), a JSON array of indices (those subplots alone,
  `"[0,2]"`) or a JSON array holding `"base"` (the base chart and those
  subplots, `["base",0]`). Another form is a `subplot_scope` error whose
  `accepted` field lists these. `FiggyBoundedChart.apply_theme(name)` (through
  `RadialChart::apply_theme`) applies a family's radial member.
  `theme_names()` (on `FiggyChart`, `FiggyBoundedChart` and `<figgy-chart>`)
  returns an array of the four family names. Any other look is a custom
  theme: `theme(name)` and `subplot_theme(index, name)` return the member
  the chart or a subplot takes as a plain object; edited,
  `apply_custom_theme(theme)` applies it to the charts of its kind and
  `apply_custom_theme_to(theme, subplots)` to a scope; `<figgy-chart>` has
  them all. A missing field of a theme object takes the documented look's
  value. A theme or subplot refusal throws an `Error` with a `code`:
  `theme_unknown_name` (with the family `names`), `theme_wrong_kind` (a
  custom theme on a chart of another kind), `theme_draw_style` (with
  `series_id`), `theme_invalid` for an object that is not a theme,
  `subplot_index` (with `index` and `count`; from every subplot method),
  `subplot_scope` and `subplot_text_mode` (with the `accepted` values),
  `subplot_area` for a frame too small for its plot, and
  `subplot_background` and `background` for a colour that does not parse.

- **Math in the text setters** ([#272](https://github.com/shim9610/figgy/issues/272)).
  Breaking. `FiggyChart.set_title`, `set_x_title`, `set_y_title`,
  `set_colorbar_title`, and the labels of `add_line_series` and
  `set_series_label` (and the `<figgy-chart>` methods that forward to
  them) read their text as matplotlib reads a label: `$…$`, `\(…\)` and
  `$$…$$` spans are TeX, `\$` is a dollar sign, and text whose TeX does not
  parse is shown as written. Migration: write `\$` (in a JavaScript string
  literal, `"Price (\\$)"`) where a `$` is meant as a dollar sign. A
  `RichText` JSON value (`set_config`, `add_annotation`, `add_corner_note`,
  `rich_text_from_tex`) is taken as it is.

- **Tick label clearance** ([#272](https://github.com/shim9610/figgy/issues/272)).
  The config JSON's axis `label_style` takes an optional `clearance`,
  `"Auto"` (the default, absent from the JSON) or `"Keep"`, set through
  `get_config` / `set_config` as the label format is. `"Auto"` drops a tick
  label where its box comes within a small visual gap (2 px in total at the
  default 18 px label font, `(a + b) / 18` px between an `a` px and a `b`
  px label) of the label of the axis across at a corner or a break mark's
  slash, so boxes 1 px apart at 18 px count; `"Keep"` keeps every label of that axis.

- **Axis units** ([#273](https://github.com/shim9610/figgy/issues/273)).
  An axis in the config JSON takes an optional `unit`,
  `{ "scale": 0.00015258789, "offset": 0 }`, absent by default, set through
  `get_config` / `set_config` as the label settings are (the colourbar's
  through `set_colorbar_axis` too). The axis then prints
  `scale * value + offset` on round shown steps; the data and the picks
  stay raw. `set_config` refuses a scale that is zero or not finite, an
  offset that is not finite, a log axis' unit with an offset or a negative
  scale, and a unit on a probability, timestamp or categorical axis, each
  with its `code` (`AxisUnitScale`, `AxisUnitOffset`, `AxisUnitLog`,
  `AxisUnitProbability`, `AxisUnitTimestamp`, `AxisUnitCategorical`).

- **A chart background** ([#265](https://github.com/shim9610/figgy/issues/265)).
  The config JSON takes an optional `background` colour that fills the whole
  chart area under everything else. `FiggyChart.set_background(color_json)`
  and `<figgy-chart>`'s `set_background(color)` set it, `null` clears it.

- **Wavelength labels and corner notes** ([#258](https://github.com/shim9610/figgy/issues/258)).
  The series JSON carries `wavelength`, `wavelength_uncertainty` and
  `wavelength_labels` (with its `unit`), and a `Text` annotation an
  optional `align`. `FiggyChart.add_corner_note(text_json, corner)` and
  `FiggyBoundedChart.add_corner_note(text_json, corner)` add a text item
  owning the `RichText` JSON at a `NoteAlign` corner (`"BottomRight"`, …)
  and return its index. It is hit, selected, dragged and hidden like any
  text box.

- **Typed validation reasons** ([#215](https://github.com/shim9610/figgy/issues/215)).
  A refused rule throws a JS `Error` whose `message` is the rule's sentence
  (unchanged) and whose `code` is the rule's name (`RuleKind::code`, for
  example `"ContourLevelCount"` or `"PolarImage"`), so a page branches on
  `error.code` instead of parsing the text. A rule checked while the JSON
  is parsed (a contour label `spacing_px` that is not positive, more than one
  coordinate system, a rich-text segment or math that does not parse) is a
  JSON parse error and, like every other error, still throws its message as
  a string. Migration: code that read a rule refusal with
  `String(error)` or as a plain string reads `error.message`.

- **Feynman diagrams** ([#234](https://github.com/shim9610/figgy/issues/234)).
  `pick_point` answers a Feynman part as `{kind: "feynman_vertex" |
  "feynman_propagator" | "feynman_label", series_id, index, part?}`;
  `press_feynman(series_id, kind, index, part)` selects it and starts the
  drag `on_move` applies: a vertex moves and a propagator bends through the
  panel's axes, and a label moves through the value-label drag, as an
  energy-level label does. The wrapper commits a diagram's layout as its series is
  registered, so `get_series` returns placed vertices; `place_feynman_vertices(series_id)`
  commits it again after an edit in place. `selection_details` reports a
  selected vertex (id, role, drawn position, whether it is placed), a
  propagator (id, ends, particle, bend) or a label (part, offset).
- **Triangle index columns** ([#210](https://github.com/shim9610/figgy/issues/210)).
  `register_triangles(id, Uint32Array)` registers or replaces a triangle
  index column, borrowing the array for the upload, and
  `remove_triangles(id)` removes one.
- **Triangle mesh series JSON** ([#210](https://github.com/shim9610/figgy/issues/210)).
  The `TriMesh` render_type and the `mesh_triangle` selection parse and
  write through serde (SCHEMA.md).
  `set_series` draws a mesh series on a flat chart.
- **Triangle mesh picks, details and steps** ([#210](https://github.com/shim9610/figgy/issues/210)).
  `pick_data` answers a mesh's triangles (`kind: "mesh_triangle"`, with
  `triangle_index` and `vertex_index`) and its contour strokes.
  `selection_details()` reports a selected triangle's three vertex indices
  and their coordinates and values (or its face value). `step_selection`
  walks a mesh's triangles. `set_series` accepts a series that names a registered
  triangle index column. On a 3D chart the mesh draws as a surface
  over its `z_column` (the trisurf) and the details report the
  triangle's heights as `z`, next to its `values`.
- **3D vector fields** ([#211](https://github.com/shim9610/figgy/issues/211)).
  A picked arrow of a 3D point vector reports `z` and `w` in
  `selection_details()` next to `x`, `y`, `u` and `v`. The series JSON
  carries `w` in `components.Points`, omitted when absent.
- **Legend rows follow their series** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `set_series_label`, `remove_series`, `remove_column`, `add_line_series`,
  `set_series` and `load_demo` find a series' legend row by the series its
  symbol names. They no longer use the series' position. Before, a series
  without a label put every later row out of step: relabeling or removing
  a series edited its neighbour's row, and loading the demo again added a
  duplicate row.
- **`set_picked_points` is removed** ([#160](https://github.com/shim9610/figgy/issues/160)).
  The chart has one selection, `Config.picked_data`. Migration:
  `set_picked_points(JSON.stringify({ refs: [{ series_id, point_index }],
  ring_color, ring_width_px, radius_extra_px }))` →
  `set_picked_data(JSON.stringify({ refs: [{ kind: "point", series_id,
  point_index }], highlight_color, outline_width_px, point_radius_extra_px }))`.
- **Column revisions come from the renderer** ([#160](https://github.com/shim9610/figgy/issues/160)).
  Registration checks, `step_selection` and `gpu_memory_status` read the
  renderer's column registry. Behaviour change: a resident column's revision in `gpu_memory_status` is now the
  pool's allocation epoch for its latest upload. It still changes on every
  upload, and a streamed column still reports the revision the host declared.
  The JS API is unchanged.
- **Series labels come from the series** ([#160](https://github.com/shim9610/figgy/issues/160)).
  Behaviour change: rebuilding the automatic legend,
  and `set_series` with a series that has no `label`, take the label from the
  series alone. A series whose new config drops its label no longer keeps
  the label its earlier config had.
- **Frames do less work** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `frame()` no longer rebuilds the series' draw inputs and GPU styles on
  every frame; styles are built once per edit or resize. The JS API is
  unchanged.
- **`auto_fit_all` through the renderer** ([#160](https://github.com/shim9610/figgy/issues/160)).
  The wrapper uses the renderer's whole-chart fit. Uploads and series
  edits no longer start fit work in the background; a fit computes the
  extents it has not seen and reuses the rest. The JS API is unchanged.
- **No panic paths** ([#152](https://github.com/shim9610/figgy/issues/152)).
  `hit_test` and `has_selection` throw a renderer error instead of
  aborting the module, `wait_submitted_work` rejects on a lost device, and
  an initialization progress error rejects the init promise. Document
  setters prepare the new state before they commit it, so a refused edit
  leaves the chart unchanged. Migration: callers that wrapped these in a
  `try` see the error there; others see the thrown error.
- **Shape annotations** ([#138](https://github.com/shim9610/figgy/issues/138)).
  `Rect`, `Ellipse` and `Polygon` items through the config JSON
  (SCHEMA.md); `annotations()` names them; `annotation_vertex(index, x, y)`
  answers a polygon's vertex handle (`"v3"`) and `drag_annotation` takes a
  vertex name beside the compass names, on `FiggyChart` and
  `FiggyBoundedChart` alike.
- **Parallel coordinates** ([#141](https://github.com/shim9610/figgy/issues/141)).
  `parallel` reads and writes in the config JSON and `"Parallel"` in
  `set_series` JSON (SCHEMA.md); the axis columns past the first two and
  the colour column are referenced columns; `auto_fit_all` fits each
  parallel axis from its columns' statistics; a picked row's
  `selection_details()` reports `values` (one per axis) and, mapped,
  `color_value`; each axis's tick labels hit and drag as
  `parallel_axis_labels_<i>`.
- **Sunbursts** ([#140](https://github.com/shim9610/figgy/issues/140)).
  A radial document's slices carry `children` (SCHEMA.md); `pick`, hover
  and `step_selection` answer the `{ group, index }` of a ring's node.
- **Colour images** ([#139](https://github.com/shim9610/figgy/issues/139)).
  `"RgbImage"` reads and writes in `set_series` JSON (SCHEMA.md); the
  three channel grids are referenced columns, and a picked cell's
  `selection_details()` reports `red`, `green` and `blue` beside the cell's
  position.
- **Hexagonal grids** ([#134](https://github.com/shim9610/figgy/issues/134)).
  `"grid_layout": "Hexagonal"` reads and writes in `set_series` JSON
  (SCHEMA.md); a picked cell's `selection_details()` reports the raised
  centre of an odd column.
- **Violins and rainclouds** ([#53](https://github.com/shim9610/figgy/issues/53)).
  A box plot series' `violin` and `points` read and write in `set_series`
  JSON (SCHEMA.md); a picked raw point's `selection_details()` reports its
  `index`, `position`, `value`, `direction` and category, and a violin
  without boxes reports its category.
- **3D surfaces** ([#49](https://github.com/shim9610/figgy/issues/49)).
  `set_config` / `get_config` read and write `"view_3d"` and `set_series`
  a heatmap's `"surface"` (SCHEMA.md, both omitted when absent).
  `zoom_view(factor)` zooms a 3D chart's camera, a data-area drag orbits
  it, `auto_fit_all` fits the z axis, and `selection_details()` adds a
  surface's `color_value` when it has a colour grid.
- **3D scatter and line series** ([#132](https://github.com/shim9610/figgy/issues/132)).
  `set_series` reads and writes a series' `"z_column"` (SCHEMA.md, omitted
  when absent) and `selection_details()` adds a point's `z` when its
  series has one. No new JavaScript method.
- **Ternary region fills** ([#49](https://github.com/shim9610/figgy/issues/49),
  [#55](https://github.com/shim9610/figgy/issues/55)). `set_series` reads and
  writes a ternary series' `"region"` (SCHEMA.md, omitted when absent); a
  fill picks as a point of its series. No new JavaScript method.
- **Ternary plots** ([#55](https://github.com/shim9610/figgy/issues/55)).
  `set_config` / `get_config` read and write `"ternary"` (omitted when
  absent), `set_series` the `"Ternary"` render type (SCHEMA.md);
  `selection_details()` adds a picked point's `c`, and `auto_fit_all` leaves
  a ternary chart's axes alone. No new JavaScript method.
- **Range bars** ([#54](https://github.com/shim9610/figgy/issues/54),
  [#52](https://github.com/shim9610/figgy/issues/52)). `RangeBars` series
  read and write in `set_series` JSON (SCHEMA.md); `selection_details()`
  reports a picked bar's `position`, `end`, `start` and, when present,
  `low`, `high`, `total` or `state` and `progress`, with its category on a
  categorical axis.
- **Streamlines** ([#51](https://github.com/shim9610/figgy/issues/51)).
  `set_series` / `get_series` read and write the `"Streamlines"` render
  type; `pick_point`, `step_selection`, the column references and
  `auto_fit_colorbar` (the colour column) cover it. No new JavaScript method;
  `SCHEMA.md` gives the form.

- **Offset spectra** ([#50](https://github.com/shim9610/figgy/issues/50)).
  `"line_offsets"` is read and written by `set_config` / `get_config` (on a
  subplot's `config` too) and omitted when absent; `pick_point`,
  `pick_data`, `selection_details` and `step_selection` report the
  unshifted values, `auto_fit_all` fits the members where they are drawn,
  and `hit_test` answers with the base layer's elements. No new JavaScript method;
  `SCHEMA.md` describes the key.

- **`autoLayout(configJson)`** ([#44](https://github.com/shim9610/figgy/issues/44)):
  a free function that returns the config JSON through `layout::auto_layout`,
  measured with the renderer's text measure for the config's draw style. It
  changes no chart; apply the result with `set_config`
  (`chart.set_config(autoLayout(chart.get_config()))`).
- **Adaptive log ticks.** `"log_ticks": "Adaptive"` is read and written on
  every axis of `set_config` / `get_config` and on `set_colorbar_axis`
  ([#42](https://github.com/shim9610/figgy/issues/42)); the default
  `"Decades"` is not written. No new JavaScript method; `SCHEMA.md` lists the values.
- **Math text.** `rich_text_from_tex(tex, font_size, font, r, g, b, a)`
  returns the JSON of `RichText::from_tex` for any rich text field of
  `set_config` or `set_series` ([#45](https://github.com/shim9610/figgy/issues/45)).
  `get_config` / `set_config` and `get_series` / `set_series` carry
  `math_node` and `math_parent`; a malformed tree fails at parse, before
  the chart changes. The bundled math face is part of the wasm binary, so
  no font needs to be registered for formulas.

- **Selection outlines.** `decoration_bounds(id)` returns `outline` (one
  polygon of `[x, y]` corners per drawn part, in physical canvas pixels)
  instead of `labels` for an element that outlines its parts
  ([#38](https://github.com/shim9610/figgy/issues/38)). Migration: read
  `outline` where `labels` was read.
- **Vector factor edits refit.** A vector `factor` edit reused the
  series' previous fit extent; it now measures it again
  ([#46](https://github.com/shim9610/figgy/issues/46)).
- **The bounded group, classified per chart**
  ([#40](https://github.com/shim9610/figgy/issues/40)). Categorical
  bar, box plot and radar documents open in `FiggyChart`; `FiggyBoundedChart`
  is the radial chart's host. Migrations are under
  [Migrating from the bounded group](#release-0190-bounded-migration).
  - **Asynchronous radial picks.** `FiggyBoundedChart.pick`, `hover` and
    `hit_decoration` return Promises, because a radial chart picks its slices on
    the GPU ([#40](https://github.com/shim9610/figgy/issues/40)).
  - **Categorical documents in the Cartesian wrapper**
    ([#40](https://github.com/shim9610/figgy/issues/40)).
    `FiggyChart.set_categorical_document(json)` opens a `CategoricalChart`
    document as category bars (`Config::from_categorical`), registering its
    positions and value columns and fitting the value axis.
    `selection_details()` reports a selected bar's `category_id`,
    `category_label`, `value`, `direction` and `mode`, and `step_selection`
    walks the categories and the series of the bar group. `FiggyBoundedChart` no
    longer has the `"categorical"` family; creating one with it is an error that
    names the new method.
  - **Record and ragged registration**
    ([#40](https://github.com/shim9610/figgy/issues/40)).
    `FiggyChart.register_record(id, fields)` registers or replaces a box plot
    record from an object of `Float32Array`/`Float64Array` fields keyed by
    field name, and `FiggyChart.register_ragged(id, values, offsets)` a ragged
    column from two `Float64Array`s. Both are additive.
  - **Box plot documents in the Cartesian wrapper**
    ([#40](https://github.com/shim9610/figgy/issues/40)).
    `FiggyChart.set_boxplot_document(json)` opens a `BoxPlotChart` document as
    box plot series (`Config::from_boxplot`), registering its positions column,
    one record per series and, for a series with outliers, its ragged outlier
    column from the borrowed summaries, and fitting the value axis (a tenth of
    the span as padding, nice ticks) unless the document fixes `value_range`.
    `selection_details()` reports a selected box's `category_id`,
    `category_label`, `index`, `direction` and its statistics read back from the
    record (`null` for a missing one), and `step_selection` walks the categories
    and the series of the box group (boxes, never outliers). `FiggyBoundedChart`
    no longer has the `"boxplot"` family; creating one with it is an error that
    names the new method.
  - **Radar documents in the Cartesian wrapper**
    ([#40](https://github.com/shim9610/figgy/issues/40)).
    `FiggyChart.set_radar_document(json)` opens a `RadarChart` document as radar
    series on a polar chart (`Config::from_radar`), registering its positions
    column and one value column per series from the borrowed values, and fitting
    the radius axis (from zero when no value is negative, nice ticks, the
    document's `ring_spacing` kept) unless the document fixes `value_range`.
    `selection_details()` adds a selected vertex's `category_id` and
    `category_label`, and `step_selection` steps the vertices of the series and
    across the radar series. `FiggyBoundedChart` no longer has the `"radar"`
    family; creating one with it is an error that names the new method.
  - **Value labels** ([#40](https://github.com/shim9610/figgy/issues/40)). `pick_data` reports a label as `{ kind: "value_label", source_id,
    series_id, category_index, label_id, distance_px }`, and `pick_point` on
    a chart that draws value labels reports a label under the pointer before
    any point, as `{ source_id, series_id, point_index, distance_px,
    label_id }` with the category as `point_index`.
    `FiggyChart.press_value_label(label_id)` (and the element's
    `press_value_label`) selects the label and starts its drag; `on_move`
    writes the series' `labels.offsets` and `on_release` ends it.
    `step_selection` does not step a label; `selection_details()` reports its
    `category_id`, `category_label`, `text`, `offset` and `label_id`.
  - **The radial chart host**. `FiggyBoundedChart` serves only the
    radial chart. The Rust type is `FiggyRadialChart`, exported to
    JavaScript as `FiggyBoundedChart` with the same methods and the
    `"radial"` family argument. The `"categorical"`, `"boxplot"` and
    `"radar"` families stay errors naming the `FiggyChart` method for this
    release; an unknown family and a canvas below 160 × 160 name the radial
    chart in their errors. `FiggyChart.step_selection(dx, dy)` calls
    `Config::step_selection` (see [Model](#release-0190-model)); it steps as
    before, except that a column the wrapper has not registered counts as
    empty instead of trapping.

- **SVG and PDF export** ([#48](https://github.com/shim9610/figgy/issues/48)).
  `FiggyChart::export_svg(scale) -> String` and `export_pdf(scale) ->
  Uint8Array` export the document over the chart's clear colour, as
  `export_png`; `FiggyBoundedChart` (the radial chart) has the same two. The
  `<figgy-chart>` element's `export_svg` / `export_pdf` run as `export_png`
  does: they throw while another chart operation is running and reject a
  chart shown from a stream. The web demo (`index.html`) has SVG and PDF buttons beside the PNG
  one.

- **Broken axes** ([#200](https://github.com/shim9610/figgy/issues/200)).
  `set_config` takes an axis' `breaks` and `get_config` writes it back,
  leaving it out where absent; nothing else is new in the wrapper. A
  streamed chart with breaks is refused as the renderer refuses it.

- **Energy-level (Grotrian) diagrams** ([#203](https://github.com/shim9610/figgy/issues/203)).
  `set_config` and `set_series` take the new series kind, category rich
  labels and groups and the plot fill as JSON. `pick_point` answers an
  energy-level hit whole (its kind, row and, for a label, `part`); new
  `press_energy_label(series_id, part, index)` selects a label and starts
  its drag, which writes the row's `label_offset`. Group headers drag
  through the decoration routes like the other chrome.

- **Grotrian diagrams at atlas scale** ([#205](https://github.com/shim9610/figgy/issues/205)).
  `set_config` and `set_series` take the new keys (`category_window`,
  `breaks.sizing`, `bands`, `style.band`, a subplot's `marker`) as JSON. On
  the base layer every subplot's frame (`subplot_<i>:frame`) and its own
  decorations answer `hit_test` and `on_press` over the parent's: a press on
  a subplot's plot selects its frame, `on_move` drags the subplot by whole
  pixels, anywhere, and its handles resize it; the wrapper holds the display
  placement during the drag and `on_release()` releases it, so
  `on_release()` can now throw a renderer error. New
  `set_subplot_area(index, x, y, width, height)`, `subplot_area(index)`,
  `set_subplot_background(index, color)` and `insets()`, on `FiggyChart` and
  `<figgy-chart>`; `AxisPreset.Grotrian` is the new value `apply_axis_preset`
  takes. `pick_point` answers a band as its first level and a band
  label with `part: "band"`; `press_energy_label(series_id, "band", index)`
  drags it into the band's `label_offset`.

- **`selection_details()` reports a selected energy-level label**
  ([#318](https://github.com/shim9610/figgy/issues/318)). A selected label
  of an energy-level series was looked up in the categorical
  `labels.text`, which that series does not have, and the call rejected
  with "selected label no longer exists". It now reads the row that
  `part` and `category_index` name (a level, transition, limit or band)
  and reports `index`, `part`, the row's `id`, its `label` (rich text or
  `null`), its plain `text` (or `null`) and its drag `offset`. A label of an
  energy-level series without `part` is refused with an error that says so.

<a id="release-0190-bounded-migration"></a>

### Migrating from the bounded group ([#40](https://github.com/shim9610/figgy/issues/40))

The migrations of the bounded group in one place; the model, renderer and browser
entries above describe the changes.

- **Readers.** `CategoricalChart`, `BoxPlotChart` and `RadarChart` are the
  readers for documents written before 0.13. Open a document with
  `Config::from_categorical`, `Config::from_boxplot` or `Config::from_radar`,
  which return the `Config`, its series and the `SeriesUpload`s that borrow
  the document's values. Upload them (the positions with
  `Renderer::add_column`; a bar group's value columns together with
  `add_columns`; each box plot record with `upsert_record` and the
  `BOX_PLOT_RECORD` schema and each outlier column with `upsert_ragged`;
  radar values with `add_column`), fit the value or radius axis with
  `Chart::auto_fit_layer_union` when the document fixes no range, draw with
  the Cartesian `Renderer` and pick with `pick_chart_data` (a bar or a box
  answers `PickedData::HistogramBin` with its category row, a radar vertex
  `PickedData::Point`, a value label `PickedData::ValueLabel`). In the
  browser, `FiggyChart.set_categorical_document`, `set_boxplot_document` and
  `set_radar_document` do all of it.
- **Removed renderers, types and functions.** `CategoricalRenderer`,
  `CategoricalFrame` (`bar_rect`, `hit_test`, `decorations`, …),
  `CategoricalError`, `BoxPlotRenderer`, `BoxPlotFrame` (`hit_test`,
  `part_rect`, `box_rect`, `plot_rect`, `decorations`, …), `BoxPlotPick`,
  `BoxPlotPart`, `BoxPlotError`, `RadarRenderer`, `RadarFrame` (`hit_test`,
  `part_rect`, `vertex_position`, `plot_rect`, `plot_circle`,
  `decorations`, …), `RadarPick`, `RadarPart`, `RadarError`, their shaders
  and layout modules and the bounded chrome only they used;
  `decoration::DecorationMap`, `BoundedAnnotationFrame::hit_test_active_layer`,
  `FrameBackground`, `RadialRenderer::set_background` and `background`,
  `RadialFrame::background`, `BoundedAnnotationFrame::draw_underlay` and
  `draws_underlay`, `RadialFrame::hit_test` and `hit_test_at_rest`;
  `CategoricalChart::segments`, `CategoryBarSegment`, the three documents'
  `label_text`, `CategoricalChart::bar_override`, their `reorder_categories`,
  `set_active_layer` and `normalize_title`, `RadarChart::is_emphasized` and
  `resolved_style`, and `DecorationElement.followers`. The
  `categorical_editor`, `boxplot_editor` and `radar_editor` examples are
  removed; `bounded_titles` is `radial_titles`.
- **The radial chart.**
  - Hit-test decorations with `frame.decoration_at(&chart, p)` instead of
    `frame.decorations().hit_test(p)`, name a hit with
    `frame.decoration_id(&chart, hit)` instead of `map.element(hit).id`, and
    drag with `frame.drag_decoration(&mut chart, hit, dx, dy)` instead of
    `map.drag_by(&mut chart.decorations, hit, dx, dy)`: `decorations()` is
    a `HitMap<RadialChart>`, queried with the chart the frame was prepared
    from.
  - Pick slices with `frame.pick(p)?.resolve().await?` (natively
    `resolve_blocking()`) instead of `frame.hit_test(p)`; `pick` takes
    `&Arc<RadialFrame>`.
  - Call `format_labels()` after building or editing slices, values, names
    or label formats, and `normalize_labels()` on a loaded document: the
    renderer draws `RadialSlice::text` and refuses a shown label without
    it. An exhaustive `RadialSlice` literal needs `text: None` (or use
    `RadialSlice::new`).
  - Build a radial `chart_title` as a `ChartTitleOptions` (zero offsets and
    band) where a `BoundedTitleOptions` was built.
  - Draw the annotation layer after the frame with `draw_overlay` alone;
    drop `set_background(FrameBackground::HostClear)` and `draw_underlay`.
    The radial chart has no value axes, so a span was never drawn on it.
- **Rust literals and matches.** `Config { .. }` adds `bar_groups: None`
  and `line_offsets: None` (a subplot's `config` likewise);
  a `data_render::ScatterTransform` literal adds `ternary_lt` and
  `ternary_r` (zeros on a rectangular chart);
  `AxisOptions { .. }` adds `categories: None` and `cross_at: None` (an
  exhaustive destructuring names both); `PolarOptions { .. }` adds
  `grid_shape: None`; a `RadarSeriesStyle` literal that names every field
  adds `fill_opacity: None`; the three series label types add
  `offsets: Vec::new()`; `data_render::SeriesLayers` adds
  `value_labels: None`; a `DecorationElement` literal drops `followers`
  (`..Default::default()` covers the additions). Exhaustive matches add
  `DataRenderType::{CategoryBars, BoxPlot, Radar, RangeBars, Ternary}`,
  `UploadValues::{BoxRecord, BoxOutliers, Dense}`,
  `PickedDataRef::ValueLabel` and `PickedData::ValueLabel`.
  `layout::axis_anchor(side, plot, cross)` takes the plot as
  `&RectF::from_rect(&data_area)` and a crossing value (`None` for the
  former anchor).
- **Web API.** `FiggyBoundedChart` keeps its JavaScript name, its methods
  and the `"radial"` family. `pick`, `hover` and `hit_decoration` return
  Promises: `await` them. A parsed radial document's slices without `text`
  get the text their label format writes, so remove or rewrite a set `text`
  after editing a value or a format. Replace
  `FiggyBoundedChart.create(canvas, "categorical" | "boxplot" | "radar",
  json, w, h)` with a `FiggyChart` and `set_categorical_document(json)`,
  `set_boxplot_document(json)` or `set_radar_document(json)`; the marks are
  picked with `pick_data` and selected through `picked_data`. The three
  family names are errors naming those methods for this release.
- **Look and behaviour changes.** A legacy document opened through a reader
  draws with the Cartesian or polar chrome instead of the former bounded
  layout: Cartesian margins (an explicit `decorations.data_area` is not
  carried), the Cartesian legend box, the export clear colour instead of
  `background`, the Cartesian selection outline or the polar picked ring
  instead of a brightened series, and the value labels described under
  Renderer; the marks themselves keep their places and shading (see
  [Renderer](#release-0190-renderer)). A legacy
  radar document's `style.emphasis_brightness` is kept in the document but
  not drawn. The radial title moves about 2 px down into its band and is
  clipped instead of refused when wider than the canvas, and a selected
  outside radial label outlines its text lines and its leader line.
- **Box plot statistics.** The renderer clamps unordered box statistics instead of rejecting them: the
  body spans `min(q1, q3)..max(q1, q3)`, the median is clamped into it, the
  stems reach the body, a notch needs both CI endpoints and a row with a
  missing required field draws nothing. `BoxPlotChart::validate` still
  rejects an unordered document, so a document drawn through the reader
  draws as before; a host that uploads its own records checks the order
  itself.
- **Stacked bar fit.** A `Stacked` bar group's value-axis fit comes from
  the per-column statistics, so its columns may be uploaded in any batches.

### Tests and guards

- **The static gate checks the standalone crates' lockfiles** ([#465](https://github.com/shim9610/figgy/issues/465)). `python3 ci/verify.py static` runs `cargo metadata --locked` on every crate under `tools/` and `examples/` that has its own `[workspace]` and `Cargo.lock` (`examples/egui`, `tools/loom-poller`, `tools/playground`), so a root dependency bump that leaves one of their lockfiles stale fails the gate instead of the repository job of the next master PR. Test: `ci/test_standalone_crates.py`.

- **Two browser tests assert what they mean** ([#381](https://github.com/shim9610/figgy/issues/381)).
  - `selection_details_browser::offset_lines_round_trip_hit_test_and_report_unshifted_values` expected `set_config` / `get_config` to return the sent config unchanged. Since the kernel's charts keep their layout fitted (`LayoutState::Fitted`, #364), `set_config` fits the margins to the new ranges' tick labels (a left `out_margin` of 49 for the `0..12` labels where the sent config had 39), as documented: the test now expects the sent config with `auto_layout` applied. It also drew one `frame()` before picking and placed its picks with the unfitted config; it now waits for `series_ready()` (a pick hits drawn ink, #389) and places them with the fitted one. Bisected over the first-parent merges: it passes at eaf7590 and fails from 65990ab (#364) on. No product change.
  - `compile_queue_browser::a_dropped_chart_issues_no_more_compiles` counted every `create*PipelineAsync` on the page. A wasm test that panics does not drop its locals, so a chart an earlier failed test leaked keeps compiling its set on its own device, and its compiles were counted (28 and 51 in two runs). The test now counts the compiles issued on the device its own chart requested, and waits for that device's compiles in flight only, so it passes whether or not an earlier test leaked a chart (checked with the stale exact-pipeline test, since replaced, still failing before it). The dropped chart itself never issued a compile after the drop. No product change.

- **The full shader set's prewarm runs on a page of its own** ([#381](https://github.com/shim9610/figgy/issues/381)). `a_renderer_with_a_broken_chart_prewarms_the_full_modules` moves from `tests/shader_prewarm_browser.rs` to `tests/shader_prewarm_full_browser.rs`. With both prewarms in one binary the page took 180 to 205 s on Chromium with SwiftShader, close enough to the browser runner's 240 s page budget (`ci/wasm_browser_test.cjs`) that a loaded machine timed it out. Most of it is the full set's prewarm: its synchronous creations keep the GPU process busy for about a minute after the asynchronous compiles of the same descriptors have finished, which keeping the asynchronous pipelines alive does not change. Apart, the pages took 34 s and 148 s. The tests are unchanged.

- **Shader sets** ([#299](https://github.com/shim9610/figgy/issues/299)). `shader_assembly` tests hold the two assemblies of every module to the fragments of `SET_FRAGMENTS` alone (four pairs, and the field grid's fifth where the module splices `field_grid.wgsl`), hold each basic fragment's functions to its full twin's signatures (16 in all) and a type both declare to the same members, forbid any other fragment from reading a member of `AxisCuts` or calling a function only a full fragment has, and hold every draw function to one read of the whole `transform` uniform; every assembly of both sets parses, validates and passes the browser-constant scan. The compile coverage test (`shader_compile_tests`) builds a renderer of each set, requires every module of both to be compiled with every entry measured (the bar module's `vs_main` / `vs_mapped` are the public builders' and exist only in the full module's pipelines), and requires the prewarm contract to hold no entry keyed by a full source. `tests/axis_break_render.rs` holds, for an axis break, a probability axis and polar coordinates each: the feature on the base chart, an overlay, a subplot or a subplot's overlay (polar: the base chart or a subplot) moves the renderer to the full shaders through an export, a registration, `set_chart_config`, `set_chart_state` and a prepared frame, and the chart then picks, while a chart without it keeps the basic shaders through an export, a pick and a prepared frame; a chart with none of them exports and draws on screen the same pixels through the basic shaders and, after the feature came and went, through the full ones, at 1x and 2x, and the chart with the feature the same pixels as on a new renderer; picks of a plain chart answer the same through either set. For a break it also holds that picks answer on its pieces and nothing in the gap, that `fit_ranges` and the GPU auto-fit give the same ranges on either set, and that a streamed chart that gains a break is refused with `StreamedBreak`. `streaming_request_tests` holds an active stream draw whose chart gains a break: the job ends, a new one is refused with `StreamedBreak`, and the renderer is on the full shaders. `arc_mutation_tests` holds the refusal of a transform with cuts, a probability code or the polar flag by the arc scan on basic shaders. `tests/shader_set_scenes.rs` draws every Cartesian scene of the playground catalogue through the basic modules and through the full ones and holds the two exports to the same pixels at 1x and 2x: every channel, premultiplied by alpha, within one level, except where a pixel is partly covered in either export (the scenes with a break, a probability axis or polar coordinates select the full modules themselves and are held to that). The allowance comes from measurements on DX12 (WARP and DXC) and Metal: a scene drawn twice through one set is identical, while the two sets, as two shader programs, round a few edge pixels differently, by one level and, at 3D arrowhead tips, by up to 51 levels of alpha in partly covered pixels. The DXIL of the two sets shows why: DXC compiles with fast-math flags, which WGSL's reassociation rule allows, and orders the same arrow corner sum differently in each program ([#304](https://github.com/shim9610/figgy/pull/304)). Vulkan draws both identically. On a mismatch the test reports the largest channel difference, how many pixels differ by at most 1, 8 and 32 levels and where, and saves both exports under its `CARGO_TARGET_TMPDIR`. `shader_consistency` lists the functions each pair of fragments both define as assembled alternatives, as the vector and surface layers' are. `axis_break_render` also holds a renderer created on each set (`RendererDevice::with_shader_set`) to the same pixels as one that was upgraded, and `require_shader_set` to upgrade-only and idempotent. The browser test `shader_set_browser` (web crate) holds: a chart created without options creates and issues basic modules only; `require_shader_set("full")` issues the full twin of every pipeline `create` issued, once; `shaders: "full"` creates no basic module and issues no basic compile; and six invalid option values are refused with their messages before anything is created. The element's Node test holds the `shaders` attribute through to the create options, the property's round trip and upgrade, and the refusal of invalid values. The browser test `shader_prewarm_browser` holds a renderer that is handed a broken chart and prewarms every full module from its twin's contract entries.

- **Subplot text scale** ([#292](https://github.com/shim9610/figgy/issues/292)). The model tests pin the factor for full-size, larger, half-size and tiny cells with both clamps, the resolved chart against the stored one for every covered text size, `Fixed`, the JSON round trip and an older document, the hit regions and drags of a scaled subplot's text, and `auto_layout` fitting a small cell at 1x and 2x. `tests/auto_layout.rs` fits a small cell with the real text measure and checks at 1x and 2x that titles clear labels, nothing overlaps or leaves the cell, the title's ink in the PNG fills its hit region, drags keep the stored sizes and a resized cell invalidates the chart. `tests/vector_export.rs` compares the SVG, PDF and PNG of an `Auto` cell with the same cell written at its drawn sizes, at 1x and 2x. The SSOT matrix gains the mode and the two resizes that move the factor. The playground's energy-level scene writes its inset's text at full-chart sizes instead of shrinking its tick labels by hand; it draws them at 10 px as before.

- **Monotonic-x lines** ([#271](https://github.com/shim9610/figgy/issues/271)).
  `tests/monotonic_render.rs` compares the envelope draw with the full line
  draw (byte-identical for sparse views at 1x and 2x, within one pixel for
  dense and mixed views, appends, slides and sub-pixel gaps; strokes up to
  120 device pixels draw their edges byte-identically after a zoom) and
  covers every mapping change that takes the source, the editor's
  refusals, the interactions, layers, round trips and 300 channels;
  `monotonic_browser.rs` and `figgy-chart.test.mjs` cover the browser
  calls. `SceneKind::Monotonic` (four channels of 200 000 samples) puts the
  series into the decoration oracle, vector export and `auto_layout`
  sweeps, exported through `ExportSource::Monotonic`.
- **Monotonic-x cost probe** ([#271](https://github.com/shim9610/figgy/issues/271)).
  `examples/monotonic_bench.rs` times a monotonic chart on the native GPU
  through `set_monotonic`, `append_monotonic`, `prepare_monotonic` and
  `paint_prepared`: one full call of N samples, sliding appends to a
  window, and a 1x export check that the drawn line covers each pixel
  column's data range and keeps every one-sample spike. The data is f64,
  or i16 counts on a y axis printed in volts.
- **Released documents are checked by what they draw** ([#160](https://github.com/shim9610/figgy/issues/160)).
  `tests/released_documents.rs` requires each released document to parse,
  read back as the same value after a save and re-serialize unchanged from
  then on; it no longer requires the released bytes back.
  `tests/released_documents_render.rs` exports every released chart
  document (the categorical, box plot and radar documents through their
  readers) at 1x and 2x before and after the save and requires identical
  pixels. Fixtures written by figgy-model 0.12.1 cover the radial,
  categorical, box plot and radar charts, default and edited.
- **Feature tests.** Each new chart family or feature has a render test
  that checks drawing at 1x and 2x, picks against paint
  (`pick_draw_agreement`), selection, overlays and subplots, exports and
  the streaming refusal, and a catalogue scene the decoration oracle
  sweeps: `vector_render` (streamlines), the offset tests in
  `line_area_step` and the renderer (offset spectra), `tests/auto_layout.rs`
  (with a second oracle sweep of every Cartesian scene through
  `auto_layout`), `tests/math_text.rs`, `category_bars_render`,
  `box_plot_render`, `radar_series_render`, `value_labels_render`,
  `radial_render`, `tests/vector_export.rs`, `tests/axis_break_render.rs`
  and `tests/energy_levels_render.rs`. The model's unit tests cover each
  feature's validation, serde and `step_selection`, and the SSOT
  invalidation suite classifies every new field.
- **Vector export checks** ([#48](https://github.com/shim9610/figgy/issues/48)).
  Every catalogue scene at 1x and 2x in SVG and PDF reads back, part by
  part, as what the export was given (within 0.01 px;
  `support/svg_parts.rs`, `support/pdf_structure.rs`). With decorations
  hidden each data image is the PNG export's crop byte for byte; with them
  shown the layers composite to the PNG within 1/255 for all but 0.05 % of
  the channels. Size budgets: 256 KiB SVG and 128 KiB PDF outside the
  images, images within 1.05 times the PNG.
- **Browser software GPUs.** Shaders new in this cycle were reworked so
  Chromium's software GPU (SwiftShader) builds and runs them: the field
  contour and violin picks and the contour paint grew its GPU process past
  12 GB and lost the device, and Chrome's WGSL compiler refused a NaN
  constant, a literal past `f32::MAX` and a `fwidth` after a
  fragment-dependent return in eight modules. Pixels and picks are
  unchanged. `no_assembled_module_holds_a_constant_a_browser_refuses`
  (`shader_assembly`) scans every assembled module for the two constant
  forms.
- **Shader guards.** `shader_consistency` rejects a choice by a 0/1 flag
  that drivers may evaluate inexactly: an unguarded `mix` by a flag, a flag
  as a factor of a hand-written blend and a `select` by a log flag (the
  flags are listed in SHADER_COMMON §3.1,
  [#47](https://github.com/shim9610/figgy/issues/47)).
  `every_wgsl_function_is_defined_once_outside_the_allowlist` fails on a
  WGSL function defined in more than one product shader;
  `every_assembled_module_parses_and_validates`,
  `wgsl_constants_equal_their_rust_constants` and
  `mirrored_struct_layouts_match_their_rust_twins` keep the shaders and
  their Rust constants and structs in step
  ([#46](https://github.com/shim9610/figgy/issues/46)).
- **Code guards.** `model_struct_hand_offs_name_every_field_outside_the_allowlist`
  fails on a `..` rest pattern on a model type in product code; per-field
  mutation tests walk every serialized leaf of a document and fail when a
  cached output changes while its key does not
  ([#46](https://github.com/shim9610/figgy/issues/46)).
  `python3 ci/verify.py static` runs a clippy gate (`clippy.toml`) that
  fails on `unwrap`, `expect`, `panic!`, `unreachable!` or an assert macro
  in product code ([#152](https://github.com/shim9610/figgy/issues/152)),
  and builds the model and the renderer, with their unit tests, without
  the `helpers` feature ([#266](https://github.com/shim9610/figgy/issues/266)).
- **Test suite** ([#47](https://github.com/shim9610/figgy/issues/47),
  [#40](https://github.com/shim9610/figgy/issues/40)). 20 duplicate tests
  are removed and 7 pairs merged, each keeping every check. The streaming
  feasibility probes are removed with the frozen streaming paths they
  probed, the model's serde checks run as one test per file, and the
  visual probes became pixel tests. The tests and support files that test
  only the radial chart are named for it (`bounded_interaction` →
  `radial_interaction`, `support/bounded_decorations.rs` →
  `radial_decorations.rs`, and likewise for the label layout, browser and
  area tests); the legacy renderers' tests (`categorical_render`,
  `boxplot_render`, `radar_render` and their browser tests) are removed with
  them.
- **Dev-dependencies.** `figgy-renderer` and `figgy` gain a `serde`
  dev-dependency for the mutation walker. `figgy-renderer` gains the
  `cpu-twin` feature (`renderer::pick::cpu_twin`, CPU reference
  implementations for tests, hidden from the docs), which its own tests
  enable through a dev-dependency on the crate itself; a packaged crate
  builds its tests without it. The tests run the async API on a small
  executor in `tests/support/gpu.rs`. No product dependency changes.

### Documentation

- **Shader sets** ([#299](https://github.com/shim9610/figgy/issues/299)). `SHADER_COMMON.md` lists the five fragment pairs and describes the two assemblies, what a fragment may use of a full fragment's code and the one read of the transform per function (§4); `ARCHITECTURE.md` (English and Korean) describes the renderer's set, which features select the full one, the switch and where such a chart is refused.

- **Subplot text scale** ([#292](https://github.com/shim9610/figgy/issues/292)). `CONFIG.md` (English and Korean) documents `Subplot::text_scale` and the rule, `INTERACTION.md` the hit regions, drags and invalidation, `USAGE.md` (both languages) `Subplot::with_text_scale`, `WASM.md` the two wrapper calls and `crates/web/SCHEMA.md` the JSON key. The gallery pages describe the regenerated small-multiples figure.

- **Monotonic-x lines** ([#271](https://github.com/shim9610/figgy/issues/271)).
  `crates/model/MONOTONIC.md` (English and Korean) describes the core, the
  renderer side and the rules M1–M7; `USAGE.md` (both languages), `API.md`
  and `WASM.md` gain the calls.

- **Streamlines** ([#51](https://github.com/shim9610/figgy/issues/51)).
  `CONFIG.md` (both languages) gains the streamline section next to the
  vector field one, `SCHEMA.md` (in Korean) the render type's form and its
  serde rules, and `SHADER_COMMON.md` the arc slots, the mapped stroke, the
  path form and the arrowhead pick.

- **Offset spectra** ([#50](https://github.com/shim9610/figgy/issues/50)).
  `CONFIG.md` (both languages) describes `LineOffsets`, `INTERACTION.md`
  the panels, the pick order, selection, fit and export, and `SCHEMA.md`
  (in Korean) the `line_offsets` key.

- **`auto_layout`** ([#44](https://github.com/shim9610/figgy/issues/44)).
  `API.md` lists it among the convenience helpers, `CONFIG.md` points the
  label section to it, `README.md` lists it under embedding, and the
  playground README describes the scene and the "Auto layout" button. The
  Korean section of `CONFIG.md`, `WASM.md`, `SCHEMA.md` and `README.ko.md`
  say the same.
- **Adaptive log ticks** ([#42](https://github.com/shim9610/figgy/issues/42)).
  `CONFIG.md` (both languages) describes `AxisOptions::log_ticks` and the
  `major_spacing`, `minor_count` and `link_x` rows that it changes,
  `API.md` the range helpers and label density, `INTERACTION.md` the
  adaptive labels as their side's label group, and `SCHEMA.md` (in Korean)
  the JSON values and the editing rule.
- **Browser product status**
  ([#57](https://github.com/shim9610/figgy/issues/57)). The documentation describes
  `crates/web` (`figgy`: `FiggyChart`, `FiggyBoundedChart` and `<figgy-chart>`)
  as figgy's browser product, maintained with the renderer, instead of an
  integration example. The package keeps its own version and `publish = false`;
  its publication target is still open. No API, serialized field or build
  change.
- `SHADER_COMMON.md` is the contract of the shared shader fragments
  (layouts, bindings, invariants, the flag table of §3.1) and names the
  file that holds each block. The contributing guide, the CI guide and the
  guides point at the file each item lives in.
- **The bounded group, classified per chart**
  ([#40](https://github.com/shim9610/figgy/issues/40)). The guides, in
  English and Korean, describe the radial chart as the DataLess chart and
  `FiggyBoundedChart` as its host, and the three legacy documents as
  readers:
  - `CATEGORICAL.md` describes the `CategoryBars` series on a `Config` with
    a categorical axis and `Config::from_categorical`;
  - `BOXPLOT.md` the `BoxPlot` series, its record and ragged sources, the
    box group, the clamping, styles and overrides, value labels, the fit,
    picking and the reader;
  - `RADAR.md` the `Radar` series on a categorical angle axis, its style,
    labels, picking, the fit and the reader, and `POLAR.md` the categorical
    angle axis and `grid_shape`;
  - `INTERACTION.md` (Value labels) the drawn value labels, their pick,
    selection and drag;
  - `CONFIG.md`, `API.md`, `WASM.md` (section 8 is the radial chart host;
    its anchor is unchanged), `USAGE.md`, `ARCHITECTURE.md`, `RADIAL.md`,
    `GALLERY.md`, `SCHEMA.md`, `SHADER_COMMON.md` and the READMEs describe
    the series kinds, `bar_groups`, `cross_at` and the
    `set_categorical_document`, `set_boxplot_document` and
    `set_radar_document` methods. The categorical, box plot and radar
    gallery images are regenerated with their labels.

- **SVG and PDF export** ([#48](https://github.com/shim9610/figgy/issues/48)).
  `USAGE.md` describes the API, the page size and the omissions,
  `ARCHITECTURE.md` the export pipeline, `WASM.md` the browser methods and
  their streaming rejection, `INTERACTION.md` what the files hold of each
  interaction, `RADIAL.md` the radial export and `API.md` the return types,
  in both languages where the guide has them.

- **Broken axes** ([#200](https://github.com/shim9610/figgy/issues/200)).
  `CONFIG.md` (both languages) gains the `breaks` row and the
  `AxisBreaks` section, `SCHEMA.md` (in Korean) the JSON form and its
  rules, and `SHADER_COMMON.md` the `Transform` break table and the cut
  remap.

- **Energy-level (Grotrian) diagrams** ([#203](https://github.com/shim9610/figgy/issues/203)).
  `CONFIG.md` (both languages) gains the `EnergyLevels` row and section,
  `rich_label`, `category_groups` and `plot_background`, and `SCHEMA.md`
  (in Korean) their JSON form.

<a id="release-0181"></a>

## crates.io patch — renderer 0.18.1 / model 0.12.1 / figgy 0.15.1 (2026-10-21)

Selection boxes, hit tests and picks now come from the same functions that
draw the element, instead of a separate estimate
([#37](https://github.com/shim9610/figgy/issues/37)). Logarithmic axes draw
large values at their height on Metal, DX12 and browsers. No public API is
removed or changed in signature; the additions are listed at the end. No
serialized field changes: documents written by model 0.12.0 parse and
re-serialize byte for byte. The WASM integration example advances to 0.15.1
with the renderer dependency and is not published (`publish = false`).

- **Tick labels.** For axis and colourbar tick labels, `bounds` is the union
  of the labels the raster draws, and the hit region is the selection box
  around them. Before, both came from a representative strip: a sample-width
  band across the axis, and the data area (or the bar) along it. End labels
  hung outside it, wide labels left it, and an empty band beside narrow
  labels was selectable. Polar angle and radius labels hit on each drawn
  label, where their outline is drawn.
- **Tick-label drag.** Dragging labels along their axis moves the selection
  box and the hit region with them again. Since 17d5d9b (2026-08-17) the
  strip dropped `label_offset_x` on top and bottom labels and
  `label_offset_y` on left and right labels. Overlay and subplot axis labels
  share the fix.
- **Axis lines and ticks.** A Cartesian or colourbar axis is selected inside
  the box around its drawn line and ticks. The polar radius ray hits on its
  line and every tick, instead of a fixed 4 px strip that cut longer ticks
  off.
- **Axis titles in layered documents.** Axis titles are placed on the
  expanded base panel the renderer draws, whose right margin follows the
  widest band of the group.
- **Legend and colourbar borders.** The legend box and the colourbar strip
  hit their whole border, including its outer half.
- **Annotations.** An item's bounds, hit test and selection box come from
  `annotation_shapes`, the shape list the raster paints:
  - strokes are grabbed across their width, and at least 3 px either side;
  - an arrow hits on its shaft and head only;
  - the labels of reference lines and arrows are part of the item.
- **Bars and box plots.** Picks follow the shader's coverage: the four
  subpixel samples, and the half-open ownership of shared stack edges. Every
  painted pixel picks its bar or box.
- **Output scale.** `Config::scaled` keeps the fixed tick-label gap and
  legend inset proportional by moving labels and legend through their
  offsets. Before, at 2x the bottom labels sat 2 logical px closer to the
  axis than at 1x. Only scaled display and export copies carry the
  correction.
- **WASM.**
  - The bounded wrapper prepares edits, adoption and new documents at the
    surface scale, so hits match the canvas between frames.
  - `decoration_bounds` returns the per-label boxes of polar tick labels as
    `labels`.
- **Data picks.** The GPU pick runs the draw's own shape functions, so a
  pick lands where the series paints:
  - markers use the scatter shader's distance for all 26 shapes, and
    zero-size markers, which draw a dot, pick and get the selection ring;
  - lines pick on the drawn stroke, with its minimum width, square caps and
    dash gaps;
  - sketch strokes and markers pick on what their style draws, and
    Milkyway and Constellation markers on their documented envelope;
  - point and grid vectors pick on the drawn arrow, and arrows that are not
    drawn do not pick;
  - the selection ring sits `radius_extra_px` outside the drawn marker, at
    every display scale;
  - subpixel histogram bins pick and outline as the envelope paints them,
    and the envelope fills from `bar.baseline`;
  - heatmap cells pick at the painted pixel centre and only where the fill
    is visible;
  - contour label gaps neither pick nor highlight.
- **Subplot selections.** A picked point, bin or cell of a subplot or
  subplot overlay series is highlighted. Expansion never handed a subplot
  the document's `picked_points` or `picked_data`, so no panel drew them.
- **Polar radius labels.** The ray's labels are thinned where their drawn
  boxes collide. They were thinned by their height on screen, as on a
  Cartesian left axis, so rotating the ray toward horizontal dropped all but
  one label.
- **Logarithmic axes on Metal, DX12 and browsers.** Values past about
  2^24 (1.7e7) were drawn at the wrong height, and from about 1e8 at the
  axis floor or not at all; smaller values were off by up to half a decade.
  The shaders chose between the linear and the logarithmic value with
  `mix`, which those drivers evaluate as `x + a * (y - x)`, so a large
  value swallowed its logarithm. A logarithmic axis now takes the
  logarithm directly, for the draw, the pick, the arrow slope and the
  logarithmic colour ramp; the linear arithmetic is unchanged.
- **Polar dash phase.** A dashed or sketched line on a polar chart restarts
  its dash phase when only the polar geometry changes (the inner radius,
  the sector, the zero angle or the direction). The arc-length cache key
  left the transform's polar words out and reused the previous lengths.
- **Pick compile time.** The pick shader is assembled from fragments, and
  only the exact variant a series needs is compiled, on its first pick.
  Enabling GPU picking compiles only the gate pipelines.
- **Tests.** Each element above has a test that compares its drawn pixels
  with its hit region and selection box. `pick_draw_agreement.rs` does the
  same for every data family at 1x and 2x. `scale_consistency.rs` checks
  bounds, label sets and box-filtered images at 1x, 2x and 3x.

Additions:

- the provided `MeasureText::drawn_parts` method. Its default returns
  `false`, so other implementations compile unchanged. The representative
  strip is removed: under a measure that does not lay tick labels and axes
  out, they have no bounds, because only the renderer knows where they are
  drawn. Every host in this repository uses the renderer's `CpuTextMeasure`;
  a custom `MeasureText` keeps axis and tick-label selection by forwarding
  `drawn_parts` to a `CpuTextMeasure`;
- `layout::DrawnPart`;
- `annotation::AnnotationShape`, `annotation::annotation_shapes` and
  `AnnotationElement::shapes`;
- `layout::LEGEND_BORDER_WIDTH`.

Left for [#38](https://github.com/shim9610/figgy/issues/38), because each
needs a public type to change:

- per-part hit regions of multi-part bounded decorations;
- masking a lifted radial label to its slice;
- drag containment measured on drawn bounds;
- annotation label gaps proportional to the Cartesian display scale.

Still approximate after this release: a selected grid-vector cell is
outlined as a whole cell; band fills pick by opacity only; histogram columns
with mixed signs may pick a bin the envelope does not paint; streamed
sources keep their existing pick behaviour.

<a id="release-0180"></a>

## crates.io release — renderer 0.18.0 / model 0.12.0 / figgy 0.15.0 (2026-10-20)

Renderer 0.18.0 and model 0.12.0 are new 0.x minor versions on crates.io. Cartesian charts
gain polar coordinates, vector fields, point colour and size maps, area fills
and step lines, secondary Y axes on overlay layers, and subplots. A radar
family joins the radial, categorical and box plot families, every chart
family gains an annotation layer, and the radial, categorical and box plot
charts gain independently styled titles. Automatic contour labels sit only on
crossed levels, and rotated label backgrounds are antialiased. New public
fields and enum variants break exhaustive struct literals and matches, and
some low-level `data_render` signatures change: see
[Migrating from 0.17.0](#migrating-from-0170). Documents written by model
0.11.0 and 0.10.0 parse and re-serialize byte for byte. The WASM integration
example advances to 0.15.0 with the renderer dependency and is not published
(`publish = false`).

### Polar coordinates

- `Config.polar: Option<PolarOptions>` (#26) draws a Cartesian document in
  polar coordinates: `bottom_x` is the angle axis, `left_y` the radius axis,
  and scatter and line series (with fills and steps), columns, picking and
  export reuse the rectangular paths. `PolarOptions` carries the zero
  angle, the direction, the angle unit (`Degrees` / `Radians`), an optional
  sector, an inner radius fraction, the segment interpolation (`Chord`, or
  `Arc { pieces }` subdividing each segment in data space so dashes and
  picking walk the same pieces) and the radial label angle. `None` (key
  absent) is unchanged. The angle is the x value in the angle unit,
  measured from the zero angle, so the circle is always one full turn:
  the `bottom_x` range (`set_x_range`) chooses only which angle ticks,
  spokes and labels are drawn, and `sector` shows part of the circle.
- The shared `Transform` block grows from 112 to 144 bytes with the polar
  constants (`polar_angle`, `polar_extent`); `data_to_ndc` branches to
  `polar_ndc` and `sample_valid` masks a radius below the axis start
  (`SHADER_COMMON.md` §1 and §4, every synced
  shader, `ScatterTransform`, the pick shader and the CPU twin
  `polar_projection`). The line shaders' `step_piece` helpers take a mode
  word whose upper bits are the arc pieces; the area fill's baseline
  projects through the same mapping. The vertex entries of the scatter and
  line shaders hand the fragment stage polar clip varyings, so a primitive
  past the outer ring (a zoomed-in radius axis), inside the hole or across a
  sector edge is cut there, as the data-area scissor cuts a rectangular
  chart.
- The grid draws rings and spokes, the angle axis is the outer ring with
  its labels around it and the radius axis the ray at the radial label
  angle; new `LabelFormat::Degrees` and `LabelFormat::Radians`. Dragging
  follows the polar frames: the ray turns around the centre
  (`radial_label_angle_degrees`), the angle labels move along their spokes
  (`bottom_x` `label_offset_y`, outward positive) and the radius labels in
  the ray frame (`left_y` `label_offset_x` along, `label_offset_y` across);
  the ring and the top and right axes register nothing. A selection of the
  angle or radius tick labels outlines each label where it is drawn, not one
  box around the whole circle: `SelectionBox` gains `outline`
  (`SelectionOutline::Rect`, or `TickLabels(side)`, which
  `AxisLabelElement` reports in polar mode), and the renderer boxes every
  label of that side from the same layout the axes draw. New
  `Draggable::drag_from` and `Config::nudge_from` carry the pointer
  position these rules read (`DragConfig::nudge_at` for state types); the
  defaults fall back to `drag_by` / `nudge`, and `FiggyChart::on_move`
  sends the position. `Config::polar_geometry` returns the shared polar
  circle (`PolarGeometry`: centre, outer radius and hole radius in pixels).
  Annotations draw only ratio-anchored text and arrows; data anchors,
  reference lines and spans are skipped with `AnnotationSkip::NoValueAxis`.
  CPU and GPU picking project each sample through the same polar mapping as
  the draw.
- Histograms, fields, contours, error bars, vectors, `overlays`, a
  logarithmic or inverted angle axis, a step line under `Arc` interpolation
  and streamed sources are explicit errors in polar mode; polar and
  rectangular subplots mix in a document.
- New example `polar_plot.rs`, a playground scene and `CONFIG.md`
  ("`PolarOptions`").

### Radar charts

- New bounded family `RadarRenderer` / `RadarChart` (#26). A
  `RadarChart` holds 3 to 64 `categories` (one spoke each), 1 to 16
  `RadarSeries` with one value per category, a shared value axis
  (`value_range`, `ring_spacing`; `None` fits a nice axis over the data,
  starting at zero unless a value is negative), `RadarStyle` (start angle,
  direction, polygon or circular grid, ring and spoke colours, line width,
  fill opacity, marker shape and size, emphasis brightness), an optional
  per-series `RadarSeriesStyle`, data `labels` (`None`, `Values`,
  `Emphasized`), `hovered` / `selected` `RadarTarget`s and
  the common `decorations`, `chart_title`, `active_layer` and `annotations`
  fields. A non-finite value breaks the outline at its spoke and drops the
  series' fill and marker there. Per-spoke normalization is the host's job.
- The renderer draws fills, outline segments and vertex markers as signed
  distances in its own `radar.wgsl` pipeline over a CPU-rasterized grid, with
  the bounded frame cache, label-raster reuse across hover and selection,
  `hit_test` returning `RadarPick { target, part }` (`Marker` names a vertex,
  `Outline` and `Fill` the series), the shared decoration map (new
  `DecorationId::SpokeLabel { category_id }` for the category labels, the ring
  labels as `AxisLabel(Left)`), the annotation layer with ratio anchors, PNG
  export at scales from 0.5 to 4 (on a canvas of at least 240 × 240 logical
  pixels), and the `FiggyBoundedChart` web host (`"radar"` family;
  `step_selection` walks series, or a selected vertex's series' vertices).
  Playground scene, `radar_gallery` and `radar_editor` examples,
  `RADAR.md`.
- The value axis is `value_range` / `ring_spacing`, not a full
  `AxisOptions`; markers are `None`, `Circle` or `Square`; a `RadarTarget`
  names a vertex through its optional `category_id` and the whole series
  without it. JSON without the family is unchanged.

### Vector fields

- New `DataRenderType::Vector { components, style }` draws an arrow per sample
  (#25). `VectorComponents::Points { u, v }` reads one (u, v) column pair
  index-aligned with the series' x / y anchors; `VectorComponents::Grid { u, v }`
  reads two matrices declared like a heatmap's (`MatrixRef`, same orientation
  and layout) over the series' coordinate columns, anchored on the coordinate
  under `Centers` and on the cell centre under `Edges`. `VectorStyle` carries
  the colour, shaft width, head length and width, a `min_length_px` below
  which an arrow is hidden, a `pivot` (`Tail`, `Middle`, `Tip`), the scale
  (`VectorScale::Pixels { px_per_unit }`: a fixed pixel factor, the direction
  following the axes' pixel-per-unit ratio; `VectorScale::Data { factor }`:
  the tip at `anchor + factor * (u, v)` in data space, so the arrow follows an
  inverted or logarithmic axis) and an optional `color_map` through
  `Config.colorbar` (`VectorColorMap::Column` for points, `::Grid` for grids).
  `VectorStyle::fit_scale` writes the scale from host statistics, like
  `PointSizeMap::fit_domain`.
- The shader is assembled in Rust from WGSL fragments with fixed interfaces
  (Cartesian projection, input form, arrow glyph, entry); the glyph works on
  an already projected tail and tip and does not depend on the projection.
  The shader compilation test compiles every assembled module. The arrow is
  six vertices per instance straight off the GPU column pool, with analytic
  coverage; no per-arrow value is stored. Common blocks:
  `SHADER_COMMON.md` §5.3.
- Point vectors pick, ring, hover and step through the existing point paths
  with the glyph's radius (half the wider of head and shaft); grid vectors
  pick and highlight by cell on their `u` grid, like a heatmap cell. Auto fit
  includes the tips of data-scaled point vectors (`GpuSeriesExtentMode::VectorTips`);
  pixel-scaled vectors and grid vectors fit their anchors, so a grid's
  data-scaled tips are not part of the fit. Streamed sources are rejected
  with an explicit error; stylized draw styles (Sketch, Milkyway,
  Constellation) skip vector series, and `draw_style_supports` returns
  `false` for them. The legend symbol is a rule with an arrowhead. The web
  `selection_details` reports `u`, `v` and, when colour mapped,
  `color_value` for both forms. The web `auto_fit_colorbar` also fits
  vector colour maps: a point vector's colour column and every column of a
  grid vector's colour grid.
- JSON without the variant is unchanged. New example `vector_field.rs`;
  guide text in `CONFIG.md` ("Vector fields") and `web/SCHEMA.md`. New in
  the low-level `data_render` module: the `vector` module
  (`ColumnVectorLayer`, drawn through `SeriesLayers::vector`), and
  `FieldCellTables`, `create_field_cell_tables`,
  `create_field_cell_bind_group` and `FieldParamsGpu::cell_geometry`, which
  bind a grid vector's cell geometry for its cell pick and selected-cell
  outline.

### Point colour and size maps

- Scatter series (every marker-drawing `DataRenderType`) gain two optional
  value maps (#24). `DataScatterStyleConfig.point_color_map` colours each
  point by a value column through `Config.colorbar`, the same range, ramp and
  `nan_color` a heatmap uses, so the chart keeps one z scale; a colour-mapped
  series without a colourbar is rejected. `point_size_map` sizes each point by
  a value column over an explicit `domain_min..domain_max` onto
  `min_px..max_px`, by marker area (default) or radius; values outside the
  domain clamp, a non-finite value hides the point, and the domain is never
  inferred from the column (`PointSizeMap::fit_domain` writes it from host
  statistics). Precedence per channel is override > value map > style table >
  base.
- The shader reads the value columns from the GPU column pool on every draw
  and derives colour and radius in place; nothing per point is stored. The
  mapped scatter and pick-ring pipelines gain a group-3 bind group with the
  colourbar's parameters and ramp and two value-column vertex slots. The
  group holds `data_render::PointValueMapParamsGpu`, built by
  `create_point_value_map_bind_group_layout` and
  `create_point_value_map_bind_group` (`PointValueMapParamsGpu::NEUTRAL` for
  a series without maps); it is cached per series and rebuilt only when the
  colourbar or the size map changes.
- `pick_point` (CPU and GPU), the picked ring, PNG export at every export
  scale (0.25 to 8) and `selection_details` (new `color_value` /
  `size_value` fields) follow the mapped radius and colour.
  `Chart::auto_fit_colorbar_union` fits the column ids it is given, so a
  Rust host adds the colour-map columns to that list; the web
  `auto_fit_colorbar` includes them automatically. Streamed sources are
  rejected with an explicit error; stylized draw styles ignore the maps like
  the style table.
- JSON without the keys is unchanged. New example `value_maps.rs`; guide
  text in `CONFIG.md` ("Point colour and size maps") and `web/SCHEMA.md`.

### Area fills and step lines

- Cartesian line series can fill the area under the line or between two
  lines, and connect their samples with steps. `DataLineStyleConfig` gains
  `fill: Option<LineFill>` (`ToBaseline(f64)`, default `0.0`, or
  `ToSeries(SeriesRef)` for an index-aligned fill between this line and
  another series that shares the same x column), `fill_color: Option<Color>`
  (`None` derives the line colour at `DEFAULT_FILL_ALPHA` = 0.25 alpha; see
  `effective_fill_color`) and `interpolation: LineInterpolation`
  (`Linear` default, `StepPre`, `StepPost`, `StepMid` with the riser at the
  data-space midpoint). All three are `serde(default)` and omitted from JSON
  at their defaults, so existing documents parse and serialize
  byte-identically.
- The data pass gains a fill loop: every series' fill is drawn before every
  series' body and every picked highlight, each loop in SSOT series order
  with no automatic sorting, so another series' fill can never cover this
  series' line and fills composite in declaration order. The fill is a
  property of the line, not a hit target. The line shader gains the
  `vs_area` / `fs_area` entries on their own pipeline ("figgy line area
  pipeline"); the `Style` uniform keeps its 80 bytes, with the step mode in
  `primitive_flags` bits 2-3 and the fill-to-series bit 4 (SHADER_COMMON.md
  §2.2). Step pieces are drawn by the same line pipelines with a larger
  per-instance strip; the arc-length scan (`line_arc.wgsl`, `ArcParams.mode`)
  and the CPU and GPU pickers walk the same pieces, so dashes keep their
  phase through corners and a pick on a riser resolves to the nearer source
  index by position along the path. The streaming arc replay's parameter
  uniforms grow to 32 bytes.
- Constraints: fills assume x-monotonic series (a doubled-back series
  blends its overlapping trapezoids twice); fill between two series requires
  the same x column and rejects a different column, an unknown series or a
  self reference with `InvalidSeriesConfig`; both fills and step modes
  require GPU-resident columns and are rejected on streamed sources by
  `inspect_streaming_capability` and the streaming prepare path; a gap in the
  line breaks the fill where it breaks the line; a nonpositive baseline on a
  logarithmic y axis is clamped to the axis minimum instead of masking the
  area (an explicit exception to the nonpositive-sample rule).
- The legend mark of a filled series shows a band of the fill colour under
  its rule inside the fixed-width symbol field: `RichSegment` gains
  `rule_band: Option<Color>` (`serde(default)`, omitted when `None`) and
  `series_symbol_segments` emits it. Editing `fill`, `fill_color` or
  `interpolation` moves the data revision like any other `render_type`
  change, leaves the view and selection revisions alone, reuses column
  allocations and refreshes the first frame to a fresh renderer's output.
  The GPU picker's query uniform gains the step mode (320 bytes with the
  point size map and polar fields); the pick registry signature includes it,
  so a step edit rebuilds only that series' pick slot. `DataLineStyleConfig`
  implements `Default`.
- New in the low-level `data_render` module: `ColumnAreaLayer` (the fill
  layer in `SeriesLayers::area`), `line_strip_vertex_count(per_piece,
  interpolation)` and `LINE_PRECISE_VERTICES_PER_INSTANCE`. See the
  configuration reference ("Area fill and step lines") and the interaction
  guide.

### Overlay layers

- Layer addressing, shared by overlay layers, subplots and the annotation
  layer: `Config`, `RadialChart`, `CategoricalChart` and `BoxPlotChart` gain
  `active_layer: LayerRef`, the layer that receives pointer input: `Base`
  (default), `Overlay(i)`, `Annotations`, `Subplot(i)` or
  `SubplotOverlay(i, j)` (see Subplots). The field is `serde(default)` and
  omitted from JSON at `Base`, so existing documents parse and serialize
  byte-identically. `DecorationId` gains `Overlay { layer, inner }`
  (`overlay_<n>:<inner id>`), which `HitMap::for_active_layer` registers for
  the active overlay.
- `Config` gains `overlays: Vec<OverlayLayer>` (#11):
  secondary Y axes drawn on the right side of the shared data area, each
  scaling the series it lists. `OverlayLayer { y_axis, series, legend }` holds
  only what may differ per layer; the chart area, both X axes, the title, the
  grid, the merged legend, the colourbar and `draw_style` exist once on the
  parent. The field is `serde(default)` and omitted when empty, so existing
  documents parse and serialize byte-identically. `Config::expand()` is the
  one expansion path into internal single-layer panels that share the group
  data area (`Expansion { panels, data_area }`); `Config::margins()` now
  reports the group right band, `fit_to_data_area` / the data-area drag write
  it through the parent axis, and `Config::scaled` scales overlay axes and
  legends. `Config::layer_of_series`, `validate_overlays`,
  `active_layer()` (out-of-range fallback) and `set_active_layer` complete the
  model API.
- Interaction target layer: `Renderer::set_active_layer` / `active_layer`
  (also on `WindowedRenderer`) store the layer, clear the element selection
  on a change and recover an out-of-range index to `Base` through every
  registry entry point. `HitMap::for_active_layer(cfg)` registers the shared
  elements first and the active overlay's `OverlayAxisElement` /
  `OverlayAxisLabelElement` / `OverlayAxisTitleElement` /
  `OverlayLegendElement` last (`overlay_<n>:…` ids); their drags write back
  into `overlays[n]` only. GPU picking addresses the active layer's panel and
  series.
- Rendering: `ChartView` holds one panel per layer (`overlay_count`,
  `layer_raster_generations`), `create_chart_view` / `refresh_axis*` keep the
  panel set in step with the document and re-rasterize only the panels whose
  internal config changed, so a layer edit leaves the other layers' textures
  intact and the cached view draws byte-identically to a fresh render.
  `prepare`, `prepare_registered` and export expand a layered item into one
  draw item per panel; picked highlights keep item order. Render warnings are
  merged with `WarningAxis::OverlayY(index)`. `ChartViewState::overlay_y`
  carries one Y range per overlay so one linked range edit moves every layer
  atomically. `Series` is now `Copy`.
- Export: `export_document_rgba_async` / `export_document_png_bytes_async`
  (with `_with_clear` and blocking native variants) render the whole document;
  `export_panel_*` stay and render the base panel. New native example
  `overlay_axes`.
- Fitting: `Chart::set_overlay_y_range(layer, min, max)` and
  `Chart::auto_fit_overlay_y_extent` / `auto_fit_overlay_y_union` write
  `overlays[layer].y_axis`.
- Limits: overlays own no X axis, have no overlays of their own, exclude
  bounded charts, and a nonresident streaming series listed by an overlay is
  rejected (`InvalidSeriesConfig`); the stream request paths reject a
  document with overlays (`InvalidConfig { field: "overlays" }`).
- Revisions: the registry's revisions follow a single exhaustive
  classification of `Config` fields instead of refreshing the axis raster on
  every config replacement. `set_chart_config` and `set_chart_state` leave
  every revision unchanged for an identical config, bump `desired` and
  `config` for any change, bump `raster` only for chrome fields
  (`raster_config_equal`: chart area, axes, title, grid, legend, colourbar,
  draw style, plus any series change), `view` for data geometry
  (`stream_config_equal`) and `selection` for `picked_*`. The SSOT
  invalidation matrix asserts those revisions and the pixel oracle for every
  `Config` field, now including `chart_area.x` / `y`, `label_font`,
  `significant_digits`, the Milkyway and Constellation styles and every
  colourbar field, behind an exhaustive destructuring guard so a new field
  cannot land unclassified.
- See the interaction guide, the configuration reference and the WASM guide.

### Subplots

- Subplots (#11): `Config` gains `subplots: Vec<Subplot>`, more charts
  drawn in the same document. A `Subplot { config, series,
  link_x, link_y }` is a complete Cartesian chart with its own `chart_area`
  (in the parent's surface coordinates), all four axes, title, grid, legend,
  colourbar, style and secondary Y axes (`config.overlays`); the document's own
  `Config` stays the first chart, so a 2×2 grid is the parent plus three
  subplots. Nothing is shared unless linked: `link_x` / `link_y` (`CellRef::
  Parent` or an earlier `CellRef::Subplot(j)`) make `bottom_x` / `left_y`
  follow the target's range, scale, direction and tick spacing while the
  axis style stays the subplot's own. The field is `serde(default)` and
  omitted when empty, so existing documents parse and serialize
  byte-identically.
- One value per link group: `Config::subplot_config(i)` resolves a subplot
  with its links applied, `Config::sync_subplot_links(previous)` carries an
  edit of any linked axis to the root of its group and stores every member
  equal to it, and `Config::subplot_link_root` names the root. The registry
  runs it inside `register_chart`, `set_chart_config`, `set_chart_state` and
  `set_chart_view_state`, so a linked edit moves every member in one
  `&mut self` call. `ChartViewState::subplots` carries one view state per
  subplot. `Chart::set_subplot_x_range` / `set_subplot_y_range` and
  `auto_fit_subplot_{x,y}_{extent,union}` write the root of a linked axis.
  `Config::validate_subplots` rejects nested subplots, an annotation layer on
  a subplot, a link to a later subplot and a series id drawn twice.
- Rendering: `Config::expand` appends each subplot's panels after the
  parent's (`Config::panel_layers` gives the order), each in its own area with
  its own data area, raster cache and transform, so an edit of one chart
  re-rasterizes that chart's panels only and the cached frame is
  byte-identical to a fresh render. Each selection box goes to the topmost
  panel of the chart it sits in. The document covers the union of every chart
  area (`Config::document_area`, `Config::translate_areas`):
  `display_config_for_surface` fits it and returns where the parent lands (new
  `place_document`), `GpuPickRequest::display_panel_px` is the displayed
  document rect, `export_document_*` renders the union and `export_panel_*`
  keeps the parent's area. The annotation layer stays in the parent's area and
  its pointer route answers there only while `Annotations` is active. Subplot
  warnings are tagged `WarningAxis::Subplot { index, axis: SubplotAxis }`.
  Streaming rejects a document with subplots and a streamed series drawn by a
  subplot, as it does for overlays.
- Interaction: `LayerRef::Subplot(i)` addresses a subplot and
  `LayerRef::SubplotOverlay(i, j)` one of its overlays. An out-of-range
  `Subplot(i)` reads as `Base`; `SubplotOverlay(i, j)` reads as `Subplot(i)`
  when `j` is past that subplot's overlays and as `Base` when `i` is out of
  range. While one is active `HitMap::for_active_layer` registers exactly
  that subplot's own set, wrapped as `SubplotElement`s (`subplot_<i>:…` ids);
  drags and resizes use the single-chart policies on the subplot's chart and
  land in `subplots[i].config`. New native example `subplots`, which writes
  `gallery-subplots.png` (four sensors in a 2×2 grid whose three subplots
  link their X axis to the parent) and `mixed-axes.png` (one linked X axis, a
  chart with a different X column and a twin Y axis from an overlay inside a
  subplot).
- Fitting a whole link group: `Chart::auto_fit_layer_union(pool, layer,
  series, padding)` fits the axes `layer` owns to every series drawn against
  them, so a linked axis covers the data of every chart in its group, and
  `Chart::auto_fit_layer_extent(layer, x, y, padding)` does the same from
  exact extents. `Config::series_fit_roles(layer, series_id)` names whether a
  series counts towards that layer's X and Y fit (X: every chart of the X
  link group, overlays included; Y: the base series of the Y link group; an
  overlay layer: its own series only). The WASM `auto_fit_all` now uses
  both instead of its private copy of the rule, so its results are
  unchanged. The playground's subplot rows offer "fit" (that chart's series)
  and "fit group" (the link group).
- See the configuration reference (`Subplot`), the interaction guide
  (subplots) and the WASM guide.

### Annotation layer

- Every chart family has a dedicated annotation layer (#12). `Config`,
  `RadialChart`, `CategoricalChart` and `BoxPlotChart` gain
  `annotations: AnnotationLayer { visible, items }`, and `RadarChart` has the
  same field. `items: Vec<Annotation>` holds the annotations in draw order;
  an `Annotation` is an `id`, a `visible` flag and one of
  `ReferenceLine { axis, value, style, label }`,
  `Span { axis, from, to, fill }`, `Text { anchor, text, box_style }` or
  `Arrow { from, to, style, text }`, with `Anchor::Data` (axis coordinates that
  follow zoom and range changes) or `Anchor::Ratio` (plot-area fractions, fixed
  on screen). `AnnotationAxis::X` / `Y` are screen axes in every family:
  `bottom_x` / `left_y` on Cartesian charts, the category index axis and the
  value axis on bar and box charts, no value axes on radial and radar charts
  or on a Cartesian chart in polar mode, where reference lines, spans and
  data anchors are skipped with `NoValueAxis`. Non-finite values and
  unplaceable anchors are not errors: the raster skips the item and reports
  `RenderWarning::AnnotationSkipped { index, reason }`
  (`AnnotationSkip::{NonFinite, NoValueAxis, OutOfRange, EmptyText}`).
  Malformed styles are rejected by `AnnotationLayer::validate`, part of
  config validation. Annotations never change the data-area margins and are
  not nudged by the label placer. The JSON shape is additive: `annotations`
  is `serde(default)` and omitted at its default (visible, no items), and an
  empty `items` is omitted, so existing documents parse and serialize
  byte-identically.
- `DecorationId` gains `Annotation(index)` (`annotation_<n>`), which the
  annotation map registers. The chart's own frame depends on neither
  `annotations` nor `active_layer`: annotation items draw into separate
  textures, and the bounded frame and label raster caches exclude both
  fields from their keys, so editing them reuses the cached frame.
- One shared CPU raster pass draws the layer into two panel textures composited
  with the existing fullscreen textured pipeline: the underlay (spans) below
  the data and the overlay above every decoration. Cartesian panels draw
  grid → underlay → data → picked highlight → decoration → overlay, on the
  resident path, in stream displays and in `export_panel_*` (at the export
  scale). `ChartView` carries the textures, `ChartView::annotation_map()` and
  `ChartView::layer_stamps()`; `annotations.items` has its own `annotation`
  revision (`ChartRenderStamp::needs_annotation_raster_since`), answered by
  `Renderer::refresh_annotations(view, chart, panel_rect, selected)`, which
  rewrites the two annotation textures and the annotation hit map only.
  `refresh_axis*` redoes them with the axis raster; `annotations.visible`
  bumps no raster revision and only skips the composites. Bounded renderers
  return the layer as `prepare_annotations(chart, size, scale)` →
  `Arc<BoundedAnnotationFrame>` (`draw_underlay`, `draw_overlay`,
  `annotations()`, `render_warnings()`, `shares_rasters_with`), cached beside
  the frame so an annotation edit or an annotation selection reuses the chart
  frame and its label raster. The new `FrameBackground` option
  (`set_background`, default `Opaque`) lets a frame leave its background to
  the host clear so an underlay shows below bars and boxes; frames are cached
  per mode and `export_rgba` picks the mode itself. `Frame::annotation_space()`
  / `pixel_space_for_config` expose each family's anchor space (`PixelSpace`,
  the `AnnotationSpace` trait). New `raster::Canvas::fill_polygon` fills a
  closed polygon (non-zero winding).
- Every annotation has the standard interaction: `AnnotationLayer` implements
  `DragConfig` and `AnnotationElement` the `Selectable` / `Draggable` /
  `Resizable` contracts, exposed as an `AnnotationMap` (the `DecorationMap`
  shape). Items drag as a whole; a span's edges, a reference line's value and
  an arrow's endpoints have their own selection-box handles under the compass
  names; out-of-range moves are rejected atomically and anchors keep their
  kind (`Anchor::converted` switches kinds in place). Bounded charts select an
  annotation through `decorations.selected = Annotation(index)` without
  rebuilding the frame; Cartesian hosts pass the index to
  `refresh_annotations`.
- Pointer route by the active layer (#12): while
  `active_layer == LayerRef::Annotations` and the layer is shown, the drawn
  items sit on top of the chart's own hit map; on every other layer they are
  not part of the route and clicks pass through them.
  `ChartView::hit_test_active_layer(config, hit_map, point)` tests the view's
  annotation map above `HitMap::for_active_layer` (whose `Annotations` set is
  the shared elements, for single-layer charts and layered documents alike),
  `BoundedAnnotationFrame::hit_test_active_layer(active, decorations, point)`
  tests the items above every decoration of a bounded frame, and
  `AnnotationMap::route` / `receives_pointer` state the shared rule; both
  return `LayerHit::{Annotation { index, id }, Element(id)}`. `RadialChart`,
  `CategoricalChart` and `BoxPlotChart` gain `active_layer()` /
  `set_active_layer` (an `Overlay`, `Subplot` or `SubplotOverlay` reads and
  is stored as `Base`; a change clears `decorations.selected` and keeps the
  data selection), and `LayerRef::bounded()`. A layer switch reuses the
  data, grid and decoration textures and the bounded frames; routed
  selection and drags refresh the annotation layer only, and the cached view
  then draws byte-identically to a fresh render.
- Guides: configuration reference, interaction guide (annotation layer),
  architecture (revision table), bounded family guides, WASM guide and JSON
  schema.

### Independent bounded titles

- `RadialChart`, `CategoricalChart` and `BoxPlotChart` gain optional
  `chart_title: Option<BoundedTitleOptions>` with independent visibility and
  `RichText` (font, size, color, segment styles and `TextAlign`). Legacy JSON
  without the field still uses the plain `title` and shared label style;
  `resolved_title()` returns the title as drawn, from `chart_title` or from
  the legacy fields. Editors call `normalize_title()` once before editing
  labels to preserve the original title appearance. Title hit bounds,
  dragging and export use the same renderer metrics at every output scale.
  Label collision handling is unchanged.
- `validate()` of the three charts also checks the resolved title
  (`BoundedTitleOptions::validate`) and the annotation layer; see
  [Migrating from 0.17.0](#migrating-from-0170).
- See the interaction guide and the `bounded_titles` example.

### Contour label fixes

- Automatic contour labels are placed only where their level is actually
  crossed (#19). The anchor pass used to accept any projected seed whose value
  was within its tolerance of the level, so in a near-flat region a shallow
  extremum just short of a level (for example a minimum of +0.0004 against
  level 0) received a label with no isoline anywhere near it. A seed is now
  kept only if the level lies within the corner range of the cell it lands
  in, the same condition under which the stroke draws a line there. Labels on
  real isolines are unchanged.
- Rotated contour label backgrounds (`bg_color`) are antialiased (#20). The
  label quad ended exactly at the edge of its baked background box, so the box
  edge was the rasterized quad edge and stair-stepped at any non-axis-aligned
  angle while the glyphs inside stayed smooth. The quad now extends two pixels
  past its content into the atlas cell's transparent gutter, continuing the
  same content-to-texel map, so the texture filter fades the box edge over one
  texel. Interior sampling, the label size, the contour line gap and labels
  without a background are unchanged; axis-aligned box edges gain the same
  one-texel antialiasing.
- No API, model or serialization change.

### Heatmap legend swatch

- A heatmap's legend entry shows a swatch of the chart's colour map (six
  bands sampled from `colorbar.colormap`) instead of an empty symbol field.
  `series_symbol_segments` and `update_legend_symbols_preserving_text` take
  the colour map as a trailing `Option<&ColorMap>`; a heatmap without one
  keeps the empty field. The swatch sits inside the fixed-width symbol field,
  so legend hit bounds do not change. The web wrapper refreshes
  auto-managed legend symbols when `set_config` changes the colour map.

### Resident data cache

- A resident Precise panel keeps its series bodies in a panel-sized texture
  and draws them again only when the data layer changes: the transform, the
  data area, the draw style, `polar` and `colorbar`, the series configurations
  and style scales, the font generation, the allocation epochs of the columns
  that panel reads, or the pool layout or pipeline generation. A repaint with
  nothing changed, and every edit or selection of titles, legend, axes, grid,
  annotations or points, blits the cached bodies instead of drawing every
  point again. Picked and selected highlights draw live above them, and each
  panel of a layered document has its own entry, so editing one layer, or
  replacing a column only another layer reads, draws only that layer. Clipped
  and styled panels draw directly as before. The composite can differ from a
  direct draw by UNORM rounding at partly covered pixels; random edit
  sequences are checked bit for bit against a render of the final state from
  nothing. No API or serialization change; `paint_prepared` reports a token
  whose cached bodies were drawn again after it as stale.

### Default layout

- `default_config()` sets `right_y.out_margin` to 32 (was 8). The last
  bottom tick label is centred on the data area's right edge, so half of it
  lies in the right margin; at the default 18 px font even `10.0` needs about
  17 px, and the old 13 px band (margin plus tick) cut it at the chart edge, on
  screen and in exports. The new band holds a seven-character label.
- `default_colorbar_options()` sets `gap_px` to 8 (was 24). The axis band on
  the bar's side already separates it from the data area, so the wider right
  band would otherwise push a right colourbar 61 px away; it now sits 45 px
  from the data area (37 px before), and top, left and bottom bars sit 16 px
  closer.
- Documents keep their stored values: both fields are always serialized, so
  only configs built from the defaults change. To keep the old geometry, set
  `right_y.out_margin = 8.0` and `gap_px = 24.0`.

### Web example

- No method of the WASM integration example `figgy` 0.15.0 is removed or
  renamed, and no signature changes. New configuration and series keys in
  `get_config` / `set_config` / `get_series` / `set_series` and in the
  bounded document JSON are additive and omitted at their defaults.
- Layers: `FiggyChart` adds `active_layer` / `set_active_layer` (the layer
  as JSON), accepts the subplot layers and rebuilds its hit map when the
  layer, the overlay count or the active subplot's overlay count changes.
  `auto_fit_overlay_y(layer, column, padding)` fits an overlay's Y axis and
  `auto_fit_subplot(index, "x" | "y", columns, padding)` a subplot axis (a
  linked axis moves its link group). `hit_test`, `decoration_bounds`,
  `on_press`, `on_move` and `has_selection` follow the active layer and the
  annotation route (`overlay_<n>:…`, `subplot_<i>:…` and `annotation_<n>`
  ids); on the base layer they answer as before. `export_png` exports the
  whole document, and the canvas fit and pointer mapping fit
  `Config::document_area`; without overlays or subplots the output is
  unchanged.
- `<figgy-chart>` forwards `auto_fit_overlay_y(layer, column, padding)`,
  `set_active_layer(json)` and `active_layer()`; its two layer methods return
  the parsed layer value (`"Base"`, `{ Overlay: 0 }`) instead of the
  kernel's JSON string.
- Annotations: `FiggyChart` and `FiggyBoundedChart` expose `annotations`,
  `hit_annotation`, `select_annotation`, `selected_annotation`,
  `annotation_handle`, `drag_annotation`, `add_annotation`, `set_annotation`,
  `remove_annotation`, `set_annotations_visible`, `pointer_to_anchor` and
  `annotation_warnings`; a bounded chart with a visible span is drawn with the
  host-clear frame and the chart background as the clear colour.
  Their pointer methods follow the route: `FiggyChart.hit_test`, `on_press` /
  `on_move` (handles of the selected item first, then a press selects and
  drags an item) and `decoration_bounds` answer `"annotation_<n>"`, and a
  layer change clears the annotation selection; `has_selection` also counts
  it. `FiggyBoundedChart` gains `set_active_layer` / `active_layer`, and its
  `hit_decoration`, `select_decoration`, `resize_handle` and `drag` take the
  same ids. The index-based annotation methods keep working on every layer.
- `FiggyBoundedChart` accepts the `"radar"` family in `create` /
  `set_document` (see Radar charts).
- Behaviour change: `FiggyChart::auto_fit_all(padding)` and
  `<figgy-chart>.auto_fit_all(padding)` fit only the axes of the active
  layer, instead of the parent's axes from every registered series. On
  `Base`, and on the annotation layer, which draws on the base axes, they
  fit the parent's `bottom_x` and `left_y`; on `Subplot(i)` subplot `i`'s;
  on `Overlay(n)` and `SubplotOverlay(i, n)` that overlay's Y axis only.
  Each axis fits the series drawn against it (`Config::layer_of_series`).
  A linked axis (`link_x`, `link_y`) fits the series of every chart in its
  link group and moves the whole group, whichever member is active; X and
  Y links are followed separately. Overlay series count towards their
  chart's X axis, which they share, and not towards `left_y`. A series of
  an unlinked subplot no longer widens the parent's axes. A document
  without overlays or subplots fits as before. To fit every layer, a host
  calls `set_active_layer` and then `auto_fit_all` for each layer, or calls
  `auto_fit_overlay_y` / `auto_fit_subplot` with explicit columns.
  Streaming is unchanged: streamed documents have no overlays or subplots.
- A base `auto_fit_all` now also moves the subplots whose axes link to the
  parent (`commit_auto_fit_all_if_current` resyncs the links).
- `FiggyChart::step_selection` steps a selected point vector
  (`DataRenderType::Vector` with `VectorComponents::Points`) along its
  series' points, as it steps scatter points.

### Documentation and examples

- Documentation: a [polar guide](crates/renderer/POLAR.md) (input and first
  render, coordinate options, axes, picking, dragging, subplots, export;
  English and Korean), a "Chart types" table and short polar and radar
  snippets in the READMEs, `USAGE.md` sections (polar, and the Cartesian
  series, maps and layers: area fills and steps, point colour and size
  maps, vector fields, overlays, subplots and annotations), and twelve new
  gallery images: the polar antenna pattern and compass rose, radar on a
  polygon and on a circular grid, and eight designed scenes drawn by the
  feature examples `vector_field`, `value_maps`, `area_step`,
  `overlay_axes` and `subplots` (a wind field over a heatmap, surface
  currents, colour-mapped points, bubbles, forecast bands, a step
  schedule, twin axes and small multiples). The Korean README gains the
  concept and draw-style rows. The
  [example index](crates/renderer/examples/README.md) shows every gallery
  image with the function that draws it and the command that regenerates
  it. The `precise_scatter_probe` example is removed; the `sketch_render`
  GPU test checks the same plain scatter output.
- The browser guide gains an English
  [streaming contract](crates/renderer/WASM.md#streaming-contract) beside
  its Korean section 6: supplying sources and running jobs, fitting the
  first stream, view changes, selection and export, GPU caches and memory
  limits, and the support scope. The English links in `ARCHITECTURE.md` and
  the web README lead there.
- Released-document fixtures:
  [`released_documents.rs`](crates/renderer/tests/released_documents.rs)
  parses thirty documents written by the published model 0.11.0 and 0.10.0
  with the current types and requires the same bytes back. They cover the
  default `Config`, a `Config` with every series kind of those releases and
  a colourbar, an edited `Config`, every draw style, series lists covering
  every `DataRenderType` variant of those releases, and the radial,
  categorical and box plot charts at their defaults and edited
  ([fixture notes](crates/renderer/tests/fixtures/released/README.md)).
- `tools/playground` is a standalone interactive bench (winit and egui; not
  a workspace member and not published) with scenes for every chart family
  and for area fills and steps, value maps, vector fields, twin Y axes,
  subplots, annotations, polar and radar.

### Known limitations

- macOS / Metal remains experimental. On the Apple Paravirtual adapter, a
  Constellation line drawn by the stream path can differ from its resident
  draw by one 8-bit code value where the line overlaps itself. The stream
  against resident style tests accept that on Metal only (at most one code
  value on at most 32 pixels) until it is investigated on Metal hardware; see
  `ci/STATUS.md`. Other backends compare exactly.

<a id="migrating-from-0170"></a>

### Migrating from 0.17.0

JSON written by renderer 0.17.0 / model 0.11.0 parses and re-serializes byte
for byte: every new key is optional and omitted at its default. The changes
below affect Rust code, and one of them is a stricter validation of bounded
charts. The renderer re-exports the model, so the model notes apply to
renderer users too. Configs built from `default_config()` get a wider right
margin and a narrower colourbar gap; see [Default layout](#default-layout) for
the values that keep the old geometry.

Model types (figgy-model 0.12.0):

- Exhaustive `Config` literals need `polar: None`, `overlays: Vec::new()`,
  `subplots: Vec::new()`, `active_layer: LayerRef::Base` and
  `annotations: AnnotationLayer::default()`, or end with
  `..default::default_config()` (`model::default::default_config()`,
  re-exported as `renderer::default::default_config()`). `Config` does not
  implement `Default`, so `..Default::default()` does not compile.
- Exhaustive `RadialChart`, `CategoricalChart` and `BoxPlotChart` literals
  need `chart_title: None`; literals using `..Default::default()` remain
  valid.
- Exhaustive `RadialChart`, `CategoricalChart` and `BoxPlotChart` literals
  need `active_layer: LayerRef::Base` and
  `annotations: AnnotationLayer::default()`; literals using
  `..Default::default()` remain valid.
- Exhaustive `DataLineStyleConfig` literals need `fill: None`,
  `fill_color: None` and `interpolation: LineInterpolation::Linear`, or end
  with `..Default::default()` (`DataLineStyleConfig` now implements
  `Default`).
- Exhaustive `DataScatterStyleConfig` literals need `point_color_map: None`
  and `point_size_map: None`.
- Exhaustive `SelectionBox` literals need `outline: SelectionOutline::Rect`
  (the box drawn as before).
- `series_symbol_segments(cfg)` and
  `update_legend_symbols_preserving_text(content, series)` take a trailing
  `colormap: Option<&ColorMap>`. Pass the chart's
  `config.colorbar.as_ref().map(|bar| &bar.colormap)`, or `None` for the
  previous output.
- Exhaustive `RichSegment` literals need `rule_band: None`. `RichSegment`
  does not implement `Default`; `..RichSegment::plain(c)` also works.
- Exhaustive `LabelFormat` matches need `Degrees` and `Radians` arms.
- Exhaustive `DataRenderType` matches need a `Vector { .. }` arm.
- Exhaustive `DecorationId` matches need `SpokeLabel { .. }`,
  `Overlay { .. }` and `Annotation(_)` arms.
- Validation: `RadialChart`, `CategoricalChart` and `BoxPlotChart`
  `validate()` also checks `annotations` and the resolved title
  (`BoundedTitleOptions::validate`). Some documents passed 0.11.0 validation
  and are now rejected: a radial or categorical `font_family` longer than
  160 characters or containing a control character, and a radial `title`
  containing a control character. Shorten the font name and remove the
  control character. JSON parsing is unchanged.

Renderer (figgy-renderer 0.18.0):

- `ChartViewState` literals need `overlay_y: Vec::new()` for a chart without
  overlays, otherwise one `AxisViewState` per entry of `Config::overlays`, as
  `Renderer::chart_view_state` returns them. `ChartViewState` does not
  implement `Default`, and `set_chart_view_state` rejects a count mismatch
  with `InvalidConfig { field: "overlays" }`.
- `ChartViewState` literals need `subplots: Vec::new()` for a chart without
  subplots, otherwise one `ChartViewState` per entry of `Config::subplots`.
  Each of those has empty `subplots` and one `overlay_y` entry per overlay
  of that subplot. `set_chart_view_state` rejects a mismatch with
  `InvalidConfig { field: "subplots" }`.
- `RenderWarning` (`non_exhaustive`) gains `AnnotationSkipped`, and
  `RenderWarning::axis()` returns `Option<WarningAxis>`, which is `None`
  only for `AnnotationSkipped`. Write `if let Some(axis) = warning.axis()`,
  or `.filter_map(RenderWarning::axis)` in place of
  `.map(RenderWarning::axis)`.
- `WarningAxis` (`non_exhaustive`) gains the data-carrying variants
  `OverlayY(usize)` and `Subplot { index, axis: SubplotAxis }`, so numeric
  casts such as `axis as isize` no longer compile. Match on the sets
  (with a `_` arm), or use the `Display` field path.
- `Series` now implements `Clone` and `Copy`. A closure that uses a `Series`
  by value without `move` now borrows it instead of moving it, so a closure
  that outlives the function, such as one it returns, needs `move`.
- Exhaustive `GpuSeriesExtentMode` matches need a `VectorTips` arm; existing
  discriminants are unchanged.
- `set_chart_config` and `set_chart_state` leave every revision unchanged
  for an identical config. Hosts that relied on such a call to force a
  raster refresh should edit the chart or refresh the view directly
  (`refresh_axis`).

Low-level `data_render` module (figgy-renderer 0.18.0):

- `ScatterTransform` literals need `polar_angle: [0.0; 4]` and
  `polar_extent: [0.0; 4]` for a rectangular chart;
  `scatter_transform_from_config` fills them for a polar one.
- `SeriesLayers` literals need `area: None` for a series without a fill.
- `SeriesLayers` literals need `vector: None` for a series that is not a
  vector field.
- `ColumnScatterLayer` and `ColumnPickRingLayer` literals need
  `value_map_bg`, `color_value` and `size_value`. Without value maps write
  `color_value: None, size_value: None`. `value_map_bg: None` is valid only
  together with `style_map_bg: None` (the plain pipeline). A layer drawn by
  the mapped pipeline must bind group 3, and `None` panics at draw time. For
  a series without value maps, pass the neutral group:
  `let (neutral, charge) = create_point_value_map_bind_group(device, &ledger, &value_map_bgl, &PointValueMapParamsGpu::NEUTRAL, &[]);`,
  then `value_map_bg: Some(&neutral)`. Here `ledger` is the
  `Arc<gpu_memory::GpuLedger>` the function takes and `value_map_bgl` is the
  layout given to `create_scatter_columnar_mapped_pipeline`. Keep `charge`
  alive as long as `neutral`.
- `draw_chart_panel_columnar` takes `annotation_underlay: Option<AxisLayer>`
  after `grid` and `annotation_overlay: Option<AxisLayer>` after
  `decoration`. Pass `None` for both to draw as before:
  `draw_chart_panel_columnar(pass, target_size, panel_rect, data_area, grid, None, &series, decoration, None)`.
- `create_scatter_columnar_mapped_pipeline` takes `value_map_bgl` after
  `style_map_bgl`; pass `&create_point_value_map_bind_group_layout(device)`.
  The pipeline now also reads group 3 and vertex slots 4 and 5.
  `draw_chart_panel_columnar` binds them from the layer's `value_map_bg`,
  `color_value` and `size_value` (see the `ColumnScatterLayer` note).
- `line_arc::ArcScratch::build` takes a trailing `step_mode: u32`. Pass `0`
  for a linear line, the previous behaviour. The word holds the step mode in
  bits 0-1 (`1` step-pre, `2` step-post, `3` step-mid) and the polar arc
  pieces from bit 4.

## crates.io release — renderer 0.17.0 / model 0.11.0 / figgy 0.14.0 (2026-10-16)

Renderer 0.17.0 and model 0.11.0 are new 0.x minor versions on crates.io:
`RichText.align` is a new public field, so fully specified `RichText` literals
need the migration noted below. The WASM integration example advances to 0.14.0 with the renderer dependency
and is not published (`publish = false`).

- The raw WASM host adds `FiggyBoundedChart` for radial, categorical and boxplot
  documents, using the existing renderer's geometry, decoration drag/resize,
  hover, typed selection and PNG export. Radial clicks retain the hovered
  slice's resting hit target during lift animation. `FiggyChart` adds measured
  `decoration_bounds` and source-index `step_selection` for host UI parity;
  `HitMap::find` resolves stable element IDs. These APIs do not add automatic
  layout or mutate unrelated SSOT properties.
- `FiggyChart.selection_details` reads selected resident GPU values for points,
  histogram bins and matrix cells without retaining source arrays. Histogram
  reports include bin boundaries, stored value and orientation; keyboard
  navigation follows the orientation and clamps when switching compatible series.
- Line and scatter paths omit non-finite coordinates and non-positive values
  on logarithmic axes without rejecting the remaining data. A line segment
  touching an invalid endpoint leaves a gap; precise, sketch, ribbon/arc and
  star paths agree, and invisible points cannot be picked. Histogram zero
  baselines retain their positive-range clipping behavior.
- Numeric tick precision now respects `LabelStyle.significant_digits` for
  arbitrary auto-fit intervals and logarithmic labels. A step such as 1.312815
  no longer forces six decimal places, avoiding unnecessary title overlap and
  colorbar clipping. Linear decimal labels keep a shared precision with a
  spacing-derived minimum; crowded numeric labels use a regular stride
  without changing ticks, grid positions, margins or title anchors. Contour
  label precision uses the level spacing rather than the bottom X-axis spacing.
- Bounded renderers add `new_async` for checked asynchronous browser pipeline
  compilation; native construction keeps the existing synchronous behavior.
  The bounded web host's `first_frame_ready` waits for submitted GPU work and
  reports a rejected completion instead of announcing an unusable chart.
- `ChartView::render_warnings` reports the tick settings the axis raster
  replaced instead of substituting them silently: a linear `major_spacing` that
  is non-finite, not positive, too small to advance or over 1000 intervals
  (drawn at automatic spacing), a linear `minor_count` over 99, and a log decade
  step that is not a whole number from 1 to `i32::MAX`. Each `RenderWarning`
  names the axis (`WarningAxis`), the value as written and the value drawn; a
  replaced spacing also says why (`SpacingRejection`). `create_chart_view` and
  each successful `refresh_axis` / `refresh_axis_with_selection` re-derive the
  list from the chart they rasterized, so hosts read it in their dirty-driven
  refresh branch and nothing is computed per frame. Additive: no signature
  changes, and the drawn output is unchanged.
- `RichText` gains `align: TextAlign` (`Left` default, `Center`, `Right`;
  re-exported from both crate roots). Each line of a multi-line text is offset
  inside the block by none, half or all of its slack; tab cells move with their
  line, and the measured envelope (selection and hit boxes) is unchanged. JSON
  without `align` parses as `Left`, and `Left` is not serialized. Migration:
  fully specified `RichText` literals need `align: TextAlign::Left`.
- The title helpers no longer clip a multi-line or enlarged chart title.
  `Chart::with_title` and the web example's `set_title` call
  `layout::fit_chart_title_margin`, which grows `chart_title.top_margin` to the
  measured title plus the default band's padding only when the title block is
  taller than the band (exactly the titles that were clipped); every title
  that already fit renders as before. The band is never shrunk. A
  `top_margin` injected directly through the SSOT is kept as given.
- The API guide distinguishes direct SSOT edits from convenience helpers.
  Editing only axis `min` / `max` preserves tick settings; `set_*_range` and
  `auto_fit_*` also choose ticks and label formatting. Title helpers document
  whether they fit the title band or change only text.
- `draw_style_supports(style, render_type)` reports whether a draw style draws
  every primitive of a render type, from the same selection prepare uses.
  Sketch and Milkyway draw line, scatter and errorbar series and skip bars,
  fields and contours; Constellation draws `ScatterLine` only. Prepare skips
  an unsupported series without an error, so hosts can now reject it up front.
- `text_render::font_family_available(family)` reports whether a
  `RichText.font` / `label_font` family resolves to a registered or installed
  face instead of silently falling back to the bundled Liberation Sans. It
  uses resolution's exact, case-sensitive match; the empty string and
  `"Liberation Sans"` are always available, and on wasm only registered fonts
  count. The check itself changes no rendering.
- Characters missing from the selected font no longer draw as `.notdef` boxes
  when another available face can draw them (for example Greek in a Latin-only
  family; U+207B, which the bundled Liberation Sans lacks, comes from an
  installed system font on native hosts that have one). Measurement and
  drawing take each such character from the first face that can draw it:
  fonts added with `register_font_bytes`, family by family in registration
  order with the requested bold/italic matched as in a family lookup; then the
  bundled Liberation Sans of the same style; then, on native targets only,
  installed system fonts in family-name order. Faces without outlines
  (colour-bitmap emoji) do not count, since text rasterizes from outlines.
  Registered and bundled faces resolve identically on native and wasm, and a
  registered font now also supplies characters the configured family lacks
  (for example Hangul in a Latin label font). Glyphs the selected face covers,
  including Comic Neue in sketch mode, render as before; text containing
  previously missing characters measures and draws differently.
- The CPU colourbar strip no longer shows translucent seams when its start or
  length falls on a fractional pixel. Interior band edges now snap to device
  pixels, so no pixel takes two partial anti-aliased covers; a grayscale strip
  previously showed plateaus and jumps at about a third and two thirds of its
  length. Band colours, ramp sampling (translucent stops included) and the
  strip geometry are unchanged.
- The CPU colourbar raster draws only the bands that land on the canvas. A
  strip following a data area that runs far past the chart edges no longer
  costs work proportional to its length (#6: billions of bands on a 320×240
  canvas).
- Negative margins remain coordinates that may move the data area past the
  chart edges. `Config::data_area` now refuses a layout it cannot represent or
  that would leave nothing to grab: a non-finite margin (`Infeasible`), a data
  area starting above or left of the canvas origin or ending past `u32::MAX`,
  and one keeping less than `MIN_VISIBLE_DATA_AREA_PX` (8 px, or its whole
  size if smaller) inside the chart area (`TargetOutOfChartArea`). Previously
  a start above the origin saturated to 0 and moved the opposite edge.
- The workspace is formatted with rustfmt, and `ci/verify.py static` (run by CI)
  now starts with `cargo fmt --all --check`.

## Patch — renderer 0.16.1 / model 0.10.0 / figgy 0.13.1 (2026-10-13)

- GPU resource retirement now transfers handles and their byte credits together
  through an atomic queue. Destruction and credit return still follow submission
  completion; retained prepared frames keep their resources alive.
- Bounded chart labels use bounded first-frame placement and size adjustments.
  Public model types, editing APIs and data-validation contracts are unchanged.
- Renderer tests independently verify selection borders and reset at 1×/2×,
  and directly pick all eight plot-area resize handles before applying each edit.
- Test-only stream adapters and accounting helpers no longer enter normal
  library builds. Remove an unused internal browser-prewarm wrapper; CI now
  rejects compiler and rustdoc warnings on all three platforms.
- API guidance distinguishes construction from retained pipeline prewarming,
  defines tracked-memory budget scope, and includes the required Cartesian
  axis/style refresh steps. The WASM example documents host-managed async access.
- The model remains 0.10.0. The WASM integration example advances to 0.13.1
  with the renderer dependency.

## First crates.io release — 2026-10-13

The first published registry versions are **figgy-renderer 0.16.1** and
**figgy-model 0.10.0**: the patch above and the packaging changes below. Rust
imports remain `renderer` and `model`; the renderer re-exports the model types.
The packaging changes preserve public API signatures and the model schema.

- The API landing pages start with installation and complete examples. The native
  PNG quick start includes the shipped `line` source directly and is compiled as
  a doctest. The model example creates and edits a chart without a GPU.
- docs.rs builds use `serde`, without GUI demo features. The renderer documents
  native Linux and WASM APIs; documentation compilation needs no graphics adapter.
- Registry archives retain code, shaders, fonts/notices, guides, examples and test
  fixtures. Gallery captures and unsupported host integrations stay in Git; the
  renderer archive is approximately 2 MiB instead of 9.2 MiB.
- The public Linux/Vulkan, Windows/DX12 and experimental macOS/Metal package matrix
  runs on non-draft PRs. Branch, merge and tag pushes do not run a duplicate matrix.
  Strict documentation checks cover both native and WASM APIs. Bounded chart
  regressions also exercise each supported decoration's public select/drag/reset
  path at 1×/2×, cache reuse, old-frame immutability and serialized state restoration.

Use the crates.io dependency in the [renderer quick start](crates/renderer/README.md#install-and-run)
or [model guide](crates/model/README.md#install). The registry dependencies
are `renderer = { package = "figgy-renderer", version = "0.16.1" }` and, for
model-only consumers, `model = { package = "figgy-model", version = "0.10.0" }`.
Native integration requires Rust 1.99 and wgpu 30. macOS/Metal remains experimental;
physical GPU driver certification is outside the software/virtual CI results.
The browser wrapper is an example with `publish = false`, not a registry product.

The published 0.16.1 renderer and 0.10.0 model archives still contain the earlier
unpublished/Git installation guidance. Their versioned docs.rs pages and crates.io
READMEs are generated from those archives, so source documentation corrections
and docs.rs rebuilds do not change them, and the old version URLs keep the
original text. Renderer 0.17.0 and model 0.11.0 (2026-10-16) carry the corrected
READMEs and API documentation.

## Source release — renderer 0.16.0 / model 0.10.0 / figgy 0.13.0

Radial, categorical and boxplot frames now expose the plot area through the same
`Selectable`, `Draggable` and eight-handle `Resizable` contracts as Cartesian
charts. Area edits rebuild geometry, axes, labels, picking and exports from the
model; they do not stretch a rendered image. `DecorationLayout.data_area` stores
an optional logical-pixel rectangle; `None` keeps automatic layout. See the
[workflow, hit priority and migration](crates/renderer/INTERACTION.md) and
[verification scope](ci/STATUS.md#renderer-0160-bounded-area-editing-2026-10-11).

### Previous patch — renderer 0.15.1 / model 0.9.0 / figgy 0.12.1

Radial outlines now include visible top/wall creases on raised pies and donuts.
Wood uses fine, irregular matte plywood grain on every face, without annual-ring
bands or repeated wall stripes. PNG regressions verify hover progress and persistent
selection at 1× and 2× on native and WebGPU. Public APIs and the model schema are
unchanged. See the [radial guide](crates/renderer/RADIAL.md) and
[verification scope](ci/STATUS.md#renderer-0151-radial-surfaces-and-export-2026-10-11).

### Previous feature release — renderer 0.15.0 / model 0.9.0 / figgy 0.12.0

Bounded chart titles, axes, tick/category labels, legends and data labels now expose
renderer-measured hit maps and position editing through the existing `Selectable` /
`Draggable` contracts. [Interaction workflow](crates/renderer/INTERACTION.md).
Rust struct literals that specify every bounded chart field must add
`decorations: Default::default()`; existing JSON defaults it automatically.
The `FiggyChart` JavaScript facade still does not expose bounded charts.
The native editors demonstrate selection and dragging; the radial editor starts
with the explicit 3D preset. Existing flat chart defaults remain unchanged.
See [verification scope](ci/STATUS.md#renderer-0150-bounded-chart-interaction-2026-10-11)
and this revision's Actions run for the three-OS result.

### Previous patch — figgy-renderer 0.14.1 / figgy-model 0.8.0 / figgy 0.11.3

Windows DX12 now uses explicit per-invocation initialization for the shared
arrays in extent reduction, picking and arc scans. This avoids WARP's first-use
compiler stall while preserving zero values and synchronization. Other backends,
public APIs and chart output contracts are unchanged. See the
[workaround and regression checks](ci/shader-compilation.md#windows-dx12-workgroup-initialization).

### Previous feature release — renderer 0.14.0 / figgy 0.11.2

Optional Cartesian pipelines can now compile in owned preparation jobs while the
renderer remains available for chart edits and frames. A short checked install
merges only GPU caches. Existing constructors and full-prewarm behavior remain
available. See the [preparation API](crates/renderer/API.md#detached-cartesian-pipeline-preparation).
The model and Config schema are unchanged.

### Previous patch — renderer 0.13.1 / figgy 0.11.1

This patch reduces shader compilation stalls and avoids mismatched browser prewarm
layouts. Contour labels retain the same four projection corrections, precision
handling and anti-aliasing. All production WGSL entries are covered by compilation
timing tests; repeated prewarm must create no new shaders or pipelines. Public APIs,
initialization progress events and the Config JSON schema are unchanged. See the
[measurements and validation scope](ci/shader-compilation.md).

### Feature baseline — renderer 0.13.0 / model 0.8.0 / figgy 0.11.0

This release adds bounded [pie/donut](crates/renderer/RADIAL.md),
[categorical bar](crates/renderer/CATEGORICAL.md) and [boxplot](crates/renderer/BOXPLOT.md)
renderers with editable models, procedural materials, picking and PNG output. Their
small-data contracts are separate from the Cartesian streaming API. Horizontal
histogram coverage, bounded stream-source caching and progressive replacement of the final
initial-fit preview are covered by renderer regression tests.

**Cargo package names change** to `figgy-renderer` and `figgy-model`; Rust imports remain
`renderer` and `model`. Add the corresponding `package` key to existing Git dependencies
when updating their revision. Use `features = ["serde"]` on the renderer to serialize
its re-exported model types. Rust 1.99 and wgpu 30 are the supported baseline.
These are source releases; neither crate has been published to crates.io. The WASM
wrapper remains `figgy` and has `publish = false` for the Rust registry. The new bounded
renderers have Rust APIs and are not exposed by the existing `FiggyChart` JS wrapper.

[CI and verification](ci/README.md) runs native builds, renderer/pixel regressions and
isolated package tests on standard Linux/Vulkan, Windows/DX12 and macOS/Metal runners.
The [recorded results and backend fixes](ci/STATUS.md) distinguish completed
checks from configured coverage.
**macOS / Metal support is experimental and not yet stable.** Renderer 0.14.0 fixes
the identified coordinate-rounding and midpoint-picking issues in shared WGSL.
Physical Apple GPU coverage remains outstanding; consult the exact revision's CI.
An opt-in [precompiled Metal shader experiment](ci/metal-precision-probe/README.md)
compares compiler behavior; the default renderer requires no precompiled shader or wgpu patch.
See [API contracts and migration](crates/renderer/API.md) for ownership and compatibility.

### Previous patch — renderer 0.12.6 / figgy 0.10.6

Streamed heatmaps now redraw when their colormap, z range, z scale or missing-value
color changes. Editing the top/right axes no longer replays unchanged data, while
an explicit auto-fit still restores all axes. Native regression tests edit an
already-rendered chart one SSOT property at a time, compare its first updated
frame with a fresh render, and check source requests, job identity and GPU
resource reuse. Public API signatures and the Config JSON schema are unchanged.

### Previous patch — renderer 0.12.5 / figgy 0.10.5

Resizing a window or changing its aspect ratio now reuses the view's packed GPU
rows when they cover the new geometry, including stroke and marker footprints.
The renderer requests original rows only when coverage is insufficient. Precise
streamed charts also apply grid visibility, color, width and line-style edits
without replaying data. Background-dependent styles rebuild when their grid
changes. Public API signatures and the Config JSON schema are unchanged.

### Previous patch — renderer 0.12.4 / figgy 0.10.4

Returning from a streaming chart to a resident chart now applies the current
window's display coordinates and clipping on the first frame. Queued stream
cancellation is processed before choosing the draw path, and cancellation alone
requests a redraw. Saved axis ranges are preserved. Public API signatures and
the Config JSON schema are unchanged; model remains 0.7.2.

### Previous patch — renderer 0.12.3 / figgy 0.10.3

Precise solid lines retain their visible connections to distant offscreen points,
including the first frame of a chart created with explicit axis ranges. Replacing
chart configuration, series or view, or cancelling a stream, clears its pending
fit request so a restored chart cannot inherit an earlier fit. Public API
signatures and the Config JSON schema are unchanged; model remains 0.7.2.
Update the Git revision and rebuild the browser package.

### Previous patch — renderer 0.12.2 / figgy 0.10.2

This patch stops repeated prefix replay during initial streamed fitting. Earlier
pixels are rescaled as new chunks arrive; one final exact replay replaces the
preview only when complete. Streaming upload buffers are reused and retired GPU
resources are explicitly destroyed after GPU completion. Numeric axis and colorbar
labels adapt to the available space without shrinking the font. Fitted tick settings
are committed with the final range, and progress no longer rewinds during fitting.
Wait for `complete` / `job.done`, not just the submitted count reaching the total.

Public API signatures and the Config JSON schema are unchanged; model remains
0.7.2. Update the Git revision and rebuild the browser package.

### Previous patch — renderer 0.12.1 / figgy 0.10.1

This patch fixes initial streamed auto-fit: partial data and axes use the same
progressively fitted range, internal fitting keeps its current job, and final
range commitment no longer starts a redundant execution. Ordinary redraws after
fitting preserve the user's range. Public API signatures and the Config JSON
schema are unchanged; model remains 0.7.2. See the
[initial-fit guide](crates/renderer/WASM.md#streaming-fit) for call order.
Update your Git revision and rebuild the browser package to use this fix.

### Previous feature release — renderer 0.12.0 / figgy 0.10.0

The 0.12.0 / 0.10.0 release added renderer-owned exact nonresident streaming and the browser
`render_chart()` job API. The web facade requests bounded original ranges,
schedules work, and reports progress. For supported precise point, solid-line,
and errorbar charts, the renderer can retain only the original rows needed by
the current view in a chart-local GPU cache; it never promotes the connected
whole-column closure automatically. Wider views and scaled export replay the
source, while a narrower view can redraw from that cache.
There is no LOD or downsampling. Supported styles and exclusions are listed in
[WASM.md](crates/renderer/WASM.md). Build the browser package from this
revision; the crates are distributed through this repository, not crates.io.
The model is version **0.7.2**, including the fix for subnormal logarithmic
contour levels. Renderer 0.12.0 and figgy 0.10.0 use wgpu 30 and Rust 1.99.0.

The previous renderer 0.11.0 / figgy 0.9.1 release introduced:

Subpixel histogram bins now fill each pixel column from zero to its maximum
bin value on the GPU. An enabled, nontransparent stroke supplies the entire
fill colour; otherwise the bin's fill colour is used. Original columns and
web API signatures are unchanged. The Rust `ColumnBarLayer` has a new
`envelope` field, so downstream struct literals require an update (`None`
for manually built layers without an envelope).
The browser demo includes bin-count and stroke controls. Build the package as
in [Build and run](crates/web/README.md#build-and-run), then run
`npx serve crates/web -l 8142` and open `http://localhost:8142/`.

Renderer 0.10.0 / figgy 0.9.0 introduced:

- **Histogram and matrix fields are first-class GPU series.** `Histogram` uses explicit bin edges/counts; `Heatmap`, `Contour`, and `HeatmapContour` share the declared matrix lattice and colour-map SSoT. Heatmaps support flat or interpolated shading, contours support up to 1024 levels, and contour labels open a real gap in the underlying isoline. Automatic field fitting uses the rendered cell boundaries rather than only the sample centres.
- **Field interaction and styling use stable identities.** `pick_data` returns tagged point, histogram-bin, matrix-cell, or contour-level references that can be written back through `Config.picked_data`. Histograms expose width, outline colour/thickness, and per-bin overrides. Contour label text/background/number formatting is independent of per-level line colour. The colourbar exposes its full `AxisOptions`, including ticks, labels, title, reversal, and pointer-following resize handles.
- **GPU range and startup contracts are exact and observable.** Hi/lo field-coordinate arithmetic and range reduction stay on the GPU; the reduced bounds committed to the axis SSoT are the same values used for drawing. Browser startup validates every render entry, including the contour-label width attribute, and `prewarm_all_with_progress` / `prewarm_all` can publish the renderer-owned lazy caches explicitly.
- **GPU memory accounting spans renderer resources.** Pool storage, staging, export, picking, and contour placement participate in allocation checks. Baked Milkyway/Constellation style textures remain an accounting exception; the reported total is not all GPU memory or driver VRAM usage. See [memory accounting](crates/renderer/ARCHITECTURE.md#memory-accounting-and-release).

This repository is the supported source distribution; the crates are not published on crates.io. Consumers pinned to a public Git revision must update their lockfile and rebuild the wasm package. See [WASM.md](crates/renderer/WASM.md) for browser lifecycle/API details and [SCHEMA.md](crates/web/SCHEMA.md) for the complete JSON contract.

---

# 변경 이력

아래 `figgy` 버전은 `crates/web`의 브라우저 통합 예제를 가리킨다.
Rust 렌더러의 버전 및 Studio 배포와는 구분한다.

아래 과거 소스 릴리스의 미배포 설명은 당시 상태다. 최초 crates.io 배포는
2026-10-13의 renderer 0.16.1 / model 0.10.0이며, 현재 설치법은 각 패키지의
README를 따른다. 이미 배포한 버전의 docs.rs·crates.io README는 소스 문서 수정이나
docs.rs 재빌드로 바뀌지 않으며, 기존 버전 URL은 원문을 유지한다. 수정된 설치 안내와
API 문서는 2026-10-16에 배포한 renderer 0.17.0 / model 0.11.0부터 반영됐다.

## 소스 릴리스 — renderer 0.16.0 / model 0.10.0 / figgy 0.13.0

원형·범주형 막대·박스플롯의 그리기 영역도 기존 `Selectable`, `Draggable`, `Resizable`로
선택하고 옮기거나 8개 핸들로 크기를 조정할 수 있다. 바뀐 영역에서 도형·축·라벨·피킹·PNG를
다시 계산한다. 이미 그린 이미지를 늘이지 않는다. `DecorationLayout.data_area`에 논리 픽셀
사각형을 저장하며, `None`이면 자동으로 배치한다.
[호출 순서와 호환성](crates/renderer/INTERACTION.md),
[검증 범위](ci/STATUS.md#renderer-0160-bounded-area-editing-2026-10-11)를 참고한다.

### 이전 패치 — renderer 0.15.1 / model 0.9.0 / figgy 0.12.1

입체 파이·도넛의 윗면과 옆면 사이에 빠졌던 경계선을 그린다. 우드 재질은 나이테와 반복되는
세로줄을 없애고, 모든 면에 미세하고 불규칙한 무광 합판 질감을 적용한다. 네이티브와 WebGPU의
1배·2배 PNG에서 호버 진행도와 클릭 선택에 따른 들림을 검사한다. 공개 API와 모델 형식은
그대로다. [원형 차트 사용법](crates/renderer/RADIAL.md)과
[검증 범위](ci/STATUS.md#renderer-0151-radial-surfaces-and-export-2026-10-11)를 참고한다.

### 이전 기능 릴리스 — renderer 0.15.0 / model 0.9.0 / figgy 0.12.0

원형·범주형 막대·박스플롯의 제목·축·눈금·범주 라벨·범례·값 라벨을 기존 선택·드래그 계약으로
편집할 수 있다. [사용 흐름과 호환성](crates/renderer/INTERACTION.md).
새 차트의 모든 필드를 명시하는 Rust 구조체 리터럴에는 `decorations: Default::default()`를
추가한다. 이전 JSON은 기본값으로 읽는다. 기존 `FiggyChart` JavaScript 클래스는
원형·범주형 막대·박스플롯 차트를 아직 지원하지 않는다. 네이티브 편집기에서
선택·드래그를 확인할 수 있으며, 원형 편집기는 명시적인 3D 프리셋으로 시작한다.
기존 차트의 평면 기본값은 유지한다.
[검증 범위](ci/STATUS.md#renderer-0150-bounded-chart-interaction-2026-10-11)와
해당 리비전의 Actions 실행에서 세 OS 결과를 확인할 수 있다.

### 이전 패치 — figgy-renderer 0.14.1 / figgy-model 0.8.0 / figgy 0.11.3

Windows DX12에서는 범위 계산·피킹·호장 스캔의 공유 배열을 각 실행 단위가 나눠서
초기화한다. 초기값과 동기화 보장을 유지하면서 WARP의 첫 실행 컴파일 지연을 피한다.
다른 백엔드와 공개 API, 차트 출력 계약은 그대로다.
[우회 방식과 회귀 검사](ci/shader-compilation.md#windows-dx12-workgroup-initialization)를 참고한다.

### 이전 기능 릴리스 — renderer 0.14.0 / figgy 0.11.2

직교 차트의 기능별 파이프라인을 렌더러와 분리된 준비 작업에서 컴파일하는 동안에도 차트를
계속 편집하고 그릴 수 있다.
준비 결과를 설치할 때는 같은 렌더러와 출력 대상인지 확인한 뒤 GPU 캐시만 합친다.
기존 생성자와 전체 예열 API도 그대로 사용할 수 있다.
사용 계약은 [파이프라인 준비 API](crates/renderer/API.md#detached-cartesian-pipeline-preparation)를 참고한다.
모델과 Config 스키마는 바뀌지 않았다.

### 이전 패치 — renderer 0.13.1 / figgy 0.11.1

이번 패치는 셰이더 컴파일 지연과 브라우저의 중복 컴파일을 줄인다. 등고선 라벨의
4회 위치 보정, 정밀 계산, 안티앨리어싱은 유지한다. 모든 셰이더 진입점의 컴파일 시간을
검사하고, 예열을 다시 호출할 때 셰이더나 파이프라인을 새로 만들지 않는지도 확인한다.
공개 API, 초기화 진행 이벤트, Config JSON 형식은 바뀌지 않았다.
[측정 결과와 검증 범위](ci/shader-compilation.md)를 참고한다.

### 기능 기준 버전 — renderer 0.13.0 / model 0.8.0 / figgy 0.11.0

[파이·도넛](crates/renderer/RADIAL.md), [범주형 막대](crates/renderer/CATEGORICAL.md),
[박스플롯](crates/renderer/BOXPLOT.md) 렌더러를 추가했다. 개별 항목 편집, 셰이더 질감,
선택과 PNG 출력을 지원하며, 대용량 스트리밍과는 별도의 소량 데이터 계약을 사용한다.
가로 히스토그램, 스트림 원본 구간의 제한된 캐시, 초기 범위 맞춤 마지막 단계의 순차 화면 갱신도
렌더러 회귀 테스트로 검사한다.

**Cargo 패키지명은 `figgy-renderer`·`figgy-model`로 바뀐다.** Rust 코드의 `renderer`·`model`
이름은 유지한다. 기존 Git 의존성을 갱신할 때는 선택한 리비전과 함께 `package` 키를 추가한다.
직렬화가 필요하면 렌더러에 `features = ["serde"]`를 지정하면 된다. 지원 기준은 Rust 1.99와
wgpu 30이다. 아직 crates.io에 게시하지 않았으며, WASM 래퍼 `figgy`는 Rust registry 게시
대상에서 제외했다. 새 소량 데이터 렌더러는 Rust API로 제공하며, 기존 `FiggyChart` JS 래퍼에는
노출하지 않는다.

세 OS의 빌드·렌더링·픽셀·독립 패키지 검사와 재실행 방법은 [CI 안내](ci/README.md)를 참고한다.
[실행 결과와 백엔드 수정 내역](ci/STATUS.md)에서 검증 범위를 확인할 수 있다.
**macOS / Metal 지원은 아직 불안정한 실험 단계다.** 0.14.0에서는 좌표 계산의 반올림과
선분 중점 피킹 문제를 공통 WGSL에서 수정했다. 실제 Apple GPU 검증은 아직 남아 있으므로
사용할 리비전의 CI 결과를 확인해야 한다. [정밀 Metal 셰이더 실험](ci/metal-precision-probe/README.md)은
컴파일러 동작을 비교하는 별도 검사다. 기본 렌더러에는 미리 컴파일한 셰이더나 wgpu 패치가 필요 없다.
[API 계약](crates/renderer/API.md)에서 소유권과 마이그레이션 방법을 확인할 수 있다.

### 이전 패치 — renderer 0.12.6 / figgy 0.10.6

스트리밍 히트맵의 색상표·Z 범위·Z 스케일·결측값 색을 바꾸면 데이터 화면도 갱신한다. 위쪽·오른쪽 축만 바꿀 때는 데이터를 다시 읽지 않으며, 자동 맞춤을 명시적으로 호출하면 이전처럼 모든 축을 복원한다. 네이티브 회귀 테스트는 이미 그린 차트의 SSOT 설정을 하나씩 바꿔 첫 갱신 화면을 새 차트와 비교하고, 원본 요청·작업 ID·GPU 자원 재사용도 검사한다. 공개 API 형식과 Config JSON 스키마는 그대로다.

### 이전 패치 — renderer 0.12.5 / figgy 0.10.5

창 크기나 가로세로 비율을 바꿔도, 선 두께·점 크기까지 포함한 새 화면의 필요 영역이 GPU 캐시에 있으면 원본을 다시 읽지 않는다. 캐시 범위가 부족할 때만 원본 구간을 다시 요청한다. 정밀 스타일의 스트림 차트에서는 그리드 표시·색·두께·선 모양 변경도 데이터 재생 없이 반영한다. 배경과 합성하는 방식이 다른 스타일은 그리드 변경 시 다시 그린다. 공개 API 형식과 Config JSON 스키마는 바뀌지 않았다.

### 이전 패치 — renderer 0.12.4 / figgy 0.10.4

스트림 차트에서 상주 차트로 돌아올 때 첫 화면의 선이 축 밖으로 새거나 중간에서 잘리던 문제를 고쳤다. 그리기 경로를 선택하기 전에 예약된 스트림 취소를 처리해, 복귀 즉시 창 크기에 맞는 좌표와 잘라내기 영역을 적용한다. 취소만 해도 다음 프레임을 예약하며, 저장된 축 범위는 바꾸지 않는다. 공개 API 형식과 Config JSON 스키마는 그대로이며 model은 0.7.2를 유지한다.

### 이전 패치 — renderer 0.12.3 / figgy 0.10.3

정밀 스타일의 실선에서 화면 밖의 먼 점으로 이어지는 선이 사라지는 문제를 고쳤다. 자동 맞춤 없이 범위를 지정한 새 차트의 첫 화면에서도 연결선을 표시한다. 설정·시리즈·표시 범위를 교체하거나 스트림을 취소하면 이전 자동 맞춤 요청을 해제해, 복원한 차트에 이전 요청이 남지 않도록 했다.

공개 API 형식과 Config JSON 스키마는 그대로이며 model은 0.7.2를 유지한다. Git 리비전을 갱신하고 브라우저 패키지를 다시 빌드해야 적용된다.

### 이전 패치 — renderer 0.12.2 / figgy 0.10.2

초기 스트림 맞춤 중 앞부분을 반복해서 읽고 그리던 문제를 고쳤다. 먼저 그린 데이터는 새 범위로 리스케일하고 새 청크를 이어 그린다. 마지막에는 원본으로 한 번 정확히 다시 그려, 완성된 화면으로 교체한다. 업로드 버퍼는 재사용하며 사용이 끝난 GPU 자원은 GPU 작업 완료 후 명시적으로 해제한다.

숫자 눈금과 색상 막대 라벨은 글씨 크기를 유지하면서 화면 공간에 맞춰 표시 간격을 조절한다. 맞춤이 끝나면 축 범위와 눈금 설정을 함께 반영한다. 진행량은 되감기지 않으며, 제출량이 전체량에 도달했더라도 `complete` 또는 `job.done`까지 기다려야 한다.

공개 API 형식과 Config JSON 스키마는 그대로이며 model은 0.7.2를 유지한다. 사용하려면 Git 리비전을 갱신하고 브라우저 패키지를 다시 빌드해야 한다.

### 이전 패치 — renderer 0.12.1 / figgy 0.10.1

첫 스트림의 자동 맞춤을 수정한 패치 버전이다. 중간 결과의 데이터와 축이 같은 범위를 사용하며, 내부 맞춤 과정에서 작업이 반복 교체되거나 최종 범위 반영 뒤 불필요하게 다시 시작되는 문제를 고쳤다. 맞춤이 끝난 뒤 일반 재그리기는 사용자가 정한 범위를 유지한다.

공개 API 형식과 Config JSON 스키마는 그대로이며 model은 0.7.2를 유지한다. 호출 순서는 [범위 맞춤 사용법](crates/renderer/WASM.md#streaming-fit)을 참고한다. 수정 사항을 적용하려면 Git 리비전을 갱신하고 브라우저 패키지를 다시 빌드해야 한다.

### 이전 기능 릴리스 — renderer 0.12.0 / figgy 0.10.0

0.12.0 / 0.10.0에는 원본 데이터를 나누어 그리는 스트리밍 기능과 웹 작업 API인 `render_chart()`가 추가됐다. 렌더러가 필요한 데이터 구간을 요청하면 웹 래퍼가 원본을 공급하고 작업 순서와 진행 상태를 관리한다.

지원되는 정밀 모드의 점·실선·오차 막대 차트에서는 현재 화면에 필요한 원본 행만 차트별 GPU 캐시에 보관할 수 있다. 서로 연결된 컬럼 전체를 자동으로 상주 풀에 옮기지는 않는다. 완료된 결과는 재사용하며, 표시 범위를 넓히거나 출력 배율을 바꾸면 같은 원본을 다시 읽어 그린다. LOD나 다운샘플링으로 데이터를 줄이지 않는다.

지원 범위와 제한 사항은 [WASM.md](crates/renderer/WASM.md)를 참고한다. 브라우저 패키지는 사용할 소스 커밋에서 빌드하며, 크레이트는 crates.io에 배포하지 않는다.

모델은 로그 등고선의 매우 작은 값 처리 수정을 포함한 **0.7.2**다. 렌더러와 웹 패키지는 wgpu 30, 개발 툴체인은 Rust 1.99.0을 사용한다.

이전 renderer 0.11.0 / figgy 0.9.1 릴리스의 변경 내용:

화면에서 폭이 1픽셀보다 좁은 히스토그램 구간은 GPU가 픽셀 열별 최댓값을 골라 0까지 채운다. 외곽선 두께와 불투명도가 모두 양수이면 외곽선 색으로, 그렇지 않으면 채움색으로 영역 전체를 그린다.
원본 컬럼과 웹 API 형식은 그대로다. Rust의 `ColumnBarLayer`에는 `envelope` 필드가 추가됐으므로 구조체를 직접 생성하는 코드는 이 필드를 지정해야 한다. 수동으로 만든 레이어에 해당 자원이 없으면 `None`을 사용한다.
데모에는 구간 수 조절 슬라이더와 외곽선 표시 옵션이 있다. [빌드와 실행](crates/web/README.md#build-and-run) 절에 따라 브라우저 패키지를 빌드한 뒤 `npx serve crates/web -l 8142`를 실행하고 `http://localhost:8142/`에서 확인할 수 있다.

renderer 0.10.0 / figgy 0.9.0 릴리스에 포함된 기능은 다음과 같다.

- **히스토그램과 행렬 데이터를 GPU에서 그린다.** `Histogram`은 구간 경계와 빈도 값을 명시적으로 받는다. `Heatmap`, `Contour`, `HeatmapContour`는 같은 행렬 격자와 색상표 설정을 사용한다. 히트맵은 셀 단위 채움과 보간을 지원하고, 등고선은 최대 1024개 레벨을 지원한다. 등고선 라벨이 놓인 곳에서는 선을 끊어 글자가 읽히도록 한다. 자동 범위 맞춤은 실제로 그려지는 셀 경계를 기준으로 한다.
- **선택한 데이터는 식별자로 추적한다.** `pick_data`는 점·히스토그램 구간·행렬 셀·등고선 레벨을 구분하는 참조를 반환한다. 이 참조를 `Config.picked_data`에 넣으면 해당 데이터를 강조할 수 있다. 히스토그램은 막대 폭, 외곽선 색·두께, 구간별 스타일을 지원한다. 등고선 라벨의 글자색·배경·숫자 형식은 선 색과 별도로 설정한다. 색상 막대는 눈금·라벨·제목·방향 반전과 크기 조절을 포함한 전체 `AxisOptions`를 제공한다.
- **범위 계산과 초기화 과정을 확인할 수 있다.** 행렬 좌표의 hi/lo 연산과 범위 계산은 GPU에서 수행한다. 축 설정에 기록하는 범위는 실제 그리기에 사용하는 값과 같다. 브라우저 초기화에서는 등고선 라벨의 너비 속성을 포함해 모든 렌더링 진입점을 검증한다. `prewarm_all_with_progress` 또는 `prewarm_all`을 호출하면 필요할 때 생성되는 렌더러 캐시를 미리 준비할 수 있다.
- **주요 GPU 자원의 할당량을 추적한다.** 풀 저장소, 업로드용 스테이징 버퍼, 이미지 출력, 피킹, 등고선 라벨 배치에 메모리 예산 검사를 적용한다. 은하수·별자리 스타일의 미리 생성한 텍스처는 일반 집계에서 제외된다. 따라서 보고값은 전체 GPU 메모리나 실제 VRAM 사용량과 다르다. 자세한 범위는 [메모리 계상과 회수](crates/renderer/ARCHITECTURE.md#메모리-계상과-회수)를 참고한다.

이 라이브러리는 공개 저장소의 소스로 제공하며 crates.io에는 배포하지 않는다. 특정 공개 Git 커밋을 사용하는 프로젝트는 버전을 바꿀 때 잠금 파일을 갱신하고 WASM 패키지를 다시 빌드해야 한다. 브라우저 API와 수명 관리는 [WASM.md](crates/renderer/WASM.md), JSON 형식은 [SCHEMA.md](crates/web/SCHEMA.md)에 설명돼 있다.

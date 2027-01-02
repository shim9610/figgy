# Configuration reference / 설정 명세

This reference describes the Rust model shared by native and WASM consumers.
The optional JSON representation is described in [SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md).

`Config` and the chart's series list are the single source of truth (SSOT)
for what is drawn. For precise control, edit only the desired fields in the
current `Config`.
Changing `min` / `max` directly preserves the configured tick spacing and label
format. Convenience helpers can also choose ticks or fit layout: for example,
`Chart::set_x_range` adjusts ticks on both X axes, and `Chart::with_title` can
enlarge the title band. See [direct SSOT edits and convenience helpers](API.md#direct-ssot-edits-and-convenience-helpers)
for the operation table, a range-only example and the required refresh step.

## Config struct field reference

```rust
pub struct Config {
    pub chart_area: ChartArea,           // panel pixel rect (inside the host viewport)
    pub top_x: AxisOptions,              // 4-side axes — top/right labels & titles disabled by default
    pub bottom_x: AxisOptions,
    pub left_y: AxisOptions,
    pub right_y: AxisOptions,
    pub chart_title: ChartTitleOptions,
    pub grid: GridOptions,
    pub legend: Legend,
    pub picked_data: Option<DataSelectionsConfig>, // the chart's one selection: points, bins, cells, contour pieces, value labels
    pub colorbar: Option<ColorBarOptions>,   // the colourbar AND the chart's z scale
    pub draw_style: DrawStyle,
    pub coordinates: Coordinates,            // Cartesian (default), Polar, Ternary, View3d or Parallel; written as the one key polar / ternary / view_3d / parallel
    pub overlays: Vec<OverlayLayer>,         // layers over the same plot, each scaling the series it lists by its own or the parent's axes
    pub subplots: Vec<Subplot>,              // more charts in the same document, each with its own axes
    pub active_layer: LayerRef,              // interaction target layer; `Base` (default) = the chart's own series and decorations
    pub annotations: AnnotationLayer,        // dedicated annotation layer: visibility + items
    pub bar_groups: Option<BarGroups>,       // how the CategoryBars or BoxPlot series of a layer share a slot; None = the default
    pub line_offsets: Option<LineOffsets>,   // offset spectra: line series drawn stacked by a step; None = every series where its values are
    pub plot_background: Option<Color>,      // a fill under the data area and grid (#203); None = transparent
    pub clip_markers: Option<bool>,          // whether markers are clipped at the data area's edge (#895); None (default, key absent) = clipped, Some(false) = a marker whose centre is inside the axis ranges is drawn whole; see below
    pub background: Option<Color>,           // a fill over the whole chart area, under everything else (#265); None = transparent
    pub layout_state: LayoutState,           // Fixed (default: drawn as stored) | Fitted (a new chart: the chart object keeps the layout fitted, fitted when created and on chart edits, never by a draw; `register_chart` also fits its ranges and vector scales once) (#357)
    pub snap_to_guides: Option<bool>,        // whether a decoration drag snaps to guides (#440); None (default, key absent) = on, Some(false) = off; read with `Config::snaps_while_dragging`; drawn and exported pixels do not depend on it
}
```

**Markers at the plot edge** ([#895](https://github.com/shim9610/figgy/issues/895)). By default every mark of the data, markers included, is clipped to the data area, so a point at an axis end shows half of its marker (a quarter at a corner). `clip_markers: Some(false)` draws a marker whose centre lies inside the axis ranges whole, the part past the data area included (into the axis band, or into a broken axis' gap), and keeps a marker whose centre lies outside the ranges hidden, also where it would reach back over the edge. Lines, fills, error bars, stems, value labels and every other mark stay clipped. On a broken axis the rule holds per piece: a marker at a piece's end reaches into the gap, a marker inside a cut stays hidden. The picked ring follows its marker; a pick reaches the part drawn past the edge and never a hidden marker; PNG, SVG and PDF exports (with `VectorData::Marks` too) draw the same. The marker still stays inside the panel and the region the host gives the chart (CLAUDE.md rule 11). Read it with `Config::clips_markers`. A rectangular chart only: a polar, ternary, 3D or parallel chart refuses `Some(false)` (`RuleKind::WholeMarkersChart`), and so does a streamed series (`RuleKind::StreamedWholeMarkers`). Overlay layers and line offset members draw with their chart's value; a subplot has its own. A chart that leaves it unset costs nothing more: its transforms carry an empty marker window that the vertex stage skips.

### `ChartArea` / `Rect`
| Field | Type | Meaning |
|---|---|---|
| `x, y` | u32 | Top-left pixel position relative to the host surface |
| `width, height` | u32 | Panel pixel size. 0 → live raster fails (`InvalidChartArea`); callers should keep export chart areas non-zero too. Export's current 1 px clamp is a compatibility guard and may become an explicit error |

### `AxisOptions` (top_x / bottom_x / left_y / right_y)
| Field | Type | Meaning |
|---|---|---|
| `scale` | `AxisScale` | `Linear`, `Logarithmic` (log10) or `Probability(ProbabilityScale)` (#209): `Normal` (probit, `Φ⁻¹(p)`), `Weibull` (`ln(−ln(1 − p))`) or `Logistic` (logit), so a sample of that distribution plotted against its plotting positions falls on a line. The range and the values are probabilities in `(0, 1)`, not percent; both bounds must lie strictly inside, and a value outside has no position. The majors come from the range: the decades, then the 1-2-5 and 1 to 9 multiples of the tail `min(p, 1 − p)`, mirrored at 0.5 and with 0.5 on every ladder, the sparsest with four majors; a window too narrow for that (`0.45..0.55`) takes a linear grid in `p`. `major_spacing` and `log_ticks` are ignored and `minor_count` is a switch. A categorical axis, a colourbar axis, a parallel axis, the polar radius, a 3D chart, the polar angle, ternary axes and the value axis of category bars and box plots (the position axis of range bars) refuse it. f64 inputs end the upper tail at `1 − p = 2⁻⁵³`; the lower tail reaches the smallest f64. The GPU places a value at `F⁻¹(p)` in f32 (AS241 `PPND7` for the normal scale, about 1e-7 in `z`), the ticks in f64; a marker or line sample at or past 0 or 1 is omitted and a line breaks there, and an area or stem baseline there is clamped to the axis end on its side. A window as narrow as `0.4999..0.5001` shows the f32 error (about 1.6 px at 8192 px), as a log axis does. `set_*_range` and `auto_fit_*` write `LabelFormat::Percent` and `minor_count = 1`; an auto fit keeps both ends inside `(0, 1)` (an end at 0 or 1 takes the mirror of the other) and pads in `F⁻¹` units. A streamed series on a probability axis is refused. The range helpers (`Chart::set_x_range` / `set_y_range`, the `auto_fit_*` family, the subplot setters) give `top_x` and `right_y` the scale of `bottom_x` and `left_y`, except on a 3D or ternary chart and on a categorical axis; a second value axis with its own scale is an overlay layer. `WebMercator` (#699) is the Web Mercator (EPSG:3857) latitude scale, `atanh(sin φ)`, for a layer drawn over a map: the range and the values are latitudes in degrees, and both bounds must lie within ±85.0511287798 (`AxisScale::MERCATOR_MAX_LATITUDE`, the square world's edge, correctly rounded; libm's `atan(sinh(π))` lands one ulp past it, so clamp a computed edge to the constant). Only a y axis of a Cartesian chart takes it (`left_y`, `right_y`, an overlay's `y_axis`, a subplot's); an x axis, a colourbar, a categorical axis, a unit, polar, ternary, 3D and parallel charts refuse it (`WebMercatorAxis`, `AxisUnitWebMercator`). Ticks are linear in degrees, placed by the scale, and `major_spacing` is in degrees; `set_*_range` writes `minor_count = 4` and the automatic format; an auto fit pads in Mercator units and stays inside the square world. The GPU places a value relative to the first bound with a series for the sine and `atanh`, so a window at zoom 20 (a 512 px tile per `2²⁰` of the world) keeps every point within 0.001 px of its f64 position; a marker or line sample at or past ±90° is omitted. A streamed series on a Web Mercator axis is refused (`StreamedWebMercator`). |
| `min, max` | f64 | Data-space range. For log scale, positive bounds are used as-is; a manual non-positive or non-finite `min` is guarded to `1e-12` on renderer/axis paths, and a `max` that is non-positive, non-finite or not above `min` becomes one decade above `min`. Non-positive line/scatter coordinates are omitted on the corresponding logarithmic axis; line segments touching an omitted sample form gaps rather than connecting across it. The source data and other valid samples are preserved |
| `major_spacing` | f64 | linear: data units (shown units on an axis with a `unit`, #273); log: decade step (1, 2, …) under `log_ticks: Decades` (an `Adaptive` log axis ignores it). When a linear spacing is non-finite, ≤ 0, too small to advance from the range ends, or would draw more than 1000 intervals across the range, the raster draws the automatic spacing for the range instead (`tick::axis_major_spacing`: 0.2, 0.5 or 1 × 10^k of the span, the spacing `Chart::set_x_range` writes). A log step is floored to a whole number of decades and capped at 2147483647 (`i32::MAX`); a step below 1 or non-finite draws 1. Each substitution is reported by `ChartView::render_warnings` after the next refresh |
| `minor_count` | usize | Minors per major (linear). On a logarithmic axis the value is a switch: 0 hides the minors and any other value draws the eight sub-decade minors 2..9 of every decade, less the ones an `Adaptive` ladder draws as majors (`Chart::set_x_range` / `set_y_range` write 8). A linear count over 99 draws 99 minors per major and is reported the same way |
| `inverted` | bool | Reverses the visual direction of this axis. Tick/grid placement, data rendering, and picking all use the same reversed mapping; `min`/`max` remain the data-space bounds |
| `label_style` | `LabelStyle` | Tick-label styling |
| `tick` | `TickVisibility` | `None / Outside / Inside / Both` |
| `title_option` | `AxisTitleOptions` | Axis title text / visibility / offset |
| `out_margin` | f32 | Outer (label + title band) pixel margin |
| `line_visible / line_color / line_width / line_style` | mixed | Axis line appearance; `line_visible` controls the axis line independently of `tick` and tick-label visibility. CPU raster strokes floor to 1 px, so sub-pixel widths do not disappear |
| `line_offset` | f32 | Detached-axis offset: shifts the axis chrome (line/ticks/labels) perpendicular to itself while the data area stays put. Layout-neutral; the drag system's axis movement lands here |
| `major_tick_length / minor_tick_length` | f32 | Tick mark length (px) |
| `categories` | `Option<Arc<[Category]>>` | A categorical axis (see the [API guide](API.md)). Shared storage (#442): clones and display placements share the list; build it with `.into()` or `collect()`. A category's `rich_label: Option<RichText>` (#203) is drawn and measured in place of its plain `label`, for scripts and TeX math such as a term symbol `$^3\mathrm{P}^o$`. A category's `label_offset: [f32; 2]` (#309, default zero, omitted from JSON) moves its label alone on a polar angle axis, `[along, across]` its spoke after the axis' shared radial offset; straight axes do not read it. Crowded labels are staggered over rows instead of thinned ([#205](https://github.com/shim9610/figgy/issues/205)): as many rows as the label stride would have thinned them by, each row one label extent (plus a quarter em) further from the axis, so every category keeps its name |
| `category_window` | `Option<[f64; 2]>` | The slots a categorical axis shows ([#205](https://github.com/shim9610/figgy/issues/205)): `[from, to]` in category coordinates, where category `i` is centred at `i` and its slot runs `i - 0.5..i + 0.5`. `None` (default, omitted from JSON) shows every slot, `-0.5..n - 0.5`. Ignored on a numeric axis, where `min` / `max` are the range. The helpers that move a view (`Chart::set_x_range` / `set_y_range`, the subplot and overlay setters, a view state, zoom and pan) set it, and the full range clears it; the `auto_fit_*` family leaves a categorical axis unchanged. Ticks, labels, grid, data, picks and annotations follow it through `AxisOptions::data_range`; labels and group headers are drawn for the slots inside it |
| `category_groups` | `Option<CategoryGroups>` | Group headers over runs of a categorical `top_x` or `bottom_x` ([#203](https://github.com/shim9610/figgy/issues/203)): `CategoryGroups { groups: Vec<CategoryGroup { label: RichText, first, last, bracket }>, offset: [f32; 2] }`. Each header is centred past the tick labels (below the outermost staggered row, #205) under (over, on a top axis) the run from category `first` to `last`, with a bracket along the run when `bracket`; runs are in axis order and do not overlap, with no count limit. The headers are one element (`Element::CategoryGroupLabel`), dragged into `offset`. Refused on a numeric axis and on the y axes |
| `cross_at` | `Option<f64>` | Where the axis line crosses the perpendicular axis, as a value of that axis (`left_y` for the top and bottom axes, `bottom_x` for the left and right ones), clamped to the plot. Only the line and its hit region move; ticks, labels and the title stay at the plot edge unless `tick_place`, `label_place` and `title_place` move them (#797). Must be finite; ignored on polar charts. `None` (default, omitted from JSON) keeps the line on its edge |
| `log_ticks` | `LogTickPolicy` | Which major ticks a logarithmic axis draws ([#42](https://github.com/shim9610/figgy/issues/42)). `Decades` (default, omitted from JSON) draws every `major_spacing`-th decade. `Adaptive` ignores `major_spacing` and plans the majors from the range alone (`tick::log_ladder`): every n-th decade over more than six decades (`n` is `tick::axis_major_spacing`), otherwise the first of whole decades, 1, 2 and 5 × 10^k, and 1 to 9 × 10^k that puts at least `tick::LOG_LADDER_MIN_MAJORS` (4) majors inside the range, or 1 to 9 × 10^k when none does. The minors are the multiples 2 to 9 that are not majors. When the labels crowd, they are demoted 1..9 → 1, 2, 5 → decades while at least two remain, then thinned to every 2nd, 5th, 10th… label; ticks and grid lines stay. No `LogDecadeStepAdjusted` warning is raised for it. Ignored on linear and categorical axes. The range helpers and a view state keep it, so a zoom re-plans the ticks; a subplot link copies it with the tick spacing |
| `log_base` | `LogBase` | The base of a logarithmic axis' ticks and power labels (#820): `Ten` (default, omitted from JSON), `Two` or `E`. Majors stand at whole powers of the base (every `major_spacing`-th under `Decades`, about eight under `Adaptive`), with no minor ticks for 2 and e; `Power` and `Auto` labels write `2³`, `e²`. Positions do not change (a logarithm of any base places values on the same line), so the drawing and the data mapping stay log10. A linear axis ignores it. |
| `breaks` | `Option<AxisBreaks>` | Ranges cut out of the axis ([#200](https://github.com/shim9610/figgy/issues/200)): see [`AxisBreaks`](#axisbreaks). `None` (default, omitted from JSON) draws the axis whole. Allowed on `bottom_x`, `left_y` and an overlay's `x_axis` and `y_axis` of a rectangular chart; `top_x` and `right_y` take their partner's cuts at the same fractions of their own range when drawn (`layout::mirrored_breaks`), and a colourbar axis, a polar, ternary, 3D or parallel chart refuse them. The range helpers and a view state keep it, and a subplot link copies it with the range |
| `unit` | `Option<AxisUnit>` | The unit the axis prints its values in ([#273](https://github.com/shim9610/figgy/issues/273)): `AxisUnit { scale, offset }`, a tick label reads `scale * value + offset`, so 16-bit ADC counts print as volts (`scale = 5/32768`) or kelvin as degrees Celsius (`offset = -273.15`) while the data stays raw. `min`, `max`, `breaks`, `cross_at`, annotations and picks stay in data units. The ticks are planned in shown units over `[scale·min + offset, scale·max + offset]` (`AxisOptions::shown_range`), so the labels are round numbers after the conversion (`0, 0.5, 1.0 V`), and each tick sits at `(shown − offset) / scale`; a negative scale prints values that decrease along the axis. `major_spacing` is read in shown units, and the range helpers, `auto_ticks` and a view state choose it for the shown range. The label format applies to the shown value; a log axis walks decades of the shown value. `scale` must be finite and non-zero and `offset` finite; a log axis takes only `offset = 0` and `scale > 0`; a probability axis, an axis with `Timestamp` labels and a categorical axis refuse a unit (`RuleKind::AxisUnit*`). A subplot link copies it with the tick spacing. `None` (default, omitted from JSON) prints the data values. `AxisOptions::unit(scale, offset)` (`helpers`) sets it |
| `category_bands` | `Option<CategoryBands>` | Bands across the plot behind alternate categories (#357), for row striping: `CategoryBands { fill, every }` with `every: CategoryBandEvery::Alternate` (indices 1, 3, 5, …; the first row stays clear). Drawn on a categorical `bottom_x` or `left_y` of a rectangular chart, under the grid and the data; any other axis draws none. A `fill` channel outside `0..=1` is refused (`CategoryBandsFill`). No count limit. `None` (default, omitted from JSON) draws no bands |
| `extra_ticks` | `Vec<ExtraTick>` | Ticks at chosen values (#772), on top of the walked ones: `ExtraTick { value, text, mark, grid }` (`ExtraTick::new(value)`, `with_text`, `with_mark`, `with_grid`). An extra tick at a walked tick's value (within `1e-9` of the spacing) replaces it; `text: None` prints the value in the axis' format, an empty text draws no label (so it hides one label); `mark` and `grid` (both `true` by default) switch its tick mark and its major grid line. Its label is always kept and a walked label that crowds it is left out; `fit_layout` measures it. A value outside the range, in a cut or not positive on a log axis is not drawn. Linear and logarithmic axes of a rectangular chart only: a categorical, genomic, probability, Web Mercator or timestamp axis, the colourbar and non-Cartesian charts refuse a non-empty list (`ExtraTicksAxis`); a non-finite value is `ExtraTickValue`, a text out of the rich text limits `ExtraTickText`; a streamed series on such a chart is `StreamedExtraTicks`. No count limit. Empty (default, omitted from JSON) adds none |
| `tick_place` | `AxisPlace` | Where the ticks stand when `cross_at` moves the line (#797): `Edge` (default, omitted from JSON) at the plot edge, `Line` on the moved line, pointing the way `tick` says. Without `cross_at`, or with a crossing clamped to the edge, both draw the same |
| `label_place` | `AxisPlace` | Where the tick labels stand when `cross_at` moves the line (#797): `Edge` (default, omitted) at the plot edge, `Line` on the moved line's outer side (below an x line, left of a y line). Labels on the line leave out the ones the other axis' moved line runs through (see `crossing_label`); they are hit, selected and dragged where they are drawn. The margins stay what the edge needs, so the data area does not move |
| `title_place` | `AxisTitlePlace` | Where the title stands when `cross_at` moves the line (#797): `Edge` (default, omitted) in its margin band, `End` at the far end of the moved line, unrotated: an x title right-aligned above the line's right end (below it for a top axis), a y title right of the line's top end (left of it for a right axis). Its offsets drag it from there. Rectangular charts only |
| `crossing_label` | `CrossingLabel` | With `label_place: Line`, the label where the other axis' moved line crosses (#797): `Omit` (default, omitted) leaves it out, `Keep` draws it past that line on the low side (an x label left of it, a y label below it). Where both axes keep it, the x axis' label stands for both |
| `genomic` | `Option<GenomicAxis>` | A genomic coordinate axis ([#645](https://github.com/shim9610/figgy/issues/645)): named segments (chromosomes, contigs) laid end to end, each series placing a row at its segment's start plus its position (`SeriesConfig::x_segment_column` / `y_segment_column`). `order` reorders or hides segments, `gap_fraction` sets the gaps, `rows` stacks genomes (#668), `compress` narrows the spans between kept intervals (#670). Labels name each segment at its midpoint; a range inside one segment ticks positions in Mb, kb or bp (#665). `bottom_x` and `left_y` of a rectangular chart and the angle axis of a polar one, on a linear scale, with no categories, breaks or unit; streamed series refuse it. `None` (default) is omitted from JSON. See [BIO.md](BIO.md#genomic-coordinate-axes) |

<a id="axisbreaks"></a>
### `AxisBreaks`
Ranges cut out of a value axis ([#200](https://github.com/shim9610/figgy/issues/200)). The axis draws the rest, each cut as a gap marked on the axis line; the pieces between the cuts share the axis length as `sizing` says: by default in proportion to their spans (in decades on a logarithmic axis), at one scale. A cut outside the current range (after a zoom or an auto-fit) has no effect, and one that overlaps an end is cut at the end.

| Field | Type | Meaning |
|---|---|---|
| `ranges` | `Vec<AxisBreak { from, to, interval_after, minor_count_after }>` | The cut ranges in data units: finite, `from < to`, sorted and not overlapping, at most `MAX_AXIS_BREAKS` (3), positive on a logarithmic axis. `interval_after: Option<f64>` (#831, default `None`) is the major tick interval of the piece above the cut, in shown units: once any cut of a linear axis sets one, every piece walks ticks of its own (the lowest piece the axis' `major_spacing`, a piece without an interval a nice step for its own span), and an interval the piece cannot walk falls back the same way. On any other scale (logarithmic, probability, Web Mercator) an interval is refused with `RuleKind::BreakIntervalScale`. `minor_count_after: Option<usize>` (#938, default `None`) is the minor tick count per major interval of the piece above the cut on a linear axis, `Some(0)` for none; the lowest piece and a piece whose cut leaves it unset draw the axis' `minor_count`, clamped as it is. On a logarithmic axis, whose minors are the decade's multiples, the count only turns a piece's minors on (above 0) or off. The minor grid lines follow, on the screen and in every export |
| `style` | `AxisBreakStyle` | `Continuous` (default): one axis, linear within each piece; a line crossing a gap is the straight segment between its two drawn points, hidden inside the gap. `Panels`: each piece is a linear axis of its own; a line crossing a gap is drawn in each piece at its own slope and clipped at the piece's edge. Markers, bars and cells look the same in both |
| `gap_px` | f32 | Width of each gap in logical pixels, `0..=MAX_AXIS_BREAK_GAP_PX` (200); default 8 ([#249](https://github.com/shim9610/figgy/issues/249)). Pixels, so the x and y gaps of a chart are the same width; `Config::scaled` scales it, so a 2x export is the 1x layout doubled. Placing a value takes the axis' drawn length (`BreakMap::of(axis, len)`, `layout::axis_fraction(value, axis, len)`: the data area's width for x, its height for y) |
| `mark` | `BreakMark` | `Slash { size, color, width }` (default: 6 px, 1 px, `color: None`) draws a slash pair at each gap on the axis line, in `color` or, when it is `None` (omitted from JSON), the axis line's colour; `None` draws none. The marks are part of the axis element. The size and width scale with the export scale |
| `frame_each_panel` | bool | Default `true`, in both styles: each piece draws its own frame along the gaps, a line across the plot at each gap edge in the axis line's style, so the pieces read as separate panels. The frames are part of the axis element: they move with `line_offset`, and the axis is then hit on its drawn parts rather than its box. Each frame is snapped to whole logical pixels and then scaled (#205), so it is one crisp row at 1x and a 2x export is the 1x frame doubled. When both axes are broken and frame their pieces, each frame stops at the other axis' gap, so the gaps meet as a cross (#249). Each frame stands inside its own piece at the piece's pixel edge, so the clear space between two frames is the gap's width; the axis line's pieces and slashes end on that pixel edge, a tick at a piece's end stands on the frame row, and a grid line on a gap edge stays inside its piece. `false` leaves only the marks |
| `sizing` | `PieceSizing` | How the pieces share the axis length, the gaps aside ([#205](https://github.com/shim9610/figgy/issues/205)). `ByValue` (default, omitted from JSON): in proportion to their spans, one scale for the whole axis. `Equal`: every piece the same length. `Weights(Vec<f32>)`: in proportion to one positive weight per piece, in axis order, one more weight than cut ranges. With `Equal` or `Weights` each piece has a scale of its own, so a short span (a ground state, an ionization limit) gets room to read; a line crossing a gap is still the straight segment between its drawn points, and the vector and line-pick derivatives take the scale at the point they measure (`BreakMap::scale_at`). Each such piece walks its own tick spacing (`tick::piece_ticks`): the axis' `major_spacing` when it places between half and twice the piece's share of the axis' target majors in it, otherwise the nice step for the piece's own span and share, at least two majors. Only a `Continuous` axis takes them: a `Panels` axis with any sizing but `ByValue` is refused |

**The host chooses the breaks** ([#357](https://github.com/shim9610/figgy/issues/357) item 13). The renderer computes no break, automatically or on request: a break is where the host's data skips, so the host finds the empty ranges in its own data and writes them as `AxisBreak` values into the axis (`config.left_y.breaks`). A Grotrian diagram's host, for example, sorts its level and limit energies, takes the widest empty range between two of them, keeps a margin clear of the strokes on each side, and gives the piece with fewer levels the thin share; `derived_break` in [`examples/support/grotrian_sets.rs`](examples/support/grotrian_sets.rs) does this in a few lines and the `nist_grotrian` example uses it.

Nothing is drawn inside a gap: data, its picked highlight and value labels, grid lines, spans and reference lines are drawn per piece. No tick or tick label falls inside a cut. On a linear axis the major spacing steps down the 1, 2, 5 × 10^k ladder while some piece would hold fewer than two majors (`tick::effective_major_spacing`), so a short piece keeps at least two round ticks; crowded labels are thinned on the unbroken tick grid, so each piece keeps round values. A view whose end falls inside a cut leaves no zero-span piece: the empty piece is skipped (#205). With `Equal` or `Weights` sizing each piece walks its own spacing instead (`tick::piece_ticks`, above). A pick whose cursor is in a gap answers nothing; under `Panels` a pick in a piece answers what that piece draws. A data anchor or reference line inside a cut is skipped as `OutOfRange`; a span with an end inside a cut keeps its visible part. Streamed sources are refused (`RuleKind::StreamedBreak`), and a hexagonal grid is refused on a `Continuous` broken axis (its lattice would not be uniform). Line offset members carry their owner's cuts shifted with their range.

### `LabelStyle`
| Field | Type | Meaning |
|---|---|---|
| `visible` | bool | Tick-label visibility; labels draw only when both `visible` and `label_visible` are `true` |
| `color` | `Color` | Label color |
| `font_size` | f32 | px |
| `label_visible` | bool | Tick-label visibility, combined with `visible` (both must be `true`). Turning either off keeps the axis line and ticks and leaves `out_margin` unchanged |
| `label_font` | String | Font family. Empty string → bundled Liberation Sans (without the `font-sans` feature, the first registered family, then a system face on native). A family that is neither registered nor installed also falls back to it; `font_family_available(name)` tells hosts whether a name resolves. A character the face cannot draw falls back per character to registered fonts, the bundled Liberation Sans, then (native only) installed system fonts |
| `label_offset_x / y` | f32 | Fine nudge offset (px). In polar mode the angle axis reads `y` along the spoke and ignores `x`; the radius axis reads `x` along the ray and `y` across it (see `PolarOptions`) |
| `format` | `LabelFormat` | `Decimal / Power / Scientific / Timestamp / Degrees / Radians / Percent / Plain / Auto`. `Percent` writes the value times 100 with `%` (`25%`); on a probability axis each label keeps the decimals its tail needs (`0.1%`, `50%`, `99.9%`, `99.99%`), and `Decimal` there writes `0.001`, `0.5`, `0.999`. `Timestamp` interprets numeric values as Unix epoch time on linear axes and can use calendar-aware ticks. `Degrees` is decimal with a degree sign; `Radians` writes multiples of π (`π/2`, `3π/4`, `0.4π`). `Plain(PlainNumberFormat { decimals, trim_zeros })` writes the value alone, ignoring scale, spacing and `significant_digits`: with `decimals: None` (`PlainNumberFormat::AUTO`) `0` for zero, `1.23e6` / `-5.00e-4` when \|v\| ≥ 1e6 or < 0.001, and otherwise six decimals with trailing zeros trimmed (`2.5`, `1000`); with `Some(d)` exactly `d` decimals, trailing fractional zeros trimmed when `trim_zeros` is set. `Auto(AutoNumberFormat { uniform_decimals, notation, exponent_low, exponent_high })` (#357) writes clean axis numbers from the tick step: the fewest decimals that write the step exactly, the same on every tick (`0.0`, `0.2`, `1.0`; `0.25`, `0.50`; `-3`, `10`), or each tick trimmed with `uniform_decimals: false` (`0`, `0.5`, `1`). An axis whose largest end has an order of magnitude ≤ `exponent_low` (-5) or ≥ `exponent_high` (6) writes each tick with its own exponent in `notation`: `Power` (`2×10⁹`, default), `Scientific` (`2e9`) or `Engineering` (`20e-6`). Log axes round each tick to `significant_digits` inside the same window; probability axes write as `Decimal`. `AutoNumberFormat::DEFAULT` is the format the helpers (`Config::default`, `default::default_config`, `Chart::sized`, the range and fit helpers) give linear axes and the colourbar; a document never gets it by omission. On a linear axis the range and fit helpers replace only `Decimal` (the serde default) and `Power` (the log fit's format) with it; any other format is the axis' choice and is kept with its `significant_digits` ([#417](https://github.com/shim9610/figgy/issues/417)) `Plain` also takes `thousands` (one character between groups of three digits, such as `","`), `decimal` (one character in place of `.`), `prefix` and `suffix` (at most 16 bytes, no control character; a minus sign comes before the prefix: `-$5`) and `duration` (`Seconds`, `Minutes`, `Hours`: the value as elapsed time, `h:mm:ss` from an hour on and `m:ss` below it, `decimals` on the seconds), each written to JSON only when set (#820); the separator is not put into the exponent form. |
| `significant_digits` | u8 | Requested numeric precision (1–15 for decimal/scientific labels). Linear decimal labels share a decimal count based on range magnitude, raised only as needed to distinguish the tick interval; logarithmic labels round each value. Does not change tick positions |
| `clearance` | `LabelClearanceMode` | Whether the tick labels make way where they collide ([#272](https://github.com/shim9610/figgy/issues/272)). `Auto` (default, omitted from JSON) drops a label whose box (its width by its digits' height, 0.7 em, at rest: before a drag's offsets) comes within a small visual gap of a slash of the axis' own break mark, or, where two axes meet, of the label of the axis across nearest that corner: closer than the gap both across and along the screen. The gap is 2 px in total between two labels in the default 18 px tick label font; each box's half is read as that share of its own font (a slash with the font of the labels it cuts), so it is `(a + b) / 18` px between an `a` px and a `b` px label and scales with the display or export. Boxes 1 px apart at 18 px count, and labels the gap apart or more stay. An axis never drops below two labels, and a 2x export keeps the labels a 1x one keeps. At a corner one axis yields: a y axis to the x axis, an x axis only to a categorical y axis, never a categorical axis; on a 3D chart the z axis (`right_y`) yields to the floor's labels. The yielding axis' setting decides there and the other axis' does not matter. `Keep` drops no label for a corner or a break mark. `Chart::with_label_clearance(mode)` sets every axis |
| `angle_degrees` | `Option<f32>` | The tick labels' angle, clockwise degrees in `-90..=90` ([#819](https://github.com/shim9610/figgy/issues/819)). `None` (default, omitted from JSON) or `0` keeps them level. Each label turns about its end nearest the tick and keeps its distance from the axis: under an x axis `-45` reads up toward the tick, `45` down from it; a y axis' labels keep their end at the tick. Numeric labels are thinned by the room two parallel turned labels need. The fitted margins, hit region, selection box and drag use the turned block's bounding box. Drawn on a rectangular chart and its colourbar; another chart refuses it (`TextAngleChart`) |

Numeric labels that would overlap along an axis are drawn at a coarser label stride;
the configured ticks and grid lines remain unchanged. A categorical axis staggers
its labels over rows instead (#205), so every category keeps its name. Precision changes do not
automatically enlarge `out_margin` or move titles: increase the explicit margin
when a deliberately long label needs more room, or call `layout::auto_layout`,
which sets each band to exactly what its labels and title need (smaller or
larger) with an edge padding of half the font at the band's edge (at least
8 px), gives a title that runs into its labels the offset that places it half
their font beside them, and switches too-long decimal labels to
`Power` in the config it returns. The same formatting rules apply
to colorbar tick labels.

`LabelFormat::Timestamp` keeps data coordinates numeric. Its default config is
UTC Unix seconds with `AutoCalendar` tick planning; use
`unit: TimestampUnit::Milliseconds` for JS timestamps and
`timezone: TimestampZone::FixedOffsetMinutes(540)` for KST, for example
`LabelFormat::Timestamp(TimestampLabelFormat { unit: TimestampUnit::Milliseconds, ..Default::default() })`
(types in `renderer::format`).
`AutoCalendar` measures tick-label text and coarsens the calendar step so labels
do not overlap. With a `Pattern` label it never takes a step finer than the
finest field the pattern prints (`%f` sub-second, `%S` second, `%M` minute,
`%H` hour, `%d` day, `%m` or `%b` month, `%Y` year), so `%Y-%m` ticks at most
once a month instead of repeating each month's label (#411). A range too short
to hold one tick at that step, or a pattern with no field, walks as before. A
forced `step: Some(CalendarStep::…)` (#357: `Day`,
`Week { start: Weekday::Monday }`, `Month`, `Quarter`, `Year`) ticks every
boundary of that unit at local midnight instead, and `period_labels: true`
centres each label on its period (a month header), and leaves out a label
wider than its period's part of the range. The label modes
`TimestampLabelMode::Relative { origin, prefix }` ("Week 0", "Week 1", …,
counted in the step from the period holding `origin`, a whole timestamp in
the format's unit) and `Custom { origin, labels }` (the host's string for
period `n`; a period past the list draws no label) need a step. `%b` prints
the month's three-letter English name. `default::default_calendar_timeline_config()`
puts a month header over Monday weeks on a timeline. Use `Renderer::add_hilo_column` (native) or
`registerColumnF64` / `updateRegisterColumnF64` (web `Float64Array`) for
high-resolution absolute Unix timestamps; those paths preserve sub-f32 deltas
on the GPU as f32 hi/lo pairs.
The browser demo at [crates/web/timestamp-demo.html](https://github.com/shim9610/figgy/blob/master/crates/web/timestamp-demo.html)
is the quickest visual check for range changes, chart-width changes, and export
scale against that contract.

### `AxisTitleOptions` / `ChartTitleOptions`
| Field | Type | Meaning |
|---|---|---|
| `text` | `RichText` | greek / sub/super / bold/italic styled segments; `align` (`Left` default / `Center` / `Right`) places the lines of multi-line text |
| `visible` | bool | |
| `offset_x / y` | f32 | Fine position offset (px). It does not change the margins; a title drag accumulates here. The left and right axis titles read it in the rotated title's own frame |
| `angle_degrees` | `Option<f32>` | (axis titles only, #819) The title's angle, clockwise degrees in `-90..=90`, turned about its centre; the offsets keep the side's frame. `None` (default, omitted) keeps the side's angle: 0 on an x axis, -90 left, 90 right. Drawn on a rectangular chart's axes; another chart and the colourbar title refuse it (`TextAngleChart`) |
| `top_margin` | f32 | (chart_title only) chart-title band height; the title's line (its font's line ascent and descent, or its ink where that reaches further) is centred in it, so titles of one font and size share a baseline whatever their letters. The title helpers (`Chart::with_title`, the web `setTitle`) grow it through `layout::fit_chart_title_margin` when the title is taller than the band; a value injected directly is kept as given |

### Math in `RichText`

Any rich text (titles, axis titles, legend content, annotation texts, series
labels) can hold formulas. `RichText::from_tex(tex, color, font_size, font)`
converts text with `$…$` or `\(…\)` math spans (text style) and `$$…$$` spans
(display style) in the TeX subset of #45
(fractions, radicals, big operators with `\limits`/`\nolimits`, operator names,
`\left`/`\middle`/`\right` and `\big`…`\Bigg`, accents, `\overline`,
`\overbrace`, `\overset`, the extensible arrows, scripts, Greek, `\text`,
`\mathbf`, `\mathbb`, `\mathcal`, the spaces and the common symbols); an error
names the byte range. The result is ordinary segments, so it serializes, edits
and validates like any other text.

A formula is a tree over the flat segment list. A segment that governs a layout
carries `math_node: { id, kind }`; every segment inside a node names its direct
parent and slot in `math_parent: { id, slot }`. A node comes first and its
descendants follow it contiguously, slot by slot.

| `MathKind` | Slots | Node text |
|---|---|---|
| `Math(MathStyle)` | 0 body | U+200B; a root (math mode) starting in `Text` (default, `$…$`) or `Display` (`$$…$$`) style |
| `Frac(FracStyle)`, `Binom(FracStyle)` | 0 numerator, 1 denominator | U+200B |
| `Sqrt` | 0 radicand, 1 index | `√` |
| `Scripts` | 0 base, 1 superscript, 2 subscript | U+200B; also a text-mode root, laid out as the `superscript`/`subscript` flags |
| `BigOp(Limits)` | 0 lower, 1 upper | the operator (`∑`, `∫`, …) |
| `OpName(Limits)` | 0 name, 1 lower, 2 upper | U+200B |
| `Delim { open, close }` | 0 body | U+200B; `.` is no delimiter |
| `Middle` | none | the delimiter; a child of `Delim` |
| `Sized { level, class }` | none | the delimiter; `level` 1..4 is `\big`…`\Bigg` |
| `Accent(AccentKind)` | 0 body | the mark (`U+0302`, …) |
| `Over(OverUnder)`, `Under(OverUnder)` | 0 body, 1 label | the brace or arrow |

Ids increase within a cell (the text between line breaks and tabs) and are
unique there; nesting stops at 16. A malformed tree fails JSON parsing and is
refused by `ChartMut::set_config`, the annotation, bounded-title and radial title
validation and series registration. The layout reads the OpenType MATH table of
the bundled New Computer Modern Math, or of the face `RichText.font` names when
it has one; a formula starts in its root's style (text, or display for
`$$…$$`: display operators with limits above and below, display fractions),
and the sketch draw style keeps
math in the math face. The bounds, hit test, selection and drag of the element
follow the formula's ink. [`math_gallery.rs`](examples/math_gallery.rs) draws
every construction.

### `GridOptions`
| Field | Type | Meaning |
|---|---|---|
| `show_major_x/y` | bool | Major grid lines |
| `major_x/y_color, _width, _style` | mixed | Major line appearance (Solid / Dash / Dot, 11 presets) |
| `show_minor_x/y` | bool | Minor grid lines |
| `minor_x/y_color, _width, _style` | mixed | Minor line appearance |

### `DrawStyle`
| Variant / JSON mode | Meaning |
|---|---|
| `Precise` / omitted or `{ "mode": "precise" }` | Default scientific renderer; serialized default omits `draw_style` |
| `Sketch` / `{ "mode": "sketch", ... }` | Hand-drawn chart-wide style. Draws line, scatter and errorbar series; bars, fields, contours and vectors are skipped (query with `draw_style_supports`). Parameter metadata comes from `DrawStyle::param_specs_for_mode("sketch")` (web: `drawStyleParamSpecs("sketch")`) |
| `Milkyway` / `{ "mode": "milkyway", ... }` | Astrophotograph chart-wide style. Draws line, scatter and errorbar series; bars, fields, contours and vectors are skipped (query with `draw_style_supports`). Parameter metadata comes from `DrawStyle::param_specs_for_mode("milkyway")` (web: `drawStyleParamSpecs("milkyway")`) |
| `Constellation` / `{ "mode": "constellation", ... }` | ScatterLine-only star chart style. Parameter metadata comes from `DrawStyle::param_specs_for_mode("constellation")` (web: `drawStyleParamSpecs("constellation")`) |

### `PolarOptions` (`Config::polar`)

`polar: None` (default, key absent in JSON) is the rectangular chart. `Some`
draws the same series in polar coordinates: `bottom_x` is the angle axis and
`left_y` the radius axis, so their ticks, label styles and titles keep
working (the radius may be logarithmic; the angle axis must stay linear and
non-inverted); `top_x` and `right_y` are not drawn. `left_y.min` / `max` map
the radius between the inner and the outer ring. `bottom_x.min` / `max`
(what `Chart::set_x_range` writes) only choose which angle ticks, spokes and
labels are drawn: the angle mapping ignores them, so one turn of the angle
column is always the full circle from `zero_angle_degrees`, and `sector`
shows part of it. The plot is the largest circle inside the data
area that leaves one band of angle labels inside it (`Config::polar_geometry`).
[POLAR.md](POLAR.md) walks through a first polar chart, and
[examples/polar_plot.rs](examples/polar_plot.rs) is the runnable example.

| Field | Meaning |
|---|---|
| `zero_angle_degrees: f64` | Where the angle value 0 points, in screen degrees counter-clockwise from the right: 0 right (default), 90 up |
| `clockwise: bool` | Whether angle values grow clockwise on screen. Default `false` (counter-clockwise, the mathematical convention) |
| `angle_unit: AngleUnit` | `Degrees` (default) or `Radians`: how the angle column and `sector` are read |
| `sector: Option<[f64; 2]>` | The visible angular window in `angle_unit`, at most one turn; drawing is clipped at its edges. `None` (default) is the full circle, where an angle outside the axis range lands where `cos` / `sin` put it: nothing is wrapped, sorted or deduplicated |
| `inner_radius_fraction: f32` | The hole at the centre as a fraction of the outer radius, `0.0..=0.9`; `left_y.min` maps to this ring |
| `interpolation: PolarInterpolation` | `Chord` (default): a segment between two samples is straight on screen. `Arc { pieces }` (1–64): the segment is `pieces` chords between points interpolated linearly in (angle, radius), so a constant radius follows its ring; dashes and picking walk the same pieces |
| `radial_label_angle_degrees: Option<f64>` | The screen direction of the ray the radius axis line and its tick labels sit on. Dragging the ray turns it and stores the angle. `None` (default, key absent in JSON) is the layout's to choose ([#417](https://github.com/shim9610/figgy/issues/417)): over category bars, the renderer's fits (`fit_ranges`, a `Fitted` chart's registration, `commit_auto_fit_all`, `fit_radial_labels`) gather each row's drawn stack on the GPU and store the ray between two category slots where the fewest radius labels sit over a wedge. While it is `None` the ray is drawn at `DEFAULT_RADIAL_LABEL_ANGLE_DEGREES` (90, up). A stored angle is never moved by a fit; a document written by an earlier release stores one |
| `grid_shape: Option<GridShape>` | How the rings join: `Circle` (default, `None`, key absent in JSON) draws circles; `Polygon` joins each ring and the outer ring with chords at the categories of a categorical angle axis (the radar spider web) and needs one |
| `hide_first_radius_label: bool` | Skip the innermost radius ring's label, as on the calm circle of a wind rose; the ring and its tick still draw. Default `false`, key absent in JSON ([#259](https://github.com/shim9610/figgy/issues/259)). It still applies when `radius_labels_skipped` is 0 |
| `radius_labels_skipped: Option<u32>` | How many of the innermost drawn radius labels are skipped because their boxes would sit over the drawn bars ([#417](https://github.com/shim9610/figgy/issues/417)); the rings and ticks still draw. `None` (default, key absent in JSON) skips none and is filled by the same fit that chooses the ray, at the stored ray when there is one; a stored count is never overwritten |

**Categorical angle axis.** With `bottom_x.categories` set, the angle axis
is categorical: category `i` of `n` sits at `i / n` of the turn (or of
`sector`) from `zero_angle_degrees`, in the `clockwise` direction, so the
angle column holds the category positions `0..n`. The spokes sit at the
categories and carry `categories[i].label`; the rings sit at the radius
majors; no minor angle ticks are drawn. The radius axis stays numeric. This
is the axis radar series (`DataRenderType::Radar`) need, see
[RADAR.md](RADAR.md).

The grid draws `*_y` fields as rings at the radius ticks and `*_x` fields as
spokes at the angle ticks. The angle axis is the outer ring with its ticks
pointing outward and its labels around it; a full-circle axis draws one spoke
and one label where two ticks coincide (0 and 360). `LabelFormat::Degrees`
(`90°`) and `LabelFormat::Radians` (`π/2`, `3π/4`, `0.4π`) format the angle
labels. A radius below `left_y.min` is not drawn (a line breaks there); on a
logarithmic radius, non-positive samples are masked like on a rectangular log
axis. Everything else a series draws is clipped to the plot: past the outer
ring (a radius above `left_y.max`, as when the radius axis is zoomed in),
inside the hole and across a sector edge a primitive is cut, the way the
data-area scissor cuts a rectangular chart, so a segment whose sample lies
outside the sector is drawn up to the edge. A marker outside the sector is
neither drawn nor picked; a line's pieces stay pickable where they are
drawn. A line fill (`LineFill::ToBaseline`) fills to the ring of its
baseline; a baseline at or below `left_y.min` fills to the inner ring, which
is the centre only when `inner_radius_fraction` is 0.

Validation (`Config::validate_polar`, reported as `InvalidConfig { field:
"polar" }`): finite angles, `inner_radius_fraction` in range, a sector with
`start < end` of at most one turn, arc pieces in `1..=64`, a linear and
non-inverted angle axis (use `clockwise`), a categorical angle axis for a
`Polygon` grid, and no `overlays`. Series that have
no polar form are rejected with `InvalidSeriesConfig`: histograms, images,
error bars, stems and vectors, among others; `Arc` needs a linearly
interpolated line. Heatmaps and contours draw their cells as annular sectors
in (angle, radius) (#208); a hexagonal lattice and a field on a `Polygon`
grid are refused ([Polar plots](POLAR.md#heatmaps-and-contours)).
Streamed sources are rejected. Annotations are placed by ratio only:
reference lines, spans and data anchors report a skip (`NoValueAxis`).
Subplots carry their own `polar`, so polar and rectangular panels mix in one
document.

Dragging follows the polar frames. The radius axis ray (`"axis_left"`) turns
around the centre: with the pointer position (`Draggable::drag_from`,
`Config::nudge_from`, what the web wrapper's `onMove` sends) it follows the
pointer's angle exactly, without one (`drag_by`, keyboard nudges) a point on the outer ring
follows the drag's component across the ray; the result lands in
`radial_label_angle_degrees`. The angle axis is the outer ring, the data
boundary, so `"axis_bottom"` has no hit region and no detach (`line_offset`
is ignored). The angle tick labels (`"tick_labels_bottom"`) move along their
own spokes: the drag's radial component at the pointer (the spoke at the zero
angle without one) accumulates in `bottom_x.label_style.label_offset_y`,
outward when positive, and `label_offset_x` has no effect. The radius tick
labels (`"tick_labels_left"`) move in the ray frame:
`left_y.label_style.label_offset_x` is along the ray (outward positive),
`label_offset_y` across it (toward the label side, counter-clockwise from the
ray, positive), so they keep their place when the ray turns. The top and
right axes are not drawn and register nothing, their titles included. Chart
title, the bottom and left axis titles, legend, data area and annotations
keep the rectangular rules.

<a id="view3d-configview_3d"></a>
### `View3d` (`Config::view_3d`)

`view_3d: None` (default, key absent in JSON) is the flat chart.
`Some(View3d::default())` draws a box in the data area seen through the
camera below: `bottom_x` is x, `left_y` is y and `right_y` is z, up. A
`Heatmap` draws as a surface, a `Contour` on the floor and a
`HeatmapContour` both. [SURFACE.md](SURFACE.md) walks through a first
surface.

| Field | Default | Meaning |
|---|---|---|
| `azimuth_degrees` | -60 | The turn around z from +x towards +y, any finite value |
| `elevation_degrees` | 30 | `-90..=90` |
| `distance` | 3 | The eye distance in half-diagonals of the box, `1.2..=100`; 3 fits the box in the data area |
| `projection` | `Orthographic` | Or `Perspective`, a pinhole at `distance` |
| `box_aspect` | `None` | `Some([x, y, z])`, each `0.05..=20`; `None` is `[1, 1, 0.75]` (omitted from JSON) |

`SurfaceStyle` (`surface` on `Heatmap` and `HeatmapContour`, omitted from
JSON when `None`): `color_matrix?` (a second grid of the same shape to
colour by), `wireframe?` (`SurfaceWireframe { color, width }`, width in
logical pixels, `0..=24`), `material` (`Flat`, unlit, by default), `gloss`,
`texture_strength`, `texture_scale` and `emphasis_brightness`. On a flat
chart the style is kept and unused.

`Config::view_matrix` is the one camera matrix, `Config::project_3d` places
a box point in pixels, and `Config::orbit_view` / `Config::zoom_view` turn
and zoom the camera (a data-area drag orbits it).

Validation (`Config::validate_view_3d`, reported as `InvalidConfig { field:
"view_3d" }` where the chart is drawn): the camera in range; the three axes
linear or logarithmic and not categorical; neither polar nor ternary; no
`overlays`, no `line_offsets` members and the `Precise` draw style.
`Config::validate_view3d_series` (reported as `InvalidSeriesConfig` at
registration): a 3D chart draws heatmaps, contours, heatmap contours and
the scatter, line and scatter-line series that name a `z_column` (linear,
without an area fill), and point vectors that name a `z_column` and a `w`
([Vector fields in 3D](#vector-fields-in-3d)); a surface's fill is continuous, a floor contour has
no labels and a colour grid matches its height grid. Streamed sources are
rejected. Fits also fit `right_y` to the heights and the z columns.
Annotations are placed by ratio only. Subplots carry their own `view_3d`.

### `TernaryOptions` (`Config::ternary`)

`ternary: None` (default, key absent in JSON) is the rectangular chart.
`Some(TernaryOptions::new())` (JSON `{ "ternary": {} }`) draws an equilateral
triangle in the data area and places each sample of a `Ternary` series at
its three components weighted onto the corners, `(x·L + y·T + c·R) /
(x + y + c)`. `TernaryOptions` has no field in this release: it is the
switch, and later options join it additively.
[TERNARY.md](TERNARY.md) walks through a first ternary chart.

| Component | Column | Axis | 100 % corner |
|---|---|---|---|
| x | `x_column` | `bottom_x`, the bottom edge | bottom-left |
| y | `y_column` | `left_y`, the left edge | top |
| c | `c_column` | `right_y`, the right edge | bottom-right |

Each axis increases clockwise towards its own corner, and `top_x` is not
drawn. `Config::ternary_geometry` returns the triangle (the largest that
leaves a band for each edge's ticks, labels and title), and
`Config::ternary_title_placement` places each axis title.

Validation (`Config::validate_ternary`, reported as `InvalidConfig { field:
"ternary" }` where the chart is drawn): the three axes linear, not inverted
and not categorical, each with `min` 0 and the same positive `max`; not
polar; no `overlays`, no `line_offsets` members, the `Precise` draw style
and no subplot axis links. `Config::validate_ternary_series` (reported as
`InvalidSeriesConfig` at registration): a ternary chart draws only
`Ternary` series and a `Ternary` series needs a ternary chart; its three
columns are distinct, it draws markers, a line, a region fill or any of
them, its line is linear with no fill, and its region fill's colour and
opacity are finite and in `0..=1`. Streamed sources are rejected. Fits leave the three
axes alone. Annotations are placed by ratio only: reference lines, spans
and data anchors report a skip (`NoValueAxis`). Subplots carry their own
`ternary`.

Dragging follows the edge frames. An edge (`"axis_bottom"`, `"axis_left"`,
`"axis_right"`) moves along its outward normal by the drag's component on
it, into `line_offset`. Its tick labels move with `label_offset_x` along the
edge (from its 0 towards its 100 % corner) and `label_offset_y` along the
outward normal. Axis titles move in screen space through `offset_x` /
`offset_y`. The slanted edges and their labels hit and outline on their
drawn parts. The top axis is not drawn and registers nothing.

<a id="paralleloptions-configparallel"></a>
### `ParallelOptions` (`Config::parallel`)

`parallel: None` (default, key absent in JSON) is the rectangular chart.
`Some(ParallelOptions { axes })` (JSON `{ "parallel": { "axes": [..] } }`,
[#141](https://github.com/shim9610/figgy/issues/141)) draws a parallel
coordinates chart: one vertical axis per category of `bottom_x`, in order,
at the category's position, each with its own range
`ParallelAxis { min, max, inverted, scale, label_offset }` (`inverted`,
`scale` and `label_offset` defaulted: `false`, `Linear`, `[0, 0]`). Every
[`Parallel`](#parallel-coordinates) series draws one polyline per row across
the axes, each value placed on its axis at
`(v − min) / (max − min)` (in `log10` on a logarithmic axis, flipped when
inverted). The categorical `bottom_x` names the axes (its labels, drag and title work as
on any categorical axis); `left_y` spans the normalized band and is read, not drawn.

Each axis draws its own line, major and minor ticks and tick labels in
`left_y`'s style over its own range; the tick labels are their own element
(`Element::ParallelAxisLabel(i)`, hit id `parallel_axis_labels_{i}`),
dragged into the axis's `label_offset`.

Two look fields ([#357](https://github.com/shim9610/figgy/issues/357)),
both omitted from JSON at their defaults:
- `names_on_top` (default `false`) places the names, `bottom_x`'s labels
  (hit id `tick_labels_bottom`), above the plot. `bottom_x`'s line, ticks
  and title stay at the bottom, and the layout fit sizes the top band for
  the names.
- `label_backdrop` (default `None`) fills a box in its colour behind every
  parallel tick label. The box is the label grown by 0.15 of its font
  size (`parallel::LABEL_BACKDROP_PAD`), and it is part of the axis's
  label element, so it is hit, selected and dragged with the labels.

`default::default_parallel_config()` is the preset for a new chart:
- the names on top, and a white backdrop at 0.8;
- `left_y` over `0..1` with its title hidden, a grey line and outward major
  ticks without minors, and 14 px tick labels;
- `bottom_x` with no line and no ticks;
- no grid, and no frame.

The host then writes `parallel_mut().axes` and `bottom_x.categories`.
The preset is `LayoutState::Fitted`, so the chart made from it is created
with the top band fitted to the names, and its edits keep it fitted. `SeriesConfig::parallel` rows stay opaque
in the series ink, so the colour cycle still finds them unset; a theme's
`ParallelTheme::line_opacity` (0.5 in the family members) or the host's
alpha thins them.

Validation (`Config::validate_parallel`, reported as `InvalidConfig { field:
"parallel" }` where the chart is drawn): at least two axes, each with a
finite range whose `min` is smaller than `max` (positive when
logarithmic) and a finite `label_offset`; `bottom_x` categorical with one
category per axis; `left_y` linear over exactly `0..1`, not inverted and
not categorical; neither polar, ternary nor 3D; no `overlays` and no
`line_offsets` members; the `Precise` draw style; no subplot axis links.
`Config::validate_parallel_series` (reported as `InvalidSeriesConfig` at
registration): a parallel chart draws only `Parallel` series and a
`Parallel` series needs a parallel chart; it names one column per axis,
its `x_column` and `y_column` being its first two; its line is solid and
linear without a fill; a `color_column` needs `Config.colorbar`. Streamed
sources are rejected. The axis fits (`auto_fit_x_extent`,
`auto_fit_y_extent`, `apply_auto_fit_all`) leave the chart's own axes
alone; `Chart::auto_fit_parallel_axes` (and `auto_fit_layer_union` on a
parallel chart) fits each axis's range from the statistics of the columns
the parallel series name for it. Annotations are placed by ratio and
`bottom_x` data anchors; subplots carry their own `parallel`.

### `LayerRef` / `AnnotationLayer`

The layer fields shared by every chart family (`Config`, `RadialChart`,
`CategoricalChart`, `BoxPlotChart`, `RadarChart`).

| Field | Meaning |
|---|---|
| `active_layer: LayerRef` | The layer that receives pointer interaction: `Base` (default, omitted from JSON), `Overlay(index)`, `Annotations`, `Subplot(index)` or `SubplotOverlay(subplot, overlay)`. Decides which layer's elements the hit map registers (`HitMap::for_active_layer`); with `Annotations` the annotation items are tested on top of the chart's own hit map and on every other layer clicks pass through them (`ChartView::hit_test_active_layer`, `BoundedAnnotationFrame::route_active_layer`). Element selection (`selected`, `picked_data`) lives one level below it and a layer change clears it, the data selection excepted. An `Overlay` or `Subplot` index past its list reads and is stored as `Base`, a `SubplotOverlay` whose overlay is missing as its `Subplot`; the radial chart and the legacy documents have no overlays or subplots, so those fall back to `Base` there (`RadialChart::active_layer()` / `set_active_layer`, the setter clearing `decorations.selected` on a change; `CategoricalChart`, `BoxPlotChart` and `RadarChart` have a read-only `active_layer()`). |
| `annotations: AnnotationLayer { visible, items }` | The dedicated annotation layer: `items` in draw order, composited as an underlay below the base panel's data (spans, clipped to the base panel) and an overlay over the whole document (everything else): the overlay's raster is the size of the document area and is drawn after every panel, subplots and insets included, so an item reaching over a subplot draws over it and the pointer reaches it there (#414). Toggled, selected and edited as one unit. `visible = false` hides every item; toggling it does not re-rasterize the chart. The default (visible, no items) is omitted from JSON, and so is an empty `items`. |

Overlay elements are addressed as `DecorationId::Overlay { layer, inner }`
(`overlay_<n>:<inner id>`), see `OverlayLayer` below, and annotation items as
`DecorationId::Annotation(index)` (`annotation_<n>`), the item's position in
`items`.

#### `Annotation`

| Field | Type | Meaning |
|---|---|---|
| `id` | `String` | Free host label that survives reordering. Empty by default and omitted from JSON then |
| `visible` | `bool` | A hidden item is neither drawn nor registered in the hit map; its geometry is kept. `true` by default and omitted then |
| `kind` | `AnnotationKind` | One of the seven variants below, externally tagged (serde's default): `"kind": {"Span": {...}}` |

| `AnnotationKind` | Fields | Where and how it is drawn |
|---|---|---|
| `ReferenceLine` | `axis: AnnotationAxis`, `value: f64`, `style: AnnotationLineStyle`, `label: Option<RichText>`, `below: bool` | Overlay, or the underlay with `below` (#771; `false` is omitted from JSON). A line across the whole plot area at `value`: vertical for `X`, horizontal for `Y`. The label sits inside the plot at the line's top (`X`) or left (`Y`) end, always above the data |
| `Span` | `axis: AnnotationAxis`, `from: f64`, `to: f64`, `fill: Color` | Underlay, below the data, so a translucent fill never tints it. The band between `from` and `to`, clipped to the plot area; a band partly outside is clipped, one entirely outside is skipped |
| `Text` | `anchor: Anchor`, `text: RichText`, `box_style: Option<BoxStyle>`, `align: NoteAlign`, `angle_degrees: Option<f32>` | Overlay. `angle_degrees` (#819, clockwise, `-90..=90`, omitted when `None`) turns the block and its box about the anchor. The point of the text block (the frame when boxed) that `align` names sits at the anchor, anywhere in the panel; a block that would leave the panel is skipped. `align` (#258) is `TopLeft` by default (omitted) or `Top`, `TopRight`, `Left`, `Center`, `Right`, `BottomLeft`, `Bottom`, `BottomRight`, so a ratio anchor of `(1, 1)` with `BottomRight` puts the block in the plot's lower-right corner. `AnnotationLayer::add_corner_note(text, corner)` adds such a note at a corner or edge of the plot and returns its index; the note owns its text (for example the unit of the chart's values) and is moved, selected, hidden and edited as any text item |
| `Arrow` | `from: Anchor`, `to: Anchor`, `style: ArrowStyle`, `text: Option<RichText>` | Overlay. A shaft from `from` to `to` with a filled triangular head at `to`; the label is centred beside the shaft's midpoint, on its upper side |
| `Rect` | `from: Anchor`, `to: Anchor`, `style: ShapeStyle` | The axis-aligned rectangle between the two anchors, clipped to the plot area (or the panel with `style.area = Panel`, #799); a rectangle with nothing left inside is skipped. Overlay, or the underlay with `style.below` (#138) |
| `Ellipse` | `from: Anchor`, `to: Anchor`, `style: ShapeStyle` | The ellipse inscribed in that rectangle, drawn as `ELLIPSE_SEGMENTS` (64) chords in the raster and the vector export alike, clipped to the plot area or the panel (`style.area`) |
| `Polygon` | `vertices: Vec<Anchor>` (at least three), `style: ShapeStyle` | The closed polygon through the anchors in order, concave or not, clipped to the plot area or the panel (`style.area`) |
| `Image` | `from: Anchor`, `to: Anchor`, `image: Arc<[u8]>` (a PNG file, base64 in JSON), `area: ShapeArea`, `below: bool` | The picture stretched over the rectangle between the anchors, clipped to `area` as a shape is (`Plot`, the default, or `Panel` with the margins), drawn under the data with `below` (#925; both omitted from JSON while default); dragged, resized and picked as a `Rect`. Shown smaller than its pixels, it is drawn from a box-filtered half-size level (bilinear inside it), the same in the GPU layer and the exports. A file that does not decode draws nothing; bytes that are not a PNG file are `RuleKind::AnnotationImage`. Needs the `annotation-image` feature (#830) |
| `Table` | `TableAnnotation { axis, side: DockSide, offset: f32, positions: Vec<f64>, lines: Vec<TableLine { label, cells }>, title: Option<RichText>, style: TableStyle }` | Single-line text cells laid along `axis` outside the plot (#655, #676): an `X` table's lines are rows under (`Bottom`) or over (`Top`) the plot, each cell centred on its position, labels left of the plot; a `Y` table's lines are columns right (`Right`) or left (`Left`) of it, each cell on its position's row, labels as headers over the plot. `offset` logical pixels from the plot edge (0..4096); a cell whose position is outside the drawn span is not drawn. A fitted layout keeps room for the table; a drag moves `offset` only. Overlay |

`AnnotationAxis` is `X` (horizontal on screen) or `Y` (vertical) in every
family. Cartesian charts map them to `bottom_x` / `left_y`, the axes the data
transform draws against, with the same linear and logarithmic rules as series
(a non-positive value on a log axis has no position); on a chart of category
bars the categorical axis maps category indices. Box charts map
them by their direction: `Vertical` boxes put the category index on `X` and the
value on `Y`, `Horizontal` boxes the other way round. The category axis counts
categories, the first centred at coordinate `0`, so `-0.5..0.5` is the first
category's slot. Radial charts have no value axes at all, and neither does
a polar `Config` (`polar: Some`, radar charts included), so only `Ratio`
anchors are placed there.

`Anchor` is either `{"Data": {"x": f64, "y": f64}}`, a coordinate on the two
document axes that follows zoom and range changes, or
`{"Ratio": {"x": f32, "y": f32}}`, a fraction of the plot area, `(0, 0)` at its
top-left and `(1, 1)` at its bottom-right corner, fixed on screen. Ratio values
outside `0..1` place a text box or arrow endpoint outside the plot area but
inside the panel. On a Cartesian chart the panel is the document area
(`Config::document_area`, the union of the chart area and every subplot's),
so a text box or an arrow may sit over a sibling subplot beside the chart
area, where the overlay draws it and the pointer reaches it ([#418](https://github.com/shim9610/figgy/issues/418)); without
subplots it is the chart area. Both kinds still resolve against the chart's
own plot and axes, and reference lines, spans and shapes stay clipped to its
plot. `Anchor::converted(&space, kind)` switches between the two kinds while
keeping the screen position.

The styles are `serde(default)` with these defaults:

| Type | Fields |
|---|---|
| `AnnotationLineStyle` | `color` (dark grey), `width: f32` (1.5), `style: LineStylePreset` (`Solid`) |
| `BoxStyle` | `fill` (white, alpha 0.9), `border_color` (dark grey), `border_width` (1.0), `padding` (4.0) between border and text |
| `ArrowStyle` | `line: AnnotationLineStyle`, `head_length` (10.0), `head_width` (8.0), `head: ArrowHead` at `to` (`Filled`, omitted while default), `tail: ArrowHead` at `from` (`None`, omitted while default). `ArrowHead` is `Filled`, `Open` (two strokes), `Barbed` (notched to 60 % of its depth), `Round` (a disc `head_width` across on the end), `Flat` (a bar across the end, for inhibition) or `None` (#830); with both ends set, each takes at most half the shaft |
| `TableStyle` | `font: String` (empty: the bundled font), `font_size: f32` (12, 6..160), `color` (dark grey), `line_gap: f32` (6, 0..1024) between rows of an `X` table or columns of a `Y` table |
| `ShapeStyle` | `fill: Option<Color>` (`None`: outline only), `border: AnnotationLineStyle` (a zero width or a transparent colour draws none; dash patterns run around the corners), `below: bool` (`false`: the overlay; `true`: the underlay below the data, as a span), `area: ShapeArea` (`Plot`, the default and omitted from JSON: clipped to the plot area; `Panel`: clipped to the panel, so a shape can frame an axis label or run into the margin, #799), `pattern: Option<FillPattern>` (#830; `None`, the default, omitted from JSON: the line and dot patterns of bars, #790, drawn inside the shape over its fill, in the pattern's colour or the fill's automatic contrast, dark grey over no fill; the lines keep their places on the chart's logical pixel grid, so a dragged shape slides over them; an invalid pattern is `RuleKind::AnnotationPattern`) |

Every pixel dimension (strokes, text sizes, padding, arrow heads) scales with
`Config::scaled` like the rest of the chart, so a 2× export draws the layer at
2× with the same metrics as its 1× hit map. Values and anchors do not scale.

Validation (`AnnotationLayer::validate`, part of config validation): at most
1024 items, ids of at most 160 characters without control characters, finite
colours in `0..1`, line widths, box border widths and box padding `0..64`,
arrow heads `0..256`, texts within the rich-text limits (font size 6..160, 512
segments, eight lines). The font size limit is on paper, in the document's
own pixels: a display scale (`set_display`, `ViewOptions::with_display_scale`)
or an export scale draws a 9 px text at 2.7 px at 0.3x without refusing it
(#799). Show a smaller view through those scales; a document scaled by the
host itself (`Config::scaled`) is a drawing, not a document to register.
Non-finite values and anchors are **not** errors: the
raster skips the item, keeps it in the document and reports
`RenderWarning::AnnotationSkipped { index, reason }` with `NonFinite`,
`NoValueAxis` (a data anchor, reference line or span on a radial or
polar chart, radar charts included), `OutOfRange` (no position on its axis or outside the panel) or
`EmptyText`. Annotations never
take part in the data-area margin computation (a new text box does not shrink
the plot) and the automatic label placer never nudges them.

### `OverlayLayer` (`Config::overlays`)

An overlay layer draws the series it lists over the shared data area, scaled
by axes of its own or by the parent's. By default it follows the parent's X
axis and has a Y axis of its own on the right: a twin Y axis. Turn `link_x`
off and it has an X axis of its own on the top side too, for series recorded
on another grid or clock; turn `link_y` on and it follows the parent's left
Y axis and draws none. `overlays` is empty (key absent in JSON) by default.
A layered document is still one `Config`: the chart area, the title, the
grid, the merged legend, the colourbar and `draw_style` exist once, on the
parent, and only the fields below exist per layer. The radial chart has no
overlays, and nonresident streaming rejects a document that has any.

| Field | Type | Meaning |
|---|---|---|
| `y_axis` | `AxisOptions` | The overlay's own Y axis, drawn on the right. `min` / `max` / `scale` / `inverted` map the overlay's series to pixels; `out_margin + major_tick_length` is its band in the shared right margin, which is the widest band of the parent `right_y` and every overlay Y axis that is drawn (`Config::margins`). Defaults to the default left-axis options (labels and line visible). Unused while `link_y` is on. |
| `link_x` | `bool` | `true` (default, omitted from JSON): the overlay's series are scaled by the parent's `bottom_x`. `false`: by `x_axis`. |
| `x_axis` | `AxisOptions` | The overlay's own X axis, drawn on the top side while `link_x` is off. Its band joins the shared top margin as `y_axis`'s joins the right one. Omitted from JSON while it is the default. `AxisOptions::overlay_x(title, color)` (`helpers`) builds one. |
| `link_y` | `bool` | `false` (default, omitted from JSON): the overlay's series are scaled by `y_axis`. `true`: by the parent's `left_y`, and the overlay draws no Y axis and adds no right band. |
| `series` | `Vec<String>` | Ids of the series this layer scales, from the chart's single series list. An id may belong to at most one overlay (`Config::validate_overlays`); an id with no declaration is ignored; a series that no overlay or subplot lists belongs to the base layer. Omitted from JSON when empty. |
| `legend` | `Option<Legend>` | A legend drawn in this layer's panel. `None` (omitted) keeps the single merged legend on the parent for every layer's series. |

A linked side keeps the overlay's own axis in the document, so turning the
link off again restores it. Both own axes are validated like the parent's,
linked or not (`overlays.x_axis`, `overlays.y_axis`); either may be
logarithmic, probability, categorical or broken, and neither takes group
headers (`category_groups`). `OverlayLayer::own_x()` / `own_y()` return the
own axis or `None` where it is linked, and `Config::scaling_axes(Some(i))`
returns the X and Y axes overlay `i` scales by.

The renderer draws the document as one internal panel per layer through
`Config::expand()`. The base panel is the parent without its overlays. Each
overlay panel draws no grid, title or colourbar; its data transform reads the
axes the overlay follows, carried on hidden copies, and it draws its own axes:
`x_axis` on the top side while `link_x` is off, `y_axis` on the right unless
`link_y` is on. Every panel's margins are lifted to the group's, so
`data_area()` is the same rectangle for all of them and for the parent;
`Expansion { panels, data_area }` returns them. `Config::expand()` leaves the
document unchanged, and the panels are never serialized: the JSON holds the
parent `Config` alone. The right and top margins are group geometry: a
data-area edge drag or `fit_to_data_area` writes the group band through the
parent's `right_y.out_margin` or `top_x.out_margin` and pulls every overlay
band on that side inside it. `Config::scaled` scales the overlay axes and
legends like the parent's. The parent's own `right_y` and `top_x` stay as
written: hide their line and ticks when an overlay should have the band to
itself. Several overlay axes on one side share its band; `line_offset` moves
one off the plot edge.

`active_layer` addresses one layer for interaction (`Config::active_layer()`
applies the out-of-range fallback, `set_active_layer` stores it) and
`Config::layer_of_series(id)` answers which layer scales a series. See the
[interaction guide](INTERACTION.md#overlay-layers) for the hit map, selection
and export behaviour. `Chart::set_overlay_y_range(layer, min, max)` and
`Chart::set_overlay_x_range(layer, min, max)` set an overlay's ranges and
derive their ticks (a linked side sets the parent's), `Chart::with_overlay`
adds a twin Y axis and `Chart::with_overlay_xy` an overlay with both axes of
its own, and [examples/overlay_axes.rs](examples/overlay_axes.rs) draws twin
Y axes.

### `Subplot` (`Config::subplots`)

A subplot is one more chart drawn in the same document. `subplots` is empty
(key absent in JSON) by default. Each
subplot is a complete Cartesian chart with its own `chart_area` (in the
parent's surface coordinates), all four axes, title, grid, legend, colourbar,
style and overlay layers; nothing is shared with the parent or another
subplot unless a link says so. The document's own `Config` stays the first
chart, so a 2×2 grid is the parent plus three subplots.

**A parent that only holds subplots** ([#1062](https://github.com/shim9610/figgy/issues/1062)).
A figure can also be a document whose own chart covers the whole figure and
draws no series, with every panel a subplot (`Chart::sized(w, h)` and
`config.subplots = ...`). Such a parent draws as a bare frame: none of its
own axis lines, ticks, tick labels or axis titles, no grid and no plot
background, so nothing of it lands on the panels, and its axes, tick labels,
axis titles and data area are not hit, selected or dragged. Its chart
title (a figure title when it has text), background, legend, colourbar,
annotation layer and the subplots draw and behave as usual, and its margins
and data area do not move, so annotations anchored to its plot
(`Anchor::Ratio`, `Anchor::Data`) stay where they are. The parent is bare
while all of these hold: it has at least one subplot, no overlay layers and
no line offset members, every declared series belongs to a subplot, and no
subplot refers to it (`link_x` / `link_y` on `CellRef::Parent`, a dock on
it or an anchor in it), since then its axes carry something. Which series
draw in the parent is not part of the document, so the renderer decides
this from the series it draws with (`Config::draws_bare_frame`), on the
display of a registered chart, in `prepare` and in the PNG, SVG and PDF
exports, and the host's hit tests decide it from the same series
(`ChartView::hit_test_active_layer`). The document is never changed:
`chart_config` and a save return it as written. `create_chart_view` and
`refresh_axis`, which name no series, draw the parent as written; the next
`prepare` redraws it bare. A chart whose parent series are declared later
shows its parent's axes once they are.

A subplot's `chart_area` may lie anywhere in the document ([#205](https://github.com/shim9610/figgy/issues/205)):
beside the parent, over another panel, or inside a panel's data area, where
it is an inset, painted after that panel and before the panel's next
sibling (`layout::inset_paint_order`; `Config::insets` lists the insets
bottom to top, `Config::subplot_at` names the subplot drawn on top at a
point). `Config::set_subplot_area(index, area)` places a frame; the
subplot's plot must fit in it, and an error leaves the document unchanged.
On the base layer every subplot's frame is a selectable element
(`subplot_<i>:frame`, `Element::SubplotFrame`): a press on the subplot's
plot selects it, a drag moves the subplot by whole pixels and its handles
resize it (`Element::SubplotFrameEdge`), inside the parent chart or outside
it; a frame moved past the document's top or left edge shifts the whole
document so its coordinates stay non-negative. See the interaction guide's
["Subplots"](INTERACTION.md#subplots).

| Field | Type | Meaning |
|---|---|---|
| `config` | `Config` | The subplot's chart. Its `overlays` are overlay layers inside it (one nesting level: its own `subplots` must be empty). Its `annotations` must stay default, since the document has one annotation layer, on the parent: a subplot with annotations is refused with `RuleKind::SubplotAnnotations` (`FiggyError::InvalidConfig`). Put a note for a subplot in the parent's layer with an `Anchor::Ratio` anchor, a fraction of the parent's plot area that may lie outside `0..1`, so the item reaches any panel of the document; `Anchor::Data` reads the parent's axes only. Its `active_layer` is ignored. |
| `series` | `Vec<String>` | Ids of the series this subplot draws, from the document's single series list, including the ones its own overlays scale. An id belongs to at most one subplot and to no parent overlay (`Config::validate_subplots`); ids with no declaration are ignored. Omitted from JSON when empty. |
| `link_x` | `Option<CellRef>` | `None` (default, omitted): the X axis is the subplot's own. `Some(CellRef::Parent)` or `Some(CellRef::Subplot(j))` with `j` below this subplot's index: `bottom_x` follows the target's `bottom_x` range, scale, direction and tick spacing (`major_spacing`, `minor_count`, `log_ticks`, and the `unit` the spacing is read in). Line, label and title style stay the subplot's own. |
| `link_y` | `Option<CellRef>` | The same for `left_y`. |
| `marker` | `Option<InsetMarker>` | What this subplot magnifies, marked on the parent ([#205](https://github.com/shim9610/figgy/issues/205)). `window: Option<[[f64; 2]; 2]>` is `[[x0, x1], [y0, y1]]` in the parent's data coordinates; `None` (default, omitted) derives it from the inset (`Config::inset_window`): its `left_y` range, and on a categorical `bottom_x` the parent slots of the categories the inset names by id, cut to the inset's own window, else the inset's `bottom_x` range. `line` (an `AnnotationLineStyle`, default a thin grey line) draws the window's border and the `connectors` (default `true`) from the window's facing corners to the inset's plot. The marker is placed on every draw (`Config::emit_inset_markers`, on the document's annotation overlay above every panel, insets included; the window is projected with the axes of the panel the inset is placed in, its anchor's parent or the panel whose plot holds its frame, and clipped to that panel's plot, #414; a window finer than the parent can show is drawn ten line widths across), so raster, SVG and PDF follow a moved, resized or zoomed inset and a parent view change. Not selectable: the inset itself is. `None` (default, omitted from JSON) marks nothing |
| `text_scale` | `SubplotTextScale` | How the subplot's text follows its cell ([#292](https://github.com/shim9610/figgy/issues/292)). `Auto` (default, omitted from JSON): the subplot's text is drawn at its stored sizes times `Config::subplot_text_factor(i)`, see "Text scale" below. `Fixed`: at the stored sizes. |
| `anchor` | `Option<InsetAnchor>` | Where an inset sits in its parent's plot ([#392](https://github.com/shim9610/figgy/issues/392)): `InsetAnchor { parent: CellRef, frame }`, with `frame` the frame's edges as fractions of the parent's data area, `[[left, right], [top, bottom]]`. `Some` owns the placement: `config.chart_area` is derived from it by every call that moves the parent's plot (`Config::follow_parent_areas`), grown to the size the inset's plot needs and kept inside the parent's plot. `None` (default, omitted from JSON): the frame owns the placement. The first call that moves the parent's plot writes the anchor from the frame; a frame drag or resize and `Config::set_subplot_area` write it from the placed frame and clear it for a frame outside every plot. A host that sets an anchored inset's `chart_area` itself goes through `set_subplot_area`, or clears the anchor |
| `dock` | `Option<TrackDock>` | A track docked beside a panel's plot ([#647](https://github.com/shim9610/figgy/issues/647)): see "Docked tracks" below. `None` (default, omitted from JSON): the frame or the anchor places the subplot. |

**Docked tracks** ([#647](https://github.com/shim9610/figgy/issues/647)). A subplot with `dock: Some(TrackDock { parent, side, gap,
thickness })` is an annotation track: a strip of bars, tiles or marks
that stands beside one side of another panel's plot and shares its rows
or columns, as the side annotations of a heatmap do. `parent` is
`CellRef::Parent` or `CellRef::Subplot(j)` with `j` below the track's own
index; `side` is a `DockSide` (`Left`, `Right`, `Top`, `Bottom`); `gap` is
the logical pixels between the parent's plot (or the previous track on
that side) and the track's plot (default 0, omitted from JSON while 0);
`thickness` is the track's plot size across the side, at least
`TrackDock::MIN_THICKNESS` (8). A track shares its parent's axis along the
side, so it needs `link_y` on the parent for `Left` and `Right` and `link_x`
for `Top` and `Bottom` (`Subplot::docked(config, parent, side, thickness)`
sets both); the link copies the categories and their order, so a track's
row `r` is the parent's row `r` without a copy of either. On an axis with a
`category_order` a track draws category bars (each bar in its category's
slot), a tile matrix strip or a dendrogram (a tree whose leaf axis is
the ordered one: leaf `r` stands in slot `r`, so the host gives the order
its clustering produced and the tree one leaf per category; another leaf
count is refused with `TreeCategoryOrderLeaves`); the renderer keeps one inverse order table
per order on the GPU, which the parent and every track read, so a reorder
is one configuration edit that moves them all and uploads no column.

The dock owns the placement: the track's plot runs along the parent's
plot edge for its full length, and tracks on the same side of one panel
stack outward in subplot order. `chart_area` is derived from the parent's
data area by every call that moves the parent's plot
(`Config::follow_parent_areas`, `sync_subplot_links`), and every path that
reads a frame (`Config::subplot_frame`, `document_area`, `subplot_at`, the
draw and the exports) derives it again, so a document that was never
synced still draws its tracks in place. The parent's ticks, tick labels
and axis title on a docked side are drawn past the stack, a derived shift
that is never stored (an axis with `cross_at` keeps its place), and
`auto_layout` counts the stack in the parent's margin on that side. A
track's text is never scaled (`subplot_text_factor` is 1). On the base
layer the track's frame drags only across its side: a move changes `gap`,
the outer edge changes `thickness`, the inner edge both, and a drag along
the side or of another edge is refused; with the track's layer active a
plot-area drag or resize does the same. A track takes no `anchor`
(`SubplotDockAnchor`); a parent that is not an earlier panel
(`SubplotDockParent`), a missing link (`SubplotDockLink`), a negative or
non-finite gap or a thin track (`SubplotDockSize`), and a polar, ternary,
parallel or 3D parent or track (`SubplotDockChart`) are refused by
`Config::validate_subplots`, and a monotonic chart refuses docks
(`SubplotDockMonotonic`). A streamed series cannot be drawn by any subplot,
tracks included. There is no limit on the number of tracks. Docks need the `tracks` feature (on by default); a build without it
refuses a dock with `FeatureDisabled { feature: "tracks" }`.

A link group has one value: `Config::subplot_config(i)` resolves subplot `i`
with its linked axes copied from the root of their chain, and
`Config::sync_subplot_links(previous)` stores the linked fields equal to their
root. Given the document before an edit, it first carries an edit of any
member to the root, so writing a new range to a linked axis moves the whole
group; an edit of the root itself wins. `Renderer` runs it when a chart is
registered and inside every config, state and view-state replacement
(`register_chart`, `ChartMut::set_config`, `ChartMut::set_state`,
`ChartMut::set_view_state`), so a linked edit lands on every chart in one
`&mut self` call. `Chart::set_subplot_x_range` /
`set_subplot_y_range` and `auto_fit_subplot_{x,y}_{extent,union}` write the
root of a linked axis directly.

**Text scale** ([#292](https://github.com/shim9610/figgy/issues/292)). A subplot's `config` stores its text sizes in
logical pixels, as a chart of the parent's size would. With `text_scale:
Auto` the subplot draws them times one factor chosen from its cell: `r` is
the smaller of cell width / parent chart width and cell height / parent
chart height (the two `chart_area`s), and the factor is the cube root of `r`
held to `0.5..=1` (`expand::subplot_text_factor(r)`;
`Config::subplot_text_factor(i)` gives a subplot's). A cell as large as the
parent chart or larger draws as stored, a cell half its size at 0.79, a
quarter at 0.63 and an eighth or smaller at 0.5. The factor covers the
subplot's chart title, axis titles, tick labels, legend text and symbols,
colourbar labels and title, category labels and group headers, value labels,
and the same text of the subplot's overlay layers. It does not cover bands
and offsets (`out_margin`, `top_margin`, label and title offsets), line
widths, tick lengths, annotation text or text a series carries (contour
labels, energy-level labels). The parent chart's own text is never scaled,
so a grid made of the parent and subplots of its size draws as stored. For a
grid whose cells all follow their size, make the document's own chart the
whole figure, drawing no series, and every cell a subplot: the parent then
draws as a bare frame (see above), as `small_multiples` in
[examples/subplots.rs](examples/subplots.rs) shows.

The factor is a display parameter chosen from the layout, like the tick
plan, and is never stored: `Config::subplot_config(i)` resolves the subplot
with the scaled sizes, so drawing, `auto_layout` / `fit_layout` (which fit
the subplot's bands to the drawn text), hit regions, drags and the PNG, SVG
and PDF exports read the same sizes; `subplots[i].config` keeps the sizes it
was written with through every drag, fit and save. The factor follows the
cell when the cell or the parent chart is resized
(`Config::set_subplot_area`, a frame drag, a new `chart_area`) and is the
same at every export scale, since `Config::scaled` multiplies both areas.
`Fixed` (`Subplot::with_text_scale(SubplotTextScale::Fixed)`) keeps the
stored sizes, for a subplot whose sizes the host chose for its cell.

The renderer expands every subplot by the same rules as the parent
(`Config::expand`, after the parent's panels, `Config::panel_layers` gives
their order), each in its own area with its own data area. The document covers
the union of every chart area (`Config::document_area`): the document export
renders it, a display fits it to the surface and moves every chart with the
parent (`Config::translate_areas`, `display_config_for_surface`,
`place_document`). `Config::scaled` scales each subplot like the parent.
[INTERACTION.md](INTERACTION.md#subplots) covers selection and dragging, and
[examples/subplots.rs](examples/subplots.rs) draws two 2×2 grids with linked X
axes.

### `Legend`
| Field | Type | Meaning |
|---|---|---|
| `visible` | bool | |
| `content` | `RichText` | The whole legend as **one rich document**: `'\n'` segments break lines, symbols are inline segments (glyph char + per-segment `color` override) — breaks, symbol positions, and mid-text symbols are all explicit in the configuration. `font` / `font_size` are live at draw time |
| `corner` | `LegendCorner` | `TopLeft / TopRight / BottomLeft / BottomRight` |
| `padding` | f32 | Legend box internal padding. Corner placement uses the fixed data-area inset plus `offset_x / offset_y` |
| `offset_x, offset_y` | f32 | Screen-pixel offset from the corner placement. It does not change the margins; a legend drag accumulates here |
| `bg_color, border_color` | `Color` | Box background / border |

Symbols are **fixed-width field segments** (`field_em`): every form spans
exactly `SYMBOL_FIELD_EM` (2.0 em × font size) regardless of shape — a line
mark is a drawn rule (`rule: true`) filling the whole field, a scatter mark
is the shape glyph (`● ■ ▲ …`) centered in it, and line+scatter is
rule–glyph–rule summing to the same width. Dashed/dotted line styles are
carried by `rule_dash` on rule segments, so legend marks reflect
`LineStylePreset` as well as color and shape. A rule's bar thickness is
`rule_thickness_em` (× font size); without it a rule draws
`RULE_THICKNESS_EM` (0.09 em). `series_symbol_segments` stores the series'
stroke width there at the nominal 14 px legend (`width / 14` em, at least
0.09 em), so a 3 px series shows a 3 px sample. Auto-built entries are
`symbol + ' ' + '\t' + label`, so labels also align via the tab column.
A heatmap's mark is a swatch of the chart's colour map: six bands sampled
from `colorbar.colormap`, filling the same field (empty without a colour bar).
Composition helpers: `symbol_segments(kind, color)`,
`series_symbol_segments(cfg, colormap)`, `append_legend_entry(content, symbol, label)`.
A symbol from `series_symbol_segments` names its series
(`RichSegment.series_id`), and `update_legend_symbols_preserving_text`,
`legend_entry_of_series(content, series, id)` and
`legend_entry_series_id(content, index)` pair entries with series by that id
rather than by position; a symbol without one pairs by position.

**Legend guard (#483).** A hand-made symbol can name a series and still not
draw its mark. `legend_symbol_mismatches(content, series, colormap)` lists
each entry whose symbol names a `series_id` that no series has
(`LegendMismatch::UnknownSeries`), draws colours other than that series' mark
(`ColorDiffers`, comparing every segment's `color` and `rule_band` with
`series_symbol_segments`), or draws another mark in the same colours
(`MarkDiffers`: glyph, rule, dash, stroke thickness, field width or segment
count). Text styling of a symbol (font, size, bold) is not part of the mark,
and symbols that name no series are free-form and never checked.
`Config::legend_warnings(series)` runs it over the base legend, each
overlay's and each subplot's (overlays included) and names the legend by its
`LayerRef`. These are warnings, not errors: the legend draws as written,
`validate_series` still accepts the chart, and a host may pick another colour
on purpose. A registered chart's view reports them as
`RenderWarning::LegendSymbolMismatch` in `ChartView::render_warnings`,
re-derived whenever `prepare_registered` redraws it after a config or series
edit, and the web wrapper's `renderWarnings()` JSON carries them
(`kind: "LegendSymbolMismatch"`, `legend`, `entry`, `series_id`, `reason`).
A view of a held `Chart` (`create_chart_view`) has no series and never
reports them; such a host calls `Config::legend_warnings` itself.

### `SizeLegend` (`Config::size_legend`)

A legend for marker size (#798): a few sample markers drawn with the radius
the series `series_id`'s `point_size_map` gives their values, in its marker
shape, each with its value. The legend stores no copy of the map: every
draw, hit test and drag reads it from the series, so a series edit redraws
the legend. A missing series, or one without a size map (only an x/y or
ternary scatter carries one), draws nothing. `None` (default, omitted from
JSON) has no size legend.

| Field | Type | Meaning |
|---|---|---|
| `visible` | bool | Default `true` |
| `series_id` | `String` | The series whose `point_size_map` the legend explains |
| `title` | `RichText` | Drawn above the markers; empty (default) draws none |
| `values` | `Option<Vec<f64>>` | The values drawn, in order, as given; a value outside the map's domain draws at the size the map clamps it to. `None` (default, omitted) chooses `count` round values (1, 2, 2.5 or 5 times a power of ten) inside the domain |
| `count` | u8 | How many values the legend chooses, 2 to 5 (default 3) |
| `direction` | `SizeLegendDirection` | `Vertical` (default): one row per value, label right of the marker; `Horizontal`: markers side by side on one baseline, labels under them |
| `corner` | `LegendCorner` | The data-area corner (default `BottomRight`). With the ordinary legend shown in the same corner, the box stands right after it (below it in a top corner, above it in a bottom one) |
| `offset_x, offset_y` | f32 | The box's offset from its place; a drag accumulates here |
| `title_offset_x, title_offset_y` | f32 | The title's offset inside the box; a title drag accumulates here |
| `padding` | f32 | Space inside the box (default 8) |
| `bg_color, border_color` | `Color` | Box background and border (the legend's defaults) |
| `color` | `Option<Color>` | The markers' colour; `None` (default, omitted) takes the series' point colour |
| `label_style` | `LabelStyle` | The value labels, formatted as tick labels (default 14 px, automatic format) |

Each sample marker has the radius `PointSizeMap::radius_px` gives its value,
times the display or export scale, and the marker shaders' shape sizing
(`size_legend::MARKER_SHAPE_SCALE`, held equal to `visual_shape_radius` by a
shader consistency test), so it is the size the series draws that value at
1x and 2x, in PNG and in SVG. The legend is above the chart's own elements
on the base layer: `ChartView::hit_test_active_layer(config, series, hit_map,
position)` answers `LayerHit::SizeLegend(SizeLegendRef { subplot, part: Box | Title })`
(element ids `size_legend`, `size_legend_title`); `ChartMut::set_size_legend_selection`
draws its selection box; `Config::nudge_size_legend(target, series, measure, dx, dy)`
drags the box or the title, refused when its centre would leave the chart.
`size_legend::{emit_size_legend, size_legend_bounds, size_legend_hit,
size_legend_selection_box}` take the series as `&[SeriesConfig]`. Validation
refuses a `count` outside 2 to 5 (`SizeLegendCount`), empty or non-finite
`values` (`SizeLegendValues`) and a negative padding, non-finite offsets or
a label size that is not positive (`SizeLegendGeometry`). Each subplot is a
chart of its own and draws its own size legend, in its own corner, for the
series named in it: a `SizeLegendRef` with `subplot: Some(i)` (element ids
`subplot_<i>:size_legend`, `subplot_<i>:size_legend_title`) hits on the base
layer where the subplot takes the pointer (`Config::subplot_at`, before the
chart's own legend) and on the subplot's layer, and its drag is stored in
`subplots[i].config.size_legend`, refused when the centre would leave the
subplot's chart. A streamed series
on a chart with a size legend is refused (`StreamedSizeLegend`, rule 8). A
held `Chart`'s view (`create_chart_view`) has no series and draws the legend
once `prepare` is given them.

### `DataSelectionsConfig`

`Config.picked_data` holds `visible` and `refs`, a list of `PickedDataRef`
identities tagged by `"kind"` in JSON (`"point"`, `"histogram_bin"`,
`"matrix_cell"`, `"contour_level"`): `Point`,
`HistogramBin`, `MatrixCell`, or `ContourLevel`. Every ref has `series_id` and
optional `source_id`; its kind then carries `point_index`, `bin_index`, canonical
`x_index/y_index`, or `level_index + x_index/y_index`. Value labels
(`ValueLabel`), triangle meshes (`MeshTriangle`) and Feynman diagrams
(`FeynmanVertex`, `FeynmanPropagator`, `FeynmanLabel`) add their own kinds,
described with those series. Visual policy is
`highlight_color`, `outline_width_px`, `point_radius_extra_px`, and
`contour_width_extra_px`. A ref holds indices only, never coordinates, bar
bounds or contour segments: the highlight is drawn from the series' current
data, and a stale or out-of-range index draws nothing. JSON `null`
clears it and `{}` selects the default empty gold overlay (`visible: true`,
2 px outline, +3 px point radius, +2 px contour width).
A point's ring follows the picked scatter marker radius, including per-point
style mapping; for a line-only pick it is drawn `point_radius_extra_px` around
the snapped vertex.

`rows_look` (#1040) sets how a series draws the rows its
`highlight_rows` row set names. `{"kind": "ring"}`, the default and omitted
from JSON, rings them as a picked datum is ringed; a large selection of dense
points then fills in as one shape. `{"kind": "dim", "opacity": 0.2}` draws
the whole series at `opacity` (in `[0, 1]`, `RuleKind::RowsLookOpacity`
otherwise) and the highlighted rows again over it at full opacity, in their
own colour, size and shape (mapped ones included) and with no ring. A
series whose row set is empty fades nothing; a clicked datum keeps its ring.
Nothing is copied: the fade is a uniform and the rows are read from the row
set in place. Precise draw style only (`RuleKind::RowsLookDrawStyle`).
Markers, category bars and letter bars, boxes, violins, range bars (also
genomic and polar) and range links, ribbons, tile matrix entries, bar error
bars, histogram bins and heat map cells and mesh triangles draw their rows
again in their own style; a tile matrix's background cells and a mesh's
contour lines stay as they are (faded for contours). Polygons, trees,
parallel rows, edges, surfaces, molecules, cartoons, grid vectors, a
line's vertices and a value label keep their usual highlight over the
faded series. The SVG and PDF exports with `VectorData::Marks` refuse a
dimmed series (`FiggyError::VectorDataUnsupported`); the default image
export draws it.

A document written before 0.19 may carry `picked_points`, the former
point-only selection (`visible`, `refs` of `series_id` / `source_id` /
`point_index`, `ring_color`, `ring_width_px`, `radius_extra_px`). It is read
into `picked_data`: its refs become `point` refs after the typed ones, and
without a `picked_data` its look becomes the highlight's. Only `picked_data`
is written.

### `ColorBarOptions`
| Field | Type | Meaning |
|---|---|---|
| `visible` | bool | `false` draws nothing **and reserves no band** — the space returns to the data area. The z range and colormap still apply, so field series and colour-mapped markers and vectors still render |
| `side` | `Side` | `Left`/`Right` = vertical bar, `Top`/`Bottom` = horizontal. This alone decides the orientation |
| `thickness_px` | f32 | The strip's short dimension |
| `gap_px` | f32 | Space between the strip and that side's axis band, which lies between the gap and the data area |
| `length_frac` | f32 | Strip length as a fraction of the data area's length along that side; must be in `(0, 1]` |
| `align` | `BarAlign` | `Start` / `Center` / `End` along that side — the discrete half of the anchor |
| `offset_x`, `offset_y` | f32 | Free offset from that anchor, in screen pixels. **Margin-noncontributing**, the same contract as `Legend::offset_{x,y}` and the title / label offsets, so nudging the bar moves it without reflowing the data area. This is where a drag accumulates |
| `colormap` | `ColorMap` | `Viridis` / `Magma` / `Turbo` / `GrayScale` / `RdBu` / `Custom { stops }` |
| `nan_color` | `Color` | Colour for z the ramp cannot place: a non-finite z (NaN or an infinity), and non-positive z on a log colourbar. Fully transparent by default |
| `border_color`, `border_width` | `Color`, f32 | Strip border |
| `axis` | `AxisOptions` | **The z axis — the single source of the z range** |

`axis` is a full `AxisOptions`: `scale`
(including `Logarithmic`), `min`/`max`, `major_spacing`, `minor_count`,
`label_style` (including `LabelFormat::Power`), `tick`, and `title_option` mean
exactly what they mean on a chart axis.

Consequences:

- A `Heatmap` / `Contour` / `HeatmapContour` series, and a series with a
  `point_color_map` or a vector `color_map`, **requires** this to be `Some`:
  the z range and the colormap come from it, so the renderer rejects such a
  series without one.
- There is therefore **one z scale per chart**; several heatmaps share it.
- The band is `gap_px + thickness_px + axis.out_margin + axis.major_tick_length`
  on its own side. `fit_to_data_area` keeps the whole band: the axis
  `out_margin` beside it takes the change, and the strip itself never
  shrinks, so a colourbar does not get thinner with the window.
- Two defaults differ from a chart axis: `line_visible: false` (the strip's
  border is that edge) and `tick: Outside` (ticks sit in the label margin
  instead of over the colours).
- The band is the **outermost** part of its side's margin: from the chart edge
  inward it is the bar's label margin, its ticks, the strip, `gap_px`, and only
  then that side's axis band. Axis tick labels are drawn from the data area
  outward and cannot move, so a strip placed next to the data area would be
  drawn on top of them.
- Its ticks, labels and title follow the chart-axis rules, so a logarithmic
  colourbar gets decade ticks and 10ⁿ labels. `axis.tick` controls
  inside/outside/both, `axis.inverted` controls the min→max screen direction,
  and ticks are painted with the same `line_color` / `line_width` /
  `line_style` as its axis line.
- It is a **selectable, draggable, resizable** element like the rest of the
  chrome: hit-test id `"colorbar"`, a blue selection box, and — with the data
  area, the only two that have them — the eight resize handles. A drag lands in
  `offset_{x,y}`; a handle drives `thickness_px` or `length_frac` depending on
  the *bar's* orientation. Its details are independent foreground targets:
  `"colorbar_axis"`, `"colorbar_tick_labels"`, and `"colorbar_title"`.
  Dragging them updates `axis.line_offset`, label offsets, and title offsets
  respectively. All three follow the painted strip, so a shortened, aligned,
  moved or resized strip keeps its title and hit geometry attached.
- `ColorBarOptions::normalized_z(z) -> Option<f32>` is the one z→colour
  normalization (`color_for_z` applies it): clamped to `[0, 1]`, `None` for a
  non-finite z (NaN or an infinity), for non-positive z on a logarithmic bar,
  and for a degenerate range; those draw as `nan_color`, not as an end
  colour. `axis.inverted` is not applied: it moves where
  a value is drawn, not which colour it has.

### `BarGroups` (`Config::bar_groups`)
| Field | Type | Meaning |
|---|---|---|
| `mode` | `CategoryBarMode` | `Grouped` (side by side in series order), `Stacked` (positive and negative values stack away from zero independently) `PercentStacked` (shares of the category total, `0..=100`; negative values are rejected) or `Superimposed` (#826: every series over the whole slot from the baseline, in series order, a later series in front and winning the pick where bars overlap; value labels go outside as for grouped bars) |
| `direction` | `CategoryBarDirection` | `Vertical`: categories on `bottom_x`, values on `left_y`; `Horizontal`: categories on `left_y`, values on `bottom_x` (base panel only). On a polar chart the bars are a rose ([POLAR.md](POLAR.md#roses-polar-bars)): `Vertical` only, the categories on the angle axis and the values on the radius |
| `group_width` | f32 | Share of a category slot the bars of the slot cover, `0.1..=0.95` (default 0.7) |
| `bar_gap` | f32 | Logical pixels between grouped bars, `0..=24` (default 3) |
| `baseline` | `Option<f64>` | The value bars start from (#826): grouped and superimposed bars run from it to their values, up or down, stacks stack away from it, and the fitted range takes it in. Finite; `BarBaselinePercent` on a percent stack, `RoseBaseline` on a polar chart. `None` (default, omitted) is 0 |
| `bar_gap_fraction` | `Option<f32>` | The gap between grouped bars as a share of a bar's slot (the group width over its bars), `0..1` (`BarGapFraction`), so the bars keep their look at any plot size (#826). Replaces `bar_gap` when set; `None` (default, omitted) keeps the pixel gap |
| `across_layers` | bool | `true`: the chart's overlays count their bars into the same slots as the base layer's, so bars on the left and the right Y axis stand side by side (#770); `false` (default, omitted): each layer places its own |
| `stack_order` | `StackOrder` | The order of a `Stacked` or `PercentStacked` group's bars in each category (#671): `Series` (default, omitted) or `Ascending`, by size with the smallest magnitude nearest zero, as a sequence logo stacks its letters. The renderer orders the bars on every draw; a grouped layer ignores it |

The `CategoryBars` series of one layer (the base chart, an overlay, a
subplot) form its bar group, any number of series and of bars. A subplot reads
its own `bar_groups`; an overlay its chart's. The `BoxPlot` series of a layer
form its box group the same way (any number of series and of boxes); their mode
must be `Grouped` and `bar_gap` is the gap between boxes, and the
`RangeBars` series of a layer form its range group the same way. A layer
holds category bars, box plots or range bars, one kind.

With `across_layers` on (`Config::bar_slot`), each kind keeps slots of its
own, and a series' slot is its place among the series of its kind on the
chart's layers, in series list order, whichever layer owns it. Stacked and
percent stacked bars take one slot per layer that holds them, ordered by each
layer's first bar series, and each layer stacks only its own series. Every
bar keeps its layer's value axis. An overlay with an X axis of its own
(`link_x` off) holding bars is refused (`BarLayersOwnX`).

### `LineOffsets` (`Config::line_offsets`)

Offset spectra (a ridgeline or a waterfall of curves): line series drawn
shifted from each other so their traces separate. Upload each curve
unshifted: the shift is a display setting, like an axis range.
`None` (key absent in JSON) draws every series where its values are.

| Field | Type | Meaning |
|---|---|---|
| `series` | `Vec<String>` | The member series ids in stacking order. Member `k` is drawn shifted by `k` steps, so the first member is unshifted. Line kinds only (`Line`, `ScatterLine`, `LineScatterErrorbarX/Y/XY`), each id once, any number of members |
| `step_y` | f64 | The step along y between consecutive members, in data units; on a logarithmic Y axis in decades (a factor of `10^step_y`) |
| `step_x` | f64 | The step along x for a skewed waterfall, in the same units on `bottom_x`. Omitted from JSON at `0.0` |

The members are series of the chart's base layer or of its overlays; a
member an overlay scales moves on the axes that overlay scales by
(`Config::scaling_axes`). A subplot has its
own `line_offsets` in its `config`. `Config::line_offset_of(id)` returns a
member's shift as `[dx, dy]`. The registry rejects an unknown or duplicate
id, a member of another kind, a non-finite step, a polar chart, a member
another chart draws, a `ToSeries` fill between a member and another series,
and a streamed (nonresident) member (`FiggyError`).
`Config::scaled` keeps the steps, which are data units.

`Config::expand()` draws each member as an internal panel of its own, after
the overlay panels: the panel of the layer that scales it, with `bottom_x`
moved by `-k * step_x` and the Y axis by `-k * step_y` (decades on a log
axis), without axes, title, grid, legend or colourbar, and with only the
member's picked references. The base (or overlay) panel keeps the axes, the
grid, the legend and the annotation layer and draws no member. Lines, fills,
markers, error bars, dashes and the picked ring follow the member's panel; a
later member is drawn over an earlier one, its fill included. A member panel
is not a layer: `panel_layers()` reports its owner's layer for it,
`panel_member(index)` names the member a panel draws and
`panel_of_series(id)` the panel of a series. Each member panel costs the
textures of an overlay; a member whose textures cannot be allocated fails
with the GPU allocation error.
`Chart::auto_fit_layer_union` fits the base range from every member's
extents plus its shift. See the [interaction guide](INTERACTION.md#offset-spectra)
for picks, selection and export.

<a id="energylevels"></a>

### Energy levels (`DataRenderType::EnergyLevels`)

An energy-level (Grotrian) diagram ([#203](https://github.com/shim9610/figgy/issues/203)) is a DataLess series: its records follow the NIST Atomic Spectra Database exports and live in the chart's configuration, serialized with the document. The host parses the exports (the `nist_grotrian` example shows a std-only parser) and supplies every value, such as a multiplet's g-weighted centroid.

`default::config_for_series(&mut series)` ([#357](https://github.com/shim9610/figgy/issues/357)) returns the default config in the Grotrian frame (`AxisPreset::Grotrian`) for a chart that draws an energy-level series; the frame is chosen once, where the chart is made, and the host can apply another preset afterwards.

| Field | Type | Description |
|---|---|---|
| `levels` | `Vec<EnergyLevel>` | One row per level: `id`, the term `column` (a category id of the categorical `bottom_x`), NIST `configuration`, `term`, `j` (as written: `2`, `0,1,2`, `---`), `g`, `prefix`, `energy`, `suffix`, `uncertainty`, `reference`, a `role` (`Level`, `Centroid`, or `Component { multiplet }` naming its centroid), a rich `label` and its drag `label_offset`. A level whose column the axis does not list is not drawn in that panel |
| `limits` | `Vec<IonizationLimit>` | The `Limit` rows: `id`, `energy`, a rich `label`, `label_offset`, `uncertainty`, `reference`. Drawn as a line across the plot |
| `transitions` | `Vec<Transition>` | Only the lines the host lists: `id`, `lower` and `upper` level ids, a rich `label`, `label_offset`, a `value` mapped through `Config.colorbar` when `style.transition.color_by_value`, an `x_offset` in the slot (`-0.5..=0.5`), an arrow `color` that wins over every mapping (#357), a shaft width `width_px` in logical pixels (finite and positive; omitted inherits `style.transition.width`, #518) that the drawn shaft, its picked highlight, the pick and the SVG and PDF export follow while the head and the arrow's ends stay the series', the line's `wavelength` and its `wavelength_uncertainty` (#258: the NIST column the host chose, observed or Ritz), and the other NIST line fields (`intensity` as written, `aki`, `accuracy`, `line_type`, `tp_reference`, `line_reference`). Energies, terms, J and g are read through the two levels |
| `bands` | `Vec<LevelBand>` | The runs of levels the host shows as bands ([#205](https://github.com/shim9610/figgy/issues/205)): `id`, the `column` the band lies in, the ids of its lowest and highest levels (`first`, `last`, in either order), a rich `label` and its drag `label_offset`. A band is a light fill from its first level to its last with one label beside it; the levels inside are drawn thin (`style.band.inner_width`) and without their own labels. It picks as its first level on its fill and as a `ValueLabel` with `part: Band` on its label. No count limit |
| `style` | `EnergyLevelStyle` | `level { color, width, slot_fraction }`, `limit` (an annotation line style), `transition { color, width, head_length, head_width, direction: Emission/Absorption/None, color_by_value, label_knockout, color_by_wavelength: Option<SpectralColors { unit: Nm/Angstrom/Um, ultraviolet, infrared }> }` (#357: an arrow takes its own `color`, else its wavelength's spectral colour inside 380–750 nm and the UV or IR colour outside, else its value's, else the style's; `label_knockout` breaks every shaft where it passes under a drawn transition label's glyph ink, each glyph's tight box grown by 1.5 px; a shaft across the label's empty corners stays whole), `label_side` (`Right`, `Left`, `Above`), `picked_width_scale` (`1..=4`), `band { fill, inner_width }` (#205: the bands' fill, default a translucent navy, and the width of the levels inside a band, logical pixels in `0..=16`, default 0.8) and `wavelength_labels: Option<WavelengthLabels>` (#258, below). A document that omits `style` reads 2 px levels, a 1.5 px limit and 1.5 px arrows with 9 × 7 px heads; a series a host builds from `EnergyLevelSeries::default()` (`helpers`) starts with the Grotrian look instead, 3 px levels, a 2 px limit and 2.25 px arrows with 13 × 10 px heads (#357), and writes its style in full |
| `show` | `LevelView` | `Main` draws levels and centroids; `Components` draws levels and fine-structure components, the resolved view an inset magnifies |
| `source` | `Option<String>` | Draw another energy-level series' records (an inset's view of the main series); such a series holds none of its own |

**Wavelength labels (#258).** `style.wavelength_labels` set, every transition with a `wavelength` and no host `label` gets a drawn label, written from the value: `format: PlainNumberFormat` (fixed `decimals`, at most 17, or the automatic form, and `trim_zeros`), then ` {unit}` when the labels' own `unit: Option<String>` is set and not empty (the host's text, such as `nm`, `Å` or `nm (air)`, one line of at most 160 characters; `None`, omitted, writes the number alone), in the font, size and colour of `text: RichText` (whose characters are not drawn). The labels own their unit; to show the unit once instead, leave it unset and add a corner note (`AnnotationLayer::add_corner_note`, a `Text` item that owns its text). A host `label` wins over the formatted one. A formatted label is placed, drawn, picked (`ValueLabel` with `part: Transition`), dragged by `label_offset`, highlighted and exported as a host label is; `Transition::drawn_label` returns the label a transition draws. The label shows the given `wavelength` as formatted; no unit conversion is applied.

There is no count limit on any list. The chart needs a categorical `bottom_x` on a rectangular chart. The series is drawn over the chart's other data; a pick answers a level as a `HistogramBin`, a transition as a `Point` and a label as a `ValueLabel` with its `part`; `step_selection` walks the rows the view draws. `write_continuum` writes the continuum spans above the limits into the annotation layer; an inset's window and connectors are its subplot's `marker` ([`Subplot`](#subplot-configsubplots), #205), placed on every draw; use it rather than `Config::inset_marker`, which writes them as static annotations. An inset is a subplot inside the parent's data area, usually with `plot_background`: it is painted over the parent as one unit, it takes the pointer there on every layer, and on the base layer its frame (`subplot_<n>:frame`) is selected by a press on its plot and drags and resizes anywhere, inside the parent or out of it (#205). A streamed display refuses the series.

**Placement (#205).** The placement follows the configuration and the panel on every draw and pick. Level labels stack within the gap they are drawn in, a moved label joined to its stroke by a leader line; a column whose labels would leave the plot draws them on the other side; a level outside the plot draws no label. A run of four or more labels in one gap whose strokes lie closer than half a label apart collapses: its first and last labels stay, joined by a bracket, and the labels between are not drawn. A stack that would move one of its labels more than one and a half label heights from its own stroke is a crowd, not a cluster: its dense runs (three or more strokes closer than a label apart) collapse the same way and the rest is stacked again, until every stack keeps its labels near their strokes; a crowd without such a run collapses whole, and a bracket whose end a later collapse hid gives way to the larger one. The arrows between the same two columns (a bundle) keep one order at both ends and take the same offset from each level's centre, so they run near-parallel and never cross (#357); the ends on one level stand at least 12 px (or an arrowhead plus a margin) apart, spread evenly over a stroke too short for that, and stay on the stroke. Among the arrows that meet a level from one side of it (all above, or all below), every arrow from the left takes an end left of every arrow from the right, the vertical ones between, so no two of them cross just before the level whatever the bundles' offsets or the record order (#413); a host's `x_offset` still moves its arrow on top of that. Each wavelength label takes the first spot along its arrow, right or left, clear of strokes, level labels, other arrows and earlier labels, or the spot of least overlap.

<a id="feynman"></a>

### Feynman diagrams (`DataRenderType::Feynman`)

A Feynman diagram ([#234](https://github.com/shim9610/figgy/issues/234)) is a DataLess series whose data is the topology: which particles meet at which vertex. Every value lives in the chart's configuration and is serialized with the document; `x_column` and `y_column` stay empty and nothing is registered. A vertex position is optional: an unplaced vertex is drawn where the automatic layout puts it, and `place_feynman_vertices` writes that place into `at`. See [Feynman diagrams](FEYNMAN.md).

`default::config_for_series(&mut series)` ([#357](https://github.com/shim9610/figgy/issues/357)) returns the default config without axes, ticks, tick labels or grid (`AxisPreset::Hidden`) for a chart that draws a Feynman series; the frame is chosen once, where the chart is made, and the host can turn the axes back on with another preset.

| Field | Type | Description |
|---|---|---|
| `vertices` | `Vec<FeynmanVertex>` | `id`, `role` (`Internal`, `Incoming`, `Outgoing`: an external leg ends at an incoming or outgoing vertex), `at: Option<[f64; 2]>` in data units of `bottom_x` and `left_y`, a `marker` override (`Hidden`, `Dot`, `Blob { radius_px, fill }`, `Cross`, `CircledCross`; by default a dot at an internal vertex, none at a leg's end), a rich `label` and its drag `label_offset` |
| `propagators` | `Vec<Propagator>` | `id`, `from` and `to` vertex ids (`from == to` is a loop), a `particle` (`Plain`, `Fermion`, `AntiFermion`, `Photon`, `ChargedBoson`, `Gluon`, `Scalar`, `ChargedScalar`, `Ghost`, `Majorana`, `Graviton`, `DoubleLine`), a `bend` in degrees (`-170..=170`, `None` fans parallel lines automatically), a rich `label`, a `momentum` arrow (`label`, `side: Left/Right`, `reversed`), and `color` and `width_px` overrides |
| `style` | `FeynmanStyle` | `color`, `width`, `wave { amplitude, wavelength }`, `coil { amplitude, wavelength }`, `head_length`, `head_width`, `dot_radius`, `loop_radius`, `fan_step` (degrees, `0..=120`; a fan of many lines narrows it so its outer lines stay within 170), `picked { color, width_extra_px }` (`0..=16`, how the picked part is drawn), in logical pixels, and `label_scale` (`0.25..=4`, default `1.5`, omitted while default): the factor every vertex, propagator and momentum label is drawn, measured, picked and exported at, times its stored `RichText` size. The defaults are width `2.6`, wave `{ 7, 24 }`, coil `{ 8, 13 }`, arrowheads `12` × `9`, dots `4` and loops `24` |
| `layout` | `FeynmanLayout` | `direction`: `LeftToRight` (default) or `BottomToTop`, where the layout puts the incoming and outgoing legs |

There is no count limit. The chart is rectangular with a numeric `bottom_x`. The series is drawn over the chart's other data, and the SVG and PDF export write it as vector curves. A pick answers `FeynmanVertex`, `FeynmanPropagator` or `FeynmanLabel`; `step_selection` walks the vertices or propagators and the Feynman series; `ChartMut::drag_feynman` moves a vertex, bends a line or moves a label. A streamed display refuses the series, and so does a monotonic chart (`register_monotonic_chart` and `MonotonicChart::set_series` fail with `InvalidSeriesConfig` and `RuleKind::MonotonicFeynman`, [#468](https://github.com/shim9610/figgy/issues/468)): the drags and `place_feynman_vertices` are general chart calls.

<a id="data_config--declarative-series-schema-the-active-api"></a>

### `data_config` — declarative series schema

Series are declared via `data_config::SeriesConfig`. Its `render_type` decides what the series draws (lines, markers, error bars, bars, fields, contours, vectors and the other kinds below); colors, widths, and shapes come from the matching sub-style.

| Type | Fields | Role |
|---|---|---|
| `SeriesConfig` | `series_id, source_id?, label, x_column: ColumnId, y_column: ColumnId, z_column?, x_segment_column?, y_segment_column?, highlight_rows?, draw_order?, pixel_offset, render_type` | Full series declaration. `z_column` is the height read on `right_y` on a 3D chart ([`View3d`](#view3d-configview_3d)), kept and unused on a flat chart. `source_id` is optional host provenance for picking; `x_column / y_column` are renderer-registered ids, resident in the pool or backed by a replayable nonresident source. In the web editing flow, `legend.content` is the live label authority; ordinary series edits update recognized legend symbols only and preserve user text. `SeriesConfig.label` becomes authoritative only for an explicit `resetLegendFromSeriesLabels()` rebuild. `x_segment_column` / `y_segment_column` name the segment of each row on a [genomic axis](#axisoptions-top_x--bottom_x--left_y--right_y) (#645); `highlight_rows` names a row set (`Renderer::upsert_row_set`) drawn as the picked selection draws (#651); `draw_order` names a row set whose rows the markers draw in its order, later rows on top, with no sorted copy of the columns (#1040: a row listed twice draws twice, one not listed draws nothing and is never picked, an exact pick tie goes to the row drawn later; markers-only xy or ternary series in the Precise style, not on a 3D or parallel chart; a region selection and a vector export with data marks refuse it); `pixel_offset` draws an xy series that many logical pixels beside its data, `[x right, y down]` (#903). Each is omitted from JSON while unset |
| `DataRenderType` | enum, 26 variants | What the series draws; each variant carries exactly the sub-styles it uses. Markers, a line, error bars and stems are one variant, `Xy(XySeries { scatter, line, errors, stem })` with `ErrorBars { x, y, style }`; a fill, contours and a surface look over a matrix are `Field(FieldSeries { matrix, fill, contour, surface })`. JSON writes one key per combination, listed below |
| `ErrorRef` | `Symmetric { column }` or `Asymmetric { lower, upper }` | Errorbar column reference. Symmetric = ±σ, Asymmetric = lower/upper split |
| `DataLineStyleConfig` | `line_style, line_color, line_width, fill?, fill_color?, fill_pattern?, interpolation` | Line appearance. `fill` adds an area under the line (`ToBaseline(y)`) or between this line and another series (`ToSeries(series_id)`); `fill_color` defaults to `line_color` at a quarter of its alpha; `fill_pattern` draws a `FillPattern` over the fill (#901, omitted while unset); `interpolation` is `Linear` (default), `StepPre`, `StepPost` or `StepMid`. See [Area fill and step lines](#area-fill-and-step-lines) |
| `DataScatterStyleConfig` | `point_color, point_shape, point_size, point_style_table?, point_style_index_column?, point_style_overrides?, point_color_map?, point_size_map?, outline_color?, outline_width?, ground?` | Point appearance. The optional style map applies only to precise scatter; each table/override slot can replace color, shape, size, outline colour, outline width, ground, or any subset. See [Marker outlines](#marker-outlines). `point_color_map` colours each point by a value column through `Config.colorbar`; `point_size_map` sizes each point by a value column over an explicit domain. See [Point colour and size maps](#point-colour-and-size-maps) |
| `DataErrorBarStyleConfig` | `error_bar_color, _width, _cap_size, cap_width, error_bar_style_table?, error_bar_style_index_column?, error_bar_style_overrides?` | Errorbar appearance. The optional style map applies only to precise errorbars; each table/override slot can replace color, stem width, cap half-size, cap width, or any subset |
| `DataBarStyleConfig` | `fill_color, border_color, border_width, baseline, gap_px, width_ratio, orientation, bar_style_overrides?` | Histogram appearance. `width_ratio` controls the centred fraction of each bin; sparse overrides replace fill, outline, gap, or width for selected bin indices |
| `ScatterShape` | enum, 27 variants | Circle / Square / Triangle directions / Diamond / Cross / Plus / Pentagon / Hexagon / Octagon / Star + filled variants, and `Tick` (an upright stroke the marker's height, never filled) |
| `MatrixRef` | `columns, orientation, grid_layout` | The grid of a `Heatmap` / `Contour` / `HeatmapContour` series, a channel of an `RgbImage` or a grid vector: registered column ids in grid order. `orientation` is `ColumnsAreX` (each column is one x position holding its y values) or `ColumnsAreY`; `grid_layout` is `Edges` (the coordinate columns hold n + 1 cell boundaries), `Centers` (n cell centres) or `Hexagonal` (n centres of flat-topped hexagons, a hexbin). See [Matrix fields and contours](#matrix-fields-and-contours) and [Hexagonal grids](#hexagonal-grids-hexbins) |
| `FieldFillConfig` | `mode, shading, opacity, cell_border?, cell_gaps?, outlined_cells?` | Heatmap fill. `mode` is `Continuous` or `Bands` (one colour per interval between the contour levels); `shading` is `Flat` (one colour per cell) or `Interpolated` (bilinear across the cell corners); `opacity` multiplies the colormap alpha. The cell style (#827), each omitted from JSON while unset: `cell_border` (`CellBorder { color, width }`) a line `width` logical pixels wide centred on every cell edge (the outer edges show its inner half); `cell_gaps` (`CellGaps { after_x, after_y, width, widths_x?, widths_y? }`) a clear band `width` logical pixels wide (or entry `i` of `widths_x` / `widths_y` for the gap after `after_x[i]` / `after_y[i]`, #922; a list holds one width per index, `HeatmapCellGapWidths`) centred on the edge after each listed cell index along x and along y, taken from the two cells beside it so the cells keep their places, and a pointer in it picks nothing; `outlined_cells` (`CellOutlines { cells, color, width }`) a stroke `width` logical pixels wide inside each listed `[x, y]` cell. Indices are those a pick reports; lists are strictly increasing and may hold any number of entries; widths are `0..=64`. Only on a `Flat` heat map of `Edges` or `Centers` cells on a flat, rectangular chart (`HeatmapCellStyleLattice`); a streamed source is refused |
| `CellBorder` / `CellGaps` / `CellOutlines` | see `FieldFillConfig` | The heat map cell style (#827). Validation: `HeatmapCellStyle` |
| `ContourConfig` | `levels, line, per_level_color?, labels?` | Contour lines. `levels` is an explicit list in data units (at most 1024); `contour.set_nice_levels(&colorbar.axis, n)` writes about `n` round levels strictly inside the colourbar range (`ContourConfig::nice_levels` returns them without writing), and `contour.set_colormap_colors(&colorbar)` fills `per_level_color` from the ramp |
| `ContourLabelConfig` | `visible, font_size, color, format, significant_digits, spacing_px, anchors, bg_color?, bg_padding_px` | Inline level labels. `spacing_px` must be finite and positive; empty `anchors` means automatic placement |

**The 36 written forms of `DataRenderType`**:

Each row is a JSON key. In Rust, the nine marker, line and error-bar rows
(`Line` to `LineScatterErrorbarXY`) are `DataRenderType::Xy` with the parts
they name set (`err_x` / `err_y` / `err_style` are `ErrorBars { x, y, style }`),
and `Heatmap`, `Contour` and `HeatmapContour` are `DataRenderType::Field` with
`fill`, `contour` or both set. The other rows are Rust variants of the same
name.

| Variant | Sub-styles used | Meaning |
|---|---|---|
| `Line { line }` | line | Line only |
| `Scatter { scatter }` | scatter | Points only |
| `ScatterLine { scatter, line }` | both | Points + connecting line |
| `ScatterErrorbarX { scatter, err_x, err_style }` | scatter + errorbar | Points + X errorbars |
| `ScatterErrorbarY { scatter, err_y, err_style }` | scatter + errorbar | Points + Y errorbars |
| `ScatterErrorbarXY { scatter, err_x, err_y, err_style }` | scatter + errorbar | Points + X/Y errorbars |
| `LineScatterErrorbarX / Y / XY` | line + scatter + errorbar | The above + connecting line |
| `Histogram { bar }` | bar | Bars from host-binned `(edges, counts)`. `bar.orientation` alone decides which column is which: `Vertical` = `x_column` edges / `y_column` counts, `Horizontal` the reverse. The `edges = counts + 1` length relation is never used to guess |
| `Heatmap { matrix, fill, surface?, projection? }` | fill | Filled field only; a surface on a 3D chart (`surface` its look, see [`View3d`](#view3d-configview_3d)); `projection: "Diagonal"` turns the cells 45° ([Diagonal fields](#diagonal-fields-hi-c-contact-maps)) |
| `RgbImage { red, green, blue, range, shading, opacity }` | fill | A colour image: three matrices on one lattice, each channel mapped linearly from `range` to 0..1; no colourbar. See [Colour images](#colour-images-imshow) |
| `ChannelImage { channels, shading, opacity }` | fill | A multichannel (fluorescence) image: one grayscale matrix per channel on one lattice, each shown through its window in its colour and added; no colourbar. See [Channel images](#channel-images-fluorescence) |
| `Contour { matrix, contour }` | contour | Contour lines only; on a 3D chart's floor |
| `HeatmapContour { matrix, fill, contour, surface? }` | fill + contour | Filled field with lines over it; on a 3D chart, the surface with the lines on the floor |
| `Vector { components, style }` | vector | An arrow per sample: `components` is a (u, v) column pair aligned with the x / y anchors (`Points`) or two matrices over the coordinate columns (`Grid`); `style` is the arrow's colour, sizes, pivot, scale and optional colour map. On a 3D chart a `Points` vector also reads `w` and the series' `z_column` ([Vector fields in 3D](#vector-fields-in-3d)). See [Vector fields](#vector-fields) |
| `CategoryBars { color, style, labels, label_format, overrides?, letter? }` | category bar | One bar per category of the chart's categorical axis: the positions column `0..n` and one value per category (NaN = missing), roles by `Config::bar_groups`' direction. `style` is a `CategoryBarStyle` (material, corners, outline, texture, gloss, emphasis); `overrides` restyle single bars by category id; `labels.text` holds the value label strings `format_labels` writes, drawn at the bar ends; `labels.offsets` holds each label's drag offset. `errors` (#902, `Option<BarErrors>`) draws an error bar at the middle of each bar from its value: `BarErrors::new(ErrorRef::Symmetric { column }, style)` or `ErrorRef::Asymmetric { lower, upper }`, with a `DataErrorBarStyleConfig`; only on grouped or superimposed bars of a rectangular chart ([Categorical bars](CATEGORICAL.md#error-bars)). `letter` (#671, `sequence` feature) draws each bar as that character of the bundled bold face stretched to the bar, in its fill colour: a sequence logo is one series per letter stacked `Ascending`. On a polar chart with a categorical angle axis the bars are wedges, a rose ([POLAR.md](POLAR.md#roses-polar-bars)). See [Categorical bars](CATEGORICAL.md) |
| `BoxPlot { color, style, labels, outliers?, overrides?, violin?, points? }` | box plot | One box per category of the chart's categorical axis: `x_column` the positions column `0..n`, `y_column` the id of a record of box statistics (`BOX_PLOT_RECORD`, one row per category, NaN = missing; empty for a violin without boxes), `outliers` an optional ragged column with one group per category; the roles do not swap with the direction. `style` is a `BoxPlotStyle` (material, outline, median, whiskers and caps, notch, mean and outlier markers); `overrides` restyle single boxes (and their violins) by category id; `labels.text` holds the label strings the host writes (`format_box_plot_labels`), drawn past the top of each box; `labels.offsets` holds each label's drag offset. `violin` draws the host's density curves behind the boxes (`ViolinBody::Symmetric` or `Split`, a ragged curve and an index-aligned density column per half, `box_width` the box's share of the slot); `points` draws the raw points jittered across the slot (a raincloud). Unordered statistics are clamped, not checked. See [Box plots](BOXPLOT.md) |
| `RangeBars { color, style, start, whiskers?, color_by?, progress?, connector?, slot_width?, labels }` | range bar | One bar per row from its `start` to its end (`y_column`) at its position (`x_column`), whatever the direction: waterfalls, candlesticks, state timelines and Gantt charts. `whiskers` adds a low-to-high stroke, `color_by` colours by the series, the direction of the given ends (with a total flag column) or a state index, `progress` shades the unfinished share, `connector` joins each end to the next bar, `slot_width` sizes a slot on a numeric (time) position axis. The host supplies every value. `labels.text` holds one host string per row. See [Range bars](RANGEBARS.md) |
| `Ternary { c_column, scatter?, line?, region? }` | ternary | A sample of three components on a ternary chart (`Config.ternary`): `x_column`, `y_column` and `c_column` name the components, unnormalized; each sample is placed at its components weighted onto the triangle's corners. `scatter` draws markers (every scatter style, table, override and map), `line` a linear, unfilled line (every dash pattern), `region` (`TernaryRegionStyle { color, opacity }`) fills the closed polygons the samples outline (a NaN row separates polygons; even-odd within a series, so a polygon inside another is a hole) under every series' markers and lines; at least one is set, and each is omitted from JSON when unset. A sample with a negative or non-finite component or a sum of zero or less is not drawn and breaks the line. Streamed sources are rejected. See [Ternary plots](TERNARY.md) |
| `EnergyLevels(EnergyLevelSeries)` | energy levels | An energy-level (Grotrian) diagram ([#203](https://github.com/shim9610/figgy/issues/203)), DataLess: every value lives in the chart's configuration, `x_column` and `y_column` stay empty and nothing is registered. See [Energy levels](#energylevels) |
| `Feynman(FeynmanSeries)` | Feynman diagram | A Feynman diagram ([#234](https://github.com/shim9610/figgy/issues/234)), DataLess: the topology lives in the chart's configuration, vertex positions are optional, `x_column` and `y_column` stay empty and nothing is registered. See [Feynman diagrams](#feynman) |
| `Parallel { columns, line, color_column }` | parallel | One polyline per row across the axes of a parallel chart (`Config.parallel`): `columns` names one column per axis in order (`x_column` and `y_column` are its first two), `line` the rows' colour and width (solid, linear, unfilled), `color_column` an optional column colouring each row through `Config.colorbar`. A row with a non-finite value breaks at that axis. See [Parallel coordinates](#parallel-coordinates) |
| `Radar { color, style, labels }` | radar | A closed outline through one value per category of the polar chart's categorical angle axis: `x_column` the positions column `0..n`, `y_column` the values (NaN breaks the outline and the fill there). The closing segment joins the last category to the first. `style` is a `RadarSeriesStyle` (line width, fill colour or `fill_opacity`, vertex marker and size); the fill reaches the inner ring on a full circle; the vertex markers are scatter markers. `labels.text` holds the value label strings `format_radar_labels` writes, drawn outside each vertex along its spoke; `labels.offsets` holds each label's drag offset. Needs `Config.polar` with `Chord` interpolation, any number of radar series per layer; streamed sources are rejected. See [Radar charts](RADAR.md) |
| `Streamlines { line, arrows, color_map }` | line | Streamlines the host integrated, one after another in the series' columns with a NaN row between them, with optional arrowheads and a colour column. See [Streamlines](#streamlines) |
| `TriMesh(TriMeshSeries)` | fill + contour | A field over host-given triangles; a surface on a 3D chart. See [Triangle meshes](#triangle-meshes) |
| `MonotonicLine(MonotonicLineSeries { group, channel, line })` | line | One channel of a monotonic-x group: evenly spaced samples the host lends on every call, drawn as a line through the first, last, lowest and highest sample of each pixel column. See [MONOTONIC.md](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md) |
| `RangeLinks(RangeLinkSeries)` | range bar | Links between the ends of range bars, such as a waterfall's connectors. See [RANGEBARS.md](RANGEBARS.md) |
| `Molecule(MoleculeSeries)` | 3D | Atoms and the host's bonds as sphere and cylinder impostors in a 3D chart's box. See [MOLECULE.md](MOLECULE.md) |
| `Cartoon(CartoonSeries)` | 3D | A protein or nucleic acid cartoon built from one trace atom per residue. See [MOLECULE.md](MOLECULE.md#cartoon) |
| `Ribbon(RibbonSeries)` | ribbon | A band or arc between two intervals per row, on rectangular, polar and genomic axes; with `flow`, the nodes or links of a Sankey or chord diagram ([#649](https://github.com/shim9610/figgy/issues/649)). See [BIO.md](BIO.md#ribbons-arcs-sankey-and-chord-diagrams) |
| `Tree(TreeSeries)` | tree | A rooted tree or dendrogram from a tree column ([#646](https://github.com/shim9610/figgy/issues/646)). See [BIO.md](BIO.md#trees-and-dendrograms) |
| `TileMatrix(TileMatrixSeries)` | tile matrix | A glyph per cell of two categorical axes from a glyph table and a code column: oncoprints, clustered heatmaps, dot plots, UpSet matrices, alignments ([#648](https://github.com/shim9610/figgy/issues/648)). See [BIO.md](BIO.md#tile-matrices) |
| `Polygons(PolygonSeries)` | polygon | Filled polygons from a ragged vertex column, holes by the even-odd rule ([#650](https://github.com/shim9610/figgy/issues/650)). See [BIO.md](BIO.md#polygons-fish-and-muller-plots) |
| `Fish(FishSeries)` | polygon | Clones over time as a fish or Muller plot from a fish column ([#674](https://github.com/shim9610/figgy/issues/674)) |
| `Edges(EdgeSeries)` | network | Edges between the rows of a node scatter series, cut at its markers ([#669](https://github.com/shim9610/figgy/issues/669)). See [BIO.md](BIO.md#networks) |

For a runnable vertical/horizontal example and atomic direction changes, see
[Histogram orientation](HISTOGRAM.md).

#### Marker outlines

A marker's stroke is `outline_width` logical pixels (default 1.5), scaled by
the display and export scale like `point_size`, so a 2x export draws it twice
as wide (#822; before 0.20 it stayed 1.5 device pixels at every scale).
`outline_color` (default: the point colour) colours the stroke. A filled shape
draws no outline unless `outline_color` or `outline_width` is set; then the
outline is drawn over the fill, centred on the contour, in one fragment, so a
translucent outline does not double over the fill. `ground` fills the inside
of an open closed shape (circle, square, triangles, diamond, polygons, star)
under its stroke; plus, cross and tick have no inside. All three are optional
in the series style and in each style table row and override, and omitted from
JSON when unset. A width must be finite and at least 0
(`RuleKind::MarkerOutlineWidth`); 0 draws a filled shape without an outline.
The pick, the picked ring, the size legend and the SVG/PDF data marks read the
same stroke. A streamed series that sets any of the three fields, or draws
the tick, is refused (`RuleKind::StreamedMarkerPaint`). Box plot outliers and violin points keep their own fixed stroke,
scaled by the display and export scale.

#### Point colour and size maps

A scatter series (every `DataRenderType` that draws markers) can map two ordinary
value columns onto its points. Both fields are optional and additive: documents
without them parse and serialize byte-identically.

- `point_color_map: Option<PointColorMap { column }>` colours each point by its
  value in `column` through `Config.colorbar`, exactly as a heatmap cell is
  coloured: the colourbar owns the range, scale, ramp and `nan_color`, and the
  chart keeps one z scale. A colour-mapped series without a colourbar is
  rejected. A non-finite value, or a non-positive value
  on a logarithmic colourbar, draws in `nan_color`.
  `Chart::auto_fit_colorbar_union(pool, ids, padding)` fits the shared range
  over the column ids it is given, matrix and colour-map columns alike; the web
  `autoFitColorbar` collects every matrix, point colour-map and vector
  colour-map column of the chart itself.
- `point_size_map: Option<PointSizeMap { column, domain_min, domain_max, min_px, max_px, scale }>`
  maps `domain_min..domain_max` onto the marker radius `min_px..max_px` (logical
  pixels, the unit of `point_size`, scaled on export like it). `scale` is `Area`
  (default: the value is proportional to marker area, which is how bubble sizes
  are read) or `Radius`. Values outside the domain clamp to the ends; a non-finite
  value hides the point and removes it from picking. The domain is explicit, not
  inferred from the column: `PointSizeMap::fit_domain(min, max)` writes it from
  statistics the host already has, the way `auto_ticks` writes tick spacing, so
  appending a point never resizes the others. `PointSizeMap::radius_px(value)`
  returns the drawn radius, and picking uses the same radius.
- Precedence per channel is sparse override > value map > style table slot >
  series base. Shape still comes from the table, overrides or base, so a
  categorical shape column combines with a continuous colour column. An override
  that sets `point_size` makes a hidden point visible again.
- The value columns are index-aligned with the series' x/y columns and must cover
  every point; a shorter column is a prepare error. As with any series column,
  removing one invalidates the series. Picking
  (`ChartMut::pick`, web `pickPoint`), the picked ring, the web
  `selectionDetails` (`color_value` / `size_value`) and PNG export all follow
  the mapped colour and radius. Streamed sources are rejected;
  the maps require GPU-resident columns. Stylized draw styles (Sketch, Milkyway,
  Constellation) ignore the maps, as they ignore the style table.

An upserted value column restyles the points on the next draw.
`crates/renderer/examples/value_maps.rs` shows both maps.

<a id="vector-fields"></a>

#### Vector fields

`DataRenderType::Vector(VectorSeries { components, style })` draws one arrow per sample.
`components` names where the (u, v) components come from; the series'
`x_column` / `y_column` stay the anchors, as for every other render type:

- `VectorComponents::Points { u, v, w }`: value columns index-aligned with the
  anchors, one arrow per index. The count is the shortest of the four columns
  (five with a colour column). `w: Option<ColumnId>` is the z component, read
  on a 3D chart only together with the anchor height `SeriesConfig.z_column`
  (see [Vector fields in 3D](#vector-fields-in-3d)); on a flat chart both are
  kept and unused, and `w` is omitted from JSON when `None`.
- `VectorComponents::Grid { u, v }`: two `MatrixRef`s declared exactly like a
  heatmap's matrix over the series' coordinate columns, with the same
  `orientation` and `grid_layout` (a mismatch is rejected). Under `Centers` the
  arrow sits on the coordinate, under `Edges` on the cell centre (the data-space
  midpoint of two edges, which on a logarithmic axis is not the screen
  midpoint). The drawn extent is the smallest the grids agree on, reported as
  truncated like a short heatmap matrix. A vector grid can share its coordinate
  columns with a heatmap or contour on the same grid; a sparser quiver over a
  fine field uses coarser coordinate columns of its own.

`VectorStyle` is the arrow:

- `color`, `width_px` (shaft), `head_length_px`, `head_width_px`: logical
  pixels, scaled on export like `point_size`. A short arrow scales its head down
  to its own length rather than growing a head longer than the shaft.
- `scale`: `VectorScale::Pixels { px_per_unit }` draws `px_per_unit * |(u, v)|`
  pixels, the direction following the axes' pixel-per-unit ratio (so a (1, 1)
  vector leans with the aspect of the data area). `VectorScale::Data { factor }`
  puts the tip at `anchor + factor * (u, v)` in data space, through the axis
  transform: the arrow follows an inverted or logarithmic axis, and its tips
  join the auto-fit extent. The scale must be finite and non-zero;
  `VectorStyle::fit_scale(u_bounds, v_bounds, target_px_or_units)` writes it
  from statistics the host already has, the way `PointSizeMap::fit_domain`
  writes a domain, so appending a sample never rescales the others.
- `auto_scale` (#357): whether the next fit writes a `Pixels` scale so the
  longest vector draws about as long as the spacing between arrows,
  `VectorStyle::auto_scale_target_px` (`sqrt(data area / arrows)` times
  0.9, at least the head length). The fit runs once: `Renderer::register_chart`
  on a new chart (`LayoutState::Fitted`), `Renderer::fit_ranges`, and
  `Renderer::commit_auto_fit_all` (the browser `autoFitAll`) run
  `Renderer::fit_vector_scales`, which stores the result in `scale` and
  turns `auto_scale` off, so the stored scale stays through later fits. A
  field of zero vectors keeps the flag. The arrows always draw at the
  stored `scale`. The series constructors turn it on; `fit_scale`,
  `fit_scale_3d` and the `vector_scale` builder, explicit scales, turn it
  off. Omitted from JSON while `false`, which a document without it reads.
- `pivot`: `Tail` (default, the anchor is the tail), `Middle` or `Tip`.
- `min_length_px`: an arrow shorter than this (after scaling) is not drawn;
  a zero vector, a non-finite component or a non-finite anchor draws nothing.
- `color_map: Option<VectorColorMap>`: `Column(id)` for the points form, `Grid(MatrixRef)`
  for the grid form (the form must match). The value colours the arrow through
  `Config.colorbar`, exactly as a heatmap cell or a `point_color_map` marker is
  coloured; a colour-mapped vector without a colourbar is rejected.

Interaction follows the form. A point vector is picked at its anchor like a
marker, with half the wider of head and shaft as its radius; the picked ring,
the web `stepSelection` and `selectionDetails` (`u`, `v`, `color_value`) and
PNG export follow. A grid vector is picked and highlighted by cell on its `u` grid, like a
heatmap cell. Auto fit (`begin_series_fit_extent`, the web extent requests)
covers the anchors, plus the tips of a data-scaled point vector; a grid's
data-scaled tips are not part of the fit. Streamed sources are rejected; the
components require GPU-resident columns. Stylized draw styles (Sketch,
Milkyway, Constellation) draw no vectors (`draw_style_supports` returns
`false`). The legend symbol is a rule with an arrowhead in the series colour.

An upserted component column moves the arrows on the next draw.
`crates/renderer/examples/vector_field.rs` shows both forms.

<a id="vector-fields-in-3d"></a>

##### Vector fields in 3D

On a 3D chart (`Config.view_3d`, [SURFACE.md](SURFACE.md)) a point vector
draws one arrow per row from `(x, y, z)` along `(u, v, w)` (#211). It names
its anchor height in `SeriesConfig.z_column` (read on `right_y`) and its z
component in `w`; a missing one is rejected with its own error. The grid form
is rejected on a 3D chart ("a grid vector draws flat"), and a host uploads a
3D lattice as point columns. The count is the shortest of x, y, z, u, v, w
and the colour column.

- The glyph is the flat one: camera-facing, with its widths and head in
  logical pixels, at the depth of the front of a tube of half its head width,
  depth tested against surfaces, 3D marks and other arrows.
- `Data { factor }` puts the tip at `anchor + factor · (u, v, w)` in each
  axis's data units, through the camera, so the arrow is foreshortened. An
  arrow whose anchor or tip leaves the box is not drawn.
- `Pixels { px_per_unit }` is the length in the screen plane at the anchor:
  an arrow lying in that plane is `px_per_unit · |(u, v, w)|` logical pixels
  long, and others are foreshortened.
- The pivot shifts along the projected axis, exact under the orthographic
  camera and a sub-pixel approximation under perspective.
- `VectorStyle::fit_scale_3d(u_bounds, v_bounds, w_bounds, target)` writes the
  scale so the longest vector the bounds allow, `hypot(max |u|, max |v|,
  max |w|)`, is `target` long. Colouring by speed takes a magnitude column the
  host uploads.
- The z fit adds `[z_min + f·w_min, z_max + f·w_max]` for a `Data` arrow,
  from column statistics.
- Pick, the anchor ring, `step_selection` and `selectionDetails` (adding
  `z` and `w`) work as for a 3D marker. Streamed sources are rejected.

<a id="streamlines"></a>

#### Streamlines

`DataRenderType::Streamlines(StreamlineSeries { line, arrows, color_map })` draws the
streamlines of a flow, electric or magnetic field. The host integrates the
field into paths. The series' `x_column` / `y_column` hold every streamline
one after another, with a NaN row between two streamlines; the line breaks
at the NaN as in any line series.

- `line: DataLineStyleConfig` is the drawn line: its colour, width and dash
  pattern apply, `interpolation` must be `Linear` and `fill` `None`.
- `arrows: Option<StreamlineArrows>` puts the vector glyph's head every
  `spacing_px` along the drawn path, measured as one screen arc over the
  whole series; the first head sits half a spacing from the first point.
  Each head points along the path's tangent and is centred on its position,
  `head_length_px` long and `head_width_px` wide. All three are logical
  pixels and scale on export; `spacing_px` must be positive and at least
  `head_length_px`. The heads belong to the drawn line, like its dash
  phase: a pan or zoom moves them along the path at the same pixel spacing,
  and a NaN gap holds none. Heads are drawn under the line.
- `color_map: Option<PointColorMap>` colours the line and its heads by a
  host column (a speed, say), index-aligned with the coordinates, through
  `Config.colorbar`, which owns the range, scale, colormap and `nan_color`;
  a series with a colour map and no colourbar is rejected. Along a segment
  the colour follows the value interpolated linearly between its two
  samples; a head takes the value at its position.

Head positions and directions are computed in data coordinates: on linear
axes a head sits exactly on the drawn segment, and on a logarithmic axis it
is within one pixel of the screen chord. Picking uses the same positions.
The line and its heads pick and select as a line series does: a click on a
head returns the nearer end of the segment it sits on, and `step_selection`
steps through the vertices, the NaN separator rows included. Streamlines
draw in the `Precise` style only; polar charts and streamed sources are
rejected with an error. The legend symbol is an arrow in the line colour
when the series has heads, otherwise a line.

#### Area fill and step lines

Every render type that draws a line (`Line`, `ScatterLine` and the
`LineScatterErrorbar*` variants) reads three optional line settings. All of
them are omitted from JSON at their defaults, so existing documents parse and
serialize unchanged.

- `fill: Option<LineFill>` paints the area between the line and a reference.
  `LineFill::ToBaseline(y)` fills to a constant data value (`0.0` is the usual
  area chart); `LineFill::ToSeries(series_id)` fills between this line and the
  referenced series' line, index-aligned the way an errorbar reads its extra
  columns. Fill between requires both series to share the **same x column**;
  a different x column, an unknown series or a self reference is an explicit
  `InvalidSeriesConfig` error. The referenced
  series' own interpolation is not consulted: the fill follows this line's.
- `fill_color: Option<Color>` is the fill's colour. `None` derives it from
  `line_color` with the alpha multiplied by
  `DataLineStyleConfig::DEFAULT_FILL_ALPHA` (0.25);
  `effective_fill_color()` returns the value actually painted.
- `interpolation: LineInterpolation` connects consecutive samples with
  straight segments (`Linear`), or with axis-aligned step pieces: `StepPre`
  rises at `x[i]` to `y[i + 1]` and runs to `x[i + 1]`; `StepPost` runs at
  `y[i]` to `x[i + 1]` and rises there; `StepMid` runs, rises at the
  **data-space** midpoint of the two x values (not the pixel midpoint, which
  differs on a logarithmic axis) and runs again. Dashes and picking follow
  the stepped path, so a dashed step
  line keeps its pattern around every corner and a pick on a riser resolves to
  the nearer of the two source indices by position along the path.

Draw order inside a panel is "every series' fill, then every series' body,
then every picked highlight", each in the order of the series list, never
re-sorted. Another series' fill therefore never covers this series'
line, and fills composite over each other in declaration order. The fill is a
property of the line and part of its drawn ink: a pointer inside a painted
fill hits the series, as a pointer on its line does, and `ChartMut::pick` /
`ChartMut::pick_data` (web `pickPoint` / `pickData`) answer the nearest of
the line's samples. The selection overlay keeps working on the line's
samples, and selecting the series selects its fill. The legend mark of a filled series carries a band of
the fill colour under its rule, inside the same fixed-width symbol field.

Constraints:

- Fills assume an x-monotonic series. Where x doubles back, the trapezoids
  overlap and a translucent fill blends twice.
- Both forms need GPU-resident columns. A streamed (nonresident) series with a
  fill or a step mode is rejected with an explicit error, which
  `inspect_streaming_capability` also reports.
- A gap in the line (a non-finite sample, or a nonpositive sample on a
  logarithmic axis) breaks the fill exactly where it breaks the line.
- On a logarithmic y axis a baseline at or below zero has no position. It is
  clamped to the axis minimum instead of masking the whole area — an explicit
  exception to the rule that nonpositive values on a logarithmic axis are
  omitted.
- A fill is drawn whenever the draw style draws its line (Constellation draws
  only `ScatterLine` series), always with the precise geometry; a sketch,
  milkyway or constellation line keeps its own stroke on top.

[examples/area_step.rs](examples/area_step.rs) draws a forecast with bands
filled between series, a step line filled to a baseline and the three step
modes.

#### Stems

A series with markers draws stems when its `XySeries` names a `stem`
(#206): one stroke per point from a baseline to the point, under its error
bars, its line and its markers. This is a stem plot (an impulse response
`h[n]`) or, along x, a lollipop chart. `stem` is omitted from JSON when
`None`.

| Field | Type | Meaning |
| --- | --- | --- |
| `baseline` | `f64` | Where every stem starts, in data units of the value axis (y for `Vertical`, x for `Horizontal`). Finite. |
| `direction` | `CategoryBarDirection` | `Vertical` (default, omitted): stems along y. `Horizontal`: stems along x. `x_column` stays x and `y_column` stays y either way. |
| `color` | `Color` | The stroke colour. A zero alpha draws and picks nothing. |
| `width` | `f32` | The stroke width in logical pixels, finite and at least 0. It scales with the export. |
| `line_style` | `LineStylePreset` | The dash (`Solid`, the default, omitted). Every stem's dash starts at its baseline. |

- A stem is drawn exactly where its marker's sample is valid: a NaN
  coordinate draws none, and so does a value at or below zero on a
  logarithmic value axis. A stem whose value equals the baseline has no
  length; its marker still draws.
- On a logarithmic value axis a baseline at or below zero has no position,
  so it is drawn at the axis minimum, as an area fill's baseline is.
- A stem picks as its point (`PickedData::Point`): its body, its baseline
  end and its marker. A dash gap does not pick. The marker wins a tie, and
  so does an error bar. Selection, `step_selection` and the picked ring are
  the point's.
- The baseline joins the value axis' auto-fit, like a histogram's baseline.
  A line offset member's stems and baseline shift with the member.
- The renderer draws no line along the baseline. Draw one with an existing
  part: an `AnnotationKind::ReferenceLine` at the baseline (selectable and
  draggable), or the axis' `cross_at`.
- The legend symbol is the marker glyph, as for a series with error bars.
- Sketch wobbles a stem like an error bar's stem, Milkyway draws it as a
  jet, and Constellation drops a stem series, as it drops an error-bar
  series.
- Refused: stems without markers, polar charts ("stems are not drawn on
  polar axes"), 3D charts ("stems draw flat: not on a 3D chart") and
  streamed sources (`RuleKind::StreamedStem`).
- Cost: every row draws a stem, and the pick scans every row, as for error
  bars. 1,000,001 rows take about 1.2 s to draw and 4.7 s to pick the last
  row on lavapipe (a CPU rasterizer). Every row is drawn, so the host budgets
  the row count.

#### Histogram bars

Histogram width is resolved in two stages: `width_ratio` keeps a centred
`0..=1` fraction of the bin, then `gap_px` removes a fixed screen-space amount.
The gap is capped to leave at least one pixel for wider positive-width bars.
Bins whose original projected width is below one pixel are drawn as an envelope:
each overlapping pixel column takes the maximum bin value and is filled to
zero (clipped to the visible axis range). Horizontal histograms use pixel rows.
The winning bin supplies the stroke colour for the entire area when its stroke
has positive width and alpha; otherwise it supplies the fill colour. Equal maxima use the first
bin. Gap and positive width ratios do not cut holes in this envelope;
`width_ratio = 0` still hides the bin.
`border_width = 0` disables the outline; otherwise `border_color` and
`border_width` control it. `bar_style_overrides` is a sparse declaration-order
list keyed by `index`; each record may independently replace `fill_color`,
`border_color`, `border_width`, `gap_px`, or `width_ratio`. Baseline and
orientation stay series-wide. The drawn bar, its pick region and its
selection outline are the same rectangle. The edge and value columns hold one
row per bin, so they are resident: a streamed source is refused with
`RuleKind::StreamedHistogram` (#284).

#### Matrix fields and contours

The three matrix forms declare their grid as `MatrixRef { columns,
orientation, grid_layout }`: the ids of registered columns, in grid order. A
`Heatmap` may also use nonresident (streamed) columns, whose registered
sources are replayed in bounded ranges.
`grid_layout` says whether the coordinate
columns are cell `Edges` (n + 1), `Centers` (n) or the centres of a
`Hexagonal` lattice (n, [below](#hexagonal-grids-hexbins)); it is never
inferred from the lengths. A declaration that does not line up with the data
is **not an error** — the smallest common extent is drawn and the truncation
is reported.

<a id="hexagonal-grids-hexbins"></a>

#### Hexagonal grids (hexbins)

`GridLayout::Hexagonal` ([#134](https://github.com/shim9610/figgy/issues/134))
draws a `Heatmap` as `n` columns by `m` rows of flat-topped hexagons: the cell
of column `c`, row `r` is centred at `(x[c], y[r] + (c mod 2) · py / 2)`, the
odd columns raised by half the row pitch `py = y[1] − y[0]`. The host bins
its samples and registers the counts as the
grid's constituent columns, one per lattice column under `ColumnsAreX` (per
row under `ColumnsAreY`), exactly as a `Centers` heatmap. The hexagons are
regular when the column pitch `px = x[1] − x[0]` is `√3 / 2` of the row
pitch and stretched otherwise, whatever the axes' scales. A hexagon is the
Voronoi cell of its centre in the lattice's own metric, the regular hexagon
scaled to the two pitches, as hexbin binning measures it (#259); on a regular
lattice that is the data metric. The painted cell, the cell pick and the
selection outline agree on the nearest centre, and a border cell is a whole hexagon with nothing
painted past the lattice. The auto-fit covers every hexagon whole: a sixth of
the column pitch past the centres' half-pitch bounds on each side, and half a
row pitch past the raised columns' end.

Both coordinate columns must be uniform (at least two finite values, every
step equal to the first within 1e-6 relative). Since 0.20 the renderer checks
this on the GPU when it prepares the grid, and again after either column is
replaced, not in every column upload (#692): a lattice that is not uniform
registers, draws and picks nothing, and the frames that prepare it report
`RenderWarning::HexagonalCoordinatesNotUniform` (`series_id`, `role`,
`column`) once the check has been read back. The other rules
(`Config::validate_hexagonal_series`, at registration): the series is a `Heatmap` shaded `Flat` (a `Contour`, a `HeatmapContour`, an
`Interpolated` fill and a grid vector read a rectangular lattice), the x and
y axes are linear, the chart is flat (no `view_3d`), and the columns are
resident (streamed sources are rejected). Hover, click, `step_selection`
and the picked outline are the heatmap's; `selectionDetails()` reports the
raised centre of an odd column.

<a id="diagonal-fields-hi-c-contact-maps"></a>

#### Diagonal fields (Hi-C contact maps)

`FieldSeries::projection` ([#663](https://github.com/shim9610/figgy/issues/663))
is `FieldProjection::Grid` by default: each cell covers its x cell by its y
cell. `FieldProjection::Diagonal` reads a matrix whose x and y coordinates are
positions on one axis, such as the bins of a chromosome region in a Hi-C
contact map, and draws its upper triangle turned 45°: cell `(i, j)` is the
diamond whose corners are the cell's corners `(a, b)` drawn at
`((a + b) / 2, b − a)`, so its centre is at `((x_i + y_j) / 2, y_j − x_i)`.
The chart's x axis is the position and its y axis the distance between the
two positions; the diagonal lies along x and cells with a negative distance
(the mirror half) are not drawn. Genome tracks docked below the plot
(docked tracks, `Subplot::dock`) share its x axis.

The host uploads the matrix as it is, one column per bin under
`ColumnsAreX`, with `Edges` or `Centers` coordinates; the renderer maps each
pixel back to its cell, so nothing is resampled or copied. The fill (flat or
interpolated shading, continuous or bands), the cell pick, the picked outline
(the diamond's four edges) and `step_selection` read the same back-mapped
cell, and the pick reports the matrix indices `(x_index, y_index)`;
`selectionDetails()` on a web page reports the two bins' coordinates `x_i`
and `y_j` as `x` and `y`, not the drawn point.
`step_selection` walks every cell of the matrix as for a grid heatmap,
including the mirror half, whose highlight is not drawn. The auto-fit covers
the diamonds: x from `(x_min + y_min) / 2` to `(x_max + y_max) / 2`, y from 0
to `y_max − x_min`. A distance range below the full span crops the triangle at
the plot's edge, as browsers do.

The rules: a `Heatmap` only (`RuleKind::DiagonalContours` for contour lines),
a rectangular lattice (`DiagonalHexagonalGrid`), linear and unbroken x and y
axes without categories (`DiagonalAxes`), a flat rectangular chart
(`DiagonalChart` on a 3D or polar chart), and resident columns
(`StreamedDiagonal`). The JSON key is `"projection": "Diagonal"` on a
`Heatmap`; it is omitted while `Grid`. See the example `hic_contact_map`.

<a id="colour-images-imshow"></a>

#### Colour images (imshow)

`DataRenderType::RgbImage(RgbImageSeries { red, green, blue, range, shading, opacity })`
([#139](https://github.com/shim9610/figgy/issues/139)) draws three matrices
as one colour image: `red`, `green` and `blue` are `MatrixRef`s on one
lattice (the series' coordinate columns; the three share their column count,
orientation and grid layout: `Edges`, `Centers` or, shaded `Flat`, a
`Hexagonal` lattice under the [hexbin rules](#hexagonal-grids-hexbins)), and a cell's colour is
its three channel values mapped linearly from `range` to 0..1 and clamped
(`[0, 1]` by default, `[0, 255]` for bytes), at `opacity`. The host supplies
the channels as it supplies any grid and applies any histogram
equalization, gamma or false colour itself. No colourbar is read or required: the colours are the data.
`Flat` paints each cell its colour, `Interpolated` blends each channel
bilinearly between the sample points; a cell with a non-finite value in any
channel is unpainted and not picked. Hover, click, `step_selection` and the
picked outline are the heatmap's cell interactions; a picked cell's
`selectionDetails()` reports `red`, `green` and `blue`. The drawn extent
is the smallest of the three channels', reported through
`series_draw_info` as a heatmap's.

The rules (`Config::validate_rgb_image_series`, at registration): the three
channels have the same number of columns, orientation and grid layout,
`range` is finite with a smaller low end,
`opacity` is `0..=1`, the chart is flat (no `view_3d`) and rectangular
("images are not drawn on polar axes"), and the columns are resident
(streamed sources are rejected).

<a id="channel-images-fluorescence"></a>

#### Channel images (fluorescence)

`DataRenderType::ChannelImage(ChannelImageSeries { channels, shading, opacity })`
([#662](https://github.com/shim9610/figgy/issues/662)) draws a multichannel
microscope image: one grayscale matrix per channel (a nuclear stain, a
membrane marker, a probe), each shown in its own colour and added, as an
image viewer does. Each `ImageChannel { name, matrix, color, window, gamma,
visible }` is a `MatrixRef` on the series' lattice (every channel shares its
column count, orientation and grid layout, as an `RgbImage`'s do). At each
pixel a visible channel adds
`color · clamp((v − window[0]) / (window[1] − window[0]), 0, 1)^gamma`; the
sum is clamped to 1 and drawn at `opacity`. A non-finite value adds
nothing; a pixel where no visible channel has a value is unpainted and not
picked. `Flat` and `Interpolated` shading are an `RgbImage`'s. `gamma`
defaults to 1 and `visible` to true; a hidden channel keeps its matrix and
settings. `name` is the channel's legend label: the image itself has no
legend mark, and a host lists each channel with a swatch of its colour
(`symbol_segments` with `append_legend_entry`).

There is no channel count limit (rule 10): the channels' column tables are
one grid table and their windows, colours and gammas one channel table of
32 bytes a channel (the field bindings' `levels` and `level_colors`).
Editing a channel's colour, window, gamma or visibility rewrites that small
table; the matrices are never copied or uploaded again. The draw cost grows
with the number of visible channels per pixel and is not capped. Pool
memory is the matrices' own: a 2,048² image of five f32 channels is 80 MiB.

Hover, click, `step_selection` and the picked outline are the heatmap's
cell interactions; a picked cell's `selectionDetails()` reports every
channel's value, hidden ones too, in channel order as `channels`. The drawn
extent is the smallest of the visible channels'.

The rules (`Config::validate_rgb_image_series`, at registration): at least
one channel (`ImageNoChannels`), the channels' lattices match
(`ImageChannelColumns`, `ImageChannelLattice`), every window is finite with a
smaller low end (`ImageChannelWindow`), every gamma finite and positive
(`ImageChannelGamma`), `opacity` is `0..=1`, the chart is flat and
rectangular, and the columns are resident (streamed sources are rejected
with `StreamedImage`).

<!-- contour-contract: scope=config-en max-levels=1024 -->
`ContourConfig.levels` is always an explicit list in data units; there is no
"auto" variant. Its accepted length is `0..=1024`; 1025 or more is an error, and no
level is silently truncated. Every level that crosses a cell is drawn there, in
declaration order, up to all 1024. `per_level_color:
None` means every level uses `line.line_color`;
colours are not derived from the colormap. The lines are the level set of the
field's own bilinear interpolation, so a band boundary and the line over it
coincide. The distance that sets the stroke is measured within each cell,
along the field's gradient, not as the shortest distance to the whole contour.

Non-finite levels have explicit uploaded-f32 semantics. Contour lines exclude
NaN and both infinities. For `FillMode::Bands`, the numerator counts every
`-Infinity` plus each finite level less than or equal to z, while the denominator
keeps the full declared level count:
`t=(negative_infinity_count + finite_le_z + 0.5)/(declared_level_count + 1)`.
NaN and `+Infinity` therefore affect only the denominator.

`ContourLabelConfig.anchors` is an **override**. Empty is the normal case: the labels
are placed automatically, from a lattice of seeds `spacing_px` apart over the data
area, each projected onto its level's isoline. A projected seed is kept only if the
level is actually crossed inside the cell it lands in (the cell's corner range
contains the level, the same condition under which the stroke draws there), so a
shallow extremum that merely comes close to a level is never labelled. Normal
selection targets
`spacing_px` separation, but the per-level fallback may keep a closer candidate
rather than omit a level. `spacing_px` must always be finite and greater than zero,
including for hidden labels and explicit overrides. Automatic and explicit
placement share a 1024-label capacity. An explicit list longer than
`MAX_CONTOUR_LABEL_ANCHORS` (1024) is rejected with `InvalidSeriesConfig`
("contour label anchors exceed the supported maximum of 1024"), rather than cut.
Explicit anchors whose `level_index` is invalid are discarded, and the rest are
used in input order. If that resolved list is empty, automatic placement runs;
otherwise the resolved list overrides it. Only automatic placement multiplies spacing by
the frame or export scale, and that product must be finite too. The label atlas
must fit the adapter's texture-size limit. Invalid spacing, an overflowing
product or an oversized atlas fails without changing the renderer: the previous
chart keeps drawing. An anchor is data
coordinates plus a data-space tangent, so a zoom or pan only re-projects it.
`ContourLabelConfig.color` owns the text colour independently of the line and
`per_level_color`; changing a ramp never recolours the typography. Decimal text
uses the contour-level interval (falling back to the colourbar interval), never
an x-axis interval, and `significant_digits` remains effective without allowing
adjacent levels to collapse to one string. The contour line is not drawn inside
a label's rectangle, and `bg_padding_px` widens that gap whether `bg_color` is
opaque or absent. A `bg_color` box is antialiased at any rotation, like the
glyphs inside it. `ContourLabelConfig::default()` puts its black text on a
translucent white plate (`bg_color` white at 0.75, #357), so it reads on
either end of a map; a document without `bg_color` reads `None`. A theme
writes the plate from `FieldTheme::contour_label_background`, and a field or
mesh without a fill takes `FieldTheme::unfilled_contour_color` and
`unfilled_contour_label_color` where the theme sets them.

<a id="triangle-meshes"></a>

#### Triangle meshes

`DataRenderType::TriMesh(TriMeshSeries { triangles, values, fill, contour,
surface })` ([#210](https://github.com/shim9610/figgy/issues/210)) draws a
field over triangles the host gives: the mesh of a finite element or finite
volume solver, or scattered measurements the host triangulated.

- `x_column` / `y_column` are the vertex coordinates, one row per vertex; on
  a 3D chart `z_column` is the vertex height on `right_y`.
- `triangles` names a triangle index column (`Renderer::upsert_triangles`):
  three vertex rows per triangle, in triangle order.
- `values: MeshValues { column, at }` names the value column and where its
  values sit: `MeshValueLocation::Vertices` (one per vertex) or `Faces` (one
  per triangle). It is never inferred from the lengths.
- `fill`, `contour` and `surface` are the field's `FieldFillConfig`,
  `ContourConfig` and `SurfaceStyle`, coloured through `Config.colorbar`.

The rules (`TriMeshSeries::validate` and
`Config::validate_tri_mesh_series`, at registration):

- the triangle, value, x and y columns are named;
- a fill, contour lines or both, and a surface look only with a fill;
- vertex values are shaded `Interpolated` (linearly across each triangle)
  and face values `Flat`. For the other shading, the host computes values
  at the other location (a mean per face, or values at the vertices);
- contour lines need vertex values (a field constant on each triangle has
  cell boundaries, not isolines) and carry no labels;
- the surface look takes no `color_matrix`: the values colour the mesh;
- polar, ternary and parallel charts refuse the kind; on a 3D chart the
  series names its `z_column` and its fill is continuous, not banded.

A picked triangle is `PickedDataRef::MeshTriangle { source_id, series_id,
triangle_index }` (serde tag `mesh_triangle`). `step_selection` moves it by
`dx` over the triangles of its series and by `dy` across the mesh series, in
series order; a contour level does not step.

Picking. The typed data pick answers `PickedData::MeshTriangle` with the
triangle and its vertex nearest the cursor (`vertex_index`, a hover answer
the selection does not keep), at distance 0 inside the triangle and within
one output pixel outside it, and only where the fill paints. Where triangles
overlap, the later one answers. A contour stroke within the pick distance
answers first, as `PickedData::ContourLevel` with the triangle in `x_index`.
The picked highlight outlines the triangle inside its edges at
`outline_width_px`, or redraws a picked level `contour_width_extra_px`
wider. The pick tests every triangle: a million triangles pick in about
50 ms on lavapipe.

Drawing. Each triangle's three vertices are placed through the axes (log,
probability and broken axes included); a triangle that names a vertex past
the shortest vertex column, or has a vertex the axes cannot place, is not
drawn. Vertex values blend barycentrically in screen space (so in axis `t`
on a log axis, as a heatmap's interpolation); a non-finite vertex value
paints the triangle `nan_color`. `Bands` paints the band of the levels the
value reaches. Contour lines are the level set of each triangle's linear
interpolant, with the heatmap's level selection; a plateau draws nothing. The fit covers every
registered vertex's coordinates. Registration refuses an index past the
vertex count (the shortest of `x_column`, `y_column` and, for vertex values,
the value column), a face value column shorter than the triangles, a
triangle id that is not a resident triangle index column, and a missing
colourbar; a column shortened later is drawn to what remains and
`series_draw_info` reports `truncated`. Streamed displays refuse the kind.
Any number of triangles is drawn: a million triangles take about 0.9 s for a
1x export on lavapipe.

On a 3D chart (`view_3d`) the mesh draws as a surface over its triangles
(a trisurf, [SURFACE.md](SURFACE.md)): the series names its height column
in `z_column`, each vertex is placed by its x, y and height through the
camera, the fill colours the triangle by its values, `surface` holds the
look (a lit material shades with the triangle's own normal), and the
contours draw on the box floor. A pick answers the triangle the pixel
shows and its nearest vertex, the picked triangle is outlined and
brightened over the surface, and the z fit spans the height column. A
triangle naming a vertex past the height column is refused at registration
and, after a later shortening, not drawn.

<a id="parallel-coordinates"></a>

#### Parallel coordinates

`DataRenderType::Parallel(ParallelSeries { columns, line, color_column })`
([#141](https://github.com/shim9610/figgy/issues/141)) draws a multivariate
table as parallel coordinates on a chart with
[`Config.parallel`](#paralleloptions-configparallel): `columns` names one
registered column per axis, in the axes' order (`x_column` and `y_column`
are its first two), and row `r` is the polyline through
`(axis i, (v_i − min_i) / (max_i − min_i))` for every axis, each value
placed on its own axis's range (hover, selection and the reported values
are the original column values). A row
with a non-finite value breaks at that axis: the two segments touching it
are not drawn. The rows drawn are the shortest column's (and the colour
column's), as a line's `min(x, y)` is, reported through `series_draw_info`
as `rows · (axes − 1)` segments.

`line` is the rows' colour and width: solid (no dash pattern), linear and
unfilled. With
`color_column`, each row takes the colour of that column's value through
`Config.colorbar` (its range, scale, colormap and `nan_color`), as a
colour-mapped marker does; without, every row is `line.line_color`. The
rows draw in the `Precise` style only.

Interaction: the data pick (`ChartMut::pick_data`) answers the row whose nearest
segment is within the distance as `PickedData::Point { point_index }`, the
row; the picked row is redrawn in the selection's colour and width over
every row; `step_selection` walks the rows (bounded by the shortest
column); a picked row's `selectionDetails()` reports `values` (one per
axis) and, mapped, `color_value`. Each axis's tick labels drag into its
`label_offset`; the category axis, the title, the legend and the plot area
drag and resize as on any rectangular chart. Polar, ternary and 3D charts
and streamed sources are rejected.

There is no limit on the number of axes or rows.

#### Draw info, fitting and series styles

`chart(chart).series_draw_info(series_id) -> Result<SeriesDrawInfo>` reports
what a series actually drew: `drawn_count`, a matrix' `cols` / `rows`, and
`truncated`. A column-length mismatch is not an error and does not stop the
draw: the smallest common extent is drawn and reported here. That is how a host
learns its 11-edge / 9-count histogram drew 9 bars, and it reports the
`min(x, y)` truncation of lines and scatters through the same call.

Histogram, Heatmap, Contour and HeatmapContour series are not answered by the
point picker (`ChartMut::pick`, web `pickPoint`), which handles line,
scatter and point-vector series; `ChartMut::pick_data` (web `pickData`)
picks them. Histograms fit from their edges and values. A contour or an
interpolated field fits to its outermost samples (the midpoints of the edge
coordinates under `Edges`), and a flat field to its cell boundaries.

**`Renderer::create_style_for_series(cfg)`** reads colour, width and shape from `cfg.render_type`'s sub-styles and builds the `ChartStyle` for screen paint. It returns an error, before allocating, when the style would exceed the remaining renderer GPU budget; its memory stays counted against the budget while a prepared frame still uses it. For export, `create_style_for_series(cfg, scale)` scales pixel widths only and applies the same check.

**Single-direction error bars** (the `ScatterErrorbarX` / `ScatterErrorbarY` forms, an `ErrorBars` with only `x` or only `y`): only that direction is drawn, and the host supplies no column for the other one. A zero error is a zero-length error bar, not a missing direction. A `Symmetric` reference uses its one column for both sides.

### `Config::scaled(scale)` / `Config::scale_in_place(s)`
Multiplies every pixel-based dim by `scale`. `min/max/major_spacing`, scale enum, and colors are untouched. Used for resolution-invariant high-DPI export.

### Default builder — `renderer::default::default_config()`
- bottom_x / left_y: axis line + ticks + labels + title enabled, text starts as empty segments.
- top_x / right_y: axis line + ticks enabled, labels + title disabled. `top_x.out_margin = 8` (narrow gap); `right_y.out_margin = 32`, room for the half of the last bottom tick label that lies past the data area.
- chart_title: visible, `top_margin = 32`, text empty.
- grid: major only, light gray.
- legend: disabled (top-right corner, 8 px padding).
- axis ranges: 0..1 placeholders with `major_spacing = 0.2`, `minor_count = 4`
  and inside ticks; replace them with `Chart::set_x_range` / `set_y_range` or
  `auto_fit_*`.
- chart_area: 1000 × 800 at (0, 0); resize it to the host viewport.
- colorbar: `None`. A field series, a point colour map or a vector colour map
  needs one: `renderer::default::default_colorbar_options()` returns a visible
  right-hand Viridis bar (18 px thick, 8 px gap, `length_frac = 0.75`,
  centred) with a 0..1 placeholder z range.
- draw_style `Precise`; the chart is `Coordinates::Cartesian` and `picked_data` is `None`;
  no overlays, subplots or annotations.

Empty text is filled in via the `Chart::with_title / with_x_title / with_y_title / with_legend_entry` builders.

---

<a id="2-config-구조체-필드-레퍼런스"></a>

## Config 구조체의 필드

네이티브와 WASM은 같은 Rust 모델을 사용한다. JSON 형식은 [SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md)에 있다.

무엇을 그릴지는 `Config`와 차트의 시리즈 목록이 정한다(SSOT). 세밀하게 조정하려면 현재 `Config`에서 원하는 필드만 직접 고친다. `min` / `max`만 바꾸면 설정한 눈금 간격과 라벨 형식은 그대로 남는다. 편의 헬퍼는 눈금이나 배치도 함께 정한다. 예를 들어 `Chart::set_x_range`는 두 X축의 눈금을 함께 조정하고, `Chart::with_title`은 제목 영역을 넓힐 수 있다. 작업별 표, 범위만 바꾸는 예제와 편집 뒤에 필요한 갱신 단계는 [설정 직접 편집과 편의 헬퍼(영문)](API.md#direct-ssot-edits-and-convenience-helpers)에 있다.

```rust
pub struct Config {
    pub chart_area: ChartArea,           // 패널 픽셀 영역(호스트 viewport 안)
    pub top_x: AxisOptions,              // 네 변의 축. 기본값은 top/right의 라벨·제목 숨김
    pub bottom_x: AxisOptions,
    pub left_y: AxisOptions,
    pub right_y: AxisOptions,
    pub chart_title: ChartTitleOptions,
    pub grid: GridOptions,
    pub legend: Legend,
    pub picked_data: Option<DataSelectionsConfig>, // 차트의 단 하나의 선택: 점, 막대, 셀, 등고선 조각, 값 라벨
    pub colorbar: Option<ColorBarOptions>,   // 색상 막대이자 차트의 Z 스케일
    pub draw_style: DrawStyle,
    pub coordinates: Coordinates,            // Cartesian(기본값), Polar, Ternary, View3d, Parallel 중 하나. JSON에는 polar / ternary / view_3d / parallel 키 하나로 쓴다
    pub overlays: Vec<OverlayLayer>,         // 같은 플롯 위의 레이어. 각 레이어는 나열한 시리즈를 자기 축이나 부모의 축으로 스케일한다
    pub subplots: Vec<Subplot>,              // 같은 문서에 그리는 추가 차트. 차트마다 축을 따로 가진다
    pub active_layer: LayerRef,              // 포인터 상호작용 대상 레이어. 기본값 `Base`는 차트 자체의 시리즈와 장식
    pub annotations: AnnotationLayer,        // 전용 주석 레이어: 표시 여부와 항목
    pub bar_groups: Option<BarGroups>,       // 한 레이어의 CategoryBars·BoxPlot 시리즈가 범주 칸을 나누는 방식, None이면 기본값
    pub line_offsets: Option<LineOffsets>,   // 오프셋 스펙트럼: 선 시리즈를 일정 간격씩 밀어 쌓아 그린다. None이면 모든 시리즈를 값 그대로 그린다
    pub plot_background: Option<Color>,      // 데이터 영역과 격자 아래를 채우는 색(#203). None이면 투명하다
    pub clip_markers: Option<bool>,          // 마커를 데이터 영역 가장자리에서 자를지(#895). None(기본값, 키 생략)이면 자르고, Some(false)이면 중심이 축 범위 안에 있는 마커를 통째로 그린다. 아래 설명을 본다
    pub background: Option<Color>,           // 차트 영역 전체를 다른 모든 요소 아래에서 채우는 색(#265). None이면 투명하다
    pub layout_state: LayoutState,           // Fixed(기본값, 저장된 그대로 그린다) | Fitted(새 차트. 차트 객체가 레이아웃을 맞춘 상태로 유지한다. 만들 때와 차트 편집 때 맞추고, 그리기는 맞추지 않는다. `register_chart`는 범위와 벡터 배율도 한 번 맞춘다) (#357)
    pub snap_to_guides: Option<bool>,        // 장식을 끌 때 가이드에 붙일지(#440). None(기본값, 키 생략)이면 붙고 Some(false)이면 붙지 않는다. `Config::snaps_while_dragging`으로 읽는다. 그림과 출력에는 영향이 없다
}
```

**플롯 가장자리의 마커**([#895](https://github.com/shim9610/figgy/issues/895)). 기본값에서는 마커를 포함한 데이터의 모든 표시를 데이터 영역에서 자르므로, 축 끝에 놓인 점은 마커가 반만 보이고 모서리에서는 4분의 1만 보인다. `clip_markers: Some(false)`이면 중심이 축 범위 안에 있는 마커를 데이터 영역 밖으로 나간 부분(축 띠나 끊긴 축의 틈)까지 통째로 그리고, 중심이 범위 밖에 있는 마커는 가장자리 안으로 들어오는 부분이 있어도 그리지 않는다. 선, 채움, 오차 막대, 줄기, 값 라벨 등 나머지 표시는 계속 자른다. 끊긴 축에서는 조각마다 같은 규칙을 쓴다. 조각 끝의 마커는 틈으로 뻗고, 잘린 구간 안의 마커는 그리지 않는다. 선택 고리는 마커를 따르고, 픽은 가장자리 밖에 그린 부분에서도 잡히며 숨긴 마커는 잡지 않는다. PNG, SVG, PDF 출력(`VectorData::Marks` 포함)도 똑같이 그린다. 마커는 여전히 패널과 호스트가 준 영역 안에만 그린다(CLAUDE.md 규칙 11). `Config::clips_markers`로 읽는다. 직교 차트에서만 쓸 수 있으며 극좌표·삼각·3D·평행 좌표 차트는 `Some(false)`를 거부하고(`RuleKind::WholeMarkersChart`), 스트리밍 시리즈도 거부한다(`RuleKind::StreamedWholeMarkers`). 오버레이 레이어와 선 오프셋 멤버는 차트의 값을 따르고 서브플롯은 자기 값을 쓴다. 설정하지 않은 차트는 추가 비용이 없다. 변환에 빈 마커 창이 들어가고 정점 단계가 이를 건너뛴다.

### `ChartArea` / `Rect`
| 필드 | 타입 | 의미 |
|---|---|---|
| `x, y` | u32 | 호스트 화면의 왼쪽 위를 기준으로 한 패널 위치(px) |
| `width, height` | u32 | 패널 크기(px). 0이면 화면 렌더링은 `InvalidChartArea`로 실패한다. 출력 영역도 호출자가 양수로 지정해야 한다. 현재 출력의 1px 보정은 호환성을 위한 처리이며 향후 오류로 바뀔 수 있다. |

### `AxisOptions` (top_x / bottom_x / left_y / right_y)
| 필드 | 타입 | 의미 |
|---|---|---|
| `scale` | `AxisScale` | `Linear`, `Logarithmic` (log10), `Probability(ProbabilityScale)`(#209) 중 하나. 확률 축은 `Normal`(프로빗, `Φ⁻¹(p)`), `Weibull`(`ln(−ln(1 − p))`), `Logistic`(로짓)이며, 그 분포의 표본을 플로팅 위치에 대해 그리면 직선이 된다. 범위와 값은 퍼센트가 아닌 `(0, 1)` 안의 확률이고, 두 경계 모두 그 안에 있어야 하며 밖의 값은 위치가 없다. 주 눈금은 범위로 정한다. 꼬리 `min(p, 1 − p)`의 10배 간격, 1·2·5, 1~9 배수를 0.5에서 대칭으로 놓고 0.5는 늘 포함하며, 주 눈금이 넷 이상인 가장 성긴 단계를 고른다. 그보다 좁은 범위(`0.45..0.55`)는 `p`의 선형 격자를 쓴다. `major_spacing`과 `log_ticks`는 무시하고 `minor_count`는 켜고 끄는 데만 쓴다. 범주형 축, 색상 막대 축, 평행 좌표 축, 극좌표 반지름, 3D 차트, 극좌표 각도, 삼각 좌표 축, 범주 막대와 박스 플롯의 값 축(범위 막대의 위치 축)은 이 스케일을 거부한다. f64 입력이라 위쪽 꼬리는 `1 − p = 2⁻⁵³`에서 끝나고 아래쪽 꼬리는 가장 작은 f64까지 간다. GPU는 값을 f32로 `F⁻¹(p)`에 놓고(정규 척도는 AS241 `PPND7`, `z` 오차 약 1e-7) 눈금은 f64로 놓는다. 0이나 1, 또는 그 바깥의 마커·선 표본은 그리지 않고 선은 그 자리에서 끊기며, 면적이나 줄기의 기준선은 그쪽 축 끝에 고정한다. `0.4999..0.5001`처럼 좁은 범위에서는 로그 축처럼 f32 오차가 보인다(8192 px에서 약 1.6 px). `set_*_range`와 `auto_fit_*`는 `LabelFormat::Percent`와 `minor_count = 1`을 쓴다. 자동 맞춤은 두 끝을 `(0, 1)` 안에 두고(0이나 1인 끝은 다른 끝의 대칭을 쓴다) `F⁻¹` 단위로 여백을 둔다. 확률 축의 스트리밍 계열은 거부한다. 범위 편의 함수(`Chart::set_x_range` / `set_y_range`, `auto_fit_*` 계열, 서브플롯 범위 함수)는 `top_x`와 `right_y`의 스케일을 `bottom_x`와 `left_y`에 맞춘다. 3D·삼각좌표 차트와 범주 축은 예외다. 스케일이 다른 값 축을 하나 더 두려면 오버레이 레이어를 쓴다 `WebMercator`(#699)는 지도 위에 그리는 층을 위한 웹 메르카토르(EPSG:3857) 위도 척도 `atanh(sin φ)`다. 범위와 값은 도 단위 위도이고 두 경계는 ±85.0511287798(`AxisScale::MERCATOR_MAX_LATITUDE`, 정사각형 세계의 가장자리를 정확히 반올림한 값) 안에 있어야 한다. libm의 `atan(sinh(π))`는 이보다 1 ulp 크므로 계산한 가장자리는 이 상수로 자른다. 데카르트 차트의 y축(`left_y`, `right_y`, 오버레이의 `y_axis`, 서브플롯의 y축)만 쓸 수 있고, x축·색상 막대·범주형 축·단위·극좌표·삼각좌표·3D·평행 좌표 차트는 거부한다(`WebMercatorAxis`, `AxisUnitWebMercator`). 눈금은 도 단위로 선형이고 척도가 위치를 정하며 `major_spacing`도 도 단위다. `set_*_range`는 `minor_count = 4`와 자동 형식을 쓰고, 자동 맞춤은 메르카토르 단위로 여백을 두며 정사각형 세계 안에 머문다. GPU는 첫 경계를 기준으로 사인과 `atanh`를 급수로 계산해 값을 놓으므로, 줌 20(세계 높이의 `2²⁰`분의 1마다 512 px 타일)의 창에서도 모든 점이 f64 위치에서 0.001 px 안에 놓인다. ±90° 이상의 마커·선 표본은 그리지 않는다. 웹 메르카토르 축의 스트리밍 계열은 거부한다(`StreamedWebMercator`). |
| `min, max` | f64 | 데이터 좌표 범위. 로그축에서는 양수 경계를 그대로 쓴다. 로그축의 수동 최솟값이 0 이하이거나 유한하지 않으면 `1e-12`로, 최댓값이 최솟값 이하이거나 유한하지 않으면 최솟값의 10배로 보정한다. 로그축에 대응하는 선·산점도 좌표가 0 이하이면 해당 점을 그리지 않는다. 그 점에 닿는 선분도 생략해 빈 구간으로 남기며, 원본 데이터와 나머지 유효한 점은 유지한다. |
| `major_spacing` | f64 | 주 눈금 간격. 선형축은 데이터 단위(`unit`이 있는 축은 표시 단위, #273), 로그축은 decade(10배 간격) 단위. 선형축 간격이 유한하지 않거나 0 이하이거나, 범위 끝값에 더하거나 빼도 값이 바뀌지 않을 만큼 작거나, 범위를 1000구간 넘게 나누면 자동 간격으로 그린다. 자동 간격은 `tick::axis_major_spacing`이 범위 폭에서 고르는 0.2·0.5·1 × 10^k 간격이며, `Chart::set_x_range`가 쓰는 값과 같다. `log_ticks`가 `Decades`인 로그축 간격은 1 이상 2147483647(`i32::MAX`) 이하의 정수 중 그 값을 넘지 않는 가장 큰 수로 그리고, 1보다 작거나 유한하지 않으면 1로 그린다. `Adaptive`인 로그축은 이 값을 쓰지 않는다. 이렇게 바꾼 값은 다음 갱신 뒤 `ChartView::render_warnings`로 알린다. |
| `minor_count` | usize | 선형축에서는 주 눈금 사이의 보조 눈금 수. 로그축에서는 보조 눈금을 켜고 끄는 값으로만 쓴다. 0이면 숨기고, 1 이상이면 값과 관계없이 decade마다 2배~9배 위치 8곳에 그리되 `Adaptive`가 주 눈금으로 쓰는 위치는 뺀다(`Chart::set_x_range` / `set_y_range`는 8을 쓴다). 선형축에서 99를 넘으면 주 눈금 사이에 99개만 그리고 같은 방식으로 알린다. |
| `inverted` | bool | 화면상의 축 방향을 뒤집는다. 눈금·격자·데이터·피킹이 같은 변환을 쓰며 `min` / `max`는 데이터 좌표 기준을 유지한다. |
| `label_style` | `LabelStyle` | 눈금 라벨 스타일 |
| `tick` | `TickVisibility` | `None / Outside / Inside / Both` |
| `title_option` | `AxisTitleOptions` | 축 제목의 텍스트·표시 여부·위치 |
| `out_margin` | f32 | 축 바깥의 라벨·제목 영역 여백(px) |
| `line_visible / line_color / line_width / line_style` | mixed | 축선 모양. `line_visible`은 축선만 제어하며 눈금(`tick`)과 라벨 표시 여부는 독립적이다. CPU 렌더링은 1px보다 가는 선도 사라지지 않도록 최소 두께를 1px로 적용한다. |
| `line_offset` | f32 | 데이터 영역을 유지한 채 축선·눈금·라벨을 축에 수직인 방향으로 이동한다. 전체 배치에는 영향을 주지 않으며 축 드래그 결과를 이 값에 기록한다. |
| `major_tick_length / minor_tick_length` | f32 | 눈금 길이(px) |
| `cross_at` | `Option<f64>` | 축선이 수직인 축과 만나는 위치를 그 축의 값으로 정한다(위·아래 축은 `left_y`, 왼쪽·오른쪽 축은 `bottom_x`의 값). 그리기 영역 안으로 제한하며 축선과 그 히트 영역만 옮기고 눈금·라벨·제목은 `tick_place`·`label_place`·`title_place`가 옮기지 않는 한 그대로 둔다(#797). 유한해야 하며 극좌표 차트에서는 무시한다. `None`(기본값, JSON에서 생략)이면 축선은 가장자리에 있다 |
| `log_ticks` | `LogTickPolicy` | 로그축의 주 눈금을 정하는 방식([#42](https://github.com/shim9610/figgy/issues/42)). `Decades`(기본값, JSON에서 생략)는 `major_spacing` decade마다 주 눈금을 놓는다. `Adaptive`는 `major_spacing`을 쓰지 않고 범위만 보고 주 눈금을 고른다(`tick::log_ladder`). 범위가 6 decade보다 넓으면 n decade마다 놓고(`n`은 `tick::axis_major_spacing`), 그보다 좁으면 10^k, 1·2·5 × 10^k, 1~9 × 10^k 가운데 범위 안에 주 눈금이 `tick::LOG_LADDER_MIN_MAJORS`(4)개 이상 들어가는 첫 단계를 쓴다. 1~9 × 10^k로도 4개가 되지 않으면 1~9 × 10^k를 그대로 쓴다. 보조 눈금은 2~9배 위치 가운데 주 눈금이 아닌 곳이다. 라벨이 겹치면 1~9 → 1·2·5 → 10^k 순서로 라벨을 줄이되 라벨이 2개 미만이 되는 단계로는 내려가지 않고, 그래도 겹치면 2개, 5개, 10개마다 하나씩 남긴다. 눈금과 격자선은 그대로 두며, 이 방식에는 `LogDecadeStepAdjusted` 경고를 내지 않는다. 선형축과 범주형 축은 이 값을 무시한다. 범위를 바꾸는 편의 함수와 뷰 상태 적용은 이 값을 유지하므로 확대·축소하면 눈금을 새 범위에 맞게 다시 고른다. 연결된 서브플롯 축은 눈금 간격과 함께 이 값을 복사한다 |
| `log_base` | `LogBase` | 로그축 눈금과 거듭제곱 라벨의 밑(#820). `Ten`(기본값, JSON 생략), `Two`, `E`. 주 눈금은 밑의 정수 거듭제곱에 놓이고(`Decades`는 `major_spacing`번째마다, `Adaptive`는 여덟 개 안팎), 밑이 2와 e이면 보조 눈금이 없다. `Power`와 `Auto` 라벨은 `2³`, `e²`로 쓴다. 어떤 밑의 로그든 값을 같은 선 위에 놓으므로 위치는 바뀌지 않고, 그리기와 데이터 매핑은 log10 그대로다. 선형축은 무시한다. |
| `breaks` | `Option<AxisBreaks>` | 축에서 잘라낼 구간([#200](https://github.com/shim9610/figgy/issues/200)). 자세한 내용은 아래 [`AxisBreaks`](#axisbreaks-ko)를 참고한다. `None`(기본값, JSON에서 생략)이면 축을 자르지 않는다. 직교 차트의 `bottom_x`, `left_y`, 오버레이의 `y_axis`에만 지정할 수 있다. `top_x`와 `right_y`는 그릴 때 짝이 되는 축의 구간을 자기 범위의 같은 비율 위치로 옮겨 쓴다(`layout::mirrored_breaks`). 색상 막대 축과 극좌표·삼각좌표·3D·평행 좌표 차트는 이 값을 거부한다. 범위를 바꾸는 편의 함수와 뷰 상태 적용은 이 값을 유지하고, 연결된 서브플롯 축은 범위와 함께 복사한다 |
| `unit` | `Option<AxisUnit>` | 축이 값을 찍는 단위([#273](https://github.com/shim9610/figgy/issues/273)). `AxisUnit { scale, offset }`이면 눈금 라벨이 `scale * value + offset`을 찍으므로, 데이터는 그대로 두고 16비트 ADC 카운트를 볼트(`scale = 5/32768`)로, 켈빈을 섭씨(`offset = -273.15`)로 읽게 한다. `min`, `max`, `breaks`, `cross_at`, 주석, 피킹 결과는 데이터 단위 그대로다. 눈금은 표시 단위로 `[scale·min + offset, scale·max + offset]`(`AxisOptions::shown_range`) 위에서 고르므로 변환한 뒤에도 라벨이 딱 떨어지는 수(`0, 0.5, 1.0 V`)이고, 각 눈금은 `(shown − offset) / scale` 위치에 놓인다. `scale`이 음수이면 축을 따라 값이 줄어든다. `major_spacing`은 표시 단위로 읽으며, 범위 편의 함수, `auto_ticks`, 뷰 상태 적용은 표시 범위에 맞게 이 값을 고른다. 라벨 형식은 표시 값에 적용하고, 로그축은 표시 값의 10배 간격에 눈금을 놓는다. `scale`은 유한하고 0이 아니어야 하며 `offset`은 유한해야 한다. 로그축은 `offset = 0`, `scale > 0`만 받고, 확률 축, `Timestamp` 라벨 축, 범주형 축은 단위를 거부한다(`RuleKind::AxisUnit*`). 서브플롯 연결은 눈금 간격과 함께 이 값을 복사한다. `None`(기본값, JSON에서 생략)이면 데이터 값을 찍는다. `AxisOptions::unit(scale, offset)`(`helpers`)으로 정할 수 있다 |
| `categories` | `Option<Arc<[Category]>>` | 범주형 축([API 가이드(영문)](API.md) 참고). 공유 저장소(#442)라서 복제와 표시 배치가 목록을 함께 쓴다. `.into()`나 `collect()`로 만든다. 범주의 `rich_label: Option<RichText>`(#203)는 일반 `label` 대신 그리고 측정하며, 항 기호 `$^3\mathrm{P}^o$` 같은 첨자와 TeX 수식을 쓸 수 있다. 범주의 `label_offset: [f32; 2]`(#309, 기본값 0, JSON에서 생략)는 극좌표 각도 축에서 그 라벨만 옮기며, 축의 공유 반경 오프셋 다음에 스포크 기준 `[바깥, 옆]`으로 더한다. 직선 축은 이 값을 읽지 않는다. 라벨이 겹치면 숨기지 않고 여러 줄로 엇갈려 그린다([#205](https://github.com/shim9610/figgy/issues/205)). 줄 수는 라벨을 솎아 냈을 간격만큼이고, 각 줄은 라벨 크기에 1/4 em을 더한 만큼씩 축에서 멀어지므로 모든 범주가 이름을 유지한다 |
| `category_groups` | `Option<CategoryGroups>` | 범주형 `top_x`·`bottom_x`의 이웃한 범주 묶음 위에 다는 그룹 머리글([#203](https://github.com/shim9610/figgy/issues/203)). `CategoryGroups { groups: Vec<CategoryGroup { label: RichText, first, last, bracket }>, offset: [f32; 2] }` 형태다. 머리글은 눈금 라벨 바깥(라벨이 여러 줄로 엇갈려 있으면 가장 바깥 줄 너머, #205), `first`부터 `last`까지 범주의 가운데에 놓이고, `bracket`이면 묶음을 따라 괄호선을 긋는다. 묶음은 축 순서대로 겹치지 않아야 하며 개수 상한은 없다. 머리글 전체가 요소 하나(`Element::CategoryGroupLabel`)이고 드래그하면 `offset`에 기록된다. 수치 축과 y축에는 지정할 수 없다 |
| `category_window` | `Option<[f64; 2]>` | 범주형 축이 보여 주는 칸의 범위([#205](https://github.com/shim9610/figgy/issues/205)). 범주 좌표의 `[from, to]`이며, 범주 `i`는 `i`에 중심을 두고 그 칸은 `i - 0.5..i + 0.5`다. `None`(기본값, JSON에서 생략)이면 모든 칸(`-0.5..n - 0.5`)을 보여 준다. 수치 축에서는 무시하며 그때는 `min` / `max`가 범위다. 뷰를 움직이는 도우미(`Chart::set_x_range` / `set_y_range`, 서브플롯·오버레이 setter, 뷰 상태, 확대·이동)가 이 값을 쓰고 전체 범위는 지운다. `auto_fit_*` 계열은 범주형 축을 바꾸지 않는다. 눈금·라벨·격자·데이터·피킹·주석은 `AxisOptions::data_range`를 통해 이 범위를 따르고, 라벨과 그룹 머리글은 범위 안의 칸에만 그린다 |
| `category_bands` | `Option<CategoryBands>` | 하나 건너 하나의 범주 칸 뒤에 플롯을 가로지르는 띠(#357). 행 줄무늬에 쓴다. `CategoryBands { fill, every }`이고 `every`는 `CategoryBandEvery::Alternate`(인덱스 1, 3, 5, …. 첫 행은 비운다)다. 직교 차트의 범주형 `bottom_x`·`left_y`에서만 격자와 데이터 아래에 그리며 다른 축은 그리지 않는다. `fill`의 채널이 `0..=1`을 벗어나면 거부한다(`CategoryBandsFill`). 개수 상한은 없다. `None`(기본값, JSON에서 생략)이면 띠가 없다 |
| `extra_ticks` | `Vec<ExtraTick>` | 지정한 값의 눈금(#772). 자동 눈금에 더해진다. `ExtraTick { value, text, mark, grid }`(`ExtraTick::new(value)`, `with_text`, `with_mark`, `with_grid`). 자동 눈금과 같은 값(간격의 `1e-9` 이내)이면 그 눈금을 대신한다. `text: None`이면 축 형식으로 값을 쓰고, 빈 텍스트면 라벨을 그리지 않는다(라벨 하나 숨기기). `mark`·`grid`(기본값 `true`)는 눈금 표시와 주 격자선을 켜고 끈다. 지정 눈금의 라벨은 항상 남고, 겹치는 자동 라벨이 빠진다. `fit_layout`이 이 라벨도 잰다. 범위 밖, 잘린 구간 안, 로그 축의 0 이하 값은 그리지 않는다. 직교 차트의 선형·로그 축에서만 쓰며 범주형·유전체·확률·웹 메르카토르·타임스탬프 축, 컬러바, 직교가 아닌 차트는 비어 있지 않은 목록을 거부한다(`ExtraTicksAxis`). 유한하지 않은 값은 `ExtraTickValue`, 한도를 넘는 텍스트는 `ExtraTickText`, 이런 차트의 스트리밍 시리즈는 `StreamedExtraTicks`다. 개수 상한은 없다. 비어 있으면(기본값, JSON에서 생략) 추가하지 않는다 |
| `tick_place` | `AxisPlace` | `cross_at`이 축선을 옮겼을 때 눈금의 위치(#797). `Edge`(기본값, JSON에서 생략)는 그리기 영역 가장자리, `Line`은 옮긴 축선 위이며 방향은 `tick`을 따른다. `cross_at`이 없거나 가장자리로 제한되면 둘은 같게 그린다 |
| `label_place` | `AxisPlace` | `cross_at`이 축선을 옮겼을 때 눈금 라벨의 위치(#797). `Edge`(기본값, 생략)는 가장자리, `Line`은 옮긴 축선의 바깥쪽(x축선 아래, y축선 왼쪽)이다. 축선 위의 라벨 가운데 다른 축의 옮긴 축선이 지나가는 라벨은 뺀다(`crossing_label` 참고). 히트, 선택, 끌기는 그려진 자리에서 한다. 여백은 가장자리 기준 그대로라 데이터 영역은 움직이지 않는다 |
| `title_place` | `AxisTitlePlace` | `cross_at`이 축선을 옮겼을 때 제목의 위치(#797). `Edge`(기본값, 생략)는 여백 띠 안, `End`는 옮긴 축선의 먼 끝에 회전 없이 둔다. x 제목은 축선 오른쪽 끝 위에 오른쪽 정렬(위 축은 아래), y 제목은 축선 위쪽 끝의 오른쪽(오른쪽 축은 왼쪽)이다. 오프셋으로 거기서부터 끈다. 직교 차트만 |
| `crossing_label` | `CrossingLabel` | `label_place: Line`일 때 다른 축의 옮긴 축선이 지나가는 자리의 라벨(#797). `Omit`(기본값, 생략)은 빼고, `Keep`은 그 축선 너머 낮은 쪽(x 라벨은 왼쪽, y 라벨은 아래)에 그린다. 두 축 모두 `Keep`이면 x축 라벨 하나만 그린다 |
| `genomic` | `Option<GenomicAxis>` | 유전체 좌표축([#645](https://github.com/shim9610/figgy/issues/645)): 이름 있는 구간(염색체, 콘티그)을 이어 붙이고, 시리즈의 행은 구간 시작에 위치를 더한 곳에 놓인다(`SeriesConfig::x_segment_column` / `y_segment_column`). `order`는 구간 순서를 바꾸거나 숨기고, `gap_fraction`은 간격, `rows`는 유전체를 행으로 쌓고(#668), `compress`는 남길 구간 사이를 좁힌다(#670). 라벨은 구간 가운데에 이름을 쓰며, 범위가 한 구간 안이면 Mb·kb·bp 위치 눈금을 쓴다(#665). 직교 차트의 `bottom_x`·`left_y`와 극좌표 차트의 각도 축에서 선형 척도로만 쓰며 범주·끊기·단위와 함께 쓸 수 없고 스트리밍 시리즈는 거부한다. 기본값 `None`은 JSON에서 생략한다. [BIO.md](BIO.md#한국어-사용법) |

<a id="axisbreaks-ko"></a>
### `AxisBreaks`
값 축에서 잘라낼 구간이다([#200](https://github.com/shim9610/figgy/issues/200)). 축은 나머지 부분만 그리고, 잘라낸 구간마다 빈칸을 두어 축선에 표시한다. 구간 사이의 조각은 `sizing`이 정하는 대로 축 길이를 나눈다. 기본값은 조각의 폭(로그축은 decade 수)에 비례해 나누므로 축 전체가 한 배율이다. 확대·축소나 자동 맞춤 뒤 현재 범위 밖에 있는 구간은 아무 영향이 없고, 범위 끝에 걸친 구간은 끝에서 잘린다.

| 필드 | 타입 | 의미 |
|---|---|---|
| `ranges` | `Vec<AxisBreak { from, to, interval_after, minor_count_after }>` | 잘라낼 구간(데이터 단위). 유한하고 `from < to`이며, 정렬되어 서로 겹치지 않아야 한다. 최대 `MAX_AXIS_BREAKS`(3)개이고 로그축에서는 양수여야 한다. `interval_after: Option<f64>`(#831, 기본값 `None`)는 구간 위쪽 조각의 주 눈금 간격이며 표시 단위로 읽는다. 선형 축의 구간 하나라도 이 값을 가지면 조각마다 눈금을 따로 정한다(가장 낮은 조각은 축의 `major_spacing`, 간격이 없는 조각은 자기 범위에 맞는 간격). 찍을 수 없는 간격도 같은 방식으로 대신한다. 선형이 아닌 축(로그, 확률, Web Mercator)에서는 간격을 받지 않고 `RuleKind::BreakIntervalScale` 오류를 낸다. `minor_count_after: Option<usize>`(#938, 기본값 `None`)는 선형 축에서 구간 위쪽 조각의 주 눈금 사이 보조 눈금 수이며, `Some(0)`이면 그리지 않는다. 가장 낮은 조각과 이 값이 없는 구간 위 조각은 축의 `minor_count`를 쓰고, 상한도 같다. 로그 축의 보조 눈금은 각 자릿수의 배수로 정해지므로, 이 값은 조각의 보조 눈금을 켜거나(0보다 큼) 끄는 데만 쓰인다. 보조 격자선도 화면과 모든 내보내기에서 함께 따른다 |
| `style` | `AxisBreakStyle` | `Continuous`(기본값)는 하나의 축으로 그리며 조각 안에서는 선형이다. 빈칸을 지나는 선은 양쪽에 그려진 두 점을 잇는 직선이고 빈칸 안에서는 가려진다. `Panels`는 조각마다 독립된 선형 축으로 그린다. 빈칸을 지나는 선은 각 조각에서 그 조각의 기울기로 그리고 조각 경계에서 자른다. 점 기호·막대·셀은 두 방식에서 똑같이 보인다 |
| `gap_px` | f32 | 빈칸 하나의 폭. 논리 픽셀 단위이며 `0..=MAX_AXIS_BREAK_GAP_PX`(200), 기본값 8이다([#249](https://github.com/shim9610/figgy/issues/249)). 픽셀 단위라서 한 차트의 가로 빈칸과 세로 빈칸이 같은 폭으로 그려진다. `Config::scaled`가 이 값도 키우므로 2배 내보내기는 1배 배치를 그대로 두 배로 키운 것이다. 값의 위치를 구할 때는 축이 그려지는 길이가 필요하다(`BreakMap::of(axis, len)`, `layout::axis_fraction(value, axis, len)`. x축은 데이터 영역의 너비, y축은 높이) |
| `mark` | `BreakMark` | `Slash { size, color, width }`(기본값: 6 px, 1 px, `color: None`)는 축선의 빈칸 양쪽에 빗금 한 쌍을 그린다. 색은 `color`를 쓰고, `None`(JSON에서 생략)이면 축선 색을 쓴다. `BreakMark::None`은 빗금을 그리지 않는다. 빗금은 축 요소의 일부다. 크기와 두께는 내보내기 배율을 따른다 |
| `frame_each_panel` | bool | 기본값 `true`이며 두 방식 모두에 적용된다. 각 조각이 빈칸 쪽에도 자기 테두리를 그린다. 빈칸 양쪽 경계마다 플롯을 가로지르는 선을 축선 스타일로 그려서 조각들이 서로 다른 칸으로 보이게 한다. 테두리는 논리 픽셀 단위로 맞춘 뒤 배율을 곱해 그리므로(#205) 1배에서 한 줄로 선명하고 2배 내보내기는 1배 테두리를 그대로 두 배로 키운 것이다. 테두리는 축 요소의 일부라서 `line_offset`을 따라 움직이고, 이때 축은 상자가 아니라 그려진 선 위에서만 선택된다. 두 축이 모두 잘리고 둘 다 조각 테두리를 그리면, 각 테두리는 다른 축의 빈칸에서 끊겨 두 빈칸이 십자 모양으로 만난다(#249). 테두리는 조각의 픽셀 경계에서 자기 조각 안쪽에 그리므로, 두 테두리 사이의 빈 폭이 빈칸 폭과 같다. 축선 조각과 빗금도 같은 픽셀 경계에서 끝나고, 조각 끝 값의 눈금은 그 조각의 테두리 줄에 놓이며, 빈칸 경계에 걸친 격자선도 자기 조각 안에 그린다. `false`이면 빗금만 남는다 |
| `sizing` | `PieceSizing` | 빈칸을 뺀 축 길이를 조각들이 나누는 방식([#205](https://github.com/shim9610/figgy/issues/205)). `ByValue`(기본값, JSON에서 생략)는 각 조각의 폭에 비례해 나누며 축 전체가 한 배율이다. `Equal`은 모든 조각을 같은 길이로, `Weights(Vec<f32>)`는 축 순서대로 조각마다 하나씩 준 양수 가중치(잘라낸 구간 수보다 하나 많다)에 비례해 나눈다. `Equal`과 `Weights`에서는 조각마다 배율이 따로라서 짧은 구간(바닥 상태, 이온화 한계)도 읽을 만한 자리를 얻는다. 빈칸을 지나는 선은 여전히 양쪽에 그려진 두 점을 잇는 직선이고, 벡터와 선 피킹의 미분은 측정하는 지점의 배율(`BreakMap::scale_at`)을 쓴다. 그런 조각은 눈금 간격을 따로 정한다(`tick::piece_ticks`). 축의 `major_spacing`이 그 조각 안에 목표 주 눈금 수(축 목표에서 조각이 차지하는 몫)의 절반에서 두 배 사이를 놓으면 그대로 쓰고, 아니면 조각 자신의 폭과 몫에 맞는 보기 좋은 간격을 쓰며 주 눈금은 최소 둘이다. `Continuous` 축에만 쓸 수 있고, `Panels` 축에 `ByValue`가 아닌 값을 주면 거부한다 |

**끊김 구간은 호스트가 정한다**([#357](https://github.com/shim9610/figgy/issues/357) 13번 항목). 렌더러는 자동으로든 요청을 받아서든 끊김 구간을 계산하지 않는다. 끊김은 호스트의 데이터가 비어 있는 곳이므로, 호스트가 자기 데이터에서 빈 구간을 찾아 `AxisBreak` 값으로 축(`config.left_y.breaks`)에 적는다. 예를 들어 그로트리안 도표의 호스트는 준위와 이온화 한계의 에너지를 정렬해 이웃한 두 값 사이의 가장 넓은 빈 구간을 고르고, 양쪽 선에서 여유를 두고, 준위가 적은 조각에 얇은 몫을 준다. [`examples/support/grotrian_sets.rs`](examples/support/grotrian_sets.rs)의 `derived_break`가 이를 몇 줄로 보여 주며 `nist_grotrian` 예제가 이 함수를 쓴다.

빈칸 안에는 아무것도 그리지 않는다. 데이터와 선택 강조, 값 라벨, 격자선, 구간(span)과 기준선 주석은 조각마다 그린다. 잘라낸 구간 안에는 눈금과 눈금 라벨을 두지 않는다. 선형축에서는 주 눈금이 2개 미만인 조각이 있으면 간격을 1·2·5 × 10^k 단계로 한 단계씩 줄인다(`tick::effective_major_spacing`). 그래서 짧은 조각에도 깔끔한 값의 주 눈금이 2개 이상 남는다. 라벨이 겹칠 때는 자르기 전 눈금 격자를 기준으로 줄이므로 조각마다 깔끔한 값이 남는다. 뷰의 끝이 잘라낸 구간 안에 떨어져 폭이 0인 조각이 생기면 그 조각은 건너뛴다(#205). `Equal`·`Weights`에서는 조각마다 눈금 간격을 따로 정한다(`tick::piece_ticks`, 위 참고). 빈칸 안을 가리킨 피킹은 아무것도 반환하지 않고, `Panels`에서 조각 안을 가리킨 피킹은 그 조각에 그려진 것을 반환한다. 잘라낸 구간 안의 데이터 앵커와 기준선은 `OutOfRange`로 건너뛰고, 한쪽 끝이 구간 안에 있는 span은 보이는 부분만 그린다. 스트리밍 소스는 거부하고(`RuleKind::StreamedBreak`), `Continuous`로 끊긴 축의 육각 격자도 격자가 균일하지 않게 되므로 거부한다. 라인 오프셋 멤버는 범위를 옮긴 만큼 소유 축의 구간도 함께 옮겨 쓴다.

### `LabelStyle`
| 필드 | 타입 | 의미 |
|---|---|---|
| `visible` | bool | 눈금 라벨을 그릴지 여부. `label_visible`과 둘 다 `true`일 때만 라벨을 그린다 |
| `color` | `Color` | 라벨 색 |
| `font_size` | f32 | px |
| `label_visible` | bool | 눈금 라벨 표시 여부. `visible`과 둘 다 `true`여야 라벨을 그리며, 어느 쪽을 꺼도 축선과 눈금은 그대로 그리고 `out_margin`도 바뀌지 않는다. |
| `label_font` | String | 글꼴 이름. 빈 문자열이면 내장 Liberation Sans를 쓴다(`font-sans` 기능을 끄면 처음 등록한 글꼴, 네이티브에서는 그다음으로 시스템 글꼴). 등록되지도 설치되지도 않은 이름도 이 글꼴로 대체되며, 호스트는 `font_family_available(name)`으로 이름이 해석되는지 확인할 수 있다. 이 글꼴에 없는 글자는 글자마다 등록 글꼴, 내장 Liberation Sans, 설치된 시스템 글꼴(네이티브 전용) 순으로 찾아 그린다. |
| `label_offset_x / y` | f32 | 라벨 위치를 미세 조절하는 이동량(px). 극좌표 모드에서 각도 축은 `y`를 스포크 방향으로 읽고 `x`를 무시하며, 반지름 축은 `x`를 반직선 방향, `y`를 수직 방향으로 읽는다(`PolarOptions` 참고) |
| `format` | `LabelFormat` | `Decimal / Power / Scientific / Timestamp / Degrees / Radians / Percent / Plain / Auto`. `Percent`는 값에 100을 곱해 `%`를 붙인다(`25%`). 확률 축에서는 라벨마다 꼬리를 구분하는 데 필요한 소수 자리를 쓴다(`0.1%`, `50%`, `99.9%`, `99.99%`). 같은 축에서 `Decimal`은 `0.001`, `0.5`, `0.999`로 적는다. `Timestamp`는 선형축의 숫자 좌표를 Unix 시간으로 표시하며 달력 기준 눈금을 지원한다. `Degrees`는 소수에 도(°) 기호를 붙이고, `Radians`는 π의 배수(`π/2`, `3π/4`, `0.4π`)로 적는다. `Plain(PlainNumberFormat { decimals, trim_zeros })`은 축 스케일·눈금 간격·`significant_digits`와 관계없이 값만으로 라벨을 정한다. `decimals: None`(`PlainNumberFormat::AUTO`)이면 0은 `0`으로, 절댓값이 1e6 이상이거나 0.001 미만인 값은 `1.23e6` / `-5.00e-4`처럼 지수 표기로 적고, 나머지는 소수 여섯째 자리까지 적은 뒤 끝의 0을 지운다(`2.5`, `1000`). `Some(d)`이면 소수 `d`자리로 적고, `trim_zeros`가 켜져 있으면 소수 끝의 0을 지운다. `Auto(AutoNumberFormat { uniform_decimals, notation, exponent_low, exponent_high })`(#357)는 눈금 간격에서 깔끔한 축 숫자를 정한다. 간격을 정확히 적는 가장 적은 소수 자리를 모든 눈금에 똑같이 쓰고(`0.0`, `0.2`, `1.0`; `0.25`, `0.50`; `-3`, `10`), `uniform_decimals: false`이면 눈금마다 끝의 0을 지운다(`0`, `0.5`, `1`). 큰 쪽 끝의 자릿수가 `exponent_low`(-5) 이하이거나 `exponent_high`(6) 이상이면 눈금마다 자기 지수로 `notation`에 따라 적는다. `Power`(`2×10⁹`, 기본), `Scientific`(`2e9`), `Engineering`(`20e-6`) 중 하나다. 로그 축은 같은 범위 안에서 `significant_digits`로 반올림하고, 확률 축은 `Decimal`처럼 적는다. `AutoNumberFormat::DEFAULT`는 헬퍼(`Config::default`, `default::default_config`, `Chart::sized`, 범위·맞춤 헬퍼)가 선형 축과 컬러바에 주는 형식이며, 문서에서 생략했다고 이 값이 되지는 않는다. 선형 축에서 범위·맞춤 헬퍼는 `Decimal`(serde 기본값)과 `Power`(로그 맞춤이 쓰는 형식)만 이 형식으로 바꾸고, 그 밖의 형식은 축이 고른 것으로 보고 `significant_digits`와 함께 그대로 둔다([#417](https://github.com/shim9610/figgy/issues/417)). `Plain`은 `thousands`(세 자리마다 넣는 한 글자, 예: `","`), `decimal`(`.` 대신 쓰는 한 글자), `prefix`·`suffix`(16바이트 이하, 제어 문자 불가, 음수는 `-$5`처럼 부호가 먼저), `duration`(`Seconds`·`Minutes`·`Hours`: 값을 경과 시간으로 적어 한 시간 이상은 `h:mm:ss`, 그 아래는 `m:ss`, `decimals`는 초의 소수 자릿수)도 받으며, 설정했을 때만 JSON에 쓴다(#820). 구분 기호는 지수 표기에는 넣지 않는다. |
| `significant_digits` | u8 | 숫자 표시에 요청하는 정밀도(소수·과학 표기는 1~15). 선형 소수 라벨은 범위의 크기를 기준으로 소수 자릿수를 통일하고 눈금 간격을 구분하는 데 필요한 만큼만 늘린다. 로그 라벨은 값마다 반올림한다. 눈금 위치는 바뀌지 않는다. |
| `clearance` | `LabelClearanceMode` | 눈금 라벨이 부딪힐 때 비켜 줄지 정한다([#272](https://github.com/shim9610/figgy/issues/272)). `Auto`(기본값, JSON에서 생략)는 라벨 상자(라벨 폭 × 숫자 높이 0.7 em, 드래그 이동량을 빼고 제자리에서 잰 상자)가 그 축의 축 끊김 표시 사선이나, 두 축이 만나는 모서리에서 건너편 축의 가장 가까운 라벨과 가로·세로 모두 시각적 간격(기본 눈금 라벨 글꼴 18 px인 두 라벨 사이에서 합계 2 px. 각 상자가 자기 글꼴 크기에 비례한 절반씩을 맡으므로 `a` px 라벨과 `b` px 라벨 사이는 `(a + b) / 18` px이고, 화면·내보내기 배율에 맞춰 커진다. 사선은 그 축 라벨의 글꼴로 읽는다)보다 가까워지면 그 라벨을 뺀다. 그래서 18 px에서 1 px 떨어진 상자는 빼고, 간격 이상 떨어져 따로 보이는 라벨은 그대로 둔다. 축에 라벨이 두 개 미만으로 남게 하지 않으며, 2x 내보내기도 1x와 같은 라벨을 남긴다. 모서리에서는 한 축만 비켜 준다. y축은 x축에, x축은 범주형 y축에만 비켜 주고, 범주형 축은 비켜 주지 않는다. 3D 차트에서는 z축(`right_y`)이 바닥 축 라벨에 비켜 준다. 그 모서리에서는 비켜 주는 축의 설정만 따르고 상대 축의 설정은 상관없다. `Keep`은 모서리나 축 끊김 표시 때문에 라벨을 빼지 않는다. `Chart::with_label_clearance(mode)`는 모든 축에 같은 값을 쓴다 |
| `angle_degrees` | `Option<f32>` | 눈금 라벨을 시계 방향으로 돌리는 각도(도, `-90..=90`, [#819](https://github.com/shim9610/figgy/issues/819)). `None`(기본값, JSON에서 생략)이나 `0`이면 수평이다. 각 라벨은 눈금에 가까운 끝을 축으로 돌고 축과의 거리는 그대로 둔다. x축 아래에서 `-45`는 눈금으로 올라가고 `45`는 눈금에서 내려간다. y축 라벨은 눈금 쪽 끝을 눈금에 둔다. 숫자 라벨은 나란히 돌린 두 라벨이 겹치지 않는 간격으로 솎는다. 여백 맞춤·히트·선택 상자·드래그는 돌린 블록의 외접 상자를 쓴다. 직교 차트와 색 막대에서만 그리며 다른 차트는 거부한다(`TextAngleChart`) |

축을 따라 겹치는 숫자 라벨은 일정 간격으로 일부만 표시하며, 눈금과 격자 설정은 바꾸지 않는다. 범주형 축은 라벨을 숨기는 대신 여러 줄로 엇갈려 그려 모든 범주의 이름을 남긴다(#205). 정밀도를 바꿔도 `out_margin`이나 제목 위치를 자동으로 바꾸지는 않으므로 긴 라벨에는 여백을 직접 늘리거나 `layout::auto_layout`을 호출한다. 이 함수는 각 축 띠를 라벨과 제목이 차지하는 폭에 바깥 끝 여유(그 끝에 놓인 글꼴 크기의 절반, 최소 8px)를 더한 크기로 맞추고(원래보다 좁아질 수도 있다), 라벨과 겹치는 제목에는 라벨 글꼴 크기의 절반만큼 라벨 옆에 놓는 오프셋을 주고, 너무 긴 소수 라벨을 `Power` 형식으로 바꾼 설정을 반환한다. 색상 막대의 눈금 라벨도 같은 형식 규칙을 사용한다.

`LabelFormat::Timestamp`는 숫자 좌표를 시간으로 표시한다. 기본값은 UTC 기준 Unix 초와 `AutoCalendar` 눈금 배치다. JavaScript 타임스탬프에는 `unit: TimestampUnit::Milliseconds`를, 한국 표준시(UTC+9)처럼 고정 시차를 적용하려면 `timezone: TimestampZone::FixedOffsetMinutes(540)`을 사용한다(타입은 `renderer::format`에 있다).
`AutoCalendar`는 라벨 너비를 측정해 달력상의 눈금 간격을 조절한다. `Pattern` 라벨이면 패턴이 출력하는 가장 작은 필드보다 촘촘한 간격을 고르지 않는다(`%f` 초 미만, `%S` 초, `%M` 분, `%H` 시, `%d` 일, `%m`·`%b` 월, `%Y` 연). 그래서 `%Y-%m`은 많아야 한 달에 눈금 하나를 두고 같은 월 라벨을 되풀이하지 않는다(#411). 그 간격으로 눈금 하나도 들지 않는 짧은 범위나 필드가 없는 패턴은 이전과 같이 고른다. `step: Some(CalendarStep::…)`(#357: `Day`, `Week { start: Weekday::Monday }`, `Month`, `Quarter`, `Year`)으로 단위를 정하면 그 단위의 경계마다 현지 자정에 눈금을 둔다. `period_labels: true`이면 라벨을 기간의 가운데에 놓고(월 머리글), 범위 안에 든 기간의 몫보다 넓은 라벨은 그리지 않는다. 라벨 방식 `TimestampLabelMode::Relative { origin, prefix }`("Week 0", "Week 1", …. `origin`이 든 기간부터 단위 수를 센다. `origin`은 형식의 `unit`으로 적은 정수 타임스탬프다)와 `Custom { origin, labels }`(기간 `n`에 호스트가 준 문자열. 목록을 넘어선 기간은 라벨을 그리지 않는다)에는 `step`이 있어야 한다. `%b`는 월의 영어 세 글자 이름을 쓴다. `default::default_calendar_timeline_config()`는 타임라인의 월요일 주 눈금 위에 월 머리글을 얹은 설정이다.
큰 Unix 시간 값에서도 작은 시간 차이를 보존하려면 네이티브에서는 `Renderer::add_hilo_column`, 웹에서는 `Float64Array`를 받는 `registerColumnF64` / `updateRegisterColumnF64`를 사용한다. GPU에는 `(hi: f32, lo: f32)` 쌍으로 저장된다.
[시간축 데모](https://github.com/shim9610/figgy/blob/master/crates/web/timestamp-demo.html)에서 시간 범위, 차트 너비와 출력 배율을 바꾸며 결과를 확인할 수 있다.

### `AxisTitleOptions` / `ChartTitleOptions`
| 필드 | 타입 | 의미 |
|---|---|---|
| `text` | `RichText` | 그리스 문자·위아래 첨자·굵게·기울임 등을 구간별로 지정한 텍스트. `align`(기본 `Left` / `Center` / `Right`)은 여러 줄 텍스트의 각 줄 위치를 정한다. |
| `visible` | bool | |
| `offset_x / y` | f32 | 제목 위치를 미세 조절하는 이동량(px). 여백 계산에는 반영하지 않으며 제목을 드래그한 결과가 여기에 누적된다. 좌·우 축 제목은 회전한 제목의 좌표계로 읽는다 |
| `angle_degrees` | `Option<f32>` | (축 제목 전용, #819) 제목을 중심을 축으로 시계 방향으로 돌리는 각도(도, `-90..=90`). 이동량은 그 쪽의 좌표계 그대로 읽는다. `None`(기본값, 생략)은 그 쪽의 기본 각도(x축 0, 왼쪽 -90, 오른쪽 90)다. 직교 차트의 축에서만 그리며 다른 차트와 색 막대 제목은 거부한다(`TextAngleChart`) |
| `top_margin` | f32 | 차트 제목 영역의 높이(`chart_title` 전용). 제목의 줄(글꼴의 줄 높이, 잉크가 그보다 더 멀리 닿으면 잉크)이 이 영역의 가운데에 놓이므로, 글꼴과 크기가 같은 제목은 글자와 상관없이 같은 기준선에 선다. 제목 헬퍼(`Chart::with_title`, 웹 `setTitle`)는 제목이 영역보다 높을 때 `layout::fit_chart_title_margin`으로 이 값을 늘리며, 설정에 직접 넣은 값은 그대로 둔다. |

### `RichText`의 수식

모든 리치 텍스트(제목, 축 제목, 범례, 주석, 시리즈 라벨)에 수식을 넣을 수 있다. `RichText::from_tex(tex, color, font_size, font)`는 `$…$` 또는 `\(…\)`(텍스트 스타일) 또는 `$$…$$`(디스플레이 스타일) 수식 구간이 있는 텍스트를 #45의 TeX 부분집합으로 변환하며, 오류에는 바이트 범위가 붙는다. 결과는 일반 구간이므로 다른 텍스트처럼 직렬화·편집·검증된다. 수식은 구간 목록 위의 트리다. 배치를 정하는 구간은 `math_node: { id, kind }`를, 노드 안의 구간은 바로 위 부모와 슬롯을 `math_parent: { id, slot }`으로 가진다. 노드가 먼저 오고 자손이 슬롯 순서대로 이어진다. id는 셀(줄바꿈·탭 사이) 안에서 증가하고 셀 안에서만 고유하며 중첩은 16단계까지다. 잘못된 트리는 JSON 파싱과 설정 검증에서 거부된다. 배치는 내장 New Computer Modern Math(또는 `RichText.font`가 가리키는 MATH 표가 있는 글꼴)의 OpenType MATH 표를 읽고, 수식은 루트 노드의 스타일(기본은 텍스트, `$$…$$`는 디스플레이)로 시작하며, 스케치 스타일에서도 수식은 수식 글꼴로 그린다. 종류와 슬롯은 위 영문 표를 따른다.

### `GridOptions`
| 필드 | 타입 | 의미 |
|---|---|---|
| `show_major_x/y` | bool | 주 격자선 |
| `major_x/y_color, _width, _style` | mixed | 주 격자선 모양(Solid / Dash / Dot 등 프리셋 11종) |
| `show_minor_x/y` | bool | 보조 격자선 |
| `minor_x/y_color, _width, _style` | mixed | 보조 격자선 모양 |

### `DrawStyle`
| 종류 / JSON mode | 의미 |
|---|---|
| `Precise` / 생략 또는 `{ "mode": "precise" }` | 기본 정밀 렌더러. 기본 직렬화에서는 `draw_style` 키가 생략됨 |
| `Sketch` / `{ "mode": "sketch", ... }` | 차트 전체 손그림 스타일. 선·산점도·오차 막대 시리즈를 그리고 막대·필드·등고선·벡터는 그리지 않는다(`draw_style_supports`로 확인). 옵션 메타데이터는 `DrawStyle::param_specs_for_mode("sketch")`(웹: `drawStyleParamSpecs("sketch")`)에서 조회한다 |
| `Milkyway` / `{ "mode": "milkyway", ... }` | 차트 전체 천체사진 스타일. 선·산점도·오차 막대 시리즈를 그리고 막대·필드·등고선·벡터는 그리지 않는다(`draw_style_supports`로 확인). 옵션 메타데이터는 `DrawStyle::param_specs_for_mode("milkyway")`(웹: `drawStyleParamSpecs("milkyway")`)에서 조회한다 |
| `Constellation` / `{ "mode": "constellation", ... }` | `ScatterLine` 전용 별자리 스타일. 데이터 점 위치의 별과 반투명 연결선을 그린다. 별 크기는 `point_size`를 따른다. 옵션 범위는 `DrawStyle::param_specs_for_mode("constellation")`(웹: `drawStyleParamSpecs("constellation")`)에서 조회한다. |

### `PolarOptions` (`Config::polar`)

`polar: None`(기본값, JSON에서 키 생략)은 직교 차트다. `Some`이면 같은 시리즈를 극좌표로
그린다. `bottom_x`가 각도 축, `left_y`가 반지름 축이 되어 눈금·라벨 스타일·제목을 그대로 쓰고
(반지름 축은 로그 스케일이 가능하며 각도 축은 선형이고 뒤집지 않아야 한다), `top_x`와 `right_y`는
그리지 않는다. `left_y.min` / `max`는 반지름을 안쪽 고리와 바깥 고리 사이에 대응시킨다.
`bottom_x.min` / `max`(`Chart::set_x_range`가 쓰는 값)는 어떤 각도 눈금·스포크·라벨을 그릴지만 정하고
각도 변환에는 쓰이지 않는다. 따라서 각도 컬럼의 한 바퀴는 언제나 `zero_angle_degrees`에서 시작하는
전체 원이며, 원의 일부만 보이려면 `sector`를 쓴다.
플롯은 데이터 영역 안에서 각도 라벨 한 줄이 들어갈 자리를 남긴 가장 큰 원이다
(`Config::polar_geometry`).

| 필드 | 의미 |
|---|---|
| `zero_angle_degrees: f64` | 각도 값 0이 가리키는 화면 방향(오른쪽에서 반시계 방향으로 잰 도). 0은 오른쪽(기본), 90은 위 |
| `clockwise: bool` | 각도 값이 화면에서 시계 방향으로 커지는지. 기본 `false`(반시계, 수학 관례) |
| `angle_unit: AngleUnit` | `Degrees`(기본) 또는 `Radians`. 각도 컬럼과 `sector`를 읽는 단위 |
| `sector: Option<[f64; 2]>` | `angle_unit` 단위의 가시 각도 창. 한 바퀴 이하이며 경계에서 클립된다. `None`(기본)은 전체 원이고, 축 범위 밖 각도는 `cos`/`sin`이 두는 자리에 그린다. 감싸기·정렬·중복 제거는 하지 않는다 |
| `inner_radius_fraction: f32` | 바깥 반지름에 대한 중앙 구멍 비율, `0.0..=0.9`. `left_y.min`이 이 고리에 놓인다 |
| `interpolation: PolarInterpolation` | `Chord`(기본): 두 표본 사이 세그먼트는 화면에서 직선. `Arc { pieces }`(1~64): (각도, 반지름)에서 선형 보간한 점들을 잇는 `pieces`개의 현으로, 반지름이 일정하면 고리를 따른다. 대시와 피킹도 같은 조각을 따라간다 |
| `radial_label_angle_degrees: Option<f64>` | 반지름 축 선과 눈금 라벨이 놓이는 반직선의 화면 방향(도). 반직선을 드래그하면 바뀌고 그 각도가 저장된다. `None`(기본값, JSON에서 키 생략)이면 레이아웃이 정한다([#417](https://github.com/shim9610/figgy/issues/417)). 범주 막대가 있으면 렌더러의 맞춤(`fit_ranges`, `Fitted` 차트 등록, `commit_auto_fit_all`, `fit_radial_labels`)이 행마다 그려지는 누적 끝을 GPU에서 모아, 쐐기 위에 놓이는 반지름 라벨이 가장 적은 범주 칸 사이의 반직선을 저장한다. `None`인 동안에는 `DEFAULT_RADIAL_LABEL_ANGLE_DEGREES`(90, 위)로 그린다. 저장된 각도는 맞춤이 옮기지 않으며, 이전 릴리스가 쓴 문서에는 각도가 저장되어 있다 |
| `grid_shape: Option<GridShape>` | 고리를 잇는 모양. `Circle`(기본, `None`, JSON에서 키 생략)은 원을 그리고, `Polygon`은 범주형 각도 축의 범주마다 현으로 각 고리와 바깥 고리를 잇는다(레이더의 거미줄 격자). 범주형 각도 축이 필요하다 |
| `hide_first_radius_label: bool` | 가장 안쪽 반지름 고리의 라벨을 그리지 않는다. 바람장미의 무풍 원 가장자리처럼 쓴다. 고리와 눈금은 그대로 그린다. 기본값 `false`, JSON에서 키 생략([#259](https://github.com/shim9610/figgy/issues/259)). `radius_labels_skipped`가 0이어도 적용된다 |
| `radius_labels_skipped: Option<u32>` | 상자가 그려진 막대 위에 놓여 건너뛰는 가장 안쪽 반지름 라벨의 개수([#417](https://github.com/shim9610/figgy/issues/417)). 고리와 눈금은 그대로 그린다. `None`(기본값, JSON에서 키 생략)이면 건너뛰지 않으며, 반직선을 고르는 맞춤이 함께 채운다. 반직선이 저장되어 있으면 그 반직선에서 센다. 저장된 개수는 덮어쓰지 않는다 |

**범주형 각도 축.** `bottom_x.categories`가 있으면 각도 축은 범주형이다. `n`개 중 `i`번째 범주는
`zero_angle_degrees`에서 `clockwise` 방향으로 한 바퀴(또는 `sector`)의 `i / n` 자리에 놓이므로
각도 컬럼에는 범주 위치 `0..n`을 담는다. 스포크는 범주마다 하나씩 `categories[i].label`을 달고,
고리는 반지름 주 눈금에 놓이며, 각도 보조 눈금은 그리지 않는다. 반지름 축은 숫자 축 그대로다.
레이더 시리즈(`DataRenderType::Radar`)가 이 축을 쓴다([RADAR.md](RADAR.md) 참고).

격자는 `*_y` 필드를 반지름 눈금의 고리로, `*_x` 필드를 각도 눈금의 스포크로 그린다. 각도 축은
바깥 고리이며 눈금은 바깥쪽을 향하고 라벨은 둘레에 놓인다. 전체 원에서는 두 눈금이 겹치는
자리(0과 360)에 스포크와 라벨을 하나만 그린다. 각도 라벨은 `LabelFormat::Degrees`(`90°`)와
`LabelFormat::Radians`(`π/2`, `3π/4`, `0.4π`)로 적는다. `left_y.min`보다 작은 반지름은
그리지 않으며(선은 거기서 끊긴다), 로그 반지름 축의 0 이하 표본은 직교 로그 축처럼
가린다. 그 밖에 시리즈가 그리는 모든 것은 플롯에 클립된다. 바깥 고리 밖(반지름 축을 확대해
`left_y.max`를 넘는 반지름), 구멍 안, 섹터 경계 너머의 도형은 직교 차트의 데이터 영역 scissor처럼 그
자리에서 잘리므로 표본이 섹터 밖에 있는 세그먼트도 경계까지는 그려진다. 섹터 밖 마커는 그리지도
고르지도 않으며, 선 조각은 그려진 곳에서 고를 수 있다. 선 채움(`LineFill::ToBaseline`)은 기준선 고리까지 채우며, 기준선이 축 시작값 이하이면 안쪽 고리(구멍이 없으면 중심)까지 채운다.

검증(`Config::validate_polar`, `InvalidConfig { field: "polar" }`로 보고): 유한한 각도,
범위 안의 `inner_radius_fraction`, `start < end`이고 한 바퀴 이하인 섹터, `1..=64`의 호 조각 수,
선형이며 뒤집지 않은 각도 축(`clockwise`를 쓴다), `Polygon` 격자일 때 범주형 각도 축, 그리고 `overlays` 없음. 극좌표 형태가 없는
시리즈는 `InvalidSeriesConfig`로 거부한다: 히스토그램, 이미지, 오차 막대, 스템, 벡터 등. `Arc`는
선형 보간 선이 필요하다. 히트맵과 등고선은 셀을 (각도, 반지름)의 고리 부채꼴로 그리며(#208), 육각
격자와 `Polygon` 격자 위의 필드는 거부한다([극좌표 플롯](POLAR.md#히트맵과-등고선)). 스트리밍 소스는 거부한다. 주석은 비율 앵커로만 놓으며, 기준선
(`ReferenceLine`)·구간(`Span`)·데이터 앵커는 건너뛴 것으로 보고한다(`NoValueAxis`). 서브플롯은
각자 `polar`를 가지므로 한 문서에 극좌표 패널과 직교 패널을 섞을 수 있다.

드래그는 극좌표 프레임을 따른다. 반지름 축 반직선(`"axis_left"`)은 중심을 축으로 돈다. 포인터 위치가
있으면(`Draggable::drag_from`, `Config::nudge_from`, 웹 래퍼의 `onMove`가 보내는 값) 포인터의 각도를 그대로
따르고, 없으면(`drag_by`, 키보드 이동) 바깥 고리 위의 점이 드래그의 반직선 수직 성분만큼 따라간다.
결과는 `radial_label_angle_degrees`에 기록된다. 각도 축은 바깥 고리, 곧 데이터 경계이므로
`"axis_bottom"`은 히트 영역도 분리(`line_offset`)도 없다. 각도 눈금 라벨(`"tick_labels_bottom"`)은
각자 자기 스포크를 따라 움직인다. 포인터 위치에서의 반경 성분(없으면 0도 스포크)이
`bottom_x.label_style.label_offset_y`에 누적되며 양수가 바깥쪽이고 `label_offset_x`는 효과가 없다.
반지름 눈금 라벨(`"tick_labels_left"`)은 반직선을 기준으로 움직인다. `left_y.label_style.label_offset_x`는
반직선 방향(바깥이 양수), `label_offset_y`는 수직 방향(라벨이 놓인 쪽, 반직선에서 반시계 방향이 양수)이라
반직선이 돌아도 같은 자리를 지킨다. 상단·우측 축은 그리지 않으며 제목을 포함해 아무것도 등록하지
않는다. 차트 제목, 하단·좌측 축 제목, 범례, 데이터 영역, 주석은 직교 차트의 규칙을 그대로 따른다.

### `ParallelOptions` (`Config::parallel`)

`parallel: None`(기본값, JSON에서 키 생략)은 직교 차트다. `Some(ParallelOptions { axes })`(JSON `{ "parallel": { "axes": [..] } }`, [#141](https://github.com/shim9610/figgy/issues/141))는 평행 좌표 차트를 그린다. `bottom_x`의 범주마다 세로축 하나를 범주 순서대로 그 자리에 세우고, 축마다 자기 범위 `ParallelAxis { min, max, inverted, scale, label_offset }`를 가진다(`inverted`·`scale`·`label_offset`의 기본값은 `false`, `Linear`, `[0, 0]`). [`Parallel`](#평행-좌표) 시리즈는 행마다 축을 가로지르는 꺾은선 하나를 그리며, 값은 자기 축의 `(v − min) / (max − min)`(로그 축은 `log10`, `inverted`면 뒤집음)에 놓인다. 범주형 `bottom_x`가 축 이름을 맡고(라벨·끌기·제목은 다른 범주형 축과 같다), `left_y`는 정규화 띠를 나타낼 뿐 그리지 않는다.

축마다 `left_y`의 스타일로 자기 범위의 축선, 주·보조 눈금, 눈금 라벨을 그린다. 눈금 라벨은 축마다 별도 요소(`Element::ParallelAxisLabel(i)`, 히트 id `parallel_axis_labels_{i}`)이며 끌면 그 축의 `label_offset`에 기록된다.

모양 필드 둘([#357](https://github.com/shim9610/figgy/issues/357))은 기본값일 때 JSON에서 생략한다.
- `names_on_top`(기본값 `false`)은 축 이름, 즉 `bottom_x`의 라벨(히트 id `tick_labels_bottom`)을 플롯 위에 놓는다. `bottom_x`의 축선·눈금·제목은 아래에 남고, 레이아웃 맞춤이 위쪽 띠를 이름에 맞춘다.
- `label_backdrop`(기본값 `None`)은 평행 눈금 라벨마다 뒤에 그 색의 상자를 칠한다. 상자는 라벨을 글꼴 크기의 0.15배(`parallel::LABEL_BACKDROP_PAD`)만큼 넓힌 크기이며 축의 라벨 요소에 속하므로 라벨과 함께 맞고, 선택되고, 끌린다.

`default::default_parallel_config()`는 새 차트용 기본 설정이다.
- 이름은 위에, 배경 상자는 불투명도 0.8의 흰색이다.
- `left_y`는 `0..1`이고 제목을 숨기며, 회색 축선과 바깥쪽 주눈금만 두고(보조 눈금 없음) 눈금 라벨은 14 px다.
- `bottom_x`는 축선과 눈금이 없다.
- 격자와 테두리가 없다.

호스트는 그다음 `parallel_mut().axes`와 `bottom_x.categories`를 채운다. 이 설정은 `LayoutState::Fitted`이므로 이것으로 만든 차트는 위쪽 띠가 이름에 맞춰진 채 생성되고, 편집한 뒤에도 맞춤을 유지한다. `SeriesConfig::parallel`의 행은 시리즈 색 그대로 불투명하게 그리므로 색 순환은 여전히 지정되지 않은 것으로 본다. 행을 옅게 하려면 테마의 `ParallelTheme::line_opacity`(계열 멤버에서는 0.5)나 호스트가 정한 알파를 쓴다.

검증 규칙과 축 맞춤은 [평행 좌표](#평행-좌표)에 정리했다. 주석은 비율과 `bottom_x`의 데이터 기준점으로 놓이고, 서브플롯은 각자 `parallel`을 가진다.

### `LayerRef` / `AnnotationLayer`

모든 차트 종류(`Config`, `RadialChart`, `CategoricalChart`, `BoxPlotChart`,
`RadarChart`)가 공유하는 레이어 필드다.

| 필드 | 의미 |
|---|---|
| `active_layer: LayerRef` | 포인터 상호작용을 받는 레이어. `Base`(기본값, JSON에서 생략), `Overlay(index)`, `Annotations`, `Subplot(index)`, `SubplotOverlay(subplot, overlay)` 중 하나다. 히트 맵에 어느 레이어의 요소를 등록할지 정하며(`HitMap::for_active_layer`), `Annotations`일 때는 주석 항목을 차트 자체 히트 맵 위에서 먼저 검사하고 다른 레이어에서는 클릭이 주석을 통과한다(`ChartView::hit_test_active_layer`, `BoundedAnnotationFrame::route_active_layer`). 요소 선택(`selected`, `picked_data`)은 그 아래 단계이고 레이어가 바뀌면 데이터 선택을 뺀 요소 선택을 지운다. 범위 밖의 `Overlay`·`Subplot` 인덱스는 `Base`로, 오버레이가 없는 `SubplotOverlay`는 그 `Subplot`으로 읽고 저장한다. 원형 차트와 이전 문서(범주형 막대·박스플롯·레이더)에는 오버레이와 서브플롯이 없으므로 이들은 `Base`로 되돌린다(`RadialChart`의 `active_layer()` / `set_active_layer`, 바뀌면 세터가 `decorations.selected`를 지운다. `CategoricalChart`, `BoxPlotChart`, `RadarChart`에는 읽기 전용 `active_layer()`가 있다). |
| `annotations: AnnotationLayer { visible, items }` | 전용 주석 층. `items`를 그리는 순서대로 담으며, 구간(span)은 기준 패널의 데이터 아래 층에 기준 패널 범위로 잘라, 나머지는 문서 전체를 덮는 위 층에 합성하되(위 층 래스터는 문서 영역 크기이며 서브플롯과 인셋까지 모든 패널 다음에 그리므로, 서브플롯 위로 뻗은 항목은 그 위에 그려지고 포인터도 그곳에서 닿는다. #414) 켜고 끄기·선택·편집은 한 단위로 다룬다. `visible = false`이면 모든 항목을 숨기며, 이 값을 바꿔도 차트를 다시 래스터하지 않는다. 기본값(보임, 항목 없음)과 빈 `items`는 JSON에서 생략한다. |

오버레이 요소는 `DecorationId::Overlay { layer, inner }`(`overlay_<n>:<inner id>`, 아래 `OverlayLayer` 참고),
주석 항목은 `items` 안의 위치로 `DecorationId::Annotation(index)`(`annotation_<n>`)로 식별한다.

#### `Annotation`

| 필드 | 타입 | 의미 |
|---|---|---|
| `id` | `String` | 재정렬에도 유지되는 호스트용 자유 라벨. 기본값은 빈 문자열이며 그때 JSON에서 생략한다 |
| `visible` | `bool` | 숨긴 항목은 그리지도 히트 맵에 등록하지도 않고 기하만 보존한다. 기본 `true`, 그때 생략 |
| `kind` | `AnnotationKind` | 아래 종류 중 하나(도형 `Rect`·`Ellipse`·`Polygon`과 그림 `Image`는 영어 표 참고). 다른 enum처럼 외부 태그 방식(`"kind": {"Span": {...}}`)이다 |

| `AnnotationKind` | 필드 | 그리는 위치와 방식 |
|---|---|---|
| `ReferenceLine` | `axis: AnnotationAxis`, `value: f64`, `style: AnnotationLineStyle`, `label: Option<RichText>`, `below: bool` | 장식 위 층. `below`이면 데이터 아래 층(#771, `false`는 JSON에서 생략). 플롯 영역 전체를 가로지르는 선. `X`면 세로선, `Y`면 가로선이며 라벨은 선의 위쪽(`X`) 또는 왼쪽(`Y`) 끝 안쪽에 두고 언제나 데이터 위에 그린다 |
| `Span` | `axis: AnnotationAxis`, `from: f64`, `to: f64`, `fill: Color` | 데이터 아래 층. 반투명 채움이 데이터를 물들이지 않는다. `from`과 `to` 사이의 띠를 플롯 영역에 잘라 그리며, 일부만 벗어나면 잘라 그리고 전부 벗어나면 건너뛴다 |
| `Text` | `anchor: Anchor`, `text: RichText`, `box_style: Option<BoxStyle>`, `align: NoteAlign`, `angle_degrees: Option<f32>` | 장식 위 층. `angle_degrees`(#819, 시계 방향, `-90..=90`, `None`이면 생략)는 블록과 상자를 앵커를 축으로 돌린다. 텍스트 블록(상자가 있으면 상자)에서 `align`이 가리키는 점을 앵커에 두며 패널 안이면 어디든 놓을 수 있다. 패널을 벗어나는 블록은 건너뛴다. `align`(#258)의 기본값은 `TopLeft`(생략)이고 `Top`, `TopRight`, `Left`, `Center`, `Right`, `BottomLeft`, `Bottom`, `BottomRight`를 쓸 수 있다. `Ratio` 앵커 `(1, 1)`과 `BottomRight`이면 플롯의 오른쪽 아래 모서리에 놓인다. `AnnotationLayer::add_corner_note(text, corner)`가 플롯의 모서리나 변 가운데에 이런 메모를 추가하고 그 인덱스를 돌려준다. 메모는 자기 글을 직접 가지며(예: 차트 값의 단위) 다른 텍스트 항목처럼 옮기고, 선택하고, 숨기고, 고칠 수 있다 |
| `Arrow` | `from: Anchor`, `to: Anchor`, `style: ArrowStyle`, `text: Option<RichText>` | 장식 위 층. `from`에서 `to`로 향하는 선과 `to` 끝의 채운 삼각형 머리. 라벨은 선 중점 옆 위쪽에 가운데 정렬한다 |

`AnnotationAxis`는 모든 차트에서 `X`(화면 가로)와 `Y`(화면 세로)다. Cartesian 차트는
데이터 변환이 쓰는 `bottom_x` / `left_y`에 대응하며 시리즈와 같은 선형·로그 규칙을 따른다
(로그축의 0 이하 값은 위치가 없다). 막대·박스 차트는 방향에 따라 대응한다. `Vertical`이면 `X`가
범주 인덱스, `Y`가 값 축이고 `Horizontal`이면 반대다. 범주 축은 범주를 세며 첫 범주의 중심이
좌표 `0`이므로 `-0.5..0.5`가 첫 범주의 슬롯이다. 원형 차트와 극좌표 `Config`(`polar: Some`, 레이더 차트 포함)에는
분리된 값 축이 없으므로 `Ratio` 앵커만 놓을 수 있고, 데이터 앵커와 `ReferenceLine`·`Span`은 건너뛴 것으로
보고한다(`NoValueAxis`).

`Anchor`는 `{"Data": {"x": f64, "y": f64}}`(두 문서 축의 좌표. 확대·범위 변경을 따라간다)
또는 `{"Ratio": {"x": f32, "y": f32}}`(플롯 영역의 비율. `(0, 0)`이 왼쪽 위, `(1, 1)`이 오른쪽
아래이며 화면에 고정된다) 중 하나다. `0..1` 밖의 비율은 텍스트 상자나 화살표 끝을 플롯 밖,
패널 안에 둔다. `Anchor::converted(&space, kind)`는 화면 위치를 유지한 채 종류를 바꾼다.

스타일은 모두 `serde(default)`이며 기본값은 다음과 같다.

| 타입 | 필드 |
|---|---|
| `AnnotationLineStyle` | `color`(짙은 회색), `width: f32`(1.5), `style: LineStylePreset`(`Solid`) |
| `BoxStyle` | `fill`(흰색, 알파 0.9), `border_color`(짙은 회색), `border_width`(1.0), 테두리와 글자 사이 `padding`(4.0) |
| `ArrowStyle` | `line: AnnotationLineStyle`, `head_length`(10.0), `head_width`(8.0), `to` 끝의 `head: ArrowHead`(기본값 `Filled`, 생략), `from` 끝의 `tail: ArrowHead`(기본값 `None`, 생략). `ArrowHead`는 `Filled`, `Open`(선 두 개), `Barbed`(깊이의 60 %까지 파인 촉), `Round`(끝에 놓인 지름 `head_width`의 원), `Flat`(끝을 가로지르는 막대, 억제 표시), `None` 중 하나다(#830). 양 끝을 모두 쓰면 각 끝은 화살대의 절반까지만 차지한다 |

선 굵기·글자 크기·여백·화살표 머리 같은 픽셀 치수는 `Config::scaled`로 차트의 다른 치수와
함께 배율이 적용되므로 2배 출력은 1배 히트 맵과 같은 기준으로 2배 크기로 그린다. 값과 앵커는
배율과 무관하다.

검증(`AnnotationLayer::validate`, 설정 검증에 포함)은 항목 1024개 이하, 제어 문자 없이 160자 이하인
`id`, `0..1`의 유한한 색, 선 굵기·상자 테두리 굵기·상자 여백 `0..64`, 화살표 머리 `0..256`, 차트
제목과 같은 리치 텍스트 제한(글자 크기 6..160, 512 세그먼트, 8줄)을 본다. 글자 크기 한도는 문서 자체의
픽셀 기준이다. 표시 배율(`set_display`, `ViewOptions::with_display_scale`)이나 내보내기 배율은 9px 글자를
0.3배에서 2.7px로 거부 없이 그린다(#799). 작게 보여 줄 때는 이 배율을 쓰고, 호스트가 직접 줄인 문서
(`Config::scaled`)는 그림일 뿐 등록할 문서가 아니다. 유한하지 않은 값과 앵커는 오류가 아니다. 래스터가 그 항목을
건너뛰고 문서에는 그대로 두며 `RenderWarning::AnnotationSkipped { index, reason }`으로
알린다. 이유는 `NonFinite`, `NoValueAxis`(원형·극좌표·레이더 차트의 데이터 앵커, 기준선, 구간), `OutOfRange`(축
범위나 패널 밖), `EmptyText` 중 하나다. 주석은 데이터 영역 여백 계산에 참여하지 않으며(텍스트
상자를 추가해도 플롯이 줄지 않는다) 자동 라벨 배치기가 밀어내지도 않는다.

### `OverlayLayer` (`Config::overlays`)

오버레이 레이어는 자기가 나열한 시리즈를 공유 데이터 영역 위에 그리고, 자기 축이나 부모의 축으로
스케일한다. 기본값은 부모의 X 축을 따르고 오른쪽에 자기 Y 축을 두는 것, 곧 두 번째 Y 축이다.
`link_x`를 끄면 위쪽에 자기 X 축도 생기므로 다른 격자나 다른 시계로 기록한 시리즈를 겹쳐 그릴
수 있다. `link_y`를 켜면 부모의 왼쪽 Y 축을 따르고 자기 Y 축은 그리지 않는다. `overlays`의
기본값은 빈 목록이며 그때 JSON에서 키를 생략한다. 레이어가 있어도 문서는 하나의 `Config`다.
차트 영역, 제목, 그리드, 합친 범례, 색상 막대, `draw_style`은 부모에 한 번만 있고 아래 필드만
레이어마다 있다. 원형 차트에는 오버레이가 없고, 비상주 스트리밍은 오버레이가 있는 문서를
거부한다.

| 필드 | 타입 | 의미 |
|---|---|---|
| `y_axis` | `AxisOptions` | 오른쪽에 그리는 오버레이 자기 Y 축. `min` / `max` / `scale` / `inverted`가 이 레이어 시리즈의 픽셀 변환을 정한다. `out_margin + major_tick_length`가 공유 오른쪽 여백 안의 띠이며, 오른쪽 여백은 부모 `right_y`와 그려지는 모든 오버레이 Y 축의 띠 중 가장 넓은 값이다(`Config::margins`). 기본값은 왼쪽 축 기본 옵션(라벨·축선 보임)이다. `link_y`가 켜져 있으면 쓰지 않는다. |
| `link_x` | `bool` | `true`(기본값, JSON에서 생략): 이 레이어 시리즈를 부모의 `bottom_x`로 스케일한다. `false`: `x_axis`로 스케일한다. |
| `x_axis` | `AxisOptions` | 오버레이 자기 X 축. `link_x`가 꺼져 있으면 위쪽에 그린다. 그 띠는 `y_axis`의 띠가 오른쪽 여백에 들어가듯 공유 위쪽 여백에 들어간다. 기본값이면 JSON에서 생략한다. `AxisOptions::overlay_x(title, color)`(`helpers`)로 만들 수 있다. |
| `link_y` | `bool` | `false`(기본값, JSON에서 생략): 이 레이어 시리즈를 `y_axis`로 스케일한다. `true`: 부모의 `left_y`로 스케일하며, 오버레이는 Y 축을 그리지 않고 오른쪽 띠도 차지하지 않는다. |
| `series` | `Vec<String>` | 이 레이어가 스케일하는 시리즈 id. 차트의 단일 시리즈 목록에서 참조한다. 한 id는 최대 한 오버레이에만 속할 수 있고(`Config::validate_overlays`), 선언이 없는 id는 무시하며, 나머지 시리즈는 기본 레이어에 속한다. 비어 있으면 JSON에서 생략한다. |
| `legend` | `Option<Legend>` | 이 레이어 패널에 그리는 범례. `None`(생략)이면 부모의 합친 범례 하나가 모든 레이어의 시리즈를 나열한다. |

연결한 쪽도 오버레이 자기 축은 문서에 그대로 남으므로, 연결을 다시 끄면 그 축이 돌아온다. 두
자기 축은 연결 여부와 상관없이 부모의 축과 같은 규칙으로 검사한다(`overlays.x_axis`,
`overlays.y_axis`). 둘 다 로그·확률·범주 축이나 끊긴 축이 될 수 있고, 그룹 머리말
(`category_groups`)은 둘 다 받지 않는다. `OverlayLayer::own_x()` / `own_y()`는 자기 축을, 연결된
쪽은 `None`을 돌려주고, `Config::scaling_axes(Some(i))`는 오버레이 `i`가 쓰는 X·Y 축을 돌려준다.

렌더러는 `Config::expand()`로 문서를 레이어마다 하나의 내부 패널로 그린다. 기본 패널은
오버레이를 뺀 부모다. 오버레이 패널은 그리드·제목·색상 막대를 그리지 않는다. 데이터 변환은
오버레이가 따르는 축을 숨긴 사본에 실어 읽고, 자기 축은 직접 그린다. `link_x`가 꺼져 있으면
`x_axis`를 위쪽에, `link_y`가 켜져 있지 않으면 `y_axis`를 오른쪽에 그린다. 모든 패널의 여백을
그룹 여백으로 올리므로 `data_area()`는 모든 패널과 부모에서 같은 사각형이며
`Expansion { panels, data_area }`로 돌려준다. 확장은 문서를 바꾸지 않고, 확장한 패널은
직렬화하지 않으므로 JSON에는 부모 `Config` 하나만 저장된다. 오른쪽과 위쪽 여백은 그룹이 함께
쓴다. 데이터 영역 가장자리 드래그나 `fit_to_data_area`는 부모의 `right_y.out_margin`이나
`top_x.out_margin`으로 그룹 띠를 쓰고, 그쪽의 모든 오버레이 띠를 그 안으로 맞춘다.
`Config::scaled`는 오버레이 축과 범례도 부모와 같은 규칙으로 배율을 적용한다. 부모의 `right_y`와
`top_x`는 적힌 대로 두므로, 오버레이 축이 그 띠를 독점하게 하려면 그 축선과 눈금을 끈다. 한쪽에
오버레이 축이 여럿이면 그 띠를 함께 쓰며, `line_offset`으로 하나를 플롯 가장자리에서 떼어 놓을
수 있다.

`active_layer`는 상호작용 대상 레이어 하나를 가리키고(`Config::active_layer()`는 범위 밖
인덱스를 `Base`로 읽고 `set_active_layer`가 저장한다) `Config::layer_of_series(id)`는 시리즈를
스케일하는 레이어를 답한다. 히트 맵·선택·출력 동작은 [상호작용 가이드(영문)](INTERACTION.md#overlay-layers)에 있다.
`Chart::set_overlay_y_range(layer, min, max)`와 `Chart::set_overlay_x_range(layer, min, max)`는
오버레이의 범위를 정하고 눈금을 함께 맞춘다(연결된 쪽은 부모의 범위를 정한다).
`Chart::with_overlay`는 두 번째 Y 축을, `Chart::with_overlay_xy`는 두 축이 모두 자기 것인
오버레이를 더하며, [examples/overlay_axes.rs](examples/overlay_axes.rs)는 두 Y 축을 그리는
예제다.

### `Subplot` (`Config::subplots`)

서브플롯은 같은 문서에 그리는 차트 하나다. `subplots`의 기본값은 빈 목록이며 그때 JSON에서
키를 생략한다. 각 서브플롯은 자기 `chart_area`(부모와 같은 표면 좌표), 축 4개,
제목, 그리드, 범례, 색상 막대, 스타일, 오버레이 레이어를 모두 가진 완전한 Cartesian 차트이며,
링크로 묶지 않으면 부모나 다른 서브플롯과 아무것도 공유하지 않는다. 문서 자체의 `Config`가
첫 번째 차트이므로 2×2 그리드는 부모 하나와 서브플롯 셋이다.

서브플롯의 `chart_area`는 문서 어디에나 둘 수 있다([#205](https://github.com/shim9610/figgy/issues/205)). 부모 옆, 다른 패널 위,
또는 어느 패널의 데이터 영역 안에 두면 인셋이 되어 그 패널 다음, 그 패널의 다음 형제 앞에
그린다(`layout::inset_paint_order`; `Config::insets`는 인셋을 아래부터 차례로,
`Config::subplot_at`은 한 점에서 맨 위에 그려진 서브플롯을 알려 준다).
`Config::set_subplot_area(index, area)`는 테두리를 놓는다. 서브플롯의 플롯이 들어가야 하고,
오류이면 문서는 바뀌지 않는다. 기본 레이어에서 모든 서브플롯의 테두리는 선택할 수 있는
요소다(`subplot_<i>:frame`, `Element::SubplotFrame`). 서브플롯의 플롯을 누르면 테두리가
선택되고, 끌면 서브플롯이 정수 픽셀 단위로 움직이며, 조절점은 크기를 바꾼다
(`Element::SubplotFrameEdge`). 부모 차트 안이든 밖이든 상관없다. 테두리가 문서의 위나 왼쪽
가장자리를 넘으면 문서 전체를 그만큼 밀어 좌표가 음수가 되지 않게 한다. 자세한 내용은
상호작용 가이드의 ["Subplots"](INTERACTION.md#subplots)를 참고한다.

| 필드 | 타입 | 의미 |
|---|---|---|
| `config` | `Config` | 서브플롯의 차트. 그 `overlays`는 서브플롯 안의 오버레이 레이어다(중첩은 한 단계라서 그 `subplots`는 비어 있어야 한다). 주석 층은 문서에 하나뿐이고 부모에 있으므로 그 `annotations`는 기본값이어야 한다. 주석이 있는 서브플롯은 `RuleKind::SubplotAnnotations`(`FiggyError::InvalidConfig`)로 거부한다. 서브플롯에 붙일 주석은 부모 레이어에 `Anchor::Ratio`로 둔다. 비율은 부모 플롯 영역 기준이며 `0..1` 밖도 허용하므로 문서의 어느 패널에든 닿는다. `Anchor::Data`는 부모의 축만 읽는다. 그 `active_layer`는 무시한다. |
| `series` | `Vec<String>` | 이 서브플롯이 그리는 시리즈 id. 문서의 단일 시리즈 목록에서 참조하며 서브플롯 오버레이가 스케일하는 시리즈도 포함한다. 한 id는 최대 한 서브플롯에만 속하고 부모 오버레이에는 속할 수 없다(`Config::validate_subplots`). 선언이 없는 id는 무시한다. 비어 있으면 JSON에서 생략한다. |
| `link_x` | `Option<CellRef>` | `None`(기본값, 생략)이면 X 축은 서브플롯 자신의 것이다. `Some(CellRef::Parent)` 또는 이 서브플롯보다 작은 `j`의 `Some(CellRef::Subplot(j))`이면 `bottom_x`의 범위·스케일·방향·눈금 간격(`major_spacing`, `minor_count`, `log_ticks`, 그 간격을 읽는 단위 `unit`)이 대상의 `bottom_x`를 따른다. 축선·라벨·제목 스타일은 서브플롯 자신의 것이다. |
| `link_y` | `Option<CellRef>` | `left_y`에 대해 같은 규칙. |
| `marker` | `Option<InsetMarker>` | 이 서브플롯이 확대해 보여 주는 곳을 부모에 표시한다([#205](https://github.com/shim9610/figgy/issues/205)). `window: Option<[[f64; 2]; 2]>`는 부모 데이터 좌표의 `[[x0, x1], [y0, y1]]`이며, `None`(기본값, 생략)이면 인셋에서 유도한다(`Config::inset_window`): y는 인셋의 `left_y` 범위이고, x는 범주형 `bottom_x`이면 인셋이 id로 가리키는 범주들의 부모 칸(인셋 자신의 창으로 잘라서), 아니면 인셋의 `bottom_x` 범위다. `line`(`AnnotationLineStyle`, 기본값은 가는 회색 선)은 창의 테두리와 연결선을 그리고, `connectors`(기본값 `true`)는 창의 마주보는 모서리에서 인셋의 플롯으로 가는 연결선을 그릴지 정한다. 마커는 그릴 때마다 다시 놓이므로(`Config::emit_inset_markers`, 인셋까지 모든 패널 위에 있는 문서의 주석 위 층에. 창은 인셋이 놓인 패널, 곧 앵커의 부모나 프레임을 담은 플롯의 패널의 축으로 투영하고 그 패널의 플롯에 맞춰 자른다. #414. 부모가 보여 줄 수 있는 것보다 가는 창은 선 두께의 열 배로 그린다) 래스터·SVG·PDF가 옮기거나 크기를 바꾸거나 확대한 인셋과 부모의 뷰 변화를 따른다. 선택할 수는 없다. 인셋 자체를 선택한다. `None`(기본값, JSON에서 생략)이면 아무것도 표시하지 않는다 |
| `text_scale` | `SubplotTextScale` | 서브플롯의 글자가 셀 크기를 따르는 방식([#292](https://github.com/shim9610/figgy/issues/292)). `Auto`(기본값, JSON에서 생략)이면 서브플롯의 글자를 저장된 크기에 `Config::subplot_text_factor(i)`를 곱한 크기로 그린다(아래 "글자 배율" 참고). `Fixed`이면 저장된 크기 그대로 그린다. |
| `anchor` | `Option<InsetAnchor>` | 인셋이 부모 플롯 안에 놓인 자리([#392](https://github.com/shim9610/figgy/issues/392)). `InsetAnchor { parent: CellRef, frame }`이고 `frame`은 부모 데이터 영역에 대한 비율로 적은 테두리의 가장자리 `[[left, right], [top, bottom]]`이다. `Some`이면 이 값이 배치를 정한다. 부모 플롯을 움직이는 호출마다(`Config::follow_parent_areas`) 여기서 `config.chart_area`를 다시 정하며, 인셋 플롯에 필요한 크기로 키우고 부모 플롯 안에 둔다. `None`(기본값, JSON에서 생략)이면 테두리가 배치를 정한다. 부모 플롯을 처음 움직이는 호출이 테두리에서 앵커를 쓰고, 테두리 드래그·크기 조절과 `Config::set_subplot_area`는 놓인 테두리에서 앵커를 쓰며 모든 플롯 밖에 놓인 테두리에서는 지운다. 앵커가 있는 인셋의 `chart_area`를 호스트가 직접 정하려면 `set_subplot_area`를 쓰거나 앵커를 지운다 |

링크 묶음에는 값이 하나뿐이다. `Config::subplot_config(i)`는 링크된 축을 체인의 뿌리에서 복사해
서브플롯 `i`를 해석하고, `Config::sync_subplot_links(previous)`는 링크된 필드를 뿌리와 같게
저장한다. 편집 전 문서(`previous`)를 넘기면 구성원 축의 편집을 먼저 뿌리로 옮기므로, 링크된 축에
새 범위를 쓰면 묶음 전체가 움직인다. 같은 호출에서 뿌리와 구성원을 함께 고쳤다면 뿌리의 편집이
이긴다. `Renderer`는 차트를 등록할 때와 설정·상태·뷰 상태를 바꿀 때마다(`register_chart`,
`ChartMut::set_config`, `ChartMut::set_state`, `ChartMut::set_view_state`) 이를 실행하므로, 링크 편집은
`&mut self` 호출 한 번 안에서 모든 차트에 반영된다.
`Chart::set_subplot_x_range` / `set_subplot_y_range`와 `auto_fit_subplot_{x,y}_{extent,union}`은
링크된 축의 뿌리에 직접 쓴다.

**글자 배율** ([#292](https://github.com/shim9610/figgy/issues/292)). 서브플롯의 `config`에는 글자 크기가 부모 크기의 차트를 기준으로 한 논리
픽셀로 저장된다. `text_scale`이 `Auto`이면 서브플롯은 그 크기에 셀 크기로 정한 배율 하나를 곱해
그린다. `r`은 셀 너비 / 부모 차트 너비와 셀 높이 / 부모 차트 높이(두 `chart_area`) 가운데 작은
값이고, 배율은 `r`의 세제곱근을 `0.5..=1`로 제한한 값이다(`expand::subplot_text_factor(r)`. 서브플롯의
배율은 `Config::subplot_text_factor(i)`가 돌려준다). 셀이 부모 차트와 같거나 더 크면 저장된 크기
그대로, 절반이면 0.79배, 4분의 1이면 0.63배, 8분의 1 이하이면 0.5배로 그린다. 배율은 서브플롯의
차트 제목, 축 제목, 눈금 라벨, 범례의 글자와 기호, 색상 막대의 라벨과 제목, 범주 라벨과 묶음 머리글,
값 라벨, 그리고 서브플롯 오버레이 레이어의 같은 글자에 적용된다. 띠와 오프셋(`out_margin`,
`top_margin`, 라벨·제목 오프셋), 선 굵기, 눈금 길이, 주석 글자, 시리즈가 가진 글자(등고선 라벨,
에너지 준위 라벨)에는 적용되지 않는다. 부모 차트 자신의 글자는 배율을 받지 않으므로, 부모와 같은
크기의 서브플롯으로 짠 그리드는 저장된 크기 그대로 그려진다. 그리드의 모든 셀이 자기 크기를 따르게
하려면 [examples/subplots.rs](examples/subplots.rs)의 `small_multiples`처럼 문서 자신의 차트를 그림
전체 크기로 두고 축·제목·격자를 숨긴 다음 모든 셀을 서브플롯으로 넣는다.

배율은 눈금 계획처럼 레이아웃에서 정하는 표시 매개변수이며 저장하지 않는다.
`Config::subplot_config(i)`가 배율을 곱한 크기로 서브플롯을 해석하므로 그리기, `auto_layout` /
`fit_layout`(서브플롯의 띠를 그려지는 글자에 맞춘다), 히트 영역, 드래그, PNG·SVG·PDF 출력이 모두
같은 크기를 읽는다. `subplots[i].config`의 크기는 드래그, 맞춤, 저장을 거쳐도 처음 쓴 값 그대로다.
셀이나 부모 차트의 크기를 바꾸면(`Config::set_subplot_area`, 테두리 드래그, 새 `chart_area`)
배율이 따라 바뀌고, `Config::scaled`가 두 영역에 같은 배율을 곱하므로 출력 배율이 달라도 배율은 같다.
셀에 맞춰 글자 크기를 직접 정한 서브플롯은 `Fixed`
(`Subplot::with_text_scale(SubplotTextScale::Fixed)`)로 저장된 크기를 유지한다.

렌더러는 모든 서브플롯을 부모와 같은 규칙으로 전개하며(`Config::expand`. 서브플롯 패널은 부모 패널
뒤에 오며 순서는 `Config::panel_layers`가 알려 준다) 각 서브플롯은 자기 영역과 자기 데이터 영역을 갖는다. 문서는 모든 차트
영역의 합집합을 덮는다(`Config::document_area`). 문서 출력은 이 사각형을 그리고, 화면 표시는
이 사각형을 표면에 맞추면서 모든 차트를 부모와 함께 옮긴다(`Config::translate_areas`,
`display_config_for_surface`, `place_document`). `Config::scaled`는 서브플롯에도 부모와 같은
규칙으로 배율을 적용한다. 선택과 드래그는 [상호작용 가이드(영문)](INTERACTION.md#subplots)에 있고,
[examples/subplots.rs](examples/subplots.rs)는 X 축을 링크한 2×2 그리드 예제다.

### `Legend`
| 필드 | 타입 | 의미 |
|---|---|---|
| `visible` | bool | |
| `content` | `RichText` | 범례 전체를 하나의 리치 텍스트로 저장한다. `\n`은 줄바꿈이며 기호는 구간별 색을 지정한 텍스트다. 줄바꿈·기호 위치·문자 사이의 기호까지 설정에 명시한다. `font` / `font_size`는 그리기 시 적용한다. |
| `corner` | `LegendCorner` | `TopLeft / TopRight / BottomLeft / BottomRight` |
| `padding` | f32 | 범례 상자 내부 여백. 모서리 배치는 데이터 영역 안쪽의 고정 간격에 `offset_x / offset_y`를 더한다. |
| `offset_x, offset_y` | f32 | 모서리 기준 위치에서의 이동량(화면 px). 여백 계산에는 반영하지 않으며 범례를 드래그한 결과가 여기에 누적된다. |
| `bg_color, border_color` | `Color` | 박스 배경 / 테두리 |

범례 기호는 `field_em`으로 너비를 고정한 텍스트 구간이다. 모양에 관계없이 `SYMBOL_FIELD_EM`, 즉 폰트 크기의 2배 너비를 차지한다. 선 기호는 `rule: true`로 구간 전체에 수평선을 그리고, 점 기호는 가운데에 `● ■ ▲ …` 같은 글리프를 놓는다. 선과 점을 함께 표시할 때도 전체 너비는 같다.
점선·도트 패턴은 `rule_dash`에 저장하므로 범례에도 `LineStylePreset`의 선 모양이 반영된다. 선 두께는 `rule_thickness_em`(× 글자 크기)이며, 없으면 `RULE_THICKNESS_EM`(0.09em)으로 그린다. `series_symbol_segments`는 시리즈의 선 두께를 기준 범례 크기 14px에 맞춰(`두께 / 14` em, 최소 0.09em) 저장하므로 3px 시리즈의 견본은 3px로 그려진다. 자동으로 만든 항목은 `심볼 + ' ' + '\t' + 라벨` 형식이며, 탭을 기준으로 라벨이 정렬된다. 히트맵 기호는 차트 컬러맵 견본이다. `colorbar.colormap`에서 뽑은 여섯 색 띠로 같은 구간을 채우며, 색상 막대가 없으면 빈 구간이다. 직접 구성할 때는 `symbol_segments(kind, color)`, `series_symbol_segments(cfg, colormap)`, `append_legend_entry(content, symbol, label)`을 사용한다. `series_symbol_segments`가 만든 기호에는 시리즈 id(`RichSegment.series_id`)가 들어가며, 기호 갱신과 `legend_entry_of_series` / `legend_entry_series_id`는 위치 대신 이 id로 항목과 시리즈를 짝짓는다. id가 없는 기호는 위치로 짝짓는다.

**범례 검사(#483).** 직접 만든 기호는 시리즈 id를 달고 있어도 그 시리즈의 마크와 다르게 그려질 수 있다. `legend_symbol_mismatches(content, series, colormap)`는 이런 항목을 찾는다. 기호가 가리키는 `series_id`를 가진 시리즈가 없으면 `LegendMismatch::UnknownSeries`, 색이 그 시리즈의 마크와 다르면 `ColorDiffers`(구간마다 `color`와 `rule_band`를 `series_symbol_segments`와 비교한다), 색은 같지만 글리프·수평선·점선·선 두께·구간 너비·구간 수가 다르면 `MarkDiffers`로 보고한다. 글꼴, 크기, 굵게 같은 글자 스타일은 마크로 보지 않으며, 시리즈 id가 없는 기호는 자유 형식이라 검사하지 않는다. `Config::legend_warnings(series)`는 기본 범례와 오버레이·서브플롯의 범례(서브플롯의 오버레이 포함)를 모두 검사하고, 각 범례를 `LayerRef`로 알려 준다. 오류가 아니라 경고다. 범례는 적힌 대로 그리고, `validate_series`도 차트를 그대로 받아들이며, 호스트가 일부러 다른 색을 골랐을 수도 있다. 등록 차트의 뷰는 이 경고를 `ChartView::render_warnings`에 `RenderWarning::LegendSymbolMismatch`로 보고하며, 설정이나 시리즈를 바꾼 뒤 `prepare_registered`가 뷰를 다시 그릴 때마다 새로 계산한다. 웹 래퍼의 `render_warnings()` JSON에도 들어간다(`kind: "LegendSymbolMismatch"`, `legend`, `entry`, `series_id`, `reason`). 보유 `Chart`의 뷰(`create_chart_view`)는 시리즈를 모르므로 이 경고를 보고하지 않는다. 그런 호스트는 `Config::legend_warnings`를 직접 호출한다.

### `SizeLegend` (`Config::size_legend`)

마커 크기 범례(#798)다. 시리즈 `series_id`의 `point_size_map`이 값마다 주는 반지름으로 견본 마커 몇 개를 그 시리즈의 마커 모양으로 그리고, 옆에 값을 쓴다. 범례는 크기 규칙을 따로 저장하지 않는다. 그리기, 위치 판정, 끌기마다 시리즈에서 읽으므로 시리즈를 바꾸면 범례도 다시 그린다. 시리즈가 없거나 크기 규칙이 없으면(x/y·삼각 좌표 산점도만 가진다) 아무것도 그리지 않는다. `None`(기본값, JSON에서 생략)이면 크기 범례가 없다.

| 필드 | 타입 | 의미 |
|---|---|---|
| `visible` | bool | 기본값 `true` |
| `series_id` | `String` | 범례가 설명하는 `point_size_map`을 가진 시리즈 |
| `title` | `RichText` | 마커 위에 쓰는 제목. 비어 있으면(기본값) 쓰지 않는다 |
| `values` | `Option<Vec<f64>>` | 그릴 값, 준 순서대로. 규칙의 범위 밖 값은 규칙이 자른 크기로 그린다. `None`(기본값, 생략)이면 범위 안에서 둥근 값(10의 거듭제곱의 1, 2, 2.5, 5배 간격) `count`개를 고른다 |
| `count` | u8 | 범례가 고르는 값의 개수, 2~5(기본값 3) |
| `direction` | `SizeLegendDirection` | `Vertical`(기본값)은 값마다 한 줄에 마커와 오른쪽 라벨, `Horizontal`은 마커를 한 기준선에 나란히 놓고 아래에 라벨 |
| `corner` | `LegendCorner` | 데이터 영역의 모서리(기본값 `BottomRight`). 같은 모서리에 일반 범례가 보이면 그 바로 다음(위쪽 모서리면 아래, 아래쪽 모서리면 위)에 선다 |
| `offset_x, offset_y` | f32 | 상자의 이동량. 끌기 결과가 여기에 쌓인다 |
| `title_offset_x, title_offset_y` | f32 | 상자 안 제목의 이동량. 제목 끌기 결과가 여기에 쌓인다 |
| `padding` | f32 | 상자 안 여백(기본값 8) |
| `bg_color, border_color` | `Color` | 상자 배경과 테두리(범례의 기본값) |
| `color` | `Option<Color>` | 마커 색. `None`(기본값, 생략)이면 시리즈의 점 색 |
| `label_style` | `LabelStyle` | 값 라벨. 눈금 라벨처럼 형식을 정한다(기본값 14px, 자동 형식) |

견본 마커의 반지름은 `PointSizeMap::radius_px`가 그 값에 주는 반지름에 화면·내보내기 배율을 곱하고 마커 셰이더의 모양별 크기 계수(`size_legend::MARKER_SHAPE_SCALE`, 셰이더 일관성 테스트가 `visual_shape_radius`와 같음을 확인한다)를 적용한 값이다. 그래서 1x와 2x, PNG와 SVG 모두에서 시리즈가 같은 값을 그리는 크기와 같다. 기본 레이어에서 범례는 차트 요소 위에 있다. `ChartView::hit_test_active_layer(config, series, hit_map, position)`는 `LayerHit::SizeLegend(SizeLegendRef { subplot, part: Box | Title })`(요소 id `size_legend`, `size_legend_title`)를 돌려주고, `ChartMut::set_size_legend_selection`은 선택 상자를 그리며, `Config::nudge_size_legend(target, series, measure, dx, dy)`는 상자나 제목을 옮긴다. 중심이 차트 밖으로 나가면 거부한다. `size_legend::{emit_size_legend, size_legend_bounds, size_legend_hit, size_legend_selection_box}`는 시리즈를 `&[SeriesConfig]`로 빌려 받는다. 검증은 2~5 밖의 `count`(`SizeLegendCount`), 비었거나 유한하지 않은 `values`(`SizeLegendValues`), 음수 여백·유한하지 않은 이동량·양수가 아닌 라벨 크기(`SizeLegendGeometry`)를 거부한다. 서브플롯은 저마다 자기 차트이므로 자기 모서리에 자기 시리즈의 크기 범례를 그린다. `subplot: Some(i)`인 `SizeLegendRef`(요소 id `subplot_<i>:size_legend`, `subplot_<i>:size_legend_title`)는 기본 레이어에서 그 서브플롯이 포인터를 받는 자리(`Config::subplot_at`)에서 부모 범례보다 먼저 답하고, 서브플롯 레이어에서도 답한다. 끌기는 `subplots[i].config.size_legend`에 기록되며, 중심이 서브플롯 차트 밖으로 나가면 거부한다. 크기 범례가 있는 차트의 스트리밍 시리즈는 거부한다(`StreamedSizeLegend`, 규칙 8). 보유 `Chart`의 뷰(`create_chart_view`)는 시리즈를 모르므로, `prepare`가 시리즈를 받을 때 범례를 그린다.

### `DataSelectionsConfig`

`Config.picked_data`는 `PickedDataRef`로 선택 대상을 저장한다. `Point`, `HistogramBin`, `MatrixCell`, `ContourLevel`로 종류를 구분하며, 모두 `series_id`와 선택적인 `source_id`를 가진다. 종류에 따라 `point_index`, `bin_index`, X·Y축 기준 `x_index/y_index`, 또는 `level_index + x_index/y_index`가 추가된다. 값 라벨(`ValueLabel`), 삼각 메시(`MeshTriangle`), 파인만 도표(`FeynmanVertex`, `FeynmanPropagator`, `FeynmanLabel`)는 해당 시리즈에서 설명하는 자기 종류를 쓴다.
표시 모양은 `highlight_color`, `outline_width_px`, `point_radius_extra_px`, `contour_width_extra_px`로 설정한다. 참조에는 인덱스만 있고 좌표·막대 경계·등고선 선분은 없다. 강조 표시는 시리즈의 현재 데이터로 그리며, 오래되었거나 범위를 벗어난 인덱스는 그리지 않는다. JSON `null`은 선택 표시를 해제하고, `{}`는 선택 대상이 없는 금색 기본 설정을 만든다.
점의 강조 테두리 크기는 점별 스타일을 포함한 산점도 기호의 반지름을 따른다. 선만 있는 시리즈에서는 선택된 꼭짓점 주위에 `point_radius_extra_px`만큼의 반지름으로 그린다.

`rows_look`(#1040)은 시리즈가 `highlight_rows` 행 집합의 행을 어떻게 그릴지 정한다. 기본값 `{"kind": "ring"}`(JSON에서 생략)은 클릭한 데이터처럼 테두리를 그리며, 촘촘한 점을 많이 선택하면 한 덩어리로 보인다. `{"kind": "dim", "opacity": 0.2}`는 시리즈 전체를 `opacity`(0~1, 벗어나면 `RuleKind::RowsLookOpacity`)로 흐리게 그리고, 강조한 행을 자기 색·크기·모양(매핑 포함) 그대로 불투명하게 테두리 없이 위에 다시 그린다. 행 집합이 비어 있으면 흐려지지 않고, 클릭한 데이터의 테두리는 그대로다. 복사본은 없다. 흐림은 uniform 값이고 행은 행 집합에서 바로 읽는다. Precise 그리기 스타일에서만 쓴다(`RuleKind::RowsLookDrawStyle`). 점, 카테고리·글자 막대, 상자, 바이올린, 범위 막대(유전체·극좌표 포함)와 범위 연결선, 리본, 타일 행렬 항목, 막대 오차 막대, 히스토그램 막대, 히트맵 셀, 메시 삼각형은 강조한 행을 자기 스타일로 다시 그린다. 타일 행렬의 배경 셀은 그대로이고 메시의 등고선은 흐려진 채로 남는다. 다각형, 트리, 평행 좌표, 간선, 곡면, 분자, 카툰, 격자 벡터, 선의 꼭짓점, 값 라벨은 흐려진 시리즈 위에 기존 강조를 그린다. `VectorData::Marks`로 내보내는 SVG·PDF는 흐린 시리즈를 거부하며(`FiggyError::VectorDataUnsupported`), 기본 이미지 내보내기는 그대로 그린다.

0.19 이전 문서에는 점 전용 선택인 `picked_points`(`visible`, `series_id`·`source_id`·`point_index`로 된 `refs`, `ring_color`, `ring_width_px`, `radius_extra_px`)가 있을 수 있다. 이 키는 읽을 때 `picked_data`로 옮긴다. 참조는 기존 참조 뒤에 `point` 참조로 붙고, `picked_data`가 없으면 테두리 모양이 강조 모양이 된다. 저장할 때는 `picked_data`만 쓴다.

### `ColorBarOptions`
| 필드 | 타입 | 의미 |
|---|---|---|
| `visible` | bool | `false`이면 색상 막대와 그 여백을 없앤다. Z 범위와 색상표는 계속 적용되므로 행렬 시리즈와 색 매핑을 쓰는 점·벡터는 그대로 그린다. |
| `side` | `Side` | `Left`/`Right` = 수직 바, `Top`/`Bottom` = 수평 바. 이것만으로 방향이 결정된다 |
| `thickness_px` | f32 | 색상 막대 두께 |
| `gap_px` | f32 | 색상 막대와 그 안쪽(데이터 영역 쪽) 차트 축 영역 사이의 간격(px) |
| `length_frac` | f32 | 데이터 영역에서 막대를 놓은 변의 길이에 대한 막대 길이 비율. `(0, 1]` 범위의 값을 쓴다 |
| `align` | `BarAlign` | 변을 따라 시작·가운데·끝에 배치하는 `Start` / `Center` / `End` |
| `offset_x`, `offset_y` | f32 | 기준 위치에서의 이동량(px). 드래그 결과가 누적된다. 여백 계산에는 반영하지 않으므로 막대를 움직여도 데이터 영역은 바뀌지 않는다. |
| `colormap` | `ColorMap` | `Viridis` / `Magma` / `Turbo` / `GrayScale` / `RdBu` / `Custom { stops }` |
| `nan_color` | `Color` | 색으로 변환할 수 없는 Z값(NaN이나 무한대 같은 유한하지 않은 값, 로그 스케일의 0 이하 값)에 사용할 색. 기본값은 완전 투명이다. |
| `border_color`, `border_width` | `Color`, f32 | 색상 막대 테두리 |
| `axis` | `AxisOptions` | Z축 범위와 눈금·라벨 설정 |

색상 막대의 `axis`는 차트의 네 축과 같은 `AxisOptions`를 사용한다(확률 스케일은 거부한다, #209). `scale`(`Logarithmic` 포함), `min`/`max`, `major_spacing`, `minor_count`, `label_style`(`LabelFormat::Power` 포함), `tick`, `title_option`의 의미가 모두 같다.

배치와 동작 규칙은 다음과 같다.

- `Heatmap` / `Contour` / `HeatmapContour` 시리즈와 `point_color_map` 또는 벡터 `color_map`을 쓰는 시리즈에는 색상 막대 설정이 반드시 필요하다. 이 설정에서 Z축 범위와 색상표를 읽으므로, 설정이 없으면 렌더러가 시리즈를 거부한다.
- 차트 하나는 Z축 스케일 하나를 사용한다. 여러 히트맵을 넣어도 같은 스케일을 공유한다.
- 색상 막대가 차지하는 여백은 `gap_px + thickness_px + axis.out_margin + axis.major_tick_length`이며 배치한 쪽에만 추가된다. `fit_to_data_area`는 이 영역을 그대로 두고 옆 축의 `out_margin`만 조절한다. 막대 자체의 두께는 창 크기에 따라 줄어들지 않는다.
- 일반 축과 다른 기본값은 `line_visible: false`와 `tick: Outside`다. 축선은 막대 테두리가 대신하고, 눈금은 색상 영역 바깥의 라벨 공간에 놓인다.
- 색상 막대는 해당 방향의 여백 중 가장 바깥쪽에 배치한다. 차트 가장자리에서 안쪽으로 라벨 공간, 눈금, 색상 막대, `gap_px`, 차트 축 영역 순서다. 이렇게 배치해야 데이터 영역 바깥으로 그려지는 축 라벨을 색상 막대가 가리지 않는다.
- 눈금·라벨·제목은 일반 축과 같은 규칙을 따르므로 로그 색상 막대에도 decade 눈금과 10ⁿ 라벨이 붙는다. `axis.tick`은 눈금의 안쪽·바깥쪽 표시를, `axis.inverted`는 화면상의 값 증가 방향을 정한다. 눈금 모양은 축선의 `line_color` / `line_width` / `line_style`을 따른다.
- 색상 막대도 선택·드래그·크기 조절을 지원한다. 히트테스트 ID는 `"colorbar"`이며, 데이터 영역과 마찬가지로 파란 선택 상자와 조절점 8개를 표시한다. 드래그는 `offset_{x,y}`에 누적한다. 크기 조절은 막대 방향에 따라 `thickness_px` 또는 `length_frac`을 바꾼다. 세로 막대에서는 좌우 조절점이 `thickness_px`를, 위아래 조절점이 `length_frac`을 바꾸며 가로 막대에서는 반대다.
- 세부 요소인 `"colorbar_axis"`, `"colorbar_tick_labels"`, `"colorbar_title"`도 각각 선택할 수 있다. 드래그하면 축선·라벨·제목의 오프셋이 바뀐다. 모두 실제로 그린 막대를 따르므로 길이·정렬·위치·크기가 바뀌어도 제목과 선택 영역이 막대를 따라간다.
- `ColorBarOptions::normalized_z(z) -> Option<f32>`가 Z값을 색상 위치로 변환하고, `color_for_z`가 그 결과를 적용한다. 유효한 결과는 `[0,1]`로 제한한다. 유한하지 않은 값(NaN, 무한대), 로그 스케일의 0 이하 값, 너비가 없는 범위는 `None`을 반환해 `nan_color`로 표시한다. `axis.inverted`는 화면상의 위치만 바꾸며 값에 대응하는 색은 바꾸지 않는다.

### `BarGroups` (`Config::bar_groups`)
| 필드 | 타입 | 의미 |
|---|---|---|
| `mode` | `CategoryBarMode` | `Grouped`(시리즈 순서대로 나란히), `Stacked`(양수와 음수를 0에서부터 따로 쌓음), `PercentStacked`(범주 합계에 대한 비율, `0..=100`, 음수는 거부), `Superimposed`(#826, 모든 시리즈를 칸 전체 폭으로 기준값에서부터 시리즈 순서대로 겹쳐 그린다. 뒤 시리즈가 앞에 오고, 겹친 곳의 선택도 앞 막대가 받는다. 값 라벨은 묶음 막대처럼 바깥에 놓인다) |
| `direction` | `CategoryBarDirection` | `Vertical`은 범주가 `bottom_x`, 값이 `left_y`, `Horizontal`은 범주가 `left_y`, 값이 `bottom_x`(기본 패널에서만). 극좌표 차트에서는 막대가 로즈([POLAR.md](POLAR.md#로즈극좌표-막대))가 되며 `Vertical`만 허용한다 |
| `group_width` | f32 | 범주 칸에서 막대 묶음이 차지하는 비율, `0.1..=0.95`(기본 0.7) |
| `bar_gap` | f32 | 묶음 안 막대 사이의 논리 픽셀, `0..=24`(기본 3) |
| `baseline` | `Option<f64>` | 막대가 시작하는 값(#826). 묶음·겹침 막대는 이 값에서 자기 값까지 위나 아래로 뻗고, 쌓기 막대는 이 값에서부터 쌓으며, 자동 범위도 이 값을 포함한다. 유한해야 하며 비율 쌓기에서는 `BarBaselinePercent`, 극좌표 차트에서는 `RoseBaseline`으로 거부한다. `None`(기본, 생략)은 0이다 |
| `bar_gap_fraction` | `Option<f32>` | 묶음 막대 사이 간격을 막대 한 칸(묶음 폭을 막대 수로 나눈 폭)에 대한 비율로 준다. `0..1`(`BarGapFraction`)이라서 플롯 크기가 바뀌어도 막대 모양이 그대로다(#826). 값이 있으면 `bar_gap` 대신 쓰고, `None`(기본, 생략)이면 픽셀 간격을 쓴다 |
| `across_layers` | bool | `true`면 차트의 오버레이 막대도 기본 레이어 막대와 같은 칸 배치를 함께 써서 왼쪽 축과 오른쪽 축의 막대가 나란히 선다(#770). `false`(기본, 생략)면 레이어마다 따로 배치한다 |
| `stack_order` | `StackOrder` | `Stacked`·`PercentStacked` 묶음에서 범주마다 막대를 쌓는 순서(#671). `Series`(기본, 생략)는 시리즈 순서, `Ascending`은 크기 순서로 절댓값이 가장 작은 막대를 0에 가장 가깝게 둔다(서열 로고처럼). 렌더러가 그릴 때마다 순서를 정하며 `Grouped` 레이어는 무시한다 |

한 레이어(기본 차트, 오버레이, 서브플롯)의 `CategoryBars` 시리즈가 그 레이어의 묶음이며 시리즈 수와
막대 수에는 상한이 없다. 서브플롯은 자기 `bar_groups`를, 오버레이는 부모 차트의 것을 쓴다.
`BoxPlot` 시리즈도 같은 방식으로 레이어의 상자 묶음(시리즈 수와 상자 수 상한 없음)을 이루며 `mode`는
`Grouped`여야 하고 `bar_gap`은 상자 사이 간격이다. `RangeBars` 시리즈도 같은 방식으로 레이어의 범위 막대 묶음을 이룬다. 한 레이어에는 범주형 막대, 박스플롯, 범위 막대 중 한 종류만 둔다.

`across_layers`를 켜면(`Config::bar_slot`) 종류마다 칸을 따로 쓰고, 시리즈의 칸은 어느 레이어에 속하든
차트 레이어 전체에서 같은 종류 시리즈 중 목록 순서로 정한다. 누적과 백분율 누적 막대는 막대가 있는
레이어마다 한 칸을 쓰며, 칸 순서는 각 레이어의 첫 막대 시리즈 순서를 따르고 레이어마다 자기 시리즈만
쌓는다. 막대는 모두 자기 레이어의 값 축을 그대로 쓴다. 자기 X축이 있는(`link_x` 꺼짐) 오버레이에 막대가
있으면 거부한다(`BarLayersOwnX`).

### `LineOffsets` (`Config::line_offsets`)

오프셋 스펙트럼(능선 그래프나 폭포형 곡선 묶음)은 선 시리즈를 서로 조금씩 밀어서 그려 곡선이
겹치지 않게 한다. 곡선은 밀지 않은 그대로 올린다. 미는 양은 축 범위와 같은 표시 설정이다.
`None`(JSON에서 키 생략)이면 모든 시리즈를 값 그대로 그린다.

| 필드 | 타입 | 의미 |
|---|---|---|
| `series` | `Vec<String>` | 쌓는 순서대로 적은 구성원 시리즈 id. `k`번째 구성원을 `k`칸만큼 밀어 그리므로 첫 구성원은 제자리에 있다. 선 종류(`Line`, `ScatterLine`, `LineScatterErrorbarX/Y/XY`)만 받고, id마다 한 번씩 적으며 구성원 수에는 상한이 없다 |
| `step_y` | f64 | 이웃한 구성원 사이의 y 간격(데이터 단위). 로그 Y 축에서는 데케이드 단위다(`10^step_y`배) |
| `step_x` | f64 | 비스듬한 폭포형 그래프를 위한 x 간격. `bottom_x`에서 같은 단위를 쓰며 `0.0`이면 JSON에서 생략한다 |

구성원은 차트의 기본 레이어나 오버레이의 시리즈다. 오버레이가 스케일하는 구성원은 그 오버레이가
쓰는 축(`Config::scaling_axes`) 위에서 밀린다. 서브플롯은 자기 `config` 안에 따로 `line_offsets`를 둔다.
`Config::line_offset_of(id)`는 구성원이 밀린 양을 `[dx, dy]`로 돌려준다. 레지스트리는 모르는 id나
중복 id, 다른 종류의 구성원, 유한하지 않은 간격, 극좌표 차트, 다른 차트가
그리는 구성원, 구성원과 다른 시리즈를 잇는 `ToSeries` 채우기, 스트리밍(비상주) 구성원을
`FiggyError`로 거부한다. 간격은 데이터 단위이므로 `Config::scaled`는 그대로 둔다.

`Config::expand()`는 구성원마다 내부 패널을 하나씩 오버레이 패널 뒤에 만든다. 그 구성원을
스케일하는 레이어의 패널에서 `bottom_x`를 `-k * step_x`만큼, Y 축을 `-k * step_y`만큼(로그 축에서는
데케이드 단위로) 옮기고, 축·제목·그리드·범례·색상 막대 없이 그 구성원의 선택 참조만 남긴다.
기본(또는 오버레이) 패널은 축·그리드·범례·주석 레이어를 그대로 갖고 구성원은 그리지 않는다.
선, 채우기, 마커, 오차 막대, 점선 무늬와 선택 고리는 구성원의 패널을 따르고, 뒤의 구성원은
채우기까지 앞 구성원 위에 그린다. 구성원 패널은 레이어가 아니다. `panel_layers()`는 구성원 패널에
대해 그 주인 레이어를 답하고, `panel_member(index)`는 패널이 그리는 구성원을,
`panel_of_series(id)`는 시리즈를 그리는 패널을 알려 준다. 구성원 패널 하나는 오버레이 하나만큼
텍스처를 쓰며, 텍스처를 할당할 수 없는 구성원은 GPU 할당 오류로 실패한다. `Chart::auto_fit_layer_union`은 모든 구성원의
범위에 밀린 양을 더해 기본 범위를 맞춘다. 선택, 히트 테스트와 출력은
[상호작용 가이드(영문)](INTERACTION.md#offset-spectra)에 있다.

<a id="energylevels-ko"></a>

### 에너지 준위(`DataRenderType::EnergyLevels`)

에너지 준위(그로트리안) 도표([#203](https://github.com/shim9610/figgy/issues/203))는 DataLess 시리즈다. 레코드는 NIST 원자 스펙트럼 데이터베이스 내보내기 형식을 따르고 차트 설정에 들어 있어 문서와 함께 직렬화된다. 내보내기 파일은 호스트가 읽고(`nist_grotrian` 예제가 표준 라이브러리만 쓰는 파서를 보여 준다), 다중선의 g 가중 평균 같은 값도 모두 호스트가 정한다.

`default::config_for_series(&mut series)`([#357](https://github.com/shim9610/figgy/issues/357))는 에너지 준위 시리즈를 그리는 차트에 그로트리안 틀(`AxisPreset::Grotrian`)을 적용한 기본 설정을 돌려준다. 틀은 차트를 만들 때 한 번 정해지고, 호스트는 그 뒤에 다른 프리셋을 적용할 수 있다.

| 필드 | 타입 | 설명 |
|---|---|---|
| `levels` | `Vec<EnergyLevel>` | 준위마다 한 행. `id`, 항 열 `column`(범주형 `bottom_x`의 범주 id), NIST `configuration`·`term`·`j`(`2`, `0,1,2`, `---`처럼 적힌 그대로)·`g`·`prefix`·`energy`·`suffix`·`uncertainty`·`reference`, `role`(`Level`, `Centroid`, 중심값을 가리키는 `Component { multiplet }`), 서식 있는 `label`과 드래그 오프셋 `label_offset`을 가진다. 축에 없는 열의 준위는 그 패널에 그리지 않는다 |
| `limits` | `Vec<IonizationLimit>` | `Limit` 행. `id`, `energy`, 서식 있는 `label`, `label_offset`, `uncertainty`, `reference`를 가지며 플롯을 가로지르는 선으로 그린다 |
| `transitions` | `Vec<Transition>` | 호스트가 고른 선만 그린다. `id`, 아래·위 준위 id(`lower`, `upper`), 서식 있는 `label`, `label_offset`, `style.transition.color_by_value`일 때 `Config.colorbar`로 색을 정하는 `value`, 칸 안 위치 `x_offset`(`-0.5..=0.5`), 모든 색 매핑보다 우선하는 화살표 색 `color`(#357), 논리 픽셀 단위의 화살대 굵기 `width_px`(유한한 양수, 생략하면 `style.transition.width`를 따른다, #518. 그려지는 화살대, 선택 강조, 피킹, SVG·PDF 내보내기가 이 굵기를 따르고 화살촉과 화살표 끝 위치는 시리즈 값을 쓴다), 선의 파장 `wavelength`와 그 불확도 `wavelength_uncertainty`(#258: 관측값이든 Ritz 값이든 호스트가 고른 NIST 열), 그 밖의 NIST 선 필드(적힌 그대로의 `intensity`, `aki`, `accuracy`, `line_type`, `tp_reference`, `line_reference`)를 가진다. 에너지·항·J·g는 두 준위에서 읽는다 |
| `bands` | `Vec<LevelBand>` | 호스트가 띠로 보여 주는 준위 묶음([#205](https://github.com/shim9610/figgy/issues/205)). `id`, 띠가 놓인 열 `column`, 가장 낮은·높은 준위의 id(`first`, `last`, 순서 무관), 서식 있는 `label`과 드래그 오프셋 `label_offset`을 가진다. 띠는 첫 준위에서 끝 준위까지 옅게 채우고 옆에 라벨 하나를 두며, 안의 준위는 가늘게(`style.band.inner_width`) 자기 라벨 없이 그린다. 채움을 집으면 첫 준위로, 라벨을 집으면 `part: Band`인 `ValueLabel`로 답한다. 개수 상한은 없다 |
| `style` | `EnergyLevelStyle` | `level { color, width, slot_fraction }`, `limit`(주석 선 스타일), `transition { color, width, head_length, head_width, direction: Emission/Absorption/None, color_by_value, label_knockout, color_by_wavelength: Option<SpectralColors { unit: Nm/Angstrom/Um, ultraviolet, infrared }> }`(#357: 화살표는 자기 `color`, 그다음 파장의 스펙트럼 색(380–750 nm, 그 밖은 자외선·적외선 색), 그다음 `value`, 마지막으로 스타일 색을 쓴다. `label_knockout`은 그려진 전이 라벨의 글자 잉크(글자마다 꼭 맞는 상자에 1.5 px 여백) 아래를 지나는 화살표 몸통만 끊고, 라벨의 빈 모서리만 지나는 몸통은 그대로 둔다), `label_side`(`Right`, `Left`, `Above`), `picked_width_scale`(`1..=4`), `band { fill, inner_width }`(#205: 띠의 채움색은 기본값이 반투명한 남색이고, 띠 안 준위의 두께는 논리 픽셀 `0..=16`, 기본값 0.8), `wavelength_labels: Option<WavelengthLabels>`(#258, 아래 참고). `style`이 없는 문서는 2 px 준위, 1.5 px 이온화 한계, 9 × 7 px 화살촉의 1.5 px 화살표로 읽는다. 호스트가 `EnergyLevelSeries::default()`(`helpers`)로 만든 시리즈는 그로트리안 모양으로 시작한다. 준위 3 px, 이온화 한계 2 px, 화살표 2.25 px에 화살촉 13 × 10 px이며(#357), 스타일을 모두 적어 저장한다 |
| `show` | `LevelView` | `Main`은 준위와 중심값을, `Components`는 준위와 미세 구조 성분을 그린다. 인셋은 `Components`로 확대해 보여 준다 |
| `source` | `Option<String>` | 다른 에너지 준위 시리즈의 레코드를 그린다(인셋이 본 시리즈를 보여 줄 때). 이때 자기 레코드는 비워 둔다 |

**파장 라벨(#258).** `style.wavelength_labels`를 지정하면 `wavelength`가 있고 호스트 `label`이 없는 전이마다 그 값으로 라벨을 써서 그린다. `format: PlainNumberFormat`(고정 소수 자릿수 `decimals`는 17 이하, 또는 자동 형식, 그리고 `trim_zeros`)으로 숫자를 쓰고, 라벨 설정의 `unit: Option<String>`이 비어 있지 않으면 ` {단위}`를 붙인다. 단위는 호스트가 적은 그대로(`nm`, `Å`, `nm (air)` 등, 160자 이하의 한 줄)이며 `None`(생략)이면 숫자만 쓴다. 글꼴·크기·색은 `text: RichText`에서 가져오며 `text`의 글자는 그리지 않는다. 단위는 라벨 설정이 직접 가진다. 단위를 한 번만 보이고 싶으면 비워 두고 모서리 메모(`AnnotationLayer::add_corner_note`, 자기 글을 가진 `Text` 항목)를 추가한다. 호스트 `label`이 있으면 그 라벨이 서식 라벨보다 우선한다. 서식 라벨도 호스트 라벨과 똑같이 배치하고, 그리고, 피킹하며(`part: Transition`인 `ValueLabel`), `label_offset`으로 드래그하고, 강조하고, 내보낸다. 전이가 그리는 라벨은 `Transition::drawn_label`이 돌려준다. 라벨은 주어진 `wavelength`를 서식대로 보여 주며 단위를 변환하지 않는다.

어떤 목록에도 개수 상한이 없다. 직교 차트이고 `bottom_x`가 범주형이어야 한다. 이 시리즈는 차트의 다른 데이터 위에 그린다. 픽은 준위를 `HistogramBin`, 전이를 `Point`, 라벨을 `part`가 붙은 `ValueLabel`로 돌려주고, `step_selection`은 뷰가 그리는 행을 따라 움직인다. `write_continuum`은 이온화 한계 위의 연속 영역을 주석 레이어에 쓴다. 인셋의 확대 창과 연결선은 그 서브플롯의 `marker`([`Subplot`](#subplot-configsubplots-1), #205)이며 그릴 때마다 다시 놓인다. 이를 고정 주석으로 쓰는 `Config::inset_marker` 대신 이것을 쓴다. 인셋은 부모 데이터 영역 안에 놓인 서브플롯이고 보통 `plot_background`를 지정한다. 인셋은 부모 위에 한 덩어리로 그려지고 어느 레이어에서든 그 안의 포인터를 받으며, 기본 레이어에서는 그 테두리(`subplot_<n>:frame`)를 플롯을 눌러 선택해 부모 안이든 밖이든 어디로든 끌고 크기를 바꿀 수 있다(#205). 스트리밍 디스플레이는 이 시리즈를 거부한다.

**배치(#205).** 배치는 그리기와 피킹마다 차트 설정과 패널을 따라 정한다. 준위 라벨은 라벨이 그려지는 틈마다 쌓이고, 옮겨진 라벨은 안내선으로 자기 선과 이어진다. 라벨이 플롯 밖으로 나갈 열은 반대쪽에 라벨을 그리고, 플롯 밖의 준위는 라벨을 그리지 않는다. 한 틈에서 선 사이가 라벨 절반보다 가까운 라벨이 넷 이상 이어지면 첫 라벨과 끝 라벨만 남겨 괄호로 잇고 사이 라벨은 그리지 않는다. 라벨 하나를 자기 선에서 라벨 높이의 1.5배 넘게 밀어내야 하는 스택은 무리다. 그 안의 촘촘한 구간(선 사이가 라벨 하나보다 가까운 셋 이상)을 같은 방식으로 접고 나머지를 다시 쌓아, 모든 스택이 라벨을 자기 선 가까이에 두게 한다. 그런 구간이 없는 무리는 통째로 접고, 나중 접기에 끝이 가려진 괄호는 더 큰 괄호에 자리를 내준다. 한 준위의 같은 끝에서 만나는 화살표는 반대편 끝의 위치 순서로 칸 안에 벌려 놓는다. 준위의 한쪽(위 또는 아래)에서 만나는 화살표 가운데 왼쪽에서 오는 화살표는 모두 오른쪽에서 오는 화살표보다 왼쪽 끝을 잡고, 수직 화살표는 그 사이에 놓인다. 그래서 묶음의 간격이나 레코드 순서와 상관없이 준위 바로 앞에서 서로 엇갈리지 않는다(#413). 호스트의 `x_offset`은 그 위에 더해져 화살표를 옮긴다. 파장 라벨은 자기 화살표를 따라 오른쪽이든 왼쪽이든 선·준위 라벨·다른 화살표·앞선 라벨과 겹치지 않는 첫 자리를, 없으면 가장 적게 겹치는 자리를 잡는다.

<a id="feynman-ko"></a>

### 파인만 도표(`DataRenderType::Feynman`)

파인만 도표([#234](https://github.com/shim9610/figgy/issues/234))는 위상, 즉 어떤 입자가 어느 꼭짓점에서 만나는지가 데이터인 DataLess 시리즈다. 모든 값이 차트 설정에 있어 문서와 함께 직렬화되고, `x_column`과 `y_column`은 비워 두며 등록하는 컬럼이 없다. 꼭짓점 위치는 선택 사항이다. 위치가 없는 꼭짓점은 자동 배치가 정한 자리에 그리고, `place_feynman_vertices`가 그 자리를 `at`에 기록한다. 자세한 내용은 [파인만 도표](FEYNMAN.md)를 참고한다.

`default::config_for_series(&mut series)`([#357](https://github.com/shim9610/figgy/issues/357))는 파인만 시리즈를 그리는 차트에 축·눈금·눈금 라벨·격자가 없는 기본 설정(`AxisPreset::Hidden`)을 돌려준다. 틀은 차트를 만들 때 한 번 정해지고, 호스트는 다른 프리셋으로 축을 다시 켤 수 있다.

| 필드 | 타입 | 설명 |
|---|---|---|
| `vertices` | `Vec<FeynmanVertex>` | `id`, `role`(`Internal`, `Incoming`, `Outgoing`. 외부선은 들어오거나 나가는 꼭짓점에서 끝난다), `bottom_x`·`left_y`의 데이터 단위 위치 `at: Option<[f64; 2]>`, 표식 지정 `marker`(`Hidden`, `Dot`, `Blob { radius_px, fill }`, `Cross`, `CircledCross`. 기본값은 내부 꼭짓점에 점, 외부선 끝에는 없음), 서식 있는 `label`과 드래그 오프셋 `label_offset` |
| `propagators` | `Vec<Propagator>` | `id`, 꼭짓점 id `from`·`to`(`from == to`이면 고리), 입자 `particle`(`Plain`, `Fermion`, `AntiFermion`, `Photon`, `ChargedBoson`, `Gluon`, `Scalar`, `ChargedScalar`, `Ghost`, `Majorana`, `Graviton`, `DoubleLine`), 도 단위 휘어짐 `bend`(`-170..=170`, `None`이면 나란한 선을 자동으로 부채꼴로 편다), 서식 있는 `label`, 운동량 화살표 `momentum`(`label`, `side: Left/Right`, `reversed`), 색과 두께 지정 `color`·`width_px` |
| `style` | `FeynmanStyle` | 논리 픽셀 단위의 `color`, `width`, `wave { amplitude, wavelength }`, `coil { amplitude, wavelength }`, `head_length`, `head_width`, `dot_radius`, `loop_radius`, `fan_step`(도, `0..=120`, 평행선이 많으면 바깥 선이 170도 안에 들도록 좁아진다), `picked { color, width_extra_px }`(`0..=16`, 선택된 부분을 그리는 방식), `label_scale`(`0.25..=4`, 기본값 `1.5`, 기본값이면 생략): 꼭짓점·전파자·운동량 라벨을 저장된 `RichText` 크기의 몇 배로 재고 그리고 피킹하고 내보낼지 정한다. 기본값은 선 굵기 `2.6`, 파동 `{ 7, 24 }`, 코일 `{ 8, 13 }`, 화살촉 `12` × `9`, 점 `4`, 고리 `24`이다 |
| `layout` | `FeynmanLayout` | `direction`: 들어오고 나가는 외부선을 놓는 방향. `LeftToRight`(기본값) 또는 `BottomToTop` |

개수 상한은 없다. 직교 차트이고 `bottom_x`가 수치 축이어야 한다. 이 시리즈는 차트의 다른 데이터 위에 그리고, SVG와 PDF 출력은 벡터 곡선으로 기록한다. 픽은 `FeynmanVertex`, `FeynmanPropagator`, `FeynmanLabel`을 돌려주고, `step_selection`은 꼭짓점이나 전파자와 파인만 시리즈를 따라 움직인다. `ChartMut::drag_feynman`은 꼭짓점을 옮기고 선을 휘고 라벨을 옮긴다. 스트리밍 디스플레이와 단조 차트는 이 시리즈를 거부한다. 단조 차트에서는 `register_monotonic_chart`와 `MonotonicChart::set_series`가 `InvalidSeriesConfig`와 `RuleKind::MonotonicFeynman`으로 실패한다([#468](https://github.com/shim9610/figgy/issues/468)). 끌기와 `place_feynman_vertices`는 일반 차트 호출이기 때문이다.

<a id="data_config--series-선언형-스키마-활성-api"></a>
<a id="data_config--시리즈-선언-형식"></a>

### `data_config` 시리즈 선언 형식

차트의 시리즈는 `data_config::SeriesConfig`로 선언한다. `render_type`이 시리즈가 그리는 것(선, 점, 오차 막대, 막대, 필드, 등고선, 벡터와 아래의 다른 종류)을 정하고, 색·두께·모양은 해당 스타일 설정에서 읽는다.

| 타입 | 필드 | 역할 |
|---|---|---|
| `SeriesConfig` | `series_id, source_id?, label, x_column: ColumnId, y_column: ColumnId, z_column?, x_segment_column?, y_segment_column?, highlight_rows?, draw_order?, pixel_offset, render_type` | 시리즈 설정. `z_column`은 3D 차트에서 `right_y`로 읽는 높이이며 평면 차트에서는 보관만 하고 쓰지 않는다. `source_id`는 생략할 수 있으며, 피킹·선택 결과에서 호스트가 데이터 출처를 구분하는 데 쓴다. 컬럼 ID는 상주 풀 또는 재공급 가능한 비상주 소스를 가리킨다. 웹 편집 중 표시할 라벨은 `legend.content`를 기준으로 하며 일반 시리즈 편집은 기호만 갱신한다. `SeriesConfig.label`은 `resetLegendFromSeriesLabels()`로 범례를 다시 만들 때 사용한다. `x_segment_column` / `y_segment_column`은 유전체 축에서 행마다 구간을 지정하고(#645), `highlight_rows`는 선택처럼 강조할 행 집합(`Renderer::upsert_row_set`)을 지정하며(#651), `draw_order`는 마커를 그 행 집합의 순서대로 그릴 행 집합을 지정해 나중 행이 위에 오게 하고 정렬한 컬럼 사본은 만들지 않으며(#1040: 두 번 넣은 행은 두 번 그리고, 없는 행은 그리지도 피킹하지도 않으며, 피킹 동점은 나중에 그린 행이 이긴다. 마커만 그리는 xy·삼각 시리즈, Precise 스타일, 3D·평행 좌표 차트 제외. 영역 선택과 데이터 마크 벡터 내보내기는 거부한다), `pixel_offset`은 xy 시리즈를 데이터 옆으로 그만큼의 논리 픽셀 옮겨 그린다(`[오른쪽 x, 아래 y]`, #903). 설정하지 않으면 JSON에서 생략한다. |
| `DataRenderType` | 26종 열거형 | 시리즈가 그리는 것. 종류마다 쓰는 스타일만 가진다. 마커·선·오차 막대·스템은 한 종류 `Xy(XySeries { scatter, line, errors, stem })`(`ErrorBars { x, y, style }`)이고, 행렬 위의 채움·등고선·곡면 모양은 `Field(FieldSeries { matrix, fill, contour, surface })`다. JSON에는 조합마다 키 하나를 쓰며 아래 표에 있다. |
| `ErrorRef` | `Symmetric { column }` 또는 `Asymmetric { lower, upper }` | 오차 막대 컬럼 참조. Symmetric은 ±σ, Asymmetric은 아래·위 값을 별도 지정 |
| `DataLineStyleConfig` | `line_style, line_color, line_width, fill?, fill_color?, fill_pattern?, interpolation` | 선 모양. `fill`은 선 아래(`ToBaseline(y)`) 또는 다른 시리즈까지(`ToSeries(series_id)`) 면을 채우고, `fill_color`는 생략 시 `line_color`의 알파를 1/4로 줄인 색이며, `fill_pattern`은 채움 위에 `FillPattern`을 그리고(#901, 없으면 생략), `interpolation`은 `Linear`(기본)·`StepPre`·`StepPost`·`StepMid`다. [면 채움과 계단선](#면-채움과-계단선) 참고 |
| `DataScatterStyleConfig` | `point_color, point_shape, point_size, point_style_table?, point_style_index_column?, point_style_overrides?, point_color_map?, point_size_map?, outline_color?, outline_width?, ground?` | 점 모양. 정밀 모드에서 선택적인 스타일 표·개별 설정으로 색·모양·크기·테두리 색·테두리 두께·바탕의 전체 또는 일부를 바꿀 수 있다. [마커 테두리](#마커-테두리) 참고. `point_color_map`은 값 컬럼을 `Config.colorbar`로 색에, `point_size_map`은 값 컬럼을 명시한 범위로 크기에 대응시킨다. [점 색과 크기 매핑](#점-색과-크기-매핑) 참고 |
| `DataErrorBarStyleConfig` | `error_bar_color, _width, _cap_size, cap_width, error_bar_style_table?, error_bar_style_index_column?, error_bar_style_overrides?` | 오차 막대 모양. 정밀 모드에서는 선택적인 스타일 표·개별 설정으로 색·몸통 두께·끝선 절반 길이·끝선 두께의 전체 또는 일부를 바꿀 수 있다. |
| `DataBarStyleConfig` | `fill_color, border_color, border_width, baseline, gap_px, width_ratio, orientation, bar_style_overrides?` | 히스토그램 모양. `width_ratio`는 구간 가운데에 놓인 막대의 너비 비율이다. 개별 설정으로 특정 구간의 채움·외곽선·간격·너비를 바꿀 수 있다. |
| `ScatterShape` | 열거형 27종 | 원·사각형·방향별 삼각형·마름모·십자·더하기·오각형·육각형·팔각형·별과 내부를 채운 형태, 그리고 `Tick`(마커 높이의 세로 선, 채우지 않음) |
| `MatrixRef` | `columns, orientation, grid_layout` | `Heatmap` / `Contour` / `HeatmapContour` 시리즈, `RgbImage`의 채널 하나, 격자 벡터의 격자. 등록된 컬럼 ID를 격자 순서대로 나열한다. `orientation`은 `ColumnsAreX`(각 컬럼이 한 x 위치의 y 값들) 또는 `ColumnsAreY`이고, `grid_layout`은 `Edges`(좌표 컬럼이 셀 경계 n + 1개), `Centers`(셀 중심 n개), `Hexagonal`(위가 평평한 육각형의 중심 n개, 헥스빈) 중 하나다. [행렬 필드와 등고선](#행렬-필드와-등고선) 참고 |
| `FieldFillConfig` | `mode, shading, opacity, cell_border?, cell_gaps?, outlined_cells?` | 히트맵 채움. `mode`는 `Continuous` 또는 `Bands`(등고선 레벨 사이 구간마다 한 색), `shading`은 `Flat`(셀마다 한 색) 또는 `Interpolated`(셀 꼭짓점 사이 이중선형 보간)이며, `opacity`는 색상표의 알파에 곱한다. 칸 꾸밈(#827)은 설정하지 않으면 JSON에서 빠진다. `cell_border`(`CellBorder { color, width }`)는 모든 칸 경계를 가운데로 하는 `width` 논리 픽셀 두께의 선이다(바깥 경계는 안쪽 절반만 보인다). `cell_gaps`(`CellGaps { after_x, after_y, width, widths_x?, widths_y? }`)는 x와 y 방향으로 나열한 칸 번호 뒤의 경계를 가운데로 `width` 논리 픽셀 폭을 비운다. `widths_x`·`widths_y`를 주면 `after_x[i]`·`after_y[i]` 뒤의 간격은 i번째 폭을 쓰고(#922), 목록 길이는 번호 목록과 같아야 한다(`HeatmapCellGapWidths`). 폭은 양옆 칸에서 절반씩 가져오므로 칸의 위치는 그대로이고, 간격 위의 포인터는 아무것도 선택하지 않는다. `outlined_cells`(`CellOutlines { cells, color, width }`)는 나열한 `[x, y]` 칸의 경계 안쪽에 `width` 논리 픽셀 두께의 테두리를 그린다. 번호는 선택 결과가 알려 주는 번호이고, 목록은 엄격히 증가해야 하며 개수 제한이 없다. 두께와 폭은 `0..=64`다. `Edges`나 `Centers` 칸의 `Flat` 히트맵을 평면 직교 차트에 그릴 때만 쓸 수 있고(`HeatmapCellStyleLattice`), 스트리밍 소스는 거부한다 |
| `ContourConfig` | `levels, line, per_level_color?, labels?` | 등고선. `levels`는 데이터 단위의 명시적 목록(최대 1024개)이다. `contour.set_nice_levels(&colorbar.axis, n)`은 색상 막대 범위 안쪽(양 끝 제외)에 약 `n`개의 깔끔한 레벨을 쓰고(`ContourConfig::nice_levels`는 쓰지 않고 돌려주기만 한다), `contour.set_colormap_colors(&colorbar)`는 색상표에서 `per_level_color`를 채운다 |
| `ContourLabelConfig` | `visible, font_size, color, format, significant_digits, spacing_px, anchors, bg_color?, bg_padding_px` | 선 위의 레벨 라벨. `spacing_px`는 유한한 양수여야 하며, `anchors`가 비어 있으면 자동으로 배치한다 |

**`DataRenderType`의 36가지 작성 형식**

각 행은 JSON 키다. Rust에서는 마커·선·오차 막대의 아홉 행(`Line`부터 `LineScatterErrorbarXY`까지)이 해당 부분을 채운 `DataRenderType::Xy`이고(`err_x` / `err_y` / `err_style`은 `ErrorBars { x, y, style }`), `Heatmap`, `Contour`, `HeatmapContour`는 `fill`, `contour` 또는 둘 다를 채운 `DataRenderType::Field`다. 나머지 행은 같은 이름의 Rust 종류다.

| 종류 | 사용하는 스타일 | 의미 |
|---|---|---|
| `Line { line }` | line | 선만 |
| `Scatter { scatter }` | scatter | 점만 |
| `ScatterLine { scatter, line }` | 둘 다 | 점 + 연결선 |
| `ScatterErrorbarX { scatter, err_x, err_style }` | scatter + errorbar | 점 + X 오차 막대 |
| `ScatterErrorbarY { scatter, err_y, err_style }` | scatter + errorbar | 점 + Y 오차 막대 |
| `ScatterErrorbarXY { scatter, err_x, err_y, err_style }` | scatter + errorbar | 점 + X/Y 오차 막대 |
| `LineScatterErrorbarX / Y / XY` | line + scatter + errorbar | 위 3 + 연결선 |
| `Histogram { bar }` | bar | 호스트가 집계한 경계·빈도 `(edges, counts)`로 막대를 그린다. `bar.orientation`이 `Vertical`이면 X컬럼이 경계, Y컬럼이 빈도이며 `Horizontal`은 반대다. `edges = counts + 1`이라는 길이 관계로 역할을 추측하지 않는다. |
| `Heatmap { matrix, fill, surface?, projection? }` | fill | 면만. 3D 차트에서는 곡면. `projection: "Diagonal"`은 Hi-C 접촉 지도처럼 45° 돌려 그린다 |
| `RgbImage { red, green, blue, range, shading, opacity }` | fill | 컬러 이미지. 같은 격자 위의 행렬 세 개를 R·G·B 채널로 읽어 `range`를 0..1로 선형 매핑한다. 색상 막대를 쓰지 않는다 |
| `ChannelImage { channels, shading, opacity }` | fill | 다채널(형광) 이미지. 같은 격자 위의 회색조 행렬을 채널마다 창(window)과 색으로 보여 주고 더한다. 색상 막대를 쓰지 않는다 |
| `Contour { matrix, contour }` | contour | 선만. 3D 차트에서는 바닥에 |
| `HeatmapContour { matrix, fill, contour, surface? }` | fill + contour | 면 + 그 위의 선. 3D 차트에서는 곡면과 바닥의 선 |
| `Vector { components, style }` | vector | 표본마다 화살표 하나. `components`는 X·Y 앵커와 정렬된 (u, v) 컬럼 쌍(`Points`) 또는 좌표 컬럼 위의 행렬 두 개(`Grid`)이고, `style`은 색·크기·피벗·스케일·선택적 색상 매핑이다. 3D 차트에서 `Points` 벡터는 `w`와 시리즈의 `z_column`도 읽는다([3D 벡터장](#3d-벡터장)). [벡터장](#벡터장) 참고 |
| `CategoryBars { color, style, labels, label_format, overrides?, letter? }` | category bar | 차트의 범주형 축에서 범주마다 막대 하나. 위치 컬럼 `0..n`과 범주마다 값 하나(NaN은 누락)를 읽으며 두 컬럼의 역할은 `Config::bar_groups`의 방향이 정한다. `style`은 `CategoryBarStyle`(재질·모서리·외곽선·질감·광택·강조), `overrides`는 범주 ID로 막대 하나의 모양을 바꾼다. `labels.text`는 `format_labels`가 기록한 값 라벨 문자열이며 막대 끝에 그린다. `labels.offsets`는 라벨마다 끌어 옮긴 거리다. `errors`(#902, `Option<BarErrors>`)를 두면 막대마다 값에서 오차 막대를 막대 가운데에 그린다. `BarErrors::new(ErrorRef::Symmetric { column }, style)`이나 `ErrorRef::Asymmetric { lower, upper }`와 `DataErrorBarStyleConfig`로 만들며, 직교 좌표 차트의 묶음·겹침 막대에서만 쓸 수 있다([범주형 막대](CATEGORICAL.md#오차-막대)). `letter`(#671, `sequence` 기능)를 두면 막대마다 내장 굵은 글꼴의 그 글자를 막대 크기로 늘여 채움 색으로 그린다. 서열 로고는 글자마다 시리즈 하나를 두고 `Ascending`으로 쌓는다. 범주형 각도 축을 가진 극좌표 차트에서는 막대가 쐐기, 즉 로즈([POLAR.md](POLAR.md#로즈극좌표-막대))가 된다. [범주형 막대](CATEGORICAL.md#한국어-사용법) 참고 |
| `BoxPlot { color, style, labels, outliers?, overrides?, violin?, points? }` | box plot | 차트의 범주형 축에서 범주마다 상자 하나. `x_column`은 위치 컬럼 `0..n`, `y_column`은 상자 통계 레코드(`BOX_PLOT_RECORD`, 범주마다 한 행, NaN은 누락)의 ID, `outliers`는 범주마다 이상치 묶음 하나를 담은 가변 길이 컬럼이며 방향이 바뀌어도 역할은 그대로다. `style`은 `BoxPlotStyle`(재질·외곽선·중앙값·수염과 캡·노치·평균과 이상치 표식), `overrides`는 범주 ID로 상자 하나(와 그 바이올린)의 모양을 바꾼다. `labels.text`는 호스트가 기록한 라벨 문자열(`format_box_plot_labels`)이며 상자 꼭대기 위에 그린다. `labels.offsets`는 라벨마다 끌어 옮긴 거리다. `violin`은 호스트가 준 밀도 곡선을 상자 뒤에 그리고(`ViolinBody::Symmetric` 또는 `Split`, 반쪽마다 가변 길이 곡선과 인덱스가 맞는 밀도 컬럼, `box_width`는 칸에서 상자가 차지하는 비율, 상자 없는 바이올린이면 `y_column`은 비움), `points`는 원시 점을 칸 안에 흩뜨려 그린다(레인클라우드). 순서가 맞지 않는 통계는 검사하지 않고 그릴 때 맞춘다. [박스플롯](BOXPLOT.md) 참고 |
| `RangeBars { color, style, start, whiskers?, color_by?, progress?, connector?, slot_width?, labels }` | range bar | 행마다 위치(`x_column`)에서 `start`부터 끝(`y_column`)까지 막대 하나를 방향과 관계없이 그린다. 폭포 차트, 캔들스틱, 상태 타임라인, 간트 차트에 쓴다. `whiskers`는 저점에서 고점까지 선을 더하고, `color_by`는 시리즈, 주어진 두 끝의 방향(합계 표시 컬럼 포함), 상태 인덱스 중 하나로 색을 정한다. `progress`는 끝나지 않은 몫을 음영으로 표시하고, `connector`는 각 끝을 다음 막대와 이으며, `slot_width`는 수치(시간) 위치 축에서 칸 크기를 정한다. 모든 값은 호스트가 준다. `labels.text`는 행마다 호스트 문자열 하나다. [범위 막대](RANGEBARS.md) 참고 |
| `Ternary { c_column, scatter?, line?, region? }` | ternary | 삼각 좌표 차트(`Config.ternary`)의 세 성분 표본. `x_column`, `y_column`, `c_column`이 정규화하지 않은 세 성분이며, 각 표본은 성분을 삼각형 꼭짓점에 가중해 놓는다. `scatter`는 마커(모든 산점도 스타일·표·개별 설정·매핑), `line`은 직선 보간에 채움 없는 선(모든 점선 형식)을 그리고, `region`(`TernaryRegionStyle { color, opacity }`)은 표본이 그리는 닫힌 다각형을 모든 시리즈의 마커와 선 아래에 채운다(NaN 행이 다각형을 나누며, 한 시리즈 안에서는 짝홀 규칙이라 다른 다각형 안의 다각형은 구멍이 된다). 적어도 하나를 지정해야 하며 지정하지 않은 것은 JSON에서 생략한다. 성분이 음수이거나 유한하지 않거나 합이 0 이하인 표본은 그리지 않고 선을 끊는다. 스트리밍 소스는 거부한다. [삼각 좌표 플롯](TERNARY.md) 참고 |
| `EnergyLevels(EnergyLevelSeries)` | energy levels | 에너지 준위(그로트리안) 도표([#203](https://github.com/shim9610/figgy/issues/203)). DataLess 시리즈라 모든 값이 차트 설정에 있고, `x_column`과 `y_column`은 비워 두며 등록하는 컬럼이 없다. 자세한 내용은 [에너지 준위](#energylevels-ko)를 참고한다 |
| `Feynman(FeynmanSeries)` | Feynman diagram | 파인만 도표([#234](https://github.com/shim9610/figgy/issues/234)). DataLess 시리즈라 위상이 차트 설정에 있고 꼭짓점 위치는 선택 사항이며, `x_column`과 `y_column`은 비워 두고 등록하는 컬럼이 없다. 자세한 내용은 [파인만 도표](#feynman-ko)를 참고한다 |
| `Parallel { columns, line, color_column }` | parallel | 평행 좌표 차트(`Config.parallel`)의 축을 가로지르는 행마다 꺾은선 하나. `columns`는 축 순서대로 축마다 컬럼 하나(`x_column`·`y_column`은 그 첫 둘), `line`은 행의 색과 굵기(실선·직선·채움 없음), `color_column`은 `Config.colorbar`로 행마다 색을 입히는 선택 컬럼이다. 유한하지 않은 값이 있는 행은 그 축에서 끊긴다. [평행 좌표](#평행-좌표) 참고 |
| `Radar { color, style, labels }` | radar | 극좌표 차트의 범주형 각도 축에서 범주마다 값 하나를 지나는 닫힌 외곽선. `x_column`은 위치 컬럼 `0..n`, `y_column`은 값이다(NaN이면 그 자리에서 외곽선과 채움이 끊긴다). 마지막 범주와 첫 범주를 닫는 세그먼트로 잇는다. `style`은 `RadarSeriesStyle`(선 굵기, 채움 색이나 `fill_opacity`, 꼭짓점 표식과 크기)이며, 전체 원에서는 안쪽 고리까지 채우고 꼭짓점 표식은 산점도 마커로 그린다. `labels.text`는 `format_radar_labels`가 기록한 값 라벨 문자열이며 꼭짓점 바깥쪽 바큇살 방향에 그린다. `labels.offsets`는 라벨마다 끌어 옮긴 거리다. `Chord` 보간의 `Config.polar`가 필요하고 레이어마다 레이더 시리즈 수에는 상한이 없으며 스트리밍 소스는 거부한다. [레이더 차트](RADAR.md) 참고 |
| `Streamlines { line, arrows, color_map }` | line | 호스트가 적분한 유선. 시리즈 컬럼에 차례로 담고 유선 사이에 NaN 행을 둔다. 화살표 머리와 색 컬럼은 선택이다. [유선](#유선) 참고 |
| `TriMesh(TriMeshSeries)` | fill + contour | 호스트가 준 삼각형 위의 필드. 3D 차트에서는 곡면이다. [삼각 메시](#삼각-메시) 참고 |
| `MonotonicLine(MonotonicLineSeries { group, channel, line })` | line | 단조 x 그룹의 채널 하나. 호스트가 호출마다 빌려 주는 등간격 표본을, 픽셀 열마다 첫·끝·최저·최고 표본을 지나는 선으로 그린다. [MONOTONIC.md](https://github.com/shim9610/figgy/blob/master/crates/model/MONOTONIC.md) 참고 |
| `RangeLinks(RangeLinkSeries)` | range bar | 폭포 차트의 연결선처럼 범위 막대 끝을 잇는 선. [RANGEBARS.md](RANGEBARS.md) |
| `Molecule(MoleculeSeries)` | 3D | 3D 차트 상자 안의 원자와 호스트가 준 결합(구·원기둥 임포스터). [MOLECULE.md](MOLECULE.md) |
| `Cartoon(CartoonSeries)` | 3D | 잔기마다 추적 원자 하나로 만드는 단백질·핵산 카툰. [MOLECULE.md](MOLECULE.md#cartoon) |
| `Ribbon(RibbonSeries)` | ribbon | 행마다 두 구간을 잇는 띠나 호(직교·극·유전체 축). `flow`가 있으면 생키·코드 도표의 노드나 링크 ([#649](https://github.com/shim9610/figgy/issues/649)). [BIO.md](BIO.md#ribbons-arcs-sankey-and-chord-diagrams) |
| `Tree(TreeSeries)` | tree | 트리 컬럼으로 그리는 계통수·덴드로그램 ([#646](https://github.com/shim9610/figgy/issues/646)). [BIO.md](BIO.md#trees-and-dendrograms) |
| `TileMatrix(TileMatrixSeries)` | tile matrix | 두 범주형 축의 칸마다 글리프 표와 코드 컬럼으로 그리는 글리프: 온코프린트·군집 히트맵·도트 플롯·UpSet·서열 정렬 ([#648](https://github.com/shim9610/figgy/issues/648)). [BIO.md](BIO.md#tile-matrices) |
| `Polygons(PolygonSeries)` | polygon | 비정형 꼭짓점 컬럼의 다각형. 구멍은 짝홀 규칙 ([#650](https://github.com/shim9610/figgy/issues/650)). [BIO.md](BIO.md#polygons-fish-and-muller-plots) |
| `Fish(FishSeries)` | polygon | 피시 컬럼으로 그리는 시간에 따른 클론(피시·뮐러 도표) ([#674](https://github.com/shim9610/figgy/issues/674)) |
| `Edges(EdgeSeries)` | network | 노드 산점 시리즈의 행 사이를 잇고 마커에서 끊기는 간선 ([#669](https://github.com/shim9610/figgy/issues/669)). [BIO.md](BIO.md#networks) |

세로·가로 설정과 기존 차트의 방향 변경 예제는 [히스토그램 사용법](HISTOGRAM.md)에 있다.

<a id="마커-테두리"></a>

#### 마커 테두리

마커의 선 두께는 `outline_width` 논리 픽셀(기본값 1.5)이며 `point_size`처럼 표시·출력 배율을 곱한다. 그래서 2배 출력에서는 선도 두 배로 굵어진다(#822, 0.20 이전에는 배율과 관계없이 1.5 장치 픽셀이었다). `outline_color`(기본값은 점 색)가 선 색을 정한다. 채운 도형은 `outline_color`나 `outline_width`를 지정했을 때만 테두리를 그리며, 테두리는 채움 위에 윤곽선 중심으로 한 프래그먼트에서 그리므로 반투명 테두리가 채움과 겹쳐 진해지지 않는다. `ground`는 속이 빈 닫힌 도형(원, 사각형, 삼각형, 마름모, 다각형, 별)의 안쪽을 선 아래에 칠한다. 더하기·십자·틱에는 안쪽이 없다. 세 필드는 시리즈 스타일과 스타일 표의 행·개별 설정 모두에서 선택 사항이며, 없으면 JSON에서 생략한다. 두께는 유한한 0 이상이어야 하며(`RuleKind::MarkerOutlineWidth`), 0이면 채운 도형을 테두리 없이 그린다. 피킹, 선택 테두리, 크기 범례, SVG/PDF 데이터 마크가 같은 선을 쓴다. 스트리밍 시리즈가 세 필드 중 하나를 쓰거나 틱을 그리면 거부한다(`RuleKind::StreamedMarkerPaint`). 상자 그림의 이상값과 바이올린의 점은 고정된 선 두께를 유지하되 표시·출력 배율을 곱한다.

<a id="점-색과-크기-매핑"></a>

#### 점 색과 크기 매핑

마커를 그리는 모든 `DataRenderType`은 일반 값 컬럼 두 개를 점에 대응시킬 수 있다. 두 필드는 모두 선택 사항이며 생략하면 JSON에서 빠지므로, 두 필드가 없는 문서는 읽고 다시 써도 바이트 단위로 같다.

- `point_color_map: Option<PointColorMap { column }>`은 `column`의 값으로 점마다 색을 정한다. 히트맵 셀과 똑같이 `Config.colorbar`를 거치므로 범위·스케일·색상표·`nan_color`는 색상 막대가 정하고 차트의 Z 스케일은 하나로 유지된다. 색상 막대가 없으면 시리즈를 거부한다. 유한하지 않은 값과 로그 색상 막대의 0 이하 값은 `nan_color`로 그린다. `Chart::auto_fit_colorbar_union(pool, ids, padding)`은 넘겨받은 컬럼 ID로 공유 범위를 맞추며 행렬 컬럼과 색 매핑 컬럼을 구분하지 않는다. 웹 `autoFitColorbar`는 차트의 행렬 컬럼, 점 색 매핑 컬럼, 벡터 색 매핑 컬럼을 모두 모아 맞춘다.
- `point_size_map: Option<PointSizeMap { column, domain_min, domain_max, min_px, max_px, scale }>`은 `domain_min..domain_max`를 마커 반지름 `min_px..max_px`에 대응시킨다. 단위는 `point_size`와 같은 논리 픽셀이며 출력 배율도 똑같이 적용된다. 범위는 유한하고 `domain_min < domain_max`여야 하며, `min_px`와 `max_px`는 유한한 0 이상의 값이고 `min_px <= max_px`여야 한다. `scale`은 `SizeScale::Area`(기본값. 값이 마커 넓이에 비례하며 버블 크기를 읽는 일반적인 방식) 또는 `Radius`다. 범위 밖 값은 양 끝으로 고정하고, 유한하지 않은 값은 점을 숨기며 피킹에서도 뺀다. 범위는 컬럼에서 추측하지 않는다. `PointSizeMap::fit_domain(min, max)`는 `auto_ticks`가 눈금 간격을 쓰듯 호스트가 이미 가진 통계로 범위만 쓰므로, 점을 추가해도 다른 점의 크기가 바뀌지 않는다. `PointSizeMap::radius_px(value)`가 그리는 반지름을 돌려주며 피킹도 같은 반지름을 쓴다.
- 채널별 우선순위는 개별 설정 > 값 매핑 > 스타일 표 슬롯 > 시리즈 기본값이다. 모양은 계속 표·개별 설정·기본값에서 정하므로 범주형 모양 컬럼과 연속 색 컬럼을 함께 쓸 수 있다. `point_size`를 지정한 개별 설정은 숨겨진 점을 다시 보이게 한다.
- 값 컬럼은 시리즈의 x/y 컬럼과 인덱스가 맞아야 하고 모든 점을 덮어야 하며, 더 짧으면 준비 단계에서 오류가 난다. 다른 시리즈 컬럼처럼 값 컬럼을 지우면 시리즈가 무효가 된다. 피킹(`ChartMut::pick`, 웹 `pickPoint`), 선택 테두리, 웹 `selectionDetails`(`color_value` / `size_value`), PNG 출력이 모두 매핑된 색과 반지름을 따른다. 매핑에는 GPU 상주 컬럼이 필요하므로 스트리밍 소스는 거부한다. Sketch·Milkyway·Constellation 스타일은 스타일 표와 마찬가지로 매핑을 무시한다.

값 컬럼을 갱신하면 다음 그리기부터 점에 반영된다. [examples/value_maps.rs](examples/value_maps.rs)에 두 매핑을 함께 쓰는 예제가 있다.

<a id="벡터장"></a>

#### 벡터장

`DataRenderType::Vector(VectorSeries { components, style })`는 표본마다 화살표 하나를 그린다. `components`는 (u, v) 성분을 읽을 곳이며, 다른 종류와 마찬가지로 시리즈의 `x_column` / `y_column`이 기준점이다.

- `VectorComponents::Points { u, v, w }`: 기준점과 인덱스가 맞는 값 컬럼. 인덱스마다 화살표를 하나 그리며, 개수는 네 컬럼(`VectorColorMap::Column`이 있으면 다섯 컬럼) 중 가장 짧은 길이다. `w: Option<ColumnId>`는 z 성분으로, 3D 차트에서만 기준점 높이 `SeriesConfig.z_column`과 함께 읽는다([3D 벡터장](#3d-벡터장) 참고). 평면 차트에서는 둘 다 보관만 하고 쓰지 않으며, `w`가 `None`이면 JSON에서 생략한다.
- `VectorComponents::Grid { u, v }`: 히트맵 행렬과 똑같이 시리즈의 좌표 컬럼 위에 선언한 `MatrixRef` 두 개. 두 격자의 `orientation`과 `grid_layout`이 같아야 하며 다르면 거부한다. `Centers`에서는 좌표 위에, `Edges`에서는 셀 중심(두 경계의 데이터 좌표 중점이라 로그축에서는 화면 중점과 다르다)에 화살표를 놓는다. 두 격자가 공통으로 덮는 범위까지만 그리고, 짧은 히트맵 행렬처럼 잘림으로 보고한다. 같은 격자의 히트맵·등고선과 좌표 컬럼을 함께 쓸 수 있으며, 촘촘한 필드 위에 성긴 화살표를 그리려면 더 성긴 좌표 컬럼을 따로 등록한다.

`VectorStyle`은 화살표 모양이다.

- `color`는 `color_map`이 없을 때의 화살표 색이다. `width_px`(몸통 두께), `head_length_px`, `head_width_px`는 `point_size`와 같은 논리 픽셀이며 출력 배율이 적용되고, 유한한 0 이상의 값이어야 한다. 화살표가 머리보다 짧으면 머리를 화살표 길이에 맞춰 줄인다.
- `scale`: `VectorScale::Pixels { px_per_unit }`는 `px_per_unit * |(u, v)|` 픽셀 길이로 그리며, 방향은 두 축의 단위당 픽셀 비율을 따른다. 그래서 (1, 1) 벡터는 데이터 영역의 가로세로 비율만큼 기운다. `VectorScale::Data { factor }`는 축 변환을 거쳐 끝점을 데이터 좌표 `anchor + factor * (u, v)`에 두므로, 화살표가 뒤집힌 축이나 로그축을 따르고 끝점도 자동 범위 맞춤에 들어간다. 배율은 유한하고 0이 아니어야 한다. `VectorStyle::fit_scale(u_bounds, v_bounds, target)`은 호스트가 이미 가진 성분 통계로, 그 범위에서 가능한 가장 긴 벡터가 `target`(`Pixels`는 논리 픽셀, `Data`는 데이터 단위)이 되도록 배율만 쓴다. 따라서 표본을 추가해도 다른 화살표의 길이가 바뀌지 않는다.
- `auto_scale`(#357): 다음 맞춤이 `Pixels` 배율을 쓸지 정한다. 쓰면 가장 긴 벡터가 화살표 간격만큼(`VectorStyle::auto_scale_target_px`: `sqrt(데이터 영역 / 화살표 수)`의 0.9배, 머리 길이 이상) 그려진다. 맞춤은 한 번만 한다. 새 차트(`LayoutState::Fitted`)의 `Renderer::register_chart`, `Renderer::fit_ranges`, `Renderer::commit_auto_fit_all`(웹 `autoFitAll`)이 `Renderer::fit_vector_scales`를 실행해 결과를 `scale`에 저장하고 `auto_scale`을 끈다. 그래서 이후 맞춤에서도 저장된 배율이 유지된다. 성분이 모두 0인 필드는 이 값을 그대로 둔다. 화살표는 항상 저장된 `scale`로 그린다. 시리즈 생성자는 이 값을 켜고, 명시적 배율인 `fit_scale`, `fit_scale_3d`, `vector_scale` 빌더는 끈다. `false`이면 JSON에서 생략하며, 이 키가 없는 문서는 `false`로 읽는다.
- `pivot`: `Tail`(기본값, 기준점이 꼬리), `Middle`, `Tip`.
- `min_length_px`: 배율을 적용한 길이가 이보다 짧은 화살표는 그리지 않는다. 0 벡터와 유한하지 않은 성분이나 기준점도 그리지 않는다.
- `color_map: Option<VectorColorMap>`: 점 형식에는 `Column(id)`, 격자 형식에는 `Grid(MatrixRef)`를 쓰며 성분 형식과 맞아야 한다. 값은 히트맵 셀이나 `point_color_map` 마커와 똑같이 `Config.colorbar`로 색이 정해지며, 색상 막대가 없으면 시리즈를 거부한다.

상호작용은 성분 형식을 따른다. 점 벡터는 마커처럼 기준점에서 피킹하며, 반지름은 머리와 몸통 중 넓은 쪽의 절반이다. 선택 테두리, 웹 `stepSelection`과 `selectionDetails`(`u`, `v`, `color_value`), PNG 출력도 같은 기준을 쓴다. 격자 벡터는 히트맵 셀처럼 `u` 격자의 셀 단위로 피킹하고 강조한다. 자동 범위 맞춤(`begin_series_fit_extent`, 웹 범위 요청)은 기준점과 데이터 배율 점 벡터의 끝점을 포함하며, 격자 벡터의 데이터 배율 끝점은 포함하지 않는다. 성분에는 GPU 상주 컬럼이 필요하므로 스트리밍 소스는 거부한다. Sketch·Milkyway·Constellation 스타일은 벡터를 그리지 않는다(`draw_style_supports`가 `false`를 돌려준다). 범례 기호는 시리즈 색의 화살표 머리가 달린 선이다.

성분 컬럼을 갱신하면 다음 그리기부터 화살표에 반영된다. [examples/vector_field.rs](examples/vector_field.rs)에 두 형식의 예제가 있다.

<a id="3d-벡터장"></a>

##### 3D 벡터장

3D 차트(`Config.view_3d`, [SURFACE.md](SURFACE.md))에서 점 벡터는 행마다 `(x, y, z)`에서 `(u, v, w)` 방향으로 화살표 하나를 그린다(#211). 기준점 높이는 `SeriesConfig.z_column`(`right_y`로 읽음), z 성분은 `w`에 적으며, 빠진 쪽마다 따로 오류를 낸다. 격자 형식은 3D 차트에서 거부하므로("a grid vector draws flat"), 3D 격자는 호스트가 점 컬럼으로 올린다. 개수는 x, y, z, u, v, w와 색 컬럼 중 가장 짧은 길이다.

- 글리프는 평면과 같다. 카메라를 향하고 두께와 머리는 논리 픽셀이며, 머리 폭 절반 굵기의 관 앞면 깊이에 놓여 곡면, 3D 표식, 다른 화살표와 깊이 테스트를 한다.
- `Data { factor }`는 축마다 데이터 단위로 끝점을 `anchor + factor · (u, v, w)`에 두고 카메라로 투영하므로 화살표가 원근에 따라 짧아진다. 기준점이나 끝점이 상자를 벗어나면 그리지 않는다.
- `Pixels { px_per_unit }`은 기준점에서 화면 평면 안의 길이다. 화면 평면에 놓인 화살표는 `px_per_unit · |(u, v, w)|` 논리 픽셀이고, 나머지는 카메라에 따라 짧아진다.
- 피벗은 투영한 축을 따라 옮긴다. 정사영에서는 정확하고 원근 투영에서는 1픽셀 미만의 근사다.
- `VectorStyle::fit_scale_3d(u_bounds, v_bounds, w_bounds, target)`은 범위로 가능한 가장 긴 벡터 `hypot(max |u|, max |v|, max |w|)`가 `target` 길이가 되도록 배율을 쓴다. 속력으로 칠하려면 호스트가 크기 컬럼을 올린다.
- z 축 맞춤은 `Data` 화살표에 대해 컬럼 통계로 `[z_min + f·w_min, z_max + f·w_max]`를 더한다.
- 피킹, 기준점 테두리, `step_selection`, `selectionDetails`(`z`, `w` 추가)는 3D 마커와 같다. 스트리밍 소스는 거부한다.

<a id="유선"></a>

#### 유선

`DataRenderType::Streamlines(StreamlineSeries { line, arrows, color_map })`은 유동장, 전기장, 자기장의 유선을 그린다. 장을 적분해 경로를 만드는 일은 호스트가 맡는다. 시리즈의 `x_column` / `y_column`에 모든 유선을 차례로 담고, 유선 사이에는 NaN 행을 하나 둔다. 다른 선 시리즈처럼 NaN에서 선이 끊긴다.

- `line: DataLineStyleConfig`은 그리는 선이다. 색, 두께, 점선 형식을 그대로 쓰며 `interpolation`은 `Linear`, `fill`은 `None`이어야 한다.
- `arrows: Option<StreamlineArrows>`가 있으면 그린 경로를 따라 `spacing_px`마다 벡터 글리프의 머리를 하나씩 놓는다. 위치는 시리즈 전체의 화면 호 길이로 재며, 첫 머리는 첫 점에서 간격의 절반만큼 떨어진 곳에 있다. 머리는 그 자리에서 경로의 접선 방향을 가리키고, 길이 `head_length_px`, 폭 `head_width_px`로 위치를 가운데에 두고 그린다. 세 값 모두 논리 픽셀이며 출력 배율이 적용된다. `spacing_px`는 0보다 크고 `head_length_px` 이상이어야 한다. 머리는 점선처럼 그린 선에 딸린 모양이다. 이동이나 확대로 경로의 화면 길이가 바뀌면 머리도 경로를 따라 옮겨 픽셀 간격을 유지하며, NaN 구간에는 머리가 없다. 머리는 선 아래에 그린다.
- `color_map: Option<PointColorMap>`이 있으면 좌표와 인덱스가 맞는 호스트 컬럼(속력 등)으로 선과 머리를 `Config.colorbar`의 색으로 칠한다. 범위, 스케일, 색상표, `nan_color`는 색상 막대가 정하며, 색상 막대가 없으면 시리즈를 거부한다. 선분 안에서는 두 표본 값 사이를 선형으로 이은 값의 색을 쓰고, 머리는 그 자리의 값으로 칠한다.

머리의 위치와 방향은 데이터 좌표에서 계산한다. 선형축에서는 그린 선분 위에 정확히 놓이며, 로그축에서는 화면 현과 1픽셀 미만으로 어긋난다. 피킹도 같은 계산을 따른다. 선과 머리는 선 시리즈처럼 피킹하고 선택한다. 머리를 눌러도 그 머리가 놓인 선분의 가까운 끝점을 돌려주며, `step_selection`은 NaN 구분 행을 포함한 꼭짓점을 차례로 옮긴다. 정밀 스타일에서만 그리고, 극좌표 차트와 스트리밍 소스는 오류로 거부한다. 범례 기호는 머리가 있으면 선 색의 화살표, 없으면 선이다.

<a id="평행-좌표"></a>

#### 평행 좌표

`DataRenderType::Parallel(ParallelSeries { columns, line, color_column })`([#141](https://github.com/shim9610/figgy/issues/141))은 `Config.parallel`이 있는 차트에서 다변량 표를 평행 좌표로 그린다. `Config.parallel`은 `ParallelOptions { axes }`이며 `bottom_x`의 범주마다 축 하나(`ParallelAxis { min, max, inverted, scale, label_offset }`)를 그 범주 자리에 세로로 세운다. `columns`는 축 순서대로 등록된 컬럼 하나씩이고(`x_column`·`y_column`은 그 첫 둘), 행 `r`은 축마다 `(v_i − min_i) / (max_i − min_i)`(로그 축은 `log10`, `inverted`면 뒤집음)에 놓인 점을 잇는 꺾은선이다. 호버·선택·보고 값은 원래 컬럼 값이다. 유한하지 않은 값이 있는 행은 그 축에서 끊긴다. 그리는 행 수는 가장 짧은 컬럼(색 컬럼 포함)이 정한다.

- `line`은 행의 색과 굵기다. 실선·직선·채움 없음이어야 한다.
- `color_column`이 있으면 행마다 그 컬럼 값을 `Config.colorbar`의 색으로 입힌다(색상 막대가 없으면 거부). 없으면 모든 행이 `line.line_color`다.
- 축마다 자기 범위의 선·눈금·라벨을 `left_y`의 스타일로 그린다. 라벨은 축마다 별도 요소(`Element::ParallelAxisLabel(i)`, 히트 id `parallel_axis_labels_{i}`)이며 끌면 그 축의 `label_offset`에 기록된다. 범주형 `bottom_x`가 축 이름·끌기·제목을 맡고 `left_y`는 정규화 띠(`0..1`)로 읽기만 하고 그리지 않는다.

규칙(`Config::validate_parallel`, 그릴 때 `InvalidConfig { field: "parallel" }`): 축 둘 이상, 축마다 유한하고 `min < max`인 범위(로그면 양수)와 유한한 `label_offset`, `bottom_x`는 축 수만큼의 범주, `left_y`는 범주형이 아닌 선형 `0..1`에 뒤집지 않음, 극좌표·삼각·3D가 아님, `overlays`·`line_offsets` 없음, `Precise` 스타일, 서브플롯 축 링크 없음. `Config::validate_parallel_series`(등록 시 `InvalidSeriesConfig`): 평행 좌표 차트는 `Parallel` 시리즈만 그리고 `Parallel` 시리즈는 평행 좌표 차트가 필요하며 축마다 컬럼 하나를 댄다(`x_column`·`y_column`은 그 첫 둘). 선은 실선·직선이고 채움이 없으며, `color_column`에는 `Config.colorbar`가 필요하다. 스트리밍 소스는 거부한다. 축 맞춤은 `Chart::auto_fit_parallel_axes`(평행 좌표 차트의 `auto_fit_layer_union`)가 컬럼 통계로 축마다 범위를 쓰며, 차트 자체의 축은 건드리지 않는다.

피킹은 가장 가까운 세그먼트의 행을 `PickedData::Point { point_index }`로 답하고, 선택한 행은 선택 색과 굵기로 모든 행 위에 다시 그린다. `step_selection`은 행을 옮기고, 선택한 행의 `selectionDetails()`는 축마다의 `values`와 매핑된 `color_value`를 보고한다. 축 수와 행 수에는 상한이 없다.

<a id="면-채움과-계단선"></a>

#### 면 채움과 계단선

선을 그리는 모든 종류(`Line`, `ScatterLine`, `LineScatterErrorbar*`)는 세 가지 선택 설정을 읽는다. 모두 기본값이면 JSON에서 생략하므로 기존 문서는 그대로 읽고 쓴다.

- `fill: Option<LineFill>`은 선과 기준 사이의 면을 채운다. `LineFill::ToBaseline(y)`는 데이터 값 `y`까지(보통 `0.0`), `LineFill::ToSeries(series_id)`는 지정한 시리즈의 선까지 같은 인덱스끼리 채운다(오차 막대가 추가 컬럼을 읽는 방식과 같다). 두 시리즈 사이 채움은 같은 x 컬럼을 써야 하며, x 컬럼이 다르거나 시리즈가 없거나 자기 자신을 가리키면 `InvalidSeriesConfig` 오류를 돌려준다. 상대 시리즈의 `interpolation`은 읽지 않고 이 선의 보간을 따른다.
- `fill_color: Option<Color>`는 채움색이다. 생략하면 `line_color`의 알파에 `DataLineStyleConfig::DEFAULT_FILL_ALPHA`(0.25)를 곱한 색을 쓰며, `effective_fill_color()`가 실제로 칠하는 색을 돌려준다.
- `interpolation: LineInterpolation`은 표본 사이를 직선(`Linear`) 또는 축에 평행한 계단 조각으로 잇는다. `StepPre`는 `x[i]`에서 `y[i + 1]`로 먼저 오른 뒤 `x[i + 1]`까지 수평으로, `StepPost`는 `y[i]`로 `x[i + 1]`까지 간 뒤 그 자리에서 오르고, `StepMid`는 두 x 값의 데이터 좌표 중점에서(픽셀 중점이 아니다. 로그축에서는 둘이 다르다) 오른다. 점선과 피킹이 계단 경로를 따르므로 점선 계단선은 모서리마다 패턴이 이어지고, 수직선 위를 클릭하면 경로상 위치에 따라 두 원본 인덱스 중 가까운 쪽을 돌려준다.

패널 안의 그리기 순서는 "모든 시리즈의 채움 → 모든 시리즈의 본체 → 모든 선택 강조"이며, 각 단계는 설정에 선언한 시리즈 순서를 그대로 따르고 자동으로 정렬하지 않는다. 따라서 다른 시리즈의 채움이 이 시리즈의 선을 덮는 일은 없고, 채움끼리는 선언 순서대로 겹친다. 채움은 선의 속성이며 그려진 잉크의 일부다. 칠해진 채움 안의 포인터는 선 위의 포인터처럼 시리즈에 적중하고, `ChartMut::pick` / `ChartMut::pick_data`(웹 `pickPoint` / `pickData`)는 선의 표본 가운데 가장 가까운 것을 알려 준다. 선택 표시는 선의 표본을 기준으로 동작하며 시리즈를 선택하면 채움도 함께 선택된다. 채움이 있는 시리즈의 범례 기호는 같은 고정 너비 영역 안에서 선 아래에 채움색 띠를 그린다.

제약:

- 채움은 x가 단조인 시리즈를 전제한다. x가 되돌아가는 구간에서는 사다리꼴이 겹쳐 반투명 채움이 두 번 섞인다.
- 채움과 계단 보간은 모두 GPU 상주 컬럼이 필요하다. 비상주(스트리밍) 시리즈에 채움이나 계단 보간을 지정하면 명시적 오류로 거부하며, `inspect_streaming_capability`도 같은 오류를 알린다.
- 선의 끊김(유한하지 않은 표본, 로그축의 0 이하 표본)은 같은 자리에서 채움도 끊는다.
- 로그 y축에서 0 이하 기준선은 위치가 없다. 면 전체를 지우는 대신 축 최솟값으로 고정한다. 로그축의 0 이하 값을 생략하는 규칙의 명시적 예외다.
- 채움은 그리기 스타일이 그 선을 그릴 때만 그린다(별자리 스타일은 `ScatterLine` 시리즈만 그린다). 채움은 항상 정밀 기하로 그리며, 스케치·밀키웨이·별자리 선은 그 위에 각자의 획을 올린다.

[examples/area_step.rs](examples/area_step.rs)는 시리즈 사이를 채운 예측 구간, 기준선까지 채운 계단선, 세 가지 계단 방식을 그린다.

#### 스템

마커를 그리는 시리즈는 `XySeries`의 `stem`을 지정하면 스템을 그린다
(#206). 기준선에서 각 점까지 점마다 선 하나를 그리며, 오차 막대와 선과
마커 아래에 놓인다. 스템 플롯(임펄스 응답 `h[n]`)이나, x 방향이면
롤리팝 차트가 된다. `stem`이 `None`이면 JSON에서 생략한다.

| 필드 | 타입 | 의미 |
| --- | --- | --- |
| `baseline` | `f64` | 모든 스템이 시작하는 곳. 값 축의 데이터 단위다(`Vertical`이면 y, `Horizontal`이면 x). 유한한 값이어야 한다. |
| `direction` | `CategoryBarDirection` | `Vertical`(기본값, 생략): y 방향 스템. `Horizontal`: x 방향 스템. 어느 쪽이든 `x_column`은 x, `y_column`은 y다. |
| `color` | `Color` | 선 색. 알파가 0이면 그리지도 픽하지도 않는다. |
| `width` | `f32` | 선 두께(논리 픽셀). 유한하고 0 이상이어야 하며 내보내기 배율을 따른다. |
| `line_style` | `LineStylePreset` | 점선 모양(`Solid`가 기본값이며 생략). 모든 스템의 점선은 기준선에서 시작한다. |

- 스템은 그 점의 마커 표본이 유효한 곳에서만 그린다. 좌표가 NaN이면
  그리지 않고, 로그 값 축에서 0 이하인 값도 그리지 않는다. 값이
  기준선과 같으면 길이가 없지만 마커는 그린다.
- 로그 값 축에서 0 이하인 기준선은 위치가 없으므로, 면 채움의 기준선처럼
  축 최솟값에 그린다.
- 스템을 픽하면 그 점을 돌려준다(`PickedData::Point`). 몸통, 기준선 끝,
  마커가 모두 해당하며 점선의 빈칸은 픽하지 않는다. 겹치면 마커가 이기고
  오차 막대도 이긴다. 선택, `step_selection`, 픽 고리는 점의 것을
  쓴다.
- 기준선은 히스토그램의 기준선처럼 값 축 자동 맞춤에 들어간다. 선
  오프셋 멤버의 스템과 기준선은 멤버와 함께 이동한다.
- 렌더러는 기준선을 따라 선을 그리지 않는다. 필요하면 기존 요소로
  그린다. 기준선 위치의 `AnnotationKind::ReferenceLine`(선택과 드래그
  가능)이나 축의 `cross_at`을 쓴다.
- 범례 기호는 오차 막대가 있는 시리즈처럼 마커 기호다.
- Sketch는 오차 막대 줄기처럼 스템을 흔들고, Milkyway는 제트로 그리며,
  Constellation은 오차 막대 시리즈처럼 스템 시리즈를 그리지 않는다.
- 거부: 마커 없는 스템, 극좌표 차트("stems are not drawn on polar axes"),
  3D 차트("stems draw flat: not on a 3D chart"), 스트리밍 소스
  (`RuleKind::StreamedStem`).
- 비용: 모든 행이 스템을 그리고, 오차 막대처럼 픽은 모든 행을 훑는다.
  lavapipe(CPU 래스터라이저)에서 1,000,001행을 그리는 데 약 1.2초, 마지막
  행을 픽하는 데 약 4.7초가 걸린다. 모든 행을 그리므로 행 수의 예산은
  호스트가 정한다.

<a id="히스토그램-막대"></a>

#### 히스토그램 막대

히스토그램 막대는 구간 가운데에 배치하며, `width_ratio`로 구간 대비 너비를 `0..=1` 범위에서 정한다. 여기에 `gap_px`만큼의 픽셀 간격을 추가로 뺀다. 너비가 1픽셀보다 큰 막대는 최소 1픽셀이 남도록 간격을 제한한다.

구간 자체가 화면에서 1픽셀보다 좁으면 픽셀 열마다 겹치는 구간 중 최댓값을 골라 0까지 채운다. 가로 히스토그램은 픽셀 행을 기준으로 계산하며 표시 범위를 벗어난 부분은 자른다. 이렇게 최댓값으로 고른 구간의 외곽선 두께와 불투명도가 모두 양수이면 그 영역 전체를 외곽선 색으로, 그렇지 않으면 채움색으로 칠한다. 최댓값이 같으면 앞선 구간을 고른다. 이 경로에서는 `gap_px`나 양수인 `width_ratio`로 틈을 만들지 않는다. `width_ratio = 0`인 구간은 여기서도 그리지 않는다.

`border_width = 0`이면 외곽선을 숨기며, 양수이면 지정한 두께와 `border_color`를 적용한다. `bar_style_overrides`에는 `index`로 특정 구간을 골라 `fill_color`, `border_color`, `border_width`, `gap_px`, `width_ratio` 중 바꿀 값만 넣는다. 기준선과 방향은 시리즈 전체에 적용된다. 그리기, 데이터 피킹, 선택 테두리는 모두 같은 최종 막대 경계를 사용한다. 경계와 값 컬럼은 구간마다 한 행이라 상주 컬럼을 쓰며, 스트리밍 원본은 `RuleKind::StreamedHistogram`으로 거부한다(#284).

<a id="행렬-필드와-등고선"></a>

#### 행렬 필드와 등고선

행렬 기반 세 형식은 등록된 컬럼 ID를 격자 순서대로 나열한 `MatrixRef { columns, orientation, grid_layout }`로 격자를 지정한다. `Heatmap`은 비상주(스트리밍) 컬럼도 쓸 수 있으며, 이때는 등록된 원본을 구간별로 나누어 다시 읽는다.
`grid_layout`은 좌표가 셀 경계(`Edges`, n+1개)인지, 중심(`Centers`, n개)인지, 육각 격자의 중심(`Hexagonal`, n개)인지 명시하며 배열 길이로 추측하지 않는다. 선언과 데이터의 크기가 다르면 공통으로 사용할 수 있는 범위까지만 그리고 잘림 여부를 알린다.

`ChannelImage`([#662](https://github.com/shim9610/figgy/issues/662))는 다채널 현미경 이미지다. 채널마다 회색조 행렬(`ImageChannel::matrix`, 시리즈의 격자를 공유)을 자기 색으로 보여 주고 더한다. 픽셀마다 보이는 채널이 `color · clamp((v − window[0]) / (window[1] − window[0]), 0, 1)^gamma`를 더하고 합은 1에서 자른다. 유한하지 않은 값은 아무것도 더하지 않고, 보이는 채널 어느 것에도 값이 없는 픽셀은 그리지 않고 피킹도 하지 않는다. `gamma` 기본값은 1, `visible` 기본값은 `true`이며, `name`은 범례 이름이다. 이미지 자체에는 범례 기호가 없고 호스트가 채널 색 견본으로 채널마다 항목을 쓴다. 채널 개수 제한은 없다(규칙 10). 색·창·감마·보이기를 바꾸면 채널당 32바이트인 채널 표만 다시 쓰고 행렬은 복사하지 않는다. 피킹한 셀의 `selectionDetails()`는 숨긴 채널을 포함해 모든 채널의 값을 `channels`로 보고한다. 채널이 없거나(`ImageNoChannels`), 격자가 다르거나(`ImageChannelColumns`, `ImageChannelLattice`), 창(`ImageChannelWindow`)이나 감마(`ImageChannelGamma`)가 잘못됐거나, 3D·극좌표 차트이거나, 스트리밍 소스(`StreamedImage`)이면 거부한다.

`FieldSeries::projection`의 기본값은 `Grid`다. `Diagonal`([#663](https://github.com/shim9610/figgy/issues/663))은 x·y 좌표가 같은 축의 위치인 행렬(Hi-C 접촉 지도처럼 염색체 구간의 bin)의 위쪽 삼각형을 45° 돌려 그린다. 셀 `(i, j)`는 중심이 `((x_i + y_j) / 2, y_j − x_i)`인 마름모가 되고, x축은 위치, y축은 두 위치 사이의 거리다. 거리가 음수인 아래쪽 절반은 그리지 않는다. 호스트는 행렬을 그대로 올리고, 렌더러가 픽셀마다 원래 셀을 거꾸로 찾으므로 다시 표본화하거나 복사하지 않는다. 채우기·피킹·선택 외곽선·`step_selection`이 같은 셀을 읽고, 피킹은 행렬 인덱스를 보고한다. 자동 맞춤은 x를 `(x_min + y_min) / 2`부터 `(x_max + y_max) / 2`까지, y를 0부터 `y_max − x_min`까지로 잡는다. `Heatmap`에서만 쓰며, 등고선(`DiagonalContours`), 육각 격자(`DiagonalHexagonalGrid`), 로그·끊긴·범주 축(`DiagonalAxes`), 3D·극좌표 차트(`DiagonalChart`), 스트리밍 소스(`StreamedDiagonal`)는 거부한다. JSON에서는 `Heatmap`의 `"projection": "Diagonal"`이며 `Grid`이면 생략한다.

<!-- contour-contract: scope=config-ko max-levels=1024 -->
`ContourConfig.levels`에는 데이터 단위의 등고선 값을 명시적으로 나열한다. 렌더링 중 임의로 레벨을 만들지 않는다. `per_level_color: None`이면 모든 선에 `line.line_color`를 적용하며 색상표에서 색을 자동으로 고르지 않는다. 레벨 수는 `0..=1024`개다. 1025개 이상이면 오류를 반환하며 일부를 잘라서 그리지 않는다.

한 셀을 지나는 레벨은 1024개 모두라도 선언 순서대로 그 셀에 그린다. 선은 이중선형 보간한 면의 등값선이므로 띠 경계와 그 위의 선이 일치한다. 선을 그리는 거리는 셀마다 면의 기울기 방향으로 재며, 여러 셀에 걸친 등고선 전체까지의 최단거리가 아니다.

유한하지 않은 레벨은 실제 업로드된 f32 값을 기준으로 처리한다. 등고선에서는 NaN과 양·음의 무한대를 모두 제외한다. `FillMode::Bands`의 분자는 음의 무한대 개수와 Z값 이하인 유한 레벨 개수를 더하고, 분모에는 선언한 전체 레벨 수를 사용한다.
`t=(negative_infinity_count + finite_le_z + 0.5)/(declared_level_count + 1)`이므로 NaN과 양의 무한대는 분모에만 영향을 준다.

`ContourLabelConfig.anchors`는 라벨 위치를 직접 지정할 때 사용한다. 기본값인 빈 목록이면 라벨을 자동으로 배치한다. 데이터 영역에 `spacing_px` 간격으로 후보를 두고 각 후보를 해당 등고선 위로 투영한다. 투영된 후보는 도착한 셀 안에서 레벨을 실제로 가로지를 때만 남는다. 셀 꼭짓점 값의 범위가 레벨을 포함해야 하며, 이는 선을 그리는 조건과 같다. 따라서 레벨에 가깝기만 한 얕은 극값에는 라벨을 붙이지 않는다. 일반 선택에서는 이 간격을 목표로 후보를 남기지만, 레벨이 누락되지 않도록 추가로 고르는 후보는 더 가까울 수 있다.

`spacing_px`는 라벨을 숨겼거나 앵커를 직접 지정했더라도 항상 유한한 양수여야 한다. 자동 배치와 직접 지정 모두 최대 1024개를 사용한다. 직접 지정한 목록이 `MAX_CONTOUR_LABEL_ANCHORS`(1024)보다 길면 잘라 내지 않고 `InvalidSeriesConfig`로 거부한다. 직접 지정한 목록에서는 잘못된 `level_index`를 제외하고 나머지를 입력 순서대로 사용한다. 이 결과가 비면 자동 배치하고, 하나라도 남으면 해당 목록으로 자동 배치를 대신한다.

출력 배율은 자동 배치 간격에만 곱하며, 그 곱도 유한한 양수여야 한다. 라벨 아틀라스는 어댑터의 텍스처 크기 한도 안에 들어야 한다. 간격 오류, 곱셈 오버플로, 아틀라스 크기 초과는 렌더러를 바꾸지 않고 실패하므로 기존 차트를 계속 그린다. 앵커는 데이터 좌표와 데이터 공간의 접선으로 저장하므로 확대·이동 시 화면 좌표로 다시 투영할 수 있다.

라벨 글자색은 선 색이나 `per_level_color`와 별도로 `ContourLabelConfig.color`에서 정한다. 소수 표시는 아래쪽 X축이 아니라 등고선 레벨 간격을 기준으로 하며, 간격을 구할 수 없으면 색상 막대의 간격을 사용한다. `significant_digits`를 적용하되 인접 레벨이 같은 문자열로 표시되지 않도록 조절한다. 라벨 사각형 안에는 등고선을 그리지 않으며, `bg_color`가 없어도 `bg_padding_px`만큼 선을 더 비운다. `bg_color` 상자는 어떤 각도로 회전해도 안의 글자처럼 가장자리가 부드럽다. `ContourLabelConfig::default()`는 검은 글자 뒤에 반투명한 흰 판(`bg_color`, 불투명도 0.75, #357)을 깔아 색상 지도의 어두운 끝에서도 읽히게 한다. `bg_color`가 없는 문서는 `None`으로 읽는다. 테마는 `FieldTheme::contour_label_background`로 이 판을 쓰고, 채우기가 없는 필드나 메시에는 테마가 정한 `FieldTheme::unfilled_contour_color`와 `unfilled_contour_label_color`를 쓴다.

<a id="삼각-메시"></a>

#### 삼각 메시

`DataRenderType::TriMesh(TriMeshSeries { triangles, values, fill, contour, surface })`([#210](https://github.com/shim9610/figgy/issues/210))는 호스트가 준 삼각형 위에 필드를 그린다. 유한요소·유한체적 해석기의 메시나, 호스트가 삼각분할한 흩어진 측정점이 대상이다.

- `x_column` / `y_column`은 꼭짓점 좌표로, 한 행이 꼭짓점 하나다. 3D 차트에서는 `z_column`이 `right_y`의 꼭짓점 높이다.
- `triangles`는 삼각형 인덱스 열(`Renderer::upsert_triangles`)의 ID다. 삼각형마다 꼭짓점 행 번호 세 개를 삼각형 순서대로 담는다.
- `values: MeshValues { column, at }`은 값 열과 값의 위치를 정한다. `MeshValueLocation::Vertices`는 꼭짓점마다, `Faces`는 삼각형마다 값이 하나다. 길이로 추측하지 않는다.
- `fill`, `contour`, `surface`는 필드의 `FieldFillConfig`, `ContourConfig`, `SurfaceStyle`을 그대로 쓰며 `Config.colorbar`로 색을 정한다.

등록할 때 `TriMeshSeries::validate`와 `Config::validate_tri_mesh_series`가 다음을 확인한다.

- 삼각형 열, 값 열, x·y 열의 ID가 있어야 한다.
- 채우기, 등고선 또는 둘 다를 그리며, 표면 모양은 채우기가 있을 때만 쓴다.
- 꼭짓점 값은 `Interpolated`(삼각형 안에서 선형 보간), 삼각형 값은 `Flat`으로 칠한다. 다른 방식으로 칠하려면 호스트가 다른 위치의 값(삼각형마다 평균, 또는 꼭짓점 값)을 계산해 올린다.
- 등고선에는 꼭짓점 값이 필요하다. 삼각형마다 일정한 필드에는 등값선이 아니라 셀 경계만 있기 때문이다. 등고선 라벨은 지원하지 않는다.
- 표면 모양에는 `color_matrix`를 쓰지 않는다. 메시의 색은 값 열이 정한다.
- 극좌표, 삼원, 평행 좌표 차트에는 그리지 않는다. 3D 차트에서는 `z_column`이 있어야 하고 채우기가 띠(`Bands`)가 아닌 연속이어야 한다.

선택된 삼각형은 `PickedDataRef::MeshTriangle { source_id, series_id, triangle_index }`(serde 태그 `mesh_triangle`)다. `step_selection`은 `dx`로 같은 시리즈의 삼각형 사이를, `dy`로 메시 시리즈 사이를 시리즈 순서대로 옮긴다. 등고선 레벨은 옮기지 않는다.

피킹. 타입 데이터 피킹은 `PickedData::MeshTriangle`로 삼각형과 커서에 가장 가까운 꼭짓점(`vertex_index`)을 답한다. `vertex_index`는 마우스를 올렸을 때의 답일 뿐 선택에는 저장하지 않는다. 삼각형 안에서는 거리 0으로, 바깥에서는 출력 픽셀 1개 이내에서만, 그리고 채우기가 실제로 칠한 곳에서만 답한다. 삼각형이 겹치면 나중 삼각형이 답한다. 피킹 거리 안의 등고선이 먼저 답하며, `PickedData::ContourLevel`의 `x_index`가 그 삼각형이다. 선택 강조는 삼각형 안쪽 가장자리에 `outline_width_px` 두께의 외곽선을 그리거나, 선택된 레벨을 `contour_width_extra_px`만큼 굵게 다시 그린다. 피킹은 모든 삼각형을 검사하며, lavapipe에서 삼각형 백만 개를 약 50ms에 피킹한다.

그리기. 삼각형마다 꼭짓점 세 개를 축(로그·확률·끊김 축 포함)을 거쳐 배치하며, 가장 짧은 꼭짓점 열을 넘는 꼭짓점을 가리키거나 축이 배치할 수 없는 꼭짓점이 있는 삼각형은 그리지 않는다. 꼭짓점 값은 화면 공간에서 무게중심 좌표로 섞는다. 그래서 로그 축에서는 히트맵 보간처럼 축 `t` 공간에서 섞인다. 유한하지 않은 꼭짓점 값이 있으면 그 삼각형을 `nan_color`로 칠한다. `Bands`는 값이 닿은 레벨의 띠 색으로 칠한다. 등고선은 삼각형마다 선형 보간 함수의 등값선이며, 레벨은 히트맵과 같은 방식으로 고른다. 기울기가 0인 평탄한 삼각형에는 선을 그리지 않는다. 자동 범위 맞춤은 등록된 모든 꼭짓점의 좌표를 포함한다. 등록할 때 꼭짓점 수(`x_column`, `y_column`, 꼭짓점 값이면 값 열 중 가장 짧은 길이)를 넘는 인덱스, 삼각형 수보다 짧은 삼각형 값 열, 상주 삼각형 인덱스 열이 아닌 ID, 색상 막대가 없는 경우를 거부한다. 나중에 열이 짧아지면 남은 만큼 그리고 `series_draw_info`가 `truncated`로 알린다. 스트리밍 표시는 이 종류를 거부한다. 삼각형 수에는 상한이 없다. lavapipe에서 삼각형 백만 개의 1x 내보내기에 약 0.9초가 걸린다.

3D 차트(`view_3d`)에서는 메시를 삼각형 위의 표면(trisurf, [SURFACE.md](SURFACE.md))으로 그린다. 시리즈는 `z_column`에 높이 열을 적고, 꼭짓점마다 x·y·높이를 카메라로 투영해 놓으며, 채우기는 값으로 삼각형을 칠하고, `surface`가 겉모습을 정한다(조명 재질은 삼각형 자체의 법선으로 음영을 넣는다). 등고선은 상자 바닥에 그린다. 피킹은 픽셀이 보여 주는 삼각형과 그 가장 가까운 꼭짓점을 답하고, 선택된 삼각형은 표면 위에 외곽선과 밝아진 색으로 강조되며, z 범위 맞춤은 높이 열을 덮는다. 높이 열을 넘는 꼭짓점을 가리키는 삼각형은 등록 때 거부하고, 나중에 열이 짧아지면 그리지 않는다.

<a id="그리기-정보-범위-맞춤과-시리즈-스타일"></a>

#### 그리기 정보, 범위 맞춤과 시리즈 스타일

`chart(chart).series_draw_info(series_id) -> Result<SeriesDrawInfo>`는 실제로 그린 데이터의 수를 알려 준다. 차트가 없으면 `UnknownChart`, 해당 id의 시리즈가 없으면 `InvalidSeriesConfig` 오류를 돌려준다. `drawn_count`, 행렬의 `cols` / `rows`, 잘림 여부인 `truncated`를 확인할 수 있다. 컬럼 길이가 다르면 공통 범위까지만 그리고 그 결과를 보고한다. 예를 들어 경계가 11개이고 빈도 값이 9개이면 막대 9개를 그린다. 선·산점도에서 X와 Y의 길이 중 작은 쪽까지만 그리는 경우도 이 API로 확인할 수 있다.

히스토그램과 행렬 기반 세 형식은 점 피커(`ChartMut::pick`, 웹 `pickPoint`)가 아니라 `ChartMut::pick_data`(웹 `pickData`)로 피킹한다. 점 피커는 선·산점도·점 벡터 시리즈를 다룬다. 히스토그램은 경계와 값으로 범위를 맞춘다. 등고선과 보간 채움은 표본의 양 끝(`Edges`에서는 이웃한 경계의 중점)에, 셀 단위 채움은 셀 경계에 맞춘다.

**`Renderer::create_style_for_series(cfg)`**는 시리즈 설정에서 색·두께·모양을 읽어 화면용 `ChartStyle`을 만든다. 스타일이 남은 렌더러 GPU 예산을 넘으면 할당하기 전에 오류를 돌려준다. 준비된 프레임이 스타일을 쓰는 동안에는 그 메모리도 예산에 계속 포함된다. 출력용 `create_style_for_series(cfg, scale)`도 같은 검사를 거치며 픽셀 크기에만 배율을 적용한다.

**한 방향의 오차 막대만 그릴 때**(`ScatterErrorbarX` / `ScatterErrorbarY` 형식, `x`나 `y` 하나만 지정한 `ErrorBars`)는 그 방향만 그리며, 호스트는 다른 방향의 오차 컬럼을 준비하지 않아도 된다. 오차값 0은 방향이 없다는 뜻이 아니라 길이가 0인 유효한 오차 막대다. `Symmetric`은 같은 오차 컬럼을 양쪽에 사용한다.

### `Config::scaled(scale)` / `Config::scale_in_place(s)`
폰트·선·여백 등 픽셀 단위 크기에 배율을 적용한다. `min/max/major_spacing`, 축 스케일 종류와 색은 바꾸지 않는다. 해상도와 관계없이 같은 모양으로 고해상도 이미지를 출력할 때 사용한다.

### 기본값 빌더(`renderer::default::default_config()`)
- `bottom_x` / `left_y`: 축선·눈금·라벨·제목을 켠다. 제목 텍스트는 비어 있다.
- `top_x` / `right_y`: 축선·눈금만 켜고 라벨·제목은 숨긴다. `top_x.out_margin = 8`로 좁은 여백을 두고, `right_y.out_margin = 32`로 아래 축 마지막 눈금 라벨이 데이터 영역 밖으로 나오는 절반이 들어갈 자리를 둔다.
- `chart_title`: 표시를 켜고 `top_margin = 32`로 설정한다. 텍스트는 비어 있다.
- `grid`: 옅은 회색 주 격자선만 켠다.
- `legend`: 숨긴다(오른쪽 위 모서리, 내부 여백 8px).
- 축 범위: 0..1 자리표시 값이며 `major_spacing = 0.2`, `minor_count = 4`, 안쪽 눈금이다.
  `Chart::set_x_range` / `set_y_range` 또는 `auto_fit_*`로 바꾼다.
- `chart_area`: (0, 0)에 놓인 1000 × 800. 호스트 viewport에 맞게 크기를 바꾼다.
- `colorbar`: `None`. 필드 시리즈, 점 색 매핑, 벡터 색 매핑에는 색상 막대가 필요하다.
  `renderer::default::default_colorbar_options()`는 오른쪽에 놓인 Viridis 막대(두께 18px, 간격 8px,
  `length_frac = 0.75`, 가운데 정렬)와 0..1 자리표시 Z 범위를 돌려준다.
- `draw_style`은 `Precise`, 좌표계는 `Coordinates::Cartesian`이고 `picked_data`는 `None`이다. 오버레이,
  서브플롯, 주석은 없다.

빈 텍스트는 `Chart::with_title / with_x_title / with_y_title / with_legend_entry`로 채울 수 있다.

---

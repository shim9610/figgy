# Map tiles: the FGM format

figgy draws maps from a tile pyramid whose tiles are GPU-ready byte
payloads called FGM ([#699](https://github.com/shim9610/figgy/issues/699)).
The same bytes are what a tile holds on disk, in memory and in the
renderer's GPU tile arena: loading a tile is one copy, with no parsing,
triangulation or decoding.

- `figgy-model` (feature `map`) defines the format: tile addresses, the Web
  Mercator projection, the FGM writer and the reader
  (`model::map`). It is the single source of truth for the layout below.
- `figgy-geo` imports standard files (GeoJSON, Shapefile, FlatGeobuf,
  Mapbox Vector Tiles, GeoParquet) and writes the pyramid as a PMTiles v3 archive.
- The renderer's map pipeline (feature `map`) reads FGM payloads that the
  host lends it through `MapSource`; see "Renderer" below.

## Pyramid and projection

Tiles follow the usual web map pyramid: level `z` has `2^z × 2^z` tiles,
`x` grows east and `y` grows south. Positions are in Web Mercator
(EPSG:3857) world units, `[0, 1] × [0, 1]` for the whole square, which ends
at latitude ±85.0511°. Tile `(z, x, y)` covers `[x, x + 1] / 2^z` by
`[y, y + 1] / 2^z`. Levels run from 0 to 31, the range of PMTiles v3 tile
ids.

## Container

The archive is a standard [PMTiles v3](https://github.com/protomaps/PMTiles/blob/main/spec/v3/spec.md)
file: tile type `0x00` (unknown), tile compression `0x01` (none), so a tile
read from it is an FGM payload as is. PMTiles only supplies the directory
(which tile is at which byte range); a host reads it from a local file or by
HTTP range requests, where `Content-Encoding` (gzip, brotli) is decoded by
the browser. Identical tiles are stored once.

The archive's JSON metadata holds the layer table:

```json
{
  "figgy_map": {
    "format": "FGM",
    "version": 1,
    "buffer": 2048,
    "tile_px": 512,
    "layers": [
      {
        "id": 0,
        "name": "countries",
        "features": 258,
        "attributes": [
          { "name": "POP_EST", "type": "number", "values": [ 38041754, 2854191, null ] },
          { "name": "CONTINENT", "type": "category", "categories": [ "Asia", "Europe" ], "values": [ 0, 1, null ] }
        ]
      }
    ]
  }
}
```

A section's `layer` field indexes `layers`. Features are numbered from 0 in
input order per layer; that id is what tiles carry. Attributes are stored
once per feature here, never in tiles: a feature crossing many tiles and
levels does not repeat them. `values` has one entry per feature, `null`
when the feature lacks the attribute; a category's value indexes its
`categories`. The type of an attribute is fixed by the first value read:
numbers and booleans make a `number` column (stored as `f32` by consumers),
strings a `category` column.

## Tile payload

Little endian. Every stream starts on a 16-byte boundary and the payload's
length is a multiple of 16.

### Header (32 bytes)

| Offset | Type | Field |
| --- | --- | --- |
| 0 | `[u8; 4]` | Magic `FGMT` |
| 4 | `u16` | Version, `1` |
| 6 | `u16` | Flags, `0` |
| 8 | `u32` | Section count |
| 12 | `u32` | Payload length in bytes |
| 16 | `u32` | Buffer, in 1/65536 of the tile width |
| 20 | `u32` | Text offset: where the string tables begin, 0 when there are none |
| 24 | 8 bytes | Reserved, zero |

### Section table (64 bytes per section, from offset 32)

| Offset | Type | Field |
| --- | --- | --- |
| 0 | `u32` | Layer (index into the layer table) |
| 4 | `u8` | Kind: 1 fill, 2 line, 3 point, 4 label |
| 5 | `u8` | Index width: 0 (none), 2 or 4 bytes |
| 6 | `u8` | Item width: 0 (implicit), 2 or 4 bytes |
| 7 | `u8` | Reserved, zero |
| 8 | `u32` | Vertex count `n` |
| 12 | `u32` | Index count `i` |
| 16 | `u32` | Item count `p` |
| 20 | `u32` | Reserved, zero |
| 24 | `u32` | Offset of vertices: `n × u32` |
| 28 | `u32` | Offset of indices: `i ×` index width |
| 32 | `u32` | Offset of vertex items: `n ×` item width |
| 36 | `u32` | Offset of item starts: `(p + 1) × u32` |
| 40 | `u32` | Offset of item features: `p × u32` |
| 44 | `u32` | The kind's own stream. Fill: offset of edge flags, `ceil(n / 32) × u32`, or 0 for none. Label: offset of label parameters, `p × 12` bytes. Line and point: zero |
| 48 | `u32` | Label: offset of the string table; zero otherwise |
| 52 | `u32` | Label: string count `s`; zero otherwise |
| 56 | 8 bytes | Reserved, zero |

Offsets are from the start of the payload. An empty stream has offset 0.

### Streams

- **Vertices.** One `u32` per vertex: `x` in bits 0–15, `y` in bits 16–31.
  Both are quantized over the tile widened by its buffer on every side:
  `t = q / 65535 × (1 + 2b) − b` with `b = buffer / 65536`, where `t` is 0 at
  the tile's west (north) edge and 1 at its east (south) edge. With the
  default buffer of 2048 (1/32 of the tile), the grid step on the ground is
  about 611 m at level 0, 0.6 m at level 10 and 3.7 cm at level 14.
- **Items.** An item is one drawable piece of a feature: one ring of a
  fill, one polyline run, or one point. Item starts
  give each item's first vertex and end with the vertex count; an item's
  vertices are contiguous. Item features give each item's layer-wide
  feature id. Vertex items give each vertex's item, so a shader finds a
  vertex's feature in two reads.
- **Indices** (fills only). Triangles over the section's vertices, three
  per triangle, counter-clockwise or clockwise as the triangulation gave
  them.
- **Edge flags** (fills only, optional). Bit `k % 32` of word `k / 32` is
  set when the ring edge from vertex `k` to the next vertex of its ring
  (from the ring's last vertex to its first) was made by a clip: the
  outline does not stroke it. Without the stream every edge is stroked, so
  a payload written before the stream existed draws as it did.
- **Label parameters** (labels only, #699 phase 5). 12 bytes per label:
  priority `u16` (lower places first), placement `u8` (1 beside a point,
  2 centred on an area, 3 along a line), a zero byte, angle `u16` (lines:
  the line's direction in 1/65536 of a turn, clockwise from east), straight
  run `u16` (lines: how far the line stays within 15° of that direction,
  centred on the anchor, in pixels of the tile's level, saturating) and
  text `u32` (an index into the section's string table).
- **String table** (labels only). `(s + 1) × u32` byte offsets, the first
  0, then the UTF-8 bytes they delimit. A text appears once per tile's
  section however many labels use it. String tables are the payload's last
  streams, from the header's text offset: everything the GPU reads lies
  before it, and the renderer copies only `TileView::gpu_len` bytes, so no
  text reaches GPU memory.

Widths follow the counts, so no count is capped: indices are 2 bytes when
the section has at most 65 536 vertices, else 4; vertex items are 2 bytes
when it has at most 65 536 items, else 4. Points have item width 0: vertex
`k` is item `k`.

| Kind | Indices | Item | Other rules |
| --- | --- | --- | --- |
| Fill | triangles, a multiple of 3 | one ring | every item has at least three vertices, in ring order, closing from the last to the first; a polygon's rings are consecutive items of its feature and its triangles index across them |
| Line | none | one polyline run | every item has at least two vertices; consecutive vertices of an item form segments |
| Point | none | one point | item width 0, item count = vertex count |
| Label | none | one label | as a point: the vertex is the label's anchor; one parameter entry per item |

A tile holds at most one section of each kind per layer, in layer order,
fill before line before point before label.

### Reading

`TileView::parse` checks the header, the section table and that every
stream lies inside the payload and is aligned: its cost grows with the
section count only, so loading a tile stays a copy. `TileView::validate`
also scans the streams (indices below the vertex count, items covering the
vertices in order, line items at least two vertices long); the importer and
the tests run it. The GPU bounds-checks its reads, so a malformed payload
that passes `parse` can only draw wrongly inside the tile arena.

## Import

`figgy-geo` builds the pyramid depth first from level 0:

1. **Read and project.** Every coordinate goes to world units in `f64`.
   GeoJSON is longitude and latitude (RFC 7946); a Shapefile's `.prj` and a
   FlatGeobuf header choose between WGS 84 and Web Mercator, as does a
   GeoParquet column's PROJJSON (absent means OGC:CRS84), and any other
   system is refused by name; MVT tiles are placed by their tile address.
2. **Importance.** Each path vertex gets the squared distance at which
   Douglas–Peucker would drop it (ends and clip points are always kept).
3. **Clip.** Each tile's geometry is clipped from its parent's, widened by
   the buffer (Sutherland–Hodgman for rings, Liang–Barsky for lines). The
   ring clip marks the edge it adds along its boundary, from where a ring
   leaves to where it comes back, and a deeper clip keeps the mark; the
   marks become the fill's edge flags. An edge that merely lies on a tile
   border keeps its stroke. MVT input comes cut at its tiles: each ring and
   line is clipped to its own tile when it is read, which drops the MVT
   buffer (the neighbour tile's own geometry), and the ring edges that cut
   makes or that already lie on the MVT tile's border are marked.
4. **Simplify.** Below the deepest level, a tile keeps the vertices whose
   importance exceeds half a pixel squared (of a 512-pixel tile), drops
   rings under a quarter of a square pixel and lines shorter than half a
   pixel, and keeps one point per pixel. The deepest level keeps every
   vertex.
5. **Quantize and triangulate.** Vertices are quantized; repeated ones are
   merged; polygons with their holes are triangulated with earcut.
6. **Labels** (layers named in `ImportOptions::labels`). A feature's text
   is its first present attribute of the list (`NAME_KO`, then `NAME`).
   Anchors: a point feature's first point; an area's `LABEL_X`/`LABEL_Y`
   (longitude, latitude) when the layer has both, otherwise the pole of
   inaccessibility of its largest outer ring (polylabel); along a line,
   candidates every 256 px at the deepest level, candidate `k` appearing
   from the level whose doubled spacing still divides its position, so a
   level's candidates are a subset of the next's. An anchor is written into
   the one tile whose own rectangle (half-open, not the buffer) holds it.
   Priority is the rank of `LabelOptions::priority` (missing values last),
   else larger areas and longer lines first. Below the deepest level a tile
   keeps one anchor per 64 × 64 px cell, the parent tile's kept anchors
   first, then by priority, feature and anchor: a label kept at one level is
   kept at every deeper one.
7. **Write.** Each layer's fills, lines, points and labels become sections;
   an empty tile is not written and its subtree is skipped.

The deepest level is chosen from the data unless given: about four pixels
per median path segment (at most level 20), and for points the first level
at which no two distinct points share a pixel (at most level 16).

Measured on Natural Earth 1:10m (release build, one thread):

| Input | GeoJSON | Levels | Tiles | Vertices written | Archive | Archive, gzip | Time |
| --- | --- | --- | --- | --- | --- | --- | --- |
| admin 0 countries | 13.3 MB | 0–7 | 11 370 | 1.60 M (1.51 M triangles) | 19.5 MB | 11.2 MB | 0.67 s |
| roads | 50.5 MB | 0–7 | 3 710 | 2.34 M | 18.7 MB | 11.4 MB | 1.2 s |
| populated places | 4.9 MB | 0–5 | 551 | 47 k | 1.06 MB | 0.67 MB | 0.15 s |

With labels (`NAME_KO` then `NAME`; priority `LABELRANK`, `SCALERANK`,
`scalerank`), tile payloads grow as follows; the text is outside what the
GPU copies:

| Input | Labels written (all levels) | Text bytes | Payloads | Archive |
| --- | --- | --- | --- | --- |
| admin 0 countries | 1 408 | 33 KB | +134 KB (+0.7 %) | +146 KB (+0.7 %) |
| roads | 1 750 | 16 KB | +123 KB (+0.7 %) | +123 KB (+0.7 %) |
| populated places | 10 971 | 182 KB | +496 KB (+79 %) | +496 KB (+16 %) |

A label costs about 24 bytes besides its text (anchor, item start,
feature, parameters). The places archive is mostly points, so its labels
weigh the most there.

The archive holds every level and the triangles ready to draw, so it is
larger than a decoded-at-load format such as MVT; what it saves is the work
and the memory at load. A fill vertex costs about 12 bytes (4 for the
vertex, 2 for its item, about 6 for triangle indices), a line or point
vertex 6.

## Renderer

The renderer's `map` feature draws a pyramid on its own pipelines. A map
chart is registered with `Renderer::register_map_chart` and reached only
through its `MapChartId`; no general chart call takes it.

- **Source.** The host implements `MapSource` (`max_level` and `tile`),
  which answers each tile with `Ready(bytes)`, `Pending` or `Empty`. It is
  lent to `prepare` and to the exports and never retained. `figgy-geo`'s
  `PmTilesSource` serves an uncompressed PMTiles archive held in memory;
  `PmTilesRanges` serves one the host fetches by byte ranges: the frame's
  `pending_tile_ids` name the tiles to fetch, `request` names each range
  (a leaf directory, then the payload), and a payload handed in is held
  once and lent without a copy until `release`.
- **Levels.** A view draws level `min(floor(zoom), max_level, 30)`; deeper
  views overzoom the deepest level. A `Pending` tile draws its nearest
  ready ancestor, clipped to the tile's rectangle; `Empty` draws nothing.
  Worlds repeat east and west.
- **Arena.** A Ready payload is copied once, unchanged, into one storage
  buffer shared by every map chart of the renderer (first-fit regions,
  16-byte aligned). The CPU keeps the resident-tile table only. When full,
  the least recently used tiles that no live frame holds are evicted; then
  the arena doubles with a GPU copy, up to the device's storage binding
  and buffer limits. Its bytes are reported as `map tiles` GPU memory.
  A resident tile is known by its chart and id, or, for charts registered
  on one archive (`register_map_archive`, `register_map_chart_on`), by the
  archive and id: those charts draw one copy of each tile they share.
  When it copies a payload in, the arena also keeps the payload's section
  table (each section's counts and stream offsets, a few dozen bytes per
  section, no geometry). A resident tile draws from that table without
  asking the source again, so the host decides how long it keeps the
  bytes: a source that has dropped a resident tile may answer `Pending`.
  A tile evicted later is asked for again; a source without it answers
  `Pending`, the frame lists it in `pending_tile_ids` and draws its
  ancestor until the host fetches it again.
- **Draws.** Vertices are pulled from the arena in the shader. Each draw
  has a 64-byte record (tile origin and size in pixels relative to the
  view, buffer, the section's stream words and widths read from its table
  entry, its vertex count, style, clip rectangle), so the shader reads no
  section table; a frame's draw list is sized by the tiles and sections in
  view. Fills are triangles, lines are one capsule quad per segment,
  points are circles. Style colours are premultiplied, in the target's
  encoding, once per frame on the CPU.
- **Pipelines.** Four per sample count: fill (with the background),
  opaque line, translucent line (with the join test below) and point.
  Each entry's outputs carry only what its fragment stage reads.
- **Outlines.** A layer's line style also strokes its fills' outlines,
  drawn from the fill's own vertices: a fill item is one ring, and its last
  vertex closes to its first. Edges a clip made carry an edge flag and
  draw nothing: they are no neighbour to the join test either. A fill's
  outline record carries the edge flags' word where a fill draw has its
  indices, and a skipped edge's quad goes to the edge's own start with no
  area (off the frame, a CPU rasterizer clips its vertices' whole batch).
- **Joins.** Two consecutive segments of a translucent line (or ring) share
  the pixels around their join: the fragment stage gives each one to the
  nearer segment (a tie to the earlier one), so a join blends once. An
  opaque line draws on its own pipeline without the test; its join
  fringe blends twice. Positions go
  from `f64` to `f32` relative to the view centre.
- **Clip.** A tile draws inside its own rectangle only, so buffered
  geometry draws once at a seam at every sample count. Its rectangle has
  whole-pixel edges, shared with its neighbours, and is the draw's
  scissor. A multisampled target also tests each pixel in the fragment
  stage (the `_clipped` entries), since some implementations apply the
  scissor per sample; a single-sampled target needs only the scissor.
- **Exports.** PNG and RGBA exports draw the tiles at 4x MSAA and
  resolve, then draw the decorations and the annotation layer over the
  resolved image in a single-sample pass. `MapChartMut::begin_export_rgba`
  does the same in two halves (#722): it draws and submits the export with
  the source lent to that call only, and returns an `ExportStep` whose
  `ExportTicket` reads the image back without borrowing the renderer.
- **On a web page.** `FiggyPage` (the web package's `map` feature, #722)
  keeps one `PmTilesRanges` per archive id and registers it with
  `register_map_archive`; its map charts are registered on it, so they
  share the archive's resident tiles. The JS page fetches the ranges the
  frame's pending tiles need, each once. A payload a chart fetched is
  released once its frame made the tile resident, unless the archive keeps
  its tiles (`keepTiles`); see
  [WASM.md](https://github.com/shim9610/figgy/blob/master/crates/renderer/WASM.md#9-map-charts).

### Values by feature (#1041)

A layer style colours its fills, lines or points, or sizes its points, by
one value per layer-wide feature id: `fill_by`, `line_by` and `point_by`
take a `PolygonColor` (`Single`, `Value { column }` or `Category { column,
categories }`, as a polygon series does), and `point_size_map` a
`PointSizeMap`. The column is an ordinary pool column the host adds with
`Renderer::add_column`, value `i` being feature `i`'s (rule 5, G1). External
data (results per district, say) is joined by feature id on the host;
`figgy-geo`'s `columns` feature lends an archive attribute as a
`ColumnSource` without a list in between (`PmTilesSource::attribute_column`,
`PmTilesRanges::attribute_column`: numbers as exact pairs, 8 bytes per
feature; categories as their index, 4 bytes per feature). A host's own
`f32` column takes 4 bytes per feature.

- **Colour by value** reads `MapConfig::colorbar`, the map's one z scale:
  its range, log scale, ramp and `nan_color`. A feature without a value
  (past the column's rows, NaN, or outside a log bar's domain) takes
  `nan_color`. A style coloured by value without a colour bar is refused
  (`MapColorNeedsColorbar`).
- **Colour by category** paints value `i` (rounded) in category `i`'s
  colour; a value outside the table keeps the style's fixed colour, or
  nothing when it has none.
- **Size** maps the value onto a radius as a scatter's size map does; a
  feature without a value draws no point. The highlight and the pick
  widen the mapped radius, and a label marker draws at it; a label is
  placed past the size map's largest radius.
- **The shader** reads the value where the vertex finds its feature id
  (the highlight's path): the pool is bound in place (binding 4), with one
  112-byte record per style followed by the ramp and category colours in
  one buffer (binding 5, so the label draw's vertex stage stays within
  WebGPU's eight storage buffers). Nothing per feature is copied or stored (rule 2, G3). That
  code compiles only into the value pipelines, a variant created by a
  chart's first frame that maps a value; maps without value mappings keep
  the plain pipelines and their compile time.
- **Staleness.** A frame of a document that names a column is drawn again
  when the pool's public, layout or allocation generation moves (any
  upload, removal or move). A name the pool lacks refuses the frame with
  `UnknownColumn`; a streamed column with `StreamedMapColumn` (rule 8, G5).
- **Decorations.** `MapConfig::colorbar` draws inside the data area along
  its side, in a box with its labels and title, with the general chart's
  colour bar code; `MapConfig::size_legend` draws the general chart's size
  legend (#798) for the first visible style with a size map, or the one
  whose name its `series_id` gives. The map's legend and the size legend
  take their corners in the area the colour bar leaves; the size legend
  stands below the legend when both are in the top right corner. Each
  (`colorbar`, `colorbar_title`, `size_legend`, `size_legend_title`) is
  hit, selected and dragged like the legend, its offsets kept in its own
  options; the colour bar's axis and its length do not drag or resize
  apart from the bar.

### Labels

A layer style with `MapLayerStyle::label` (a `MapLabelStyle`: font family
and size, colour, halo colour and width, `hide_unplaced_points`, dragged
`offsets`) draws the labels of its layer's label sections (#699 phase 5).

- **Atlas.** A label's text is read from its tile's string table in the
  payload the source lends, drawn once with the ordinary text stack
  (`draw_plain_text`, per-character font fallback) at 24 px, and stored as
  a signed distance field (4 texels of reach) in one cell of an `R8Unorm`
  atlas 2048 texels wide, shared by the renderer's map charts. One cell
  serves every font size, halo, display scale and export scale. The CPU
  keeps the cell table only (archive, layer, feature, font family to
  cell); the text is never kept. The atlas grows by doubling its height to
  the device's texture limit; when full there, it starts a new generation
  and the tiles in view are baked again. A font registered later also
  starts a new generation. Its bytes are reported as `map labels` GPU
  memory.
- **Slots.** A resident tile with label sections holds, after its payload
  in the tile arena, one `u32` per label: its cell, or none until baked.
  The tile records the generation and the layers' font families its slots
  were baked against; a tile whose slots are stale is baked again from
  the source (a source that has dropped it answers `Pending`, and the
  tile draws without labels until the host hands it in again).
- **Placement**, on the GPU, once per prepared frame: one record per
  label section in view (the 64-byte draw record, its label parameters
  and slots in place of the index streams), then a gather pass measures
  each candidate (anchor, box, straight-run test for line labels, the
  dragged offset by binary search), a bitonic sort orders them (dragged
  labels first, then the style drawn last, then priority, then candidate
  index), and one
  invocation keeps, in that order, each label whose box covers no cell of
  a 4-logical-pixel collision grid that an earlier one took and lies
  inside the data area. The CPU knows only the counts; the kept labels are
  drawn with one indirect draw after every tile draw. A point label sits
  right of its marker; an area label is centred; a line label is centred
  on its anchor along the line, upright, when the line's straight run
  holds the whole text.
- **Markers.** With `hide_unplaced_points` (the default), the layer's
  point pass is skipped and the label pass draws the marker of each kept
  point label, so a point and its label show or hide together; a point
  without a label draws nothing.
- **Interactions.** A kept label is picked as its feature (text cell and
  marker); the pick's `MapPick::label` is set on the text, not on the
  marker. The selected feature's label takes the highlight colour as its
  halo, and exports place the labels again at the export's scale.
- **Drag.** `MapFrame::drag_label(config, feature, dx, dy)` writes the
  label's offset into `MapLabelStyle::offsets` of every style of its layer
  that labels it, kept sorted by feature, within the data area's size each
  way; a label dragged back to its anchor loses its entry, since an entry
  is what marks a label as dragged. A label is not in the decorations' `HitMap` (its box exists only on
  the GPU), so a host finds it with a pick, and there is no snapping. A
  dragged label places before every other label, and its text is moved
  back inside the data area at the edge it crosses; its marker stays on
  its point.
- **Pipelines.** Created by the first frame that places labels (a map
  without labels creates none): the label draw per sample count and its
  pick, and three compute pipelines (gather, sort, place).
- **Cost.** Per prepared frame, sized by the labels in view: 64 bytes per
  candidate (plus 64 for a kept one and 16 for its sort key), the
  collision grid (one bit per 4 × 4 logical pixels), and the sort's
  log²(n)/2 dispatches. The bake grows with the labels of the tiles that
  become resident.

### Interactions

- **Picks.** `MapFrame::pick(position)` draws every pickable call into a
  1x1 `Rgba32Uint` target placed under the position, with the draw's own
  geometry: lines and points reach 3 logical px further, fills take their
  triangles. The last draw wins, so the feature on top is picked. It
  answers a `MapPick` (the `MapFeature`, archive layer and feature id,
  and whether the point is on its label's text: the target's third word)
  or nothing; the
  background is not pickable. Each section carries its items' feature ids
  (the `item features` stream), so no CPU lookup is involved.
- **Selection.** `MapConfig::selected` names one feature. After every
  layer, the selected feature's lines, fill outlines and points draw again
  in `MapConfig::highlight` (colour and width), with the first visible
  style of its layer. Only the selected feature's vertices are kept; the
  others are moved off screen by the vertex stage. `step_selection` walks
  dense feature ids (wrapping at `MapSource::feature_count` when the source
  knows it) and the visible layers.
- **Decorations.** The title (a band above the map), the legend (a swatch
  and name per visible style, top right of the map) and the scale bar
  (bottom left: the longest 1, 2 or 5 x 10^k metres within 100 px at the
  camera's latitude) are drawn on the CPU into one texture over the
  tiles, with the selected decoration's selection box. They are
  `DecorationId::ChartTitle`, `Legend` and `ScaleBar` (and the colour
  bar and size legend, `ColorBar`, `ColorBarTitle`, `SizeLegend`,
  `SizeLegendTitle`, #1041) in a
  `HitMap<MapConfig>` (`MapFrame::decorations`), with the data area
  (`DecorationId::DataArea`, the map's own rectangle) behind them:
  hit-tested, dragged (with snapping) and, for the data area, resized
  through the common contract. The map draws inside the data area and is
  cut by it. Without a title, legend or scale bar nothing is rasterized
  and the map fills the canvas, as before.
- **Placing a point.** The camera's longitude and latitude sit at the
  centre of the data area, not of the canvas: the data area is the canvas
  below the title band (the whole canvas without a title) unless it was
  moved or resized. The legend and the scale bar lie over the map and take
  no room. At zoom `z`
  the world is `512 × 2^z` logical pixels wide, so a host that places its
  own marks or turns a pointer into a place reads the data area from the
  frame and maps world units around its centre:

  ```rust,ignore
  let id = frame.decoration(&DecorationId::DataArea).unwrap();
  let area = frame.decorations().get(id).unwrap().bounds(&config, &measure).unwrap();
  let (cx, cy) = (area.x + area.width / 2.0, area.y + area.height / 2.0);
  let [ex, ey] = camera.center_world();
  let [wx, wy] = model::map::mercator::lon_lat_to_world(lon, lat);
  let px = [cx as f64 + (wx - ex) * camera.world_px(), cy as f64 + (wy - ey) * camera.world_px()];
  ```

  A map linked to a chart (below) may stretch the y axis by the link's
  ratio; there the linked chart's own axes place the point.
- **Annotation layer.** `MapConfig::annotations` is the shared annotation
  layer, prepared with `MapChartMut::prepare_annotations(&frame)` and
  drawn after the frame. An item anchored by data (`Anchor::Data`) takes
  `x` as longitude and `y` as latitude in degrees; other anchors place it
  by ratio of the data area.

### Linking a map and a chart

`Renderer::link_map(map, chart, layer, owner, aspect)` makes one Cartesian
plot of a chart (its base, an overlay or a subplot, `LayerRef`) and a map
chart show the same place. The plot's x axis is longitude in degrees and
its y axis is `AxisScale::WebMercator`. The two keep their own documents,
pipelines and passes; nothing is shared but the view, and nothing per
point is copied.

- **Owner.** With `LinkOwner::Map` the map's camera sets the plot: its
  data area becomes the map's data area, cut to the rows the world fills,
  and its axis ranges become the longitudes and latitudes at that area's
  edges. With `LinkOwner::Chart` the plot's ranges set the camera, and the
  map's data area becomes the plot's. After that, whichever side was
  edited since the last sync leads; if both were, the owner does.
- **Aspect.** Map pixels are square. With `aspect`, a chart-owned link
  rewrites the plot's y range so its Mercator span matches the x span at
  the area's ratio. Without it, the map is drawn taller or wider to fit
  the plot: one y/x ratio (`MapGlobals.widen.z`) scales tile positions in
  the vertex stage, while strokes and point circles keep their widths.
- **When it syncs.** The link is checked by generation, never by
  comparing documents: the map's revision and the chart's configuration
  revision. A document set through either side's handle (`set_config`,
  `edit_config`, `set_state`) moves the other at once, and every read
  that draws syncs first (prepares, picks, exports, annotations), which
  covers edits made elsewhere. A follower is written only when its view
  changes.
- **Where it draws.** The map's canvas is the size of the chart's
  document, so the two draw at the same place when the host draws the map
  first and the chart over it with a transparent background.
  `MapChartMut::begin_export_rgba_linked` exports that composite: the map
  and every linked chart are drawn and read back on their own, and the
  charts are laid over the map on the CPU (straight alpha, one image
  buffer for the result).
- **Refusals** (`MapLinkError`): a layer the chart does not have, axes
  that are not degrees and Web Mercator, a subplot whose axes follow
  another cell, a plot that already follows a map, a view the map cannot
  show, or a data area the chart's margins cannot place.
  `Renderer::unlink_map` removes a link; removing either chart removes its
  links.

Known limits of this phase: segments that are not consecutive in one item
still blend twice where they overlap (a hairpin, two runs meeting end to
end, the shared border of two polygons); fills are antialiased only by
MSAA; a marker or line wider than the tile buffer (16 px at the tile's
level) is cut at seams.

## Limits

No count is limited: features, vertices, items, sections, layers and tiles
grow until a 32-bit offset inside one payload or memory runs out. The format
names two limits: levels 0 to 31 (PMTiles v3 ids) and a payload under 4 GiB
(32-bit offsets).

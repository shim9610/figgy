# 상호작용 가이드 / Interaction guide

원형 차트는 데이터 모델이 다르지만, 그리기 영역·제목·조각 라벨은
Cartesian 차트와 같은 `HitMap → Selectable → Draggable / Resizable` 계약을 사용한다. 포인터 이벤트 전달과
드래그 중 프레임 요청은 호스트가 담당한다. 클릭 영역이나 라벨 위치를 호스트에서 다시 계산하지 않는다.

The radial chart keeps its values in its own document and takes no
registered columns. Its plot area, title and slice labels use the same
`HitMap → Selectable → Draggable / Resizable` contract as Cartesian charts. The
host forwards pointer events and requests frames while dragging; it never
recomputes hit regions or label positions.

- The radial chart picks its slices where they are drawn, asynchronously:
  `frame.pick([x, y])` submits the pick and returns a
  `RadialPickTicket`, whose `resolve()` (`resolve_blocking()` natively) reads
  the slice back. `frame.decorations().hit_test([x, y])` picks the title,
  the slice labels and the plot area, and returns `DataArea` wherever no other
  decoration is hit, including over data. The radial frame's decorations are
  a `HitMap<RadialChart>` placed from the chart: pass the chart the frame was
  prepared from (`frame.decoration_at(&chart, [x, y])`).
- Test the selected plot area's resize handles first (`hit_resize_handle`),
  then foreground decorations, then data, then `DataArea`. The plot area wins
  over data only while the host is in a plot-area edit mode.
- Every `HitMap::hit_test` (Cartesian, radial, annotation layer) gives the
  click to the element the pointer is visually on where padded hit regions
  overlap ([#272](https://github.com/shim9610/figgy/issues/272)): an element
  whose own, unpadded box holds the point wins over one that reaches it only
  with its selection padding (a point within 1 px of the box, the reach of
  its antialiased edge, counts as on it), among padding-only hits the
  nearest box wins, and ties keep the topmost registration. Backgrounds (the plot area,
  `DataArea`, and a subplot's frame) take no part, so a label's padding
  still grabs the label over the plot. Hit testing, selection and the start
  of a drag share this decision.
- Coordinates and deltas are chart-local logical pixels. Convert the screen
  coordinates of a CSS-scaled canvas to the chart's logical size; never pass
  DPR-scaled framebuffer coordinates.
- Store a decoration selection in `chart.decorations.selected`, pass each
  pointer move's delta to `drag_by` / `resize_by`, then `prepare` a new frame
  before drawing or hit-testing again. A `HitId` is valid only for the frame
  that produced it; keep a `DecorationId` for longer.
- `decorations.data_area` holds an explicit plot rectangle in logical pixels.
  It must fit inside the automatic area and be at least 80×60, and `prepare`
  rejects it when the canvas, fonts or labels no longer leave room.
  `decorations.reset(&DecorationId::DataArea)` restores automatic layout.

## 데이터 선택과 장식 요소 선택

- 원형 차트는 그려진 자리에서 조각을 비동기로 고른다. `frame.pick([x, y])`가 요청을 제출하고
  `RadialPickTicket`을 돌려주며, `resolve()`(네이티브는 `resolve_blocking()`)가 결과를 읽는다.
- `frame.decorations().hit_test([x, y])`는 제목·조각 라벨과 그리기 영역(`DataArea`)을 고른다.
  원형 차트의 장식 요소는 차트에서 위치를 다시 계산하는 `HitMap<RadialChart>`이므로, 프레임을
  준비한 차트를 함께 넘긴다(`frame.decoration_at(&chart, [x, y])`).
- 영역을 선택한 상태라면 `map.hit_resize_handle(id, [x, y])`로 리사이즈 핸들을 먼저 검사한다.
  핸들은 영역 경계 밖으로도 걸쳐 있다.
- 그다음 제목·라벨 같은 앞쪽 요소, 데이터, `DataArea` 순서로 호스트가 판정한다.
  `decorations().hit_test`는 데이터 위에서도 `DataArea`를 돌려주므로, 결과가 `DataArea`라면
  `frame.hit_test`로 데이터를 먼저 확인한다. 영역 편집 모드를 켰을 때만 영역을 데이터보다 우선한다.
- 모든 `HitMap::hit_test`(Cartesian, 원형, 주석 레이어)는 여백을 더한 히트 영역이 겹치는 곳에서 포인터가
  눈으로 보기에 올라가 있는 요소를 고른다([#272](https://github.com/shim9610/figgy/issues/272)). 여백
  없는 자기 상자가 점을 담는 요소(안티앨리어싱 가장자리가 닿는 상자 1 px 안쪽까지 포함)가 선택 여백으로만 닿는 요소보다 우선하고, 여백으로만 닿는 요소끼리는
  상자가 가장 가까운 요소가, 같으면 가장 나중에 등록한 요소가 이긴다. 그리기 영역(`DataArea`)과
  서브플롯 틀 같은 배경은 이 판정에 끼지 않으므로 라벨의 여백은 그리기 영역 위에서도 라벨을 잡는다.
  히트 테스트, 선택, 드래그 시작이 같은 판정을 쓴다.
- 좌표와 이동량은 차트 내부의 논리 픽셀이다. CSS로 확대된 캔버스라면 화면 좌표를
  차트의 논리 크기로 변환한다. DPR을 곱한 framebuffer 좌표를 넘기지 않는다.

### 데카르트 차트의 데이터 픽 / Cartesian data pick ([#381](https://github.com/shim9610/figgy/issues/381))

- 등록 차트의 `ChartMut::pick`와 `ChartMut::pick_data`(WASM의 `pickPoint`, `pickData`)는 그려진 잉크로 판정한다.
  커서에서 `max_distance_px` 안에 잉크가 있으면 적중이고, 가장 가까운 잉크 텍셀을 그린 맨 위
  시리즈(소유자, `PickResult::owner`)가 무엇을 고를지 정한다. 거리가 같으면 활성 레이어, 그다음
  나중에 그린 패널과 시리즈가 이긴다.
- 소유자가 점 데이터 시리즈(선, 산점, 벡터, 삼각 영역, 박스플롯 점)면 그 시리즈의 최근접 데이터를,
  몸체나 채움 시리즈(막대, 히스토그램 구간, 셀, 박스)면 그 시리즈의 typed 적중을 고른다. 막대 위에
  선을 겹친 차트에서 막대를 누르면 막대가, 선의 점 근처를 누르면 그 점이 선택된다. 선의 채움은
  선의 일부라 그 선의 최근접 데이터를 고른다.
- 사거리 안에 잉크가 없으면 빗나감이다. 값 라벨과 DataLess 시리즈는 마스크에 없으므로 typed 적중이
  그대로 답한다. 몸체 소유자가 활성 레이어가 아닌 레이어에 있으면, 그 레이어의 typed 커널만 돌려
  그 typed 적중을 고른다. 오버레이가 활성이어도 기본 레이어의 막대를 누르면 막대가 선택된다.
- Registered charts' `ChartMut::pick` and `ChartMut::pick_data` (`pickPoint` and `pickData` in the WASM
  wrapper) decide by drawn ink. The cursor hits when ink lies within `max_distance_px` of it, and the
  topmost series drawn at the nearest inked texel (the owner, `PickResult::owner`) decides what is
  selected. An exact tie goes to the active layer, then to the panel and series drawn later.
- A point-datum owner (line, scatter, vector, ternary region, box plot points) selects its nearest
  datum; a body or fill owner (bars, histogram bins, cells, boxes) selects its typed hit. On a bar
  chart with a line over it, a click on a bar selects the bar, and a click near a line point selects
  the point. A line's fill is part of the line and selects the line's nearest datum.
- No ink in reach is a miss. Value labels and DataLess series are not in the ink masks, so their
  typed hits answer as before. A body owner on a layer other than the active one runs that layer's
  typed kernel alone and selects its typed hit: with an overlay active, a click on a base-layer bar
  selects the bar.
- 마커를 행 집합 순서로 그리는 시리즈(`SeriesConfig::draw_order`, #1040)는 그 순서가 그리는 행만
  검사한다. 순서에 없는 행이나 시리즈 길이를 넘는 행은 잡히지 않고, 같은 거리면 나중에 그린 행이
  이긴다. 답하는 `point_index`는 행 번호다. `step_selection`은 다른 시리즈처럼 행 번호로 움직이고,
  영역(올가미·상자) 선택은 이 시리즈를 거부한다(`GpuPickError::RegionNotSupported`).
- A series whose markers draw in a row set's order (`SeriesConfig::draw_order`, #1040) is picked over
  the rows the order draws: a row the order leaves out, or one past the series, is never picked, and an
  exact tie goes to the row drawn later. The answered `point_index` is the row. `step_selection` steps by
  row as in every series; a region (lasso or box) selection refuses the series
  (`GpuPickError::RegionNotSupported`).

장식 요소 선택은 `chart.decorations.selected`에, 데이터 선택과 호버는 원형의
`interaction.selected`·`interaction.hovered`에 저장한다.
두 선택은 별개 상태이므로 한 종류만 선택하려면 호스트가 다른 쪽 선택을 명시적으로 지운다.

| 요소 | `DecorationId` | 이동 규칙 |
|---|---|---|
| 그리기 영역 | `DataArea` | 영역 이동과 8개 핸들 크기 조정. 도형·축·라벨을 다시 배치 |
| 차트 제목 | `ChartTitle` | 화면 방향으로 자유 이동 |
| 축 선 | `Axis(Side)` | 축에 수직인 방향만 이동. 데이터·그리드는 고정, 눈금 글자는 축을 따라 이동 |
| 눈금·범주 라벨 | `AxisLabel(Side)` | 해당 축의 라벨 묶음을 이동 |
| 축 제목 | `AxisTitle(Side)` | 회전된 제목도 포인터의 화면 방향으로 이동 |
| 범례 | `Legend` | 기호와 모든 행을 함께 이동 |
| 원형 조각 라벨 | `RadialLabel(RadialTarget)` | 이름·수치 줄을 함께 이동. 외부 라벨의 연결선은 라벨의 일부로, 조각에서 시작해 옮긴 글자까지 이어진다. 선택 테두리와 판정 영역은 글자 줄과 연결선을 각각 감싼다 |
| 막대·박스·레이더 값 라벨 | `PickedDataRef::ValueLabel { series_id, category_index }`(선택), 이동량은 시리즈의 `labels.offsets` | 해당 값 라벨만 이동. 데이터 선택(`ChartMut::pick_data`)으로 고르며, 아래 "Value labels" 참고 |

원형 차트는 축과 범례를 그리지 않으므로 그 히트 영역도 없다. 레이더 차트는 극좌표
차트이므로 아래 극좌표 축 드래그 규칙을 따른다. 숨긴 제목·라벨·범례는
히트맵에 등록하지 않는다. 축 라벨은 Cartesian 차트와 같이 묶음으로 선택하며, 범주 이름을
하나씩 따로 옮길 수는 없다. 영역 조정은 데이터 값이나 축 범위를 바꾸지 않는다.
드래그로 데이터 값을 바꾸는 기능은 없다.

A categorical Cartesian axis (`AxisOptions::categories`) draws its category
labels as the same `AxisLabel(Side)` group as numeric tick labels: they are hit,
selected, highlighted and dragged (along and across the axis, through
`label_offset_x` / `label_offset_y`) together, and the axis line drag moves
them with the line. This holds on overlay axes and in subplots.

The labels an adaptive logarithmic axis (`AxisOptions::log_ticks`, #42)
keeps on its 1..9 or 1-2-5 ladder are the same `AxisLabel(Side)` group: a
2·10^k label is inside the group's bounds, hits as it and drags with it, on
overlay axes, in subplots, on the polar ray and on the colourbar. Which
labels the axis keeps depends on the range and the pixels only; a drag
moves the kept labels and does not change the set.

Categorical bars are a Cartesian series kind (`DataRenderType::CategoryBars`
over a categorical axis, [bar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/CATEGORICAL.md)),
so every Cartesian interaction applies to them unchanged: the title, legend,
axes, tick and category labels and axis titles are selected and dragged as
on any Cartesian chart, the plot area is dragged and resized, the annotation
layer and the active layer route as below, and overlays and subplots carry
their own bar groups. A bar is picked by the typed data pick
(`ChartMut::pick_data`) as `PickedData::HistogramBin { series_id, bin_index }`,
`bin_index` the category row, through the bar's drawn shape (rounded
corners and overrides included); a host's hover and click use this pick
(`pickData` in the WASM wrapper), as for histogram bins. A selected bar
(`PickedDataRef::HistogramBin` in `Config.picked_data`) draws an inside
outline in the highlight colour and gains its emphasis brightness. In the
WASM wrapper `stepSelection(dx, dy)` (the model's `Config::step_selection`,
which native hosts call with their column lengths) moves along the categories on the
category axis' pointer direction and across the series of the bar group on
the other, and `selectionDetails()` reports the category id and label and
the bar's value. An axis line that crosses
the value axis (`AxisOptions::cross_at`) is hit and dragged where it is
drawn. The bars' value labels are pick and drag targets of their own
(Value labels, below).

Box plots are a Cartesian series kind too (`DataRenderType::BoxPlot` over a
categorical axis, [box plot guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/BOXPLOT.md)),
with the same Cartesian interactions: decoration selection and drag, the
plot area, the annotation layer and the active layer, and overlays and
subplots with their own box groups. Every drawn part of a box (the body,
the whiskers and caps, the median, the mean and each outlier) is picked by
`ChartMut::pick_data` as `PickedData::HistogramBin { series_id, bin_index }`
for its box, `bin_index` the category row; a host's hover and click use
this pick. A selected box (`PickedDataRef::HistogramBin`) draws an inside
outline around its painted body, the notch included, and gains its
emphasis brightness. In the WASM wrapper `stepSelection(dx, dy)` walks the
categories and the series of the box group (the boxes, never their
outliers), and `selectionDetails()` reports the category and the box's
statistics read back from its record. The boxes' value labels are pick and
drag targets of their own (Value labels, below). A box plot's violin
answers its category the same way, inside its fill or on its outline, a
split violin naming the half under the cursor (`half`), and its highlight
outlines the selected category's violin or the selected half alone; a raw point
(`BoxPlot.points`) is picked as `PickedData::Point { series_id,
point_index }` where it is drawn, its highlight rings it, and
`step_selection` walks the points (`dx`) and the box plot series with
points (`dy`).

Radar series are a polar series kind (`DataRenderType::Radar` on a polar
chart with a categorical angle axis, [radar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/RADAR.md)),
so the polar interactions apply unchanged: the title, legend, ring and ray
axes, spoke (category) and ring labels and axis titles are selected and
dragged as on any polar chart (each category label is its own element,
`category_label_<i>`, and its selection shows the dashed ring that moves
them all, #309), the plot area is dragged and resized, the
annotation layer places ratio anchors, and polar subplots carry their own
radar groups. A vertex is picked by `ChartMut::pick_data` as
`PickedData::Point { series_id, point_index }`, `point_index` the category row; the
outline, its closing segment from the last category back to the first and
the fill pick the series too, with the vertex markers over the outline and
the outline over the fill. A picked vertex (`PickedDataRef::Point`) draws the
picked ring. In the WASM wrapper `stepSelection(dx, dy)` steps the vertices
of the series and across the radar series, and `selectionDetails()`
reports the category id and label. The vertices' value labels are pick and
drag targets of their own (Value labels, below).

Range bars are a Cartesian series kind as well (`DataRenderType::RangeBars`,
[range bar guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/RANGEBARS.md)),
with the same interactions: decoration selection and drag, the plot area,
the annotation layer and the active layer, and overlays and subplots with
range groups of their own. The body, the whisker and the connector of a bar
are picked by `ChartMut::pick_data` as `PickedData::HistogramBin { series_id,
bin_index }` for the bar, `bin_index` its row; the picked bar's highlight
rings its body, and `step_selection` moves along the rows and across the
range series of the layer.

Ternary charts (`Config.ternary`, `DataRenderType::Ternary`,
[ternary guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/TERNARY.md))
keep every interaction in the triangle's frames. Markers, strokes, dashes
and region fills are picked where they paint as
`PickedData::Point { point_index }` (a fill's index is the lowest of an
edge the cursor's ray crosses, and a fill loses every tie to a mark);
the picked ring is drawn on the marker, `step_selection` walks the points
(bounded by the shortest of the three columns), and `selectionDetails()`
reports `x`, `y` and `c`. An edge drags along its outward normal
(`line_offset`), its tick labels drag along the edge (`label_offset_x`) and
along the normal (`label_offset_y`), and the titles drag in screen space.
The slanted edges and their labels hit and outline on their drawn parts;
the top axis registers nothing. The plot area moves and resizes, and the
triangle refits. The annotation layer places ratio anchors only, ternary
subplots carry their own triangle, and overlays and streamed sources are
rejected.

Parallel coordinates (`Config.parallel`, `DataRenderType::Parallel`,
[configuration](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#parallel-coordinates))
keep the rectangular chart's interactions and add the axes' own. A row is
picked by `ChartMut::pick_data` as `PickedData::Point { point_index }` where its
nearest segment is within the distance; the picked row is redrawn in the
selection's colour and width over every row; `step_selection` walks the
rows (bounded by the shortest column); `selectionDetails()` reports
`values` (one per axis) and, mapped, `color_value`. Each parallel axis's
tick labels are their own element (`Element::ParallelAxisLabel(i)`, hit id
`parallel_axis_labels_{i}`) and drag into the axis's `label_offset`; the
categorical `bottom_x` (its labels, drag and title), the chart title, the
legend and the plot area behave as on any rectangular chart, and `left_y`
registers its elements but draws nothing. The annotation layer places
ratio anchors and `bottom_x` data anchors (the y axis is the normalized
band `0..1`); parallel subplots carry their own axes; overlays and streamed
sources are rejected.

Triangle mesh series (`DataRenderType::TriMesh`, #210) are picked by
`ChartMut::pick_data` as `PickedData::MeshTriangle { series_id, triangle_index,
vertex_index }`: the triangle under the cursor's pixel, or within one output
pixel of its edge, where the fill paints, the later triangle on overlap;
`vertex_index` is its vertex nearest the cursor and is not kept in the
selection. A contour stroke within the pick distance answers first, as
`PickedData::ContourLevel` with the triangle in `x_index`. The picked
triangle is outlined inside its edges and a picked level redrawn wider.
`step_selection` walks the triangles with `dx` and the mesh series with
`dy`; `selectionDetails()` reports the triangle's vertex indices and their
coordinates and values. Decorations, the plot area, the annotation layer,
overlays and subplots work as on any Cartesian chart. On a 3D chart
(`Config.view_3d`, [triangle mesh guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/TRIMESH.md))
the mesh is a surface over its triangles and its contours are on the box
floor: a pick answers the triangle the cursor's pixel shows as
`MeshTriangle` and a floor stroke as `ContourLevel`, never one hidden behind
the surface; the picked triangle is outlined and brightened over anything in
front of it; `step_selection` and the details are the flat chart's.

3D charts (`Config.view_3d`, a heatmap or a triangle mesh drawn as a surface,
[surface guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/SURFACE.md))
pick what the cursor's pixel shows: a heatmap surface answers
`PickedData::MatrixCell` for the grid sample nearest the point under the
cursor and a mesh surface
`PickedData::MeshTriangle` for its triangle, never one hidden behind the
surface,
and a floor contour answers its level; a scatter or line series with a
`z_column` answers `PickedData::Point` for the marker or the segment end
under the cursor, never a mark behind a surface. The picked sample's patch is
outlined and brightened over anything in front of it, and a picked point is
ringed at its projected place. `step_selection`
walks the samples and `selectionDetails()` reports the sample's values. A
data-area drag orbits the camera (`Config::orbit_view`) and
`Config::zoom_view` zooms it; the data area's edges still resize it. A box
axis drags along its edge's outward screen normal (`line_offset`), its tick
labels in the edge frame and the titles in screen space. The annotation
layer places ratio anchors only, 3D subplots carry their own camera, and
overlays and streamed sources are rejected.

### Value labels

The value label of a category bar, box plot or radar series is the
series' `labels.text[i]`, a string in the chart's configuration that the
host writes (`format_labels`, `format_box_plot_labels` and
`format_radar_labels` fill it from the values). It is drawn as given at the
bar end, past the top of the box or outside the vertex along its spoke, and
moved by its drag offset `labels.offsets[i]` (logical pixels, x right,
y down). No label is hidden to avoid overlap. Only the labels of radar
series that would touch at one spoke make room for each other, each staying
next to its own vertex (inside it or beside it,
[#272](https://github.com/shim9610/figgy/issues/272)), and a crowded
categorical axis staggers its category labels over rows
([#205](https://github.com/shim9610/figgy/issues/205)).

- **Hover and click.** A label is a typed pick target: `ChartMut::pick_data`
  answers `PickedData::ValueLabel { series_id, category_index, distance_px }`
  within the pick distance of its selection box (0 inside it). A label is
  drawn over every series of its panel, so it wins every tie against the
  data under it: the pick of an inside label's pixels names the label, not
  its bar. `ChartMut::pick` (points and lines) does not see labels. In the WASM
  wrapper `pickData` reports `{ "kind": "value_label", series_id,
  category_index, label_id, distance_px }` and `pickPoint` reports a label
  under the pointer before any point, as `{ source_id, series_id,
  point_index: category, distance_px, label_id }`.
- **Selection.** A selected label is the typed selection
  `PickedDataRef::ValueLabel` in `Config.picked_data` (`PickedData::to_ref`);
  its selection box is drawn where the label is drawn, like a decoration's
  box: its content box grown by `SELECTION_PADDING` (2 px), stroked
  `SELECTION_STROKE_WIDTH` (1.5 px) wide in `SELECTION_COLOR`.
  `step_selection` does not step a label (it returns `false`), and
  `selectionDetails()` reports its category, string, offset and
  `label_id`. A radar series with `Emphasized` labels shows them while it has
  a selection.
- **Drag.** A drag writes the label's offset through
  `SeriesConfig::drag_value_label(index, categories, dx, dy)` (logical-pixel
  deltas; the first drag fills `labels.offsets` with one zero offset per
  category); the next frame draws the label there. A drag is bounded only
  by `MAX_VALUE_LABEL_OFFSET` (4096 px) along either axis. The decoration
  hit map (`hitTest`, `onPress`) does not report labels; find them with
  the data pick. A WASM host presses a label by
  the id a pick reported, `"series:<series_id>:label:<index>"`
  (`value_label_id` / `parse_value_label_id`):
  `pressValueLabel(label_id)` selects it and starts the drag, `onMove`
  moves it and `onRelease` ends it. A legacy document's `DataLabel`
  offsets are read into `labels.offsets`.
- **Export, overlays and subplots.** PNG export draws the labels at the
  export scale, so a 2x export renders the strings sharply at twice the
  size rather than magnifying the 1x text. A series on an overlay or a subplot draws, picks and
  drags its labels in its own panel. A label that would cross the data
  area's edge past its anchor is placed on the other side of the anchor
  (inside the bar's end, below a box's top, inward along a radar spoke),
  drawn and picked there; what still overflows after that is clipped to the
  data area like the data.

## Manual label placement

Use the displayed frame's decoration hit map to select and drag labels. Each
radial label can move independently; axis tick labels move together as a group. Drag deltas are
floating-point logical pixels, so small fractional adjustments are supported. Store selection in `decorations.selected`,
apply `drag_by` to `chart.decorations`, and prepare a new frame before drawing or
using the updated hit map. Export uses the same stored offsets. A radial
chart's document is the renderer's (#512): its edits go through
`RadialChartMut::edit_chart`, and the frame's decoration calls take the
stored document (`chart()`).

Reset an element with `decorations.reset(&id)` to restore its automatic position.

## 호출 순서

```rust,no_run
use renderer::{RadialChartMut, DecorationId};
# fn edit(renderer: &mut RadialChartMut<'_>) -> Result<(), renderer::FiggyError> {
// 실제 모델/크기/DPR에 맞춰 준비한 프레임으로만 선택한다.
let frame = renderer.prepare((800, 520), 2.0)?;
// 원형 차트의 장식 요소는 차트에서 위치를 다시 계산하므로 프레임을 준비한 문서를 넘긴다.
// 문서는 렌더러가 저장한다(#512).
if let Some(hit) = frame.decoration_at(renderer.chart()?, [120.0, 180.0]) {
    let target: DecorationId = frame.decoration_id(renderer.chart()?, hit).unwrap();
    // 편집은 저장된 문서에 검증을 거쳐 반영한다.
    let result = renderer.edit_chart(|chart| {
        chart.decorations.selected = Some(target);
        // 프레임별 포인터 이동량. 누적 drag_delta를 매번 더하지 않는다.
        frame.drag_decoration(chart, hit, 8.0, -4.0)
    })?;
    // result: Some(Moved), Some(Rejected(OutOfBounds)), 또는 없는 hit면 None.
    // 거절 시 상태는 바뀌지 않는다.
    let _ = result;
}
let next_frame = renderer.prepare((800, 520), 2.0)?;
// next_frame.draw(...) 또는 renderer.export_rgba(...).
# Ok(()) }
```

트레잇을 직접 호출해도 결과는 같다.

```rust,no_run
# fn drag(frame: &renderer::RadialFrame, hit: renderer::HitId,
#         chart: &mut renderer::RadialChart) {
let element = frame.decorations().get(hit).unwrap();
// 원형 차트의 요소는 차트에서 부품을 배치하고 글자를 직접 측정하므로 measure는 읽지 않는다.
let result = element.as_draggable().unwrap()
    .drag_by(chart, &renderer::CpuTextMeasure::default(), 8.0, -4.0);
# let _ = result;
# }
```

`HitId`는 해당 프레임 히트맵에서만 유효하다. 장기간 저장할 때는 `DecorationId`를 쓴다.
크기·폰트·데이터·방향·모양을 바꾼 다음에는 `prepare`한 새 프레임에서 다시 조회한다.
`map.bounds(hit)`와 `map.selection_box(hit)`도 논리 픽셀이다. 원형 프레임에서는
`frame.decoration_bounds(&chart, hit)`와 `frame.decoration_selection_box(&chart, hit)`가 같은
값을 돌려주며, 캔버스보다 넓은 제목의 선택 테두리는 캔버스 안으로 잘린다. 선택 테두리는 공통
`SelectionBox` 규칙으로 렌더러가 그린다.

## 그리기 영역 선택과 크기 조정

`DecorationId::DataArea`의 히트맵 요소는 `as_draggable()`와 `as_resizable()`을 모두 제공한다.
선택 테두리의 8개 핸들, 핸들 판정과 이동 방향은 Cartesian 차트와 같은 리사이즈 계약을 따른다.
원형 프레임의 `decoration_resize_handle`과 `resize_decoration`은 같은 트레잇 호출을 편하게
감싼 메서드다.

```rust,no_run
# fn resize(renderer: &mut renderer::RadialChartMut<'_>)
# -> Result<(), renderer::FiggyError> {
use renderer::{DecorationId, layout::NudgeResult, resize::ResizeHandle};
let displayed = renderer.prepare((800, 520), 2.0)?;
let id = displayed.decoration(&DecorationId::DataArea).unwrap();
let previous = renderer.chart()?.clone();
let moved = renderer.edit_chart(|chart| {
    chart.decorations.selected = Some(DecorationId::DataArea);
    displayed.resize_decoration(chart, id, ResizeHandle::SE, -80., -60.)
})?;
if moved == Some(NudgeResult::Moved) {
    // 글자가 들어갈 공간까지 검사하고, 맞지 않으면 앞의 문서로 되돌린다.
    match renderer.prepare((800, 520), 2.0) {
        // next.draw(...)
        Ok(next) => drop(next),
        Err(_) => renderer.set_chart(previous)?,
    }
}
# Ok(()) }
```

`decorations.data_area: Option<RectF>`는 그리기 영역을 논리 픽셀로 보관한다. `None`은 글자와
범례에 필요한 공간을 측정해 자동 배치한다. 지정한 영역은 이 자동 영역 안에 있어야 하며
최소 크기는 80×60이다. 처음에는 가용 영역을 사용하므로 크기를 줄인 뒤 남은 공간 안에서
옮길 수 있다. 더 넓은 영역이 필요하면 캔버스를 키우거나 제목·라벨 공간을 줄인다.
원형 차트는 이 영역 안에 원과 라벨을 배치하며 분할 원도 함께 이동한다. 레이더를 포함한
극좌표 차트는 영역 안의 가장 큰 원을 바깥 고리로 쓴다. 막대·박스플롯은
영역을 데이터 좌표의 투영 범위로 쓰며, 축·눈금·그리드·데이터 라벨을 함께 다시 계산한다.
차트 제목과 범례는 각각 캔버스 기준 배치를 그대로 유지한다.

DPR이나 PNG 배율은 저장한 논리 영역을 바꾸지 않는다. 캔버스 크기·글꼴·라벨이 바뀌어 지정한
영역이 들어가지 않으면 `prepare`가 거절한다. 자동 크기로 되돌리려면
`decorations.reset(&DecorationId::DataArea)` 또는 `data_area = None`을 사용한다.
핸들의 기하 제약을 벗어난 조정은 원자적으로 거절한다.
위 예제처럼 복사본에서 준비가 성공한 뒤 원본에 반영하면 실패 시
마지막 유효 화면과 설정을 유지할 수 있다.

`DataArea`는 히트맵에 가장 먼저 등록되므로 겹치는 다른 장식 요소보다 우선순위가 낮다.
네이티브 예제의 `Edit plot area`를 누르면 데이터 위에서도 영역을 옮길 수 있고, 다시 누르면
데이터 선택으로 돌아간다. 포인터를 누를 때 선택한 핸들을 드래그가 끝날 때까지 유지하고,
매 프레임 이동량만 넘긴다.

## 단일 원본(SSOT)과 캐시

`decorations.data_area`가 영역을, `decorations.offsets`가 각 요소의 자동 배치 결과에 더할 논리 픽셀 이동량을 보관한다.
`decorations.reset(&id)`는 해당 요소를 자동 위치로 되돌린다. `serde` 기능을 켜면 원형·범주형 막대·박스플롯·레이더
문서 모두 이 상태를 직렬화·복원할 수 있으며, 이전 문서에 `decorations`가 없으면 기본 위치와 선택 없음으로 읽는다.
원형 조각 ID는 원본 배열 인덱스이므로 조각을 재정렬할 때 호스트가 관련 선택·이동 상태도 대응시켜야 한다.

영역·위치·장식 선택을 바꾸면 라벨을 다시 그린다. 재질이나 데이터 호버처럼 글자 위치를
바꾸지 않는 변경은 라벨을 다시 그리지 않는다. 모델·크기·배율이 같으면 같은 프레임을 돌려준다.
이전 `Arc<Frame>`의 그림과 히트맵은 새 모델을 편집해도 바뀌지 않는다.

## 트레잇 상태 타입, 마이그레이션, 웹 연결

`Selectable`, `Draggable`, `Resizable`, `HitMap`은 상태 타입을 매개변수로 받으며 기본값은 `Config`다.
Cartesian 차트(범주형 막대·박스플롯 포함)는 `Config`를, 원형 차트는 `RadialChart`를 상태로
넘긴다. 레이더 문서는 `Config::from_radar`로 읽은 `Config`를 쓴다. 원형 차트의 히트 영역·선택 테두리·드래그는
넘긴 차트로 배치를 계산하므로 그림과 일치한다.
원형·범주형 막대·박스플롯·레이더 모델의 모든 필드를 명시한 Rust 구조체 리터럴에는
`decorations: Default::default()`가, `DecorationLayout`의 모든 필드를 명시한 리터럴에는
`data_area: None`이 필요하다. `..Default::default()`로 끝내도 된다. `DecorationId`를 빠짐없이
분기하는 코드는 `DataArea`, `DataAreaEdge(Side)`, `SpokeLabel`, `Overlay`, `Annotation`도 처리해야 한다.
`DataAreaEdge`는 리사이즈가 내부에서 옮기는 변을 가리키며 히트 영역으로 등록하지 않는다.
`data_area`가 없는 JSON은 영역을 자동 배치로 읽는다.

Cartesian용 `FiggyChart`와 별도로 WASM 래퍼는 원형 차트를 위한
`FiggyBoundedChart`를 제공한다. 이 클래스는 히트맵·ID·선택·드래그·크기 조정·출력을 노출하며,
호스트는 포인터 이벤트를 연결하고 문서를 바꾼 뒤 새 프레임을 그린다. 초기 표시는
`firstFrameReady()`를 기다린다. 장식을 원래 자리로 돌리는 `resetDecorationPosition(id)`는
`decorations.reset(&id)`를 그대로 감싸며(#313), 반대 방향으로 끄는 것과 달리 오프셋을 남기지 않는다. [WASM API](https://github.com/shim9610/figgy/blob/master/crates/renderer/WASM.md#bounded-chart-host)를 참고한다.
레이더 문서는 극좌표 차트이므로 `FiggyChart.setRadarDocument`로 연다.

네이티브 연결 예제는 저장소의 [egui 예제 크레이트](https://github.com/shim9610/figgy/blob/master/examples/egui)에 있는 `radial_editor`다.
저장소 루트에서 `cargo run --locked --manifest-path examples/egui/Cargo.toml --example radial_editor`처럼 실행한다.
제목·범례·라벨을 클릭해 선택하고 드래그하며, `Reset position`으로 되돌릴 수 있다.

## 극좌표 차트의 축 드래그

극좌표 차트(`Config.polar`)에서는 바깥 고리가 각도 축, 반직선이 반지름 축이다. 고리(`Axis(Bottom)`)는
데이터 경계라 히트 영역이 없고, 반직선(`Axis(Left)`)은 드래그하면 중심을 축으로 돌아
`radial_label_angle_degrees`가 바뀐다. 각도 눈금 라벨은 포인터가 있는 스포크를 따라 안팎으로,
반지름 눈금 라벨은 반직선 프레임에서 움직인다. 이 규칙에는 포인터 위치가 필요하므로
`Draggable::drag_from(cfg, measure, at, dx, dy)`와 `Config::nudge_from(element, measure, Some(at), dx, dy)`에
이동량을 잰 기준 포인터 위치 `at`(차트 내부 논리 픽셀)을 함께 넘긴다. `drag_from`의 기본 구현은
`at`을 무시하고 `drag_by`를 호출하므로, 극좌표 축과 눈금 라벨이 아닌 요소는 `drag_by`와 똑같이
움직인다. 웹 래퍼의 `onMove`는 누른 지점에 이동량을 누적한 포인터 위치를 넘긴다. 상단·우측 축은
그리지 않으므로 축 선·눈금 라벨·제목 모두 히트 영역이 없다. 각도나 반지름 눈금 라벨을 선택하면
원 전체를 감싸는 상자 하나 대신 라벨마다 그려진 자리에 선택 상자를 그린다
(`SelectionBox::outline()`이 `SelectionOutline::Parts`이고, 반직선도 선과 눈금마다 그려진 자리에 상자를 그린다). 차트 제목, 하단·좌측 축 제목, 범례,
그리기 영역은 일반 차트와 같이 움직인다.
각도 축이 범주형이면(레이더 차트 등) 범주 라벨마다 따로 고르는 요소(`Element::CategoryLabel(i)`, id
`category_label_<i>`)가 각도 눈금 라벨 전체 위에 등록된다(#309). 라벨을 누르면 그 라벨만 골라지고,
끌면 그 범주의 `Category::label_offset`(스포크 기준 `[바깥, 옆]`)에 기록되어 그 라벨만 움직인다.
라벨을 고르면 라벨이 시작하는 자리에 연한 점선 원(`SelectionBox::ring()`)이 함께 그려지고,
고른 동안 이 원을 누르면(`Resizable::hit_resize_handle`) 잡히며 끌면 모든 라벨이 공유 오프셋
`bottom_x.label_style.label_offset_y`로 스포크를 따라 함께 움직인다. 각 라벨의 자기 오프셋은 그대로다.
차트와 서브플롯마다의 범주 수가 바뀌면 히트 맵을 다시 만든다(`Config::polar_category_label_counts`).
자세한 규칙은 `CONFIG.md`의 `PolarOptions` 절에 있다.

## Independent radial chart titles

The radial chart and the categorical, box plot and radar documents accept an
optional rich `chart_title`. `RadialChart`
holds the shared chart title, `chart_title: Option<ChartTitleOptions>`, written
and read as the same `{ visible, text }` object; its `offset_x`, `offset_y` and
`top_margin` must be 0 there, because the position lives in `decorations`, and
the title is centred across the canvas, its line centred in the chart's own
title band. `CategoricalChart`, `BoxPlotChart` and
`RadarChart` hold `chart_title: BoundedTitleOptions { visible, text: RichText }`;
those three documents are read into a Cartesian or polar `Config`, whose chart
title the rich title becomes.
`chart_title` is the radial chart's only title (#160). `RadialChart::set_title_text(text)`
makes a plain title in the chart's current family, `font_size * 1.5` and label
colour; later label size/color/family edits do not alter it. A radial document
written before 0.19 may carry the former plain `title` string: without a
`chart_title` it is read into one in the document's font, the way it was drawn,
and only `chart_title` is written. A legacy categorical, box plot or radar
document's title (its `chart_title`, or its plain `title` in its font) is read
into the `Config`'s chart title.

`DecorationId::ChartTitle` and `decorations.offsets` are the title's only
position authority; a host keeps no title offset or HTML overlay of its own.
Layout, hit and selection bounds and PNG export measure the title the same
way, including per-segment styles and output scale.
Hidden titles are not registered in the hit map. Automatic plot space accounts
for title metrics; incompatible explicit data areas fail preparation atomically.

Title font sizes are 6–160 logical pixels, with at most 512 characters and eight
lines (`RichText::within_limits`). A radial title wider than the canvas is drawn
clipped by it; its hit region, selection box and drag containment are its drawn
extent intersected with the canvas. The documents read into a `Config` follow
the Cartesian title rules. The label font fields control label text, not an
explicit title.

Multi-line titles also support `text.align` (`TextAlign::Left`, `Center`, or
`Right`) inside the measured text block. A plain title (`set_title_text`, or a
legacy plain `title` read from a document) uses `Left`; existing saved rich
titles without `align` also read as `Left`. Explicit Rust chart literals need `chart_title: None` (or use
`..Default::default()`).

Run `cargo run --locked -p figgy-renderer --example radial_titles -- target/radial-titles`
for a native PNG example covering the radial chart, multiline
alignment and a subscript; it writes `pie.png`. A
categorical, box plot or radar document's title becomes the chart title of
the `Config` it is read into (`Config::from_categorical`,
`Config::from_boxplot`, `Config::from_radar`). See
[the example source](https://github.com/shim9610/figgy/blob/master/crates/renderer/examples/radial_titles.rs). Hosts own editor widgets,
undo and file storage.

## Layers and the active layer

Every chart family and document (`Config`, `RadialChart`, `CategoricalChart`,
`BoxPlotChart`, `RadarChart`) carries `active_layer: LayerRef` and `annotations: AnnotationLayer`. Both are
`serde(default)` and omitted from JSON at their defaults, so existing documents
parse and serialize unchanged. `LayerRef::Base` (the default) is the chart's
own layer; `Overlay(index)` addresses an overlay layer, `Subplot(index)` and
`SubplotOverlay(subplot, overlay)` a subplot and an overlay inside it, and
`Annotations` the annotation layer. The radial chart and the legacy documents
have no overlays or subplots and read those values as `Base`. The active layer is document state
one level above element selection: it decides which layer's elements the
pointer route registers, while `selected` and `picked_data`
keep naming the element inside that layer. Drawn pixels never depend on
`active_layer`: inactive layers are not dimmed, and editing chrome belongs to
the host. Overlay layers and subplots route through the Cartesian hit map (see
"Overlay layers" and "Subplots") and the annotation layer puts its own hit map
on top of the chart's (see "Pointer route by the active layer" below).

`DecorationId` has two variants for those layers. `Overlay { layer, inner }`
wraps an element identity with its overlay index (`overlay_<n>:<inner id>`) and
`Annotation(index)` names an annotation item (`annotation_<n>`). The Cartesian
hit map registers the `Overlay` ids for the active overlay (see "Overlay
layers"); annotation items are hit-tested through their own `AnnotationMap`,
which the pointer route tests on top while `Annotations` is active (see
"Annotation layer"). Explicit Rust chart literals need the two fields (or
`..Default::default()`). Editing either field does not rebuild the radial
chart's frame; only the annotations are redrawn.

## Overlay layers

A Cartesian `Config` with `overlays` is one document drawn as several internal
panels: the base layer and one panel per overlay, each a plain single-layer
`Config` produced by `Config::expand()` that shares the parent's chart area and
data area (see [`OverlayLayer`](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#overlaylayer-configoverlays)).
Drawing, picking and export all use these panels; a host never builds them
itself.

**Views and caches.** A `ChartView` keeps one set of rasters per panel
(`overlay_count()`). `create_chart_view` creates them, and every
`refresh_axis*` call adds the rasters of a layer added since the last
refresh and drops those of a removed one. A refresh re-rasterizes only the
panels whose own configuration changed: editing one layer's axis, legend or
range leaves the other layers untouched, and the resulting frame is
byte-identical to a fresh render of the final state
(`layer_raster_generations()` reports per-panel raster counts). An edit of
the shared geometry (the chart area, the X range, or an axis band that
changes `Config::margins`, such as the widest right Y axis band)
re-rasterizes every panel. Selection boxes are drawn above every layer.
Every `overlays` field edit moves the `raster` revision that
`ChartRenderStamp::needs_raster_since` reports; an overlay's range, scale,
direction, band or series list also moves the `view` revision, and its
colours and legend do not.

**Drawing order and pixels.** Panels composite in layer order in two
passes: first every panel's grid → data (then its picked highlights), then
every panel's decoration. So the picked-highlight order is "A data →
A highlight → B data → B highlight", and on every layer the decoration is
above the data, as on a single-layer chart: an overlay's data never covers
the base panel's axes and labels, nor a subplot overlay's data its
subplot's. Overlay panels draw
no grid, title or colourbar and, in the Milkyway style, no backdrop; they draw
only the overlay's own axes (its Y axis on the right, and its X axis on the
top side while its `link_x` is off). `ChartView::render_warnings` merges every
panel's tick warnings, overlay ones tagged `WarningAxis::OverlayY(index)` and
`WarningAxis::OverlayX(index)`.

**Interaction target.** `chart_mut(chart).set_active_layer(LayerRef)` and
`chart(chart).active_layer()` choose the layer the hit map addresses; the model has the
same `Config::set_active_layer` / `active_layer()` for low-level hosts and the
WASM wrapper exposes `setActiveLayer(layer)` / `activeLayer()`. Build the hit
map with `HitMap::for_active_layer(&config)`: `Base` is exactly
`standard_chart()`. An active overlay registers the shared elements first: the
data area, the parent's axes it shares with their label bands and titles,
the merged legend, the chart title and the colourbar. It shares both X axes,
or only the bottom one while it has an X axis of its own (`link_x` off), and
the parent's left Y axis while it follows it (`link_y` on). Its own elements
come last, so the reverse-order test puts the active layer on top:
`overlay_<n>:axis_top`, `overlay_<n>:tick_labels_top` and
`overlay_<n>:axis_title_top` for its own X axis, `overlay_<n>:axis_right`,
`overlay_<n>:tick_labels_right` and `overlay_<n>:axis_title_right` for its own
Y axis, and `overlay_<n>:legend`. Inactive layers' elements are not
registered, so clicks pass through: the base Y axes do not answer while an
overlay with its own Y axis or the annotation layer is active. The set
depends only on the active layer, the overlay count and the active overlay's
links; rebuild the map when any of them changes. The renderer clears the
element selection when the active layer or its links change. Overlay elements measure against the overlay's panel
and write a drag back into `overlays[n].x_axis` or `overlays[n].y_axis` (line
offset, label and title offsets) or `overlays[n].legend` only. The data area
is group geometry: its drag and its eight handles move the shared rectangle
through the parent's margins and pull every overlay band along, on the top
side as on the right.

Changing the layer clears the element selection — a `HitId` belongs to the
previous layer's map — and advances the raster revision when there was one, so
the selection chrome is redrawn; the data revision is untouched. An `Overlay`
index past the overlay list is stored as `Base` by the setter and by every
config replacement, so deleting the active overlay recovers to `Base`. GPU
data picking (`ChartMut::pick`, `ChartMut::pick_data`) addresses the active layer: it
uses that layer's panel (the ranges it scales by, the group data area) and
only the series it scales; the base layer answers while the annotation layer is active.

**Linked axes.** Each overlay links or unlinks its X and Y axes
(`OverlayLayer::link_x`, `link_y`). A linked side follows the parent's axis,
so one `ChartMut::set_config` or `ChartMut::set_view_state` call moves every layer
linked to it; an unlinked side moves on its own. `ChartViewState::overlay_y`
and `overlay_x` carry each overlay's own Y and X range and must each have
exactly as many entries as the document has overlays. Every panel takes its
ranges from the same configuration in the same `prepare`, so no frame shows
the base moved and an overlay not. Overlay axes are fitted from the
registered columns' statistics: `Chart::auto_fit_overlay_y_extent` /
`auto_fit_overlay_y_union` / `set_overlay_y_range` and their `_x_` twins
natively (a linked side fits or sets the parent's axis),
`autoFitOverlayY(layer, column, padding)` and `autoFitOverlayX` in the
WASM wrapper.
The WASM `autoFitAll(padding)` (also on `<figgy-chart>`) fits only the axes
of the active layer, each from the series drawn against it
(`Config::layer_of_series`). With `Base` or `Annotations` active (the
annotation layer draws on the base axes) it fits the parent's `bottom_x` and
`left_y`, each from the series drawn against it: an overlay's series count
towards `bottom_x` while its `link_x` is on and towards `left_y` while its
`link_y` is on. With `Overlay(n)` active it fits that overlay's own axes from
its series: its Y axis (or, with `link_y` on, the parent's Y axes with every
series drawn against them) and its X axis while `link_x` is off. Series of a subplot count only where an axis is linked (see
"Subplots"). To fit every layer, a host sets each layer active in turn
(`setActiveLayer`, then `autoFitAll`) or calls `autoFitOverlayY` /
`autoFitOverlayX` / `autoFitSubplot` with explicit columns.

**Export.** `export_rgba` / `export_png`
(and their `_with_clear` and blocking native variants) render the whole group
into one image; the panel exports (`ExportScope::Panel`) render the
base panel only. For a document without overlays both produce byte-identical
images. The WASM `exportPng` exports the document.

**Annotations on a layered document.** The document has one annotation layer.
It is drawn once, with anchors in the parent's own axes (`bottom_x` /
`left_y`) and the group data area. Its underlay is drawn below the base
panel's data and its overlay above the topmost panel's decoration, so text
boxes and arrows sit above every layer. Annotation edits re-rasterize no
panel's axes.

**Limits.** Polar charts take no overlay layers; nesting is one level
(overlays have no layers of their own); several overlay axes on one side
share its band and only `line_offset` separates them; the
radial chart cannot be an overlay layer; an overlay cannot list a
nonresident streaming series, and streaming rejects a document with
overlays as a whole. Subplots are charts of
their own; see the next section.

Run `cargo run --locked -p figgy-renderer --example overlay_axes -- target/overlay-axes`
for a native twin-axis export (`gallery-twin-axes.png`); see
[the example source](https://github.com/shim9610/figgy/blob/master/crates/renderer/examples/overlay_axes.rs).

## Subplots

A `Config` with `subplots` is one document with several charts: the parent
and every subplot, each a complete chart with its own area and axes (see
[`Subplot`](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#subplot-configsubplots)). Axes are independent unless a
subplot links its `bottom_x` or `left_y` to the parent or an earlier subplot;
a link group then has one range, scale, direction and tick spacing.

**Views and caches.** The parent's panels are drawn at the `panel_rect` a host
passes to `create_chart_view` / `refresh_axis*`; every subplot panel is drawn
at its own area moved by the same offset, with rasters of its own
(`layer_raster_generations()` lists the parent's panels and then each
subplot's). An edit of one chart re-rasterizes that chart's panels only, and
a linked range edit exactly the charts of its link group. Each selection box
is drawn with the topmost panel whose rectangle holds the box's centre.
Every `subplots` field edit moves the `raster` revision; a subplot's area,
data area, linked or own ranges and series list also move the `view`
revision.

**A parent that only holds subplots** (#1062) is drawn as a bare frame (see
`Subplot` in CONFIG.md) and hit as drawn: on the base layer its axes, tick
labels, axis titles and data area take no pointer, so a press in a gap
between panels selects nothing and the invisible plot is never moved or
resized, while its chart title, legend, colourbar, the annotation items and
the subplot frames are hit as usual. `ChartView::hit_test_active_layer`
decides it from the series it is given, as does
`HitMap::hit_test_drawn` for a host that hit-tests the map itself; a plain
`HitMap::hit_test` sees the document as written.

**Interaction target.** `LayerRef::Subplot(i)` addresses subplot `i` and
`LayerRef::SubplotOverlay(i, j)` overlay `j` inside it. While one is active,
`HitMap::for_active_layer` registers exactly the set that subplot's own chart
registers for `Base` or `Overlay(j)`, each element wrapped as a
`SubplotElement` with a `subplot_<i>:` id prefix (`subplot_0:data_area`,
`subplot_0:axis_left`, `subplot_0:overlay_0:axis_right`, …), and none of the
parent's. Every element measures against the subplot's chart
(`Config::subplot_config`) and applies a drag or resize through its own
single-chart policy to that chart, stored back in `subplots[i].config`: the
subplot's data area moves and resizes through its own margins, its axes,
labels, titles and legend move as on any chart. The set depends on the active
layer, the overlay count, the active subplot's overlay count and the subplot
count; rebuild the map when any of them changes. A subplot or overlay index past its list
recovers to `Base`, a missing subplot overlay to its subplot. GPU picking of an
active subplot layer uses that subplot's panel in its own area and only the
series it draws.

**Subplot frames on the base layer** ([#205](https://github.com/shim9610/figgy/issues/205)).
With `Base` active, `HitMap::for_active_layer` also registers, over the
parent's elements, every subplot's frame (`SubplotFrameElement`,
`subplot_<i>:frame`, `Element::SubplotFrame(i)`) and that subplot's own
base set except its plot (`subplot_<i>:axis_left`, `subplot_<i>:legend`, …,
as `SubplotElement`s). These answer only where their subplot is drawn on
top (`Selectable::owns_point`, from `Config::subplot_at`: panels of their
own in list order, then insets in paint order, the last that holds the
point), so where panels overlap the one painted over the others takes the
pointer, and the parent's plot beside an inset stays the parent's. A press
on a subplot's plot selects its frame. The frame drags as a whole
(`Draggable::drag_from`, with the pointer) and its eight handles resize it
(`Resizable::resize_from`, `Element::SubplotFrameEdge(i, side)`), both by
whole pixels: the step is how far the rounded pointer moved, so sub-pixel
moves add up. A frame goes anywhere, inside the parent chart or outside it;
one moved past the document's top or left edge shifts every chart area by
the overshoot (`Config::translate_areas`), and a resize that would lose the
frame's last pixel or leave no room for the subplot's plot is rejected. The
frame's selection box lies inside the frame, inset by the selection padding
and half a handle, so it is drawn with the subplot wherever the subplot
is. The registration does not depend on where the
subplots are, so a frame moved over or out of another panel keeps its ids.
A host that scales the document to its surface holds the placement for the
drag (`chart_mut(id).hold_display(DisplayHold::Held)` on the press that starts
it, `false` on the release): the document keeps the scale and the position
of its parent chart it had when the hold began, so a frame dragged past the
document's edge, which grows the document, does not rescale the page under
the pointer; parts that leave the surface are cut, and the release fits the
document again. The WASM wrapper does this in `onPress` / `onRelease`,
the playground in its pointer handlers.

**Linked axes.** `ChartViewState::subplots` carries one view state per
subplot (a linked axis reads as its root's range) and must match the
document's subplot and subplot-overlay counts. One `ChartMut::set_view_state`,
`ChartMut::set_config` or `ChartMut::set_state` call carries an edit of any linked
axis to the root of its group and moves every member in the same call
(`Config::sync_subplot_links`), so no frame can show one linked chart moved and
another not. Auto-fit writes the root of a linked axis, so a fit moves the
whole link group: `Chart::auto_fit_subplot_{x,y}_{extent,union}` natively,
`autoFitSubplot(index, axis, columns, padding)` in the WASM wrapper, fitted
to the columns the host names. The WASM `autoFitAll(padding)` chooses the
series itself. With `Subplot(i)` active it fits subplot `i`'s X and Y axes;
with `SubplotOverlay(i, n)` active, that overlay's Y axis (with `link_y` on,
the subplot's `left_y`) and its own X axis while its `link_x` is off. A linked axis
is one axis shared by its link group, so it fits the series of every chart in
the group, the parent included when the group's root is the parent, and the
range moves every member, whichever member is active. X and Y links are
followed separately: with subplot 1's `link_y` on subplot 0 and no `link_x`,
fitting either subplot gives both the Y range of their combined series, and
each keeps an X range fitted to its own series. By default a chart's overlays
share its X axis and count towards it, but not towards its `left_y`; an overlay
with `link_x` off leaves the X axis, and one with `link_y` on counts towards
`left_y`. An axis that is not
linked fits its own chart's series only. A base fit also moves the subplots
linked to the parent's axes. Natively, `Chart::auto_fit_layer_union(pool,
layer, series, padding)` applies the same rule (`Config::series_fit_roles`)
from column statistics, and `Chart::auto_fit_layer_extent` from exact
extents.

**Display, export and annotations.** `display_config_for_surface` fits the
whole document (`Config::document_area`, the union of every chart area) to the
surface and returns the rect where the parent's area lands;
`GpuPickRequest::display_panel_px` is the displayed document rect
(`fit_display_panel` of the document area), or the held placement while a
subplot frame drags (above). A base-layer pick (`ChartMut::pick`,
`ChartMut::pick_data`) whose cursor lies in a subplot's frame runs on that
subplot, as if it were the active layer (`Config::subplot_at`); on any
other active layer the host has chosen the layer itself. The document export renders the
union; the panel export (`ExportScope::Panel`) keeps the parent's area. The document's one annotation
layer stays in the parent's area: it is drawn there only, anchored in the
parent's axes, and its items answer the pointer route
(`ChartView::hit_test_active_layer`) only while `Annotations` is active; with
a subplot active the route reaches the subplot's own elements.
`ChartView::render_warnings` tags a subplot's warnings
`WarningAxis::Subplot { index, axis }` (`subplots[i].config.<axis>`). A
subplot's `marker` (`InsetMarker`) is drawn on the parent's annotation
layer, under the insets: the window the inset
magnifies, clipped to the parent's plot, and connectors to the inset's plot;
it is not selectable.

**Text scale** ([#292](https://github.com/shim9610/figgy/issues/292)). A subplot's text is drawn at its stored sizes
times `Config::subplot_text_factor(i)`, a factor of `0.5..=1` chosen from the
cell's size against the parent chart's (see
[`Subplot`](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#subplot-configsubplots);
`SubplotTextScale::Fixed` opts a subplot out). `Config::subplot_config`
carries the scaled sizes, so every `subplot_<i>:` element is hit, outlined
and dragged where its text is drawn: the title, the axis titles, the tick
labels, the legend and the colourbar labels of a small cell have the smaller
regions of their smaller text. A drag stores what the element's policy moves
(an offset, a band) and never a drawn size; `subplots[i].config` keeps its
text sizes. Resizing the cell (a frame handle, `Config::set_subplot_area`) or
the parent chart changes the factor: the subplot's text is rasterized again
at the new size (the `raster` revision), and `fit_layout` fits the bands to
it. PNG export at any scale and SVG / PDF export draw the same scaled sizes.

**Limits.** Subplots nest one level (a subplot's chart has overlays but no
subplots), are Cartesian only and keep no annotation layer of their own. A
subplot cannot draw a nonresident streaming series, and streaming rejects a
document with subplots as a whole.
Run `cargo run --locked -p figgy-renderer --example subplots -- target/subplots`
for two native 2×2 exports: `gallery-subplots.png`, four subplots in a
figure-sized parent that draws only its background, three of them linked to
the first one's X axis and each drawing its text at its cell's scale, and
`mixed-axes.png`, the parent and three subplots of its size with one linked
axis, a different X column and a twin Y axis inside a subplot. See
[the example source](https://github.com/shim9610/figgy/blob/master/crates/renderer/examples/subplots.rs).

## Offset spectra

`Config::line_offsets` stacks line series as offset spectra (see
[`LineOffsets`](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#lineoffsets-configline_offsets)):
member `k` is drawn shifted by `k * step_y` along y and `k * step_x` along x.
The host registers the curves unshifted; the shift applies when they are
drawn, to lines, fills, markers, error bars, dashes and the picked ring
alike. Each member is drawn as a panel of its own (`Config::expand()`)
after the overlay panels, using the scales of its layer with the ranges
moved and every axis element hidden. A later member is drawn over an earlier one, its
fill included.

**Views and caches.** A member panel is counted with the overlay panels
(`overlay_count()`, `layer_raster_generations()`); a view created or refreshed with fewer panels
than the document now has must be refreshed before it draws. Every
`line_offsets` field is a raster edit and a geometry edit (the `raster` and
`view` revisions), like adding an overlay; a step edit re-rasterizes only the
member panels it moves.

**Picking and selection.** A member panel is not a layer: `active_layer`
never names one, and `Config::panel_layers()` reports its owner's layer for
it. Each member panel has an ink mask of its own, read with the owner
layer's masks (#381, see [Cartesian data pick](#데카르트-차트의-데이터-픽--cartesian-data-pick-381)):
the pick answers with what is painted under the cursor. Of the inked texels
nearest to the cursor within `max_distance_px`, an exact tie goes to the panel
drawn later, so where members overlap the last member in `line_offsets.series`
order painted there owns the ink, since the member panels composite in that
order and a later member's fill covers an earlier member's line. The owner
member's nearest datum is the hit, and a typed pick (`ChartMut::pick_data`)
selects that datum too; with no ink in reach `ChartMut::pick` misses. A pick names
the source index;
`selectionDetails` in the WASM wrapper reports the column's own, unshifted
values, and
`step_selection` walks the source indices and the series order as without a
group.

**Decorations, the data area and annotations.** The member panels register
nothing in the hit map: the owner layer's elements answer as on any chart,
and a plot-area drag, resize or wheel acts on the base panel, which the
member panels follow. The
annotation layer stays on the base panel, anchored in the base axes; the
host places trace labels as annotations (the `OffsetSpectra` playground
scene labels each trace at its start).

**Fit and export.** `Chart::auto_fit_layer_union` fits the base range from
every member's extents plus its shift (a factor of `10^shift` on a
logarithmic axis, `Chart::line_offset_fit_extents`), and the WASM
`autoFitAll` does the same. The document export
(PNG at any scale, SVG and PDF) draws every member; the panel export (`ExportScope::Panel`) keeps
the base panel.

**Limits.** Line kinds only, any number of members (each is a panel of its
own, so a member whose rasters the GPU cannot allocate fails with the
allocation error), no polar chart and no `ToSeries` fill across members. A
member cannot be a nonresident streaming series, and streaming rejects a
document with members as a whole.

## Annotation layer

Reference lines, spans, text boxes, arrows and shapes (rectangles, ellipses
and polygons) live in
`annotations: AnnotationLayer { visible, items }` of every chart family (item
kinds, anchors, styles and validation are in the
[configuration reference](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#layerref--annotationlayer)).
The layer is drawn in two parts: the *underlay* (spans, and shapes with
`below` set) below the data, and the *overlay* (lines, text, arrows, the
other shapes and the annotation selection box) above every decoration. The
fixed order is:

- Cartesian panels: grid → annotation underlay → data → picked highlight →
  decoration → annotation overlay.
- The radial chart: the frame's own draw (its opaque background included) →
  annotation overlay. It has no value axes, so a span is skipped with a
  warning and nothing is drawn below the slices.

A text box may overlap the legend; the user resolves that by moving the box.
Annotations do not take part in the data-area margins and the label placer
never nudges them.

**Anchor space.** Anchors convert to and from pixels through an
`AnnotationSpace`: `pixel_space_for_config` for Cartesian configs,
`RadialFrame::annotation_space()` for the radial frame and
`AnnotationMap::space()` on any map. Rectangular Cartesian charts convert
data anchors through `bottom_x` / `left_y` (on a chart of category bars the
categorical axis maps category indices, as on a chart of box plots). Polar charts (`Config.polar`, radar
charts included) and radial charts have no separable value axes: they place ratio
anchors only and report data anchors as warnings. Drags are converted back
through the same space, so a data-anchored item follows later zooms and a
ratio-anchored one stays put. `Anchor::converted(&space, kind)` switches kinds without moving. `Annotation::converted_anchors(&space, kind)` does it for every anchor of an item, and `preview_annotation(&item, space, scale, policy)` places an item that is not in a layer yet the way the raster would (its `AnnotationGeometry` and painted `bounds`, or the `AnnotationSkip` it would report), drawing and registering nothing (#312).

**Revisions and caches.** `annotations.items` has its own raster revision.
On registered Cartesian charts `ChartRenderStamp::needs_annotation_raster_since`
says when to call `Renderer::refresh_annotations(view, chart, panel_rect,
selected)`, which redraws the annotations and rebuilds their hit map and
nothing else (`ChartView::layer_stamps()` counts each layer's writes).
`refresh_axis*` redraws the annotations too, because the anchors follow the
axes and the data area, so a host that refreshes the axis raster needs no
second call for the same frame. Toggling `visible` moves no raster revision;
the next draw simply shows or hides the annotations. On the radial chart
`prepare_annotations(size, scale)` returns an
`Arc<BoundedAnnotationFrame>` cached beside the frame: an item edit or a
selection change returns the same `Arc<Frame>` with the same label raster and
a new annotation frame; a `visible` toggle returns an annotation frame that
`shares_rasters_with` the previous one.

**Hit map, selection and handles.** The layer owns a `HitMap<AnnotationLayer>`
(`AnnotationLayer` implements `DragConfig`) exposed as an `AnnotationMap`:
`ChartView::annotation_map()` after a refresh,
`BoundedAnnotationFrame::annotations()` after `prepare_annotations`. It has the
shape of a decoration hit map: `hit_test`, `element` (index and measured text size),
`find(index)`, `bounds`, `selection_box`, `drag_by`, `hit_resize_handle`,
`resize_by`, `warnings`, `space`. Coordinates are logical pixels of the frame:
chart-local for the radial chart; for Cartesian charts, the same pixel space as
the `HitMap`, where `chart_area` sits at its own `x` / `y`. Every item has the
common blue selection box; the handles it carries are the item's own: a span's
two edges (`W`/`E` or `N`/`S`), a reference line's two value handles (`W`/`E`
on an `X` line, `N`/`S` on a `Y` line; both move the value), an arrow's two
endpoints (the endpoint further left is `W`, the other `E`;
`N`/`S` for a vertical arrow); a rectangle's or ellipse's eight box handles
(`W` / `E` move the side at the smaller / larger x, `N` / `S` the same in y, a
corner both); a polygon's handles are its vertices (`hit_vertex`,
`drag_vertex(layer, id, vertex, dx, dy)`, never a compass name); a text box has
none. A shape is hit anywhere inside its polygon (a concave one in its arms
and not in its notch), and its selection outline is that polygon. `resize_by`
with that compass name moves the handle, `drag_by` moves the whole item. Moves
that would leave the axis range (lines, span edges), the plot (a whole span or
shape) or the panel (text, arrow endpoints) are rejected atomically. Later items win where
items overlap. Hidden items and items skipped because they cannot be placed are not registered;
the skipped ones are `RenderWarning::AnnotationSkipped` on
`ChartView::render_warnings()` / `BoundedAnnotationFrame::render_warnings()`.

Selection follows each family's convention. The radial chart stores it in the
shared `decorations.selected = Some(DecorationId::Annotation(index))`;
selecting an annotation does not rebuild the chart frame. Cartesian hosts pass the selected index to `refresh_annotations`;
the view remembers it for later axis refreshes. The box is drawn on the
overlay, above everything.

**Pointer route by the active layer.** The annotation layer is
`LayerRef::Annotations` and uses the same `active_layer` API as the overlay
layers. While it is active and shown, the drawn items sit on top of the
chart's own hit map, so the reverse-order rule puts them above everything;
while any other layer is active they are not part of the route and clicks
pass through them. The route combines two hit maps, the annotation layer's
own `HitMap<AnnotationLayer>` and the chart's:

- Cartesian: `ChartView::hit_test_active_layer(&config, &hit_map, point)`
  tests the view's annotation map first and then `hit_map`, the
  `HitMap::for_active_layer(&config)` map. For `Annotations` that map holds the
  shared elements (data area, both X axes with their labels and titles, the
  merged legend, the chart title and the colourbar) and no Y axis of the base
  or any overlay, in a single-layer chart and in a layered document alike.
  `config` is the config the view was refreshed with (the display config of a
  scaled view).
- Radial: `BoundedAnnotationFrame::route_active_layer(chart.active_layer(),
  point, || frame.decoration_at(&chart, point))` tests the items above every
  decoration of the frame; the decorations all stay registered below them,
  because the radial chart has no other layer whose elements could be
  excluded. Slices are not part of either map and keep answering through
  `frame.pick` on every layer, as data picking keeps addressing the base
  layer on Cartesian charts.

Both return a `LayerHit`: `Annotation { index, id }` (select
`DecorationId::Annotation(index)` and drag through the annotation map with
`id`) or `Element(id)` of the chart's own map. `AnnotationMap::route(active,
layer, point, below)` is the shared rule for hosts that keep their own maps;
`AnnotationMap::receives_pointer(active, layer)` says whether the items take
part, which a hidden layer (`visible = false`) never does.

Changing the layer clears the element selection, as on overlay layers: the
renderer drops its `HitId`, the WASM wrapper drops the annotation selection
when the layer changes away from or into `Annotations`, and
`RadialChart::set_active_layer` (with an `Overlay` stored as `Base`) clears
`decorations.selected`. The data selection (`picked_*`, the radial chart's
selected slice) is kept. A layer
switch moves no raster revision: nothing is redrawn except the highlight of
a cleared selection. Selecting or dragging an item through
the route is an annotation refresh only. The index-based methods
(`AnnotationMap::find`, `drag_by`, `resize_by` and the WASM `*_annotation`
methods) keep working on every layer for hosts with their own annotation
tool.

```rust,no_run
use renderer::{Anchor, Annotation, AnnotationKind, DecorationId};
# fn edit(renderer: &mut renderer::RadialChartMut<'_>)
# -> Result<(), renderer::FiggyError> {
// The renderer stores the document (#512): edits go through `edit_chart`.
renderer.edit_chart(|chart| {
    chart.annotations.items.push(Annotation::new(AnnotationKind::Arrow {
        from: Anchor::Ratio { x: 0.2, y: 0.8 },
        to: Anchor::Ratio { x: 0.4, y: 0.6 },
        style: Default::default(),
        text: None,
    }));
    chart.annotations.items.push(Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Ratio { x: 0.6, y: 0.1 },
        text: renderer::text::RichText::plain("note", renderer::Color::BLACK, 12., ""),
        box_style: Some(Default::default()),
        align: Default::default(),
        angle_degrees: None,
    }));
})?;
let frame = renderer.prepare((800, 520), 2.0)?;
let layer = renderer.prepare_annotations((800, 520), 2.0)?;
if let Some(hit) = layer.annotations().hit_test([400.0, 60.0]) {
    let index = layer.annotations().element(hit).unwrap().index;
    renderer.edit_chart(|chart| {
        chart.decorations.selected = Some(DecorationId::Annotation(index));
        // Frame delta in logical pixels; the anchor is written back through the frame's space.
        layer.annotations().drag_by(&mut chart.annotations, hit, 8.0, -4.0)
    })?;
}
let layer = renderer.prepare_annotations((800, 520), 2.0)?;
// In the pass: frame.draw(pass); layer.draw_overlay(pass).
# let _ = frame; let _ = layer;
# Ok(()) }
```

The Cartesian call order is the usual one plus the annotation branch:
`refresh_axis*` when the raster stamp changed (it carries the annotations
along), else `refresh_annotations` when the annotation stamp or the selection
changed, then `prepare` / `paint`. The panel export (`ExportScope::Panel`)
draws the layer at the export scale, measured like the axes, so 1× and 2×
exports place each item where their hit maps do.

The WASM wrappers expose the layer on both classes (`FiggyChart`,
`FiggyBoundedChart`): `annotations()`, `hitAnnotation(x, y)` (the item's
id), `selectAnnotation(id | null)`, `selectedAnnotation()`,
`annotationHandle(id, x, y)`, `dragAnnotation(id, dx, dy, handle)`,
`addAnnotation(item)` (returns the id), `setAnnotation(id, item)`,
`removeAnnotation(id)`, `setAnnotationsVisible(bool)`,
`pointerToAnchor(x, y, "Data" | "Ratio")`, `annotationWarnings()` and
`annotationPreview(item)` (#312, #334: where an item not added yet would be
drawn, read-only). Since #499 they name an annotation by its `id` and take
the item as an object; see
[the WASM guide](https://github.com/shim9610/figgy/blob/master/crates/renderer/WASM.md#bounded-chart-host). Their pointer methods (`hitTest`, `onPress`,
`onMove` and `decorationBounds` on `FiggyChart`; `hitTest`, `onPress`,
`onMove`, `selectDecoration`, `resizeHandle` and `dragDecoration` on `FiggyBoundedChart`) follow
the route above and name items as `"annotation_<n>"`.

## SVG and PDF export

`export_svg` / `export_pdf` (and the radial
`export_svg` / `export_pdf`) write the document a PNG export of
the same arguments draws ([#48](https://github.com/shim9610/figgy/issues/48)).
Every element a user can select or drag is in the file where it is drawn: titles, axes, tick labels, axis titles, legend,
colourbar, polar chrome, annotations, and on the radial chart its title,
labels and leader lines. Picked highlights and value labels are part of the
data image of their panel group. A series defined by its document alone,
with no registered columns (an energy-level diagram), is written as vector
parts, its picked row included, between the image of the data under it and
the value labels over it
([#234](https://github.com/shim9610/figgy/issues/234)). Overlays and subplots export as on screen:
the parts each panel draws below its data and the data first, then the
parts drawn above, with the annotation overlay above the parent area's
decorations.

The exported file is a static snapshot of the document at the time of the
call: it has no hover, selection or drag, so edit the model, then export
again. No selection box is drawn, as in the
Cartesian PNG export; the radial export also draws none (its PNG draws the
selected decoration's box) and draws every inside label above every slice.
A chart with a streamed source is rejected.

## Area fill and step lines on Cartesian line series

A Cartesian line series can fill the area under its line or between its line
and another series (`DataLineStyleConfig.fill`) and connect its samples with
step pieces (`DataLineStyleConfig.interpolation`); see the
[configuration reference](https://github.com/shim9610/figgy/blob/master/crates/renderer/CONFIG.md#area-fill-and-step-lines).
Interaction contracts:

- The fill is a property of the line and picks as part of it. `ChartMut::pick`
  and `ChartMut::pick_data` (`pickPoint` and `pickData` in the WASM wrapper)
  hit a fill only where the cursor lies inside a trapezoid it paints
  (distance zero), and resolve the hit to the line's samples: the filled
  segment's nearer endpoint, by the stepped-path rule below. Every fill is
  drawn before every series body, so a fill loses every tie to a stroke, a
  marker or an error bar, and among fills the later series wins. A fill whose
  colour has zero alpha paints nothing and does not pick. Streamed series
  have no fill. The picked-point ring and the typed selection overlay are
  drawn after every fill and every body, so a fill never covers a highlight.
  Selecting the series selects its fill.
- A pick on a stepped line walks the same axis-aligned pieces the line draws.
  The nearest piece wins and the result snaps to the nearer source index by
  position along the stepped path, so a hit on a riser still names one of the
  two samples it joins; the straight chord between two samples is not
  pickable in a step mode. `StepMid` places its riser at the data-space
  midpoint for picking as for drawing.
- Editing `fill`, `fill_color` or `interpolation` is a series declaration
  change: it moves the data revision (like any `render_type` edit), leaves
  the view and selection revisions alone and keeps the registered columns.
- The legend mark of a filled series carries a band in the fill colour under
  its rule; `series_symbol_segments` emits it and `RichSegment.rule_band`
  stores it, inside the fixed-width symbol field, so legend hit bounds do not
  change.
- A legend symbol names the series it stands for (`RichSegment.series_id`,
  set by `series_symbol_segments`). `update_legend_symbols_preserving_text`,
  `legend_entry_of_series` and `legend_entry_series_id` pair entries with
  series by that id, so reordering series, or a series without an entry,
  never moves a mark to another entry's text. A symbol without
  `series_id`, from an older document, pairs by position and names its
  series once it is restyled.

## Feynman diagrams

A Feynman series ([#234](https://github.com/shim9610/figgy/issues/234)) is
picked where it is drawn, as an energy-level series is: a typed data pick answers
`PickedData::FeynmanVertex`, `FeynmanPropagator` or
`FeynmanLabel { part, index }`, labels over markers over lines, and nothing
inside a break gap or outside the plot. A vertex answers within the pick
distance of its marker, and there it wins over the lines that meet at it,
within a third of a line between the markers, so a leg end without a
marker picks and a short line still picks in its middle; every other part
competes by distance. A layout that fails is the pick's error. The picked
part is drawn in the series' `style.picked` colour, `width_extra_px` wider;
a picked label is boxed. `step_selection` walks the vertices or the
propagators by `dx` and the Feynman series by `dy`; a label does not step.
`chart_mut(chart).drag_feynman(series_id, hit, dx, dy)` drags a
`FeynmanHit` in the series' panel space: `Vertex(i)` moves a vertex through
the axes, committing the whole layout on the first drag so no other vertex
moves; `Propagator(i)` sets a line's bend to the arc through its moved
middle. A label moves in logical pixels through the value-label drag,
`FeynmanSeries::drag_label` on the host's series, and `drag_feynman`
refuses it. The web wrapper's `pressFeynman` starts these drags, a label's
through the same pointer as `pressValueLabel`. These drags are general
chart calls, so a Feynman series lives on a general chart or a subplot: a
monotonic chart refuses one (`RuleKind::MonotonicFeynman`, [API.md](API.md#entry-points-and-input-contracts)). See
[Feynman diagrams](FEYNMAN.md).

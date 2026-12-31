# Biology and genomics charts

[한국어 사용법](#한국어-사용법)

figgy 0.20 adds the parts that biology and genomics charts need and, on top
of them, one-call builders for the common charts. This guide lists each part:
what it draws, the data it takes, the Rust types that hold it, the Cargo
feature that compiles it and the example that draws it. The field-level
reference is the rustdoc of each type, and the JSON form is in
[SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md).
The pictures are in the
[science gallery](https://github.com/shim9610/figgy/blob/master/crates/renderer/gallery/science.md).

The rules of the other charts hold here too:

- **The host computes the data.** p values, densities, survival steps,
  clusterings, tree topologies, layouts of a network, cell outlines and
  contact counts are the host's. The renderer only places and colours them
  (`CLAUDE.md` rule 1): a genomic axis adds a segment's start to a position,
  a tree is laid out from its parent column, a Sankey diagram stacks the
  links it is given.
- **Per-point data enters through `ColumnSource`** and lives once, in the
  GPU column pool. The new kinds of data (trees, flows, fish clones, ragged
  polygons, row sets) are new column kinds of the same pool, each with its
  own `upsert_*` call; nothing is copied on the CPU.
- **No count limits** on rows, segments, nodes, edges, polygons, vertices,
  tracks or channels (rule 10). The cost that grows with the data is
  measured in the examples and benches, never capped.
- **Streamed sources are refused** with an explicit error (rule 8).
- **Every interaction works**: hover, picks, `step_selection`, the picked
  highlight, decoration drags, PNG at 1x and 2x, SVG and PDF where the
  family has vector marks, serialization and the WASM page.

## Cargo features

Every part below is on by default. A build that turns one off compiles none
of its drawing, picking or shaders and refuses its series by name
(`RuleKind::FeatureDisabled`); documents that name it still parse. See
[API.md](API.md#cargo-features) for the whole list.

| Feature | Part |
|---|---|
| `genomic` | Genomic coordinate axes and segment columns |
| `hierarchy` | Trees, dendrograms, fish and Muller plots |
| `tracks` | Tracks docked beside a plot or round a polar chart |
| `tile_matrix` | Tile matrices: oncoprints, clustered heatmaps, dot plots, UpSet and alignments |
| `ribbon` | Ribbons and arcs between intervals, Sankey and chord diagrams |
| `polygon` | Polygon series from ragged columns |
| `network` | Edge series between the rows of a node series |
| `sequence` | Letter glyphs (sequence logos, alignment letters) |
| `field` | Heatmaps (Hi-C, PAE) and channel images (fluorescence) |
| `region_select` | Lasso and box selection |
| `bio` | The one-call builders (`figgy_renderer::bio`) |

## Genomic coordinate axes

<img src="https://raw.githubusercontent.com/shim9610/figgy/master/crates/renderer/assets/gallery-manhattan.png" width="480" alt="Manhattan plot on a genomic axis">

An axis made of named segments (chromosomes, contigs, scaffolds) laid end to
end (#645). The host gives the segment table as configuration and, per
series, a segment column next to each position column: the form VCF, BED
and GWAS tables already have. Row `i` is drawn at
`start(segment[i]) + position[i]`; the starts live only in GPU memory.

```rust,ignore
use renderer::genomic::{GenomicAxis, GenomicSegment};

let axis = GenomicAxis::new(vec![
    GenomicSegment::new("chr1", 248_956_422.0),
    GenomicSegment::new("chr2", 242_193_529.0),
])
.with_gap_fraction(0.004);
chart.config_mut().bottom_x.genomic = Some(axis);
let snps = SeriesConfig::scatter("snps", "pos", "logp")
    .with_x_segment_column(Some("chr".into()));
```

- `AxisOptions::genomic: Option<GenomicAxis>`, and
  `SeriesConfig::x_segment_column` / `y_segment_column`.
- `GenomicAxis::order` reorders or hides segments without an upload;
  `rows` stacks genomes as rows (linear synteny, #668); `compress` narrows
  the spans between kept intervals (sashimi plots, #670); `row_scale`
  shares or fills the width of stacked rows.
- Scatter, line, fill and range bar series take segment columns; a polar
  chart's angle axis winds the genome once round the circle (Circos).
- When the view is inside one segment the axis ticks base-pair positions.
- Examples: [manhattan_qq.rs](examples/manhattan_qq.rs),
  [genome_tracks.rs](examples/genome_tracks.rs),
  [comparative_genomics.rs](examples/comparative_genomics.rs),
  [circos.rs](examples/circos.rs).
- Rustdoc: `renderer::genomic`
  ([source](https://github.com/shim9610/figgy/blob/master/crates/model/src/genomic.rs)).

## Trees and dendrograms

<img src="https://raw.githubusercontent.com/shim9610/figgy/master/crates/renderer/assets/gallery-phylo-tracks.png" width="480" alt="Dated phylogeny with annotation tracks">

A tree series (#646) draws a rooted tree or a forest: a phylogram, a
cladogram or a clustering dendrogram. The topology is a tree column: one row
per node in pre-order, each its parent's row or `TREE_ROOT`.

```rust,ignore
use renderer::{DataRenderType, SeriesConfig, TreeSource};
use renderer::hierarchy::TreeSeries;

r.upsert_tree("tree", &TreeSource { parent: &parents })?;
r.add_column("distance", &distances)?;
let tree = SeriesConfig::new(
    "tree", "distance", "tree",
    DataRenderType::Tree(TreeSeries::new(edge_style)),
);
```

- `TreeSeries`: `shape` (elbow or slanted), `depth` (distance or
  topology), `depth_axis`, `align_tips`, `nodes`, `collapsed` clades as
  wedges, `node_colors` by a code column (#664), `tip_leaders` (#664).
- The `r`-th leaf in row order sits at `r` on the leaf axis, so a heatmap
  or track in the same order lines up with the leaves. On a polar chart the
  tree is circular.
- A pick reports the node; the picked node's subtree is highlighted.
- Examples: [phylo_tree.rs](examples/phylo_tree.rs) (with tracks),
  [bio_matrices.rs](examples/bio_matrices.rs), `clustered_heatmap`.
- Rustdoc: `renderer::hierarchy`
  ([source](https://github.com/shim9610/figgy/blob/master/crates/model/src/hierarchy.rs)).

## Tracks docked beside a plot

A subplot with `Subplot::dock = Some(TrackDock::new(parent, side,
thickness))` is a track (#647): an annotation strip, a bar track or a
dendrogram that spans its parent's plot exactly along one side and follows
it through every resize, drag and export. Tracks on one side stack outwards;
the parent's axis, ticks and title are drawn past them. On a polar chart
`DockSide::Outer` and `DockSide::Inner` dock a ring round the parent's ring
or inside its hole (#666, Circos rings).

A dock needs the link of the shared axis (`link_y` on the left and right,
`link_x` on the top and bottom). Examples: the oncoprint, clustered heatmap
and UpSet in [bio_matrices.rs](examples/bio_matrices.rs),
[phylo_tree.rs](examples/phylo_tree.rs), [circos.rs](examples/circos.rs).

## Tile matrices

<img src="https://raw.githubusercontent.com/shim9610/figgy/master/crates/renderer/assets/gallery-oncoprint.png" width="480" alt="Oncoprint">

A tile matrix series (#648) draws a glyph in each cell of two categorical
axes from a table of glyphs and a glyph code column: oncoprints (several
alterations in one cell), clustered heatmaps, single-cell dot plots (a size
map, `TileSizeMap`), UpSet membership matrices and multiple sequence
alignments. `TileShape::Rect`, `Marker(..)` or `Letter(char)` (with the
`sequence` feature, the bundled face's outlines). Both axes'
`category_order` places the host's sort.

```rust,ignore
use renderer::data_config::{TileGlyph, TileMatrixSeries};

let onco = TileMatrixSeries::new(glyphs)
    .with_glyph_column(Some("onco.glyph".into()))
    .with_background(Some(Color::from_rgb8(222, 222, 222)))
    .with_cell_gap([1.5, 3.0]);
```

Examples: [bio_matrices.rs](examples/bio_matrices.rs),
[sbs96.rs](examples/sbs96.rs), [sequence_logo.rs](examples/sequence_logo.rs).

## Ribbons, arcs, Sankey and chord diagrams

<img src="https://raw.githubusercontent.com/shim9610/figgy/master/crates/renderer/assets/gallery-sankey.png" width="480" alt="Sankey diagram">

A ribbon series (#649) joins two intervals per row with a band or an arc
stroke, on rectangular, polar and genomic axes: synteny links, structural
variants, splice junctions. `RibbonEnd::new(start, end, lane)` names each
end's columns (and, on a genomic axis, `with_segment`); `RibbonMode::Band`
or `Stroke`; `with_weight`, `with_color_map`, `with_outline`,
`with_curvature`, `with_arc_side`.

Sankey (#678) and chord (#677) diagrams draw a flow column:
`r.upsert_flow(id, &FlowSource { from, to, weight })` registers one link per
row, `RibbonSeries::flow_nodes(..)` draws the nodes with a
`FlowLayout::Sankey` or `FlowLayout::Chord` layout, and
`RibbonSeries::flow_links(..)` the links. The renderer stacks the given
links inside their nodes; it computes no flow.

Examples: [comparative_genomics.rs](examples/comparative_genomics.rs),
[flow_charts.rs](examples/flow_charts.rs), [circos.rs](examples/circos.rs).
Rustdoc: `renderer::ribbon`
([source](https://github.com/shim9610/figgy/blob/master/crates/model/src/ribbon.rs)).

## Polygons, fish and Muller plots

<img src="https://raw.githubusercontent.com/shim9610/figgy/master/crates/renderer/assets/gallery-spatial-cells.png" width="480" alt="Segmented cells as polygons">

A polygon series (#650) fills many polygons from a ragged column: the
series' x column holds every vertex's x, one group per polygon
(`r.upsert_ragged(id, &RaggedSource { values, offsets })`), and the y column
every vertex's y. A NaN vertex starts another ring; rings fill by the
even-odd rule, so holes work. Colour singly, by value through the colour
bar or by category (`PolygonColor`), with an optional outline. Cell
boundaries, ideogram bands and regions.

A fish series (#674) draws clones over time as a fish plot or a Muller plot
(`FishLayout`): `r.upsert_fish(id, &FishSource { rows, times })` takes one
row per clone in pre-order, its parent and its fraction at each time. The
renderer lays the clones out; the fractions are the host's.

Examples: [spatial_omics.rs](examples/spatial_omics.rs),
[ideogram.rs](examples/ideogram.rs), [fish_plot.rs](examples/fish_plot.rs),
[polygon_bench.rs](examples/polygon_bench.rs) (cost).

## Networks

<img src="https://raw.githubusercontent.com/shim9610/figgy/master/crates/renderer/assets/gallery-pathway.png" width="480" alt="Pathway network">

Nodes are a scatter series; interactions are an edge series (#669) that
names it. The edge series' x and y columns hold each edge's source and
target node rows, so an edge costs its two row numbers and the positions are
stored once, in the node columns. Each edge is cut at its nodes' markers,
with an optional arrow or bar head, a bend, and colour and width maps.

```rust,ignore
use renderer::{DataRenderType, EdgeHead, EdgeSeries, SeriesConfig};

let activations = SeriesConfig::new(
    "activates", "act.source", "act.target",
    DataRenderType::Edges(EdgeSeries::new("proteins", ink, 1.6).with_head(EdgeHead::Arrow)),
);
```

The layout is the host's. Example: [pathway_network.rs](examples/pathway_network.rs)
(a 30-protein pathway and a 283,000-edge interactome). Rustdoc:
`renderer::network`
([source](https://github.com/shim9610/figgy/blob/master/crates/model/src/network.rs)).

## Images and matrices

<img src="https://raw.githubusercontent.com/shim9610/figgy/master/crates/renderer/assets/gallery-fluorescence.png" width="480" alt="Multichannel fluorescence image">

- **Multichannel fluorescence** (#662): `SeriesConfig::channel_image(id, x,
  y, channels)` with one `ImageChannel::new(matrix, color, window)` per dye,
  each through its own window and gamma, added. A window, gamma, colour or
  visibility edit uploads no pixel.
  [fluorescence_channels.rs](examples/fluorescence_channels.rs).
- **Hi-C contact maps** (#663): a heatmap; `FieldProjection::Diagonal`
  turns it 45° so the diagonal lies along the genomic axis.
  [hic_contact_map.rs](examples/hic_contact_map.rs).
- **PAE matrices** (#667): a heatmap linked to a cartoon through a row set.
  [alphafold_pae.rs](examples/alphafold_pae.rs).
- **Heat map cells**: borders, gaps (one width per gap) and outlined cells
  for clustered heatmaps; see the changelog.

## Tables beside the plot

`TableAnnotation` (with `TableLine` and `TableStyle`) draws rows of text
aligned to the data under or beside the plot: a Kaplan-Meier
number-at-risk table, the estimate and weight columns of a forest plot.
`ExtraTick` puts ticks at chosen values with text of their own.
Example: [survival_forest.rs](examples/survival_forest.rs).

## Linked, lasso and box selection

<img src="https://raw.githubusercontent.com/shim9610/figgy/master/crates/renderer/assets/gallery-linked-qc.png" width="480" alt="Rows selected in one chart highlighted in another">

The renderer exports and imports row sets; the host wires the charts (#651).

```rust,ignore
use renderer::RowSetSource;

let rows: Vec<u32> = r.chart(embedding)?.selected_rows("cells")?.collect();
r.upsert_row_set("linked", &RowSetSource { rows: &rows })?;
qc_series.highlight_rows = Some("linked".into());
```

- `ChartRef::selected_rows(series)` yields the rows a series has selected,
  without allocating. `Renderer::upsert_row_set` registers them as a `u32`
  column (any order, duplicates allowed), `remove_row_set` frees it, and
  `SeriesConfig::highlight_rows` draws them as the picked selection draws.
- `ChartMut::select_region(RegionSelectRequest::new(series,
  SelectionRegion::Lasso(&path) | SelectionRegion::Box([x0, y0, x1, y1]),
  panel, scale))` tests every row of one series against a region on the
  GPU (#684) and resolves to a `RowSelection`: a bit mask the host owns,
  with `contains`, `rows`, `step` and `combine` (`SelectionMode::Replace`,
  `Add`, `Subtract`, `Intersect`). A `RowSelection` uploads as a row set.
  The cost grows with rows times vertices and is not capped.
- egui_figure has lasso and box drags (`DragAction::Lasso`,
  `DragAction::BoxSelect`); the web page has `selectRegion`,
  `upsertRowSet` and `selectedRows`.
- Examples: [linked_selection.rs](examples/linked_selection.rs),
  [alphafold_pae.rs](examples/alphafold_pae.rs).

## One call per chart: `figgy_renderer::bio`

Each builder takes the ids of columns the host has registered and a few
options, and `build(&renderer, width, height)` returns `(Chart,
Vec<SeriesConfig>)`: a placed document (`LayoutState::Fixed`) that
registers, draws, picks, edits and exports with every other call. A builder
computes no data, reads only the columns' cached statistics to choose
ranges, copies nothing and adds no shader. A column that is not registered
is `UnknownColumn`; a streamed one is refused with
`RuleKind::StreamedBioChart`.

```rust,ignore
let (chart, series) = renderer::bio::Volcano::new("fold", "logp")
    .with_class("class")
    .build(&r, 1000, 800)?;
let id = r.register_chart(chart.config().clone(), series)?;
```

| Builder | Chart | Also needs |
|---|---|---|
| `Volcano`, `MaPlot` | Volcano and MA plots | |
| `Manhattan`, `QqPlot` | GWAS Manhattan and QQ plots | `genomic` (Manhattan) |
| `PaeMatrix`, `PlddtStructure` | AlphaFold PAE and pLDDT | `field`, `molecule` |
| `KaplanMeier`, `ForestPlot`, `SwimmerPlot`, `SpiderPlot` | Clinical charts | `bar` (forest, swimmer) |
| `Embedding`, `RidgelinePlot`, `Biplot` | Expression charts | `vector` (biplot loadings) |
| `MutationLollipop`, `MirrorSpectrum` | Protein variants, MS/MS | |
| `Sbs96`, `SequenceLogo` | Mutational spectra, motifs | `bar`, `sequence` |
| `Oncoprint`, `UpSet`, `DotPlot`, `ClusteredHeatmap`, `Msa` | Matrices | `tile_matrix`, `tracks`, `hierarchy` |
| `GenomeTracks`, `Karyotype`, `LinearSynteny`, `GenomeDotPlot`, `Circos`, `HicMap` | Genome views | `genomic`, `ribbon`, `tracks`, `polygon`, `field` |
| `FluorescenceImage`, `SpatialOmics`, `Trajectory`, `PseudotimeTrends` | Cell images and trajectories | `field`, `polygon` |
| `Phylogeny`, `PathwayNetwork` | Trees with tip tracks, networks | `hierarchy`, `tile_matrix`, `tracks`, `network` |

**Class columns.** A builder that colours rows by group (`Volcano` and
`MaPlot`, `Embedding`, the sample strips of `ClusteredHeatmap`, and the other
builders taking a `classes` list) reads a class column of codes `0, 1, 2, …`
that the host writes, and a `Vec<Class>`: code `k` draws in `classes[k]`'s
colour and takes its label in the legend, and the legend lists the classes in
that order. The pairing is by position only, so build the codes and the list
from one table:

```rust,ignore
use renderer::bio::Class;

let names = ["tumor", "normal"]; // the order of the codes and of the legend
let classes = vec![
    Class::new("Tumor", tumor_color),   // code 0
    Class::new("Normal", normal_color), // code 1
];
let codes: Vec<u32> = groups.iter()
    .map(|g| names.iter().position(|n| n == g).unwrap() as u32)
    .collect();
r.add_column("strip.group", &codes)?;
```

A builder with default classes says their codes in its docs: `Volcano` and
`MaPlot` read 0 as up, 1 as down and 2 as not significant.

The browser page has one call per builder (`page.setVolcano(id, { fold,
log_p, class })` and the others) behind the web `bio` feature; see the
[web README](https://github.com/shim9610/figgy/blob/master/crates/web/README.md).

## 한국어 사용법

figgy 0.20은 생물학·유전체 차트에 필요한 부품과, 그 위에서 자주 쓰는 차트를 한 번에 만드는
빌더(`figgy_renderer::bio`)를 더합니다. 값은 모두 호스트가 계산하고(p값, 밀도, 생존 곡선,
군집, 계통수 구조, 네트워크 배치, 세포 윤곽, 접촉 빈도), 렌더러는 그 값을 놓고 칠하기만 합니다.
데이터는 `ColumnSource`로 들어와 GPU 컬럼 풀에 한 번만 저장되며, 행·구간·노드·간선·다각형·
트랙·채널 수에 제한이 없습니다. 스트리밍 원본은 명시적 오류로 거부합니다.

| 부품 | 내용 | 기능 | 예제 |
|---|---|---|---|
| 유전체 좌표축 | 염색체를 이어 붙인 축, 시리즈마다 구간 컬럼(`x_segment_column`) | `genomic` | `manhattan_qq`, `genome_tracks` |
| 트리·덴드로그램 | 부모 컬럼(`upsert_tree`)으로 그리는 계통수·군집 트리 | `hierarchy` | `phylo_tree` |
| 도킹 트랙 | 플롯 옆이나 극좌표 고리 둘레에 붙는 서브플롯(`TrackDock`) | `tracks` | `bio_matrices`, `circos` |
| 타일 행렬 | 온코프린트·군집 히트맵·도트 플롯·UpSet·서열 정렬 | `tile_matrix` | `bio_matrices` |
| 리본·호, 생키·코드 | 두 구간을 잇는 띠와 호, 흐름 컬럼(`upsert_flow`) | `ribbon` | `comparative_genomics`, `flow_charts` |
| 다각형·피시·뮐러 | 비정형 컬럼(`upsert_ragged`)의 다각형, 클론 비율(`upsert_fish`) | `polygon`, `hierarchy` | `spatial_omics`, `fish_plot` |
| 네트워크 | 노드 산점 시리즈의 행을 잇는 간선 시리즈 | `network` | `pathway_network` |
| 다채널 형광·Hi-C·PAE | 채널 이미지, 45° 회전 히트맵 | `field` | `fluorescence_channels`, `hic_contact_map`, `alphafold_pae` |
| 연결·올가미 선택 | 행 집합(`upsert_row_set`, `highlight_rows`), `select_region` | `region_select` | `linked_selection` |
| 바이오 빌더 | 등록한 컬럼 id로 차트 한 번에 만들기 | `bio` | 위 표 |

**분류 컬럼.** 행을 무리별로 칠하는 빌더(`Volcano`·`MaPlot`, `Embedding`, `ClusteredHeatmap`의
샘플 띠, 그 밖에 `classes` 목록을 받는 빌더)는 호스트가 쓴 `0, 1, 2, …` 코드 컬럼과
`Vec<Class>`를 읽습니다. 코드 `k`는 `classes[k]`의 색으로 그리고 범례에서 그 이름을 쓰며, 범례도 이
순서로 나열합니다. 둘은 위치로만 짝지어지므로 코드와 목록을 한 표에서 만드세요(위 영문 예제).
기본 분류가 있는 빌더는 문서에 코드를 적어 둡니다. `Volcano`와 `MaPlot`은 0을 증가, 1을 감소,
2를 유의하지 않음으로 읽습니다.

빌더는 데이터를 계산하거나 복사하지 않고 셰이더도 더하지 않습니다. `build(&renderer, 너비,
높이)`가 돌려주는 `(Chart, Vec<SeriesConfig>)`는 다른 차트와 같은 방법으로 등록·그리기·선택·
편집·내보내기를 합니다. 그림은
[과학 갤러리](https://github.com/shim9610/figgy/blob/master/crates/renderer/gallery/science.md)에,
JSON 형식은 [SCHEMA.md](https://github.com/shim9610/figgy/blob/master/crates/web/SCHEMA.md)에 있습니다.

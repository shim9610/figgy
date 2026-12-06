# Molecules

Two series draw molecules on a 3D chart: the molecule series (atoms and
bonds, below) and the cartoon series (the backbone trace of proteins and
nucleic acids, [Cartoon](#cartoon)).

A molecule series draws atoms as spheres and the bonds between them as
cylinders in the box of a 3D chart (`Config.view_3d`, [SURFACE.md](SURFACE.md)),
as ball-and-stick, spacefill or licorice: `DataRenderType::Molecule(MoleculeSeries)`
([#560](https://github.com/shim9610/figgy/issues/560)). The spheres and
cylinders are impostors: each is a quad facing the eye, and its fragment
shader casts the eye ray through the pixel, intersects the sphere or the
cylinder, shades the hit with the shared material's lighting and writes the
hit's depth. Spheres and bonds therefore cut through each other, and through the
surfaces, markers, lines and arrows of the same 3D chart, exactly.

The host supplies every value the reader reads as data: the atom
coordinates, the elements, any chain, residue or value columns, and the
bonds. The renderer never infers a bond from distances and never parses a
file format (PDB, mmCIF): a host reads the file and uploads its columns.
The renderer computes appearance only: the sphere and cylinder surfaces, the
colour of an element, a chain or a residue, the colour mapping of a value,
the radii the representation draws, shading and the picked highlight, in
the shader on every draw. Nothing per atom or bond is stored on the CPU.

## Input

| Column | Role |
|---|---|
| `x_column`, `y_column`, `z_column` | The atom centres, one row per atom, in data units on `bottom_x`, `left_y` and `right_y`. |
| `MoleculeSeries::elements` | The atomic number of each atom (1 hydrogen, 6 carbon, 8 oxygen, ...). It picks the atom's colour (CPK) and its van der Waals radius. |
| `radius` (optional) | A radius per atom in data units, in place of the element's. A row that is not a positive number keeps the element's. |
| `chain`, `residue` (optional) | Integer ids the `Chain` and `Residue` colour modes read. |
| `value` (optional) | A value per atom, mapped through `Config.colorbar` by the `Value` colour mode. |
| `MoleculeBonds::from`, `MoleculeBonds::to` | Two atom index columns, one row per bond: bond `b` joins atom `from[b]` and atom `to[b]`. |
| `MoleculeBonds::order` (optional) | The bond order: 2 and 3 draw two or three thinner cylinders side by side; any other value draws one. |

Every column enters through `ColumnSource` and stays in the GPU column pool.
A bond endpoint is read as the integer `hi + lo` of its pool pair, which is
exact over the whole `u32` range when the source writes the split, as
`Vec<u32>`, a saved document and the WASM wrapper do. Registration checks
each endpoint column's statistics (smallest and largest value) against the
atom rows and refuses a column outside them (`RuleKind::MoleculeBondIndex`);
the draw skips a bond whose endpoint is not finite, not an integer, or past
the last atom.

```rust,no_run
use renderer::{
    Chart, Config, DataRenderType, MoleculeBonds, MoleculeColor, MoleculeRepresentation,
    MoleculeSeries, MoleculeStyle, Renderer, SeriesConfig, View3d,
};

fn draw(renderer: &mut Renderer) -> Result<(), Box<dyn std::error::Error>> {
    // A water molecule: the host's coordinates, elements and bonds.
    renderer.add_column("ax", &vec![0.0, 0.76, -0.76])?;
    renderer.add_column("ay", &vec![0.0, 0.59, 0.59])?;
    renderer.add_column("az", &vec![0.0, 0.0, 0.0])?;
    renderer.add_column("el", &vec![8.0, 1.0, 1.0])?;
    renderer.add_column("from", &vec![0u32, 0])?;
    renderer.add_column("to", &vec![1u32, 2])?;

    let mut config = renderer::default::default_config();
    for axis in [&mut config.bottom_x, &mut config.left_y, &mut config.right_y] {
        axis.min = -1.5;
        axis.max = 1.5;
    }
    config.set_view_3d(Some(View3d::default()));
    let water = SeriesConfig::new(
        "water",
        "ax",
        "ay",
        DataRenderType::Molecule(
            MoleculeSeries::new("el")
                .with_bonds(Some(MoleculeBonds::new("from", "to")))
                .with_style(Some(
                    MoleculeStyle::new()
                        .with_representation(MoleculeRepresentation::BallAndStick)
                        .with_color(MoleculeColor::Element),
                )),
        ),
    )
    .with_z_column(Some("az".into()));
    let _chart = Chart::new(config);
    let _series = vec![water];
    Ok(())
}
```

`SeriesConfig::molecule(id, x, y, z, elements)` (helpers) builds the same
series without bonds.

## Rules

- A molecule is drawn in the box of a 3D panel and names its `z_column`
  (`MoleculeNeedsView3d`, `MoleculeWithoutZColumn`).
- Its box axes are linear (`MoleculeAxisScale`): a radius is a length in
  data units. Radii are measured on `bottom_x`. The spheres stay round
  whatever the axes, but the atom positions keep the molecule's shape only
  when the three axis spans are in the ratio of the box's sides
  (`View3d::box_aspect`), for example equal spans with
  `box_aspect: Some([1.0, 1.0, 1.0])`.
- The `Value` colour mode needs `Config.colorbar` (`MoleculeNeedsColorbar`);
  `Chain`, `Residue` and `Value` need their column (`MoleculeColorColumn`).
- A streamed column is refused at registration (`StreamedMolecule`, CLAUDE.md
  rule 8).
- There is no count limit on atoms, bonds or orders: every registered row is
  drawn. The only failure is at column registration, when the device cannot
  hold the column.

## Look

`MoleculeStyle` (`MoleculeStyle::new()` and `with_*`):

| Field | Default | Meaning |
|---|---|---|
| `representation` | `BallAndStick` | `BallAndStick`: spheres at `atom_scale` times each radius joined by cylinders of `bond_radius`. `Spacefill`: spheres of the full radius, no bonds. `Licorice`: cylinders of `bond_radius` with spheres of the same radius as round caps. |
| `color` | `Element` | `Element` (CPK colours), `Chain`, `Residue` (a colour per integer id, spread around the hue circle), `Value` (through the colour bar), `Uniform(Color)`. Each half of a bond takes its atom's colour. |
| `atom_scale` | 0.25 | The fraction of the radius a ball-and-stick sphere is drawn at, in `(0, 1]`. |
| `bond_radius` | 0.15 | The cylinder radius in data units (on `bottom_x`). |
| `material` | `Ceramic` | The shared material's lighting: each kind's diffuse level, specular highlight and sheen; `Flat` draws unlit discs. Its texture (grain, streaks, fibres, hatching), a small variation at an impostor's size, is left out. |
| `gloss` | 0.5 | The specular strength, in `0..=1`. |
| `emphasis_brightness` | 0.25 | The brightness the picked atom or bond gains, in `0..=1`. |

The representation, the colour mode and the scales are uniform data read by
one shader entry each: changing them compiles nothing.

## Picking and selection

A molecule is picked through the registered chart's pick (#381): the ink at
the cursor decides which series is hit, and the series' nearest datum
answers.

- **Atoms** are picked as the 3D chart's markers are, by the distance in
  pixels from the cursor to each projected atom centre (the cursor ray's
  distance to the centre). A point pick (`ChartMut::pick`) and a typed pick
  (`ChartMut::pick_data`) answer `PickedData::Point { point_index }` with
  the atom's row.
- **Bonds** are picked by the distance from the cursor to the projected part
  of the bond outside the balls at its ends, so a cursor over a ball answers
  its atom. The typed pick answers `PickedData::MoleculeBond { bond_index }`
  with the bond's row; the point pick answers atoms only.
- `PickedDataRef::Point` selects an atom and `PickedDataRef::MoleculeBond` a
  bond; `Config::step_selection` walks the atoms as points and the bonds by
  their rows (`dx`), and `dy` moves to the next molecule with bonds.
- The picked atom or bond is drawn brighter, ringed by an outline, in the
  frame's live highlight slot.

The bond pick kernel is compiled on the first pick of a molecule; nothing is
compiled for it before.

## Interactions

A molecule takes every interaction of a 3D chart: hover and click picks,
`step_selection`, the picked highlight, orbit and zoom of the camera,
decoration drag (title, legend, axes, tick labels, axis titles) and
plot-area drag and resize (the box moves and the molecule with it), the
annotation layer, PNG export at 1x and 2x, serialization round trips, the
SSOT invalidation of every style, column and camera edit, subplots (a 3D
subplot beside flat panels) and the WASM wrapper (`pickData` answers
`kind: "molecule_bond"`, `selectionDetails` reports an atom's coordinates
or a bond's atoms and order). Overlay layers are refused on every 3D chart
(`RuleKind::View3dOverlay`), so a molecule has none.

## Shaders and compilation

One small module is assembled with `wgsl_module!` from the shared fragments
(transform, style, the basic or full axis fragments, the projection the 3D
placement calls, the colour ramp, the material and the 3D projection) and
`data_render/molecule/`. There are two pipelines at most: the series'
atoms and bonds in the panel composite, one draw of quads, and the picked
atom or bond in the live highlight slot. The first is created when a 3D
panel first draws a molecule, the picked one when its selection first
names an atom or a bond; neither is prewarmed. In a browser they compile
in the background (the frame draws the rest of the chart meanwhile) and
the molecule appears once they are ready. The quads are not instanced (a
software rasterizer pays a fixed cost per instance), each bond is one
quad over the length between its atoms' spheres, and the impostors are lit
without the material's texture; the first-frame and first-pick
measurements are in
[ci/shader-compilation.md](https://github.com/shim9610/figgy/blob/master/ci/shader-compilation.md#molecules-560).

## Cartoon

A cartoon series draws the backbone trace of proteins and nucleic acids in
the box of a 3D chart: `DataRenderType::Cartoon(CartoonSeries)`
([#562](https://github.com/shim9610/figgy/issues/562)). Coil is a smooth
tube, a helix a flat ribbon or a cylinder, a β-strand a flat arrow, and a
nucleic-acid backbone a tube. Bases and ligands are a molecule series beside
it, for example licorice bases:

```rust
use renderer::{
    CartoonSeries, CartoonStyle, DataRenderType, MoleculeBonds, MoleculeRepresentation,
    MoleculeSeries, MoleculeStyle, SeriesConfig,
};
let cartoon = SeriesConfig::cartoon("protein", "ca_x", "ca_y", "ca_z", "ss").with_render_type(
    DataRenderType::Cartoon(
        CartoonSeries::new("ss")
            .with_chain(Some("chain".into()))
            .with_style(Some(CartoonStyle::new())),
    ),
);
let bases = SeriesConfig::molecule("bases", "bx", "by", "bz", "element").with_render_type(
    DataRenderType::Molecule(
        MoleculeSeries::new("element")
            .with_bonds(Some(MoleculeBonds::new("from", "to")))
            .with_style(Some(
                MoleculeStyle::new().with_representation(MoleculeRepresentation::Licorice),
            )),
    ),
);
```

### Input

| Column | Role |
|---|---|
| `x_column`, `y_column`, `z_column` | The trace atom of each residue (Cα for an amino acid, P or C4′ for a nucleotide), one row per residue in chain order. |
| `CartoonSeries::structure` | The secondary structure of each residue as a `SecondaryStructure` code: 0 coil, 1 helix, 2 strand, 3 nucleic (`SecondaryStructure::code`). Any other value draws as coil. |
| `chain` (optional) | An integer chain id per residue. Two consecutive rows of different chains are not joined: each chain ends in a cap. Without it every row is one chain. |
| `residue` (optional) | An integer id the `Residue` colour mode reads. |
| `value` (optional) | A value per residue, mapped through `Config.colorbar` by the `Value` colour mode. |

The host assigns the secondary structure, from the file's HELIX and SHEET
records, DSSP or another tool; the renderer never assigns it. A row whose
coordinates are not finite, or lie outside the box, is not drawn, and the
trace does not join across it.

The renderer computes appearance only, in the vertex shader on every draw:
the spline through the trace (Catmull-Rom, interpolation as a line
series'), the frame of each cross-section from the local trace shape, and
the sections. The frame's normal is the discrete curvature
`P(i-1) + P(i+1) - 2 P(i)`: on a strand it is the pleat normal (its sign
alternates along the strand and is turned to agree between neighbours), on
a helix it points to the axis. A helix ribbon blends its rows' curvatures
as they are, so its broad face stays turned out from the axis along the
whole helix (a turned sign would swing it edge-on between rows 100°
apart). A
strand's pleat is smoothed out of the spline (each strand row moves by a
quarter of its curvature), so a strand is a flat arrow; a helix drawn as a
cylinder runs along the local axis (each helix row moves by 0.426 of its
curvature, the axis of an ideal α-helix). Nothing per residue or vertex is
stored on the CPU.

### Look

`CartoonStyle` (`CartoonStyle::new()` and `with_*`), lengths in data units
on `bottom_x`:

| Field | Default | Meaning |
|---|---|---|
| `helix` | `Ribbon` | `Ribbon`: a flat ribbon along the trace. `Cylinder`: a cylinder about the helix axis. |
| `color` | `Structure` | `Structure` (helix red, strand yellow, coil light grey, nucleic orange), `Chain`, `Residue` (a colour per integer id), `Value` (through the colour bar), `Uniform(Color)`. A residue's span takes its colour. |
| `tube_radius` | 0.3 | The coil tube's radius. |
| `ribbon_width`, `ribbon_thickness` | 1.6, 0.4 | A helix ribbon's and a strand's section. |
| `arrow_width` | 2.6 | A strand arrowhead's width at its base; the head narrows to the tube over the strand's last residue. |
| `cylinder_radius` | 2.0 | A helix cylinder's radius. |
| `nucleic_radius` | 0.8 | The nucleic-acid backbone tube's radius. |
| `material`, `gloss`, `emphasis_brightness` | `Ceramic`, 0.5, 0.25 | As a molecule's: the shared material's lighting without its texture, the specular strength, the picked residue's brightening. |

A cartoon whose widest section spans under two output pixels (a large
structure seen whole) is drawn at a thin level of detail: each residue a
band across the view along the same spline, at least a pixel wide. At that
size the sections' shapes cover no more pixels than the band; the level is
chosen from the camera and the axes (a display parameter), never from the
data.

### Rules, picking and interactions

- A cartoon needs a 3D panel, a `z_column` and linear box axes
  (`CartoonNeedsView3d`, `CartoonWithoutZColumn`, `CartoonAxisScale`), its
  structure column (`CartoonStructure`), the column of its colour mode
  (`CartoonColorColumn`) and a colour bar for value colours
  (`CartoonNeedsColorbar`). A streamed column is refused
  (`StreamedCartoon`, rule 8). There is no count limit on residues or
  chains.
- A residue is picked by the distance from the cursor to its piece of the
  projected trace (from the midpoint with the previous residue through its
  trace atom to the midpoint with the next, never across a chain), through
  the molecule bond kernel's trace mode; the ink at the cursor decides the
  hit. Both picks answer `PickedData::Point { point_index }` with the
  residue's row; `PickedDataRef::Point` selects one, `step_selection` walks
  the residues, and the picked residue's span is drawn brighter with a rim
  outline in the live highlight slot.
- A cartoon takes every interaction of a 3D chart, as a molecule does
  (above), and the WASM wrapper (`selectionDetails` reports a residue's
  coordinates). Overlay layers are refused on 3D charts.

### Shaders and compilation

One small module (`data_render/cartoon/`, with
`molecule/molecule_shared.wgsl` shared with the molecule module) and two
pipelines at most: the residues in the panel composite and the picked
residue in the live slot, created only when a 3D panel draws a cartoon,
never prewarmed, compiled in the background in a browser. The
cross-section is a branch on each residue's code, so no pipeline exists per
structure or style. A residue is 156 synthetic vertices (nine own
sections of twelve vertices, from `t = -1/2` to `+1/2`, and the sections
that join it to its neighbours) drawn through one fixed index buffer, the
grid's topology for 420 residues, the same for every trace, in draws of
420 residues: each vertex
is shaded once, there is no instancing, and there is no count limit. The
band that joins two residues is drawn only where the section changes (a
helix's or strand's end, an arrowhead's base) or a chain starts or ends. Measurements:
[ci/shader-compilation.md](https://github.com/shim9610/figgy/blob/master/ci/shader-compilation.md#cartoons-562).

## Lighting

A 3D panel can be lit for a publication figure (#564), for every 3D series
in it, molecules and cartoons included. Three options of `View3d`, each off
when `None`:

```rust
use renderer::View3d;
use renderer::view3d::{AmbientOcclusion, DepthCue, Outline3d};

let view = View3d::new()
    .with_depth_cue(Some(DepthCue::new()))
    .with_outline(Some(Outline3d::new()))
    .with_ambient_occlusion(Some(AmbientOcclusion::new()));
```

- **Depth cue.** Far fragments fade towards `DepthCue::color` (the chart's
  `plot_background`, else its `background`, else white), from `start`, a
  fraction of the box's depth from its near end, to `strength` at its far
  end. The ends are the box's corners through the camera, so the fade
  follows the box, never the data. Done in each 3D series' own fragment
  entry, so it costs a uniform branch when off.
- **Outlines.** A line `Outline3d::width` logical pixels wide in
  `Outline3d::color` along silhouettes and depth discontinuities, on the
  near side, so overlapping ribbons, tubes and atoms separate.
- **Ambient occlusion.** Creases, pockets and places where chains pack
  together darken softly, reaching `AmbientOcclusion::radius` logical
  pixels, at most by `strength`. Screen-space, from the panel's depth.

`Config::apply_publication_3d(&mut series)` applies the publication look in
one call: the three effects at their defaults on the chart and each 3D
subplot, and a matte material at gloss 0.15
(`preset::PUBLICATION_3D_GLOSS`) on every surface, molecule and cartoon
series, keeping their other style fields. Specular glints are the main
plastic cue of a lit 3D figure; the material defaults are unchanged, so a
document that does not call it draws as before. In the browser it is
`applyPublication3d()`.

All three are appearance: they change colour, never alpha, so no value,
position, coverage edge or pick moves, and the series keep their colours;
only their lighting changes. The picked highlight is drawn over them at
full contrast. Widths and radii are logical pixels, so an export at 2x
matches 1x, and each 3D subplot has its own. Outlines and occlusion are
one post pass over the panel composite (`data_render/lighting.rs`), one
pipeline per target, created when a panel first turns either on; in a
browser the panel draws without them until it compiles. Shader contract:
[SHADER_COMMON.md §5.28](src/data_render/SHADER_COMMON.md); measurements:
[ci/shader-compilation.md](https://github.com/shim9610/figgy/blob/master/ci/shader-compilation.md#lighting-564).

## 한국어 요약

분자 시리즈(`DataRenderType::Molecule`, #560)는 3D 차트(`Config.view_3d`)의 상자 안에 원자를 구로, 결합을 원기둥으로
그린다. 표현 방식은 ball-and-stick, spacefill, licorice 세 가지다. 구와 원기둥은 impostor로 그린다. 눈을 향한 사각형을
그리고, 프래그먼트 셰이더가 픽셀을 지나는 시선과 구·원기둥의 교점을 구해 공유 material의 조명으로 음영을 넣은 뒤 그 깊이를 쓴다.
material의 텍스처(입자, 금속 결, 섬유, 해칭)는 impostor 크기에서는 작은 변화라 생략한다.
그래서 원자와 결합은 서로, 그리고 같은 3D 차트의 다른 시리즈와 정확히 가려진다.

데이터는 모두 호스트가 준다. 원자 좌표(`x_column`, `y_column`, `z_column`), 원자 번호(`elements`), 선택적 반지름·체인·잔기·값
컬럼, 그리고 결합(`MoleculeBonds`: 원자 인덱스 컬럼 두 개와 선택적 결합 차수)이다. 렌더러는 거리로 결합을 추론하지 않고 PDB나
mmCIF 파일을 읽지 않는다. 원소 색과 반지름, 체인·잔기 색, 값의 색 매핑, 음영과 선택 강조는 그리기마다 셰이더에서 계산하며
CPU에 원자나 결합별 값을 저장하지 않는다. 결합 인덱스는 `hi + lo` 정수로 읽어 `u32` 전 범위에서 정확하다. 등록할 때
컬럼 통계로 인덱스 범위를 확인하고, 스트리밍 컬럼은 거부한다(`StreamedMolecule`). 원자·결합 수에는 상한이 없다.

선택은 등록 차트의 픽(#381)을 따른다. 커서의 잉크가 시리즈를 정하고, 원자는 투영된 중심까지의 거리로, 결합은 양 끝 공 바깥
구간까지의 거리로 가장 가까운 것을 답한다. 타입 픽은 원자를 `PickedData::Point`, 결합을 `PickedData::MoleculeBond`로
돌려준다. `step_selection`, 선택 강조, 카메라 조작, 장식·플롯 영역 드래그, PNG 내보내기(1x·2x), 직렬화, SSOT 무효화,
3D 서브플롯과 WASM 래퍼를 모두 지원한다. 3D 차트는 오버레이 레이어를 받지 않는다.

파이프라인은 최대 두 개다. 원자와 결합을 사각형 하나씩 한 번의 draw로 그리는 파이프라인은 분자가 처음 그려질 때, 선택
강조용 파이프라인은 선택이 처음 생길 때 만든다. 프리웜에는 들어가지 않으며 브라우저에서는 백그라운드로 컴파일된다. 소프트웨어
래스터라이저는 인스턴스마다 고정 비용을 내므로 사각형을 인스턴싱하지 않는다. 측정 결과는 `ci/shader-compilation.md`에 있다.

카툰 시리즈(`DataRenderType::Cartoon`, #562)는 단백질과 핵산의 골격 추적선을 3D 차트 상자 안에 그린다. 코일은 매끈한 튜브,
나선은 평평한 리본이나 원기둥, β-가닥은 평평한 화살표, 핵산 골격은 튜브로 그린다. 잔기마다 한 행으로 추적 원자(Cα, P 또는
C4′) 좌표를 주고, 2차 구조 코드(0 코일, 1 나선, 2 가닥, 3 핵산)는 호스트가 정한다(HELIX·SHEET 레코드, DSSP 등). 렌더러는
2차 구조를 정하지 않는다. 체인 컬럼을 주면 다른 체인의 잔기는 잇지 않는다. 염기와 리간드는 옆에 분자 시리즈(licorice 등)로
그린다.

스플라인, 단면의 좌표계(가닥에서는 주름 법선, 나선에서는 곡률 법선), 단면 모양은 그리기마다 정점 셰이더가 추적선에서 계산하며
아무것도 저장하지 않는다. 나선 리본은 두 행의 곡률을 부호를 바꾸지 않고 섞어 넓은 면이 나선 전체에서 축 바깥을 향한다.
잔기 하나는 합성 정점 156개(12각 단면 9개와 이웃을 잇는 단면)이고, 모든 추적선에 같은 고정 인덱스 버퍼(격자 위상)로 420잔기씩
그린다. 인스턴싱과 개수 상한은 없다. 넓은 단면이 2픽셀보다 작게 보이면 잔기마다 시선을 향한 띠로 그리는 얇은 LOD를 쓴다(카메라와
축에서 정하는 표시 파라미터). 잔기는 `PickedData::Point`로 픽되고 `step_selection`, 선택 강조, 3D 차트의 모든 상호작용과 WASM
래퍼를 지원한다. 파이프라인은 최대 두 개이며 측정 결과는 `ci/shader-compilation.md`에 있다.

3D 패널의 조명(#564)은 `View3d`의 세 옵션이다. `depth_cue`는 먼 부분을 배경색 쪽으로 흐리게 하고(양 끝은 데이터가 아니라
상자 기준), `outline`은 실루엣과 깊이 불연속을 따라 선을 그리며, `ambient_occlusion`은 패널 깊이로 주름·홈·밀집한 곳을
부드럽게 어둡게 한다. 모두 색만 바꾸고 알파는 바꾸지 않으므로 값, 위치, 커버리지, 픽은 그대로다. 너비와 반지름은 논리 픽셀이라
2x 내보내기가 1x와 같다.

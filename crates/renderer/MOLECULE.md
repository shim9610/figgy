# Molecules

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

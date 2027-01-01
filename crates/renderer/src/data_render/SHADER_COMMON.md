# Shader common definitions

> The shared WGSL code lives in [`data_render/common/`](common/), one
> fragment per block. `assembled!` (`shader_assembly.rs`) lists the
> fragments a module splices, in order; the binary holds each fragment's
> text once (`FRAGMENTS`, #620) and the module's source is joined when its
> shader module is created, so each block exists once. **This document is not compiled**: it describes the contracts the
> fragments implement (layouts, bindings, invariants) and names the file
> that holds each block.

To change shared shader code:

1. Edit the fragment under `data_render/common/`.
2. If a uniform or storage layout changed, change the Rust struct that
   mirrors it (`transform.rs::ScatterTransform` / `style.rs::PrimitiveStyle` and the others
   §1–§5 name) the same way, and a flag or constant Rust also defines on
   both sides. `shader_assembly.rs` tests both:
   `mirrored_struct_layouts_match_their_rust_twins` compares every mirrored
   struct's member names, offsets and size with naga's layout, and
   `wgsl_constants_equal_their_rust_constants` every shared `u32` constant.
3. A CPU twin (the picker twins in `tests/support/cpu_twin.rs`, compiled as
   `renderer::pick::cpu_twin` only under the `test-internals` feature, and the model
   functions named below) is test support: it follows the shader where the behaviour
   tests (`pick_draw_agreement`, `gpu_pick` tests) require it.
4. Run `cargo test -p figgy-renderer --test shader_consistency` and the
   renderer's shader unit tests (`every_assembled_module_parses_and_validates`
   parses every module; the compile coverage test in
   `src/shader_compile_tests.rs` needs a GPU adapter).

---

## Fragments and the modules that splice them

| Fragment | Modules |
|---|---|
| `transform.wgsl` (§1) | scatter, line, errorbar, bar, field, triangle mesh, line_arc, contour anchor and label, vector, the molecule module (§5.26), the cartoon module (§5.27) |
| `style.wgsl` (§2) | scatter, line, errorbar, bar, field, triangle mesh, vector, the molecule and cartoon modules |
| `projection.wgsl` (§3, §4) | the transform's modules and every pick module |
| `axis_cuts.wgsl` (§4, broken axes), `probability.wgsl` (§5.24), `axis_scale.wgsl` (§4, `axis_data_t` and `axis_pair_to_t`), `polar.wgsl` (§4, polar placement and its tests), each with a basic twin `*_basic.wgsl` | every module that splices `projection.wgsl`, before it: the four full fragments or their four twins, by the module's assembly (`assembled_by_set!`, §4 "Two assemblies of every module") |
| `field_polar.wgsl`, `field_polar_basic.wgsl` (§5, polar lookup) | every module that splices `field_grid.wgsl`, after it: one of the two, by the module's assembly |
| `sample_validity.wgsl` (§4, sample validity) | scatter, line, line_arc, vector, field, triangle mesh, the molecule and cartoon modules, contour anchor (the polar clip `field_lookup` reads, §5), every pick module |
| `project_3d.wgsl` (§5.21) | field (the floor contour entries), surface mesh, triangle surface, triangle mesh (the floor contour entries, §5.25), scatter, line, line_arc, the 3D point vector module (§5.3), the molecule module, the bond pick module (§5.26), the cartoon module (§5.27) |
| `grid_pair.wgsl`, `field_grid.wgsl` (§5) | field, contour anchor, surface mesh, triangle mesh, triangle surface (§5.25); `grid_pair` also errorbar, the fit reduction (`gpu_errorbar.wgsl`, whose two-sum it is), every vector module and every pick module that splices `arrow.wgsl` (`pair_add`), and the pick marker modules |
| `arc_pair.wgsl` (§5.6 arc pairs) | line, line_arc, the path vector module, the pick line modules |
| `ramp.wgsl` (§5.4) | field, triangle mesh, surface mesh, triangle surface, the molecule and cartoon modules, scatter, line (the colour-mapped stroke, §5.6), vector, bar (read by `marker.wgsl`), the pick marker, line and vector modules |
| `marker.wgsl` (§5.5, §5.7) | scatter, bar (box plot means and outliers, §5.15), the pick marker modules |
| `size_map.wgsl` (§5.4 size map) | every module that splices `marker.wgsl`, after it; the map module and the map label module (#1041) |
| `map_values.wgsl` (§5.44) | the map value module and the map label value module (#1041), after `map_tile.wgsl`, `column_lanes.wgsl`, `ramp.wgsl` and `size_map.wgsl` |
| `map_values_off.wgsl` (§5.44) | the plain map module and the plain map label module (#1041), after `map_tile.wgsl` |
| `marker_emit.wgsl` (§5.30) | the marker and bar emits (the marker outline table and the marker record) |
| `sketch_noise.wgsl`, `line_stroke.wgsl` (§5.6) | line, the pick line modules; the noise also scatter, errorbar, bar (read by `marker.wgsl`, `errorbar_segment.wgsl` and `category_jitter.wgsl`) and the pick marker modules |
| `dash_pattern.wgsl` (§5.6 dashes) | every module that splices `line_stroke.wgsl`, before it; bar (the dashed box median, §5.15) |
| `fill_pattern.wgsl` (§5.37) | bar, radial, line (the area fill, §2.2), the tree module |
| `category_jitter.wgsl` (§5.20) | bar (the box group's slot layout and raw point placement), the pick marker modules |
| `line_step.wgsl` (§5.6 step pieces) | line, line_arc, the pick line modules |
| `arc_walk.wgsl` (§5.6 arc slots) | line, the path vector module (draw only: the pick walks a segment's arc through `pick_arc`) |
| `path_arrow.wgsl` (§5.3 path form) | the path vector module, the pick line modules |
| `area_piece.wgsl` (§2.2 trapezoids) | line, the pick line modules |
| `errorbar_segment.wgsl` (§5.11) | errorbar, bar (box plot whiskers, caps and medians, §5.15), the pick marker modules |
| `arrow.wgsl` (§5.8) | vector, the pick vector and line modules |
| `data_pick.wgsl` | bar, field, grid vector, line (the parallel row pick, §5.23) |
| `material.wgsl` (§5.9) | bar (category bars, box plots, range bars), radial, field (the polar cell outline, §5), surface mesh, triangle surface, the molecule and cartoon modules, the radial pick module |
| `radial_sector.wgsl` (§5.12) | radial, bar (the rose wedge), field (the polar cell outline, §5), the radial pick module |
| `bounded_shading.wgsl` (§5.9 bars) | bar (category bars, box plots, range bars) |
| `category_bars.wgsl` (§2.4, §5.13) | bar (with `category_bars_entry.wgsl`), the bar emit (§5.30), the letter bar (with `bar_letter_entry.wgsl`, #671), the ribbon modules (§5.36, for its group 3 bindings) |
| `box_plot.wgsl` (§2.5, §5.15) | bar (with `box_plot_entry.wgsl`), the bar emit (§5.30) |
| `bar_errors.wgsl` (§5.40) | bar (with `bar_errors_entry.wgsl`), the bar emit (§5.30) |
| `range_bars.wgsl` (§2.6, §5.18) | bar (with `range_bars_entry.wgsl` and `range_place.wgsl`), the bar emit (§5.30, with `range_place.wgsl`), the genomic range bar module (§5.31, with `range_place_genomic.wgsl` and `range_bars_entry.wgsl`) |
| `range_links.wgsl` (§5.18) | bar |
| `violin.wgsl` (§2.5, §5.19) | bar (with `violin_entry.wgsl`), the bar emit (§5.30) |
| `field_paint.wgsl` (§5, §5.21, §5.25) | field, surface mesh, triangle mesh, triangle surface |
| `surface_mesh/surface_params.wgsl`, `surface_mesh/surface_entry.wgsl` (§5.21) | surface mesh (with `surface_input_grid.wgsl`), triangle surface (with `tri_mesh/mesh_input.wgsl` and `surface_input_mesh.wgsl`) |
| `tri_mesh/mesh_input.wgsl` (§5.25) | triangle mesh (with `mesh_entry.wgsl` and `mesh_floor.wgsl`), triangle surface |
| `contour_label_box.wgsl` (§5.10) | contour label, field, bar (the value labels' frame, §5.17) |
| `label_quad.wgsl` (§5.16) | contour label, bar (the value labels, §5.17) |
| `value_label.wgsl` (§5.17) | bar |
| `molecule/molecule_element.wgsl` (§5.26) | the molecule module, the bond pick module |
| `molecule/molecule_input.wgsl` (§5.26) | the molecule module (with `molecule_entry.wgsl`) |
| `molecule/molecule_shared.wgsl` (§5.26, §5.27) | the molecule and cartoon modules |
| `cartoon/cartoon_input.wgsl` (§5.27) | the cartoon module (with `cartoon_entry.wgsl`) |
| `vector_emit.wgsl` (§5.30) | the vector export's emit modules: marker, line, error bar, bar and field |
| `genomic.wgsl` (§5.31) | the genomic scatter module (with `genomic_draw_binding.wgsl` and `scatter_genomic_entry.wgsl`), the genomic line module (with `genomic_draw_binding.wgsl` and `line_genomic_entry.wgsl`), the line arc module (with `genomic_draw_binding.wgsl` and `line_arc_genomic.wgsl`), the genomic range bar module (with `genomic_draw_binding.wgsl` and `range_place_genomic.wgsl`), the genomic nearest-datum pick module (with `gpu_pick/nearest_project_genomic.wgsl`) |
| `highlight_rows.wgsl` (§5.38) | the scatter highlight module (with `scatter_highlight_input.wgsl` and `scatter_highlight_entry.wgsl`), the genomic scatter highlight module (with `scatter_highlight_input.wgsl` and `scatter_genomic_highlight_entry.wgsl`), bar (the histogram highlight entries in `bar_entry.wgsl`), the monotonic highlight module (with `monotonic_highlight_entry.wgsl` and the monotonic stroke, `monotonic_stroke_entry.wgsl`, §5.41) |
| `solid_clip.wgsl` (§5.41) | line, line emit, tree, the monotonic highlight module (the stroke's clip, `clip_solid_segment`) |
| `selection_rows.wgsl` (§5.39) | bar (the category bar, box plot, range bar, range link and violin selection entries), the genomic range bar module, the ribbon modules (plain, genomic and flow) |
| `ribbon.wgsl` (§5.36) | the ribbon module (with `ribbon_place.wgsl` and `ribbon_entry.wgsl`) and the genomic ribbon module (with `ribbon_place_genomic.wgsl` and `ribbon_entry.wgsl`) |

The module lists are the `assembled!` invocations next to each pipeline
(`data_render/<kind>.rs`, `gpu_contour.rs`, `gpu_extent.rs`,
`gpu_pick/shader.rs`, `vector.rs`, the radial chart): one literal list per
module gives both its source (the listed fragments joined with one newline,
`Assembled::source`) and its fragment names, and `shader_assembly::MODULES` carries both for every module. A test
holds each source to its list, and another holds each exact pick module to
the `common/` fragments of the draw module it measures (marker to scatter,
line to line, marker-line to both, vector to the point vector), apart from
`transform.wgsl` and `style.wgsl`; the marker modules measure the error bars
too, so they also hold the errorbar module's fragments. No module carries a copy of a
fragment's function: `shader_consistency`'s duplicate guard lists only the
per-variant interface functions the assembler chooses between.

The fragments that read the transform (`projection.wgsl`,
`sample_validity.wgsl`, `line_step.wgsl`) take it as their first parameter
`t: Transform` instead of reading the uniform: a draw module passes its
`transform` uniform, a pick module `pick_query_params.transform`. So the
pick modules, which bind no `transform` uniform, splice the same projection
the draw runs.

**The draw's pixel frame.** `data_to_px(t, x, y)` (`projection.wgsl`) is a
data point in render pixels from the target's centre, y up: `data_to_ndc /
pixel_to_ndc`, what every vertex stage computes. The exact picker measures
every primitive there: it maps the cursor into that frame once
(`pick_cursor_px`, `gpu_pick/core.wgsl`) and projects every vertex with
`data_to_px` (`pick_data_px`), so a primitive's pixels are the very values
the draw computed, not a second projection of the same data. A separate
canvas projection can round a 1e-5 px step riser to zero length where the
draw keeps it and its square caps (#114). The axis gates
(`pick_*_may_hit`) still test canvas pixels per axis: they only prefilter,
with a conservative pad, and the exact pass decides.

### Module notes

`field_entry.wgsl::fs_contour`가 격자에서 등고선을 직접 그리고, `contour_anchor.wgsl`이 뉴턴 투영으로 앵커를 구한다. 따라서 두 셰이더가 격자 샘플링 블록을 공유한다.
라벨 투영은 `anchor_seed` → `anchor_step` 4회 → `anchor_project`의 최종 샘플·검증 →
`anchor_select` 순서로 실행한다. `anchor_step`은 뉴턴 보정 한 번이며 호스트가 같은
파이프라인을 네 번 dispatch한다. 격자 검색을 셰이더 안의 반복문으로 감싸면 소프트웨어 Vulkan
컴파일러가 최적화 과정에서 코드를 지나치게 펼치기 때문이다. 중간 `axis-t` 좌표는 후보
레코드의 `x`에 잠시 저장하고 최종 단계에서 데이터 좌표 쌍으로 덮어쓴다. 후보 버퍼는 선택
단계 전까지 외부에서 읽지 않으므로 중간 좌표를 위한 별도 버퍼나 바인딩이 없다.

`fullscreen_textured.wgsl`은 텍스처·샘플러용 별도 바인드 레이아웃을 사용하므로 이 문서의 공통 정의를 사용하지 않는다.

The line module splices [`parallel_columnar.wgsl`](parallel_columnar.wgsl)
after `line_columnar.wgsl`: the parallel coordinates entries (§5.23), which
reuse the line stroke and its fragment stage.

---

## 1. `Transform` 유니폼(group 0, binding 0)

`Transform`은 데이터 좌표를 NDC로 바꾸는 값, 로그축 여부, 픽셀과 NDC의 비율, 스케치·별자리 등 현재 스타일의 옵션을 전달한다. 크기는 304바이트다. `vec2<f32>` 8개, `array<vec4<f32>, 3>` 하나(바이트 오프셋 64, 원소 간 간격 16바이트), 극좌표용 `vec4<f32>` 2개(오프셋 112·128), 삼각좌표용 `vec4<f32>` 2개(오프셋 144·160), 끊긴 축의 `array<vec4<f32>, 6>` 하나(오프셋 176, 간격 16바이트)와 `vec4<f32>` 하나(오프셋 272), 확률 축의 `vec4<f32>` 하나(오프셋 288)로 구성된다.
점 반지름과 오차 막대 끝선 길이 같은 픽셀 크기는 `Style`에 저장한다. 셰이더는 `pixel_to_ndc`로 이를 NDC 크기로 환산한다.

The code is the fragment [`data_render/common/transform.wgsl`](common/transform.wgsl), spliced into each module that needs it by `assembled!` (`shader_assembly.rs`).

| 필드 | 의미 |
|------|------|
| `data_min`, `data_max` | `Config.bottom_x`·`Config.left_y` 범위의 시작과 끝을 f32 쌍으로 나눈 상위(hi) 값. `.x`가 X축, `.y`가 Y축이다. 선형축은 설정값을, 로그축은 CPU에서 계산한 log10 값을 쓴다. 반전된 축은 두 값을 맞바꿔 담으므로 `data_min`에 최댓값이 들어간다. 데이터 영역 여백을 이유로 범위를 별도로 늘리지 않는다. |
| `data_min_lo`, `data_max_lo` | 같은 값의 하위(lo) 부분. `axis_pair_to_t`는 hi와 lo를 따로 빼서 큰 절댓값에서도 작은 차이를 유지한다. |
| `scale_log` | 축별 로그 변환 여부. 0.0은 선형, 1.0은 log10 |
| `scale_prob` | 확률 축([#209](https://github.com/shim9610/figgy/issues/209))의 척도 코드 `(x, y, 0, 0)`. 0은 선형·로그, 1은 정규, 2는 와이블, 3은 로지스틱이다. 확률 축에서는 `scale_log`가 0이고 `data_min`·`data_max`에 경계의 `F⁻¹`가 담긴다(CPU `transform::probability_code`). 코드이므로 `mix` 가중치로 쓰지 않는다(§5.24). |
| `pixel_to_ndc` | `(2/chart_w, 2/chart_h)`. `chart_w`·`chart_h`는 데이터 영역이 아닌 `Config.chart_area`의 픽셀 너비·높이다. 픽셀 크기를 NDC 크기로 바꾸는 비율이며 선 두께·점 반지름·오차 막대 끝선 길이에 사용한다. |
| `data_to_panel_scale`, `data_to_panel_offset` | 축 범위로 정규화한 좌표를 패널 좌표로 바꾸는 데이터 영역의 아핀 변환. 축 범위와 배치 여백을 분리한다. |
| `polar_angle`, `polar_extent` | `Config.polar`의 극좌표 상수. 직교 차트에서는 모두 0이다. `polar_angle` = (플래그, 0도 방향(라디안), 각도 단위당 라디안에 방향 부호(+1/−1)를 곱한 값, 안쪽 반지름 비율), `polar_extent` = (섹터 시작, 섹터 끝(각도 단위; 끝 ≤ 시작이면 전체 원), 세그먼트당 호 조각 수(현이면 0), 바깥 반지름 px). `line_columnar.wgsl`의 `line_step_mode`와 `gpu_pick/*.wgsl`의 선 판정은 호 조각 수를 이 값에서 읽어 `step_piece_count`의 모드 워드(비트 0–1 계단 모드, 비트 4 이상 호 조각 수)에 합친다. 플래그가 1이면 `data_to_ndc`가 `polar_ndc`로 분기해 각도 컬럼을 데이터 영역 중심 둘레의 각도로, 반지름 축의 정규화 좌표를 안쪽 고리와 바깥 반지름 사이로 사상한다. 극좌표는 `Scatter`·`Line`·`ScatterLine` 시리즈(면 채움 포함), 레이더, 범주 막대(로즈), 필드(히트맵·등고선, #208)에 허용된다. 히스토그램·이미지·오차 막대·스템·벡터 시리즈는 `Config::validate_series_on_polar`가 거부하므로 해당 셰이더에서는 이 분기가 실행되지 않는다. 필드는 `polar_unproject`(§4)와 `field_lookup`(§5)으로 프래그먼트를 (각도, 반지름)에서 읽는다. CPU 쌍둥이는 `tests/support/cpu_twin.rs`에 있으며 투영이 `cpu_twin::ndc`, 표본 유효성이 `cpu_twin::sample_valid`다. |
| `breaks`, `break_info` | 끊긴 축([#200](https://github.com/shim9610/figgy/issues/200))의 잘라낸 구간 표. `breaks[0..3]`은 X축, `breaks[3..6]`은 Y축이며 각 원소는 `(from, to, start, end)`다. `from..to`는 잘라낸 값의 원래 `t` 구간, `start..end`는 그 구간을 그리는 빈칸이다(반전된 축은 `data_min`·`data_max`를 맞바꾼 `t`로 뒤집어 담는다). `break_info`는 (X 구간 수, Y 구간 수, X 조각 배율, Y 조각 배율)이며 구간 수가 0이면 항등 변환이다. CPU에서 `data_render::break_constants`가 `layout::BreakMap`으로 채운다. `Panels` 스타일 축은 이 표를 쓰지 않는다(구간 수 0). 그 축은 첫 조각의 선형 사상으로 그리고, 조각마다 `data_to_panel_offset`을 옮긴 변환을 따로 바인딩한다(`renderer::composite::DataPieces`). |
| `style_params` | Three generic style parameter slots. The active style's shader entries interpret them; the precise entries never read them. The slot layout is in the block comment above (sketch `[0]`, milkyway `[0]`–`[2]`, constellation `[0]`; every other lane is 0). Seeds are stored as f32 and recovered as `u32(...)`, exact up to 2^24. `[2].z` is reserved for the streamed point base under every style (see below). CPU packing: `StyleVariant::pack_params` in `renderer/style.rs` (`[f32; 12]`). |

**대응하는 CPU 구조체:** `src/data_render/transform.rs::ScatterTransform`
(`#[repr(C)]`, `bytemuck::Pod`). 필드 순서와 크기가 정확히 일치해야 한다.

`gpu_pick/core.wgsl` declares the same `Transform` struct without the uniform: the pick modules bind no `transform` uniform (their group 0 binding 0 is the pool) and take the transform as the first member of their parameter uniform `PickQueryParams` (CPU `gpu_pick::types::PickQueryParamsGpu`, which holds a `ScatterTransform`), which they pass to the shared projection functions. `mirrored_struct_layouts_match_their_rust_twins` (`shader_assembly.rs`) compares the draw's and the pick's `Transform` and `PickQueryParams` with their Rust structs member by member, offsets and sizes included.

`style_params[2].z` is reserved independently of the active style: it carries
the exact **u32 bit pattern** of a streamed point/errorbar chunk's global base,
not a numeric f32 conversion. `styled_point_index` adds the local instance id
as an integer, so identities above 2^24 keep all bits. Resident transforms write
zero. `create_stream_point_transform_bind_group` copies the whole 304-byte
transform, with the base written into `[2].z`, into a separately charged
immutable uniform; it never
rewrites the shared view transform or copies source payloads. Callers validate
the global range before creating the uniform. Line arc/star-slot identities
are separate and do not consume this field.

---

## 2. `Style` 유니폼(group 1, binding 0)

`Style`은 알파를 미리 곱한 색과 도형별 옵션을 전달한다. 크기는 80바이트, 정렬 단위는 16바이트다. 이 구조체를 쓰는 셰이더는 각자 필요한 필드만 읽는다.

The code is the fragment [`data_render/common/style.wgsl`](common/style.wgsl), spliced into each module that needs it by `assembled!` (`shader_assembly.rs`).

| 필드 | 의미 |
|------|------|
| `color_premul` | premultiplied RGBA. `(r·a, g·a, b·a, a)` |
| `line_width_px` | 선 또는 오차 막대 몸통의 두께(px) |
| `point_radius_px` | 산점도 기호의 반지름(px) |
| `cap_half_px` | 오차 막대 끝선 길이의 절반(px) |
| `cap_width_px` | 오차 막대 끝선의 두께(px) |
| `shape_id` | `ScatterShape` GPU 코드 — 0 Circle, 1 Square, 2 Triangle, 3 Diamond, 4 Cross, 5 CircleFilled, 6 SquareFilled, 7 TriangleFilled, 8 DiamondFilled, 9 TriangleDown, 10 TriangleLeft, 11 TriangleRight, 12 Plus, 13 Pentagon, 14 Hexagon, 15 Octagon, 16 Star, 17 TriangleDownFilled, 18 TriangleLeftFilled, 19 TriangleRightFilled, 20 PlusFilled, 21 CrossFilled, 22 PentagonFilled, 23 HexagonFilled, 24 OctagonFilled, 25 StarFilled |
| `dash_len` | `dash`의 유효 스칼라 개수. 0은 실선 |
| `series_salt` | 시리즈마다 해시 패턴을 다르게 만드는 값. `renderer/style.rs`의 `create_style_for_series*`가 `fnv1a(series_id)`를 기록한다. 스케치·은하수·별자리 셰이더는 이 값을 시드에 XOR해 같은 X좌표를 쓰는 시리즈에서도 선의 흔들림과 별 패턴이 겹치지 않게 한다. 정밀 모드에서는 읽지 않는다. |
| `primitive_flags` | 도형별 기능 비트. 오차 막대는 bit 0으로 Y방향, bit 1로 X방향 사용 여부를 표시한다. 선 엔트리(`vs_main`/`vs_sketch`/`vs_ribbon`/`vs_area`)는 bit 2-3을 계단 보간 모드(0 직선, 1 StepPre, 2 StepPost, 3 StepMid)로 읽고, 면 채움 엔트리 `vs_area`는 bit 4를 "기준선 대신 다른 시리즈까지 채움"으로 읽는다. 다른 도형은 읽지 않는다. CPU 상수는 `line_step.rs`의 `LINE_STEP_SHIFT` / `AREA_FILL_TO_SERIES`이고, 계단 모드 비트는 `line_step::step_flag_bits`가 만든다. |
| `dash` | 최대 8개의 순차 `[on, off, ...]` 픽셀 길이 — `dash[0].xyzw` 먼저, 이어서 `dash[1].xyzw` |

**대응하는 CPU 구조체:** `src/data_render/style.rs::PrimitiveStyle`
(`#[repr(C)]`, `bytemuck::Pod`). 패딩 포함 80바이트. `shape_id` 매핑은
`style.rs::shape_id()` 헬퍼가 담당한다.

### 2.1 `bar_columnar.wgsl`의 `Style` 재해석

막대는 공통 `Style` 구조체의 크기와 배치를 유지하면서 일부 필드를 다른 용도로 사용한다. 아래 표가 그 해석 기준이며 CPU의 `style.rs::PrimitiveStyle::from_bar`와 일치해야 한다. 한쪽만 바꾸면 색·두께·기준선이 잘못 전달될 수 있다.

| 필드 | 막대에서의 의미 |
|------|------------------|
| `color_premul` | 알파를 미리 곱한 채움색 |
| `line_width_px` | 테두리 두께(픽셀) |
| `cap_half_px` | 이웃 막대 사이 간격(픽셀). 양쪽에 절반씩 |
| `cap_width_px` | 구간 너비에서 막대가 차지하는 비율. `0..=1`로 제한하고 가운데에 배치 |
| `shape_id` | 0 = 경계가 X축을 따른다(세로 막대), 1 = Y축을 따른다(가로 막대) |
| `dash[0]` | 알파를 미리 곱한 테두리색 |
| `dash[1].xy` | 기준선을 풀과 같은 f32 쌍 `(hi, lo)`으로 저장 |
| `point_radius_px` · `dash_len` · `primitive_flags` · `dash[1].zw` | 미사용 |

막대는 점선 패턴을 사용하지 않으므로 `dash`의 f32 슬롯 8개를 재사용한다. 기준선은 풀의 값과 같은 `(hi, lo)` 쌍으로 저장해 큰 값에서도 정밀도를 유지한다.

`DataBarStyleConfig.bar_style_overrides`를 지정하면 개별 막대 스타일용 파이프라인이 group 2의 덮어쓰기 표를 읽는다. 채움색·테두리색·두께·간격·너비 비율만 바꾸며 기준선과 방향은 시리즈 공통값을 유지한다. 그리기·데이터 피킹·선택 테두리는 같은 해석 규칙을 적용한다.

**Selection outline.** A selected bin's outline (`vs_bar_selection`,
`vs_bar_selection_mapped`) reads a per-selection `Style` written as
`PrimitiveStyle::from_bar` for the series (the draw's unresolved base), with
three lanes reinterpreted: `color_premul` is the premultiplied highlight
colour, `line_width_px` the outline width in pixels (unscaled), and
`dash_len` the selected bin's global index. Gap, width ratio, orientation and
baseline stay the draw's, so the outline takes the draw's resolver: the
mapped entry, used exactly when the draw binds the bar style map, runs
`resolve_bar_style(base_bar_style(), style.dash_len)` over the same group 2.
The global index keeps the outline on the bin's own overrides whatever
instance the caller draws. The highlight
colour and outline width are never taken from the resolved fill or border.

### 2.2 `line_columnar.wgsl`의 면 채움 엔트리 `vs_area` / `fs_area`

선 아래(또는 두 선 사이) 면 채움은 선 셰이더의 별도 엔트리와 별도 파이프라인("figgy line area pipeline")으로 그린다. 공통 `Style` 구조체를 그대로 쓰되 일부 필드를 막대처럼 다른 용도로 쓴다. CPU 쪽 작성자는 `renderer/style.rs::create_style_for_series_scaled_inner`(`area` 스타일)이며 아래 표와 일치해야 한다.

| 필드 | 면 채움에서의 의미 |
|------|------------------|
| `color_premul` | 알파를 미리 곱한 채움색 (`DataLineStyleConfig::effective_fill_color`) |
| `primitive_flags` | bit 2-3 계단 보간 모드(선과 동일), bit 4 = `LineFill::ToSeries`(슬롯 4/5의 두 번째 y 컬럼까지 채움). 0이면 `LineFill::ToBaseline` |
| `dash[1].xy` | 기준선을 풀과 같은 f32 쌍 `(hi, lo)`으로 저장 (막대와 같은 규칙). `ToSeries`에서는 읽지 않는다 |
| `dash[0]` | The fill pattern (#901): `(kind, spacing, line width, has colour)` as §5.37, spacing and width already in render pixels (times the draw's scale); kind 0 draws a flat fill |
| `shape_id` | The pattern's colour as straight RGBA8 (`r \| g << 8 \| b << 16 \| a << 24`, read with `unpack4x8unorm`) when `dash[0].w` is 1 |
| `series_salt` | 선과 같은 값 |
| 나머지 | 미사용 |

정점 슬롯 0-3은 선과 같고(x_a, y_a, x_b, y_b), 슬롯 4/5는 호 길이 대신 `(hi, lo)` 쌍으로 묶인 두 번째 y 컬럼(`y2_a`, `y2_b`)이다. 기준선 채움은 y 컬럼을 슬롯 4/5에 더미로 묶는다. 인스턴스 하나가 선분 하나이며 계단 모드에서는 선과 같은 조각 수만큼 사다리꼴을 낸다. 로그 y축에서 0 이하 기준선은 샘플처럼 가리지 않고 축 최솟값으로 고정한다(명시적 예외).

**Trapezoids.** The fill's geometry is the fragment
[`data_render/common/area_piece.wgsl`](common/area_piece.wgsl), spliced
after `line_step.wgsl` into the line module:

```wgsl
const AREA_FILL_TO_SERIES: u32 = 16u;
struct AreaPiece { top: StepPiece, bottom: StepPiece };
fn area_segment_drawn(t: Transform, xa, ya, xb, yb, base_a, base_b: vec2<f32>,
    to_series: bool, baseline: vec2<f32>) -> bool
fn area_piece(xa, ya, xb, yb, base_a, base_b: vec2<f32>, to_series: bool,
    baseline: vec2<f32>, mode: u32, k: u32) -> AreaPiece
fn area_baseline_ndc_y(t: Transform, base: vec2<f32>) -> f32
fn area_corner_ndc(t: Transform, piece: AreaPiece, at_b: bool, on_base: bool,
    to_series: bool) -> vec2<f32>
```

- `area_segment_drawn` is the mask: both line samples pass `sample_valid`,
  and so do the second series' samples (a gap in either line breaks the
  fill) or the baseline pair is finite.
- `area_piece` is piece `k` of the segment under the step `mode` word: the
  line's `step_piece` on top, and below it the `step_piece` of the base path
  with the same x corners (a constant baseline, or the second series, which
  follows this series' interpolation).
- `area_corner_ndc` is one corner of a piece: the top corner projects the
  line's sample; a base corner projects the second series' sample, or in a
  polar chart the baseline at the same angle (a ring), or else keeps the top
  corner's x with `area_baseline_ndc_y` (the log-axis clamp above).
- `vs_area` emits each piece as the strip (A top, A base, B top, B base):
  the triangles (A top, A base, B top) and (A base, B top, B base), no face
  culled. A line that crosses its base inside a piece draws those two
  triangles, not the crossing's bow tie.

CPU twin: `line_step::step_pieces` for the pieces; the baseline pair is the
CPU's `split_f64_to_f32_pair`.

**Picking.** The fill picks as part of its line: `gpu_pick/area.wgsl`'s
`pick_area_candidate`, called inside `pick_line_candidate` under
`PICK_VARIANT_AREA` (8), walks the same pieces through `area_segment_drawn`,
`area_piece` and `area_corner_ndc`, takes the four corners into the draw's
pixel frame (§ The draw's pixel frame) and tests the cursor against the two
triangles the strip draws, edges included. A fill hit has distance zero and nothing else picks;
the polar fragment clip applies as to every primitive. It is candidate kind
3 (`PICK_KIND_FILL`) and loses every exact tie in
`pick_candidate_is_better`, since fills are drawn before every series body;
among fills the later series wins. The hit names the filled segment's nearer
endpoint: the cursor's projection onto the line's own piece, as a position
along the stepped path (`pick_segment_endpoint`, the stroke's rule).
`PickQueryParams.area` is (second y column's lane base, filled segment
count, to-series flag, 0) and `area_baseline` the baseline pair; the
segment count is the shortest of the three columns minus one, zero without a
fill or for a fill whose colour has zero alpha (the descriptor's `paints`).
A streamed series has no fill.

**Pattern.** `fs_area` calls `area_fill_color(color_premul, local)`: with a
pattern it unpremultiplies the fill, applies `fill_pattern_apply` at scale 1
(the lanes are pre-scaled) at `local`, the fragment in render pixels of the
chart area (`vs_area` derives it from the NDC position and
`transform.pixel_to_ndc`), and premultiplies again, so a translucent fill
keeps its alpha. Appearance only: the fill's coverage and pick do not read
it. The vector emit (`vector_emit_area_pieces`) writes the pattern lanes and
its premultiplied colour into the chunk header (`emit_out[0]`, `[1]`) and
the chunk's pixel scale into `emit_out[2].xy`; the writer tiles the pattern
over the union of the pieces.

### 2.3 `field_columnar.wgsl`의 `Style` 사용

히트맵과 밴드 채움은 `color_premul`만 읽는다. 이 값은 알파를 미리 곱한 `Config.colorbar.nan_color`로, NaN·로그 스케일의 0 이하 값·너비가 없는 범위를 표시하는 색이다. `primitive_flags`를 포함한 다른 필드는 읽지 않는다.

나머지 행렬 옵션은 별도 유니폼인 `FieldParams`(group 2, binding 4)에 저장한다. 좌표 컬럼의 시작 위치, 격자 크기·방향, Z축 범위, 레벨·색상 기준점 개수는 `Style`의 빈 필드에 모두 담을 수 없기 때문이다.

group 2의 격자 스토리지와 유니폼은 행렬 렌더링과 등고선 앵커 계산이 공유하므로 동기화 대상이다. 대응하는 CPU 구조체는 `field.rs::FieldParamsGpu` / `GridColumnGpu`다. 검색용 메타데이터인 binding 6은 `field_columnar.wgsl`에만 선언하며, 아래 5.1절의 규칙을 따른다.

### 2.4 The category bar entries' `Style`

A `DataRenderType::CategoryBars` series (§5.13) keeps the `Style` size and
layout and reads these lanes. The CPU writer is
`style.rs::PrimitiveStyle::from_category_bars`; the two must agree.

| Field | Meaning for a category bar |
|------|------------------|
| `color_premul` | premultiplied fill colour |
| `line_width_px` | outline width in render pixels; 0 without an outline (`CategoryBarStyle::outline`) |
| `dash[0]` | premultiplied outline colour |
| `dash[1]` | the material: (kind, texture strength, texture scale, gloss), the `MATERIAL_*` kind of §5.9 |
| `series_salt` | as for every series; the grain seed comes from `CategoryBarParams::seed` |
| `point_radius_px` · `cap_half_px` · `cap_width_px` · `shape_id` · `dash_len` · `primitive_flags` | unused (0) |

The group layout (gap, group width, mode, direction), the corner radius and
the emphasis brightness are not `Style` lanes: they are
`CategoryBarParams` (§5.13), which the pick reads too, since the pick binds
no `Style`.

The selected bar's highlight (`vs_category_bar_selection`) reads a
per-selection `Style` built from the same function, with
`color_premul` the premultiplied highlight colour and `line_width_px` the
outline width (unscaled), as for a histogram bin (§2.1). The bar itself is
the drawn instance, so its overrides resolve by its row like the draw.

### 2.5 The box plot entries' `Style`

A `DataRenderType::BoxPlot` series (§5.15) reads the category bar lanes of
§2.4 for its box body: `color_premul` the premultiplied box colour,
`line_width_px` the outline width (0 without an outline), `dash[0]` the
premultiplied outline colour and `dash[1]` the material. The CPU writer is
`style.rs::PrimitiveStyle::from_box_plot`. Every other lane is unused (0).
The part styles (corner radius, emphasis and notch; median and whisker
strokes and caps; mean and outlier markers) are not `Style` lanes but the
series' bar style slots (§5.15), which the pick reads too. The selected
box's highlight (`vs_box_plot_selection`) reads a per-selection `Style`
built from the same function with the highlight colour and the outline
width, as a category bar's. The series' violin and raw point entries
(§5.19) read the same `Style` for their base (the emphasis), their colours
being style slots; the violin's highlight also reads `dash_len` (the
selected category) and `primitive_flags` (0 for every half, else the
selected half's `VIOLIN_SIDE_*`), and the raw point's highlight the selection's colour and width.

### 2.6 The range bar entries' `Style`

A `DataRenderType::RangeBars` series (§5.18) reads the category bar lanes
of §2.4 for its bodies: its look is a `CategoryBarStyle`, so the CPU
writer is `style.rs::PrimitiveStyle::from_category_bars` with the series
colour. `color_premul` is the fill under `RangeColor::Single` (and the
fallback of a part, a state or a row with no colour of its own). The part
colours and widths are not `Style` lanes but the series' bar style slots
(§5.18), which the pick reads too. The selected bar's highlight
(`vs_range_bar_selection`) reads a per-selection `Style` built from the
same function with the highlight colour and the outline width, as a
category bar's.

---

<a id="3-maybe_log--log10-인입통과-헬퍼"></a>

## 3. 로그 변환 선택(`maybe_log`)

`is_log` 플래그(0.0 또는 1.0)에 따라 값을 그대로 통과시키거나 log10을
적용한다. 로그축은 `if`로 log10 값을 바로 돌려주고, 선형축은 원래대로 `mix`로
고른다. 선형축에서도 log10을 계산하지만 결과는 입력값 그대로다.

로그축을 `mix`로 고르면 안 된다. 많은 드라이버(Metal, DX12, 브라우저 WebGPU)가
`mix(x, y, a)`를 `x + a * (y - x)`로 계산하므로, `a = 1`이어도 `x`가 크면
`y - x`에서 `y`가 f32 반올림에 묻혀 `y`가 나오지 않는다. 로그축에서
`v ≥ 2²⁴`이면 log10(v)가 정수 단위로 깎이고 그보다 작은 값도 어긋난다.

선형축 계산은 바꾸지 않는다. `mix`를 `select`로 바꾸거나 첫 값에 `(1.0 - is_log)`를
곱했을 때, DX12 CI에서 큰 오프셋(1e9 이상)의 선형축 정밀도 테스트가 실패했다.
여러 셰이더가 같은 값을 비트 단위로 내야 하는 곳이라, 선형 경로는 원래 식을
그대로 둔다. 플래그로 두 값 중 하나를 고르는 곳(4절, 컬러맵 정규화,
`axis_px_per_unit_at`)은 모두 이 형태를 쓴다.

The code is the fragment [`data_render/common/projection.wgsl`](common/projection.wgsl), spliced into each module that needs it by `assembled!` (`shader_assembly.rs`).

호출자는 `transform.scale_log.x` 또는 `transform.scale_log.y`를 `is_log`로
넣어 X·Y축을 독립적으로 선택한다.

### 3.1 Flags that choose between two values

`shader_consistency::flag_choices_never_blend_by_arithmetic` reads every
shader under `src/` (comments stripped, each shared fragment once) and holds
the flags below to the form above. A flag operand may carry a `[i]` index or
a `.x` swizzle, and may be a field of a path (`transform.scale_log.x`,
`pick_query_params.transform.scale_log[axis]`).

| Flag | Kind | Where |
| --- | --- | --- |
| `scale_log` | f32 0/1 uniform field, one lane per axis | `Transform` (`common/transform.wgsl`), the pick transform |

`scale_prob` (§5.24) is a code (0 to 3), not a 0/1 flag: it is compared with
thresholds (`> 0.5`, `< 1.5`, …) and never weights a `mix`.
`every_scale_log_reader_reads_scale_prob` (`tests/shader_consistency.rs`)
holds that, and that every function reading `scale_log` reads `scale_prob`
too, except in the charts that refuse the scale (polar, category bars, 3D).
| `polar_angle.x` | f32 0/1 uniform lane (the other lanes are not flags) | `Transform`, the pick transform |
| `is_log` | parameter name | `maybe_log`, `axis_pair_to_t`, `axis_px_per_unit_at` |
| `let`/`var NAME = select(0.0, 1.0, …)` or `select(1.0, 0.0, …)` | local, flag within its function | `ramp_t` (`is_log`) |

Every row must still match at least one shader, so renaming a flag fails the
test until the table (here and in the test's `BLEND_FLAGS`) follows. The test
rejects:

- `mix(a, b, flag)` unless the same function returns the chosen value under
  an `if flag > 0.5` before the `mix`, or overrides the `mix` under that `if`
  within the next two lines; a `mix` weight computed from a flag
  (`1.0 - flag`, `flag * k`) has no exemption;
- a flag as a factor of a product, directly or as a term of a parenthesized
  sum (`x + f * (y - x)`, `f * y + (1.0 - f) * x`), which no guard can make
  exact;
- `select` by a log flag (`scale_log`, `is_log`), except the
  `select(0.0, 1.0, …)` that makes a flag.

At least four guarded choices must be found: `maybe_log`, `axis_pair_to_t`,
`ramp_t` and `axis_px_per_unit_at`.

---

## 4. hi/lo 데이터 좌표를 NDC로 변환(`axis_pair_to_t` / `data_to_ndc`)

Column pool logical values are `vec2<f32>(hi, lo)`. Linear axes compute the
range-local numerator as `(value_hi - min_hi) + (value_lo - min_lo)` so large
absolute timestamps still preserve small deltas after upload. Explicit `fma(1, a, b)`
preserves each pair addition against Metal fast-math reassociation without changing
the arithmetic result. Round-trip bitcasts are not rounding barriers. Log axes use the
recombined display value (`hi + lo`) before comparing against the log-transformed
axis bounds.

The code is the fragments [`data_render/common/axis_scale.wgsl`](common/axis_scale.wgsl) (`axis_data_t`, `axis_pair_to_t`) and [`data_render/common/projection.wgsl`](common/projection.wgsl) (`maybe_log`, `data_to_ndc` and the rest), spliced into each module that needs them by `assembled!` (`shader_assembly.rs`).

**Broken axes** ([#200](https://github.com/shim9610/figgy/issues/200)).
`axis_pair_to_t` takes the axis' `AxisCuts` (`cuts_of(transform.breaks,
transform.break_info, axis)`) and remaps the data `t` through `cut_remap`
before the panel affine: linear inside each piece at that piece's scale and
linear across each cut onto its gap, so the map is continuous, increasing
and one-to-one. Each piece's scale is read off the knots that bound it
(`cut_piece_slope`), so pieces sized by weight
([#205](https://github.com/shim9610/figgy/issues/205), `PieceSizing`) need
no extra uniform; sized by value they all equal `break_info`'s common
scale. The knots are unrolled, since a dynamic index into a value array is
not portable. `cut_unmap` is its inverse (the contour label anchor walks
back from panel `t`), and `cut_scale_at(cuts, t)` is the slope of the piece
raw `t` lies in (`axis_data_t` gives a value's raw `t`): the vector and
line pick modules multiply their panel scale by it at the point they
measure, so pixel lengths agree with the draw. Entries that never draw on a broken axis
(category bars, polar samples, the 3D projection) pass `no_cuts()`. Nothing
is masked in a shader: the gaps are left out by drawing the data slot once
per piece, scissored to it, and a pick whose cursor is in a gap is refused
on the CPU. CPU twin: `layout::BreakMap::remap` / `unmap`, which the axis
chrome and the annotation layer place with.

The cut code is its own fragment,
[`data_render/common/axis_cuts.wgsl`](common/axis_cuts.wgsl): `AxisCuts`,
`no_cuts`, `cuts_of`, `cut_remap`, `cut_unmap`, `cut_scale_at` and the two
slope helpers only it calls (`piece_slope`, `cut_piece_slope`).

**Two assemblies of every module**
([#299](https://github.com/shim9610/figgy/issues/299)). Three features are
most of what a data pipeline costs to compile in a browser, and a chart
that uses none of them never runs them: the cut remap, a probability scale
(§5.24) and polar coordinates. Every module that splices `projection.wgsl`
is therefore declared with `assembled_by_set!` (`shader_assembly.rs`),
one fragment list with the word `variant` where the fragments below go (and
the word `field_polar` after `field_grid.wgsl`), which assembles it twice
with `assembled!`: the full module (`ShaderSet::Full`) with the
fragments that hold the three, and the basic module (`ShaderSet::Basic`)
with their twins, which declare the same functions with none of that code
(`shader_assembly::SET_FRAGMENTS`):

| Full fragment | Basic twin | The twin's functions |
|---|---|---|
| `axis_cuts.wgsl` | `axis_cuts_basic.wgsl` | `AxisCuts` with no knots; `no_cuts`; `cuts_of` reads nothing; `cut_remap` and `cut_unmap` return their argument; `cut_scale_at` returns 1 |
| `probability.wgsl` | `probability_basic.wgsl` | `prob_in_domain` is false, so a probability or Web Mercator axis draws no sample; `prob_forward`, `prob_slope` and `prob_inverse` are unreached with code 0 |
| `mercator.wgsl` | `mercator_basic.wgsl` | `merc_data_t` and `merc_inverse` are unreached without code 4; the full set splices this twin too (below) |
| `axis_scale.wgsl` | `axis_scale_basic.wgsl` | `axis_data_t` and `axis_pair_to_t` with the same linear and logarithmic arithmetic, no probability branch and no cut remap |
| `polar.wgsl` | `polar_basic.wgsl` | `polar_sample_valid` and `polar_fragment_visible` are true on a rectangular chart and false on a polar one; `polar_ndc` and `polar_unproject` are unreached with the polar flag 0 |
| `field_polar.wgsl` | `field_polar_basic.wgsl` | `field_polar_lookup` misses; `field_lookup` reaches it only with the polar flag set. The contour distance's foot-point walk (`ContourFootWalk`, `contour_foot_walk`, `contour_foot_advance`, #453) ends at once; `contour_foot_begin` starts one only with the polar flag set |

The two modules differ in nothing else, so every binding, layout and entry
point is the same and one pipeline descriptor fits both
(`shader_pipeline_contract.json` stores it once, under the basic source).

- A fragment outside the table calls only the 20 functions the twins
  declare and names the types `AxisCuts`, `PolarUnproject` and
  `ContourFootWalk`. It never
  reads a member of `AxisCuts`, builds one with its constructor or calls a
  function only a full fragment has (`piece_slope`, `cut_piece_slope`,
  `prob_pq`, `prob_normal`, `prob_weibull_w`, `prob_erfcc`): the basic
  fragments have none of them
  (`a_basic_fragment_has_its_full_twins_signatures` holds both rules, and
  each pair's signatures to each other).
- A third assembly sits between the two (`AssemblySet`, #699): the full
  set proper splices every full fragment but `mercator.wgsl`, whose basic
  twin it takes, and the Mercator set splices all of them. The Web Mercator
  placement is inlined at every call site of an axis position, so it costs
  every pipeline of a set that holds it whether or not a chart has such an
  axis (ci/shader-compilation.md, "Where the existing charts' compile time
  went").
- A renderer compiles the basic modules until it is first handed a chart
  with an axis break, a probability or Web Mercator axis or polar
  coordinates on any layer, then the full or the Mercator modules, and
  moves from the full to the Mercator ones for its first chart with a Web
  Mercator axis (`Renderer::admit_shaders`, ARCHITECTURE.md "Shader
  sets"). A chart is never drawn or picked through a set below the one it
  needs: the draw and the picks refuse it.
- With no cut, probability code 0 and polar flag 0 the full fragments
  compute what the basic ones do, so a chart with none of the three draws the
  same picture through either; a compiler may still round an edge's coverage
  differently in the two programs (up to one level, and more only in partly
  covered edge pixels, on DX12 and Metal)
  (`removing_a_break_keeps_the_full_shaders_and_the_same_pixels` and its
  probability and polar twins, `tests/axis_break_render.rs`;
  `tests/shader_set_scenes.rs` holds every Cartesian scene of the
  playground catalogue to it at 1x and 2x). A basic function that is never
  reached still shapes what a compiler does with the code around its call:
  `polar_ndc`'s twin returns a value computed from its argument, since a
  constant there let one driver fold the rectangular placement that follows
  the polar test differently, an ulp apart.
- The `*_SHADER` constants and `shader_assembly::MODULES` name the full
  assembly, the full contract this document describes; `*_SHADER_BY_SET`
  and `MODULES_BY_SET` hold both.
- Ternary and 3D placement have their own entry points, which a
  rectangular chart's pipelines do not compile, so they are in both
  variants.

**One read of the whole transform per function**
([#299](https://github.com/shim9610/figgy/issues/299)). A compiler builds
each read of the whole `transform` uniform (an argument `transform` to a
function that takes `t: Transform`) as its own copy of the 304-byte struct;
with a dozen such calls inlined into one vertex stage those copies were a
fifth of a line or bar pipeline's compile time. A draw function that hands
the transform to more than one call therefore reads it once, `let tf =
transform;`, and passes `tf`; a helper called from such a function takes it
as its first parameter (`line_stroke_vertex`, `step_prefix_px`). Reading a
member (`transform.pixel_to_ndc`) is not a read of the whole. The arithmetic
is unchanged. `a_draw_function_reads_the_whole_transform_once`
(`shader_assembly.rs`) holds every fragment outside `gpu_pick/` to it.

**One projection per placement helper**
([#363](https://github.com/shim9610/figgy/issues/363)). A software GPU
compiler (Chromium's SwiftShader) pays for every inlined copy of
`data_to_ndc`, and with the full set's axis cuts, probability, log and polar
paths each copy is large. A helper that projects several points, or one point
per orientation branch, calls it once inside a short loop and picks the
arguments and the result component with `select`: `box_slot` (the slot's two
edges, either orientation), `box_along`, `category_bar` (the bar's two ends
and the slot's two edges), the range bar's two ends, the violin pick's two
curve ends, and the value label's radar spoke ends and member search. The
values are the same as one call per branch; with the full set the violin
pick kernel compiled in 53.1 s before and 1.6 s after
(`ci/shader-compilation.md`).

---

---

### Coordinate sample validity (line, scatter, arc and vector)

Nonpositive coordinates on logarithmic axes are omitted without changing source
columns. A line segment is omitted when either endpoint is invalid; arc length
also skips that segment so dashes and stars do not advance across the gap.
Vertices collapse to a finite position outside the viewport instead of depending
on NaN propagation. Bars and errorbar extents keep their own clipping rules.
In polar mode a sample whose radius is below the axis start is invalid too
(`polar_sample_valid`), so a line breaks there instead of folding through
the centre. Primitives that reach past the outer ring, into the hole or
across a sector edge (a sample outside the sector included) are cut there by
the fragment stage: every vertex entry of `scatter_columnar.wgsl` and
`line_columnar.wgsl` writes the `polar_px` / `polar_limits` / `polar_sector`
varyings (from `polar_clip_offset` / `polar_clip_limits` /
`polar_clip_sector`) and every fragment
entry starts with `polar_fragment_visible`, since the transform bind group
is vertex-visible only.

`polar_unproject(t, px)` (`polar.wgsl`, #208) is the inverse of
`polar_ndc`: from a pixel offset from the centre (`polar_clip_offset`, the
draw's pixel frame, y up) it returns the angle value in the turn `atan2`
returns (before any wrap), the radius axis `t` as `axis_pair_to_t` gives it,
and their derivatives per pixel (`d_angle`, `d_ty`). The centre has no
angle: its derivatives are zero. CPU twin: none; the polar heatmap tests compute
expected pixels from `polar_geometry` and `polar_angle_map`.

The code is the fragments [`data_render/common/sample_validity.wgsl`](common/sample_validity.wgsl) (`sample_valid`, the ternary test and the polar clip's varyings) and [`data_render/common/polar.wgsl`](common/polar.wgsl) (`polar_ndc`, `polar_unproject`, `polar_sample_valid`, `polar_fragment_visible`; basic twin `polar_basic.wgsl`, "Two assemblies of every module" above), spliced into each module that needs them by `assembled!` (`shader_assembly.rs`).

## 5. 격자 샘플링(group 2)과 공통 블록 밖의 정의

격자 샘플링 블록은 행렬의 Z값을 읽고 셀 내부의 이중선형 보간값과 해석적 기울기를 계산한다. 채움·등고선 렌더링(`field_columnar.wgsl`의 `fs_main` / `fs_contour`)과 라벨 앵커 계산(`contour_anchor.wgsl`의 뉴턴 투영)이 같은 바인드 그룹과 함수를 사용해야 한다. 서로 다르면 라벨이 등고선에서 벗어날 수 있다.

`locate`의 `lattice` 인자는 검색할 격자를 정한다. 채움은 `Shading`에 따른 사각형 격자를, 등고선은 실제 Z값이 있는 표본 격자를 사용한다. 두 경우 모두 같은 이진 탐색을 수행한다.

The binary search is three functions, `locate_begin` (the bracket, or a miss), `locate_step` (one halving) and `locate_end` (the cell and its fraction); `locate` runs them with its own loop. `contour_sample` is `locate_sample_cells` followed by `contour_sample_cells`, which evaluates the located cell. `locate_sample_cells` searches the sample lattice along x and then y in one flat loop with one call site of each search function, so it compiles one search, not one per axis; the contour pick and the floor contour pick name the cells it returns instead of searching again (#465). A caller that already loops, the polar foot-point walk below, takes the same three functions one halving per iteration of its own loop, so the search is not a loop inside it.

A compiler that inlines every call (Chromium's SwiftShader, lavapipe) compiles each call site of `axis_t` again, and in the full set `axis_t` carries the probability scales and axis breaks (`axis_pair_to_t`). So `axis_t` has one call site of `axis_pair_to_t`, its arguments chosen per axis, and `boundary_t` one call site of `axis_t`, its pair chosen per lattice (#465). The values are the ones the branches computed.

`level_colors`(binding 5)는 앵커 셰이더에서 읽지 않지만 바인드 그룹 배치를 맞추기 위해 공통 블록에 둔다. WGSL은 사용하지 않는 전역 선언을 허용한다.

대응하는 CPU 정의는 `field.rs::GridColumnGpu`(8바이트), `field.rs::FieldParamsGpu`(144바이트), `create_field_data_bind_group_layout`이다.

The fit reduction (`gpu_errorbar.wgsl`) splices the pair arithmetic fragment rather than the whole grid block, so the GPU fit bounds and the drawn field use the same rounding.

The block is two fragments: [`data_render/common/grid_pair.wgsl`](common/grid_pair.wgsl) (the pair arithmetic and `pair_value`, which the errorbar and fit reduction modules splice too) and [`data_render/common/field_grid.wgsl`](common/field_grid.wgsl) (`GridColumn`, the `FIELD_*` flags, `FieldParams`, the group 2 bindings and the sampling), spliced in that order by `assembled!` (`shader_assembly.rs`).

**Polar lookup** (`field_lookup`, `field_grid.wgsl`, and its polar half `field_polar_lookup`, `field_polar.wgsl`, #208). Every field
entry that locates a cell first turns the fragment's (or the cursor's)
chart-area `t` into lookup `t` with `field_lookup(t, lattice)`, which also
returns the lookup `t`'s derivatives per pixel (`jac_x`, `jac_y`). On a
rectangular chart it returns `t` and the axis-aligned `pixel_to_ndc / 2`
(the identity). On a polar chart it
takes the pixel offset (`polar_clip_offset`), misses outside the outer ring,
inside the hole and outside the sector (`polar_fragment_visible`), inverts
the placement (`polar_unproject`, §4), wraps the angle into the turn that
starts at the grid's low angle boundary (`boundary_t` at 0 and at the
count), and carries the Jacobian. `fs_main`, `field_pick_cell` and
`selected_cell_coverage` look up on the quad lattice; `contour_paint`,
`field_pick_contour`, `selected_contour_coverage` and the anchor pass
(`anchor_seed`, whose Newton steps then run in (angle, radius)) on the
sample lattice. The polar contour metric (`contour_metric_at`) carries the
axis-`t` gradient to pixels, `g = dz.x · jac_x + dz.y · jac_y`, and the
bilinear Hessian `Jᵀ H J`. That only starts the distance: along a pixel line
the polar field is not a quadratic, so `contour_level_distance_at` finds the
closest point on the level set by foot-point iteration
(`CONTOUR_POLAR_FOOT_STEPS`, 4; `contour_foot_begin`, then the walk
`contour_foot_walk` / `contour_foot_advance`, which live in
`field_polar.wgsl` so the basic set compiles none of it, #453): at the current point the
level set is linearized from the field read through `field_lookup` and the
located cell (`contour_sample_cells`), and the point moves to the foot of
the perpendicular from the fragment. The distance is the Euclidean pixel
distance to the isoline; the paint, the pick and the selected-level
highlight read it. The walk is advanced by its caller's own loop, one
iteration at a time: an iteration looks the current point up, begins or
halves one axis's cell search (`locate_begin`, `locate_step`; the two axes
share one call site of each), or takes the step from the located cell. The
paint (`contour_paint`) and the pick (`field_pick_contour`) run it inside
their one flat loop over the levels (the paint: the candidates of each level
block), and `contour_level_distance_at` (the selected-level highlight) in a
loop of its own, so no foot-point step and no cell search runs as a loop
inside another loop. Chromium's SwiftShader compiles a fragment entry at its
first draw and a compute entry when its pipeline is created. With the
foot-point loop nested in the loop over the levels it passed 12 GB on the
contour entries, and with the cell search nested in the foot-point step it
took 24 to 30 s and 0.7 GB per contour entry. `locate`
returns the bracket's boundaries (`CellHit.lo_t`, `hi_t`), which
`contour_sample` takes for the cell's span instead of transforming them
again. A rectangular chart keeps
`contour_level_distance_px`. The
picked cell's outline is the annular sector between its boundaries as a
`radial_sector.wgsl` `Sector`, measured by `footprint` as the rose wedge is
(`polar_cell_coverage`). An anchor's pixel is its polar placement
(`data_to_ndc`), and its tangent step is a thousandth of the range, so the
label frame's chord turns with the isoline's screen tangent. The fragment
splices `projection.wgsl` and `sample_validity.wgsl` beside it: the field
and anchor modules do.

**Diagonal lookup** (`FIELD_DIAGONAL`, `FieldProjection::Diagonal`, #663).
With the flag set, `field_lookup` hands its rectangular answer to
`field_diagonal_lookup`: the chart point's x is a position and its y a
distance `d`, both on linear axes (refused otherwise at registration), and
the lookup `t` is the x axis `t` of `x − d/2` and of `x + d/2`, computed as
the point's own x `t` moved by `d/2` of the x range in panel units (only `d`
is unprojected from the y axis). A negative `d` is a miss. The Jacobian is
`jac_x = (s, s)` and `jac_y = (−k, k)`, one pixel along y moving the two
coordinates apart. `field_y_axis()` makes `locate` and `boundary_t` read the
y coordinate column on the x axis (0) instead of the y axis (1), so the fill,
the cell pick and `selected_cell_coverage` locate the turned cell with the
grid's own search. The picked outline measures each lookup coordinate's
distance to the cell's edges in pixels through its gradient's length
(`length(vec2(jac_x.c, jac_y.c))`), which for the turned cell is the
distance to the diamond's edges. Contours, the hexagonal lattice and the
polar lookup are never combined with it (`RuleKind::DiagonalContours`,
`DiagonalHexagonalGrid`, `DiagonalChart`).

**Hexagonal lattice** (`FIELD_HEXAGONAL`, `GridLayout::Hexagonal`, #134).
With the flag set, `field_cell_sample`, `field_pick_cell` and
`selected_cell_coverage` take `hex_cell(t)` instead of the per-axis `locate`:
the lattice's origin and pitches are `x[0]`, `y[0]`, `x[1] − x[0]`,
`y[1] − y[0]` read from the pool (`hex_lattice`), the cell of column `c`,
row `r` is centred at `(x[c], y[r] + (c & 1) · py / 2)` (`hex_center_t`),
and the fragment's cell is the nearest centre, in the lattice's own metric
(`hex_lattice_offset`: axis fractions scaled so the pitches are those of the
regular hexagon of unit side, 1.5 across the columns and √3 along them; on a
lattice regular in data units this is the data metric up to a uniform scale,
and on any other the cells are stretched hexagons, #259), among
the column nearest its x, the row nearest its y in that column and that
cell's six neighbours (`hex_neighbor`). A candidate past the lattice's edge
stays a rival and never answers, so a border cell is a whole hexagon. The
selection outline is `width_px` inside the nearest of the six bisectors
(`hex_edge_distance_px`, the bisector's lattice-metric normal scaled into
pixels). Nothing per cell is stored; the lookup is O(1) per fragment.

**Cell style** (`FIELD_CELL_STYLE`, #827). A rectangular heat map's
border, gaps and outlined cells are drawn by their own entries,
`fs_field_cell_style` (`PrecisePipeline::FieldCellStyle`) and
`pick_field_cell_style` (`DataPickKernel::FieldCellStyle`), so a plain heat
map's `fs_main`, `field_cell_sample` and `pick_field_cell` stay as they
were. `field_cell_box` locates the cell's indices along x and y (`xi`,
`yi`) and its edges in axis `t` (`edges`, from `CellHit.lo_t` and
`hi_t`). The lists follow the grid's columns in the same `GridColumn`
table from entry `FieldParams.cell.x`: the gap indices along x, then along
y (each in `base`, with the gap's own width in render pixels as f32 bits
in `len`, #922), then the outlined cells (`base` = x, `len` = y), each
strictly increasing and binary-searched (`field_cell_gap_half`,
`field_cell_outlined`). `field_cell_edge_px` gives the pixel distance to
the cell's four visible edges, an edge with a gap moved in by half that
gap's width; `cell_px.y` is the widest gap and skips the search when it
is 0. A negative distance is in a gap.
`field_cell_style` leaves a gap clear, lays the border (`cell_px.x`, centred
on the visible edges) and then the outline (`cell_px.z`, inside them) over
the fill, premultiplied; the cell style's pick asks `field_cell_in_gap` at
the same pixel centre, so a gap picks nothing. Nothing per cell is stored.

**Colour images** (`FIELD_RGB`, `DataRenderType::RgbImage`, #139, and
`DataRenderType::ChannelImage`, #662). The drawn channels' grids share one
`GridColumn` table: channel `k`'s table starts `k · FieldParams.image.x`
entries in (the channel stride is the first grid's column count;
`grid_value_in(c, r, offset)` reads a table entry at an offset), and
`image.z` channels are drawn. Their windows are the `levels` binding, four
f32 a channel (the f32 pairs of the low and the high end, `levels[4k..4k +
4]`), and their colours `level_colors[k].rgb` with the gamma in `.a`: no
binding is added, and the channel count is a loop bound read from the
params, never a constant (rule 10). With the flag set, `fs_main` paints
`field_image_color` instead of the ramp: each channel is
`field_fill_sample` at the located cell (flat, or the bilinear blend under
`FIELD_INTERPOLATED`) mapped linearly from its window to 0..1 and clamped
(`field_image_channel`), raised to its gamma where that is not 1 (`pow`
only above 0), times its colour; the channels add, the sum is clamped to 1
and premultiplied by `opacity`. `image.w` says what a channel without a
value does: 1 (an RGB image, three channels in pure red, green and blue
with its range as every window, the same arithmetic as before #662) leaves
the cell unpainted; 0 (a channel image, whose hidden channels are not in
the tables) adds nothing, and a cell no channel covers is unpainted. The
pick gate (`field_image_paints`) answers by the same rule. The stop table
is one padding entry (`stop_count` 0) and `nan_color` is transparent. The
`Shading` lattice, the cell pick and `selected_cell_coverage` are the
heatmap's.

<a id="51-field-only-contour-lookup-metadata--group-2-binding-6"></a>

### 5.1 행렬 셰이더의 등고선 검색 메타데이터(group 2, binding 6)

`field_columnar.wgsl`은 공통 블록 밖에서 binding 6을 선언한다. 레벨 32개짜리 블록마다 `[finite_count, negative_infinity_count]`라는 u32 두 개, 총 8바이트를 기록한다.
`finite_count`는 binding 3 블록 앞부분에 정렬해 둔 유한 레벨 수이며 선·밴드 이진 탐색의 범위를 정한다. `negative_infinity_count`는 밴드 계산의 분자에만 더하고 선 후보에는 포함하지 않는다. NaN과 양의 무한대는 검색과 분자에서 모두 제외한다. 레벨이 없어도 WebGPU의 크기 0인 스토리지 바인딩을 피하려고 `[0, 0]` 하나를 업로드한다.

CPU 구조체는 `contour.rs::ContourLookupMetadataGpu`(8바이트)이며 `create_field_data_bind_group_layout`의 프래그먼트 전용 binding 6에 연결된다. 버퍼는 `create_field_data_bind_group`이 `FieldTables`로 받은 다른 group 2 표와 함께 만들고, 반환하는 바인드 그룹이 보관한다. 할당량은 다른 표와 같은 `ChargeTally`에 실제 바이트 수로 합산해 `GpuResourceKind::FieldTable` 항목으로 기록한다.

### 5.2 Point value maps — group 3 (mapped scatter entries)

Outside the common block, `scatter_columnar.wgsl`'s mapped entries (`vs_mapped`,
`vs_pick_ring_mapped`) bind group 3 for a series' continuous value maps
(`point_color_map` / `point_size_map`). Binding 0 is `PointValueMapParams`
(64 B; CPU twin `value_map.rs::PointValueMapParamsGpu`): the colourbar's bounds as
hi/lo pairs, already log10 when `VALUE_MAP_LOG_Z` is set, the size domain as
hi/lo pairs, `(min_px, max_px)` already multiplied by the export scale, the
flags, the stop count and the premultiplied `nan_color`. Binding 1 is the
colourbar's ramp control points, straight RGBA, at least one entry. A mapped
series without value maps binds the renderer's neutral params (every flag
clear), so the layout is always satisfied.

The value columns arrive as per-instance vertex slots 4 and 5 (hi/lo pairs,
X bound as filler when a map is absent). `value_ramp_t` and `value_map_radius`
are one-line wrappers over the shared ramp and size-map functions of §5.4 (the
field and vector shaders carry the same ramp, the pick shader the size map),
and `value_ramp` adds only the stop lookup, with its zero- and one-stop cases,
around `ramp_segment` / `ramp_blend`. Precedence inside
`resolve_mapped_style` is override > value map > table slot > base; a hidden
point (non-finite size value) carries a negative radius and is masked unless an
override sets its radius. Nothing derived per point is uploaded: colour and
radius are computed on every draw from the bound columns.

The colour-mapped stroke of a streamline series (§5.6) binds the same
group 3 in its mapped line pipeline and reads it in the fragment stage, so
the layout is visible to both stages. The line module declares its own copy
of `PointValueMapParams` (held to the Rust struct like the scatter one) and
its stop lookup `line_value_ramp`; the ramp is the shared one.

### 5.3 Vector fields — group 2 (assembled vector shader)

The vector shader is not one file: `VECTOR_POINTS_SHADER` /
`VECTOR_GRID_SHADER` (`vector.rs`) splice the common fragments
(`transform`, `style`, `projection`, `sample_validity`), the projection
(`vector/project_cartesian2d.wgsl`), the input layer
(`vector/vector_input_common.wgsl` with the `ramp` fragment, then
`vector/vector_input_points.wgsl` or `vector/vector_input_grid*.wgsl` with
the `grid_pair` and `data_pick` fragments), `common/arrow.wgsl` and
`vector/vector_entry.wgsl`, in that order. The grid input places an `Edges`
arrow on the field's cell centre with the field's own `midpoint_grid_pair`.

**3D form (#211).** `VECTOR_POINTS_3D_SHADER` draws a point vector on a 3D
chart: the point form with the flat projection `vector/project_cartesian2d.wgsl`
replaced by `common/project_3d.wgsl` (§5.21) and `vector/project_box3d.wgsl`,
and `vector/vector_entry_3d.wgsl` appended; nothing else differs
(`the_3d_form_replaces_only_the_projection` holds this). Both projection
fragments define the same interface: `VectorSample`, `ArrowPx` (which carries
`depth`, the NDC depth at the tail and tip; the flat fragment sets 0),
`project_arrow` and `arrow_clip(corner, arrow)`, the clip position of a quad
corner in pixels. The flat `arrow_clip` is `px_to_clip(corner)`; the box one
extrapolates the depth linearly along the tail → tip screen axis, which is
exact because NDC depth is affine along a projected line. The entry's body is
`vector_vertex(vertex_index, instance_index)`, which `vs_main` returns and the
3D pick entry reuses, since WGSL cannot call an entry point. Under `VECTOR_FLAG_THREE_D` the
point input reads the anchor height (`height_base` / `height_len`) into
`origin_*.z` and `w` (`w_base` / `w_len`) into `vector.z`; the 2D modules
never set it.

`project_box3d.wgsl::project_arrow` hides an arrow unless its anchor is a
valid box point (`view3d_point_valid`). `Data` puts the tip at
`origin + scale · (u, v, w)` through `pair_add` and hides the arrow when the
tip is not a valid box point, as a 3D line drops a segment whose end leaves
the box. `Pixels` carries the vector into box space by each axis's local
derivative (`box_t_per_unit`, exact on a linear axis, local on a log one) and
scales it to `scale · |(u, v, w)|` pixels in the screen plane at the anchor,
measured by projecting a small step perpendicular to `view3d.eye`. The tail
and tip are placed at the front of a tube of half the head width
(`project_box_front`). `vector_entry_3d.wgsl` holds `vs_3d_pick` /
`fs_3d_pick`: the same placement, and `(view3d_pick_id(), 1, instance, 0)`
where `arrow_coverage` is at least 0.5, so the shaft and the head pick where
they paint. The draw pipeline (`View3dPipeline::Vector`) and the pick
(`View3dPipeline::VectorPick`) bind the surface group (bindings 4 and 5) as
group 3 and take `surface_mesh::point_depth_stencil`; the draw converts
coverage to sample coverage on a multisampled composite, as the 3D markers
do. The picked ring is the 3D marker ring (`vs_pick_ring_3d`) at the anchor
with half the head width as its radius.

**Path form.** `VECTOR_PATH_SHADER` draws a streamline series' arrowheads
(`DataRenderType::Streamlines` with `arrows`): the point form's fragments
with `vector/vector_input_path.wgsl` as the input, which splices
`common/arc_walk.wgsl` (§5.6 arc slots) and `common/path_arrow.wgsl`. The
pipeline layout adds group 3, the arc slot data of the line's arc scan
(the arc prefix, the pool and `StarVsParams`), and the draw is indirect:
the scan runs with the arrow spacing in render pixels as its slot pitch,
and `star_indirect` writes `(ARROW_VERTICES, ceil(total / spacing))` (any
number of slots; only the `u32` instance count bounds it). Slot `i` sits at arc `(i + 0.5) * spacing`
(`VectorParams.spacing_px`, the arc pair `arc_slot_position(i, 0.5, spacing)`,
§5.6 arc pairs): `arc_walk_segment` finds its segment (a slot
past the arc, on a NaN gap, on a segment with an invalid sample or past
`count`, the shortest of the coordinate and colour columns, draws nothing),
and `path_arrow_on_segment(xa, ya, xb, yb, arc_a, arc_b, arc)`, called with
the segment's local arc (0 at A, the segment's length at B and the slot's
offset from A), gives the
data-space point at the arc fraction (hi/lo pairs through `pair_add`), the
unit data-space tangent of the segment and the fraction. The colour value
is interpolated between the two samples as the colour-mapped stroke
interpolates it (§5.6). The projection runs in pixel mode with
`scale = head_length_px`, so the arrow is one head long along the tangent,
and the glyph places it with the middle pivot and no shaft: a head centred
on its slot. On linear axes the point lies on the drawn segment; on a
logarithmic axis the data-space interpolation is a sub-pixel off the drawn
chord, and the pick follows the same function (§5.8).

**Edge form (#669).** `VECTOR_EDGES_SHADER` draws a network's edges
(`DataRenderType::Edges`, feature `network`): the point form's glyph,
projection and bindings, with `common/ramp.wgsl`, `common/sketch_noise.wgsl`
and `common/marker.wgsl` for the node size map, then
`vector/vector_input_edges.wgsl` and `vector/edge_entry.wgsl` in place of
the point input and entry. Edge `e` reads its source and target rows from
the `u` and `v` lanes (a `u32` column, an exact pair, or whole-number `f32`)
and both ends from the node series' `x` / `y` columns, so an edge follows
its nodes and nothing per edge is stored. The colour column is `c`, the
width column `w`. The form keeps its table in the grid table (binding 1),
`EDGE_TABLE_WORDS` = 20 words as `GridColumn` pairs (CPU twin
`vector.rs::EdgeTableGpu`): the node count, the node size column, the flags
(size map, area scale, width map, area scale, arrow head, bar head), the
node radius, the gap, the bend, the pieces per edge, the node size map and
the width map. `edge_path` cuts each end at the node's marker radius plus
the gap plus half the stroke (the round cap; the target skips it under a
head). A straight edge without a head is one instance: the glyph's shaft
from cut end to cut end. A straight edge with a head is two, its shaft up
to the head's base (an arrow's length or a bar's thickness back from the
tip) and the head alone, so the shaft's quad is as wide as the stroke, not
the head. A bent edge (`bend` > 0, a quadratic curve bowing to the right of
its direction) is `EDGE_BEND_PIECES` = 16 shaft instances and one head
instance along the tangent at the target, so `count` is edges × pieces.
`vs_edge_selected` redraws the selected edge's instances in the selection
colour, `line_width_px` wider. `pick_vector_edge` lays each edge out once
for all its pieces, one edge per lane, and `pick_reduce_vector_edge` folds
the workgroups' nearest (pick kind `DATA_PICK_KIND_EDGE`, the edge's row in
`index0`; on a tie the later row wins, as the later edge draws on top).

Group 2 is the series' data. Binding 0 is the column pool as read-only
storage (hi/lo pairs, like the field shader's binding 0). Binding 1 is the
grid table (`GridColumn { base, len }`, laid out like the field shader's
binding 1; CPU twin `field.rs::GridColumnGpu`): one padding entry for the
points form, and for the grid form the `u`, `v` and colour grids' columns
appended in that order, each addressed from its own base in `VectorParams`. Binding 2 is the colourbar's ramp control points (straight
RGBA, at least one entry). Binding 3 is `VectorParams` (144 B; CPU twin
`vector.rs::VectorParamsGpu`): the x / y / u / v / colour lanes and lengths,
the 3D form's height and `w` lanes and lengths,
the grid's `cols` / `rows`, the flags, the arrow count, the stop count, the
pivot, the scale (`Data`: the factor; `Pixels`: `px_per_unit` times the
export scale), the pixel sizes (shaft width, head length, head width, minimum
length and the anti-aliasing width, every one already multiplied by the
export scale) and the colourbar's bounds as hi/lo pairs, already log10 under
`VECTOR_FLAG_LOG_Z`, with the premultiplied `nan_color`.

Flags: `GRID` selects the grid input, `COLUMNS_ARE_Y` and `CENTERS` are the
`u` grid's orientation and layout, `SCALE_PIXELS` the scale mode, `LOG_Z` the
colourbar's scale, `COLOR_MAP` whether a colour column or grid is bound and
`THREE_D` (64) the 3D form's height and `w` reads.
`vector_sample(i)` returns the anchor as hi/lo pairs, the (u, v) components
and the colour value: under `Centers` the anchor is the coordinate, under
`Edges` the data-space midpoint of two consecutive coordinates (the field's
cell centre). `project_arrow` turns a sample into a tail and a tip in
chart-area pixels: `Data` adds `scale * (u, v)` to the anchor through
`pair_add` and projects both ends, so the arrow follows the axis transform;
`Pixels` takes the direction from the axes' pixel-per-unit Jacobian
(`axis_px_per_unit`) and the length from `scale * |(u, v)|`. `vector_ramp_t`
and `vector_ramp` wrap the shared ramp functions of §5.4, so a colour-mapped
arrow takes the colour a heatmap cell of the same value would.

The glyph fragment owns nothing but pixel geometry: `arrow_place` applies the
pivot and the minimum length and scales the head down to a short arrow,
`arrow_quad_corner` places the six vertices of the covering quad, and
`arrow_coverage` evaluates the signed distance to shaft ∪ head
(`arrow_distance`) per fragment. The quad reaches half the shaft width plus
the margin past both ends, so the shaft's round end is never cut. Nothing
derived per arrow is uploaded: every draw recomputes the placement from the
bound columns.

Picking follows the draw. A grid vector's typed data pick is the grid input
fragment's compute entry `pick_vector_cell` (bound like the draw, group 0 the
pick transform, group 1 the typed pick query and output, group 2 this
series' group): it walks every instance through `vector_sample`,
`project_arrow`, `arrow_place` and `arrow_distance` and answers the matrix
cell of the nearest drawn arrow, a later instance winning an exact tie. A
point vector is a point pick (§5.8).

### 5.4 Colour ramp and size-map radius

The colourbar ramp is evaluated in three shaders (`field_columnar.wgsl` for
cells, `scatter_columnar.wgsl` for `point_color_map`, the vector shader for
`VectorStyle::color_map`) and the size-map radius in two
(`scatter_columnar.wgsl` and `gpu_pick/*.wgsl`). The maths is one function set,
parameterised on the caller's bounds, so the stop storage binding (which WGSL
cannot pass as an argument) stays the only per-shader line. CPU twins:
`ColorBarOptions::normalized_z`, `ColorMap::sample` and
`PointSizeMap::radius_px`.

The colour ramp is the fragment [`data_render/common/ramp.wgsl`](common/ramp.wgsl) and the size-map radius the fragment [`data_render/common/size_map.wgsl`](common/size_map.wgsl), spliced into each module that needs them by `assembled!` (`shader_assembly.rs`), the pick marker modules included. The map chart (#1041) splices both without the scatter's projection: the ramp writes its log10 out (the same expression as `maybe_log` with `is_log` 1) so it needs no transform fragment, and the radius left `marker.wgsl` for its own fragment.

### 5.5 Marker shape

A marker is drawn by the scatter shader (`fs_main`, `fs_mapped`,
`fs_sketch`) and picked by `gpu_pick/*.wgsl`, and both must answer the same
question: does this pixel belong to the marker? The shape is one function
set: `shape_distance` and its helpers give the signed pixel distance from the
marker's local position `p` (y up, like NDC) to the contour of the base
shape, and `marker_edge` turns it into the coverage edge — a filled marker
covers `d < 0`, an outline (and an open plus or cross) draws a stroke of
half-width `STROKE_HALF_PX` centred on `d == 0`. The fragment covers its pixel
where the edge is below the anti-aliasing width, `max(fwidth(d),
MARKER_AA_MIN_PX)`: coarse derivatives read `fwidth(d)` as zero across a
crease of the distance (a square's diagonal), and `smoothstep` with equal
edges is undefined (#751). The picker's hit distance is
`max(marker_edge(d, filled), 0)` evaluated at the cursor, with the canvas y
axis flipped into the marker's frame. So a pick at distance zero is a pixel
at least half covered, and every painted pixel is within one anti-aliasing
width of a zero-distance pick. The radius is the drawn one: the series or
mapped radius times the display scale, through `visual_shape_radius`; the
stroke half-width is in physical pixels and does not scale.

Nothing a marker draws lies farther than `visual_shape_radius +
QUAD_MARGIN_PX` from its centre on either axis (the quad `vs_main` emits),
which is the reach the picker's axis gates allow around each centre.

CPU twin: the `marker_*` functions of `tests/support/cpu_twin.rs` (`cpu_twin::styled_marker_distance`).

The functions and constants are the fragment [`data_render/common/marker.wgsl`](common/marker.wgsl), spliced into the scatter and pick marker modules by `assembled!` (`shader_assembly.rs`).

The picked ring (`vs_pick_ring`, `vs_pick_ring_mapped`) is drawn around the
same marker: its centreline lies `radius_extra_px` (`Style.cap_half_px`)
past `marker_extent_px`, the farthest point where `marker_edge <= 0` (the
contour's circumradius at the visual radius, plus `STROKE_HALF_PX` for an
outline), taken at the drawn radius and shape (the mapped entry resolves
both per point; a size map's hidden point draws no ring). Under a stylized
draw style `ring_marker_extent_px` uses the §5.7 envelope the picker picks:
the sketch wobble added, a Milkyway planet's ring band or rim glow, a
Constellation star's sprite disc. These are scatter-shader functions only;
`pick_draw_agreement` measures the ring against the exported marker.

### 5.6 Line stroke

A line is drawn by `line_columnar.wgsl` (`vs_main` / `vs_sketch` with
`fs_main` or `fs_constellation_line`) and picked by `gpu_pick/*.wgsl`, and both
answer the same question per pixel. Every step piece of a segment is
extruded into a rectangle with square caps, `max(line_width_px, 1) / 2` wide
either side: `line_stroke_distance` is its signed distance in the piece's
`(along, side)` frame, and the stroke covers a pixel where it is below the
anti-aliasing width. A dashed stroke is on where `dash_pattern_on` says so at
the interpolated arc position, which is the cumulative arc prefix of
`line_arc.wgsl` at the piece's ends (`arc_start - half_w` at the A-side
corners, `arc_end + half_w` at the B-side ones). A sketch stroke subdivides
each piece into `SKETCH_SUBDIV` spans whose knots are displaced along the
normal by `sketch_line_offset_from` at their arc position, and the fragment
evaluates the same rectangle in the undisplaced `(along, side)` frame.

**Step pieces.** The pieces are the fragment
[`data_render/common/line_step.wgsl`](common/line_step.wgsl), spliced into
the line, line_arc and pick line modules, so all of them split a segment the
same way:

```wgsl
struct StepPiece { x0: vec2<f32>, y0: vec2<f32>, x1: vec2<f32>, y1: vec2<f32>, axis: u32 };
const STEP_AXIS_NONE: u32 = 0u;  const STEP_AXIS_X: u32 = 1u;
const STEP_AXIS_Y: u32 = 2u;     const STEP_AXIS_POINT: u32 = 3u;
fn step_piece_count(mode: u32) -> u32
fn step_piece(xa, ya, xb, yb: vec2<f32>, mode: u32, k: u32) -> StepPiece
fn step_piece_end(t: Transform, p: StepPiece, a: vec2<f32>, b: vec2<f32>) -> vec2<f32>
fn step_piece_dir(t: Transform, p: StepPiece, dir: vec2<f32>) -> vec2<f32>
fn step_piece_len_px(t: Transform, p: StepPiece) -> f32
```

- `step_piece` is piece `k` of segment `a → b` under the mode word (bits
  0-1 the step mode, bits 4 and up the polar arc pieces; `step_piece_count`
  is how many). Its corners are `(hi, lo)` pairs in data space, so every
  reader projects the same points.
- `axis` names the coordinate the piece's two corners share in data space:
  `STEP_AXIS_X` for a riser (equal x), `STEP_AXIS_Y` for a run (equal y),
  `STEP_AXIS_NONE` for a linear segment or a polar arc piece. A piece whose
  two corners are one data point (a repeated sample, such as the join rows
  of a monotonic line's envelope, or a riser between equal values) is
  `STEP_AXIS_POINT` (#277), decided by comparing the data-space corners,
  never the two projections.
- `step_piece_end(t, p, a, b)` is the projected end given the projected
  start `a`: a riser copies `a.x` into `b`, a run copies `a.y`, so the shared
  coordinate is not projected twice (#63: Metal may contract one evaluation
  and not the other, and an ulp across a piece far shorter than a pixel
  tilted the square-capped quad by about a degree). A vertex stage that
  divides NDC into pixels calls it again after the division. A
  `STEP_AXIS_POINT` piece returns `a`, in any projection. On a polar chart
  (`polar_angle.x > 0.5`) nothing else is copied: the data axes map onto
  rings and spokes.
- `step_piece_dir(t, p, dir)` is the piece's unit direction in pixels,
  exactly along its axis: a riser keeps only the sign of `dir.y`, a run only
  the sign of `dir.x`, since copying the shared coordinate can still leave
  an ulp in the difference in Metal's vertex stage (#63). A
  `STEP_AXIS_POINT` piece returns zero, so its quad collapses on every
  backend instead of drawing a stroke-wide square cap.
- The ternary entry (`vs_ternary`) and the 3D entry (`line_3d_vertex`) take
  the linear piece and reset `axis` to `STEP_AXIS_NONE`: their third
  component (`c` or the height) places the ends too, so equal x and y are
  not one point there.

CPU twin: `line_step::line_pieces` (test support) gives the same corners; it
has no `axis`.

**Arc pairs.** The prefix holds each point's cumulative arc as a 64-bit
fixed-point integer of `ARC_UNITS_PER_PX` (65536) units per pixel, stored as
`vec2<u32>(low word, high word)` (8 bytes per point). Integer sums are
exact and associative, so the prefix keeps 1/65536 px resolution up to 2^48
px in any order a scan adds (the resident scan and the streamed replay give
the same words), and no compiler can fold them the way it may fold an
error-free float sum: an f32 `(hi, lo)` two-sum loses its low part on
lavapipe. `line_arc.wgsl` rounds each segment's f32 length to units
(`arc_from_px`) and adds them with `arc_add`. Every reader takes a
segment's arc as an origin, the pair at A, plus a small f32 offset along
it: the segment's length is `arc_delta(arc_b, arc_a)`. A value the reader
derives from the absolute arc reduces the origin exactly first, by integer
long division (`arc_divide`) by a step rounded to units (`arc_divisor`).
`arc_dash_phase(origin, period)` is the origin modulo the dash period, so
`dist_px` is that phase plus the offset; `arc_noise(origin, offset,
wavelength, seed)` takes the noise lattice cell of the origin (`arc_cell`,
the quotient wrapped into `u32` as `sketch_noise` wraps its index, and the
fraction) and walks the offset from there, which is the sketch wobble
(`sketch_line_offset_from`) and the Milkyway clump and population noise. An
arc slot's position is `slot` whole pitch steps in units plus its offset
(`arc_slot_position`), compared with the prefix by `arc_less`, and
`star_indirect` counts slots in the same units. A period or a wavelength is
thereby rounded to 1/65536 px, which moves a pattern by less than 2e-5 px
per repetition. The fragment is
[`data_render/common/arc_pair.wgsl`](common/arc_pair.wgsl); every module
that splices `line_stroke.wgsl` or `arc_walk.wgsl` splices it before them.
The cost per reader is one 64-step integer division per vertex that reduces
an origin (the dash phase, a noise cell) and per surviving star.

The picker inverts that extrusion at the cursor: it projects the cursor onto
the piece, removes the knot displacement interpolated at that position, and
evaluates `line_stroke_distance` and `dash_pattern_on` there. The knot weight
is not clamped to its span: a multisampled pixel whose centre lies past a
strip's square cap but whose sample lies inside it is shaded with the end
span's attributes extrapolated to the centre (`dist_px` and the displaced
side), so the picker extrapolates the same span the same way, as the
precise stroke's straight `dist_px` does (#114). Its exact pass
binds the line's arc prefix (group 2, `pick_arc`, the same arc pairs) — the buffer the line was
drawn with, from the renderer's arc cache under the same key — so the dash
phase and the wobble are the drawn ones. A streamed series is picked without
it: its dashes pick as a solid stroke and its
sketch wobble as the envelope `±amplitude_px`. In a dash gap the hit distance
runs along the stroke to the nearer dash of the same piece. A Milkyway
ribbon is never dashed; its strip and the star field scattered along it pick
as one rectangle of the larger half extent (`gpu_pick/engine/query.rs::
milkyway_line_half_extent`), since the star positions are hashed per slot.

CPU twin: `cpu_twin::line_segment_pick` (precise strokes and dashes) with
its arc sum.

**Closed lines.** A radar outline (`DataRenderType::Radar`) is a closed
line: `ColumnLineLayer.closed` makes `draw_line_layer` issue one more
instance after the `n - 1` segments, with slots 0/1 bound at the last
value and slots 2/3 at the first, so the closing segment runs through the
same `vs_main` / `fs_main` and stroke as every other segment (the precise
entries do not read `instance_index`). A closed fill
(`ColumnAreaLayer.closed`, `line.rs::draw_area_closing`, on a full polar
circle only, because in a sector the closing piece would overlap the
drawn ones) is the same extra instance of `vs_area`. The picker reads the
flag as `PickQueryParams.line.z` (0 or 1): `pick_next_point` in
`gpu_pick/core.wgsl` is the point after a vertex, the first after the
last on a closed line, and `pick_starts_segment` whether a vertex starts a
drawn segment, the last one too on a closed line; the line and area
candidates and `pick_segment_endpoint` take their B endpoint from it, and
a closed line is scanned directly (no gate texture). A closed fill's
segment count is the vertex count.

**Colour-mapped stroke.** A streamline series with a colour column draws
its stroke with `vs_main_mapped` / `fs_main_mapped`: the precise stroke of
`vs_main` (its body is `line_vertex`), with the value column bound as
vertex slots 6/7 (hi/lo pairs, one value shifted like x / y; eight slots,
the WebGPU default limit) and the point value map as group 3 (§5.2); the
pipeline layout holds the value map's layout at group 2 too, bound to the
renderer's neutral value map, which the shader does not read. Each corner
carries the value at its position along the unclipped segment (square cap
and viewport clip included), so the fragment's interpolated value runs
linearly from A's to B's along the drawn segment, and `line_value_color`
maps it through the colourbar's ramp (`nan_color` where it cannot be
placed). The stroke's coverage, dash and polar clip are `fs_main`'s.

**Arc slots.** The Milkyway star pass (`vs_stars`) draws one instance per
slot along the polyline's total pixel arc, the count the scan's
`star_indirect` kernel writes into a `DrawIndirect` buffer (`(6,
ceil(total / pitch))`, counted in arc units, any number of slots;
only the `u32` instance count bounds it). The cost grows with the drawn arc, not with `n`: one 6-vertex
instance per slot, each a binary search over the prefix, so a draw is
`O(slots · log n)`; `milkyway_stars_draw_past_two_million_arc_slots`
measures a 2.8 M-slot series; the host budgets this cost. Its vertex stage binds
no vertex buffers: group 3 is the arc prefix, the pool and `StarVsParams`
(`n_points`, the x / y lane bases and the step mode word; CPU twin
`line_arc.rs::StarVsParams`, layout
`stylized.rs::create_star_data_bind_group_layout`), and
`arc_walk_segment(n, arc)` finds the segment holding a slot's arc
position (an arc pair) by binary search over the prefix: the last `g` with
`star_arc[g] <= arc`, at most `n - 2`. A NaN gap adds nothing to the
prefix, so a slot on a gap's boundary lands on a zero-length segment or
on the drawn one after it, and a caller drops a slot whose segment has no
arc length. The declarations and the search are the fragment
[`data_render/common/arc_walk.wgsl`](common/arc_walk.wgsl).

The stroke constants, `line_stroke_distance` and `sketch_line_offset` are the fragment [`data_render/common/line_stroke.wgsl`](common/line_stroke.wgsl), spliced into the line and pick modules by `assembled!` (`shader_assembly.rs`). `dash_pattern_on`, `dash_gap` and `dash_period` are the fragment [`data_render/common/dash_pattern.wgsl`](common/dash_pattern.wgsl), spliced before it and into the bar module for the dashed box median (§5.15, #901). The noise they use is [`data_render/common/sketch_noise.wgsl`](common/sketch_noise.wgsl).

### 5.7 Styled markers

The stylized draw styles replace the precise marker with their own entry, and
the picker follows the entry the chart's style draws with
(`gpu_pick/types.rs::GpuPickDrawStyle`, the shader's `styled` modes):

- **Sketch** (`fs_sketch`) perturbs `shape_distance` by
  `sketch_marker_distance`'s angular noise, seeded per marker from the
  style seed, the series salt (`Style.series_salt`, `fnv1a(series_id)`) and
  the global point index; the picker evaluates the same function, so a
  sketch marker picks exactly. Sketch strokes are §5.6's.
- **Milkyway** draws a planet (`fs_planet`): the disc, the rim glow where
  `planet_rim_glow` stays above `PLANET_ALPHA_FLOOR`, and the ring band
  between `RING_INNER` and `RING_OUTER` at the hashed position angle
  `planet_ring_phi`, all inside the quad `vs_planet` emits. The picker uses
  the same functions; the ring band is the envelope of the baked ring
  texture, whose density is data, not a shader constant.
- **Constellation** draws a PSF star (`fs_constellation_star`) of radius
  `constellation_star_radius` in a quad of four times that plus
  `QUAD_MARGIN_PX`. Its brightness and tint are hashed and its sprite is a
  baked texture that fades to zero inside the disc the quad inscribes
  (`stylized.rs::bake_psf_rgba`), so that disc is what picks. A zero star or line
  opacity draws nothing and picks nothing.

CPU twin: `cpu_twin::styled_marker_distance`.

The functions and constants are the end of the fragment [`data_render/common/marker.wgsl`](common/marker.wgsl), after the marker shape and the size-map radius.

### 5.8 Arrow glyph

A point vector series (`DataRenderType::Vector` with `VectorComponents::Points`)
is picked on the arrow the assembled vector shader draws, not at its anchor.
The pick shader's `pick_vector_candidate` repeats the draw's `vector_sample`
(the shortest of the anchor, component and colour columns bounds the arrow
count; a non-finite component draws nothing) and `project_arrow` (the `Data`
tip through the axes, or the `Pixels` direction through
`axis_px_per_unit_at`), then calls the glyph's own `arrow_place` and
`arrow_distance`. The draw frame is y-up framebuffer pixels, and the picker
works in it too (`pick_data_px`, `pick_cursor_px`). A zero vector, an arrow under `min_length_px` and an arrow with a
non-finite end are not drawn and do not pick.

`ARROW_SHAFT_MIN_PX` keeps the head-only arrow (shorter than its head) from
growing a round dot at the tail: the fragment stage recomputes the length from
the pivot-shifted tail and tip, and that rounding can leave a shaft of a
few ulps whose round end the draw would paint and the pick would not.

CPU twin: `cpu_twin::vector_arrow_distance` with `arrow_place` /
`arrow_distance`.

**Streamline arrowheads** pick with their line: under
`PICK_VARIANT_PATH_ARROWS` (128), `pick_line_candidate` also runs
`pick_path_arrow_candidate` for the segment. The exact pass binds the
line's arc prefix (`pick_arc`, scanned with the arrow pitch, the draw's
cache key), and `PickQueryParams.vector_min.y` is the spacing in canvas
pixels and `vector_px` the head (length, 0, length, width). The segment
tests the three slots nearest the cursor's arc position on it (the
cursor projected onto the segment, the slot index taken from its arc pair
by `arc_cell`), each through the draw's
`path_arrow_on_segment`, the pixel-mode projection one head long along
the tangent through `axis_px_per_unit_at`, `arrow_place` with the middle
pivot and no shaft, and `arrow_distance`. A hit is the segment's
`PICK_KIND_LINE` candidate naming its nearer endpoint by the stroke's
rule; the heads are drawn under the stroke, so an exact tie keeps the
stroke. The per-axis gate reach (`line_px.z`) grows by a head's half
diagonal, since a head is centred on the path. The pick line modules
splice `arrow.wgsl` and `path_arrow.wgsl` for it; the CPU twin does not
model the heads, which `pick_draw_agreement` holds to the paint.

The glyph (the `ARROW_*` constants, `ArrowStyle`, `ArrowPlacement` and the `arrow_*` functions) and `axis_px_per_unit_at` are the fragment [`data_render/common/arrow.wgsl`](common/arrow.wgsl), spliced into the vector modules and the pick vector module by `assembled!` (`shader_assembly.rs`). Its pair step `pair_add` is in [`data_render/common/grid_pair.wgsl`](common/grid_pair.wgsl), which every module splicing `arrow.wgsl` splices too.

### 5.9 Material surface

Bars, boxes and sectors take one `Material` (`model::Material`) and pack it
into one per-instance value, `struct Material { params: vec4<f32>, finish:
vec4<f32> }`, embedded as the `material` member of the bar `Bar` (category
bars and box plot bodies) and the radial `Sector` (a category bar's lanes travel in its
`Style` and the bar style table, §2.4, and are packed into `Material` in the
fragment):

| Lane | Meaning |
|---|---|
| `params.x` | kind: `MATERIAL_FLAT` (0) … `MATERIAL_PEARL` (10), the `model::Material` variant order |
| `params.y` | roughness (sectors: `RadialStyle::roughness`) |
| `params.z` | texture strength |
| `params.w` | texture scale |
| `finish.x` | gloss |
| `finish.y` | grain seed (stable per bar, box or slice identity) |
| `finish.z` | texture angle in radians |
| `finish.w` | emphasis brightness, added after shading |

Rust twin: `data_render::MaterialGpu` (`data_render/style.rs`), packed by
`MaterialGpu::pack`, with the `MATERIAL_*` constants.

One function shades every family:

```wgsl
fn material_surface(m: Material, color: vec3<f32>, p: vec3<f32>, n: vec3<f32>,
    view: vec3<f32>, light: vec3<f32>, tangent: vec3<f32>, brush: vec2<f32>,
    pixels: f32, scale: f32) -> vec3<f32>
```

- `p` is the object-space surface point. One object unit is `pixels`
  output pixels: the sector radius. The function turns `p` by the texture
  angle and scales it by the texture scale, so grain, paper, wood and hatch
  stay fixed to the object and fade (`material_band`) where the output
  cannot resolve them. `scale` is the output pixels per logical pixel (a
  bar's and a sector's display scale, a surface's `display_scale`).
- Hatch's stripes are at most `0.15 * pixels / scale` radians of the sine
  apart per unit, a limit in logical pixels, so the screen and an export at
  any scale show the same stripes (#790). A stripe darkens the fill by up
  to 35 % of the texture strength, or, on a fill whose luminance is below
  `MATERIAL_HATCH_DARK` (0.2), lightens it by as much towards white, where
  darkening cannot show.
- `n`, `view` and `light` are unit vectors: the surface normal, the
  direction to the viewer and the direction to the light. A sector passes
  its raymarched normal, the camera direction and `RadialStyle::light`.
- `tangent` and `brush` describe the brush of `BrushedMetal` and
  `SatinMetal`: the unit brush direction on the surface, and the (across,
  along) brush coordinates; the noise runs at a pixel-limited frequency
  across the brush and at `brush.y` along it. A sector's brush is
  circumferential: (radius, twice the turned angle).
- `Flat` returns the color plus the emphasis, ignoring every parameter.

`material_surface` is `material_light` over `material_texture`: the texture
varies the base colour (grain, the metals' streaks, paper, wood, hatching)
and the light adds each kind's diffuse level, specular lobe and the pearl's
sheen. A draw that leaves the texture out, as the molecule impostors do
(§5.26), lights the base colour times `material_texture_mean` (0.95 for the
metals, whose streaks darken on average, else 1) with `material_light`.

A bar or a box is a flat body, shaded like a flat (zero depth, zero tilt)
pie top by `bar_surface` in `bounded_shading.wgsl`: normal and view
`(0, 0, 1)`, the normalized default `RadialStyle::light` (`BAR_LIGHT`),
the radial default roughness (packed by the layouts) and texture angle 0.
Its object point is the logical-pixel offset from the bar's top-left corner
divided by `BAR_UNIT_PX` (150), which plays the sector radius, and its
brush runs along the bar: (across, twice along). With a constant normal the
lighting and the specular lobes are uniform over a bar: at that light
`n·h` is 0.945, so `Enamel`'s lobe is below one 8-bit step and `gloss` has
no visible effect on an `Enamel` bar, and on a `Ceramic` bar it lifts the
whole bar by at most 2.5/255. `SatinMetal` and `BrushedMetal` keep a
visible uniform sheen; their brush runs at `min(450 · scale, 0.4 · pixels)`
cycles per unit, so at 1x (150 px per unit) a `texture_scale` above 0.13
leaves a metal bar unchanged, as it does a sector of that radius. `Toon`
and `Pearl`, which only respond to a turning normal, are rejected by the
model (`Material::supported_on_flat_body`).

`hash`, `noise`, `material_noise`, `material_band`, the struct, the
constants, `material_surface`, `material_texture`, `material_texture_mean`
and `material_light` are the fragment
[`data_render/common/material.wgsl`](common/material.wgsl).

### 5.10 Contour label box

A contour label is drawn by `contour_label.wgsl` (`vs_main`, one quad per
anchor) and blanks the contour stroke under it in `field_columnar.wgsl`
(`contour_label_gap_contains`, read by `fs_contour_labelled` and the field
pick). Both place the same box, so its frame is one function:

```wgsl
struct ContourLabelFrame { centre: vec2<f32>, right: vec2<f32>, up: vec2<f32> };
fn contour_label_frame(t: Transform, x: vec2<f32>, y: vec2<f32>,
    dir: vec2<f32>) -> ContourLabelFrame
fn contour_label_covers(frame: ContourLabelFrame, pixel_to_ndc: vec2<f32>,
    ndc: vec2<f32>, content_px: vec2<f32>, edge_px: f32) -> bool
```

- `centre` is the anchor `(x, y)` (hi/lo pairs, §4) through `data_to_ndc`.
- `right` is the unit reading direction in pixels, y up: the data-space
  tangent `dir` added to the pairs' high lanes, projected as one finite
  difference through the same transform and divided by `t.pixel_to_ndc`, so
  the panel's aspect does not skew it. A zero tangent reads along +x. The
  frame is upright: a `right` pointing left (`x < 0`, or `x == 0` and
  `y < 0` for an exactly vertical tangent, which reads bottom to top) is
  turned by 180°.
- `up` is `right` turned by +90°: `(-right.y, right.x)`.

`contour_label_covers` says whether the point `ndc` lies in the box of
`content_px` (the measured label size, background padding included) grown
by `edge_px` on every side, in that frame. Two edges are named, in pixels at
the render scale:

| Constant | Value | Use |
|---|---|---|
| `LABEL_EDGE_PX` | 2.0 | the quad's reach past its content: a baked background fades over the gutter texel instead of ending on a stair-stepped rasterized edge |
| `LABEL_GAP_EDGE_PX` | 0.5 | the stroke gap's reach past the content: half a pixel covers the antialiased edge of the stroke and of the atlas quad |

So the gap lies inside the quad. The box is symmetric, so the gap does not
depend on the upright turn; the quad needs it for its texture coordinates.
Neither constant has a Rust twin: the CPU bakes the atlas cell (`gutter`,
`bg_padding_px`) and never places the quad.

The struct, the constants and the two functions are the fragment
[`data_render/common/contour_label_box.wgsl`](common/contour_label_box.wgsl),
spliced after `projection.wgsl` into the contour label and field modules by
`assembled!` (`shader_assembly.rs`).

### 5.11 Error-bar quads

An error bar is drawn by `errorbar_columnar.wgsl` (`vs_main`, `vs_mapped`,
`vs_sketch` and the Milkyway `vs_jet`). One instance emits 36 vertices: six
axis-aligned quads, each two triangles, in a fixed order. The geometry is one
function set:

```wgsl
const ERRORBAR_HAS_Y: u32 = 1u;  const ERRORBAR_HAS_X: u32 = 2u;
const JET_BEAM_HALO: f32 = 4.0;  const JET_KNOT_HALO: f32 = 1.7;
struct ErrorBarSample { x, y, err_y_lo, err_y_hi, err_x_lo, err_x_hi: vec2<f32> };
struct ErrorBarStroke { stem_half: f32, cap_half: f32, cap_stroke_half: f32 };
struct ErrorBarSegment { a: DataPoint, b: DataPoint, a_px: vec2<f32>,
    b_px: vec2<f32>, perp: vec2<f32>, half_stroke: f32 };
fn errorbar_stroke(line_width_px: f32, cap_half_px: f32, cap_width_px: f32) -> ErrorBarStroke
fn errorbar_jet_stroke(line_width_px: f32, cap_half_px: f32) -> ErrorBarStroke
fn errorbar_segment_enabled(flags: u32, seg: u32) -> bool
fn errorbar_segment(seg: u32, s: ErrorBarSample, stroke: ErrorBarStroke) -> ErrorBarSegment
fn errorbar_corner(vi: u32) -> ErrorBarCorner
fn errorbar_corner_ndc(t: Transform, g: ErrorBarSegment, at_a: bool, across_px: f32) -> vec2<f32>
fn errorbar_sketch_offset(amp: f32, seed: u32, seg: u32, at_a: bool) -> f32
fn errorbar_cap_open(seg: u32, s: ErrorBarSample) -> bool
struct StrokeFloor { extent: f32, weight: f32 };
fn stroke_floor(extent_px: f32) -> StrokeFloor
struct RectFloor { rect: vec4<f32>, weight: f32 };
fn rect_floor(rect: vec4<f32>, px_per_unit: vec2<f32>, across: vec2<bool>) -> RectFloor
```

- Quad `seg` (`vi / 6`): 0 the Y stem from `y - err_y_lo` to
  `y + err_y_hi` at `x`, 1 and 2 the caps at those ends, 3 the X stem from
  `x - err_x_lo` to `x + err_x_hi` at `y`, 4 and 5 its caps. The pair
  arithmetic is `pair_sum` / `pair_sub` on the hi/lo lanes. A stem's ends A
  and B are data points with no pixel offset and no extension past them; a
  cap's A and B are the same data point offset by `∓cap_half` pixels (y up)
  along the cap. `perp` is the expansion axis, perpendicular to the quad, and
  `half_stroke` the half width along it: `stem_half` for a stem,
  `cap_stroke_half` for a cap.
- `errorbar_cap_open` (#902): a cap whose error is 0, a bound at the value,
  is not drawn. `errorbar_segment` collapses it at its bound (no length, no
  width), so a one-sided error draws no cap across its marker or bar; a
  stem, and a cap of any other error (NaN included), is drawn as before.
- `errorbar_segment_enabled` reads `Style.primitive_flags`
  (`ERRORBAR_HAS_Y`, `ERRORBAR_HAS_X`): a direction the series does not draw
  collapses to the anchor, caps included, whatever its (filler) columns hold.
- `errorbar_stroke` is the style's sizes (`Style.line_width_px`,
  `cap_half_px`, `cap_width_px`, or the resolved per-point style);
  `errorbar_jet_stroke` the jet's: a beam half width of
  `max(line_width / 2, 1.2) · JET_BEAM_HALO` and a square knot of half size
  `max(cap_half, 3) · JET_KNOT_HALO`, whose glow fades to zero at the disc
  the square inscribes.
- `errorbar_corner` maps the triangle list `[0, 1, 2, 2, 1, 3]` onto the
  corners A−, A+, B−, B+; `errorbar_corner_ndc` places a corner at its end's
  data point (`data_to_ndc`) plus its pixel offset and `across_px` along
  `perp` (`side · half_stroke`, plus the sketch offset).
- Sketch: `errorbar_sketch_offset` displaces end A or B of quad `seg` along
  `perp` by `amp · sketch_noise(2·seg + end, seed)`, the seed
  `(style_params[0].z ^ series_salt) + global point index`. Both corners of
  an end share it, so the quad stays a parallelogram of the same width.
- The draw masks no sample: a log axis clamps a nonpositive end
  (`maybe_log`), and a non-finite one makes no triangle.
- One-pixel floor (#765): `stroke_floor` draws a flat stroke thinner than
  one device pixel one pixel wide across and weighs its colour by its
  width (`extent = max(w, 1)`, `weight = min(w, 1)`; zero or NaN draws
  nothing). An axis-aligned quad one pixel wide covers exactly one pixel
  centre across wherever it falls, so a stroke `w < 1` px wide leaves `w`
  px of ink on a single-sample target instead of vanishing between pixel
  centres; a stroke a pixel or wider is drawn as given, unchanged.
  `rect_floor` does the same for the sides of a rect that `across` names,
  the stroke's width (a whisker's across the position axis, a connector's
  across the value axis, a histogram border's across its edge, both sides
  of a histogram body), never its length; a side a pixel or wider or not
  named keeps its coordinates exactly, and the corners keep their order. The weight is one value
  per quad, folded into the colour the vertex already passes where it has
  one (mapped error bars, box plot strokes, range bar whiskers and
  connectors, histogram bars), one flat value otherwise (precise and
  sketch error bars) or computed from the uniform width (`fs_stem`); there
  is no per-fragment coverage, which cost +51 % first frame on Apple M4
  Metal at 1M bars. The ends are not moved. Only the draw entries apply it
  (error bars and stems, `vs_box_plot`'s strokes, `range_flat_vertex`,
  `bar_vertex`); the Milkyway jet keeps its bare quads, whose glow has its
  own profile, and the picks and the vector export's emit measure the bare
  quads.

The per-point style rows of the precise mapped entry (`ErrorBarStyleSlot`,
`ResolvedErrorBarStyle`, the `ERRORBAR_STYLE_MASK_*` bits,
`valid_errorbar_style_index` and `apply_errorbar_style_slot`: base, then the
slot the index column names, then every sparse override) are part of the
fragment too. CPU twin of the rows: `renderer::style::errorbar_style_slot_gpu`.

**Picking.** The bars pick as part of their series' scatter primitive:
`gpu_pick/errorbar.wgsl`'s `pick_errorbar_candidate`, called inside the
marker module's `pick_scatter_candidate` under `PICK_VARIANT_ERRORBAR` (4),
builds the same six quads with `errorbar_segment` from the columns read
through `pick_pool_words` by lane base, and measures the cursor in the
draw's y-up pixel frame:

- Precise (and the precise style map): the rectangle between the quad's
  ends, no extension past them, `|half_stroke|` either side.
- Sketch: the same rectangle sheared by `errorbar_sketch_offset` at both ends,
  the parallelogram the two triangles cover.
- Milkyway: the jet envelope, the beam's whole stem quad and the disc a
  knot's square quad inscribes, since the glow inside is hashed and fades.
- Constellation draws no error bars and picks none.

The sizes are the style's logical pixels times the display scale. Per-point
styles resolve as `resolve_errorbar_mapped_style` does
(`apply_errorbar_style_slot` over the slot the error-bar index column names,
then every sparse override); the error-bar rows follow the marker rows in
`pick_style_slots` / `pick_style_overrides` (the byte layouts are the
same), with the colour reduced to whether it paints: `color_premul.w` is 1
for a colour with alpha above zero and 0 otherwise. A bar whose resolved
colour does not paint picks nothing (a Milkyway jet's white core always
paints). Like the draw the pick masks no sample, so a marker hidden by a log
axis keeps its bar. An error-bar hit is candidate kind 2
(`PICK_KIND_ERRORBAR`) naming the bar's point; a tie goes to the marker
over it, then the line, then the bar (the order `issue_series_data`
paints them). `PickQueryParams.errorbar` is (bar count, directions,
style-index lane base, style-index length), `errorbar_lanes` the four error
lanes, `errorbar_rows` (first slot row, slot count, first override row,
override count) and `errorbar_px` (stem width, cap half length, cap width,
base paints). A series with error bars or a fill is scanned directly, like a
vector series: no per-axis gate bounds what they reach. A streamed series
has no error bars.

The struct, the constants and the functions are the fragment
[`data_render/common/errorbar_segment.wgsl`](common/errorbar_segment.wgsl),
spliced after `sketch_noise.wgsl` into the errorbar module and the pick
marker modules by `assembled!` (`shader_assembly.rs`).

#### Stems (#206)

A stem series' stems are the error-bar module's second draw: one quad per
instance (`0..6` vertices), from the baseline to the point.

```wgsl
const ERRORBAR_STEM: u32 = 32u;
fn stem_segment(x: vec2<f32>, y: vec2<f32>, baseline: vec2<f32>, flags: u32, half_stroke: f32) -> ErrorBarSegment
fn stem_quad(flags: u32) -> u32
fn stem_end_ndc(t: Transform, g: ErrorBarSegment, at_a: bool, flags: u32) -> vec2<f32>
```

- The stem's `Style` is its own (`ChartStyle.stem_bg`): `color_premul`,
  `line_width_px` and `dash` / `dash_len` are the stem's colour, width and
  dash. `primitive_flags` is `ERRORBAR_STEM` (bit 5) with `ERRORBAR_HAS_Y`
  (a vertical stem) or `ERRORBAR_HAS_X` (a horizontal one). A stem has no
  caps, so `cap_half_px` / `cap_width_px` hold the baseline as the pool's
  `(hi, lo)` pair.
- `stem_segment` is quad 0 (vertical) or quad 3 (horizontal) of the error
  bar: end A at the baseline, end B at the point. `stem_quad` names the quad
  for the sketch hash.
- `stem_end_ndc` places end B with `data_to_ndc` and end A's value-axis
  coordinate with `axis_baseline_ndc` (`common/projection.wgsl`), which
  draws a baseline at or below zero on a logarithmic axis at the axis
  minimum. The area fill's `area_baseline_ndc_y` calls the same function.
- `vs_stem` / `vs_stem_sketch` (`errorbar_columnar.wgsl`) draw a stem where
  `sample_valid` holds for its point and collapse it otherwise. They pass
  `along_px`, the pixel distance from the baseline end, so `fs_stem`'s
  `dash_pattern_on` starts every stem's dash at its baseline with no arc
  scan. `vs_jet` draws a stem as one beam whose source is the point
  (`t_src = 1`) when `ERRORBAR_STEM` is set.
- The error slots of a stem draw are bound to the anchor columns as filler
  and never read.
- The pick's `pick_stem_candidate` (`gpu_pick/errorbar.wgsl`, under
  `PICK_VARIANT_ERRORBAR`) measures the same quad with
  `pick_errorbar_quad_distance`, the same sketch offsets and a jet's beam
  width. A cursor beside a dash gap measures along the stem to the nearer
  dash end (`dash_gap`, `common/line_stroke.wgsl`, which the line's
  `pick_dash_gap` also reads). `PickQueryParams.stem` holds
  `(baseline hi, baseline lo, width, 0)`, `stem_dash` the pattern in canvas
  pixels and `stem_info` `(1, direction, dash count, base paints)`.

### 5.12 Radial sector

The radial chart draws each slice as a solid: an extruded sector, its
footprint rounded at its corners and walls, seen by an orthographic camera
tilted about the x axis, and ray-marched per pixel. The draw (`radial.wgsl`,
`coverage` and the moving inside glyphs of `label_pixel`) shades the sector
a pixel's ray reaches first, and the radial pick module (`radial_pick.wgsl`)
answers which slice that is: both run the same functions over the same
storage layout, so the pick is the draw's own geometry and occlusion.

```wgsl
struct Sector { geometry, arc, color, material: Material, detail, rounding,
    outline, outline_color, effects, light: vec4<f32> };   // 176 bytes
const TAU: f32;
struct Hit { t: f32, p: vec3<f32>, n: vec3<f32> };
fn round_intersection(a: f32, b: f32, r: f32) -> f32
fn edges(p: vec2<f32>, s: Sector) -> vec3<f32>
fn footprint(p: vec2<f32>, s: Sector) -> f32
fn solid(p: vec3<f32>, s: Sector) -> f32
fn hit_sector(ro: vec3<f32>, rd: vec3<f32>, s: Sector) -> Hit
fn hit_pixel(pixel: vec2<f32>, s: Sector) -> Hit
```

| Member | Meaning |
|---|---|
| `geometry` | centre x, y and radius in physical pixels, inner radius as a share of the radius |
| `arc` | start angle and span in radians, tilt in radians, depth as a share of the radius |
| `color`, `material` | the slice colour and its material (§5.9) |
| `detail` | explode, angular gap, bevel, reserved 0 |
| `rounding` | inner and outer corner radii, the vertical hover lift, reserved 0 |
| `outline`, `outline_color` | rim and separator flags, the emphasis amount, the outline width in physical pixels; its colour |
| `effects` | reserved 0, reserved 0, the inside-label flag, the inside label's lift in physical pixels |
| `light` | the light direction, the shadow flag |

`hit_pixel` returns the hit of the ray through a physical pixel, `t` its
distance from the camera, or `t = 10000` for a miss; a pixel is drawn, and
picked, as the sector with the smallest `t`, the first one on a tie.
The loops that choose a sector by index (the pick, the draw's `coverage`
and its moving inside glyphs) count the winner from 1, with 0 for none:
Metal compiles a 0-based `winner = i` as a constant 0, so every pick would
answer sector 0 (#63).

`hit_sector` marches to the surface and takes the six-sample normal once,
at the point the march stopped. The draw supersamples coverage and shades
once per surface (#349), in this order, for a pixel that neither one-ray
path settles (the Flat fast path `flat_pixel`, #41, and `material_pixel`,
#454, below):

1. `floor_shadow` once, at the pixel centre: a soft blur, it shades the
   background samples.
2. For each sample of the `size.w` × `size.w` grid (2 × 2), in row order,
   `coverage` at the sample's own position: the nearest sector, or the
   background. Coverage, and with it every edge, is per sample.
3. The lit material (`sector_surface`) once for the samples that hit one
   sector with one normal (within about 2.5 degrees), at the first of them.
   An interior pixel of a face evaluates one material; samples across a
   bevel or a crease keep their own normal and highlight.
4. The outline (`outlined`) per sample, at its own position and hit, so the
   ink keeps its antialiasing.
5. Each sample's colour is added in sample order, so a pixel whose samples
   all take the Flat colour is bit-identical to the fast path.

Only appearance moves with this order: which sector each sample hits, the
geometry, the fast path, the labels and the pick are as before. A unit test
(`shading_tolerance_tests` in `radial.rs`) compares it with every sample
shaded at its own position (`tests/support/radial_per_sample.wgsl`) and pins
the difference.

The Flat fast path (`flat_pixel`) takes a chart whose sectors are all Flat,
level (no tilt, no depth) and unshadowed, outlined or not; any other chart
takes the samples above. A pixel at least `margin` (0.75 px) from every
sector's footprint and ink boundary takes the nearest covering sector's
colour, inked or not, bit-identical to its samples. Nearer an edge it takes
analytic coverage instead: per sector, the footprint in physical pixels and
the ink boundary inside it (`outlined`'s band, reached along x or y: the
band times the larger component of the footprint's unit gradient), each
smoothed by `smoothstep` over plus or minus half its own `fwidth`, and the
sector's fill and ink weighted by them. Coverages add; the background takes
the rest. Touching sectors measure complementary distances, so their
coverages sum to one across a shared edge. The derivatives are taken for
every sector before any choice made per pixel, so they stay in uniform
control flow (the sector checks read read-only storage). A unit test
(`analytic_flat_edges_stay_within_the_pinned_difference` in `radial.rs`)
compares it with the 2 × 2 samples (`fs_supersampled` in
`tests/support/radial_per_sample.wgsl`): byte-identical beyond a pixel of
any edge, the difference at edges pinned by its mean and percentiles; a
second (`a_slanted_flat_separator_has_a_smooth_monotonic_edge_profile`)
checks the profile across a slanted gap and a slanted ink separator.

Every other chart (a material, tilt, depth, bevel or shadow) first tries
one ray per pixel (`material_pixel`, #454). Each sector is measured at the
pixel centre on the plane of its top face (`top_plane`), where the
footprint is a distance that the pixel's samples move by at most `reach`
(0.75 px over the radius times cos(tilt)). A sector is out of every
sample's reach when a lower bound of the footprint along the column its
rays cross inside the solid (`column_floor`: the unrounded edges, each
least on the segment exactly) stays above zero. Then:

- No sector in reach: the background with its floor shadow, as every
  sample draws it.
- Every sample on one sector's flat top (the footprint below minus its
  bevel, `reach` and the outline width) and every other sector in reach
  nearer the ground along each ray: one `hit_pixel` at the first sample and
  one `sector_surface`, the colour the samples share (one sector, one
  normal, no ink), added in sample order.
- A chart whose coverage is its top faces' footprints (`analytic_chart`:
  no depth, or level with no bevel): `flat_pixel`'s analytic edges over the
  top planes, with `fwidth` clamped to [1, 1.5 / cos(tilt)], each sector
  shaded once at the first sample (`hit_pixel`, or `top_hit` where that
  sample misses it), the background with its floor shadow, and ink by
  `outlined`'s rule. A pixel at least `margin` from every edge takes the
  nearest covering sector's colour.
- Anything else takes the 2 × 2 samples above: bevels and creases (normals
  that differ across the pixel), tilted side walls where they meet their top
  face or the background, sectors that may overlap, and a NaN distance.

The choice between `flat_pixel` and `material_pixel` reads read-only
storage (`flat_chart`), so each takes its derivatives in uniform control
flow. A unit test (`one_ray_material_pixels_stay_within_the_pinned_difference`
in `radial.rs`) compares the draw with the samples alone
(`fs_material_supersampled` in `tests/support/radial_per_sample.wgsl`) over
the gallery's material scenes, the Ceramic donut and the eleven materials:
byte-identical beyond two pixels of any edge, the difference at edges pinned
by its mean and 99th percentile, and the same picks.

Rust twin: `radial::Sector` (`radial.rs`), built per slice by
`radial_layout.rs`; `mirrored_struct_layouts_match_their_rust_twins` holds
both modules' `Sector` to it. The pick module reads one
`RadialPickQuery { pixel, count, rest }` (the pixel centre, the sector
count, and 1 to pick every sector at rest without its lift) and writes one
`RadialPickResult { index, hit, t, reserved }`; their twins are
`radial::RadialPickQueryGpu` and `RadialPickResultGpu`. The CPU twin of the
ray-march (`radial_pick` in `tests/support/cpu_twin.rs`) is test support for
the pick agreement test in `tests/radial_render.rs`; the product picks on
the GPU only.

The struct, the constant, `Hit` and the six functions are the fragment
[`data_render/common/radial_sector.wgsl`](common/radial_sector.wgsl),
spliced after `material.wgsl` into the radial draw module and the radial
pick module by `assembled!` (`radial.rs`). `radial.wgsl` marks where each
block was taken from with a one-line comment.

### 5.13 Category bars (group 3, bindings 8 to 11)

The bars of a `DataRenderType::CategoryBars` series: one instance per
category (a row of the series' columns), six vertices each
(`CATEGORY_BAR_VERTICES`). The entries are the input fragment
[`common/category_bars.wgsl`](common/category_bars.wgsl), spliced into the
bar module (`bar.rs::BAR_SHADER`) before `bar_columnar.wgsl` and after
`material.wgsl` and `bounded_shading.wgsl`, so one module holds the
histogram and the category bar entries and a category bar resolves its
overrides through the histogram's `resolve_bar_style` over the same group 2
bar style table (bindings 5–7), with the row as the bin index. A histogram
pipeline never reads group 3 bindings 8 to 10.

```wgsl
struct CategoryBarParams { positions, count, member, members, mode,
    horizontal: u32, gap_px, group_width, corner_radius_px, emphasis,
    scale: f32, seed: u32, slot_half: vec2<f32>, wedge: u32,
    slot: u32, slots: u32, genomic_segment: u32, category_order: u32, stack_order: u32 };   // 80 bytes
@group(3) @binding(8) var<storage, read> category_pool: array<f32>;
@group(3) @binding(9) var<uniform> category_params: CategoryBarParams;
@group(3) @binding(10) var<storage, read> category_lanes: array<u32>;
```

`category_lanes` is the series' lane table, a storage array sized by what
it holds: for a category bar series the f32 lane bases of the
group's value columns in group order, entry `k` member `k`'s, `members`
entries; a box plot (§5.15) and a radar series' labels (§5.17) keep their
own lanes there. No count in the layout bounds the group: a group of any
number of series is one storage array of that many `u32`s. A series with a
letter (#671) appends its outline after the group's lanes: word `members`
is its segment count, then four `f32` words `(x0, y0, x1, y1)` per segment
in the letter's ink box mapped to `0..1` with y up, flattened from the
bundled bold face on each write (`text_render::letter_outline`, as the
tile matrix letters of §5.32).

| Member | Meaning |
|---|---|
| `positions` | the lane base of the series' category position column (0..n-1) |
| `count` | bars of the series: the category count |
| `member`, `members` | the series' place in its group, the group's size: the entries of `category_lanes` |
| `mode` | `CATEGORY_BAR_MODE_GROUPED` (0), `_STACKED` (1), `_PERCENT` (2) |
| `horizontal` | 1 when categories run along y |
| `gap_px`, `group_width` | `Config::bar_groups`' gap in render pixels and the share of a slot the group covers |
| `corner_radius_px`, `emphasis` | the series' corner radius in render pixels and the picked bar's emphasis brightness |
| `scale` | render pixels per logical pixel: the material's object unit (`Bar.effects.y`) |
| `seed` | the series salt; the grain seed of a bar is `(seed ^ row · 2654435761) % 4096` |
| `slot_half` | half a slot along the position axis in data units, a `(hi, lo)` pair: `(0.5, 0)` (half a category, `CATEGORY_SLOT_HALF`) for category bars and boxes, half a range bar series' `slot_width` on a numeric axis (§5.18); the slot's edges are `category_slot_edge(position, ±1)` |
| `wedge` | 1 on a polar chart (`Config::polar`): the bars are wedges of the angle axis along the radius, a rose (#133), built by `category_wedge` below |
| `slot`, `slots` | where the geometry places the series across a category, of how many slots (#770): `member` of `members` in a grouped layer, 0 of 1 in a stack, or `Config::bar_slot`'s answer when `BarGroups::across_layers` counts the chart's overlays in. Only the geometry (`category_bar`, `category_wedge`, `box_slot`) reads them; `member` / `members` keep indexing the lane table and the stack |
| `genomic_segment` | the lane base of a genomic range bar series' segment column (#645); 0 elsewhere |
| `category_order` | the pool lane base of the category axis' shared inverse order table (#647, §5.32), 0 (`CATEGORY_NO_ORDER`) without an order: `category_bar` draws the bar at category position `c` in slot `table[c]` (`category_order_slot`, exact for every `u32` category), and a position that is not a category of the axis draws nothing. A pool column's values never start at lane 0, its header's word, so 0 cannot name a table |
| `stack_order` | `CATEGORY_STACK_SERIES` (0) or `CATEGORY_STACK_ASCENDING` (1, `BarGroups::stack_order`, #671): the order of a stack's bars in each category (`category_below`) |

Rust twin: `data_render::CategoryBarParamsGpu` (`bar.rs`), written by
`renderer/series.rs::category_bar_params`; the lane table is written by
`renderer/series.rs::category_bar_lanes` straight into the mapping of its
buffer at creation (`create_category_bar_data_bind_group`), nothing staged
on the CPU;
`mirrored_struct_layouts_match_their_rust_twins` holds the bar module's
`CategoryBarParams`, `BarStyleSlot` and `BarStyleOverride` (with the
category bar lanes `material` and `finish`, read under
`BAR_STYLE_MASK_MATERIAL`) and `Transform` to their twins. The pool is bound whole as storage, as the
vector shader binds it, and the values are `(hi, lo)` pairs.

**Roses (#133).** With `wedge` set, `category_bar` hands its stack
arithmetic (the start and end values, `exposed`) to `category_wedge`: the
category's slot edges become angles through the transform's `polar_angle`
lanes (`angle = zero + per_value · position`, as `polar_ndc`), the start
and end values radii through the y-axis fraction and the `polar_extent`
ring (`category_radius_px`), the group's `group_width` share of the slot
is centred and its grouped wedges sit side by side from the slot edge the
axis arrives from, `gap_px / ring` radians apart (the gap in pixels along
the ring). The `CategoryBar` then carries `wedge = (centre.xy, ring
radius, inner fraction)` and `arc = (start, span, inner rounding, outer
rounding)` in the pixel frame (y down: the polar arc `[θ, θ + span]` is the
sector arc from `−(θ + span)`), its `rect` the wedge's bounding box (the
quad and the material's object frame) and its `end_px` the end radius;
`category_bar_distance`, `category_bar_unowned` and `category_bar_sample`
branch on `wedge.z > 0`, the distance being the radial chart's sector
footprint (`radial_sector.wgsl`, spliced into the bar module before this
fragment) built in registers from the wedge, scaled back to pixels, so the
fill, the outline, the pick and the highlight share the pie's one shape.
The shared arcs of a stack have one owner as the shared edges do
(`CATEGORY_EDGE_BOTTOM` the inner arc, `_TOP` the outer). The value label
of a wedge (`value_label_wedge`, §5.17) sits past the exposed arc along the
wedge's middle direction or at its middle radius.

A wedge's coverage (`category_wedge_coverage`, which `category_coverage`
hands a wedge to) tests each of the four samples half-open against the
wedge's ends in data units of the angle axis, `[start, end)`, which
`category_wedge` sets in the bar's `radii.xy` (a wedge has no corner
radii; a polar chart emits no vector marks). A slot's edges are the
category's position less and plus half a slot, one addition each, so one
category's high edge and the next one's low edge are the same bits under
any compiler; a grouped wedge's ends inside the slot are its share of the
slot, both from one expression, the next wedge's start less the gap. The
sample's angle goes back to data units, `(θ − zero) / per_value`, brought
into the turn that starts at the axis minimum, in one expression every
wedge evaluates alike. Angles are not compared: the sector's edge lines,
built from each wedge's own sines and cosines, disagreed at a shared end by
the sine's error, which DX12 allows up to 0.0008 and WARP reaches, and the
two neighbours' angles of one edge, a multiply and an add from the edge,
differed where Metal's fast math reassociates them (#666). Across, the
sector's radii decide; the distance still draws the outline band and any
rounded corner wider than half a pixel. The samples are placed from the
pixel's exact centre (`floor(p) + 0.5`), not from the interpolated
`local`, which each wedge's quad interpolates a little differently: on
lavapipe that alone left about one pixel in a hundred of a
quarter-million-wedge rose a sample short.

`category_bar(row, resolved)` builds the bar on every draw, and the draw,
the selection and the pick all call it:

- Grouped: the bar runs from 0 to the value; the group's bars sit side by
  side in series order, `gap_px` apart, inside the centred `group_width`
  share of the category slot (position ± 0.5).
- Stacked: positive and negative values stack away from zero separately,
  each from the sum of the values of the same sign at the same row that
  stand below it, read by their lanes in a loop over the members
  (`category_place(row, member, v)`); a value of the same sign above it
  covers its end. Below means earlier in series order, or, with
  `stack_order` ascending (#671), of a smaller magnitude, equal ones in
  series order (`category_below`, a strict total order every bar of the
  row agrees on). The loop is over the group's members, with no bound but
  that count; an ascending stack costs no more than a series one. The
  stacked fit sums every member (`category_stack(row, members)`), which no
  order changes.
- Percent: every value is divided by the row's total of positive values,
  normalized by the largest value first so the total stays finite, and
  stacked in `category_below`'s order; the top of a stack is exactly 100. A row without a positive total, or a
  negative value, draws nothing.
- A missing (non-finite) or zero value, or a slot too narrow for the group,
  draws no bar. Only the exposed end of a bar is rounded, on its own side
  of zero; an edge a stacked bar shares with its neighbour has one pixel
  owner (`CATEGORY_EDGE_*`), so no background shows through the seam.

**Letter bars (#671).** A series with a letter draws through its own
module, `bar_letter` (`bar.rs::BAR_LETTER_SHADER_BY_SET`: the bar module's
category bar fragments, `area_coverage.wgsl` and `bar_letter_entry.wgsl`),
compiled only when a letter bar is first drawn, over the same pipeline
layout. `vs_category_bar_letter` is `category_vertex`, so the bar's place,
stack order and fill are the bar's; `fs_category_bar_letter` replaces the
shaded rect with the letter's outline stretched to the bar's rect,
covered exactly by `edge_cover` (§5.34, non-zero rule) and filled with the
resolved fill. The pick, the highlight and the value labels are the bar
module's, on the bar's rect.

The fill is `bar_surface` (§5.9 bars) over a `Bar` built in registers from
the flat vertex outputs, sampled at 2×2 subpixels against `sdf`; the outline
is the inside band of `line_width_px` in the outline colour. The selection
entries (`vs/fs_category_bar_selection`) draw the picked bar's inside ring
in the highlight colour and add its emphasis brightness to what is drawn
under it, additively. The compute entry `pick_category_bar` (two passes,
#445: one bar per lane over `ceil(rows / 64)` workgroups, each writing its
best to `data_pick_partials` at its linear workgroup index, two
dimensions past the per-dimension limit; `pick_reduce_data` folds the
partials into `data_pick_output`, group 1 binding 8; every bar module
body pick, `pick_histogram_bin`, `pick_box_plot`, `pick_range_bar`,
`pick_range_links`, `pick_violin` and the `pick_value_labels_*` entries, works the same
way, and `data_pick_better` is a total order on valid candidates, each
row naming its own `primitive_order`, so the answer does not depend on
the split) answers the
nearest bar within the pick distance by the rounded rect's distance, as a
`DATA_PICK_KIND_HISTOGRAM_BIN` candidate whose index is the row; it reads
the geometry from `CategoryBarParams` and the overrides' gap and width
(`category_geometry_style`), never a `Style`.

Cost: a stacked or percent bar reads every member's value at its row (the
percent one three times), so one draw, pick or label pass over a group of
`m` series and `n` categories reads `O(m² · n)` pool pairs per vertex set;
a grouped bar reads its own value only. The renderer does not cap it; the
host budgets it (`category_bars_render`'s
`a_forty_series_group_over_fifty_categories_draws_and_picks` measures it).

Nothing per bar is stored anywhere: the CPU keeps the pool lane bases and
the group layout. A grouped or percent group's value axis fit reads only
the value columns' own statistics (`ColumnSlot::min` / `max`). A stacked
group's fit (#466) runs the compute entry `reduce_category_stacks` in
`bar_columnar.wgsl`: one invocation per category (two dimensions past
65535 workgroups) calls `category_stack(row, members)`, the draw's own
arithmetic over every member, and folds the positive and negative sums
with `atomicMax` / `atomicMin` of their order-preserving bits
(`data_pick_ordered_bits`) into `category_stack_extent`, group 3 binding
11, two `atomic<u32>`. Only those two words are read back; the
per-category totals are never stored.

### 5.14 Records, ragged and triangle columns in the pool

A record (`ColumnPool::upsert_record`), a ragged column
(`ColumnPool::upsert_ragged`) and a triangle index column
(`ColumnPool::upsert_triangles`, #210) are ordinary pool columns, so a shader
reads them as every column: through the pool bound as `array<f32>` storage,
at a lane base of `handle.offset() / 4`, value `i` being the `(hi, lo)` pair at
lanes `base + 2i` and `base + 2i + 1`. A ragged column's offsets and a
triangle column's indices are the exception: they are indices, stored as
`u32` lanes (below).

| Source | Lane bases | Convention |
|---|---|---|
| Record | one per present schema field (`RecordRef::field_at(k)`), at most `MAX_RECORD_FIELDS` (12, three `vec4<u32>`) | row `r` of field `k` is value `r` of that field's column; an absent optional field has no column and reads as NaN; how a consumer marks it in its uniform is that consumer's contract |
| Ragged column | the values (`RaggedRef::values`) and the offsets (`RaggedRef::offsets`) | group `g` is values `offsets[g]..offsets[g + 1]`. Offset `i` is a `u32` index: lane `base + 2i` holds its bits, read as `bitcast<u32>(pool[base + 2i])`, and lane `base + 2i + 1` holds 0. The pool writes the lanes from the source's `(hi, lo)` pair, the integer `hi + lo` summed in f64, so every offset up to `u32::MAX` is exact and a ragged column has no value cap below the `u32` index space; `offsets[0] = 0`, `offsets[groups] = total` and the integer, non-decreasing offsets are checked at upload. CPU writer: `ColumnPairWriter` in index lane mode (`data.rs`) |

| Triangle index column | the indices (`TriangleRef::indices`) | triangle `t` is the vertices at indices `3t`, `3t + 1` and `3t + 2`; index `i` is a `u32` lane as a ragged offset is, read as `bitcast<u32>(pool[base + 2i])`, exact up to `u32::MAX`. The pool checks at upload that the count is a non-zero multiple of 3 and that every index is an integer in `0..=u32::MAX`, and records `TriangleStats { triangles, min_index, max_index }`; whether an index names a vertex the mesh has is checked against the vertex columns when a series registers. CPU writer: `ColumnPairWriter` in index lane mode |

The box plot entries (§5.15) read them; the convention is also held by
the pool tests
`a_shader_reads_a_record_field_and_a_ragged_group_by_pool_offset` and
`a_shader_reads_a_triangle_by_pool_offset`.

### 5.15 Box plots (group 3, bindings 8 to 10)

The boxes of a `DataRenderType::BoxPlot` series: one instance per category
(a row of the series' record, §5.14), drawn by the input fragment
[`common/box_plot.wgsl`](common/box_plot.wgsl), spliced into the bar module
after `category_bars.wgsl`, `ramp.wgsl`, `sketch_noise.wgsl`, `marker.wgsl`
and `errorbar_segment.wgsl` and before `bar_columnar.wgsl`. The entries use
the category bar pipeline layout and group 3 unchanged: the pool at binding
8, a `CategoryBarParams` (§5.13) at binding 9 and the lane table at binding
10, which a box plot reads as follows (CPU writer:
`renderer/series.rs::box_plot_params`; `BOX_PLOT_LANES`, 18 entries, the
record schema's fields, the outlier column, the box width and two violin
curves). A violin without boxes names no record:
every record lane is `BOX_LANE_ABSENT` and no box draws or picks.

| Entry of `category_lanes` | Meaning for a box plot |
|---|---|
| `0..9` | the f32 lane bases of the record's fields in `BOX_PLOT_RECORD` order (median, q1, q3, whisker_low, whisker_high, mean, sample_count, ci_low, ci_high); `BOX_LANE_ABSENT` (`0xffffffff`) for an absent optional field |
| `9`, `10` | the lane bases of the outlier column's values and offsets (`BOX_LANE_OUTLIER_VALUES`, `_OFFSETS`), `BOX_LANE_ABSENT` without one |
| `11`, `12` | the outlier groups (one per category) and the longest group (`ragged_stats().max_group`) |
| `BOX_LANE_BOX_WIDTH` (13) | the box's share of its slot as `f32` bits: 1 for a plain box, a violin's `box_width` (0 hides the box); `box_layout` narrows the box about its middle (`box_narrowed`, which a caller holding the full `box_slot` place applies itself) |
| `BOX_LANE_VIOLIN_CURVES` (14..18) | each violin half's curve values and offsets lanes, `BOX_LANE_ABSENT` without one: the value label clears the curves' ends (§5.17) |

| Member of `CategoryBarParams` | Meaning for a box plot |
|---|---|
| `positions`, `count` | the category position column's lane base and the category count |
| `member`, `members` | the series' place among the layer's box plot series and their count, any number (a box reads only its own record) |
| `slot`, `slots` | as §5.13: `member` of `members`, or the chart's slots with `BarGroups::across_layers`; `box_slot` places the box, its violin and raw points with them |
| `mode` | `CATEGORY_BAR_MODE_GROUPED`: boxes stand side by side |
| `horizontal`, `gap_px`, `group_width` | as §5.13, from `Config::bar_groups`; the gap is in render pixels (the display config is scaled) |
| `corner_radius_px`, `emphasis`, `scale`, `seed` | as §5.13 |

The part styles are the series' bar style map (group 2, bindings 5–7):
style slot `p` is part `p`'s base style, and a per-box override is one
override row per part whose bin index is `row * BOX_PLOT_PARTS + part`
(CPU writer: `renderer/style.rs::box_plot_style_map`). A part resolves as
`resolve_bar_style(apply_bar_style_slot(base, slot[p]), row * 3 + p)`:

| Part | Base | Lanes |
|---|---|---|
| `BOX_PART_BODY` (0) | `category_base_style` (the §2.5 `Style` lanes; the pick's `category_geometry_style`) | fill, border colour and width (the outline), `material`, `finish` = (corner radius px, emphasis, notch depth as a share of the thickness (0 = plain), 0) |
| `BOX_PART_STROKES` (1) | zero | fill = median colour, border colour = whisker colour, border width = median width px, gap = whisker width px, width ratio = cap length as a share of the thickness (0 = no caps); under `BAR_STYLE_MASK_PATTERN`, `pattern` and `pattern_color` hold the median's dash spans (on, off, ...) in render pixels, zero-padded to eight (#901); all zero draws a solid median |
| `BOX_PART_MARKERS` (2) | zero | fill = mean colour, border colour = outlier colour, `material` = (mean size px, outlier size px, square (1) or circle (0), filled (1)); a size of 0 hides the part |

One instance draws `BOX_PLOT_BASE_VERTICES` (42) plus six vertices per
outlier of the longest group, as quads in the former box plot renderer's
paint order: the low whisker and its cap, the high whisker and its cap, the
body, the median, the mean, then outlier `k` of the box's group. The
whiskers, caps and median are `ErrorBarSegment` quads (§5.11) built at the
category position with a pixel offset across to the box's middle and
drawn flat, as error bars are; the mean is a filled `marker.wgsl` diamond
and an outlier a circle or square, drawn with `shape_distance` and
`marker_edge` as markers are; the body is `bar_surface` (§5.9 bars) over
the rounded rect, or the notched outline when the body's notch depth is
positive and the record has both confidence bounds, sampled at 2×2
subpixels with the outline as the inside band. A box needs its five
summary fields; the mean and the interval are optional. Statistics the
record does not order are clamped where they are drawn: the box spans
min(q1, q3)..max(q1, q3), the median is held inside it and a whisker runs
from the box outwards only. An outlier group is read as §5.14 says.
A dashed median (#901) carries its start and direction in render pixels to
the fragment (`rect`), which keeps a fragment where `dash_pattern_on` (§5.6)
says its distance along the median is on; the dashes start at the median's
low end. The pick and the median's extent ignore the dashes.

`vs_box_plot_selection` / `fs_box_plot_selection` draw the picked box's
body ring and emphasis as a category bar's. The compute entry
`pick_box_plot` answers, per box, the nearest of its parts (body,
whiskers, caps, median, mean and outliers, each from the function its
draw uses) within the pick distance, as a `DATA_PICK_KIND_HISTOGRAM_BIN`
candidate whose index is the row: an outlier or a whisker is a candidate
of its box, not an item of its own. Nothing per box is stored anywhere;
the CPU keeps the lane bases, the part styles of the configuration and
the record's and the outlier column's scalar statistics (the value-axis
fit).

### 5.16 Label quad

One textured quad of a label atlas cell, placed in a label frame
(`ContourLabelFrame`, §5.10): the shared placement of the contour labels
(`contour_label.wgsl::vs_main`, rotated along the isoline) and the value
labels (§5.17, upright). The fragment declares no binding: each module
binds its own atlas and passes its `LabelParams`.

```wgsl
struct LabelParams { atlas_w: f32, atlas_h: f32, cell_stride_w: f32,
    cell_stride_h: f32, columns: u32, rows: u32, gutter: f32, level_count: u32 };
struct LabelOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
fn label_quad_hidden() -> LabelOut
fn label_quad(t: Transform, lp: LabelParams, vid: u32, frame: ContourLabelFrame,
    a_level: u32, a_width_px: f32, texel_exact: bool) -> LabelOut
```

`LabelParams` is the atlas geometry (CPU twin
`gpu_contour::LabelParamsGpu`, 32 B; the CPU bake is
`data_render/contour.rs::bake_contour_label_atlas`, one uniform-stride grid
cell per string with a transparent gutter of `gutter` texels). Cell `i` is
`(i % columns, i / columns)`; `a_width_px` is its measured content width
and the content height is `cell_stride_h - 2 * gutter`. A cell index at or
past `level_count`, an empty atlas or a non-positive width collapses the
quad (`label_quad_hidden`). With `texel_exact` false (a contour label) the
quad reaches `LABEL_EDGE_PX` past the content on every side, the content
maps onto the cell's texel centres, `(w - 1) / w` texels per pixel, and the
sample is clamped to the cell's outermost texel centres, which are gutter,
so linear filtering never reaches a neighbouring cell. With it true (an
upright label whose content origin is on the pixel grid) one content pixel
is one texel and the quad reaches exactly the `gutter` texels past the
content, so every pixel centre samples a texel centre of the cell, gutter
included, exactly as the CPU drew it, and no clamp is needed (a clamp at
the corners would be interpolated across the quad and compress the
content).

The fragment is
[`data_render/common/label_quad.wgsl`](common/label_quad.wgsl), spliced
after `contour_label_box.wgsl` into the contour label module and the bar
module.

### 5.17 Value labels (group 1, bindings 4 to 7)

The value label of each category of a `CategoryBars`, `BoxPlot` or `Radar`
series, of each row of a `RangeBars` series and of each node of a flow
node series (#678, its names): `labels.text[i]` (SSOT configuration; the renderer never formats a
value) baked into the series' label atlas by the contour labels' builder
(`ContourLabelAtlasInput::for_value_labels`: the value axis' tick label
face and size at the render scale, its colour or white inside a dark bar,
no background) and placed on every draw from the pool by the bar module's
entries in [`common/value_label.wgsl`](common/value_label.wgsl), spliced
after `category_bars.wgsl` and `box_plot.wgsl`, whose geometry they read.
The pipelines use the category bar layout with group 1 replaced: group 0
the transform, group 1 the series' value label group, group 2 its bar
style map (an empty one for a radar series), group 3 its category bar data
(§5.13; for a radar series `positions` is its category column, `count`
its rows, `member` and `members` its rank and the members of its label
group, and `category_lanes[k]` member `k`'s value column).

| Binding | Contents |
|---|---|
| 4 | `ValueLabelParams` uniform (CPU twin `data_render/value_label.rs::ValueLabelParamsGpu`, 192 B) |
| 5 | the atlas texture |
| 6 | its filtering sampler |
| 7 | `value_label_cells: array<vec4<f32>>`, read-only storage: one cell per label in each of `shape.w` blocks (one block but for a radar series, which has one per member of its label group), sized by the series' labels and its group and written straight into its mapping at prepare (`data_render::value_label_cells`, `create_value_label_data`); the cell widths are the atlas bake's |

Bindings 0 to 3 of group 1 are the module's `Style` and typed pick query;
the pick's group 1 binds the same uniform and cells at 4 and 7 beside its
query. Each label loop runs to `shape.y` and each loop over a radar label
group's members to `shape.w`: nothing in the layout bounds the labels or
the members.

| Member (binding 4, and binding 7's cells) | Meaning |
|---|---|
| `atlas` | the atlas geometry (§5.16) |
| `shape` | `(kind, labels, rank, count)`: `VALUE_LABEL_KIND_BARS` (0), `_BOXES` (1), `_RADAR` (2), `_RANGE` (3) or `_FLOW` (4, a flow node series' names, §5.36), and the label count: one per category in axis order, as many as the axis has categories and `labels.text` has strings, or for range bars and flow nodes one per string (a label per row or node), any number; each block of binding 7 holds that many cells. For a radar series `rank` and `count` are its rank among the members of its label group (the panel's radar series that draw value labels, in series order) and their count (`RadarLabelGroup`, #272): binding 7 holds `count` blocks, block `rank` this series'. `0` and `1` for the other kinds |
| `metrics` | `(gap, baseline, font size, scale)`: the gap between the anchor and the label (bars 6, boxes 10 logical px at the render scale; radar `max(4 logical px, 0.25 em)` past the vertex's marker), the text baseline's height above the content's bottom edge, the font size, all in render pixels, and render pixels per logical pixel |
| `selection_color`, `selection` | the selection box: the model's `SELECTION_COLOR` premultiplied, and `(SELECTION_STROKE_WIDTH, SELECTION_PADDING, contrast, 0)` at the render scale, `contrast` 1 when the labels draw in contrast ink |
| `radar` | a radar series' `(visual gap, 0, ray x, ray y)`: the visual gap two labels keep (the model's `visual_gap_for` of the label font, 2 px at 18 px, #272) in render pixels, and the radius axis' ray, a unit vector y down |
| `ring` | a radar series' box of the drawn ring (radius) labels in the ray's frame from the polar centre, as fractions of the outer radius: `(along min, along max, across min, across max)`, across toward the ring labels' side; empty (`x > y`) without ring labels |
| `ink_dark`, `ink_light`, `ink_back`, `ink_base` | a range bar series' contrast ink (#357, `labels.contrast_ink`): the dark and the light ink, the plot background (`plot_background`, else `background`, else white) and the series colour, straight RGB with alpha 1; zero without contrast ink |
| `value_label_cells[b * labels + i]` | label `i` of block `b`: `(width, placement, offset x, offset y)`: the content width of string `i`'s cell (0 for an empty string or a label its placement hides: a bar's or box's `None`, from the series or its override), the placement (`VALUE_LABEL_OUTSIDE` 0, `_INSIDE` 1, `_AUTO` 2, `_INSIDE_OR_BESIDE` 3; for a radar label the reach of its vertex's marker in render pixels, `radar_marker_reach`: half a circle's size, half a square's diagonal, at least half the outline width) and `labels.offsets[i]` (the drag offset) in render pixels, x right and y down. A radar block `b` is member `b`'s own cells, written from its own atlas and strings |

`value_label_place_{bars,boxes,radar,range}(row)` is the content box of
label `row` in chart-area render pixels (y down), shared by the draw, the
selection box and the pick. Each label kind has its own placement
function and its own entries (`vs_value_label_<kind>`,
`vs_value_label_selection_<kind>`, `pick_value_labels_<kind>`, #626), and
the renderer creates the pipeline or kernel of a series' label kind
(`shape.x`), so a pipeline compiles only its own kind's placement:

- a bar's label (`category_bar`, whose `end_px` is the value end and
  `exposed` whether no later stack segment covers it): `OUTSIDE` puts the
  baseline `gap` above a rising end (or the text top about `gap` below a
  falling one, `gap` past a horizontal bar's end), centred across the bar,
  and draws nothing on a covered stack segment; `INSIDE` centres it on the
  bar (baseline `0.32` font sizes below the middle); `AUTO` is outside a
  grouped bar and inside a stack segment that fits it (`8` logical px
  narrower and `1.4` font sizes lower than the segment), else nothing;
  `INSIDE_OR_BESIDE` (#357) is `INSIDE` on a bar that fits it by the same
  measure and `OUTSIDE` otherwise, flip rule included;
- a box's label (#272): beside its median line, `gap` past the side of
  the box's slot (`box_slot`, its full width before a violin narrows it)
  away from its group's centre, the right of a vertical box and above a
  horizontal one when the box is centred in its slot; beside a vertical
  box the text is centred on the median line (baseline `0.32` font sizes
  below it), over or under a horizontal box it is centred on the median
  and placed as a bar's outside label (`value_label_beside_box`). It never
  sits at an outlier or a whisker end, whose value it would seem to name.
  A violin whose box is hidden puts the baseline `gap` past the farther
  end of its curves, centred across its slot;
- a radar vertex's label (#272) sits next to its vertex
  (`value_label_radar`): its box's near edge `gap` past the vertex's
  marker, outside the vertex along its spoke (the direction from the inner
  ring to the outer one through the vertex's category), inside it, or
  beside it at its radius. The labels of the series' label group at the
  same spoke (the same row of each member's columns; the members' value
  columns are group 3's lane table, their sizes and marker reaches the
  cell blocks) are placed together in one scan from the outermost vertex
  (the larger value) inward, equal positions by rank. Each takes the
  first of these positions that keeps the visual gap (`radar.x`) from the
  two labels placed before it and from the drawn ring labels' box
  (`ring`): (1) its home, outside the vertex, or inward along the spoke
  when outward would cross the data area's edge or the outer ring (the
  category labels sit past it); (2) the other side of the vertex along
  the spoke (none for a flipped label), so of two labels that would touch
  the larger value's stays outside and the smaller value's goes inside
  its own vertex, toward the centre; (3) beside the vertex,
  counter-clockwise of the spoke, then clockwise, moved inward along the
  spoke until it lies inside the outer ring. A label whose home is free
  splits with the next label of the scan instead when their homes touch
  and that one cannot clear it on the other side of its vertex: their
  vertices lie within the visual gap of each other (equal values), the
  next one is flipped, or its other side still touches. The two go beside
  their vertices, one on each side of the spoke: the earlier one on its
  first free side, the next one on the other. More than two labels on a
  spoke follow the same scan, each past the two placed before it; with no
  free position a label keeps its home, a crowding past the four
  positions next to a vertex that the host resolves (fewer labels,
  shorter strings), as are labels on different spokes near the centre.
  Every label of a spoke runs the same scan over the same pool values, so
  they agree without anything stored: the placement is computed on every
  draw, `shape.w` steps of a search over the `shape.w` members, for any
  number of members. A label is never farther from its
  vertex than its gap past the marker, about one em plus the marker size.

The flip rule of every kind: a label placed outside its anchor (a bar's
`OUTSIDE` label, or `AUTO` on a grouped bar; every box and radar label)
whose box, before the drag offset, would cross the data area's edge in the
direction it was placed from the anchor goes to the other side of the
anchor, as `AUTO` puts a stack's label inside its segment: inside the
bar's end (the text top about `gap` inside a rising end, `gap` inside a
horizontal one), on the other side of the box (or of the curves' top),
or inward along the radar spoke. The data area comes from the transform
(`value_label_data_area`: the data-to-panel affine over the chart area
that `pixel_to_ndc` spans), so the rule reads only the uniform and the
pool, and the pick sees it through the same `value_label_place`. What
still overflows after the flip is clipped by the data-area scissor.

**Contrast ink** (#357). A range bar series with `labels.contrast_ink`
bakes its atlas in white, so the atlas' alpha is the glyph coverage, and
`fs_value_label` paints each covered pixel in whichever of `ink_dark` and
`ink_light` has the higher WCAG contrast ratio with what lies under that
pixel (the dark one on a tie). The vertex stage passes the label's range
bar (`range_bar`, its rect), the bar's fill under the series' colour mode
(`range_fill`, from `ink_base` and the style slots) and its progress split
(`range_progress`, the remaining opacity of `RANGE_SLOT_PROGRESS`); a pixel
on the bar's rect reads the fill, past the split the fill at the remaining
opacity over `ink_back`, and any other pixel `ink_back`. So a label across
a split changes ink at the split, and a label beside its bar or dragged
off it reads the plot. Every value is computed on every draw; nothing per
label is stored.

The box is then moved by the drag offset and its origin rounded to the
pixel grid, so `label_quad` samples the atlas texel for texel
(`texel_exact`). Only the labels of a radar label group displace each
other, next to their own vertices; thinning the category axis is the only
thinning. `vs_value_label_<kind>` / `fs_value_label` draw the
labels (one instance per label, `VALUE_LABEL_VERTICES`), after every
series' picked highlights, scissored to the data area like every data
primitive; `vs_value_label_selection_<kind>` / `fs_value_label_selection` stroke
the selected label's selection box (the content box grown by the padding,
the stroke centred on its edge); only the range bar entry reads what lies
under a label (`value_label_under`), every other kind the plot background.
The compute entries `pick_value_labels_<kind>`
answer the nearest label within the pick distance by the distance to its
selection box (0 inside) as a `DATA_PICK_KIND_VALUE_LABEL` (4) candidate
whose index is the category; the renderer submits it with a paint order
after every series of the panel, so a label wins every tie against the
data it is drawn over.

---
### 5.18 Range bars (group 3, bindings 8 to 10)

The bars of a `DataRenderType::RangeBars` series: one instance per row of
its columns, floating from the row's start to its end value at its
position, drawn by the input fragment
[`common/range_bars.wgsl`](common/range_bars.wgsl), spliced into the bar
module after `box_plot.wgsl`, whose slot layout (`box_slot`), value reads
(`box_value`), rects and flat quads it shares, and before
`bar_columnar.wgsl`. The entries use the category bar pipeline layout and
group 3 unchanged: the pool at binding 8, a `CategoryBarParams` (§5.13) at
binding 9 and the lane table at binding 10, which a range bar series reads
as follows (CPU writer: `renderer/series.rs::range_bar_params`;
`RANGE_BAR_LANES`, 8 entries, a fixed schema).

| Entry of `category_lanes` | Meaning for a range bar series |
|---|---|
| `RANGE_LANE_END` (0), `RANGE_LANE_START` (1) | the f32 lane bases of the end (`y_column`) and start columns |
| `RANGE_LANE_LOW` (2), `RANGE_LANE_HIGH` (3) | the whiskers' low and high columns, `BOX_LANE_ABSENT` without whiskers |
| `RANGE_LANE_COLOR` (4) | the total flag column of `RangeColor::Direction` or the state column of `RangeColor::State`, `BOX_LANE_ABSENT` without one |
| `RANGE_LANE_PROGRESS` (5) | the progress column, `BOX_LANE_ABSENT` without progress |
| `RANGE_LANE_COLOR_MODE` (6) | `RANGE_COLOR_SINGLE` (0), `_DIRECTION` (1), `_STATE` (2) or `_ROW` (3) |
| `RANGE_LANE_STATES` (7) | the number of state styles, or of row colours under `RANGE_COLOR_ROW`: style slots `RANGE_SLOT_STATES..` |

| Member of `CategoryBarParams` | Meaning for a range bar series |
|---|---|
| `positions`, `count` | the position column's (`x_column`) lane base and the row count: any number of rows |
| `member`, `members` | the series' place among the layer's range bar series and their count, any number (a bar reads only its own columns) |
| `mode` | `CATEGORY_BAR_MODE_GROUPED`: the series stand side by side |
| `horizontal`, `gap_px`, `group_width` | as §5.13, from `Config::bar_groups`; the gap is in render pixels |
| `corner_radius_px`, `emphasis`, `scale`, `seed` | as §5.13; a floating bar is rounded at both ends |
| `slot_half` | `(0.5, 0)` on a categorical position axis, half the series' `slot_width` as a `(hi, lo)` pair on a numeric one |
| `genomic_segment` | on a genomic value axis (§5.31), the lane base of the segment column of that axis (`x_segment_column` for horizontal bars, `y_segment_column` for vertical ones); 0 and unread elsewhere |

A start, end, low or high value reaches the value axis through
`range_place(v, row)`, spliced after `range_bars.wgsl`: `range_place.wgsl`
returns `v` (the bar module and the bar emit), `range_place_genomic.wgsl`
returns the drawn genome coordinate of `v` in the row's segment (the
genomic range bar module, §5.31).

The part colours are the series' bar style map's slots (group 2,
bindings 5–7; CPU writer `renderer/style.rs::range_bar_style_map`, written
straight into the slot buffer's mapping, sized by the states or row
colours); range bars
have no per-bar overrides. A slot with a zero mask sets nothing:

| Slot | Lanes |
|---|---|
| `RANGE_SLOT_WHISKER` (0) | fill = the whisker colour, set only for an explicit `RangeWhiskers::color` (without it the whisker takes its bar's fill, `range_fill`, #688), gap = the whisker width px |
| `RANGE_SLOT_CONNECTOR` (1) | fill = the connector colour, gap = its width px |
| `RANGE_SLOT_UP` (2), `_DOWN` (3), `_TOTAL` (4) | fill = the direction and total colours of `RangeColor::Direction` |
| `RANGE_SLOT_PROGRESS` (5) | width ratio = the remaining opacity of `RangeProgress` |
| `RANGE_SLOT_STATES + k` | fill = the colour of state `k` of `RangeColor::State`, or row colour `k` of `RangeColor::ByRow` |

One instance draws `RANGE_BAR_VERTICES` (18): three quads in paint order,
the whisker (a flat stroke rect from the low to the high value at the
bar's middle, under the body), the body (`bar_surface`, §5.9 bars, over
the rounded rect from the start to the end, sampled at 2×2 subpixels with
the outline as the inside band, as a category bar's) and the connector (a
flat stroke rect at the bar's end value, from its edge to the edge of the
next row's bar facing it; none for the last row or a missing neighbour).
A NaN position, start or end, or equal ends, draws no bar and none of its
parts. The body's fill follows the colour mode: the series colour; the
up colour when the end pair is at least the start pair (compared high word
first) and the down colour otherwise, the total colour where the flag
reads 1; or the style of the state `round(v)`, the series colour past the
styles; or row colour `row % count` of `RangeColor::ByRow` (the series
colour without row colours). With progress, the body past `start + p · (end − start)` (`p`
clamped to `0..=1`, the difference taken on the pairs so a time axis keeps
its precision; a NaN `p` draws the bar whole) is drawn at the remaining
opacity. The renderer compares the given ends, maps a given state and
maps the row index to a colour.

`vs_range_bar_selection` / `fs_range_bar_selection` draw the picked bar's
body ring and emphasis as a category bar's (one quad, the body). The
compute entry `pick_range_bar` answers, per bar, the nearest of its body
(the rounded-rect distance), its whisker and its connector (their rect
distances), each from the function its draw uses, within the pick
distance, as a `DATA_PICK_KIND_HISTOGRAM_BIN` candidate whose index is the
row and whose `index1` is the bar's drawn length along the value axis in
render pixels (f32 bits, `PickedData::HistogramBin::extent_px`, a display
parameter); a connector is a candidate of the bar it leaves. A bar's value label
(`VALUE_LABEL_KIND_RANGE`, §5.17) is placed at the body's end by the
category bar rule, a range bar counting as grouped. Nothing per bar is
stored anywhere; the CPU keeps the lane bases, the part colours of the
configuration and the columns' scalar statistics (the fit).

On a polar chart (#666) range bars draw through a fragment and entries of
their own (`range_bars_polar.wgsl`; `range_bars_polar_entry.wgsl`:
`vs_range_bars_polar`, `vs_range_bar_selection_polar`,
`pick_range_bar_polar` and their fragments), spliced only into two lazily
compiled modules, `bar_range_polar` and `bar_range_polar_genomic` (the
genomic placement), and drawn by pipelines of their own
(`PrecisePipeline::RangeBarPolar`, `GenomicPipeline::RangeBarPolar`, their
selections, and the `RangeBarPolar` pick kernels). The bar module and its
range bar pipelines carry no polar code: on lavapipe even an unreached
polar branch in them cost the rectangular first frame about 0.17 s, and
polar pipelines in the bar module were compiled by the browser's
background prewarm for every bar chart. `range_polar_bar` reads the
row's ends as `range_bar` does and builds the annular sector of the rose
wedge (§5.13, `radial_sector.wgsl`'s footprint, `category_wedge_distance`):
horizontal bars run along the angle (`p.y + p.z · v`, as `polar_ndc`
places a value) between their ends, their slot across the radius
(`category_radius_px` of the slot's edges, laid out by `category_member`);
vertical bars run along the radius in an angular slot, its layout measured
in pixels at the ring. A span past one turn is drawn as the turn; both ends
are rounded by the corner radius. `range_sector_bounds` is the sector's
bounding box without a loop. The polar body vertex carries the arc in
`radii` and the centre and radii in `progress`, which a polar bar does not
use (`range_polar_shape` rebuilds the sector for the draw and the
selection); the shading is the rectangular body's (`range_surface`) with
no progress fade. Only the body draws: whiskers, connectors, progress and
labels are refused on a polar chart (`RuleKind::PolarRangeBars`).

A polar body's coverage (`range_polar_coverage`) takes the four samples of
`category_coverage`, but along the value axis it tests each sample
half-open against the bar's exact ends: the polar angles of its start and
end brought into [0, 2π) (horizontal bars), or their radii in render
pixels (vertical bars), set by `range_polar_bar` in the shape's `radii`
and carried in `radii.w` and `metrics.w`. One bar's end and the next
bar's start come from the same value, so they are the same bits, and bars
that meet claim each sample once however narrow they are. The sector's
edge lines, built from each bar's own sines and cosines of its own angles,
disagree where two bars meet by the trigonometric error: on WARP, whose
sines are coarse, a million intervals round a ring left most pixels empty
(#666, Windows CI). Across the value axis the lane's radii or the slot's
angular edges decide, and the distance still draws the outline band and
any rounded corner wider than half a pixel. Its samples are placed from the
pixel's exact centre as a rose wedge's are, and the selection ring takes
the same coverage.

#### Dependency links

The links of a `DataRenderType::RangeLinks` series (#357) are drawn by
[`common/range_links.wgsl`](common/range_links.wgsl), spliced right after
`range_bars.wgsl`. A link series binds the group 3 of the range bar series
it names: that series' `CategoryBarParams` at binding 9 and its lane table
at binding 10, extended by a fixed head of four entries (`RANGE_LINK_LANES`,
12) and then three entries per SSOT link (`RANGE_LINK_STRIDE`). The CPU
writer `renderer/series.rs::range_link_data` writes the table straight into
the mapped buffer when the series is prepared, on an SSOT change. The links
take no pool column (the series is DataLess), and `range_bar(row)` is
exactly the bar that series draws.

| Entry of `category_lanes` | Meaning for a link series |
|---|---|
| 0 to 7 | the bars' own, as above |
| `RANGE_LANE_LINK_COUNT` (8) | the link count, any number |
| `RANGE_LANE_LINK_WIDTH` (9), `_HEAD` (10), `_INSET` (11) | the stroke width, the chevron's length and the default exit inset in render pixels, as f32 bits |
| `RANGE_LINK_LANES + i · RANGE_LINK_STRIDE` (12 + 3i) .. +2 | link `i`: its `from` row, its `to` row, and its stored exit, a fraction of the predecessor's drawn length, as f32 bits (NaN for a link without one) |

The geometry sits in the lane table rather than `Style` because the pick
compute binds no `Style`; the draw, the highlight and the pick read one
route. One instance is one link and draws `RANGE_LINK_VERTICES` (6): one
quad over the route's bounding box, whose fragments rebuild the route from
the link's index and cover by distance to its centre line (half the
stroke, antialiased over one pixel), so overlapping parts never blend
twice. The route follows the web Gantt convention and is built on every
draw from the two bars, with the value axis signed so the successor runs
forward:

- The exit is on the predecessor's edge facing the successor's row: the
  link's stored fraction mapped onto the predecessor's drawn span from its
  first end (#357), or, for a link without one (no layout has run),
  `inset` in from that end, kept on the bar. The layout chooses the
  fraction from the two bars (`RangeLinkSeries::chosen_exit_offset`).
  When the successor starts too soon for the last leg and its head, the
  exit moves back to `successor start − head − 4 px`, so the route never
  turns back through a bar. The tip gap and the lead are
  `RANGE_LINK_TIP_GAP_PX` and `RANGE_LINK_LEAD_PX`, mirrored by the
  model's constants of the same names.
- The first leg runs across to the successor's centre line. It turns
  through one quarter arc of 4 logical pixels, fitted to both legs.
- The last leg runs along the centre line to 1.5 px before the successor's
  start.
- The head is an open chevron of two arms `head` pixels long.

Links leaving one bar share their trunk. Bars on one centre line (tasks on
one row) get a straight link out of the predecessor's last end, so no
stroke runs inside a bar whose unfinished part is translucent. A row that is NaN, negative or
past the bars' row count, or a bar that draws nothing, draws no link. The
colour is the series' `Style` colour; nothing per link is stored. A link
series draws just before its bars whatever its place in the list
(`data_config::series_draw_order`), so the bars cover the link ends.

`vs_range_link_selection` / `fs_range_link_selection` draw the picked
link's route in the selection colour, its stroke widened by the
selection's width on each side. The compute entry `pick_range_links`
answers the nearest point of the route (legs, corner or chevron) within half the stroke plus the pick
distance, as a `DATA_PICK_KIND_HISTOGRAM_BIN` candidate whose index is the
link's row and whose `index1` is its predecessor's drawn length in render
pixels (f32 bits, the route's `span`): the span a stored fraction is
mapped onto, which the exit drag divides its pixels by (`extent_px`). The route's lengths (the tip gap,
the last leg before the head, the same-row test, the corner) are logical
pixels scaled by `range_link_scale()`, with the stroke, head and inset the
CPU scales. The route is appearance: it reads the values the bars are
drawn from, and the user reads no value computed from them.

### 5.19 Violins and raw points (group 3, bindings 8 to 10)

A `DataRenderType::BoxPlot` series' violin (`BoxPlot.violin`) and raw
points (`BoxPlot.points`), drawn by the input fragment
[`common/violin.wgsl`](common/violin.wgsl), spliced into the bar module
after `range_bars.wgsl`, each with a group 3 of its own over the box
group's layout: the box params of §5.15 (`box_slot` places the violin
where the box stands), with these lane tables (CPU writers:
`renderer/series.rs::violin_params`, `box_points_params`).

| Violin lane | Meaning |
|---|---|
| `VIOLIN_LANE_HALVES` (0) | the halves drawn: 1 (a symmetric body or one half) or 2 |
| `VIOLIN_LANE_FIRST_SEGMENTS` (1) | the first half's curve values: instances past them are the second half's |
| `VIOLIN_HALF_BASE + 7h + 0` | half `h`'s side: `VIOLIN_SIDE_BOTH` (0, mirrored), `_LOW` (1), `_HIGH` (2) |
| `+ 1`, `+ 2` | its curve's values and offsets lanes (a ragged column, §5.14, one group per category, ascending within a group) |
| `+ 3`, `+ 4` | its group count and value count |
| `+ 5` | its density column's lane, index-aligned with the curve's values |
| `+ 6` | its density scale as `f32` bits: the density drawn at the full half thickness |

`VIOLIN_LANES` (16) is a fixed schema. The style
map's slot `h` is half `h`'s fill, outline colour and outline width, and
each box override is one row keyed by its category's row with the
override's colour as the fill and its style's outline (CPU writer
`renderer/style.rs::violin_style_map`). Slot `h` and an override with a
violin style also carry the fill pattern (#901, §5.37) under
`BAR_STYLE_MASK_PATTERN`; an override's violin style without one clears
the half's. `ViolinVsOut` passes the resolved `pattern` and
`pattern_color` flat (locations 7 and 8), and `fs_violin` applies
`fill_pattern_apply` to the body colour at `local`, the fill and the
outline's inner mix alike, before the selection emphasis. The vector emit
writes them in the violin record's spare lanes (`at + 3`, `at + 4`).

One instance is one curve segment, value `s` to `s + 1` of a half: it finds
its category by a binary search over the half's group offsets (`log2` of
the groups steps) and draws nothing at a group's last value, so the draw
costs `VIOLIN_VERTICES` (6) per curve value and a long curve costs only its
own segments. The quad covers the trapezoid the two half widths span
(`density / density_scale · thickness / 2`), the neighbours' widths and
the outline, one pixel past its value range. A pixel is owned by the
segment whose half-open value range holds its snapped centre, so the
segments tile without seams under multisampling; the fill is measured
across the slanted edge, the outline is the distance to the segment's edge
and its neighbours' (round joins), the caps at a group's ends and a half's
straight side at the middle; an edge with no width at either end has no
outline, so no stalk is drawn where the density is zero. A NaN value or density draws no segment
there. The host computes the density; the renderer scales the density it
is given.

`vs_violin_selection` draws every segment of the series and keeps the
selected category's (and half's, §2.5) outline ring with the body's
emphasis. The compute entry `pick_violin` tests each category and half
once: the cursor's position along the value axis selects the segment by a
binary search over the group's values (their pixels are monotone), the
cursor is inside the fill when within the segment's interpolated half
width, and otherwise its distance is the outline's as the draw measures
it, less half the outline width. A hit is a `DATA_PICK_KIND_HISTOGRAM_BIN`
candidate naming the category, with the half in `index1` (0 for a
symmetric body, the half's `VIOLIN_SIDE_*` for a split one), which the
CPU decodes into `PickedData::HistogramBin.half` for a violin's candidates
only (a histogram's `index1` carries its envelope).

The raw points' params are the box params with `positions` the points'
category position column and `count` the rows both point columns hold;
the lane table holds the values lane (`BOX_POINTS_LANE_VALUES`), and style
slot 0 the colour (fill) and, in `finish`, the radius in render pixels,
the jitter and offset shares and the shape (`marker.wgsl` base id, plus
`BOX_POINTS_FILLED` when filled; CPU writer `box_points_style_map`). One
instance per point draws a marker at its member's middle moved across by
`category_jitter_cross` (§5.20), with the scatter shader's coverage rule
(`shape_distance` at the shape's visual radius and `marker_edge`), so the
point pick measures the same marker. `vs_box_point_selection` rings the
selected point. The points are picked by the point picker (§5.20), not the
data pick.

### 5.20 Category slot placement

[`common/category_jitter.wgsl`](common/category_jitter.wgsl) holds the box
group's member layout and the raw point placement, spliced into the bar
module (whose `box_slot` places boxes, range bars and violins with
`category_member`) and into the pick marker modules. Both measure in
chart-area render pixels with y down (`category_frame_px`).
`category_member(slot_a, slot_b, members, member, width_ratio, gap_px)`
gives the member's first edge, thickness and the slot centre: the group
covers the slot's centred `width_ratio`, its members side by side `gap_px`
apart. `category_jitter_cross(middle, thickness, offset, jitter, index,
seed, horizontal)` moves raw point `index` from its member's middle by
`offset` half thicknesses (negative towards smaller category values) plus
up to `jitter` either way by `sketch_hash01(index, seed)`: a hash of the
point's index and the series salt, the same on every draw and pick, so a
point never moves while the chart is panned, resized or exported.

The point picker places such a point through the exact variant
`PICK_VARIANT_CATEGORY_JITTER` (256), and the nearest-datum pick (#381)
whenever the series has a category slot: `pick_category_jitter_px` (the
fragment `gpu_pick/category_place.wgsl`, spliced by both) measures the
slot of the point's category position as the draw does, from
`PickQueryParams.category` (group width, gap in logical pixels, jitter,
offset) and `.category_slot` (member, members, horizontal, seed), and
returns the marker's centre in the draw's pixel frame. The axis gates are
not variant-specific: the series' marker reach grows by one and a half
category slots (`query_params`), so the gate on the category axis covers
the slot's extent, and the exact pass decides. A hit is a marker
candidate, `PickedData::Point` with the point's row.

### 5.21 3D projection and the surface mesh (group 3, bindings 4 and 5)

[`common/project_3d.wgsl`](common/project_3d.wgsl) holds the camera of a 3D
chart (`Config.view_3d`) at group 3 binding 4: `View3d`, the CPU twin
`surface_mesh.rs::View3dGpu` (240 B). A point is placed by its three axis
fractions `t`: `view3d_axis_t` reads x and y on the chart's own axis ranges
(the transform, without the panel placement the flat draws add) and
`view3d_z_t` reads a height on `right_y`. `project_box` maps `t` to the
panel composite's clip space with depth, `project_box_live` to the frame
target's (the live highlight), and `box_space_point` to box space for shading.
`box_visible` clips a fragment to the box. Both matrices are
`Config::view_matrix` composed on the host with the target's pixel map, so
the draw, the ID pick and the CPU decorations project through one camera.
This is the projection layer the 3D vector glyph reuses (§5.3 3D
form).

[`common/field_paint.wgsl`](common/field_paint.wgsl) holds the colour a
field paints: `z_ramp_t`, `field_fill_color` (continuous or banded) over
`field_value_color` (a placed value's colour, shared with the triangle
mesh, §5.25; its continuous colour is `field_continuous_color`, which
reads no group 2 binding 6, so the vector export's cell emit, a compute
entry, can call it, §5.30), the contour level search (`contour_block_candidates`), the
stroke compositing (`contour_level_over`, `ContourPaint`) and the lookup
metadata at group 2 binding 6. The heatmap fill (`field_columnar.wgsl`),
the surface and the triangle mesh splice it, so a surface is coloured
exactly as the heatmap of its grid and a mesh's contours are searched and
composited as the heatmap's.

The surface modules (`surface_mesh/`, assembled by `assembled!` with the
field grid, the field paint, the ramp, the material and the projection)
read `SurfaceParams` at group 3 binding 5 (`surface_params.wgsl`, CPU twin
`surface_mesh.rs::SurfaceParamsGpu`, 80 B: the colour grid's column base,
the `SURFACE_COLOR_GRID` / `SURFACE_WIREFRAME` / `SURFACE_LIT` flags, the
picked sample (a grid's column and row, or a mesh's triangle and 0;
`SURFACE_NO_PICK` for none), the wireframe's width and colour, the pick ID
and the material). The entries (`surface_entry.wgsl`: `vs_main` /
`fs_main`, `fs_pick`, `vs_selected` / `fs_selected`) know no lattice: they
draw what the input fragment spliced before them defines, and there are
two inputs (`surface_mesh.rs::SurfaceInput`), each a module of its own
(`SURFACE_SHADER`, `TRI_SURFACE_SHADER`):

- `SurfaceVertex` / `surface_vertex(instance, vertex)`: one instance's
  vertex, with its primitive in `quad` (a grid quad's `(i, j)`, a mesh
  triangle's `(index, 0)`), its position inside it in `frac` (`(x, y, 0)`
  of a quad, the barycentric weights of a triangle), its box point and its
  normal; `valid` false drops the primitive, as a NaN breaks a line.
- `surface_fill_color(quad, frac)`: the premultiplied fill there.
- `surface_edge_px(in)`: the fragment's distance in pixels to the nearest
  edge of its primitive, for the wireframe.
- `surface_pick_ids(in)`: what the ID pick writes.
- `surface_selected_vertex(k, vertex)` and `surface_patch(in)`: the picked
  patch's instances, and whether a fragment lies in the patch with its
  distance to the patch's border (`SurfacePatch`); the patch test runs
  first in `fs_selected`, in uniform control flow, as it and the wireframe
  call `fwidth`.

The grid input (`surface_input_grid.wgsl`) draws one instance per quad
between four neighbouring samples, six vertices, from the field group's
grid table; a quad with an unplaceable sample is dropped. `surface_normal`
takes central differences of the neighbouring heights for a lit material,
a shading value computed on every draw. `surface_fill_color` paints a quad
with `field_fill_color`: bilinear for `Interpolated`, the corners' mean for
`Flat`. The colour grid's columns follow the height grid's in the grid
table at `color_base`. Its pick writes kind 0 and the sample nearest the
fragment; its patch is the halves of the up to four quads around the
picked sample (`SURFACE_SELECTED_INSTANCES`).

The mesh input (`surface_input_mesh.wgsl`, over `tri_mesh/mesh_input.wgsl`,
#210) draws one instance per triangle, three vertices: each reads the
triangle's three indices and places all three vertices by the vertex
coordinate columns and the height column (grid table entry `MESH_HEIGHTS`,
2, the series' `z_column`) through `view3d_axis_t` and `view3d_z_t`, so
the three invocations agree on whether the triangle draws and on its
normal, the triangle's own from its three box points (`mesh_surface_normal`).
A triangle past the drawn count, naming a vertex past
`mesh_surface_vertex_count()` (the flat count and the height column) or
with an unplaceable vertex is dropped. `surface_fill_color` is the mesh's
`mesh_values_at` (the triangle's value, or the barycentric blend of its
corners' values) through `field_value_color`, as the flat mesh paints. Its
pick writes kind 2, the triangle and its vertex nearest the fragment (the
largest barycentric weight); its patch is the picked triangle, one
instance.

The floor contours are entries of the flat modules: the field module's
`vs_floor` / `fs_floor_contour` / `fs_floor_contour_pick` place a quad over
the box floor (`t.z = 0`) through `project_box`, its fragments carrying the
floor point in the flat entries' cell space, so the contour search runs per
floor fragment; the floor entries set the screen derivatives of that point
before painting (`contour_floor_width_scale`), which carry each stroke's
half-width to the floor along the level's gradient, so a floor stroke is
`line_width_px` wide on screen whichever way it runs (#259; a width in
floor-plane pixels would thin the strokes running across the view); the mesh module's `vs_tri_floor` / `fs_tri_floor` /
`fs_tri_floor_pick` (§5.25) place every triangle on the floor. The ID pick
writes `(id, 0, c, r)` for a grid surface sample, `(id, 2, triangle,
vertex)` for a mesh surface, and `(id | 0x80000000, level, c, r)` for a
grid floor contour or `(id | 0x80000000, level, triangle, 0)` for a mesh
floor contour, to an `Rgba32Uint` target with the depth test.

**3D points and lines (#132).** `view3d_point_t` places a sample of three
columns (x, y and the height of a series' `z_column`) and
`view3d_point_valid` accepts it when the flat sample is valid, the height
finite (positive on a logarithmic z) and the box point inside the box; a
sample outside the box is not drawn and breaks a line. `view3d_pick_id`
reads the series' pick id from `flags.w`, as the floor pick does. The
scatter, line and arc modules splice `project_3d.wgsl` (after the sample
validity) and gain the entries: `scatter_columnar.wgsl` `vs_3d` /
`vs_3d_mapped` (the height at slot 3 / 6, the flat marker quad around the
projected clip position scaled by its `w`, so it is `point_radius_px` on
screen; `scatter_vertex_clip` / `mapped_vertex_clip` are the flat vertex
functions with a clip position), `vs_3d_pick` / `vs_3d_mapped_pick` with
`fs_3d_pick` / `fs_3d_mapped_pick` (the ID pick: `(id, 1, index, 0)` where
the marker is at least half covered, `precise_marker_alpha` /
`mapped_marker_alpha` the fragment coverage `fs_main` / `fs_mapped` paint
with), and `vs_pick_ring_3d` / `vs_pick_ring_3d_mapped` (the ring through
`project_box_live`); `line_columnar.wgsl` `vs_3d` (the heights at slots 6
and 7, the flat stroke built between the projected ends, each corner at its
end's depth) and `vs_3d_pick` / `fs_3d_pick` (`(id, 1, nearer end, 0)`
where the stroke's dashes are at least half covered; the nearer end is
decided by `chord_t`, the fragment's fraction along the whole chord a → b,
since the pick's 1×1 target clips the stroke around the cursor and the
stroke's own `along_px` measures the clipped piece); `line_arc.wgsl`
`seg_init_3d` (`ARC_FLAG_3D` in `ArcParams.flags`, the height at `c_base`,
the chord length between the projected ends in the target's pixels, the
camera as group 3 of its own layout so the flat `seg_init` keeps its two
groups). The precise 3D entries bind the surface group (bindings 4 and 5)
as group 3; the mapped ones bind
`surface_mesh::create_view3d_value_map_bind_group_layout`, the point value
map (bindings 0 and 1) and the camera (4 and 5) in one group, because the
mapped scatter pipeline already fills groups 0 to 3. The draws take the
depth state `surface_mesh::point_depth_stencil` (`LessEqual`, written, no
bias): a marker is placed at the depth of the front of a ball of its radius
and a stroke at the front of a tube of its half width
(`project_box_front`, the box point moved that many output pixels towards
the eye, `flags.z` pixels per box half-diagonal), so a mark exactly on a
surface shows whole and a marker covers its own stroke at the sample. The
draws convert coverage to sample coverage (`alpha_to_coverage_enabled`,
`View3dPass::multisample`) on a multisampled composite, so an antialiased
fringe writes depth only on the samples it covers and a dense trajectory
stays solid; the picks render one sample into the ID target.

### 5.22 Ternary region fill (group 1) and its pick

[`ternary_region.wgsl`](ternary_region.wgsl), assembled with the transform,
the projection and the sample validity fragments, fills the closed polygons
a ternary series outlines (`TernaryRegionStyle`) by stencil-then-cover with
the even-odd rule into the panel composite's stencil attachment
(`Depth24PlusStencil8`, shared with the 3D surfaces, #49). Group 1 is the
pool as storage (binding 0), `TernaryRegionParams` (binding 1; CPU twin
`ternary_region.rs::TernaryRegionParamsGpu`, 32 B: the premultiplied fill
colour, the x, y and c lane bases and the vertex count) and the ring starts
(binding 2, `region_start: array<u32>`); no vertex slot is bound.
`vs_stencil` draws one triangle per instance `i`: the triangle's centre,
vertex `i` and the vertex edge `i` runs to (`region_edge_end`: the next
valid vertex, or past the ring's last the ring's first,
`region_ring_start(i) = region_start[i]`), with the stencil op `Invert`,
colour writes masked. `vs_cover` / `fs_cover` draws the whole triangle once
per series where the stencil is not zero and resets it (`NotEqual`,
`Zero`), so one series' polygons combine by even-odd. The anchor is fixed:
N triangles for N vertices.

The ring starts come from the ring-start scan, three compute entries of the
same module in group 2 (`ring_pool`, `ring_dst`, `ring_sums`,
`RingScanParams`; CPU twin `ternary_region.rs::RingScanParamsGpu`, 16 B:
the entry count of the level and the three lane bases), run by
`ternary_region.rs::scan_ring_starts` before every region draw and pick.
`ring_init` writes each
row's candidate, `i + 1` on a row `ternary_sample_valid` rejects and 0
otherwise; `ring_scan_block` takes the running maximum of each block of
256 in workgroup memory and writes the block's maximum to the level above;
the levels are scanned in turn up to one entry, and `ring_apply` folds
each scanned level into the one below. A row's start is then the row after
the nearest invalid row at or before it, so the closing edge reads one
index instead of walking its ring: an invocation that walks back from a
ring's last vertex to its first makes Metal kill the command buffer and
stop drawing on a ring of 131 072 vertices (#63). Every
invocation does a bounded amount of work, the depth is log256 of the rows,
and dispatches are two-dimensional so no level is bounded by one
dimension's workgroup limit. The rows' `u32` buffer is the only storage the
fill adds; the levels above it live for the one submission.

The point picker counts the same rule: under `PICK_FLAG_REGION` (query
`style.x`) the exact pass's `pick_region_crossing` tests every edge against
the ray from the cursor towards +x (`pick_region_edge_crosses`, half-open
in y so a vertex on the ray counts once; a ring's closing edge reads its
first vertex from the same scan, bound as the exact pass's group 2
`pick_ring_start` beside `pick_arc`) and folds its workgroup's
crossings to a parity and the lowest crossing index (`pick_shared_region`,
`pick_region_fold`), written as a `PICK_KIND_REGION` entry after the best
candidates (the workgroup candidate buffer holds two per group).
`pick_reduce_candidates` folds the entries of a series and, on an odd
parity, compares `pick_region_hit` (a `PICK_KIND_FILL` candidate at
distance zero on that index) with the best candidate, so the fill beats
every farther candidate and loses every tie to a marker or a stroke, as a
line fill does. The cross-series reduction sees finished candidates only.

### 5.23 Parallel coordinates (group 3, bindings 0 to 5)

[`parallel_columnar.wgsl`](parallel_columnar.wgsl), spliced into the line
module after `line_columnar.wgsl`, draws the rows of a parallel coordinates
series (`DataRenderType::Parallel`, `Config.parallel`, #141) and picks
them. Group 3 is the series' parallel data
(`line.rs::create_parallel_data_bind_group_layout`): the point value map
the row colours read (bindings 0 and 1, the line module's `line_value_map`
and `line_value_stops` of §5.2, the series' colourbar map when a colour
column is named and the renderer's neutral map otherwise), the column pool
as read-only storage (binding 2, `parallel_pool: array<f32>`),
`ParallelParams` (binding 3; CPU twin `line.rs::ParallelParamsGpu`, 16 B:
`rows`, `axes`, `color_lane`, `flags` with `PARALLEL_COLOR = 1`), the axis
lane table (binding 4, `parallel_lanes: array<u32>`, each axis's column
f32 lane base in axis order) and the axis range table (binding 5,
`parallel_axes: array<ParallelAxis>`; CPU twin `line.rs::ParallelAxisGpu`,
16 B: `lo` the axis minimum (`log10` of it on a logarithmic axis) as a
`(hi, lo)` pair, `span_inv` the reciprocal of the span in the same space,
`mode` with `PARALLEL_AXIS_INVERTED = 1` and `PARALLEL_AXIS_LOG = 2`).
Both tables are sized by the axis count and written straight into their
mappings (`create_parallel_data_bind_group`): nothing per row is on the
CPU, and no field bounds the number of axes. No vertex slot is
bound.

`vs_parallel` draws instance `inst` as segment `i = inst mod (axes − 1)` of
row `r = inst / (axes − 1)`: both ends are read from the pool through the
lanes (`parallel_value`), placed by their axes (`parallel_fraction`: `(v −
lo) · span_inv`, the high parts' difference first so close f64 values keep
their distance, in `log10` on a logarithmic axis, flipped when inverted;
invalid, by an explicit flag, for a non-finite value or a non-positive one
on a logarithmic axis),
and the quad is `line_stroke_vertex` (§5.6) between `(i, f_a)` and
`(i + 1, f_b)` in the chart's data space (the categorical `bottom_x`
positions, the normalized band of `left_y`), with no arc prefix (the
stroke is solid). An end without a value masks the segment. The row's
colour is a flat varying: `line_value_color` of the colour lane's value
under `PARALLEL_COLOR` (`nan_color` where non-finite), `style.color_premul`
otherwise; `fs_parallel` is `line_fragment_color` with it.
`vs_parallel_selected` is the same geometry in `style.color_premul` (the
selection's style as group 1): the picked row's segments are redrawn over
every series body. The pipelines are `PrecisePipeline::LineParallel` /
`LineParallelSelection` (`create_line_pipeline` with no vertex slots,
layouts `[transform, style, —, parallel]`).

`pick_parallel` (compute, the data pick query of `data_pick.wgsl` as
group 1, bindings 1 to 3 and 8, and the same group 3) tests one segment
per lane over `ceil(segments / 64)` workgroups and writes one partial per
workgroup; `pick_reduce_parallel` folds them (the two-pass typed pick,
#445, as the bar module's): a segment whose ends are placeable is a candidate at the
pixel distance from the cursor (in the draw's pixel frame, `data_to_px`)
to the segment, within `limits.x`; nearer wins and the earlier row on a
tie. The candidate is kind 0 (a point) with `index0` the row and `index1`
the nearer axis, so the pick answers `PickedData::Point { point_index }`.
The bundle's pipeline is `DataPickPipelineBundle.parallel`
(`GpuDataPickGeometry::Parallel`).

### 5.24 Probability axes (`common/probability.wgsl`)

The full set of a module splices this fragment; the basic variant splices
`probability_basic.wgsl`, which has the six signatures below and no `F⁻¹`
(§4, "Two assemblies of every module").

[#209](https://github.com/shim9610/figgy/issues/209). A probability `p` in
`(0, 1)` is drawn at `F⁻¹(p)` for the axis' code `kind`
(`Transform.scale_prob`). Every function reads the column's `(hi, lo)` pair, not its sum:
`q = (1 − hi) − lo` keeps the upper tail that `hi` alone rounds away.

| Function | What it computes |
| --- | --- |
| `prob_in_domain(pair, kind)` | `p > 0` and `q > 0`, which also rules out NaN and ±∞; on a Web Mercator axis (code 4) `|φ| < 90` |
| `prob_forward(pair, kind)` | Normal: AS241 `PPND7` on `min(p, q)`, signed by side (about 1e-7 relative). Weibull: `ln(w)`, `w = −ln(1 − p)` by the series below `p = 0.01` and `−ln(q)` above. Logistic: `ln(p) − ln(q)`. `p` and `q` are floored at `1e-30` first |
| `prob_slope(pair, kind)` | `dF⁻¹/dp`: `√(2π)·exp(z²/2)`, `1/(q·w)`, `1/(p·q)`; Web Mercator `1/cos φ` |
| `prob_inverse(y, kind)` | `(p, 0)` below the median and `(1, −q)` above; the normal uses Numerical Recipes' `erfcc` (under 1.2e-7) |

**Sites.** `axis_pair_to_t` and `axis_px_per_unit_at` take `prob` after
`is_log` and branch on it first, so the linear and log paths keep their
own arithmetic. `sample_valid` and `pick_coordinate_is_valid` omit a value with
no position (a line breaks there, as at a non-positive sample on a log
axis). `axis_baseline_ndc` clamps an area or stem baseline at or past 0 or
1 to the axis end on its side (`p ≤ 0` the low end, `p ≥ 1` the high one;
an inverted axis swaps them). An error bar or bar end outside `(0, 1)` goes
through the floor, far past the axis end, and is cut by the scissor.
`t_to_pair` (the contour label anchors) inverts through `prob_inverse`. The
polar radius, category bars, 3D boxes, the colourbar and parallel axes
refuse the scale and pass 0.

**Accuracy.** The ticks are placed in f64 (`figgy_model::probability`,
`PPND16`), the data in f32. Over `0.1 %..99.9 %` an f32 error of about
5e-6 in `z` is 0.003 px on a 4096 px axis.
`probability_axis_places_points_at_every_tail` (`tests/pick_draw_agreement.rs`,
in `NUMERIC_TESTS`) draws each scale at both tails and checks the ink
centroid within 0.5 px at 2x (the antialiased marker's centroid, not the
f32 error, sets that bound) and the GPU and CPU picks within 0.5 px. The
low tail reaches the floor (`z ≈ −11.4`); the high tail ends at the f64
input, `q ≥ 2⁻⁵³` (`z ≤ 8.2`). A window like `0.4999..0.5001` shows the
f32 error, as a log axis does. CPU twin (test support):
`cpu_twin::prob_forward`.

**Web Mercator (code 4,
[#699](https://github.com/shim9610/figgy/issues/699)).** A latitude `φ`
in degrees is drawn at `atanh(sin φ)`. The transform holds the first
bound `φ₀` in `data_min` and `φ₀` plus the Mercator span in degrees in
`data_max` (both f64 on the CPU), so `range` is the span. An f32
`atanh(sin φ) − atanh(sin φ₀)` loses the window at high zoom (about 4 px
at zoom 18), so the fragment computes the difference relative to `φ₀`:

| Function | What it computes |
| --- | --- |
| `merc_sin_versin(x)` | `(sin x, 1 − cos x)` by their Taylor series to `x¹³` and `x¹⁴`, `|x| ≤ π/2` (truncation under 1e-8 there, relative at every size; WGSL's built-in `sin` promises only an absolute 2⁻¹¹) |
| `merc_bound(min_hi, min_lo)` | `(sin φ₀, cos φ₀)` from the series |
| `merc_atanh(x)` | `x + x³/3 + …` below `|x| < 1/16`, `½ ln((1 + x)/(1 − x))` above |
| `merc_delta(v, min_hi, min_lo)` | `d = v.hi − min_hi` in radians; `s = sin φ − sin φ₀ = c₀ sin d − s₀ (1 − cos d)` from the half angle; `atanh(s / (c₀² − s₀ s))` in degrees, plus the low lanes' `(v.lo − min_lo) / cos φ` (first order) |
| `merc_data_t(v, …)` | `merc_delta / range`, which `axis_data_t` returns for code 4 before the linear and log arithmetic |
| `merc_inverse(t, …)` | the latitude pair at `t`: `s` from `tanh`, then `d` by four Newton steps on `c₀ sin d − s₀ (1 − cos d) = s` from `d = s / c₀`, returned as `(min_hi, min_lo + d)`; `t_to_pair` (contour label anchors) calls it |

`prob_in_domain(pair, 4)` is `|φ| < 90`, so a marker or line sample at a
pole is omitted; `axis_baseline_ndc` clamps a baseline there to the end on
its side (south below the equator). `prob_slope(pair, 4)` is `1 / cos φ`,
the Mercator degrees per degree of latitude. A Web Mercator axis selects the
Mercator set (`axis_shader_set`); the basic twin's `merc_data_t` and
`merc_inverse` (`mercator_basic.wgsl`, which the basic and the full set
splice) are unreached without code 4.

**Accuracy.** `web_mercator_axis_places_points_at_every_zoom`
(`tests/pick_draw_agreement.rs`) draws seven points on windows from zoom 0
to 20 at five latitudes from the equator to 84.9°, upright and inverted:
the ink centroid at 2x and the GPU pick are within 0.5 px of the f64
position, and the CPU twin
picks the same points up to zoom 14, where its f32 inputs still resolve a
pixel. Each point sits a quarter of a 2x pixel off the pixel grid, so its
hard-edged square covers the same rows under any error below a quarter
pixel and its centroid is 0.25 px off by construction. The GPU pick, which
has no such step, measures 0.0002 px on lavapipe. The same test with an
absolute f32 `atanh(sin φ)` fails at zoom 11 by 2 px.

**The low lanes join last.** The two lanes' differences are never added
before the nonlinear steps: the high one drives the series and `atanh`, the
low one is added at the end through the slope `1 / cos φ`. A shader compiler
may reassociate float sums (HLSL allows it unless a value is `precise`), and
`(v.hi − min_hi) + (v.lo − min_lo)` reordered as `(v.hi + v.lo) − …` rounds
the low lane to the latitude's ulp: 0.4 px at 2x at zoom 14 and 63.7°,
growing eightfold every three zooms, as WARP (DX12) drew before the split.
Only additions of like magnitude follow the split, so no reordering of them
cancels anything.

**The span joins its lanes by a ratio.** The axis' Mercator span in degrees
(`merc_range`, read by `merc_data_t` and `merc_inverse`) is the same kind of
pair difference: near a pole at deep zoom it is a few hundred ulps of the
latitude, so a compiler that regroups `(max_hi − min_hi) + (max_lo − min_lo)`
(for example as `(max_hi + max_lo) − (min_hi + min_lo)`) loses the low lanes:
WARP drew points 1.3 px off at zoom 17 and 78.2° after the split above, and
that regrouping written into the shader fails the same case on lavapipe.
`merc_range` computes `high · (1 + low / high)` (or `low` when the high lanes
are equal), and no reordering moves a term across a division.

### 5.25 Triangle meshes (group 2 under `FIELD_MESH`)

The triangle mesh module (`tri_mesh.rs::TRI_MESH_SHADER`, #210) splices
transform, style, projection, probability, sample validity, `grid_pair`,
`field_grid`, the ramp, `field_paint`, the data pick and `project_3d`, then
[`tri_mesh/mesh_input.wgsl`](tri_mesh/mesh_input.wgsl),
[`tri_mesh/mesh_entry.wgsl`](tri_mesh/mesh_entry.wgsl) and
[`tri_mesh/mesh_floor.wgsl`](tri_mesh/mesh_floor.wgsl). It binds the field's
group 2 layout unchanged (`create_field_data_bind_group_layout`) and reads it
under the `FIELD_MESH` flag (128):

| Member | Meaning for a mesh |
|---|---|
| `x_base`, `x_len`, `y_base`, `y_len` | the vertex coordinate columns (lane base and length) |
| `cols` | the grid table's entries: 2 on a flat chart, 3 on a 3D chart |
| `rows` | the triangle count (`TriangleStats::triangles`) |
| `flags` | `FIELD_MESH`; `FIELD_FACE_VALUES` (256) for one value per triangle; `FIELD_INTERPOLATED`, `FIELD_BANDS` and `FIELD_LOG_Z` as for a heatmap fill |
| `level_count`, `stop_count`, `z_min`, `z_max`, `opacity` | as for a heatmap fill: the colourbar's ramp and bands |
| `line_width_px`, `level_color_count` | the contour stroke, as a contour group's: one group serves the fill and the contours |
| grid table entry 0 (`MESH_VALUES`) | the value column, read with `grid_value(0, i)` and its bound check |
| grid table entry 1 (`MESH_INDICES`) | the triangle index column, three `u32` lanes per triangle (§5.14) |
| grid table entry 2 (`MESH_HEIGHTS`, 3D only) | the height column (the series' `z_column`), read by the surface and the floor (§5.21) |

CPU writer: `renderer/prepare/field.rs::ensure_mesh_scratch`, cached in
`field_cache` under the series id and compared by `FieldSignature` (which
carries the level colours a mesh's one group holds, and on a 3D chart the
height column's epoch).

`mesh_input.wgsl` is the reading the flat entries, the floor entries and
the triangle surface (§5.21) share: the counts (`mesh_vertex_count`,
`mesh_triangle_count`), the indices (`mesh_index`), the placed triangle of
the flat draw (`mesh_triangle`), the value at barycentric weights of a
triangle read through its indices (`mesh_values_at`) and the gradient of a
triangle's linear interpolant from its three vertices in pixels
(`mesh_gradient_from_px`, with `mesh_gradient_px` for a placed triangle).

**Draw.** One instance per triangle, three vertices, no vertex buffers:
`draw(0..3, 0..rows)`. `vs_tri` reads the triangle's three indices and
places all three vertices (`mesh_triangle`), so the three invocations agree
on whether it draws and on its flat varyings. A triangle is not drawn (every
vertex outside the clip volume) when it is past `mesh_triangle_count()`
(`rows`, the index column's whole triangles, and for face values the value
column's length), names a vertex at or past `mesh_vertex_count()` (the
shortest coordinate column and, for vertex values, the value column), or
has a vertex `sample_valid` refuses. The vertex check runs on every draw: a
later upload can shorten a column, and it also keeps every read inside its
own column.

**Fill.** `fs_tri` shades `field_value_color(mesh_fragment_value(..))`:
the triangle's own value under `FIELD_FACE_VALUES`, else the barycentric
blend of its corners' value pairs. The barycentrics are interpolated
`perspective, centroid` (an orthographic flat chart has `w = 1`, so this is
linear in screen space, and an edge sample never extrapolates). A
non-finite corner value paints the whole triangle `nan_color`. The fill is
opaque per sample without coverage antialiasing: under MSAA each sample of a
shared edge is covered by exactly one triangle, so adjacent triangles do not
seam.

**Contours.** `fs_tri_contour` draws the same instances after the fill. The
vertex stage computes the length of the triangle's gradient in output pixels
from its three placed vertices (`mesh_gradient_px`, analytic, never
`dpdx`); the fragment's distance to level `L` is `|f − L| / |∇f|`, exact for
a linear function. The level search (`contour_block_candidates`) and the
compositing (`contour_level_over`) are the heatmap's. A zero gradient is a
plateau and draws nothing; face values draw no contours. The interpolant is
continuous across a shared edge, so a stroke continues into the neighbour;
at the mesh boundary half the stroke is clipped.

**Pick.** `pick_tri_mesh` is a compute entry over the same group 2 (layout:
transform, the data pick query, the field's group 2), one triangle per lane
over `ceil(triangles / 64)` workgroups (#445). Each workgroup writes two
partials, its fill's best in the first half of the partials and its
contour test's nearest triangle in the second; `pick_reduce_tri_mesh`
folds both halves and runs the contour test on the nearest triangle once. It works in the draw's pixel frame (axis `t` times the
target size) at the centre of the cursor's pixel:

- A triangle is a candidate inside it (distance 0) or within one output
  pixel of its edge (`MESH_PICK_FRINGE_PX`, the multisampled fringe), and
  only where the fill paints there (`field_fill_paints` on the value at the
  nearest point of the triangle). Nearer wins; on a tie the higher triangle,
  which is drawn later. It answers `DATA_PICK_KIND_MESH_TRIANGLE` (5) with
  `index0` the triangle and `index1` its vertex nearest the cursor.
- With `DATA_PICK_FLAG_CONTOUR`, the drawn triangle nearest the cursor
  within the fringe gives the stroke test after the reduce: for each level,
  `max(|f − L| / |∇f| − w/2, 0)` from that triangle's linear interpolant at
  its nearest point, plus the cursor's distance to the triangle. A stroke
  within `limits.x` wins over the fill and answers
  `DATA_PICK_KIND_CONTOUR_LEVEL` with `index0` the level and `index1` the
  triangle. The level loop runs once, after the reduce: no loop is nested in
  another (#236).

The bundle compiles its own mesh module for this entry, since the draw
compiles the module only when a mesh is drawn.

**On a 3D chart** (`Config.view_3d`) the fill draws as a surface through
the triangle surface module (§5.21) and the contours on the box floor
through the floor entries of `mesh_floor.wgsl`: `vs_tri_floor` places each
triangle's vertices at `t.z = 0` through `project_box`, carrying the values
and the gradient `vs_tri` carries (`mesh_triangle`, `mesh_gradient_px`);
`fs_tri_floor` sets `mesh_floor_width_scale` to the screen gradient of the
fragment's value over that floor-plane gradient (`mesh_floor_screen_scale`,
before any discard), so the stroke is `line_width_px` wide on screen, as a
heatmap's floor contours' is (#259), and is `mesh_contour_paint` with the
fragment clipped to the box floor
(`MeshOut.floor_t`, the fragment's axis fractions, zero in the flat
entries), and `fs_tri_floor_pick` writes `(id | 0x80000000, level,
triangle, 0)`, with the same width scale, so the draw and the 1×1 pick
agree. The flat mesh pipelines are not compiled for a 3D chart.

**Selection.** `fs_tri_selection` runs over `vs_tri` with the data selection
uniform as group 1 (`TriMeshPass::Selection`), through the selection layer's
instances: the picked triangle alone (`DATA_SELECTION_KIND_MESH_TRIANGLE`,
`indices.y` the triangle), outlined inside its edges at `metrics.x` from the
barycentrics over their `fwidth` (taken first, in uniform control flow); or
every triangle (`DATA_SELECTION_KIND_CONTOUR_LEVEL`, `indices.y` the level),
painting that level's stroke widened by `metrics.y`.

The gradient only sets stroke coverage, and the blend only shades given
values; nothing per vertex is stored.

### 5.26 Molecules (group 2, bindings 0 to 2)

The molecule module (#560, `data_render/molecule.rs`) binds the transform
(group 0), a style (group 1, whose colour is unused: the colours are the
params'), the molecule data (group 2: the whole column pool, the colour bar
stops and `MoleculeParams`, the CPU twin `MoleculeParamsGpu`, 224 B) and the
3D camera (group 3, binding 4, §5.21). No vertex buffers and no instancing:
one draw of six-vertex quads, quad `q` vertex `6 q` on, issues a series'
atoms (`q < atom_count`) and then its bond slots (bond
`(q - atom_count) / bond_slots`), read from the pool by the params' lane
bases. A software rasterizer pays a fixed cost per instance, so the quads
are not instances; a range longer than `MOLECULE_DRAW_QUADS` (2^28) quads
is issued as several draws whose instance index is the chunk
(`molecule_draws`), so a vertex index stays below 2^32 and every quad is
drawn. A bond endpoint is the integer `hi + lo` of its pool pair
(`molecule_index`); one that is not finite, not an integer or not below
`atom_count` names no atom and skips the bond.

`molecule_element.wgsl::molecule_element_look` holds the element table
(CPK colour, van der Waals radius) as one `switch`; the vertex entry reads
its one or two atoms in a loop with one call site of the element table and
the colour modes (#363), and the bond pick module splices the same
fragment, so a bond is picked outside the balls the draw places. A bond's
quad spans the length between where it leaves its atoms' spheres, and its
two halves take the colours of the atoms at their ends. The fragment stage
casts the eye ray through the quad's box point (`molecule_ray`: from the
eye for a perspective camera, along the view for an orthographic one),
intersects the sphere (a cylinder of no length) or the cylinder, shades
the hit with `material_light` over the base colour at
`material_texture_mean` (§5.9; the texture is left out: an impostor is a
few pixels to a few dozen across) and writes `@builtin(frag_depth)`: the
hit's depth through the composite's camera. The live entries
(`vs_molecule_live` / `fs_molecule_live`) draw the picked atom's quad or
the picked bond's slots into the live slot through `view_proj_live`,
without depth, brightened by the params' emphasis and ringed.

### 5.27 Cartoons (group 2, bindings 0 to 2)

The cartoon module (#562, `data_render/cartoon.rs`) binds the transform
(group 0), a style (group 1, whose colour is unused), the molecule's data
layout (group 2: the whole column pool, the colour bar stops and
`CartoonParams`, the CPU twin `CartoonParamsGpu`, 192 B) and the 3D camera
(group 3, §5.21). It splices `molecule/molecule_shared.wgsl` (the id
colour, the highlight outline, the clip position and the culled vertex,
moved out of `molecule_input.wgsl` unchanged) before
`cartoon/cartoon_input.wgsl` and `cartoon/cartoon_entry.wgsl`.

No vertex buffer and no instancing. Residue `r` is 156 synthetic vertices,
thirteen ring slots of twelve (the previous residue's last section, the
residue's nine own sections from `t = -1/2` to `+1/2` with the first and
the last twice, and the end section), vertex `v` of the draw with instance
index `k` being residue `420 k + v / 156`; a fixed 16-bit index buffer
(`cartoon_index`, the grid's topology for 420 residues and the same for
every trace) joins them into ten bands of twelve quads, so each vertex is
shaded once. Each vertex reads the seven trace
rows `r - 3 ..= r + 3`, their codes and chain ids in one loop (one call
site each, #363; the residue's own row first, then its neighbours, so a
residue the draw does not place, or a joining or closing band that is not
needed, stops early), and nothing else. Slot 0 is the previous residue's
last section recomputed with its convention, so the band between slots 0 and 1
closes a change of section (an arrowhead's base, a helix's end) or caps a
chain; where the section does not change, the band is culled. The spline is
Catmull-Rom through the rows moved along their discrete curvature by their
own code (a strand's pleat smoothed out, a helix cylinder on its axis); a
row across a chain change or not placed is the reflection of its
neighbour. The frame's normal blends the two segment rows' curvatures: on
a helix as they are (each points to the axis, so a ribbon's broad face
stays turned out along the whole helix), elsewhere with the other row's
sign turned to agree with the owner residue's. The section is
an ellipse chosen by a branch on the code. Shading is `material_light` on
the base colour at `material_texture_mean` (§5.9), as the molecule's; the
depth is the triangles' own (no `frag_depth`). `CARTOON_FLAG_THIN` (the
widest section under two output pixels, a display parameter the CPU
chooses) draws the first, middle and last own sections as a band across the view, two vertices
each, through the index buffer's second part. The live entries
(`vs_cartoon_live` / `fs_cartoon_live`) draw the picked residue's
vertices into the live slot through `view_proj_live`, without depth, their
back faces discarded, brightened by the params' emphasis with a rim
outline.

The pick reuses the bond kernel (`gpu_pick/nearest_project_bond_3d.wgsl`)
in a trace mode (`vector_px.w` 1): datum `i` is the trace piece from the
midpoint with `i - 1` through row `i` to the midpoint with `i + 1`, a half
left out across a chain change (the chain lane plus one in `vector.w`).

### 5.28 Lighting of a 3D panel: depth cue, outlines, occlusion

The lighting of a 3D panel (#564, `View3d::depth_cue`, `outline` and
`ambient_occlusion`) is appearance only: it changes colour after a series
is lit and never alpha, so no value, position, coverage edge or pick
result moves.

**Linear depth.** [`common/view_depth.wgsl`](common/view_depth.wgsl) holds
`view_depth(z, inv_k)`: a window depth turned back into a value linear in
the view. An orthographic camera's depth is already linear (`inv_k` 0); a
perspective one's is `k·(1 − near / w)`, and `inv_k` is
`surface_mesh.rs::depth_linearization`, `2 / (distance + 1)`.

**Depth cue.** [`common/depth_cue.wgsl`](common/depth_cue.wgsl) holds
`depth_cue(color, z)` over the camera's two lighting members (§5.21):
`cue = (near, far, start, strength)`, the box's nearest and farthest
corners as linear depth (`surface_mesh.rs::depth_cue_range`, so the fade
follows the box and never the data) with the fade's start fraction and its
strength at the far end, and `cue_color` (the premultiplied colour faded
towards, and `inv_k` in w). A strength of 0 is off and returns the colour
at the first branch. It is spliced after `project_3d.wgsl` and
`view_depth.wgsl` in the surface, triangle surface, molecule, cartoon,
scatter, line and 3D vector modules, and called by the entries that draw
into the panel composite only: the surfaces' `fs_main`, `fs_molecule`,
`fs_cartoon`, the scatter's `fs_3d` and `fs_3d_mapped` and the line's
`fs_3d` (each the flat entry's body, `marker_fragment`,
`mapped_marker_fragment` or `line_fragment_color`, then the cue; WGSL
cannot call an entry point), and the 3D vector's `fs_main` through its
projection layer's `arrow_fade` (`vector/project_box3d.wgsl`; the flat
`project_cartesian2d.wgsl` returns the colour). The picked highlight's
entries and the picks never call it. The floor contours (the field
module's floor entries) are not cued.

**Post pass.** Outlines and occlusion are one fullscreen pass over the
panel composite after its series drew (`data_render/lighting.rs`), reading
the composite's depth-stencil through its depth aspect. The module is
`view_depth.wgsl`, a depth input and `lighting/lighting_post.wgsl`,
assembled twice: `lighting/lighting_depth_single.wgsl` reads a
`texture_depth_2d`, `lighting/lighting_depth_multi.wgsl` a
`texture_depth_multisampled_2d` sample by sample. A renderer compiles the
one its target's sample count needs, so one pipeline per target, labelled
`figgy lighting post pipeline` or `figgy lighting post msaa pipeline`.
Group 0 is the depth (binding 0) and `Lighting` (binding 1, the CPU twin
`lighting.rs::LightingParamsGpu`, 48 B): the outline and occlusion radii in
output pixels (logical pixels times the display scale), the occlusion
strength, the outline's step threshold, the outline colour, the output
pixels per unit of linear depth and `inv_k`. Depth is read in output
pixels; the background (depth 1) is infinitely far.

The fragment first reads every depth sample of its pixel
(`textureNumSamples`, the target's) for the coverage and the nearest
depth; an uncovered pixel is discarded. The outline compares, at four
axes, the step to each neighbour at the outline radius with the slope the
other side shows (`(d_a − d_c) − |d_b − d_c|`), and inks the pixel where
one side lies farther by more than the threshold (the larger of a few
output pixels and 2 % of the box's half-diagonal in output pixels, so parts
that touch are not each outlined): the near side of each
silhouette and depth discontinuity, never a plane at any angle, and not
the middle of a part thinner than two outline widths. Its ink is scaled by
the coverage. The occlusion is the depth buffer's unsharp mask: at four
rings up to the radius and eight axes each (each ring turned from the
last), how far the pixel lies behind its two neighbours' mean, relative to
the ring, faded out for occluders between two and six radii in front. All
bounds are WGSL constants: 8 outline and 64 occlusion taps. The pass blends
`One, OneMinusSrcAlpha` on colour and `Zero, One` on alpha, writing
`(outline·ink, 1 − (1 − ink·a)·ao)`: outline over the composite darkened by
the occlusion, alpha kept. It draws into the composite's colour target
(multisampled or not) and resolves it; the composite pass then stores its
colour unresolved and its depth.

### 5.29 Column lanes (`common/column_lanes.wgsl`, #630)

Every pool column, resident or streamed, starts with a four-word header in
front of its values: `[lane words, 0, value count, 0]`. A lane base
(`handle.offset / 4`) names the first value, so the header's first word is
`pool[base - 4u]`. Lane words are 2 for a `(hi, lo)` pair and 1 for a single
word: an f32 whose `lo` reads as 0, or a `u32` index lane (§5.14). A reader
takes the lane words from the header and value `i` from
`column_value_word(base, lanes, i)` and the word after it, joined by
`column_value`, which keeps the second lane by masking its bits with all
ones for a pair and zero for a single lane: no branch and no `select`, so
no df64 path is duplicated per layout, and a software compiler that cannot
fold the lane count pays one `and` per read (a `select` cost the heatmap's
first pick about 0.15 s on lavapipe, #630). WGSL cannot pass a storage array to a
function, so each pool binding keeps its own two-line accessor over these
helpers. Index lanes read `bitcast<u32>(pool[column_value_word(...)])`. A
vertex-buffer family does not read the header: it knows a column's lanes on
the CPU (`ColumnHandle::lane_words`) and binds the values with that stride.

Streamed buffers lay their columns out the same way: the chunk work
buffer, the source cache, the view-resident buffer and the arc replay
leaves each hold `[header][values]` per column, and a chunk overwrites only
the values. A view that starts inside a column (the source cache's) passes
the column's lane base and the view's first value index, so a reader still
finds the header at `base - 4u` and reads value `first + i`.

### 5.30 Vector export emit (`common/vector_emit.wgsl`, #752)

An SVG export with `VectorData::Marks` writes each data layer from records
a compute entry emits in the module of the draw that layer uses: the marker
emit (`scatter_emit.wgsl`) in the scatter module, the stroke and fill emits
(`line_emit.wgsl`) in the line module, the error bar and stem emits
(`errorbar_emit.wgsl`) in the error-bar module, the histogram, envelope,
category bar, range bar, box plot, violin and raw point emits and their
highlights (`bar_emit.wgsl`) in the bar module. Each such module is the
draw module without its entry fragments (`scatter_entry.wgsl`,
`line_entry.wgsl`, `errorbar_entry.wgsl`, `bar_entry.wgsl` with
`category_bars_entry.wgsl`, `box_plot_entry.wgsl`, `range_bars_entry.wgsl`
and `violin_entry.wgsl`; the line module's parallel coordinates and the bar
module's range links and value labels are left out too), then
`column_lanes.wgsl` (§5.29), this fragment, `marker_emit.wgsl` (the marker
outline table and record, which the marker emit and the box plot's means,
outliers and raw points share) and the emit. So an emit entry
places and styles every mark by calling the functions its draw calls
(`data_to_ndc`, `sample_valid`, `step_piece`, `clip_solid_segment`,
`area_corner_ndc`, `errorbar_corner_ndc`, `bar_quad`, `bar_envelope_quad`,
`bar_selection_quad`, `category_bar`, `range_bar`, `range_fill`,
`range_body_progress`, `box_stats`, `box_layout`, `box_body`, `violin_segment`, `box_raw_point`,
the style resolvers), and nothing in it restates a
placement; a draw module and its emit module share every non-entry
function, so a change to one is a change to the other. The bar emit binds
a group 3 of its own (`bar_emit.wgsl`'s header): the envelope's bindings 0
to 3 with the output at 3, the parameters at 4, the category group's 8 to
10 and, at 12, a picked bar's highlight style: a category or range bar
highlight binds the bar's body style as group 1, so it resolves the colours
the body shows, and reads the ring from binding 12.

A highlighted row set (#651, §5.39) is written as its picked rows are, by
the same entries, one instance per row of the set. The marker emit's rings
and the histogram bin outlines take the parameter flag `EMIT_ROWS`: lane
base 7 is the row set's `u32` column and lane base 6 the rows the draw has,
so instance `i` writes row `rows[i]` (`emit_row`) and a row past the draw's
writes nothing (`emit_row_drawn`), as `highlight_rows.wgsl` draws them; the
layer binds the ring's or outline's style as a plain style group in place
of the highlight layout. The category, range bar, box and violin highlight
emits read the rows from their ring's style at binding 12
(`SELECTION_ROWS_SHAPE`, `emit_ring_row`, `emit_ring_rows_hold`), as their
draws read their own style (`selection_rows.wgsl`), and the heat map cell
emit reads them from the selection it binds (`DATA_SELECTION_KIND_CELL_ROWS`,
the cell `rows[i]` as `y · x_cells + x`), as `vs_field_selection` does.
Nothing per row is copied: the rows are the host's row set, read in place.

The fragment holds what every emit shares: group 3 bindings 2 to 5 (the
pool, the output chunk, the parameters and a dashed line's arc pairs; 0 and
1 are the draw module's own value map where it has one), the parameter
block (eight lane bases, the flags, the first instance, the instance count
and the records per instance), and the record writers. The output is
`array<vec4<u32>>`: floats are stored by their bits, so no constant is a
NaN pattern, which Tint refuses. A chunk is a 256-vec4 header and three
vec4s per record: one thread per record, the record index being the
instance's offset in the dispatch times the records per instance plus the
piece. The records:

- a marker: its centre, radius, outline slot word, colour and arm (the
  header holds the outlines);
- a stroked rectangle (a line piece, past its own ends by the half width
  as the draw's square cap is, or a stem): its two ends, the dash position
  at the first and a drawn flag; the header holds the colour, the half width
  and the dash pattern;
- a quad (a fill piece, one of an error bar's six quads, one of a
  histogram bin's five, an envelope column or one of a picked bin's four
  outline quads, a range bar's whisker or connector): its corners in the
  draw's strip order and its colour; a zero alpha draws nothing;
- a rounded body (a category or range bar, two records): its rect and
  corner radii in chart-area render pixels and its premultiplied fill, then
  its outline colour, the outline width, a drawn flag, the pixel-to-NDC
  scale and a range bar's progress fade (the split, its side and the
  remaining opacity) with the direction; the writer shades it as
  `fs_category_bars` shades a flat body: the fill opaque, the outline band
  mixed over it by the outline's alpha, the part past the split at the
  remaining opacity;
- a picked bar's highlight (three records): the body's two with the
  selection's ring colour and width and the emphasis brightness, then the
  body's fill, outline colour and outline width, so the writer adds the
  emphasis by writing the body's colours brightened (past a progress split
  it writes white at the emphasis as its opacity);
- a range bar: four records, its whisker quad, its body's two and its
  connector quad;
- a box plot: its four stroke quads (whiskers and caps), its body's two
  records and a notch record (the notch depth and half width, and whether
  the fill keeps its alpha, as a box body does), its median quad, then its
  mean and each outlier as marker records; a picked box is a highlight's
  three records and the notch record, so its ring follows the notch;
- a violin segment (two records): its two ends `(along, half width)` in
  render pixels, the member's middle and side, the outline width, whether
  the curve goes on past each end, and its fill and outline colours; the
  writer joins a curve's segments into one fill path (their trapezoids
  tile, as the shader's segments own their pixels) and strokes every edge
  round at twice the outline's half width, which covers the points within
  it of the nearest edge as `violin_coverage`'s distance does, and a
  one-sided half's straight side butt;
- a raw point: a marker record at its visual radius, with the selection
  ring's width for a picked one, which the writer strokes round and clips
  to the outside of the marker, as `fs_box_point_selection` covers it.

A picked bar's emphasis adds to every colour under its inside, so the
export writes the highlight in three parts: its region (a clip to the
inside, and the emphasis), the piece's body layers and the highlights
written before it again inside that clip with each colour brightened by
the emphasis (`min(c + e, 1)`, alpha kept, which equals the draw's sum
under alpha blending), and last its ring, which closes the region. Where
regions overlap, as a picked violin's and its box's do, the draw adds both
emphases; the writer writes a region's layers once for each subset of the
earlier regions it meets, clipped to those too and brightened by their sum
(a highlight written again is brightened only by the regions after it), so
every point ends as bright as the draw makes it.

The field emit (`field_emit.wgsl`, #792) is the field module without its
entry fragment (`field_entry.wgsl`: the draw's, pick's, selection's and
streaming entries), then this fragment and the emit. Its layout is the
field draw's groups 0 to 2 (the field's own group 2 at 2) and a group 3
of the shared bindings with, at 12, a picked cell's `DataSelection`, the
uniform the cell outline's draw binds (the draw's binding is visible to
the vertex and fragment stages only, so the export writes it again into
a uniform of its own). `vector_emit_field_cells` writes one record per
cell of a rectangular lattice: its rect in NDC from `boundary_t`, its
colour from `field_continuous_color(field_fill_value(..))` (a NaN or
unplaced cell has a zero alpha) and its column and row with the lattice
size, from which the writer merges each row's runs of one colour into a
rectangle. `vector_emit_field_selection` writes the picked cell's outline
as four quads inside its rect, `width` pixels wide, as
`selected_cell_coverage` draws it. A banded fill is refused: `band_t`
reads the contour lookup metadata at group 2 binding 6, which the field
layout leaves to the fragment stage, since a compute stage there would
pass WebGPU's eight storage buffers per stage. Interpolated shading, a
hexagonal lattice, contour lines and polar coordinates are refused too.

A flat bar is written as its fill. A bar, range bar or box body in Matte,
Ceramic or Enamel is written as the material's mean lit colour
(`bar_emit_lit`: `material_light` of the base times
`material_texture_mean`, at the constant normal, view and light
`bar_surface` gives a flat body), since on a flat body their lighting is one
colour and their texture varies it by about 1 % at the default strength.
The other materials (Paper, Wood, BrushedMetal, SatinMetal, Hatch) show
their texture on a flat body and are refused
(`FiggyError::VectorDataUnsupported`): per-pixel shading the file cannot
hold. Violin bodies have no material.

The export (`renderer/vector_marks.rs`) dispatches each layer in the order
the data slot draws it and binds the draw's own bind groups; the writer
(`vector_export/marks.rs`) only maps the records to the file.

### 5.31 Genomic coordinate axes (`common/genomic.wgsl`, #645)

A genomic axis (`AxisOptions::genomic`) places a row at its segment's start
plus its position: `G = start[segment] + position`. The series gives the
segment per row in a segment column (`x_segment_column`,
`y_segment_column`) and the position in its x or y column. The renderer
keeps the starts in one GPU table per panel and adds them in the shader;
nothing per row is computed on the CPU or stored (rules 1 and 2), and an
order, hide, gap or length edit rewrites the table only.

**The table.** `array<vec2<f32>>`, written by `data_render::genomic::
write_starts` from `GenomicAxis::starts` into mapped memory:

| Pair | Contents |
|---|---|
| 0 | x segment count (u32 bits), 1.0 |
| 1 | y segment count (u32 bits), NaN |
| 2 | x and y kept record counts (u32 bits), #670 |
| 3 .. 3 + x count | the x axis' starts as `(hi, lo)`, by table index |
| 3 + x count .. | the y axis' starts, by table index |
| after both | the x axis' kept records, then the y axis', 4 pairs each |

A hidden segment's start is NaN, so its rows are invalid samples. An axis
with a count of 0 is not genomic. On a stacked axis (`GenomicAxis::rows`,
#668) a segment's start is its place in its own row; nothing else
changes on the GPU.

**Compression (#670).** A compressed axis (`GenomicAxis::compress`)
writes kept records after the starts, sorted by segment and start:
`(segment bits, scale)`, the kept interval's start and end, and where its
end is drawn from its segment's start, each a `(hi, lo)` pair (32 B a
record). A position is placed from the record's end, `v - end` exactly in
the kept interval and scaled past it, so the inlined body costs two pair
additions. Each compressed segment leads with a zero-length record at 0
for the span before its first kept interval; `scale` is the squeezed
span after a record (drawn width over length, `f32`, appearance only).
`genomic_compress` finds the last record of the row's segment at or
before its position by binary search (log2 of the record count per call,
no bound) and places the position at full scale inside the kept interval
or by `scale` past it; a segment with no record, and every axis with no
records (`n` 0, read from the header, uniform across a draw), skip it.
The search is reached only with the override constant
`GENOMIC_COMPRESSED` on: a chart with a compressed axis creates its
genomic pipelines with it (`GENOMIC_COMPRESSED_CONSTANTS`, the
`*Compressed` pipeline kinds), every other chart without, so their
pipelines compile none of it (compiled in, it slowed every genomic draw
on lavapipe by about a tenth).
The same placement serves every genomic module, so lines, fills, markers,
range bars, ribbons, picks and the dash arc scan follow the compression.
CPU twins: `GenomicAxis::compress_position` and `expand_position`.

**Filled rows (#668).** A stacked axis with `GenomicRowScale::Fill`
(which takes no compression) writes the same records instead: per
segment of a stretched row, by segment index, one zero-length record at
0 whose `scale` is the row's stretch, so every position of the segment is
placed past it at that scale. It goes through the compressed pipeline
kinds (`genomic_compressed` is true for it): no code of its own.
The NaN and the 1.0 live in the table
because a browser refuses a NaN constant in WGSL and because the 1.0 must
not be known to the compiler (below).

**The readers.** `genomic_segment(seg)` turns a segment column's pair into
its index (`u32(hi) + i32(lo)`, the form a `[u32]` `ColumnSource` writes),
or `0xffffffff` for a value that is not a non-negative integer.
`genomic_axis_value(axis, seg, v)` returns `v` on an axis that is not
genomic, NaN past the table, and otherwise `genomic_pair_add(start, v,
one)`: the two-sum of the `hi` parts, with its error added to the `lo`
parts, so the sum is the pair of `start + position` to the bit. The
ordinary axis path (`data_to_ndc`, `sample_valid`, polar included) then
reads the pair as it reads any column's.

**The two-sum must not be folded or reordered.** Shader compilers may
treat float addition as associative: Mesa's NIR folds `(a + b) - a` to
`b` in an inexact expression, which makes the error term zero (lavapipe
lost about 40 bp at 3.1 Gbp), and Metal's fast math and HLSL without
`precise` (DXC on WARP) may regroup the sums, which rounds the error term
away as well (both failed `one_base_pair_resolves_near_three_billion` on
the CI runners). So every step of `genomic_pair_add` is an `fma` with
`one`, the table's run-time 1.0: the pattern of §4, which keeps a pair
addition against reassociation, with a factor no compiler can fold.
`fma(one, x, y)` is `x + y` rounded once.

**Bindings.** A genomic draw pipeline's group 0 is the transform (binding
0) and the table (binding 1, `genomic_draw_binding.wgsl`); its segment
columns are vertex slots after the plain or mapped ones (3/4 plain, 6/7
mapped). The genomic nearest-datum pick (`nearest_project_genomic.wgsl`)
binds the table at group 2 binding 5 and the segment columns' bases and
lengths at binding 6, in place of the arc group (a compute stage holds at
most 8 storage buffers). The genomic scatter module is the scatter module's
functions without `scatter_entry.wgsl`, plus its own entries; it and the
pick kernel are compiled when a genomic chart is first drawn or picked.

**Lines and fills.** A line or area fill is drawn on one genomic axis
(validation refuses a line on two: the stroke has free vertex slots for
one segment column). The genomic line module is the line module's
functions without `line_entry.wgsl` and the parallel coordinates, plus
`line_genomic_entry.wgsl`: `vs_line_genomic_x`/`_y` read the segment
column at slots 6/7 (row and row + 1, as a ternary stroke reads its third
column), place both ends with `genomic_axis_value` and call the plain
`line_vertex`; `vs_area_genomic_x`/`_y` do the same for `area_vertex`
(a fill to another series keeps its base unplaced on x and placed on y,
where the base is a value of the genomic axis). Each entry runs the plain
fragment function (`line_fragment`, `area_fragment`).

**Dashes.** A dashed genomic line's arc scan sets `ARC_FLAG_GENOMIC` (2)
in `ArcParams.flags`, its segment column's lane base in `c_base` and the
axis in `genomic_axis`; its first pass is `seg_init_genomic`
(`line_arc_genomic.wgsl`, in the line arc module with the binding
fragment), which places both ends of each segment before it measures
(`path_px`), with the panel's genomic group 0 bound in place of the
transform. The arc result is keyed by the start table's issued stamp, so
an edit of the table rebuilds it.

**Range bars.** Range bars run along a genomic value axis (validation
refuses a genomic position axis and value labels). The genomic range bar
module is the range bar fragment and what it reads, with
`range_place_genomic.wgsl` (§5.18) and the binding fragment; its entries
are `range_bars_entry.wgsl`'s draw, selection and pick. The typed pick
binds the pick's transform with the start table as group 0
(`DataPickKernel::RangeBarGenomic`) and rebinds the plain transform before
the shared reduction.

### 5.32 Tile matrices (`tile_matrix/`, #648)

A tile matrix series draws one instance per entry, and first one per
background cell when it has a background. Its module (`tile_matrix`, the
fragments `tile_input.wgsl` and `tile_entry.wgsl` after the shared ones) is
compiled lazily, the first time a tile matrix is drawn or picked, over the
category bar pipeline layout: group 2 is the bar style map, group 3 the
column pool, the `CategoryBarParams` (§5.13) and the lane table. No binding
is added.

**The lane table.** `TILE_HEADER` words, written by
`renderer/series.rs::tile_matrix_data`:

| Word | Contents |
|---|---|
| `TILE_LANE_X`, `_Y` | the index columns' pool lanes (`TILE_ABSENT` in the dense layout) |
| `TILE_LANE_GLYPH`, `_COLOR`, `_SIZE` | the glyph, colour and size columns' lanes, or `TILE_ABSENT` |
| `TILE_LANE_GLYPHS`, `_STOPS` | the glyph count, then the colour bar's stop count |
| `TILE_LANE_FLAGS` | `TILE_FLAG_COLOR`, `_LOG_Z`, `_SIZE`, `_SIZE_AREA`, `_DENSE` |
| `TILE_LANE_DENSE` | the dense layout's column count |
| `TILE_LANE_BACKGROUND` | the background cell count (instances before the entries) |
| `TILE_LANE_X_CATEGORIES`, `_Y_CATEGORIES` | each axis' category count, or `TILE_ABSENT` on a numeric axis |
| `TILE_LANE_X_ORDER`, `_Y_ORDER` | the pool lane base of each axis' shared inverse order table (#647), or `TILE_ABSENT` |
| `TILE_LANE_GAP` .. `TILE_LANE_BACKGROUND_COLOR` | the gap, the colour bar's range, the size map's domain and fractions, the NaN and background colours, as `f32` bits |
| `TILE_LANE_X_CELLS`, `_Y_CELLS` | the background grid's columns and rows |
| `TILE_LANE_LETTER_MIN` | the shortest letter box that draws its letter, device px, as `f32` bits (#672) |

After the header, each letter glyph's outline (#672), in glyph order: its
segments, four `f32` words `(x0, y0, x1, y1)` each, in the letter's ink box
mapped to `0..1` with y up. `text_render::letter_outline` flattens the
bundled bold face's outline (8 steps per quadratic or cubic curve,
unhinted, at 1000 px per em) on every write; nothing is kept on the CPU.

Entry `c` of an order table is the slot category `c` is drawn in: the
inverse of `AxisOptions::category_order`, a `u32` index column (one word
per category, read as `bitcast<u32>(pool[base + c])`) that the column pool
keeps once per order allocation (#647, `column_pool/transactions/
order_tables.rs`), keyed by the `Arc`'s address and pinned by a `Weak`.
Every tile matrix, category bar series and docked track drawn on that order
reads the same table, so ten tracks beside a heatmap keep one. The renderer
makes it resident before a prepare, pick or export reads it
(`Renderer::ensure_category_orders`) and frees it once no configuration
holds the order. An order edit is a new `Arc`: one table is uploaded and no
column (`ssot_category_order_edits_*`).

**The glyph table.** Slots `0..glyphs` of the bar style map's slot buffer
(80 B `BarStyleSlotGpu`, read as `TileGlyphSlot`): the premultiplied fill,
the outline colour, `params` (outline width in logical px, marker shape id
or a letter's first outline word, a letter's segment count,
`TILE_KIND_RECT`, `TILE_KIND_MARKER` or `TILE_KIND_LETTER`), the bounds
fractions and, for a letter, its ink aspect (width / height) in `finish.x`.
The next `stops` slots hold the colour bar's ramp stops, straight RGBA in
`fill`, read by `ramp_t` as a heatmap's are.

**An entry.** `tile_index` turns an index column's pair into its exact
`u32`, or `TILE_ABSENT` for a NaN or a value that is not a non-negative
integer (a `[u32]` column is exact for every index; an `f32` one up to
2^24). The dense layout places entry `i` at row `i / n`, column `i % n`.
`tile_slot` maps a category to its slot through the order table, and an
index past the categories to `TILE_ABSENT`, which draws and picks nothing.
`tile_box` takes the cell's corners through `data_to_ndc` at `slot ± 0.5`,
insets them by half the gap on each side, and applies the glyph's bounds
fractions (y measured towards the higher data value). A size map scales the
box about its centre by `size_map_radius` (§5.4), so an area scale is the
scatter's. A rectangle is the box, filled; a marker is `shape_distance`
inscribed in the box's smaller half side. A letter is as tall as the box
and centred, as wide as its aspect makes it unless that is wider than the
box, which narrows it; a box shorter than `TILE_LANE_LETTER_MIN` draws
nothing (the pick still finds the entry). `tile_letter_cover` sums
`edge_cover` (§5.34) over its segments mapped into that rectangle, the
non-zero rule, so the letter is antialiased exactly at every scale. The colour map replaces the
glyph's fill with the colour bar's colour for the entry's value, and its
`nan_color` for a NaN.

**Seams.** A plain rectangle's quad has no margin and no antialiasing, so
neighbouring tiles share their edges without a gap or an overlap; an
outline or a marker adds half the outline and one pixel of margin.

**Selection.** The highlight is a ring just outside the picked entry's box
in the selection colour and outline width (`vs/fs_tile_matrix_selection`).
The pick kernel (`pick_tile_matrix`, `pick_reduce_tile_matrix`) measures
the distance from the cursor to every entry's box, takes the nearest within
reach and, at equal distance, the later entry, the one drawn on top. It
reports `PickedData::Point` with the entry's index.

### 5.33 Tree layout record (`data_render/tree_columnar.wgsl`, #646)

A tree column (`Renderer::upsert_tree`) holds one row per node, in
pre-order, each its parent's row or `TREE_ROOT`. Its one member is the
layout record, written once at upload by `column_pool/tree_layout.rs`
while it reads the host's parent source in row order with a stack sized
by the tree's depth: nothing per node stays on the CPU (rule 2's
exception for this record, approved on #646). Four `(hi, lo)` pairs per
node:

| Pair | First word | Second word |
|---|---|---|
| 0 | parent row (`TREE_ROOT` for a root) | edge count from its root |
| 1 | last row of its subtree | leaves before it in pre-order |
| 2 | `y` hi (f32 bits) | `y` lo (f32 bits) |
| 3 | deepest edge count in its clade | 0 |

`y` is in leaf slots: the `r`-th leaf in row order at `r`, an internal
node at the midpoint of its first and last child. Pairs 0, 1 and 3 are
integers (`u32` bits); pair 2 is a value pair as every column writes one.
A subtree is the row range `v ..= end[v]`, and its last row is a leaf.

**The readers.** `tree_node(v)` reads the four pairs through the lane
helpers (`column_header_word`, `column_value_word`), so a record stored
in one lane or two reads alike. `tree_distance(v)` reads the series'
distance column (distance from the root or merge height, host data, rule
1) at row `v`; `tree_depth(v, node)` is that distance or the edge count from
pair 0, by `TreeParams.flags & TREE_DISTANCE`. `tree_point(depth, y)` places
`(depth, y)` or `(y, depth)` by `TREE_DEPTH_ON_Y`.

**Collapse.** The collapsed rows (strictly ascending, SSOT configuration
copied once into a storage buffer) hide every row inside a collapsed
node's range. `tree_hidden(v)` binary-searches the last entry before `v`
and walks back while an entry's range could still hold `v`: at most the
entries before `v`, measured and never capped (rule 10). A collapsed
node draws a wedge over its leaf span out to its clade's deepest depth;
on a distance tree that depth is the largest distance in its row range,
read on every draw.

**Colours by node (#664).** With `TREE_NODE_COLORS` the table after the
collapsed rows in the same storage buffer holds four premultiplied colour
words per entry (`TreeParams.colors` entries, SSOT configuration copied
once). `tree_node_color(v, fallback)` reads row `v` of the host's code
column (`color_base`, `color_rows`) through the lane helpers and returns
the entry it names, or `fallback` for a row past the column or a code that
is not a whole number inside the table. An edge instance takes its node's
colour in its own entry, `vs_tree_colored` (pipeline `TreeColored`, used
only by a series with node colours; inlined into `vs_tree` the lookup
slowed every uncoloured frame on lavapipe), while `vs_tree` and
`vs_tree_selected` keep the series' and the selection's colour; a marker its
node's with `TREE_DOTS_BY_NODE`, and a wedge its collapsed node's times
`wedge_color` with `TREE_WEDGE_BY_NODE`. The colour is a flat varying, so
the fragment stages read no table.

**Tip leaders (#664).** With `TREE_LEADERS` the edge entries skip piece
2 (each leaf's extension to `tip_depth`; `tree_edge_piece`'s `skip`
argument), and `vs_tree_leader` (pipeline `TreeLeader`, used only by a
series with leaders), one instance per node, draws it in the leader's
style (group 1) before the edges. The piece starts at the tip with no arc
prefix, so a dashed leader's phase is zero there. The pick measures piece
2 whenever `TREE_ALIGN_TIPS` or `TREE_LEADERS` is set, so a click on a
leader picks its leaf. The selection pass keeps the subtree's own edges.

**The pick.** `pick_tree` / `pick_reduce_tree` are the two-pass
workgroup reduction of the parallel row pick (§5.23): a candidate is a
point candidate (kind 0, `index0` the row) at the distance to the
nearest edge piece (polar arc pieces as chords) or marker. Each
workgroup zeroes its own `tree_pick_shared` (`figgy_zero_workgroup`).

### 5.34 Exact area coverage (`common/area_coverage.wgsl`)

`edge_cover(e, px)` returns the signed area that the straight edge
`e = (x0, y0, x1, y1)` covers of the pixel square `[px, px + 1]²`: its part
inside the pixel's row times the fraction of the row to its right, with
`ramp_integral` integrating `clamp(u, 0, 1)` exactly. Summed over every
edge of a closed path, it is the path's winding number integrated over the
pixel: an exact antialiased coverage, the same at every export scale and
sample count. The y axis may point either way; that flips every edge's
sign together, so a caller takes the absolute value (non-zero) or folds
the sum (even-odd, §5.35).

The annotation marks (#603) sum a coverage tile's clipped edges; the
polygon series (#650) sums every edge of its polygon; a tile matrix letter
(#672, §5.32) and a letter bar (#671, §5.13) every segment of their
outline. The fragment moved
here from `annotation_marks.wgsl` unchanged, so the annotation layer draws
the same pixels.

### 5.35 Polygon series (group 2, bindings 0 to 5, #650)

`polygon.wgsl` draws `DataRenderType::Polygons`. Polygon `p` is group `p`
of a ragged column (§5.14): its values are the vertices' x, its offsets
`u32` index lanes. The y column holds every vertex's y, index-aligned with
the values. A vertex that `sample_valid` refuses (NaN, or outside a log or
probability axis' domain) ends a ring; each ring closes from its last
vertex to its first.

| Binding | Contents |
|---|---|
| 0 | the column pool (`array<f32>`) |
| 1 | `PolygonParams` (80 B, `polygon.rs::PolygonParamsGpu`) |
| 2 | the colour map's params (`PointValueMapParamsGpu` layout) |
| 3 | the colour stops: the colourbar's ramp (value colouring) or the category colours (category colouring), straight RGBA |
| 4 | the edge index, read (`array<PolygonIndexEntry>`, 32 B per entry, `polygon.rs::PolygonIndexEntryGpu`) |
| 5 | the edge index, written: the index build's own group (pool, params, index) |

**Edge index.** Every draw and every pick of a series that has a polygon
of more than 33 vertices first records the index build over the
transform it draws or picks with: three dispatches of one entry,
`polygon_index_build`, whose depth names the level (`num_workgroups.z` is
the level plus one, only the last layer works): the chunks (one invocation
per 32 vertices), then the blocks (per 1,024) and the spans (per 32,768),
each folding the level below. An entry holds
the pixel box of its run's placed vertices and of the vertex after it, one
past its last vertex that cannot be placed, its first ring end (when no
vertex before it in the run ends a ring) and its placed count. The index
is created per draw and dropped after; nothing is kept on the CPU. Its
size is about one byte per vertex (`polygon_index_bytes`). A series whose
polygons all have at most 33 vertices binds a one-entry buffer, records no
build, and draws and picks with the plain entries (`vs_polygon`,
`fs_polygon`, `vs_polygon_selection`, `fs_polygon_selection`,
`pick_polygon`), which walk every edge and never reach the index code, so
their pipelines compile as small as before the index. A series with a
longer polygon uses the `_indexed` entries and compiles the index build.

**Draw.** One instance per polygon, six vertices: `polygon_quad` walks the
polygon in the draw's pixel frame (`data_to_px`) for its box, taking a
run wholly inside the polygon from its index entry, and grows it by the
outline half width plus one pixel; fewer than three placed vertices hide
the instance. The fragment's `polygon_shade` walks the edges in vertex
order and returns the summed `edge_cover` (the winding integral), the
distance to the nearest edge when it is within the caller's reach, and the
placed count. A polygon that holds no whole run (32 vertices from the
first multiple of 32 at or after its start, with a vertex after it) walks
every edge (`polygon_shade_all`, and the plain box walk in
`polygon_quad`), and never reads the index. Otherwise it skips a run
wholly inside the polygon (the vertex after it too) whose box misses the
rows the pixel needs (its row, or the reach, plus one pixel) or lies wholly
right of the columns it needs (likewise); it adds the run's one closing
edge whose ring started before the run itself, and carries the ring start
past the run. A skipped edge adds an exact zero to the area and lies
beyond the reach. An edge wholly left of the pixel covers the whole width
of the part of the row it crosses: the walk counts that part in 2^-24 of a
row as an integer (`polygon_left_cross`) and the other edges' areas as
floats (`polygon_cover`, which is `edge_cover`). So a run of one ring that
goes on past it, wholly left of the columns the pixel needs but meeting
its rows, adds its crossing from its first vertex and the vertex after it
alone: the integer parts telescope. Such a run whose box is at most
1/16 pixel on each side (`POLYGON_CHORD`) is taken as that one edge too,
wherever it lies: the area between the run and its chord lies inside the
box, under 1/256 of a pixel, and the distance moves by less than the box.
Otherwise the result is the full walk's, bit for bit. A pixel's cost
follows the runs that pass near it, at most one step per sixteenth of a
pixel of outline, not the edges in its row (a circle a few pixels across
of a million vertices walked tens of thousands of edges per pixel, which
Metal stopped as a hung GPU and returned an empty frame). `polygon_even_odd`
folds the winding `w` as `f = |w| mod 2`, coverage `1 - |1 - f|`, so
a ring inside another is a hole, whatever the orientation. The outline is
a stroke of half width `look.y` centred on every edge (round joins, from
the distance), drawn over the fill in the same fragment. Instances draw in
polygon order (painter's order); nothing is stored.

**Colour.** `color.y` selects single (the series colour), value (row `p`
of the value column through `ramp_t`/`ramp_segment`/`ramp_blend`, NaN to
`nan_color`) or category (row `p` rounded; an index without a stop, or
NaN, takes the series colour). Rows past `color.w` take the fallback.

**Selection.** `vs_polygon_selection`/`fs_polygon_selection` draw the
picked polygon's instance with the data selection uniform (group 1
binding 4): a stroke of the outline half width plus half the highlight
width, in the highlight colour.

**Pick.** `pick_polygon` runs one invocation per polygon over 64-lane
workgroups (`figgy_zero_workgroup`, §workgroup init): the cursor (the
query's NDC over `pixel_to_ndc`) is shaded as the fragment shades its
pixel. A visible fill answers distance 0 where its even-odd coverage is
above one half; an edge answers within the query's pick distance of the
drawn outline (or of the fill's boundary), with the distance past it. The
nearest wins, a tie goes to the higher polygon; `pick_reduce_polygon`
folds the partials. The single-workgroup oracle in `gpu_data_pick.rs`
pins the parallel kernel.

**Cost.** A fragment tests the span entries of its polygon and walks the
edges of the runs near its row, so a draw costs the sum over visible
polygons of their box pixels times the edges within a few pixel rows of
each pixel (plus one test per span). The index build costs one vertex
read per vertex. Both grow with the data and are the host's to budget
(rule 10); the renderer caps nothing.

### 5.36 Fish bands (`fish.wgsl`, #674)

A fish series draws from a module of its own over §5.35's group 2 and
layouts: the polygon module's params, colour and selection width are the
shared fragment `common/polygon_params.wgsl`, and the pick's bindings,
workgroup fold and second pass `common/polygon_pick.wgsl`, which both
modules splice. A chart that draws polygons compiles none of the fish
code. The passes are `PolygonPass::FishFill` (`vs_fish`/`fs_fish`) and
`PolygonPass::FishSelection`, the pick kernels `pick_fish` and
`pick_reduce_fish`. Under the fish module `bases` is `[record lane base,
time column lane base, times T, bands = clones × (T − 1)]`, `color.z` the
clone count and `look.w` the layout (`FISH_LAYOUT_CENTERED` 0,
`FISH_LAYOUT_STACKED` 1); colour, selection and the pick keep §5.35's
contracts, with the clone as the polygon.

**Layout record.** Written once by `upsert_fish`
(`column_pool/fish_layout.rs`), one member of `u32`/`f32` pairs: a block
of `2 + 2T` pairs per clone and one for the virtual root after them.
Pair 0 holds the parent row (`clones` for a root, `u32::MAX` for the
virtual root) and the depth, pair 1 the index among the siblings and the
child count, both as `u32` bits. Then per time `t` the fraction as the
host gave it, split `(hi, lo)`, and `(earlier siblings' sum, children's
sum)` in `f32`. The virtual root's fraction is the extent, the largest
total of the roots.

**Draw.** Instance `p` is clone `p / (T − 1)` between times `p mod (T − 1)`
and the next. `fish_lower` walks the root path (O(depth)) adding each
clone's earlier siblings' sum and, centred, its parent's free room shared
in equal gaps. `fish_segment` places the band's two edges at both times
and at the times on either side (one call site in a loop of four, so the
walk is compiled once), and gives each edge the Fritsch–Butland
slope (the harmonic mean of the secants on either side when they agree in
sign, flat at a turn and at the first and last time). The fragment's
`fish_shade` follows each edge's cubic Hermite curve, so it passes through
every sample and never leaves the range of the two levels around a
segment, and returns the coverage from the vertical distances over the
slopes. A band with no fraction at either time hides its instance.

**Cost.** A vertex walks its clone's depth four times; a fragment shades
two cubics. Nothing is stored per draw and no count is capped (rule 10).

## Checklist

When shared shader code changes:

- [ ] The fragment under `data_render/common/` is edited, not a module file.
- [ ] A changed layout is changed the same way in its Rust struct
      (`mirrored_struct_layouts_match_their_rust_twins`).
- [ ] A changed flag or constant that Rust also defines has the same value
      on both sides (`wgsl_constants_equal_their_rust_constants`).
- [ ] The CPU twins the behaviour tests compare follow the change.
- [ ] A new flag that chooses between two values is in the §3.1 table and
      chooses through a guarded `mix` only
      (`flag_choices_never_blend_by_arithmetic`).
- [ ] `cargo test -p figgy-renderer --test shader_consistency` passes.
- [ ] `cargo test -p figgy-renderer` passes (the shader compile test in
      `src/shader_compile_tests.rs` needs a GPU adapter).

### 5.36 Ribbons and arcs (`common/ribbon.wgsl`, #649)

A ribbon series (`DataRenderType::Ribbon`) draws one link per row: a band
between a source and a target interval, or a stroke between their
midpoints (or starts). The fragment's header comment is the geometry; this
section is the contract around it.

**Bindings.** None of its own. The module includes `category_bars.wgsl` and
draws through the category bar data layout (group 3): the pool at binding
8, `CategoryBarParamsGpu` at binding 9 (a ribbon reads `count`, its links,
and `scale`) and the series' lane table at binding 10. The draw layout is
`PreciseLayouts::ribbon()`: transform, style, style map (an empty one) and
group 3. The genomic variant (`ribbon_genomic`) swaps group 0 for the
panel's genomic transform (transform and start table, §5.31).

**The lane table.** `RIBBON_LANES` (38) `u32` words, then the colour map's
stops as straight RGBA `f32` bits, written by `renderer/series.rs::
ribbon_data` into mapped memory:

| Words | Contents |
|---|---|
| 0 .. 4 | source: start, end, segment and lane column lane bases |
| 4 .. 8 | target: the same |
| 8, 9 | colour map and size map column lane bases |
| 10 | flags (`RIBBON_FLAG_*`) |
| 11 | pieces per curve `K` |
| 12 | curvature (`f32`) |
| 13 .. 17 | the fixed lanes as `(hi, lo)` pairs, source then target |
| 17, 18 | stroke width and outline width, render pixels |
| 19 .. 23 | outline colour, premultiplied |
| 23 .. 27 | colourbar `z_min`, `z_max` as pairs |
| 27 .. 31 | NaN colour, premultiplied |
| 31 .. 35 | size domain min and max as pairs |
| 35, 36 | size range in render pixels |
| 37 | stop count |

An absent column is `RIBBON_LANE_ABSENT`. Every lane base is a column's
own (`ColumnHandle::lane_base`): a link reads each column at its row, so
nothing per link exists outside the pool (rule 2).

**Tessellation.** `K` is `ribbon_pieces` of the plot's render size: one
piece per 16 px of its diagonal, 32 to 256, a multiple of four (a display
parameter, rule 1, never a data count). A link is one instance of
`6 * (K + caps)` vertices, where a polar band adds two caps of `K / 4`
quads that follow the circle along each end's interval. A band vertex
carries its signed distances to the two edges (`RIBBON_INNER_EDGE` on
inner seams) and the fragment's coverage is `max(a + b - 1, 0)` of the two
distances clamped to `0..1`; a stroke carries its
distance across and its arc length (Simpson over 8 intervals), which the
dash pattern reads.

**Placement.** `ribbon_place(v, end, row)` places an end's value through
its axis: `ribbon_place.wgsl` passes it through, `ribbon_place_genomic.wgsl`
adds the start of the end's segment (`genomic_axis_value`). The placed pair
goes through `data_to_ndc` once (`ribbon_px`), so log, reversed, polar and
genomic axes need no ribbon code of their own.

**Pick.** `pick_ribbon` (one invocation per link, `ReduceCategory`
reduction from the bar module) rebuilds the link with `ribbon_link` and
the same `K` as the draw, and reports `DATA_PICK_KIND_HISTOGRAM_BIN` with
the row as `index0` and `primitive_order`: a band hits when the pointer is
inside its outline polygon (even-odd over `2K + 2` points and the caps) or
within the tolerance of it, a stroke within half its width plus the
tolerance. The topmost (last) link wins. The genomic kernel
(`DataPickKernel::RibbonGenomic`) binds the pick transform with the start
table as group 0 and rebinds the plain transform before the reduction.

**Highlight.** `vs_ribbon_selection`/`fs_ribbon_selection` draw the picked
link's band ring (`DataSelectionsConfig::outline_width_px` wide, outside its
edges) or its widened stroke in the highlight colour, as one instance.

**Flows (#678 Sankey, #677 chord).** A flow series (`RibbonSeries::flow`)
draws through the third ribbon module, `ribbon_flow`, which splices
`ribbon_place_flow.wgsl` in place of the plain placement; the plain and
genomic placements answer its hooks (`ribbon_ends_from_flow`,
`ribbon_flow_nodes`, `ribbon_flow_end_values`, `ribbon_flow_color`) with
constants, so their modules fold the flow branches away. Code that only
a flow node draws (its box, `ribbon_flow_node_cross`, and its outline
edge, `ribbon_edge_at`) lives in the flow placement too, with a trivial
twin in the others: behind a constant `false` in `ribbon.wgsl` lavapipe
still inlined the polar cap walk it calls and the chord scene's peak
memory rose by a fifth. Its ends come
from its flow column's layout record (`column_pool/flow_layout.rs`, four
pairs per link: the nodes as `u32` bits, the weight, the offset in the
source's outflow and in the target's inflow, written once at upload) and
the node table the CPU writes after the colour stops from the column's
node totals and the node series' layout (`data_render/ribbon.rs::
FlowPlaces`), `RIBBON_FLOW_NODE_WORDS` (18) words per node:

| Words | Contents |
|---|---|
| 0, 1 | the node's start on the along axis, `(hi, lo)` |
| 2, 3 | its size on the along axis |
| 4, 5 | the lane its outgoing links leave from |
| 6, 7 | the lane its incoming links arrive at |
| 8 .. 11 | its box's two lanes |
| 12, 13 | where its inflow starts past its start (a chord's outflow) |
| 14 .. 17 | its colour, premultiplied |

A flow series' ends' entries (words 0 .. 8) hold instead the record's
lane base (0), the node table's first word (1), the node count (2), the
colour source (3: series, source node, target node) and the weight-to-
length factor (4, `f32`: 1 on a Sankey layout, angle units per weight on a
chord, which fills one turn of the angle axis). A links series draws a
band per record row between its two places, stacked down from a Sankey
node's top or from a chord sector's start; a node series
(`RIBBON_FLAG_FLOW_NODES`) draws one box per node between its two box
lanes along its interval, without caps (a polar box follows the circle on
both lanes). Both pick as their rows through `DataPickKernel::RibbonFlow`.
A node series' names are its value labels (§5.17,
`VALUE_LABEL_KIND_FLOW`): `value_label_flow` reads the node table from
the same group 3, through its own copies of the entries it needs
(`VALUE_LABEL_FLOW_*`, asserted equal to the ribbon's in Rust).
### 5.37 Fill patterns (`common/fill_pattern.wgsl`, #790)

`fill_pattern_apply(base, alpha, p, scale, pattern, color)` draws a model
`FillPattern` over a shaded fill (straight colour `base` at `alpha`), after
the material and before the outline mix, and returns the straight colour
and alpha: the ink, at the fill's alpha times its own coverage and alpha,
lies over the fill (#936), so the alpha grows on the lines of a
translucent fill and the result is the SVG and PDF tile over the fill;
an opaque fill mixes the ink in as before. `p` is the fragment in render pixels of the chart
area (so the pattern does not move with the panel's place on the target),
`scale` render pixels per logical pixel. `pattern` is `(kind, spacing,
line width, has colour)`: kind 0 is none, then `FillPatternKind` in
declaration order from 1 (`FILL_PATTERN_*`); spacing and width in logical
pixels, so every export scale shows the 1x spacing. `color` is the
premultiplied pattern colour when `pattern.w` is 1; otherwise the ink is
the fill darkened by 45 %, or lightened toward white when darker than
luminance 0.2, at full alpha (`fill_pattern_auto_ink`). Coverage is analytic with a one-pixel ramp (antialiased, no texture).
Appearance only: no fill coverage, extent or pick reads it.

Carried by a bar style slot and override (`BarStyleSlot.pattern`,
`.pattern_color`, under `BAR_STYLE_MASK_PATTERN`), a category bar series'
params (`CategoryBarParams.pattern`, `.pattern_color`) and a sector's
record (§5.9 `Sector.pattern`, `.pattern_color`). A violin half's slot (§5.19)
uses the bar style lanes; a line's area fill (§2.2) uses the `Style`
lanes `dash[0]` and `shape_id`, pre-scaled, and calls it at scale 1 (#901).

### 5.38 Highlighted rows (`common/highlight_rows.wgsl`, #651)

A series that names a row set (`SeriesConfig::highlight_rows`) draws the
rows of the set as its picked selection draws them: same colour, widths and
shape, under the picked selection. A row set is a pool column of `u32`
lanes (§5.14, §5.29), the host's rows in any order with duplicates allowed;
the renderer stores nothing per row and copies nothing (rules 1, 2 and 10).

Families whose picked entry reads its row's values from vertex slots (the
point ring and the histogram bin outline) cannot jump to a row: a vertex
slot steps by instance. They draw a highlight through their own entries,
one instance per row of the set, reading the row and every column of that
row from the pool by lane base. Group 1 is binding 0 the style
(`style.wgsl`), 1 the pool and 2 `HighlightRows`:

| Field | Contents |
|---|---|
| `bases[0..3]` | lane bases by `HIGHLIGHT_BASE_*`: rows, x, y, the third component (a ternary `c`, a 3D height), style index, colour, size, x segment, y segment; a column the series does not read takes the x base |
| `counts.x` | the rows in the set: the instance count |
| `counts.y` | the rows the series draws; a row at or past it draws nothing |

That layout is the one new bind group layout of #651. Its pipelines
(`HighlightPipeline`, 11) are the ring kinds plain, mapped, ternary,
ternary mapped, 3D, 3D mapped, genomic and genomic mapped, the
histogram's plain and mapped bin outlines, and the monotonic line's
column spans. Each is created by the first
frame that draws it and is never prewarmed, so a chart without a highlight
compiles nothing more. The histogram's two entries are separate functions
(`vs_bar_highlight`, `vs_bar_highlight_mapped`) so the plain one makes no
static use of the style map binding, which its layout does not have.

A monotonic line (#271) keeps only its M4 envelope, so a highlighted
sample has no point of its own: `monotonic_highlight_entry.wgsl` draws it
as the envelope span of the pixel column that holds it, widened by the
stroke and the selection outline on each side. The column is
`floor(a + i × b)`, from the envelope's scalars, and the entry reads the
column's kept values from the envelope's y column (rule M3: no per-sample
data). It reads `HighlightRows` its own way:

| Field | Contents |
|---|---|
| `bases[0]` | the row set's lane base |
| `bases[2]` | the envelope's y lane base |
| `bases[3..5]`, `bases[5..7]` | `a` and `b` as `(hi, lo)` f32 pairs: `a = (start − x₀) / x_per_pixel + margin`, `b = interval / x_per_pixel` |
| `bases[7..9]` | `x₀`, the x of the aligned envelope's left edge, as a pair |
| `bases[9]` | `x_per_pixel` (f32 bits) |
| `bases[10]`, `bases[11]` | the margin and the plot width in columns |
| `counts.x`, `counts.y` | the rows in the set; the samples the envelope covers |

A sample whose column is outside `0..=width` draws nothing.

### 5.39 Selection rows (`common/selection_rows.wgsl`, #651)

Every other family draws a highlight through its existing selection or
picked entry, with no new pipeline or binding: the entry already reads the
pool, so a style flag sends instance `i` to row `rows[i]`. A highlight's
style has `shape_id == SELECTION_ROWS_SHAPE` (`0xfffffffe`, which no marker
shape takes; `style.rs` holds the Rust twin), `cap_half_px` holds (as bits)
the row set's lane base, and `dash_len` the set's length or, where the
entry needs it, the grid's x cell count. The flagged families do not read
those two fields otherwise.

| Family | Entry | Row |
|---|---|---|
| category bars, box plots, range bars, range links, violin raw points (bar module, genomic range bars) | the selection entries, through `category_selection_row` | a category or row index |
| violin outline | `selection_rows_hold`: instances are outline segments, so each scans the set; its cost grows with the segments times the set's length, measured and never capped (rule 10) | a category |
| heatmap, hexbin, polar heatmap, diagonal heatmap, channel image, grid vectors (`field_columnar.wgsl`) | `vs_field_selection`, `DATA_SELECTION_KIND_CELL_ROWS` (7): the cell `y * x_cells + x`, `x_cells` in `dash_len`; the quad is the cell's bounds, or the full quad for a polar or diagonal cell | a cell |
| edges (`vector/edge_entry.wgsl`) | `vs_edge_selected` through `edge_selection_instance`: instance `k` draws piece `k % pieces` of edge `rows[k / pieces]` | an edge |
| triangle mesh (`tri_mesh/mesh_entry.wgsl`) | `vs_tri_selection`, `DATA_SELECTION_KIND_TRIANGLE_ROWS` (8) | a triangle |
| parallel coordinates (`parallel_columnar.wgsl`) | `vs_parallel_selected` reads `parallel_pool[base + segment row]`; the instance count is rows times segments | a row |
| molecule, cartoon (`molecule_entry.wgsl`, `cartoon_entry.wgsl`) | `vs_molecule_live`, `vs_cartoon_live`: quad or piece `q` maps to `rows[q]` | an atom, a residue |
| ribbons (`ribbon_entry.wgsl`, plain and genomic) | `vs_ribbon_selection`, through `category_selection_row` | a link |
| tile matrix (`tile_matrix/tile_entry.wgsl`) | `vs_tile_matrix_selection`, through `tile_selection_row`, which reads `tile_pool` (the tile module binds the pool under its own name) | an entry |
| polygons (`polygon.wgsl`) | `vs_polygon_selection`, `DATA_SELECTION_KIND_POLYGON_ROWS` (9): instance `i` outlines polygon `rows[i]` | a polygon |
| fish (`fish.wgsl`) | `vs_fish_selection` through `fish_selection_band`, `DATA_SELECTION_KIND_POLYGON_ROWS` (9): instance `i` outlines band `i % (times - 1)` of clone `rows[i / (times - 1)]`; the instance count is rows times bands per clone | a clone |
| tree (`tree_columnar.wgsl`) | `vs_tree_selected` in row mode: instance `k` draws piece `k % 3` of node `rows[k / 3]`, the node's own edge, riser and tip extension; a clade's rows draw what picking its root draws | a node |
| 3D surface, mesh surface (`surface_input_grid.wgsl`, `surface_input_mesh.wgsl`) | `surface_selected_vertex` in row mode: grid vertex `k` reads `rows[k / 4]` with `x_cells` in `dash_len`; mesh triangle `k` reads `rows[k]`; `SurfaceOut.picked` (location 4, flat) carries the patch to the fragment | a cell, a triangle |

A row past the series' rows draws nothing. A highlight draws under the
picked selection, so a row both picked and highlighted shows as picked.

### 5.40 Bar error bars (`common/bar_errors.wgsl`, #902)

A category bar or range bar series with `errors` draws an error bar at the
middle of each bar, in the error bar style: the fragment
[`common/bar_errors.wgsl`](common/bar_errors.wgsl), spliced into the bar
module (with `bar_errors_entry.wgsl`) and the bar emit (§5.30) after
`range_place.wgsl`. Its entries use the category bar pipeline layout and
group 3 unchanged, and a series draws them after its bars with the bars'
own bind groups (`vs_category_bar_errors`, `vs_range_bar_errors` and
`fs_bar_errors`, `BAR_ERROR_VERTICES` 18 per bar: the stem and the two
caps). A series without `errors` compiles and binds none of them; its
bars pick through `pick_category_bar_errors` or `pick_range_bar_errors`,
the nearer of the bar's candidate and its error quads, which answer the
bar's row.

The series' error record is the last `BAR_ERROR_RECORD` (9) words of its
lane table, read at `arrayLength(&category_lanes) - 9`, so it follows
whatever the table holds before it (a group's value lanes and a letter's
outline, §5.13, or the range lanes, §5.18). CPU writer:
`renderer/series.rs::bar_error_record`.

| Word | Meaning |
|---|---|
| 0, 1 | the f32 lane bases of the lower and the upper error column (the same column twice for a symmetric error) |
| 2, 3, 4 | the stem width, the cap half length and the cap stroke width in render pixels, as f32 bits |
| 5 to 8 | the premultiplied colour, as f32 bits |

Nothing restates a bar's place. The anchor is the bar's category position
and value as the bar reads them (`category_position`, `box_value`,
`range_place`; a range bar's at its end), and its middle across the slot
comes from the slot rule the bar's rect is built with:
`category_bar_member` (the group layout under `category_gap`, #826) for a
category bar, `box_slot` for a range bar. The quads are
`errorbar_segment`'s (§5.11) with both ends moved across by the middle's
offset from the category centre in pixels, as a box plot's whiskers are
(`box_stroke`), and drawn at the one-pixel floor (#765). A category bar at
its baseline draws no rect and keeps its error bar.

A cap whose error is 0, a bound at the value, is not drawn
(`errorbar_cap_open`): `errorbar_segment` collapses it at its bound, for
the XY error bars too, and their emit writes no quad for it.

## Checklist

When shared shader code changes:

- [ ] The fragment under `data_render/common/` is edited, not a module file.
- [ ] A changed layout is changed the same way in its Rust struct
      (`mirrored_struct_layouts_match_their_rust_twins`).
- [ ] A changed flag or constant that Rust also defines has the same value
      on both sides (`wgsl_constants_equal_their_rust_constants`).
- [ ] The CPU twins the behaviour tests compare follow the change.
- [ ] A new flag that chooses between two values is in the §3.1 table and
      chooses through a guarded `mix` only
      (`flag_choices_never_blend_by_arithmetic`).
- [ ] No store writes a vector component or a matrix column through a
      run-time index (`v[i] = x`): FXC, wgpu's default DX12 compiler,
      cannot compile it (X3511 in a loop, X3500 elsewhere, #974). Select
      the value into the whole vector instead,
      `v = select(v, vec2<f32>(x), vec2<bool>(i == 0u, i == 1u))`, which
      stores the same value
      (`no_assembly_stores_through_a_run_time_vector_index`; the compile
      coverage test checks modules built at run time).
- [ ] `cargo test -p figgy-renderer --test shader_consistency` passes.
- [ ] `cargo test -p figgy-renderer` passes (the shader compile test in
      `src/shader_compile_tests.rs` needs a GPU adapter).

### 5.41 Monotonic stroke (`monotonic_stroke_entry.wgsl`, #999)

A solid monotonic line in a precise chart is drawn one quad per envelope
slot (`vs_monotonic_stroke` / `fs_monotonic_stroke`, in the monotonic
highlight module) instead of one quad per segment. The quad spans its
column's x edges exactly (`mono_edge_px`, one expression for both
neighbours), so each sample of the target belongs to one instance and is
written once. Its y range is the span of every piece within reach, widened
by the reach.

- **Input.** Group 1 is the highlight layout (§5.38): the line's style at
  binding 0, the pool at 1, `HighlightRowsGpu` at 2 with the bases of
  `MonotonicHighlightScalars::bases` (x, y, the aligned range start,
  `x_per_pixel`, margin) and `counts = (slots, target sample count, 0, 0)`.
  The upload layout is the module doc's: 8 rows a slot, point `k` at row
  `8s + 2k`, its marker (continue or break) at `8s + 2k + 1`.
- **Coverage.** For each piece within reach (`mono_reach_slots`: the
  slots whose points can come within the precise quad's corner reach), the
  fragment computes what the precise stroke computes for that piece: the
  square-capped rectangle's signed distance (`line_stroke_distance`),
  `fwidth` of it, and the smoothstep. `fwidth` is taken for every piece in
  uniform control flow (the loop's length comes from uniforms only, pieces
  not drawn are masked after it), so it reads the same 2x2 values as the
  precise stroke's quad. Each sample keeps the largest coverage of the
  pieces whose quads hold it (`mono_samples`, `mono_take`): in a 4x target
  the fragment's covered samples (`sample_mask`) at the standard offsets,
  in pass `k` of the four 1-sample passes (§ four passes, read from the
  fragment depth) sample `k`, in a 1-sample target the centre. The
  fragment writes the mean of its samples, so the resolve is the samples'
  own mean: the precise stroke blended by its largest piece instead of
  once per piece.
- **Repeated points.** A slot with fewer points than rows, and an empty
  slot, repeat a point. Two rows with equal stored pairs make no piece
  (as a zero-length segment draws nothing in the precise stroke), and a
  clipped piece whose two ends are equal keeps them equal after the
  division to pixels (#63). Both are decided before any rounding: a GPU
  that evaluates the same transform or division at two places may land an
  ulp apart, and the piece would get a direction from rounding, its
  square cap turned at random (RTX and M4 drew wide strokes up to 3 px
  past their edge, #999).
- **Carried slots.** An empty slot repeats the last point while the line
  runs across it; the first point past a carried run beyond the reach is
  found by a fixed 32-step lower bound (`mono_point_after_run`) and passed
  flat.
- **Fallback.** Dashed lines (the dash phase runs along the whole line)
  and styled charts keep the per-segment stroke
  (`monotonic_column_stroke`).
- **Cost.** Per fragment, one pass over the pieces of `2R + 1` slots
  (about 21 at 1.5 px on one-pixel columns); see `ci/shader-compilation.md`.

### 5.42 Series fade and lit highlights (`common/transform.wgsl`, #1040)

A series that dims its selection (`RowsLook::Dim`) draws its body at an
opacity and its highlighted rows again over it, in its own style.

- **Fade.** `Transform.fade.x` is `1 - opacity` on a dimmed series'
  transform and zero on every other. Each body fragment entry returns
  `faded(colour)`, which multiplies the premultiplied colour by
  `1 - fade.x`: exactly the colour when nothing dims. Selection,
  highlight, picked and pick entries never call it, so binding a dimmed
  transform to them draws them at full opacity. A dimmed series gets a
  transform of its own (one more uniform slot per dimmed series); a moved
  one (#903) also keeps an unfaded twin for its lit rows.
- **Lit rows, category family.** The body pipeline draws a second time,
  right after the body, with the body's style marked as a highlight's
  (`SELECTION_ROWS_SHAPE`, the row set's base in `cap_half_px`, its length
  in `dash_len`; a ribbon keeps `dash_len` for its dash, §5.36) and the
  unfaded transform: instance `i` draws row `rows[i]`
  (`category_selection_row`), rows past the series draw nothing. Category
  and letter bars, boxes, violins (segments of held groups,
  `selection_rows_hold`), range bars (genomic, polar) and links, ribbons,
  tile matrix entries (`tile_selection_row`; background cells carry
  `TILE_BACKGROUND` and are never faded or redrawn) and bar error bars.
- **Lit rows, histogram.** Their own entries, `vs_bar_highlight_lit`
  and `vs_bar_highlight_lit_mapped` (`HighlightPipeline::BarLit`,
  `BarLitMapped`), return the body's own bar vertex for each bin; the
  outline entries `vs_bar_highlight*` do not reach it. Only a chart with
  the dimmed look creates them.
- **Lit rows, fields.** `DATA_SELECTION_KIND_CELL_ROWS_LIT` (heat map
  cells) draws through its own entry, `fs_data_selection_lit`
  (`PrecisePipeline::FieldSelectionLit`, created only for a dimmed
  chart), which colours each selected cell with the body's colour and
  cell style (`field_body_color`), the missing colour in `color_premul`;
  the outline entries `fs_data_selection*` do not reach the cell style.
  `DATA_SELECTION_KIND_TRIANGLE_ROWS_LIT` (mesh triangles) colours the
  selected triangle with the body's colour mapping (`field_value_color`).
  Mesh contour strokes stay faded.
- **Other families** keep their highlight entry over the faded body.

### 5.43 Row set markers and draw order (`scatter_highlight_entry.wgsl`, #1040)

`vs_rows_marker*` / `fs_rows_marker*` (and the genomic twins) draw the
markers of a row set's rows in the series' own marker style, on the
highlight layout (§5.38): instance `i` draws row `rows[i]`, a row past the
series draws nothing. A dimmed series draws its highlighted rows with them
(line-only series and vector anchors keep the ring). A draw order
(`SeriesConfig::draw_order`) draws the whole series through them with the
`_body` fragments (faded when the series dims), so the order's `i`-th row
paints `i`-th; no sorted copy of the columns exists.

The pick reads the same order (`gpu_pick/core.wgsl`, `PICK_FLAG_ROW_ORDER`,
`PickQueryParams.order = (order lane base, series rows, 0, 0)`): scan
position `k` tests row `order[k]` (`pick_order_row`) in the gates and the
nearest pass (the exact pass serves streamed screens only, which refuse a
draw order, so it reads none), skips a row past the series
(`pick_order_row_drawn`), reports the row, and breaks an exact tie by `k`
(`pick_order_tie`), so the marker drawn last wins. A region selection
refuses the series. An empty order scans one position and tests nothing.
Cost: one more `u32` read per tested point under an order; none without.

### 5.44 Map feature values (`common/map_values.wgsl`, #1041)

A map layer style may colour its fills, lines or points, or size its
points, by one value per layer-wide feature id: a pool column the host
added with `add_column` (rule 5, G1). The map module and the map label
module read the value where the vertex already finds its feature id
(`map_feature`, the selected-feature highlight's path), then map it.

- **Input.** Group 0 of the map layout: binding 4 the column pool
  (`array<u32>`, read in place, never copied), binding 5 one buffer of
  `vec4<u32>` words: each layer style's `MapValueStyle` as seven words
  (112 B; CPU twin `ValueStyleGpu`, read by `map_value_style`), then the
  colour bar's ramp stops, then each style's category colours (`map_stop`,
  f32 bits, straight alpha and sRGB-encoded as the document gives them).
  One buffer, not two, because the label draw adds three storage buffers
  to its vertex stage and WebGPU's default limit is eight per stage
  (`every_map_pipeline_fits_the_default_limits`). `MapGlobals` carries the
  colour bar's range (hi/lo, log10 on a log bar), its stop count, the log
  and target-encoding flags, the word where its stops start and its
  `nan_color`.
- **Colour.** By value: `ramp_t`, `ramp_segment` and `ramp_blend` (§5.4)
  over the stops, then `map_encode` converts to the target's encoding and
  premultiplies, as the CPU does for the fixed colours. A feature past the
  column's rows, a non-finite value or one outside a log bar's domain takes
  `nan_color`. By category: the rounded value indexes the style's table; an
  index outside it keeps the style's fixed colour.
- **Radius.** `size_map_radius` (§5.4); a feature without a value returns
  a negative radius and its point (and its label marker) is skipped. The
  highlight and the pick widen the mapped radius.
- **Variant.** Only the value modules (`MAP_VALUES_SHADER`,
  `MAP_LABEL_VALUES_SHADER`) splice this fragment; the plain map and map
  label modules splice `map_values_off.wgsl`, whose `map_mapped_color` and
  `map_point_radius` return the style's fixed colour and radius, so a map
  without value mappings compiles none of the value code. A chart whose
  styles map a value creates the value pipelines
  (`MapPipelines::with_values`, the plain set's layout) with its first such
  frame, and its label pipelines follow the set they are made beside.
- **Cost.** Two arena reads for the feature id and one header and one or
  two value reads per mapped vertex; nothing per feature is stored. See
  `ci/shader-compilation.md`.

### 5.45 Lines drawn as one shape (`line_entry.wgsl`, #1028)

Each segment of an ordinary line is its own quad, blended on its own: where
pieces overlap (every joint, a dense line's neighbours, a line crossing
itself) the antialiased fringes stack, `1 - (1 - a)^k`, and the stroke
reads wider and darker than its width and colour. A precise line that is
translucent, or dense (its segments at least a quarter of the plot's width
and height in logical pixels together, `line_drawn_as_shape`), is drawn as
the union of its pieces instead, in two steps inside the panel composite.

- **Coverage pass.** `fs_coverage_r`, `_g`, `_b` and `_a` (on `vs_main`
  and `vs_ternary`) write `stroke_alpha(in) * dash_alpha(in)`, the alpha
  `fs_main` multiplies the colour by, to one channel of an `Rgba16Float`
  target at the panel's sample count and zero to the others, blended with
  `max` (`LINE_COVERAGE_BLEND`): each sample keeps the largest coverage
  any piece gives it, and the other channels keep theirs. Four shape lines
  share one coverage pass, one channel each (`LINE_COVERAGE_CHANNELS`);
  a renderer creates a channel's stroke only once a panel has that many
  such lines, and a panel groups as many lines as its lines all have
  strokes for (the image is the same for any group size).
  The pipelines are the stroke's own (same vertex stage, lanes and clip),
  so the samples they cover are the stroke's.
- **Composite.** `vs_coverage_composite` draws one triangle over the
  viewport, scissored to the piece of the data area; `fs_coverage_composite_ms`
  reads the target per sample (`@builtin(sample_index)`, group 2 binding 8)
  and `fs_coverage_composite_one` at the pixel (binding 9), the line's
  channel given as the draw's instance (flat), and both return
  `faded(style.color_premul * coverage)`, blended as the stroke is. The coverage
  is read at the fragment's own pixel: in a moved pass of the four 1-sample
  passes the target is that pass's (with its margin), so the composite
  entries are not wrapped (they take `@builtin(position)` directly, which
  the wrapper leaves alone) while the coverage strokes are, like `fs_main`.
- **Order.** Each composite takes its line's place in the draw sequence.
  The coverage pass of the first four shape lines runs before the panel's
  pass; at the fifth (and every fourth after) the panel's pass ends, the
  next group's coverage pass runs, and the pass resumes
  (`DrawCursor::in_shape_window`). A composite only reads the target, so
  every draw keeps its place and the image is the one a pass per line
  draws. Split passes (#978) count each window's strokes on their own and
  split the coverage pass at the same budget.
- **Fallback.** Styled charts, streamed, colour-mapped, genomic and 3D
  lines, and a line painted outside a panel composite (a panel the screen
  draws directly), keep the per-piece blending.

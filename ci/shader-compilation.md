# Shader compilation optimization

Since renderer 0.13.1, contour label projection runs as separate GPU dispatches
so that software shader compilers finish quickly. Label candidates still receive
four projection corrections with the same field interpolation, hi/lo coordinate
handling, invalid-value rejection and anti-aliasing rules. The split changes
compilation and dispatch, not the public renderer API or chart quality.

## Compilation and dispatch design

- Contour projection is a dispatch sequence: seed candidates, run the same
  correction pipeline four times, finalize candidates, then select labels.
  Renderer 0.13.0 nested field lookup and numerical checks inside a correction
  loop in one entry, which software Vulkan compilers took disproportionately long
  to compile. Dispatch boundaries order the reads and writes of the existing
  candidate buffer. Its coordinate lane temporarily stores the intermediate
  position, so no additional working buffer or bind group is allocated. The seed
  and correction pipelines are cached. Automatic placement uses five more
  dispatches than the single-entry version, with the same five field samples per
  candidate.
- The single-invocation contour selector (`anchor_select`) uses no workgroup
  memory. A Windows WARP comparison measured first GPU completion at about 85
  seconds with workgroup arrays and 0.23 seconds with private arrays; repeated
  dispatches were fast with both. Since #453 it keeps no scratch array at all:
  it reads each kept label back from `anchors`
  ([First frames on software GPUs](#first-frames-on-software-gpus-453)).
- WASM async prewarm uses descriptors generated from the real Rust constructors,
  so binding sizes and visibility, vertex inputs, blend state and sample count
  match the pipelines the renderer creates later. A pipeline prewarmed with an
  automatic layout does not warm a later pipeline with an explicit layout. A
  native regression test checks the generated metadata, which never retains GPU
  objects; ownership stays with wgpu. Initialization event names and order are
  the same as in renderer 0.13.0; the projection stage groups the seed,
  correction and final projection entries.
- Public single-pipeline helpers load only their own module, not all eight
  Cartesian shader modules (six WGSL files and the two assembled vector modules).
  `Renderer` creates the modules it needs.
- All production module/layout/pipeline creation goes through private inline
  wrappers. Native test builds capture the actual descriptors and durations;
  normal builds call wgpu directly. Coverage fails on a missing WGSL file or entry.

## Windows DX12 workgroup initialization

Renderer 0.14.1 uses an internal, DX12-only override on Windows for six compute
entries: `reduce_values`, `reduce_states`, `pick_exact_candidates`,
`pick_reduce_candidates`, `pick_histogram_bin` and `scan_block`. Each invocation
zeros its own shared-array element and all invocations synchronize before any
calculation. Only these pipelines disable the now-redundant automatic zeroing.
Every field, including padding, is initialized. The two small replay-mask atomics
retain automatic initialization. Vulkan, Metal and browser WebGPU keep their
existing initialization policy; no dependency fork or shader passthrough is used.

The trigger was identified using actual Naga HLSL, actual DXC DXIL and symbolized
WARP ETW stacks. Naga's single-invocation aggregate zero becomes 768 or 512 static
stores in DXIL. WARP 1.0.20 spent about 97% of first-completion CPU samples in its
use/dependency/liveness analyses. A same-invocation loop with the same initialization
and barrier reduced extent completion from 17.61s to 0.166s; distributed element
initialization took 0.175s. These are individual Windows software-adapter diagnostic
measurements, not physical-GPU throughput claims. See the
[causal comparison run](https://github.com/shim9610/figgy/actions/runs/38123340767).

Regression tests inspect the WGSL entry ordering and exercise the actual production
initializers after poisoning every field. They check cross-invocation visibility
across four workgroups and repeated dispatches, including a 5-second DX12 budget
for creation plus first completion. Production extent reduction separately tests
1/63/64/65/127/128/129/4097 inputs, exact bounds and reuse, with a first-completion
budget. Pipeline capture checks that all six real constructors select the intended
policy. Browser metadata strips only the native workaround override and retains
WebGPU's normal automatic initialization. Rendering and pixel assertions remain
enabled on all three CI backends.

The old four-step automatic placement algorithm is frozen under
`crates/renderer/tests/fixtures/`. Its test loader replaces the marked shared
coordinate/sampling block with current SSOT math, so Metal coordinate fixes apply
to both algorithms. It also gives the two selection scratch arrays the same private
address space as production. The old projection loop and the dispatch sequence remain
independent. Same-backend image comparisons cover nonlinear fields, panning,
inverted/log axes, large coordinates uploaded as hi/lo, grid edges, transposed matrices,
NaN/infinity and zero gradients. Each output RGBA channel must differ by at most
one 8-bit code value: the old loop and separate dispatches can cross an AA rounding
threshold on Metal (45 pixels in the edge fixture, with identical alpha). This is
not a spatial tolerance; shifted or missing contours still fail. Existing shader
SSOT and renderer tests remain enabled.

## Measurements on Linux software GPUs

Measurements on 2026-10-10 used Rust 1.99, wgpu/Naga 30.0.1 and Chromium
151.0.7922.173. They are individual local runs, not physical-GPU or cross-OS results.

| Chromium / SwiftShader operation | Before | After |
| --- | ---: | ---: |
| Contour projection pipeline compilation | 32,921 ms | Seed 21.5 ms + correction 542.3 ms + final projection 578.9 ms |
| Sum of first pipeline creations in the coverage run | 45,382 ms | 13,981 ms |
| Sum of repeated pipeline creations | 893 ms | 868 ms |

The correction pipeline is compiled once, then dispatched four times. The coverage
run creates Cartesian renderers at sample counts 1 and 4; its totals include both
constructor sequences and other chart/streaming pipelines. This is not time to
first frame. Before: 21 unique sources, 129 pipeline creations. After: 21 sources,
133 creations, including the new seed/correction entries in each sequence. Repeated
creations above deliberately exercise the browser compiler cache; normal repeated
`prewarm_all` creates no shaders or pipelines at all.

The slowest remaining browser entries were field picking (2,319 ms), initial extent
reduction (1,865 ms) and contour anchor selection (1,433 ms). All 133 creations passed
the 20,000 ms budget used for this comparison. Fast entries were left intact.

In native SwiftShader (Subzero), the earlier projection-only investigation was
stopped after 166.7 seconds with about 14.4 GiB process RSS and no completed pipeline.
The optimized **whole coverage test** completed in 23.25 seconds with 433.4 MiB peak
process RSS; all entries passed the 20-second budget. These are process-memory
observations, not VRAM allocation counts or equivalent whole-run before/after totals.
Mesa lavapipe also passes the native compilation coverage test.

An actual Chromium WASM test separately passed full renderer prewarm, zero new
creation calls on repeated prewarm, automatic contour/label pixel checks and PNG
decode/round-trip validation. The wrapper's exact startup-event test also passed.
See [reproduction commands](README.md#shader-compilation-regressions).

Native regression validation on lavapipe covered 567 unit tests and 165 integration
tests; three existing opt-in probes remained ignored. The old/new projection
comparison (ten image cases) passed in a separate run, and the other 731 tests
passed in the full run. Eight renderer doctests, the native all-features/all-targets
workspace check and the two WASM browser tests also passed. These local runs did
not include the extracted-package matrix on Windows or macOS.

The compiler behavior is consistent with excessive optimization work around nested
field searches and the enclosing correction loop. No specific compiler pass was
profiled, and this is not evidence of the same pathology on physical GPUs. The
extra dispatch boundaries may affect steady-state label-placement time differently
on different drivers; Windows and macOS results come from their normal package
matrix. The dispatch split does not change Metal precision. Renderer 0.14.0 fixes
coordinate-rounding boundaries and midpoint picking in shared WGSL; see
[backend results and fixes](STATUS.md).

## Exact point picker compilation (#363)

The exact pick pipeline (`pick_exact_candidates`, label `figgy GPU pick exact
candidate pipeline`) is created on a series' first pick (#299, #332). On
Chromium's SwiftShader its compile time tracked two things, found by stubbing
one helper at a time in the assembled WGSL:

- **The number of inlined copies of the projection and validity helpers.**
  Time grew about linearly with them; neither the 32-point loop nor its trip
  count was a multiplier (a one-iteration loop or a dynamic bound measured
  the same). The area fill alone projected up to ten `data_to_ndc` copies
  per piece (four corners, `axis_baseline_ndc` holding one per axis) and
  called `sample_valid` four times; the error bar, stem, category jitter and
  path arrows held their own copies. The `PICK_VARIANT` override does not
  remove a disabled path's code in SwiftShader: a radar compiles the error
  bar path it never runs.
- **Long short-circuit `&&` / `||` chains.** Each becomes nested branches.
  One variant (line module, basic set, dash + styled line + fill) took
  230.9 s, of which 230 s went away when `sample_valid` used `&` / `|`.

The fix keeps every helper call and argument and therefore every value:
the helpers that were inlined several times are called once inside a short
loop over the corners, ends, quads or axes (`area_corner_ndc`,
`area_segment_drawn`, `axis_baseline_ndc`, `stem_end_ndc`, the stroke's
ends, the error bar's quads, the category slot and the arrowhead
Jacobian), and the validity tests (`sample_valid`, `pick_is_finite`,
`pick_coordinate_is_valid`) use the non-short-circuit `&` / `|` on pure
operands. The shared fragments change for the draw entries as well, with
the same values. No pipeline, module, cache or variant is added, and the
exact pipelines stay lazy.

Measured on 2026-11-19 with Playwright 1.63.0's headless Chromium
157.0.8103.78 (`--enable-unsafe-webgpu`, SwiftShader adapter) on a 4-core
Linux container. Each row is one `createComputePipelineAsync` in a fresh
browser, with the descriptor and explicit layout from the native capture:

| Exact variant (module, set, `PICK_VARIANT`, shape) | Before | After |
| --- | ---: | ---: |
| Marker, basic, 0, fixed | 612 ms | 550 ms |
| Marker, full, all paths, any | 4,770 ms | 2,652 ms |
| Marker-line, basic, 0, fixed | 1,341 ms | 850 ms |
| **Marker-line, full, area + polar, fixed (radar)** | **9,807 ms** | **2,685 ms** |
| Marker-line, full, all paths, any | 13,294 ms | 5,424 ms |
| Line, basic, 0 | 784 ms | 582 ms |
| Line, full, area + polar (radar without markers) | 7,210 ms | 2,008 ms |
| Line, basic, dash + styled line + area | 230,923 ms | 799 ms |
| Line, full, all paths | 8,481 ms | 3,045 ms |
| Vector, full, all paths | 1,185 ms | 1,098 ms |
| Radar, 40 render pipelines compiling first | 16,331 ms | 8,129 ms |
| Radar, all 339 captured render pipelines compiling first | 148,136 ms | 149,577 ms |

In the last row the exact pipeline finished after every background render
pipeline in both runs: it waited in the browser's compile queue, so its
own size no longer decides the time. These are single local runs on a
software adapter, not physical-GPU results.

## First frames on software GPUs (#453)

lavapipe and Chromium's SwiftShader generate code for a pipeline at its first
draw or dispatch, not when it is created, so a frame's first submit pays for
every shader byte the entries it uses can reach, executed or not. On lavapipe
this shows as a blocked first submit (the queue thread holds the device while
it compiles); in the browser as `first_frame_ready` waiting for GPU completion
after every compile has resolved. Five changes remove code no chart reaches:

- The polar contour distance's foot-point walk lives in `field_polar.wgsl`;
  the basic set's twin ends at once. The basic contour entries compiled it for
  every rectangular and 3D chart.
- `anchor_select` reads each kept label back from `anchors` instead of
  1024-entry private arrays (about 9 s at the first lavapipe dispatch; later
  dispatches 3.5 ms either way). The private arrays had replaced workgroup
  arrays for WARP (above); the Windows/DX12 CI confirms WARP with neither.
- A 3D chart creates no planar field, contour, line or scatter pipeline.
- The arc scan's `seg_init_3d` is created only for a 3D chart's line, under
  its own label.
- A labelled contour creates only its labelled pass (#465). The plain
  `fs_contour` pass is created for a contour without labels, or for a
  labelled series that has no label snapshot. The frame's one creation site
  (`ensure_precise_variants_for_items`) runs after the contour scratches,
  which decide that.

First complete frame, median of three runs (min–max), 4-core container,
measured with a host that registers each playground scene and draws it until
complete:

| Scene | Chromium 158 + SwiftShader, before | after | lavapipe, before | after |
|---|---:|---:|---:|---:|
| 2D field, labelled contours | 12.75 s (12.13–13.04) | 5.86 s (5.67–6.09) | 8.45 s | 1.48 s |
| 3D surface with floor contours | 9.41 s (9.11–9.46) | 5.14 s (4.88–5.17) | 1.72 s | 1.34 s |
| Polar heatmap with labelled contours | 35.6 s | 36.3 s | 14.05 s | 7.01 s |
| TriSurface | 2.65 s | 2.51 s | 0.69 s | 0.71 s |
| 2D vector field | 3.08 s | 3.26 s | 0.79 s | 0.75 s |
| Lines with a colour map and path arrows | 2.05 s | 1.96 s | 0.64 s | 0.67 s |
| 3D quiver | 1.45 s | 1.75 s | 0.29 s | 0.29 s |

Later frames are unchanged (about 40 ms in the browser, 6 ms natively). The
polar heatmap's browser time is the full set's contour fragment, which still
carries the walk; #465 below reduces it.

## The full set's field entries (#465)

A compiler that inlines every call compiles each call site again, and the
full set's axis transform (`axis_pair_to_t`, with the probability scales and
axis breaks) is the largest part of every field entry. `axis_t` called it in
a branch per axis and `boundary_t` called `axis_t` in a branch per lattice,
and the contour pick searched the sample lattice twice (`contour_sample`,
then its own `locate` pair). Now `axis_t` has one call site with its
arguments chosen per axis, `boundary_t` one with the pair chosen per
lattice, and `locate_sample_cells` searches both axes in one flat loop with
one call site of each search function; the contour pick and the floor
contour pick name the cells it returns. Inlined copies of `axis_pair_to_t`
in the full set: `fs_contour` 56 → 12, `fs_contour_labelled` 60 → 16,
`fs_floor_contour` 56 → 12, `pick_field_contour` 84 → 16
(`the_field_entries_inline_one_axis_transform_per_boundary`). Frames,
exports at 1x and 2x and picks are byte-identical.

Pipeline creation in Chromium 158 + SwiftShader, full set, before → after
(`ci/shader_compile.cjs`, one run; a fragment entry's code generation at its
first draw comes on top):

| Entry | before | after |
|---|---:|---:|
| `fs_main` | 3.25 s | 1.53 s |
| `fs_contour` | 4.57 s | 1.58 s |
| `fs_contour_labelled` | 5.07 s | 1.79 s |
| `fs_floor_contour` | 5.06 s | 1.53 s |
| `fs_floor_contour_pick` | 5.90 s | 1.94 s |
| `fs_data_selection` | 8.48 s | 3.40 s |
| `pick_field_contour` | 12.81 s | 6.10 s |
| `pick_field_cell` | 9.09 s | 4.86 s |
| `anchor_step` | 1.71 s | 0.40 s |
| `anchor_project` | 2.64 s | 1.02 s |

First complete frame, median of three, 4-core container, headed Chromium 158
with SwiftShader under Xvfb (the `figgy` wrapper, `first_frame_ready` after
`set_series`) and native lavapipe, Mesa 25.2.8 (the first `export_rgba` at 1x,
shader cache off):

| Scene | Browser, before | after | lavapipe, before | after |
|---|---:|---:|---:|---:|
| Polar heatmap with labelled contours | 34.8 s | 14.1 s | 5.95 s | 4.56 s |
| Polar contours with a selected level | 23.6 s | 6.9 s | 6.77 s | 3.91 s |
| 2D field with labelled contours | 4.4 s | 2.7 s | 1.49 s | 1.11 s |
| 2D contours with a selected level | 1.43 s | 0.65 s | 0.80 s | 0.70 s |

Later frames are unchanged (2 to 6 ms in the browser). The first pick of the
polar contour scene, after the compile queue settles, takes 10.9 s instead of
20.2 s in the browser (one run each; one of three earlier runs before the
change lost the device); the polar heatmap's first pick stays at about
10.5 s.

## Exact pick variant table (#363, removed in #381)

The table of every exact pick pipeline a chart could reach
(`tests/support/pick_variants.csv`), its checker `ci/test_pick_variants.py`
and the runner's `--pick-variants` mode were removed with the move of a
registered chart's pick to the nearest-datum kernel and its ink hit (#381):
one kernel per projection and shader set replaces the specialized variants a
registered chart's pick compiled. The exact query remains for streamed
displays (rule 8; #381 phase 4 took the typed data pick off the exact point
query); its modules are measured with every other module in the capture above.

## Exact pick warm-up (#363, removed in #381)

A browser renderer used to compile each drawn chart's exact pick keys on its
compile queue ahead of the first pick (`warm_exact_picks`, measured by the
removed `tests/pick_warmup_browser.rs`). With a registered chart's pick and
typed data pick on the nearest-datum kernel (#381), no registered chart picks
through an exact variant any more, so that warm-up and its test are removed.

Its replacement (#381 follow-up, #395) warms the pipelines the nearest-datum
pick needs instead (`warm_first_pick`). For each chart a screen frame draws,
once per config and series revision and shader set, it queues on the same
compile queue, ahead of the waiting draw compiles, what the picker has not
created: the gate and reduce pipelines while picking is off, the nearest-datum
kernel of the chart's projection (flat, or 3D for a 3D chart) and the typed
data pick kernels of its series' families. Later frames create each pipeline
in the picker's cache as its compile resolves. A pick that comes first, and
`enable_gpu_picking`, `ChartMut::compile_pick_pipelines` and
`ChartMut::compile_data_pick_pipelines`, wait for a scheduled compile instead of
starting their own. No exact variant is warmed, and a monotonic chart or a
chart with a streamed series is not warmed (rule 8). These compiles stay out
of the screen's counts, waits and failures. Tests:
`a_drawn_charts_first_pick_compiles_each_pipeline_once`
(`crates/web/tests/compile_queue_browser.rs`) and
`a_pick_compile_goes_first_and_stays_out_of_the_screen_counts`
(`crates/renderer/src/compile_schedule.rs`).

## Data pick kernel compile times (#363)

Each typed data pick kernel alone, in headless Chromium 157 with SwiftShader on a
4-core Linux container (`BROWSER_ARGS` as in [ci/README.md](README.md)): the native
capture's data pick pipelines (`FIGGY_SHADER_COMPILE_REPORT` as above, filtered to the
`* data pick pipeline` labels) through `node ci/shader_compile.cjs`, first compile,
one run each. "Before" is integration `bda9357`.

| Kernel | Basic before | Basic after | Full before | Full after |
| --- | ---: | ---: | ---: | ---: |
| histogram | 0.44 s | 0.35 s | 2.72 s | 2.46 s |
| field contour | 4.11 s | 4.04 s | 12.32 s | 12.86 s |
| field cell | 1.38 s | 1.52 s | 9.14 s | 9.43 s |
| vector grid | 0.20 s | 0.18 s | 0.87 s | 0.89 s |
| category bar | 0.56 s | 0.50 s | 1.99 s | 0.78 s |
| box plot | 1.08 s | 0.98 s | 5.57 s | 3.48 s |
| range bar | 0.59 s | 0.50 s | 5.02 s | 1.67 s |
| range link | 0.51 s | 0.39 s | 3.91 s | 1.33 s |
| **violin** | 5.83 s | 0.51 s | **53.13 s** | 1.58 s |
| parallel | 0.22 s | 0.20 s | 0.50 s | 0.43 s |
| triangle mesh | 0.97 s | 1.10 s | 3.52 s | 3.36 s |
| value label | 2.06 s | 2.03 s | 12.23 s | 3.95 s |

The violin kernel inlined `data_to_ndc`, the full set's projection with its axis cuts,
probability, log and polar paths, twelve times per curve half: twice in `box_slot` per
orientation branch, twice in `box_along` and once per `violin_point` call site. As
for the exact picker, each projecting helper now calls it once inside a short loop,
with its arguments and result component chosen by `select`:

- `box_slot` (the slot's two edges, either orientation) and `box_along`;
- `category_bar` (the bar's two ends and the slot's two edges: eight copies to one);
- the range bar's two ends;
- the violin pick's two curve ends;
- the value label's radar spoke ends and its member search (one call site);
- the value label's box, which takes the narrowed place from its own `box_slot`
  (`box_narrowed`) instead of a second one.

Calls and arguments are the same, so values and pixels are the same. The bar, box,
range bar, violin, value label, radar, released-document and pick/draw agreement tests
pass unchanged. Differences under about 0.3 s are run-to-run noise. The field contour
and cell kernels (up to 13 s on the full set) are not pathological in this sense and
are unchanged.

## Pipeline cache (#478)

A native host can also save the compiled pipelines and load them in its next
run (`RendererDevice::with_pipeline_cache`). wgpu implements this on Vulkan
only, and lavapipe stores only a header in it, so it does not shorten the
lavapipe times above. The calls and what is not cached are in
[API.md](../crates/renderer/API.md#pipeline-cache-native).

## Value labels per label kind (#626)

The value label entries of the bar module branched on the series' label
kind (`value_label.shape.x`: bars, boxes, radar, range bars) at run time,
so every value label pipeline compiled all four placements: in the full
set `vs_value_label` held 12 inlined copies of `data_to_ndc` (about 3.2 k
SPIR-V instructions each) and `vs_value_label_selection` and
`pick_value_labels` 9 each, and every vertex entry also held the range
bar's under-label read (`value_label_under`). Each kind now has its own
vertex, selection box and pick entry (`vs_value_label_<kind>`,
`vs_value_label_selection_<kind>`, `pick_value_labels_<kind>`), one
`PrecisePipeline` kind per label kind and selection box and one
`DataPickKernel` per label kind, created lazily as before: a chart creates
those of the kinds it draws. Copies of `data_to_ndc` per entry in the full
set: bars 1, boxes 4, radar 2, range bars 5 (vertex) and 2 (selection box,
pick), pinned by `each_value_label_entry_inlines_only_its_own_kind`. Draws
and picks are byte-identical to the replaced entries, which the tests keep
as an oracle (`value_label_kinds_draw_the_bytes_of_the_entry_they_replaced`,
`value_label_kinds_pick_as_the_kernel_they_replaced`).

Code size, full set, the radar kind: SPIR-V after inlining every call
(naga 30) 62,739 → 13,073 instructions for the vertex entry and 51,062 →
13,148 for the pick kernel; DXIL from the pinned DXC with wgpu's flags
11,408 → 2,828 and 9,724 → 3,426, DXC time 1.61 s → 0.37 s and 1.44 s →
0.44 s (#626).

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Bar (`BAR_SHADER_BY_SET`), WGSL bytes | 269,775 | 274,573 | 280,180 | 284,978 |

Pipelines: the value label render pipelines go from 2 (draw, selection
box) to 8 and the label pick kernels from 1 to 4; the shader coverage run
creates 42 value label pipelines instead of 12 (528 → 558 pipelines in
all). A chart with one label kind creates one draw pipeline, a selection
box pipeline when a label is selected, and one pick kernel, as before.

The scenes (`crates/renderer/tests/value_label_measure.rs`, and
`crates/web/tests/value_label_timing.rs` in the browser): a radar chart of
two series over four categories labelled with their values (the egui radar
test's scene), two grouped category bar series with their values outside,
and the radar chart without labels as the control. Median of three runs
(min–max), each in a fresh process (lavapipe, Mesa 25.2.8, 4-core
container, `MESA_SHADER_CACHE_DISABLE=true`, release, the first
`export_rgba` at 1x, 480 × 360, the process's peak RSS after it) or a fresh
browser (headed Chromium with SwiftShader under Xvfb, 800 × 500,
`first_frame_ready` after the series is set; the GPU process's peak RSS
over the run). The later frame is lavapipe's second export, which creates
its target's pipelines again, or the browser's frame after the value
axis' top moved. The first pick is the first typed pick at the plot's
middle (`pick_data`); in the browser it follows `prewarmGpuPicking`, so
it is the series' typed kernels. Measured on 2026-12-12.

lavapipe (on this release's sources, master at figgy-renderer 0.19.5 before):

| Scene | First frame | Later frame | First pick | Peak RSS |
|---|---:|---:|---:|---:|
| Radar with labels, before | 8.62 s (7.77–9.09) | 7.76 s | 5.32 s | 360 MiB |
| Radar with labels, after | 2.93 s (2.71–3.87) | 2.76 s | 1.68 s | 215 MiB |
| Bars with labels, before | 2.54 s (2.43–2.88) | 2.62 s | 2.35 s | 222 MiB |
| Bars with labels, after | 1.14 s (1.11–1.27) | 1.05 s | 1.01 s | 179 MiB |
| Radar without labels, before | 2.11 s (1.96–2.12) | 1.86 s | 0.80 s | 190 MiB |
| Radar without labels, after | 1.92 s (1.72–2.48) | 1.59 s | 0.69 s | 191 MiB |

These runs shared the container with other work and are slower than the
integration branch's below in absolute terms; the before and after runs
alternated scenes in the same session.

Chromium + SwiftShader (measured on the integration branch for 0.20, whose value label code is the same):

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Radar with labels, before | 13.15 s (10.19–14.02) | 0.05 s | 0.52 s (0.39–2.82) | 665 MiB |
| Radar with labels, after | 6.03 s (5.81–6.09) | 0.06 s | 0.39 s (0.39–0.42) | 455 MiB |
| Bars with labels, before | 5.43 s (5.42–6.06) | 0.15 s | 0.60 s (0.59–0.63) | 475 MiB |
| Bars with labels, after | 2.06 s (2.03–2.07) | 0.13 s | 1.49 s (1.43–1.63) | 395 MiB |
| Radar without labels, before | 3.78 s (3.74–3.99) | 0.06 s | 0.09 s | 452 MiB |
| Radar without labels, after | 3.83 s (3.58–3.90) | 0.05 s | 0.09 s | 455 MiB |

The control moves within its spread. The bar chart's first pick in the
browser is slower (0.60 → 1.49 s) because its first frame is: the
browser compiles a drawn chart's pick kernels on its compile queue behind
the frame's own compiles (`warm_first_pick`), and the old 5.4 s frame
left them done before the pick, while the 2.1 s frame leaves the category
bar and value label kernels still compiling. From setting the series to
the answer of the first pick the bar chart takes 3.55 s instead of 6.03 s,
and the radar chart 6.42 s instead of 13.67 s.

On WARP (Windows Server 2025, dx12, the pinned WARP and DXC; one run
each, renderer only: prepare, paint into a pass of the test's own, submit
and wait without a timeout), the wait for the first frame's paint
submission and the first pick's resolve, before (diagnostic PR #624; the
same at figgy-renderer 0.19.0) → after (#627, the integration branch's
change, whose value label code is the same):

| Scene | First frame's paint wait | First pick's GPU wait | Pipeline creation in the first frame |
|---|---:|---:|---:|
| Radar with labels | 8,784 → 1,112 ms | 8,516 → 1,403 ms | 2,691 → 1,062 ms |
| Bars with labels | 4,300 → 411 ms | 4,598 → 535 ms | 1,274 → 678 ms |
| Radar without labels | 46 → 5 ms | 110 → 175 ms | 604 → 767 ms |

The second frame and the second pick stay at a few milliseconds. The egui
radar test that went past egui_kittest's 10 s frame wait on WARP (#622)
passes there in 12.1 s.

## Candle wicks take their bar's fill (#688)

A range bar whisker without a colour of its own now takes its bar's fill
(`range_fill`), so a falling candle's wick is drawn in the down colour.
`vs_range_bars` reads the bar's fill once, before it branches on the quad,
and hands it to the body (`range_body_vertex` now takes it) and to the
whisker's slot fallback; the selection box entry passes the selection
colour it wrote over the fill before. So the vertex entry still inlines
`range_fill` once. No binding, bind group layout, uniform, lane, slot or
pipeline is added: the pipeline count is unchanged, and the prewarm
contract changes only the bar module's source keys.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Bar (`BAR_SHADER_BY_SET`), WGSL bytes | 274,573 | 274,796 | 284,978 | 285,201 |

The scenes (`crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`, scenes `candles`,
`candles-inked` and `radar-plain`): 64 candles coloured by direction over
low–high wicks without a wick colour; the same with one wick colour; and
the radar chart without labels (#626), which draws through the same bar
module, as the control. Median of three runs (min–max), each in a fresh
process or browser, with before and after alternating in one session, as
for #626 (lavapipe, Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`,
release, 480 × 360; headed Chromium with SwiftShader under Xvfb,
800 × 500, the GPU process's peak RSS sampled every 0.1 s). Before is
figgy-renderer 0.19.6; after is this change with its regenerated prewarm
contract. Measured on 2026-12-15.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS |
|---|---:|---:|---:|---:|
| Candles, wicks in the bar's fill, before | 0.61 s (0.60–0.62) | 0.57 s (0.54–0.59) | 0.34 s (0.32–0.44) | 157 MiB (156–157) |
| Candles, wicks in the bar's fill, after | 0.60 s (0.59–0.61) | 0.55 s (0.48–0.67) | 0.34 s (0.34–0.41) | 156 MiB (156–157) |
| Candles, one wick colour, before | 0.63 s (0.59–0.69) | 0.52 s (0.49–0.79) | 0.30 s (0.29–0.34) | 156 MiB (156–157) |
| Candles, one wick colour, after | 0.61 s (0.55–0.62) | 0.59 s (0.49–0.59) | 0.31 s (0.28–0.31) | 156 MiB (156–156) |
| Radar without labels (control), before | 1.28 s (1.26–1.43) | 1.11 s (1.02–1.12) | 0.51 s (0.50–0.52) | 178 MiB (178–178) |
| Radar without labels (control), after | 1.26 s (1.24–1.33) | 1.18 s (1.12–1.27) | 0.50 s (0.48–0.51) | 177 MiB (177–178) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Candles, wicks in the bar's fill, before | 2.96 s (1.68–3.05) | 0.24 s (0.18–0.27) | 0.47 s (0.35–1.08) | 390 MiB (384–406) |
| Candles, wicks in the bar's fill, after | 2.50 s (2.24–2.82) | 0.25 s (0.17–0.28) | 0.34 s (0.29–0.40) | 387 MiB (382–393) |
| Candles, one wick colour, before | 3.15 s (2.24–3.42) | 0.18 s (0.18–0.20) | 0.32 s (0.28–0.44) | 382 MiB (380–383) |
| Candles, one wick colour, after | 2.40 s (2.09–2.83) | 0.26 s (0.21–0.27) | 0.33 s (0.32–0.42) | 385 MiB (379–393) |
| Radar without labels (control), before | 4.90 s (4.90–5.21) | 0.08 s (0.08–0.10) | 0.04 s (0.03–0.04) | 450 MiB (447–467) |
| Radar without labels (control), after | 4.54 s (3.82–4.59) | 0.09 s (0.09–0.10) | 0.04 s (0.03–0.04) | 465 MiB (451–476) |

Every difference but one is inside the spread of the runs, the
control's included. The exception was the browser's later frame of the
one-colour candles: 0.18 s (0.18–0.20) before and 0.26 s (0.21–0.27)
after. Five more runs of that scene each (2026-12-16, same builds,
alternating) give:

| Candles, one wick colour | First frame | Later frame | First pick |
|---|---:|---:|---:|
| before, 5 runs | 2.02 s (1.60–2.13) | 0.17 s (0.16–0.18) | 0.22 s (0.20–0.27) |
| after, 5 runs | 1.93 s (1.64–2.23) | 0.17 s (0.17–0.19) | 0.27 s (0.19–0.32) |

The later frames match. The first pick's medians differ by 0.05 s with
overlapping ranges, and in the three-run set the order was the reverse
(0.32 → 0.33 s). These numbers are run-to-run variation, not the shader.
A first browser measurement against the old prewarm contract was
misleading: the bar module's changed source key matched no contract entry,
so the bar pipelines were not prewarmed and the first frame looked about
twice as fast while the picker's warm-up moved into the first pick. The
contract is part of the change.

## Data modules compile on first use (#692)

`Renderer` creation compiled all nine data modules (line, scatter,
errorbar, bar, field and the four vector input forms): on an Apple M4 that
was about 20 ms of a 25 ms `Renderer::try_new`, and on lavapipe 49 ms of
50 ms (bar 17 ms, field 8 ms, line 6 ms, scatter 5 ms, errorbar 3 ms, each
vector module 3 ms). `ShaderModules` now holds each data module as an
`Option` and compiles it through a `&mut` accessor when a pipeline first
reads it; the fullscreen module, which the axis pipeline every renderer
creates reads, stays eager. Enabling picking compiles the four modules the
data pick kernels splice (bar, field, the vector grid and line). A full
prewarm creates every pipeline and so compiles every module
(`data_shader_modules_compile_when_a_pipeline_first_needs_them`). No WGSL
source, pipeline descriptor, bind group layout or pipeline count changes,
and the prewarm contract is unchanged: a browser renderer compiles from the
contract's sources as before.

The scenes of `crates/renderer/tests/value_label_measure.rs` (export, so
the renderer exists before the first frame is timed), median of three runs
(min–max), before and after alternating, each in a fresh process (lavapipe,
Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360). Before
is figgy-renderer 0.19.7 (`master` ce208a4). Measured on 2026-12-16.

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Candles, before | 0.60 s (0.58–0.74) | 0.55 s (0.52–0.57) | 0.32 s (0.30–0.34) | 154 MiB (154–155) |
| Candles, after | 0.55 s (0.54–0.62) | 0.51 s (0.48–0.56) | 0.32 s (0.30–0.33) | 137 MiB (136–137) |
| Radar without labels, before | 1.26 s (1.20–1.32) | 1.13 s (1.05–1.22) | 0.51 s (0.46–0.54) | 175 MiB (175–176) |
| Radar without labels, after | 1.25 s (1.06–1.49) | 1.12 s (1.06–1.24) | 0.55 s (0.44–0.58) | 151 MiB (151–151) |
| Bars with labels, before | 1.00 s (0.82–1.03) | 0.77 s (0.67–0.77) | 0.73 s (0.68–0.74) | 162 MiB (162–163) |
| Bars with labels, after | 0.78 s (0.73–0.88) | 0.81 s (0.65–0.83) | 0.71 s (0.71–0.86) | 144 MiB (144–146) |

The times are inside the spread of the runs. The peak memory drops by
17–24 MiB: the modules no chart reads are not compiled.

`examples/registered_bench.rs` (a registered line through
`prepare_registered`, as an offscreen host draws it): on lavapipe the
median of three runs (min–max) with 1 M points; on an Apple M4 (Metal,
macOS 27.2.1) runs 2 and 3 of three with 5 M points, the first run of each
side being a cold start (89 ms and 46 ms creation).

| | lavapipe, before | lavapipe, after | Apple M4, before | Apple M4, after |
|---|---:|---:|---:|---:|
| First `Renderer::try_new` of the process | 70.9 ms (63.1–76.3) | 4.8 ms (4.0–8.9) | 26.1, 25.9 ms | 0.52, 0.50 ms |
| Enabling picking | 28.3 ms (24.2–28.3) | 75.7 ms (74.0–79.3) | 2.40, 2.46 ms | 20.1, 20.1 ms |
| First draw | 866 ms (821–1,240) | 529 ms (504–662) | 50.1, 50.3 ms | 27.7, 28.7 ms |

Creation and enabling picking together go from 28 ms to 21 ms on the
Apple M4, and from 99 ms to 80 ms on lavapipe. The first draw also drops
because the prepare no longer draws the ink mask (the first entry of #692 in
the CHANGELOG).

In the browser (headed Chromium with SwiftShader under Xvfb, 800 × 500,
`crates/web/tests/value_label_timing.rs`, release, each run in a fresh
browser, before and after alternating; 2026-12-16), median of three
(min–max). `line` is one line of 1,000,000 samples whose later frame
moves the x range (new for #692); the other two are the scenes above.
Before is figgy-renderer 0.19.7, after is this change (data modules on
first use and the ink mask left to the pick).

| Scene | First frame | Later frame | First pick |
|---|---:|---:|---:|
| Line, 1 M samples, before | 37.9 s (37.3–41.3) | 39.2 s (38.9–39.3) | 0.18 s (0.17–0.20) |
| Line, 1 M samples, after | 20.0 s (18.2–21.8) | 19.5 s (18.2–21.7) | 25.5 s (24.3–26.1) |
| Radar without labels, before | 3.41 s (3.22–3.45) | 0.07 s (0.07–0.07) | 0.02 s (0.02–0.03) |
| Radar without labels, after | 3.33 s (3.24–3.33) | 0.09 s (0.07–0.10) | 0.08 s (0.08–0.08) |
| Candles, before | 2.25 s (2.16–2.27) | 0.12 s (0.12–0.14) | 0.31 s (0.26–0.38) |
| Candles, after | 1.66 s (1.60–1.98) | 0.10 s (0.09–0.11) | 1.22 s (0.90–1.47) |

The line's frames halve because they no longer draw the ink mask; its
first pick draws it, so on SwiftShader the first pick after a change
takes about as long as a frame used to take extra. The candles' and the
radar's first picks compile the data module their pick kernels splice,
which the renderer's creation used to compile before the first frame.

## 한국어 요약

소프트웨어 GPU(lavapipe, SwiftShader)는 파이프라인의 첫 draw나 dispatch 때 코드를 생성하므로, 실행되지 않더라도
진입점이 도달할 수 있는 셰이더 코드가 많을수록 첫 프레임이 느려진다(#453). 극좌표 등고선의 foot-point 반복을
`field_polar.wgsl`로 옮겨 basic 세트의 등고선 진입점이 컴파일하지 않게 했고, `anchor_select`는 1024칸 private 배열
대신 `anchors`에서 같은 값을 다시 읽는다. 3D 차트는 평면 field·contour·line·scatter 파이프라인을 만들지 않고, arc
scan의 `seg_init_3d`는 3D 차트의 선에만 만든다. 라벨이 있는 등고선은 라벨 패스만 만들고, 라벨 없는 패스는 라벨
스냅샷이 없는 대체 경로가 실제로 쓰일 때만 만든다(#465). 결과 픽셀과 픽은 바이트 단위로 같다. 브라우저 첫 프레임은 2D 등고선
필드가 12.8초에서 5.9초로, 3D 곡면이 9.4초에서 5.1초로 줄었다. lavapipe에서는 2D 등고선 필드가 8.5초에서 1.5초로,
극좌표 히트맵이 14.0초에서 7.0초로 줄었다. 브라우저의 극좌표 히트맵(약 36초)은 full 세트의 등고선 프래그먼트가 원인이며
아래 #465에서 줄였다.

#465에서는 full 세트의 field 진입점이 축 변환(`axis_pair_to_t`, 확률 눈금과 축 끊김 포함)을 호출 자리마다 다시
인라인하던 것을 줄였다. `axis_t`와 `boundary_t`는 분기마다 따로 호출하던 것을 호출 한 번으로 바꿨고, 표본 격자 검색은
`locate_sample_cells`의 평탄한 반복문 하나로 두 축을 찾는다. 등고선 픽은 같은 셀을 두 번 찾지 않는다. 결과 픽셀과 픽은
바이트 단위로 같다. 브라우저 첫 프레임은 극좌표 히트맵이 34.8초에서 14.1초로, 극좌표 등고선이 23.6초에서 6.9초로
줄었다.

데이터 픽 커널(#363) 중 violin·value label·category bar·range bar·box 커널은 투영 함수
`data_to_ndc`를 분기와 끝점마다 따로 인라인하던 것을 짧은 반복문 안의 한 번 호출로 바꿨다.
값과 픽셀은 같다. full 셰이더 세트의 SwiftShader 컴파일은 violin 커널이 53.1초에서 1.6초로,
value label 커널이 12.2초에서 4.0초로 줄었다.

등고선 위치 계산은 기존과 똑같이 네 번 보정한다. 다만 복잡한 필드 검색을 감싼 반복문을
셰이더 밖으로 옮겨, 같은 보정 파이프라인을 네 번 실행한다. 중간값은 기존 후보 버퍼에
저장하므로 GPU 버퍼를 새로 만들지 않는다. 최종 검증과 라벨 선택도 그대로 수행한다.

브라우저에서는 예열과 실제 생성의 레이아웃을 맞춰 중복 컴파일을 줄였다. 단일 파이프라인
생성 함수가 관계없는 셰이더까지 읽던 부분도 제거했다. 컴파일 전용 검사는 모든 셰이더와
진입점을 확인하며, 기존 렌더링·픽셀 검사는 별도로 유지한다. 위 수치는 이 Linux 소프트웨어
GPU 환경에서 얻은 결과다. 실제 GPU의 실행 속도나 macOS 정밀도 개선을 보장하는 수치는 아니다.

정확 점 선택(exact pick) 파이프라인은 같은 투영·유효성 함수를 여러 번 인라인하던 자리에서 짧은
반복문 안의 한 번 호출로 바꾸고, 긴 `&&` 체인을 `&`로 바꿨다(#363). 호출 함수와 인자가
같으므로 결과값은 그대로다. SwiftShader에서 레이더 변형은 9.8초에서 2.7초로, 가장 느리던
변형은 230.9초에서 0.8초로 줄었다. 렌더 파이프라인 339개가 먼저 큐에 있으면 대기 시간이
지배해 약 150초로 변하지 않는다.

차트가 도달할 수 있는 모든 exact pick 파이프라인 키를 담던 표(`pick_variants.csv`)와 그 검사기,
측정 모드(`--pick-variants`)는 #381에서 없앴다. 등록 차트의 픽이 최근접 데이터 커널과 잉크 적중으로
바뀌어, 투영과 셰이더 세트마다 커널 하나가 특수화된 변형들을 대신한다. exact 질의는 스트리밍
화면에만 남고(#381 4단계에서 typed 데이터 픽도 exact 점 질의를 더 쓰지 않는다), 그 모듈은 위의 캡처에서 함께 잰다.

브라우저 렌더러가 화면에 그리는 차트의 exact pick 파이프라인을 첫 픽 전에 미리 컴파일하던
워밍업(#363)과 그 측정 테스트는 #381에서 없앴다. 등록 차트의 픽과 typed 데이터 픽이 모두 최근접
데이터 커널을 쓰므로 exact 변형으로 픽하는 등록 차트가 더 없다.

그 자리는 최근접 데이터 픽에 필요한 파이프라인을 미리 컴파일하는 워밍업(`warm_first_pick`, #381
후속, #395)이 대신한다. 화면 프레임이 그리는 차트마다 설정·시리즈 리비전과 셰이더 세트가 바뀔 때
한 번, 피커가 아직 만들지 않은 파이프라인을 같은 컴파일 큐에서 대기 중인 그리기 컴파일보다 앞에
올린다. 피킹이 꺼져 있으면 gate·reduce 파이프라인을, 차트 투영에 맞는 최근접 데이터 커널(평면,
3D 차트면 3D)을, 시리즈 계열에 맞는 typed 데이터 픽 커널을 올린다. 이후 프레임은 컴파일이 끝나는
대로 각 파이프라인을 피커 캐시에 만든다. 그보다 먼저 온 픽과 `enable_gpu_picking`,
`ChartMut::compile_pick_pipelines`, `ChartMut::compile_data_pick_pipelines`는 따로 컴파일하지 않고 예약된
컴파일을 기다린다. exact 변형은 미리 컴파일하지 않으며 단조 차트와 스트리밍 시리즈가 있는 차트도
제외한다(규칙 8). 이 컴파일은 화면의 집계·대기·실패에 넣지 않는다. 테스트는
`a_drawn_charts_first_pick_compiles_each_pipeline_once`(`crates/web/tests/compile_queue_browser.rs`)와
`a_pick_compile_goes_first_and_stays_out_of_the_screen_counts`(`crates/renderer/src/compile_schedule.rs`)다.

네이티브 호스트는 컴파일한 파이프라인을 저장했다가 다음 실행에서 불러올 수도 있다(#478,
`RendererDevice::with_pipeline_cache`). wgpu는 이 캐시를 Vulkan에서만 구현하고 lavapipe는 헤더만 저장하므로
위 lavapipe 측정 시간을 줄이지 않는다. 호출과 캐시하지 않는 대상은 [API.md](../crates/renderer/API.md#pipeline-cache-native)에 있다.

값 라벨(#626)은 막대 모듈의 진입점 하나가 라벨 종류(막대, 박스, 레이더, 범위 막대)를 실행 중에 분기해서 모든 라벨
파이프라인이 네 종류의 배치를 다 컴파일했다. full 세트에서 `vs_value_label`은 `data_to_ndc`를 12번, 선택 상자와 픽
커널은 9번 인라인했고, 정점 진입점마다 범위 막대 전용 코드도 들어 있었다. 이제 종류마다 정점, 선택 상자, 픽 진입점을
따로 두고 차트가 그리는 종류의 파이프라인과 커널만 만든다. 그리기와 픽은 바꾸기 전 진입점과 바이트 단위로 같다.
레이더 라벨 차트의 첫 프레임은 lavapipe에서 8.62초에서 2.93초, Chromium + SwiftShader에서 13.15초에서 6.03초가
되었고 첫 픽은 lavapipe에서 5.32초에서 1.68초가 되었다. 대조군(라벨 없는 레이더)은 편차 안에 있다. 브라우저에서 막대 차트의 첫 픽은
0.60초에서 1.49초로 늘었는데, 첫 프레임이 짧아져 픽 커널 워밍업이 아직 끝나지 않았기 때문이다. 시리즈를 넣은 때부터
첫 픽 응답까지는 6.03초에서 3.55초로 줄었다.

데이터 셰이더 모듈 9개(line, scatter, errorbar, bar, field, 벡터 4종)는 `Renderer`를 만들 때 한꺼번에 컴파일하지 않고, 파이프라인이 처음 그 모듈을 읽을 때 컴파일한다(#692). Apple M4에서 첫 `Renderer::try_new`가 25.9 ms에서 0.5 ms로 줄었다. 대신 픽을 켤 때 픽 커널이 쓰는 모듈 4개를 컴파일해서 2.4 ms에서 20.1 ms가 되었다. 둘을 합치면 28 ms에서 21 ms다. WGSL, 파이프라인 서술자, 바인드 그룹 레이아웃, 예열 계약은 그대로이고, lavapipe 장면 측정의 시간 차이는 편차 안이며 첫 프레임 뒤 최대 메모리는 17–24 MiB 줄었다.

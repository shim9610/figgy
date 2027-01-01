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

## Molecules (#560)

A molecule series draws atoms and bonds as sphere and cylinder impostors
(`crates/renderer/MOLECULE.md`). One module, assembled with `wgsl_module!`
from the shared fragments and `data_render/molecule/`, with no field,
contour, polar, probability or axis-break code reachable from the basic set,
no arrays and no compute work. At most two render pipelines: the series'
atoms and bonds in the panel composite, one non-instanced draw of quads,
created when a 3D panel first draws a molecule, and the picked atom or bond
in the live slot, created when a selection first names one. None is
prewarmed; in the browser they compile on demand through the compile queue.
The bonds' pick kernel (the nearest entry with
`nearest_project_bond_3d.wgsl`) compiles on a molecule's first pick.

WGSL bytes of each assembled module (basic set, full set):

| Module | Basic | Full |
|---|---:|---:|
| Molecule (`MOLECULE_SHADER_BY_SET`; 55,422 / 65,827 since #562 moved its shared helpers to `molecule_shared.wgsl`) | 55,112 | 65,517 |
| Bond pick (`NEAREST_PICK_BOND_3D_MODULE`) | 54,331 | 64,736 |
| For comparison: the 3D scatter's module (`SCATTER_SHADER_BY_SET`) | 77,281 | 87,686 |

The first implementation had an atom module (46,181 / 56,586) and a bond
module (49,008 / 59,413), each with a composite and a picked pipeline.

The scenes (`crates/renderer/tests/molecule_measure.rs`, and
`crates/web/tests/molecule_timing.rs` in the browser): a synthetic B-DNA
dodecamer shaped like PDB 1BNA (486 atoms, 867 host bonds), and 206 copies
of it on a lattice (100,116 atoms, 178,602 bonds), each beside a 3D scatter
of the same atoms. Ball-and-stick, element colours, ceramic material. Median
of three runs, each in a fresh process (lavapipe, `MESA_SHADER_CACHE_DISABLE=true`,
the first `export_rgba` at 1x) or a fresh browser (headed Chromium
158.0.8127.88 with SwiftShader under Xvfb, `first_frame_ready` after the
series is set); the first pick is the first typed pick of an atom
(`pick_data` to its answer), after the chart was drawn. A later frame is
lavapipe's second export, or the browser's frame after the camera turns by
a degree, with every pipeline compiled. lavapipe is Mesa 25.2.8 on a 4-core
container. Measured on 2026-12-05, before (the first implementation) and
after this section's changes, the 3D scatter on the same day as the after
column.

lavapipe:

| Scene | First frame, before | First frame, after | Later frame, after | First pick, after |
|---|---:|---:|---:|---:|
| Molecule, 486 atoms | 1.11 s (1.06–1.14) | 0.60 s (0.57–0.66) | 0.50 s | 0.87 s |
| 3D scatter, 486 points | 0.37 s | 0.38 s (0.38–0.41) | 0.33 s | 0.39 s |
| Molecule, spacefill, 486 atoms | 0.68 s | 0.59 s (0.58–0.60) | 0.54 s | 0.52 s |
| Molecule, 100,116 atoms | 1.48 s (1.36–1.50) | 0.86 s (0.83–0.87) | 0.70 s | 1.07 s |
| 3D scatter, 100,116 points | 0.80 s | 0.79 s (0.74–0.82) | 0.67 s | 0.41 s |

Chromium + SwiftShader:

| Scene | First frame, before | First frame, after | Later frame, before | Later frame, after | First pick, after |
|---|---:|---:|---:|---:|---:|
| Molecule, 486 atoms | 1.67 s | 1.32 s (1.26–1.42) | 0.30 s | 0.12 s | 2.64 s |
| 3D scatter, 486 points | 0.92 s | 0.97 s (0.90–1.19) | 0.12 s | 0.12 s | 2.62 s |
| Molecule, 100,116 atoms | 17.13 s | 4.10 s (3.99–4.21) | 16.18 s | 3.16 s | 2.53 s |
| 3D scatter, 100,116 points | 7.18 s | 7.40 s (7.35–7.45) | 6.74 s | 7.01 s | 3.52 s |

lavapipe's export creates its target's pipelines on every call, so its
later export pays the creation again; the browser's later frame does not.
The browser's first picks, whose code did not change, are as before (2.64
and 2.50 s then).

What each change bought, measured one at a time on the 486-atom scene on
lavapipe (first frame) and the 100,116-atom scene in the browser (later
frame, single runs):

- **One pipeline instead of two.** The atom and bond entries became one
  vertex and one fragment entry that branch on the quad's range, with one
  call site each of the element table, the colour modes, the atom placement
  and the material (#363). lavapipe 1.11 s → 0.69 s.
- **The material's lighting without its texture.** `material_surface` is
  now `material_light` over `material_texture`; the impostors call
  `material_light` on the base colour at `material_texture_mean`, which
  keeps the texture's noise out of the pipeline. lavapipe 0.69 s → 0.57 s.
  The look is pinned against images the first implementation rendered
  (`the_impostor_look_stays_within_tolerance_of_the_full_material` in
  `tests/molecule_render.rs`, every material at 1x and 2x): mean 0.00 and
  99th percentile 0 of the worst channel difference over the ink, no
  channel off by more than 1 but at ten 2x pixels where a Toon light band
  steps over, the same pixels inked. Browser 16.2 s → 13.3 s with the
  next item.
- **A bond's quad over the visible length only, one quad per bond.** A
  bond's quad starts where the bond leaves each atom's sphere, so the
  length hidden inside them is not shaded, and its two halves are one quad
  (two flat colours) instead of two. Browser 13.3 s → 12.9 s.
- **No instancing.** The decisive one in the browser: with every vertex
  culled at the top of the vertex shader the later frame was 6.3 s, and
  with the full vertex shader culling at its end 6.4 s, so neither the
  vertex work nor the vertex count (a triangle strip of four vertices
  changed nothing) was the cost; shrinking the quads to a hundredth left
  10.1 s. SwiftShader pays a fixed cost per instance, and the molecule
  issued 278,718 instances (the scatter 100,116). One draw of six-vertex
  quads, quad `q` from vertex `6 q` (`molecule_draws` splits a range past
  2^28 quads into draws whose instance index is the chunk), took the later
  frame from 12.9 s to 3.2 s (3.16 s, median of three). lavapipe is unchanged by it (0.57 s → 0.60 s,
  within its spread).
- **Not done, and why.** A flat disc for atoms under 1.5 px: the fragment
  stage is now a small part of the frame (a constant fragment shader saved
  1.2 s of 13.3 s before the last item), and a second shading branch would
  add code to the first frame. A tighter perspective quad: the quad is the
  silhouette's bound already (one radius out, facing the eye) with a one
  pixel margin for the antialiased edge. Spacefill draws no bonds (its draw
  has no bond quads). Nothing reads `sample_index` or interpolates per
  sample, so the shading stays per pixel under MSAA.

The molecule's first frame on lavapipe is 1.56 times the 3D scatter's at
486 atoms and 1.09 times at 100,116; in the browser it is 1.36 times at 486
and 0.55 times the scatter's at 100,116 (the later frame 0.45 times), whose
instanced markers pay the same per-instance cost. A physical GPU draws either scene within a frame.

## Cartoons (#562)

A cartoon series draws a residue trace as a coil tube, helix ribbons or
cylinders, strand arrows and a nucleic tube, built in the vertex shader from
the trace on every draw (`crates/renderer/MOLECULE.md#cartoon`). One module,
assembled with `wgsl_module!` from the shared fragments,
`molecule/molecule_shared.wgsl` (the molecule module's id colour, outline,
clip and cull helpers, moved there unchanged) and `data_render/cartoon/`,
with no field, contour, polar, probability or axis-break code reachable from
the basic set, no arrays, no compute work and no `frag_depth` (early depth
stays on). At most two render pipelines: the residues in the panel
composite, created when a 3D panel first draws a cartoon, and the picked
residue in the live slot, created when a selection first names one. None is
prewarmed; in the browser they compile on demand through the compile queue
(`a_cartoon_waits_for_its_module`). The pick adds no kernel: the bond
kernel gains a trace mode, compiled on a cartoon's or molecule's first pick.

WGSL bytes of each assembled module (basic set, full set):

| Module | Basic | Full |
|---|---:|---:|
| Cartoon (`CARTOON_SHADER_BY_SET`) | 59,897 | 70,302 |
| Molecule (`MOLECULE_SHADER_BY_SET`, with the shared fragment) | 55,422 | 65,827 |
| Bond pick with the trace mode (`NEAREST_PICK_BOND_3D_MODULE`) | 56,688 | 67,093 |
| For comparison: the 3D scatter's module (`SCATTER_SHADER_BY_SET`) | 77,281 | 87,686 |

The scenes (`crates/renderer/tests/cartoon_measure.rs`, and
`crates/web/tests/cartoon_timing.rs` in the browser): the U1A–RNA complex of
PDB 1URN as a host reads it (chain A's 96 Cα rows with the entry's HELIX
and SHEET records and chain P's 21 RNA backbone rows, 117 residues;
`examples/support/pdb_1urn.rs`, wwPDB data, CC0), and 855 copies of it on a
lattice (100,035 residues). Beside each, the molecule series with one atom
per residue and the host's bonds between consecutive residues of a chain
(ball-and-stick), and the 3D scatter of the same rows. Structure colours,
ceramic material. Median of three runs, each in a fresh process (lavapipe,
`MESA_SHADER_CACHE_DISABLE=true`, the first `export_rgba` at 1x; Mesa
25.2.8 on a 4-core container) or a fresh browser (headed Chromium
158.0.8127.88 with SwiftShader under Xvfb, `first_frame_ready` after the
series is set); the later frame is lavapipe's second export or the
browser's frame after a one-degree orbit; the first pick is the first typed
pick of a residue (`pick_data`), after the chart was drawn. Measured on
2026-12-06, after the review round below (nine twelve-sided sections per
residue).

lavapipe:

| Scene | First frame | Later frame | First pick |
|---|---:|---:|---:|
| Cartoon, 117 residues | 0.60 s (0.56–0.63) | 0.42 s | 1.03 s |
| Molecule, 117 atoms | 0.66 s (0.65–0.72) | 0.52 s | 1.14 s |
| 3D scatter, 117 points | 0.41 s (0.38–0.48) | 0.32 s | 0.47 s |
| Cartoon, 100,035 residues | 0.77 s (0.72–0.85) | 0.61 s | 1.00 s |
| Molecule, 100,035 atoms | 1.32 s (1.29–1.54) | 1.20 s | 1.15 s |
| 3D scatter, 100,035 points | 0.84 s (0.81–0.98) | 0.74 s | 0.41 s |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick |
|---|---:|---:|---:|
| Cartoon, 117 residues | 1.60 s (1.43–1.68) | 0.41 s | 3.25 s |
| Molecule, 117 atoms | 1.48 s (1.47–1.52) | 0.08 s | 3.45 s |
| 3D scatter, 117 points | 0.97 s (0.95–1.17) | 0.08 s | 2.71 s |
| Cartoon, 100,035 residues | 3.72 s (3.60–3.83) | 2.86 s | 3.33 s |
| Molecule, 100,035 atoms | 3.69 s (3.63–3.96) | 2.67 s | 3.19 s |
| 3D scatter, 100,035 points | 8.12 s (8.11–8.56) | 7.59 s | 3.90 s |

The cartoon's first frame is in the molecule series' range on both
adapters at both sizes. Its later frame at 117 residues (0.41 s in the
browser) is the full sections' geometry: 240 triangles per residue against
the molecule's impostor quads, drawn once the module is compiled.

What each change bought on the 100k-residue scene (single runs; the
synthetic complex the first version measured, 100,016 residues):

- **The first implementation** drew 288 synthetic vertices per residue
  (six bands of eight quads, non-indexed): lavapipe 7.4 s. With every
  vertex culled at the top of the vertex shader it was 0.8 s, so the cost
  was the vertex work: each ring's frame was computed for each of the
  roughly 40 vertices that referenced it.
- **Indexed draws of a fixed grid.** A residue is 72 vertices (nine ring
  slots of eight) and one 16-bit index buffer holds the grid's topology for
  910 residues, the same for every trace; each vertex is shaded once.
  lavapipe 7.4 s → 3.2 s. Culling the joining and closing bands where the
  section does not change (after reading three of the seven rows), and
  placing each trace row once instead of twice, were within the noise
  (3.2 s → 2.9 s).
- **The thin level of detail.** In the browser the indexed cartoon took
  50 s: SwiftShader paid 18 s with every vertex culled at once, so its cost
  is per index and primitive, and the scene drew 9.6 million triangles for
  residues about a pixel long. A cartoon whose widest section spans under
  two output pixels (a display parameter from the camera and the axes) is
  drawn as a band across the view along the same spline, four triangles
  per residue through the index buffer's second part. lavapipe 2.9 s →
  0.75 s; browser 50 s → 3.6 s. The 112-residue scene is drawn in full
  sections (its widest section spans about 20 pixels).
- **The review round.** Helix ribbons blend their rows' curvatures without
  turning a sign, so the broad face stays turned out from the axis (the
  turned sign swung it edge-on between rows 100° apart); each residue has
  nine twelve-sided sections instead of five eight-sided ones (72 → 156
  vertices, 96 → 240 triangles). The 1URN-sized first frame stayed within
  its spread on both adapters (lavapipe 0.59 → 0.60 s, browser 1.55 →
  1.60 s); the 100k scene draws at the thin level, unchanged.

## Lighting (#564)

A 3D panel's depth cue, outlines and ambient occlusion. The depth cue is a
shared fragment (`common/depth_cue.wgsl`, with `common/view_depth.wgsl`)
spliced into the surface, triangle surface, molecule, cartoon, scatter, line
and 3D vector modules and called by their composite entries; it adds no
pipeline, and off it is one uniform branch. The scatter, line and 3D vector
draw pipelines take a 3D entry (`fs_3d`, `fs_3d_mapped`, or the vector
projection layer's `arrow_fade`) in place of the flat one; the pipeline
count is unchanged. Outlines and occlusion are one post pass over the panel
composite (`data_render/lighting.rs`): no compute, no arrays, no workgroup
memory, `const` loop bounds (the pixel's depth samples, 8 outline and 64
occlusion taps). It is one module assembled twice by its depth input
(single-sample or multisampled), one pipeline per target, created only when
a 3D panel turns either effect on, never prewarmed; in a browser it is
scheduled on demand and the panel draws without it until it is ready, the
frame being complete once it is drawn.

WGSL bytes of each assembled module (basic set, full set), before and after:

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Lighting post pass, single-sample (`LIGHTING_SHADER_SINGLE`) | — | 7,956 | — | 7,956 |
| Lighting post pass, multisampled (`LIGHTING_SHADER_MULTI`) | — | 8,049 | — | 8,049 |
| Cartoon (`CARTOON_SHADER_BY_SET`) | 59,897 | 62,461 | 70,302 | 72,866 |
| Molecule (`MOLECULE_SHADER_BY_SET`) | 55,422 | 58,001 | 65,827 | 68,406 |
| Surface (`SURFACE_SHADER_BY_SET`) | 92,726 | 95,285 | 108,592 | 111,151 |
| Triangle surface (`TRI_SURFACE_SHADER_BY_SET`) | 95,938 | 98,497 | 111,804 | 114,363 |
| Scatter (`SCATTER_SHADER_BY_SET`) | 77,281 | 80,653 | 87,686 | 91,058 |
| Line (`LINE_SHADER_BY_SET`) | 108,368 | 111,276 | 118,773 | 121,681 |
| 3D vector (`VECTOR_POINTS_3D_SHADER_BY_SET`) | 51,000 | 53,869 | 61,405 | 64,274 |

Most of each module's growth is the two shared fragments' comments.

The scenes (`crates/renderer/tests/lighting_measure.rs`, and
`crates/web/tests/lighting_timing.rs` in the browser): the 1URN gallery
scene (the cartoon with the nucleotides as licorice, at the gallery's
camera), and the 100k-residue lattice of `cartoon_measure.rs` as a cartoon
and as a ball-and-stick molecule, each with the effects off, each alone and
all three. Median of three runs, each in a fresh process (lavapipe,
`MESA_SHADER_CACHE_DISABLE=true`, the first `export_rgba` at 1x, 640×480;
Mesa 25.2.8 on a 4-core container) or a fresh browser (headed Chromium
with SwiftShader under Xvfb, 800×500, `first_frame_ready` after the series
is set, which waits for the lighting pass); the later frame is lavapipe's
second export or the browser's frame after a one-degree orbit; the first
pick is the first typed pick of a residue (`pick_data`). Measured on
2026-12-06.

lavapipe:

| Scene | First frame | Later frame | First pick |
|---|---:|---:|---:|
| 1URN, off | 0.73 s (0.68–0.83) | 0.61 s | 0.78 s |
| 1URN, depth cue | 0.71 s (0.70–0.72) | 0.58 s | 0.75 s |
| 1URN, outlines | 0.92 s (0.90–0.93) | 0.74 s | 0.76 s |
| 1URN, occlusion | 0.88 s (0.85–0.89) | 0.73 s | 0.73 s |
| 1URN, all three | 0.89 s (0.89–0.90) | 0.80 s | 0.81 s |
| Molecule, 100,035 atoms, off | 1.03 s (1.03–1.08) | 0.92 s | 0.80 s |
| Molecule, 100,035 atoms, depth cue | 1.06 s (1.02–1.06) | 0.91 s | 0.83 s |
| Molecule, 100,035 atoms, outlines | 1.21 s (1.19–1.30) | 1.11 s | 0.85 s |
| Molecule, 100,035 atoms, occlusion | 1.19 s (1.18–1.20) | 1.06 s | 0.74 s |
| Molecule, 100,035 atoms, all three | 1.22 s (1.17–1.25) | 1.09 s | 0.81 s |
| Cartoon, 100,035 residues, off | 0.60 s (0.60–0.62) | 0.48 s | 0.69 s |
| Cartoon, 100,035 residues, depth cue | 0.62 s (0.61–0.65) | 0.48 s | 0.73 s |
| Cartoon, 100,035 residues, outlines | 0.77 s (0.76–0.81) | 0.64 s | 0.65 s |
| Cartoon, 100,035 residues, occlusion | 0.76 s (0.75–0.79) | 0.64 s | 0.67 s |
| Cartoon, 100,035 residues, all three | 0.74 s (0.74–0.80) | 0.65 s | 0.64 s |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick |
|---|---:|---:|---:|
| 1URN, off | 1.65 s (1.43–1.72) | 0.25 s | 2.05 s |
| 1URN, depth cue | 1.58 s (1.57–1.72) | 0.25 s | 2.16 s |
| 1URN, outlines | 1.58 s (1.57–2.37) | 0.24 s | 2.43 s |
| 1URN, occlusion | 1.72 s (1.69–2.01) | 0.25 s | 2.18 s |
| 1URN, all three | 1.68 s (1.64–1.85) | 0.23 s | 2.53 s |
| Molecule, 100,035 atoms, off | 3.73 s (3.55–3.85) | 2.81 s | 2.27 s |
| Molecule, 100,035 atoms, depth cue | 3.57 s (3.40–3.75) | 2.75 s | 2.21 s |
| Molecule, 100,035 atoms, outlines | 3.63 s (3.62–3.63) | 2.88 s | 2.42 s |
| Molecule, 100,035 atoms, occlusion | 4.12 s (3.63–4.23) | 2.90 s | 2.44 s |
| Molecule, 100,035 atoms, all three | 3.76 s (3.59–3.78) | 2.84 s | 2.23 s |
| Cartoon, 100,035 residues, off | 3.01 s (2.97–3.14) | 2.20 s | 2.27 s |
| Cartoon, 100,035 residues, depth cue | 3.28 s (3.10–3.62) | 2.31 s | 2.28 s |
| Cartoon, 100,035 residues, outlines | 2.98 s (2.93–3.01) | 2.19 s | 2.11 s |
| Cartoon, 100,035 residues, occlusion | 3.03 s (2.95–3.79) | 2.29 s | 2.36 s |
| Cartoon, 100,035 residues, all three | 3.28 s (2.75–3.51) | 2.25 s | 2.41 s |

The depth cue is within the spread on both adapters. On lavapipe the post
pass adds 0.14 to 0.19 s to the first frame (the module's compile and the
pass at 4x MSAA over the panel) and about 0.15 s to a later frame, the
pass's per-pixel taps; that gap is under the molecule series' own first
frame. In the browser every effect is within the spread: the pass compiles
on the queue beside the series' modules, and SwiftShader's cost there is
the series' geometry.

**The review round.** The occlusion's range check reached only 0.5 to 1.5
radii in depth, which cut the packed parts of a molecular scene, whose
depth gaps are several radii: it now fades out between two and six radii,
with a default radius of 24 logical px (12 before) and strength 0.9 (0.7).
The outline's step threshold is at least 2 % of the box's half-diagonal in
output pixels. Same tap count; the wider radius reads depth farther apart.
Re-measured on the same container, which was noisier than for the tables
above (the effects-off baselines were the same within their spread):

| Scene, all three effects | lavapipe first / later frame | Browser first / later frame |
|---|---:|---:|
| 1URN | 1.00 s (0.91–1.15) / 0.85 s | 2.13 s (1.99–2.24) / 0.38 s |
| Molecule, 100,035 atoms | 1.26 s (1.25–1.59) / 1.10 s | 4.12 s (3.68–4.38) / 3.15 s |
| Cartoon, 100,035 residues | 0.89 s (0.81–0.99) / 0.73 s | 3.26 s (3.17–3.26) / 2.29 s |

with the effects off on lavapipe at 0.75 s (1URN) and 0.64 s (cartoon,
100k) in the same session. The lit first frame on lavapipe is now about
0.25 s above the unlit one (0.15 s before), still under the molecule
series' own first frame; in the browser the 1URN scene's first frame rose
by about 0.45 s and its later frame by 0.15 s, and the 100k scenes stayed
within or near their spread.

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
| Bar (`BAR_SHADER_BY_SET`), WGSL bytes | 271,403 | 276,201 | 281,808 | 286,606 |

Pipelines: the value label render pipelines go from 2 (draw, selection
box) to 8 and the label pick kernels from 1 to 4; the shader coverage run
creates 42 value label pipelines instead of 12 (550 → 580 pipelines in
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

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS |
|---|---:|---:|---:|---:|
| Radar with labels, before | 5.18 s (5.11–5.35) | 4.91 s | 3.37 s | 361 MiB |
| Radar with labels, after | 2.47 s (2.32–2.87) | 2.06 s | 1.46 s | 214 MiB |
| Bars with labels, before | 1.76 s (1.74–1.82) | 1.67 s | 1.50 s | 223 MiB |
| Bars with labels, after | 0.98 s (0.97–1.04) | 0.91 s | 0.82 s | 178 MiB |
| Radar without labels, before | 1.34 s (1.32–1.39) | 1.20 s | 0.53 s | 190 MiB |
| Radar without labels, after | 1.41 s (1.37–1.42) | 1.23 s | 0.52 s | 191 MiB |

Chromium + SwiftShader:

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
same at figgy-renderer 0.19.0) → after (#627):

| Scene | First frame's paint wait | First pick's GPU wait | Pipeline creation in the first frame |
|---|---:|---:|---:|
| Radar with labels | 8,784 → 1,112 ms | 8,516 → 1,403 ms | 2,691 → 1,062 ms |
| Bars with labels | 4,300 → 411 ms | 4,598 → 535 ms | 1,274 → 678 ms |
| Radar without labels | 46 → 5 ms | 110 → 175 ms | 604 → 767 ms |

The second frame and the second pick stay at a few milliseconds. The egui
radar test that went past egui_kittest's 10 s frame wait on WARP (#622)
passes there in 12.1 s.

## WGSL fragments stored once (#620)

`wgsl_module!` built every assembled module as one `concat!` string, so a
fragment's text was in the binary once per module that spliced it. In
`figgy.wasm` (release, `wasm32-unknown-unknown`, before wasm-bindgen and
wasm-opt) about 15.5 MB of the 22.8 MB data section was WGSL text, from
0.92 MB of `*.wgsl` sources: `projection.wgsl` and `axis_scale_basic.wgsl`
about 200 copies, `material.wgsl` about 110. One `static` table
(`FRAGMENTS`) now holds each fragment's text once; an `Assembled` module
keeps its fragment list and `Assembled::source` joins the texts with one
newline when the shader module is created. Per-site `include_str!` was not
enough: the copies were merged only within a codegen unit, which left 2 to
9 of each (21.7 MB).

| `figgy.wasm` | Raw | gzip -9 | Data section | Code section |
|---|---:|---:|---:|---:|
| Before | 36,227,169 | 10,971,752 | 22.8 MB | 10.18 MB |
| After | 18,735,694 | 6,047,083 | 4.5 MB | 10.18 MB |

Module text, module count and pipeline count are unchanged: every joined
module is byte-identical to its `concat!` form
(`every_module_is_its_fragments_concatenated`), and the browser contract's
keys are the same. Joining all 82 assemblies (6.8 MB of WGSL) takes
0.53, 0.56 and 2.47 ms natively (release, three runs), the largest module
(the full bar module, 287 KB) about 0.15 ms.

The scenes of `value_label_measure.rs` and `value_label_timing.rs` (#626),
median of three (min–max), each in a fresh process or browser, measured on
2026-12-13. lavapipe (Mesa 25.2.8, 4-core container,
`MESA_SHADER_CACHE_DISABLE=true`, release; the radar with labels was run
six times on each side because its spread is wide, median of six):

| Scene | First frame before → after (s) | Later frame (s) | First pick (s) | Peak RSS after the first frame (MiB) |
|---|---|---|---|---|
| Radar with labels | 1.67 (1.58–1.77) → 1.78 (1.61–2.40) | 1.53 (1.47–1.78) → 1.52 (1.47–2.12) | 1.10 (1.00–1.23) → 1.05 (0.97–1.33) | 214 → 213 |
| Bars with labels | 0.77 (0.75–0.86) → 0.73 (0.72–0.75) | 0.99 (0.69–1.01) → 0.69 (0.69–0.70) | 0.87 (0.64–0.93) → 0.61 (0.61–0.62) | 178 → 177 |
| Radar without labels | 1.24 (1.16–1.30) → 1.27 (1.20–1.29) | 1.02 (1.01–1.22) → 1.02 (0.96–1.25) | 0.50 (0.43–0.61) → 0.49 (0.46–0.55) | 191 → 189 |

Chromium with SwiftShader (headed under Xvfb, 800 × 500, `first_frame_ready`
after the series is set; the first pick after `prewarmGpuPicking`):

| Scene | First frame before → after (ms) | Later frame (ms) | First pick (ms) |
|---|---|---|---|
| Radar with labels | 5,534 (5,525–5,929) → 4,965 (4,192–5,038) | 50.6 (48.2–59.5) → 43.1 (42.7–45.2) | 409 (398–431) → 301 (295–333) |
| Bars with labels | 1,897 (1,700–2,552) → 2,036 (1,487–2,475) | 112 (104–114) → 120 (102–172) | 860 (539–1,407) → 1,136 (481–1,430) |
| Radar without labels | 3,649 (3,443–3,936) → 3,066 (2,906–3,221) | 57.7 (47.4–59.0) → 52.3 (45.4–56.4) | 78.5 (74.0–102) → 65.5 (57.8–68.5) |

No scene is slower beyond the run-to-run spread. Some are faster (the
browser radar scenes, the lavapipe bars' later frame and first pick),
which the join cannot explain either way; the join itself is below a
millisecond per module, so the lavapipe radar first frame's higher median
comes from one slow run (2.40 s) and not from the join. The GPU process's
peak memory in the browser was not recorded in these runs.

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

### On integration/0.20

The same change on integration/0.20 (fragments stored once, series kinds
behind features), measured the same way on 2026-12-16. Before is
integration/0.20 at a736daca; after is this change with the contract
regenerated on that branch. The bar module grows by the same 223 bytes:
Basic 276,201 → 276,424, Full 286,606 → 286,829. The pipeline count is
unchanged.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS (end) |
|---|---:|---:|---:|---:|
| Candles, wicks in the bar's fill, before | 0.49 s (0.49–0.50) | 0.44 s (0.44–0.44) | 0.26 s (0.24–0.26) | 175 MiB (175–175) |
| Candles, wicks in the bar's fill, after | 0.50 s (0.48–0.52) | 0.44 s (0.42–0.49) | 0.26 s (0.25–0.27) | 175 MiB (175–176) |
| Candles, one wick colour, before | 0.52 s (0.49–0.54) | 0.46 s (0.44–0.48) | 0.27 s (0.26–0.28) | 176 MiB (175–176) |
| Candles, one wick colour, after | 0.50 s (0.50–0.50) | 0.45 s (0.43–0.45) | 0.25 s (0.25–0.26) | 176 MiB (174–176) |
| Radar without labels (control), before | 1.00 s (0.98–1.00) | 0.88 s (0.87–0.89) | 0.38 s (0.38–0.39) | 210 MiB (210–211) |
| Radar without labels (control), after | 1.01 s (0.97–1.10) | 0.90 s (0.86–1.00) | 0.38 s (0.38–0.39) | 210 MiB (209–210) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Candles, wicks in the bar's fill, before | 1.89 s (1.86–2.07) | 0.15 s (0.14–0.15) | 0.28 s (0.28–0.33) | 378 MiB (376–378) |
| Candles, wicks in the bar's fill, after | 1.92 s (1.48–2.08) | 0.14 s (0.14–0.15) | 0.30 s (0.30–0.79) | 380 MiB (380–396) |
| Candles, one wick colour, before | 1.81 s (1.46–1.98) | 0.14 s (0.13–0.15) | 0.24 s (0.21–0.31) | 383 MiB (378–383) |
| Candles, one wick colour, after | 1.57 s (1.26–1.84) | 0.15 s (0.14–0.15) | 0.25 s (0.21–0.44) | 383 MiB (382–397) |
| Radar without labels (control), before | 3.14 s (2.64–3.15) | 0.04 s (0.04–0.05) | 0.06 s (0.04–0.07) | 465 MiB (437–486) |
| Radar without labels (control), after | 2.99 s (2.76–3.48) | 0.04 s (0.04–0.04) | 0.06 s (0.05–0.07) | 446 MiB (443–454) |

Every median is inside the other's range. One browser first pick of the
candles after the change took 0.79 s (the other two 0.30 s), a single
slow run.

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
the 0.19.8 CHANGELOG).

These were measured on figgy-renderer 0.19.7 and its fix (#693). The 0.20
integration branch takes the same module change; its prepare already left
the ink mask to the pick (#569), so only creation and enabling picking
move here.

In the browser (headed Chromium with SwiftShader under Xvfb, 800 × 500,
`crates/web/tests/value_label_timing.rs`, release, each run in a fresh
browser, before and after alternating; 2026-12-16), median of three
(min–max). `line` is one line of 1,000,000 samples whose later frame
moves the x range (new for #692); the other two are the scenes above.
Before is figgy-renderer 0.19.7, after is its fix (#693, data modules on
first use and the ink mask left to the pick), measured on the 0.19 branch.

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

## Hexagonal lattice check (#692)

The uniform-step check of a hexagonal grid's coordinates (#134) moved from
every column upload to the GPU. One new WGSL module,
`hex_lattice_check.wgsl` (entry `check_lattice`), and one compute pipeline
(`figgy hex lattice check pipeline`, auto layout), created by the first
hexagonal grid a renderer prepares and kept; a renderer that never draws a
hexagonal grid creates neither. The field module's `hex_cell` reads the
verdict from the params' `image[1]` and returns no cell when it is set. The
prewarm contract gains the compute pipeline and the field module's new
source keys (regenerated with `FIGGY_UPDATE_SHADER_CONTRACT=1`).

| Module | Before | After |
|---|---:|---:|
| Field (`FIELD_SHADER_BY_SET`), basic, WGSL bytes | 135,406 | 135,794 |
| Field, full, WGSL bytes | 151,272 | 151,660 |
| `hex_lattice_check.wgsl`, WGSL bytes | – | 4,025 |
| Pipelines a hexagonal grid adds | – | 1 compute |

The scene `hexbin` (new in `crates/renderer/tests/value_label_measure.rs`
and `crates/web/tests/value_label_timing.rs`): a hexagonal grid of 200 ×
150 cells on uniform coordinates, whose first frame runs the check;
`candles` is the control. Before is integration/0.20 with the #692 port
(a8d637cf), after is this change; both builds carry the same measurement
files. Measured on 2026-12-17, as for #688 (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium
with SwiftShader under Xvfb, 800 × 500, the GPU process's peak RSS
sampled every 0.1 s), median (min–max), before and after alternating, each
run in a fresh process or browser.

lavapipe, 20 runs of `hexbin` and 5 of `candles` per side (the first pick's
spread is wide, so `hexbin` was run until the order of the medians stopped
changing between batches: 0.742 → 0.845 s in the first ten, 0.861 → 0.850 s
in the next ten):

| Scene | First frame | Later frame | First pick | Peak RSS (end; first 3 runs) |
|---|---:|---:|---:|---:|
| Hexbin, before | 0.54 s (0.46–0.69) | 0.48 s (0.38–0.62) | 0.81 s (0.65–1.20) | 201 MiB (201–202) |
| Hexbin, after | 0.56 s (0.44–0.71) | 0.45 s (0.41–0.63) | 0.85 s (0.65–1.03) | 201 MiB (201–202) |
| Candles (control), before | 0.58 s (0.56–0.59) | 0.49 s (0.45–0.53) | 0.31 s (0.28–0.35) | 167 MiB (166–167) |
| Candles (control), after | 0.56 s (0.53–0.60) | 0.50 s (0.49–0.59) | 0.33 s (0.30–0.37) | 166 MiB (166–166) |

The check itself, timed inside the prepare on lavapipe, takes 3.8–4.9 ms
once, at the first frame, pipeline creation included; later frames and the
pick run no check (the field's signature is unchanged), and the pick's CPU
side is unchanged. Removing the verdict branch from `hex_cell` left the
times where they were.

Chromium + SwiftShader, 3 runs:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Hexbin, before | 2.22 s (1.49–2.48) | 0.27 s (0.25–0.32) | 1.22 s (1.07–1.28) | 433 MiB (433–435) |
| Hexbin, after | 1.99 s (1.59–2.16) | 0.30 s (0.29–0.33) | 1.20 s (0.97–1.94) | 438 MiB (437–444) |
| Candles (control), before | 1.51 s (1.27–1.72) | 0.09 s (0.09–0.11) | 1.29 s (1.09–1.32) | 377 MiB (376–378) |
| Candles (control), after | 1.66 s (1.44–1.73) | 0.10 s (0.09–0.11) | 1.30 s (1.12–1.33) | 377 MiB (377–377) |

The times are inside the spread of the runs. The GPU process of a hexbin
page peaks about 5 MiB higher: SwiftShader compiles the check's compute
pipeline; the control does not move. A first browser run against the old
prewarm contract moved about 0.6 s of compilation from the first frame to
the picker's warm-up in both scenes: the field module's source keys
matched no contract entry. The contract is part of the change.

## Column headers (#630)

Every pool column, and every column a streaming buffer holds, now starts
with a 16-byte header `[lane words, 0, value count, 0]` in front of its
values, and every storage-buffer reader reads a value through the new
fragment `common/column_lanes.wgsl` (SHADER_COMMON.md §5.29): the header
word at the column's lane base minus 4, then the value's word or words.
This change writes only 2-word `(hi, lo)` columns
(`StagedLanes::stored_words()` is still 2), so every pixel and pick is the
same; the 4-byte single-lane columns come in a later change, measured
there. No pipeline, bind group layout or entry point is added or removed,
so the pipeline count is unchanged in every family; the prewarm contract
changes only its source keys (regenerated with
`FIGGY_UPDATE_SHADER_CONTRACT=1`).

Two things kept the heatmap's first pick where it was on lavapipe, which
compiles a pipeline at its first use and cannot fold a lane count it reads
from memory:

- A reader reads each column's header once, not once per value: the
  field's axis search carries the searched column's lane words in
  `CellSearch`, a bilinear cell reads its two columns through
  `grid_column_in` and `grid_column_value`, a triangle reads its three
  indices through `mesh_corners`, and the bar envelope kernel reads its
  edge and value lanes before its compare-and-swap loop. Before that the
  heatmap's first pick was 0.28 s slower (median of five) and its peak
  4–8 MiB higher.
- `column_value` keeps the second lane with a bit mask
  (`0u - (lanes >> 1u)`, all ones for a pair, zero for a single lane)
  instead of a `select`. With the `select` the first pick was still 0.15 s
  slower (median of ten, 1.25 s against 1.10 s); a build whose field reader
  took a constant lane count showed no difference (1.01 s against 1.01 s),
  so the cost was the per-read lane code, not the header loads.

WGSL bytes per assembled module (`MODULES`, `MODULES_BY_SET`), before
(integration/0.20 at 7a238b74) and after. 69 of 83 assemblies change, by
1,723 to 4,797 bytes; the others splice no pool reader. About 1.5 KB of
each increase is the new fragment, most of it its comment.

| Module | Before | After |
|---|---:|---:|
| Field, basic / full | 135,794 / 151,660 | 139,977 / 155,911 |
| Bar, basic / full | 276,424 / 286,829 | 279,258 / 289,663 |
| Line, basic / full | 111,276 / 121,681 | 113,191 / 123,596 |
| Surface, basic / full | 95,673 / 111,539 | 99,598 / 115,532 |
| Tri mesh, basic / full | 104,716 / 120,582 | 109,445 / 125,379 |
| Contour anchor, basic / full | 64,824 / 80,690 | 68,645 / 84,579 |
| Molecule, basic / full | 58,001 / 68,406 | 59,819 / 70,224 |
| Pick marker line, basic / full | 155,753 / 166,158 | 157,646 / 168,051 |
| Pick nearest, basic / full | 50,210 / 60,615 | 52,182 / 62,587 |
| Vector points, basic / full | 42,975 / 53,380 | 44,791 / 55,196 |
| Errorbar fit | 25,808 | 27,787 |
| Hex lattice check | 4,025 | 5,980 |

lavapipe (Mesa, `MESA_SHADER_CACHE_DISABLE=true`, release), the scenes of
`crates/renderer/tests/column_lanes_measure.rs` (f64 columns), before and
after alternating, each run in a fresh process, each side built in its own
target directory; median (min–max) of 10 runs for `heatmap`, 15 for
`bars` (its first pick falls near 0.37 s or near 0.70 s on both sides), 5
for the others.

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame | Peak RSS at the end |
|---|---:|---:|---:|---:|---:|
| Scatter, before | 0.28 s (0.26–0.29) | 0.21 s (0.21–0.23) | 0.30 s (0.29–0.39) | 125 MiB (124–125) | 174 MiB (174–174) |
| Scatter, after | 0.27 s (0.26–0.30) | 0.21 s (0.20–0.23) | 0.30 s (0.28–0.41) | 125 MiB (125–125) | 175 MiB (173–175) |
| Dashed line, before | 0.45 s (0.44–0.47) | 0.26 s (0.24–0.27) | 0.44 s (0.32–0.49) | 144 MiB (143–144) | 176 MiB (175–176) |
| Dashed line, after | 0.47 s (0.44–0.48) | 0.25 s (0.24–0.26) | 0.32 s (0.31–0.48) | 144 MiB (144–144) | 177 MiB (176–178) |
| Bars, before | 0.64 s (0.53–0.83) | 0.54 s (0.47–0.73) | 0.56 s (0.36–1.04) | 149 MiB (148–149) | 180 MiB (178–186) |
| Bars, after | 0.60 s (0.52–0.87) | 0.53 s (0.48–0.72) | 0.48 s (0.37–1.03) | 149 MiB (149–150) | 180 MiB (179–187) |
| Heatmap, before | 0.51 s (0.49–0.56) | 0.44 s (0.42–0.48) | 0.99 s (0.75–1.07) | 161 MiB (160–161) | 214 MiB (213–214) |
| Heatmap, after | 0.52 s (0.51–0.57) | 0.47 s (0.45–0.48) | 0.95 s (0.81–1.15) | 162 MiB (162–162) | 219 MiB (217–219) |

Headed Chromium with SwiftShader under Xvfb (`BROWSER_ARGS` as in
[ci/README.md](README.md)), the scenes of
`crates/web/tests/value_label_timing.rs`, the GPU process's peak RSS
sampled every 0.1 s, before and after alternating, each run in a fresh
browser, median (min–max) of 3 runs unless the row says more:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Hexbin, before | 1.57 s (1.51–1.83) | 0.40 s (0.40–0.45) | 0.41 s (0.24–0.41) | 434 MiB (432–440) |
| Hexbin, after | 1.57 s (1.56–1.68) | 0.42 s (0.41–0.44) | 0.40 s (0.32–0.45) | 438 MiB (436–440) |
| Bar labels (6 runs), before | 1.64 s (1.32–2.03) | 0.13 s (0.11–0.20) | 1.05 s (0.55–1.42) | 381 MiB (370–392) |
| Bar labels (6 runs), after | 1.55 s (1.35–2.88) | 0.13 s (0.11–0.17) | 1.01 s (0.65–1.19) | 381 MiB (377–390) |
| Candles (9 runs), before | 1.52 s (1.28–2.05) | 0.24 s (0.18–0.32) | 0.84 s (0.74–1.12) | 381 MiB (374–384) |
| Candles (9 runs), after | 1.71 s (1.50–2.08) | 0.25 s (0.18–0.32) | 0.85 s (0.60–1.10) | 384 MiB (375–389) |
| Line, before | 18.68 s (18.63–22.34) | 18.82 s (18.57–22.48) | 21.65 s (21.56–27.52) | 382 MiB (382–386) |
| Line, after | 18.69 s (18.32–22.43) | 18.68 s (18.31–22.36) | 23.20 s (21.29–27.06) | 382 MiB (375–383) |

Every time is inside the spread of its runs. The widest gap between
medians is the candle scene's first frame in the browser, 1.71 s against
1.52 s over nine runs each, with ranges that overlap (1.50–2.08 s against
1.28–2.05 s); an earlier batch of three runs each, with the `select`
reader, measured 1.37 s against 1.36 s. The browser's line scene picks
first in 23.20 s against 21.65 s, inside ranges of 21.29–27.06 s and
21.56–27.52 s; its frames are unchanged. The heatmap's later frame on
lavapipe is 0.03 s higher, inside the ranges. Peak memory is up to 5 MiB
higher (lavapipe heatmap at the end, the browser's GPU process for the
field and candle scenes): the larger modules compile to more code. Each
column costs 16 more bytes of VRAM until the single-lane columns arrive.

## Lane variants of the vertex-buffer pipelines (#630)

The pipelines that read pool columns as vertex buffers (line, area,
scatter, mapped scatter, error bar, stem, histogram bar and bin highlight,
their ternary, 3D and pick ring forms, and the members of the sketch,
milkyway and constellation styles) now take a per-slot lane mask
(`SlotLanes`): a slot whose column holds one 4-byte lane binds a
`Float32` or `Uint32` attribute at stride 4 into the same two-component
input, which WebGPU fills with zero, so no WGSL changes. Each kind keeps
its pair pipeline and a lazy table of variants: a layer asks for the mask
its columns need, a missing variant is recorded, created after the build,
and the frame's layers are built once more. This change still writes
only pair columns, so every mask is the pair mask, no variant is created
(a test checks the count stays 0) and every pixel and pick is the same.
No WGSL module, bind group layout or entry point changes.

Variants a family can reach once single-lane columns arrive, worst case
over every column mix; a chart whose columns share one precision reaches
one per family:

| Family | Slots read | Variants (worst) |
|---|---|---:|
| Line (solid, dashed) | x, y, arc filler | 4 |
| Line with a third or value column (ternary, 3D, colour-mapped) | x, y, filler, third | 8 |
| Area fill | x, y, base | 8 |
| Scatter, pick ring (plain) | x, y | 4 |
| Scatter, pick ring (ternary, 3D) | x, y, third | 8 |
| Mapped scatter, pick ring | x, y, style index, colour, size | 32 |
| Mapped scatter, pick ring (ternary, 3D) | as above and third | 64 |
| Error bars, stems | x, y, four error columns | 64 |
| Mapped error bars | as above and style index | 128 |
| Histogram bars, bin highlight | edges, values | 4 |

lavapipe (Mesa, `MESA_SHADER_CACHE_DISABLE=true`, release), the scenes of
`crates/renderer/tests/column_lanes_measure.rs` (f64 columns, three new:
`line-fill`, `errorbars`, `histogram`), before (integration/0.20 at
7fd617d0) and after alternating, each run in a fresh process, each side
built in its own target directory; median (min–max) of 5 runs, 10 for the
rows marked:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame | Peak RSS at the end |
|---|---:|---:|---:|---:|---:|
| Scatter, before | 0.24 s (0.23–0.27) | 0.18 s (0.17–0.20) | 0.28 s (0.25–0.37) | 124 MiB (123–124) | 173 MiB (172–174) |
| Scatter, after | 0.23 s (0.22–0.24) | 0.18 s (0.17–0.18) | 0.27 s (0.27–0.28) | 124 MiB (123–125) | 174 MiB (172–174) |
| Dashed line, before | 0.37 s (0.36–0.46) | 0.25 s (0.19–0.28) | 0.27 s (0.26–0.40) | 144 MiB (142–144) | 177 MiB (176–177) |
| Dashed line, after | 0.38 s (0.36–0.41) | 0.20 s (0.20–0.22) | 0.28 s (0.26–0.40) | 143 MiB (141–144) | 175 MiB (173–177) |
| Filled line (10), before | 0.32 s (0.31–0.46) | 0.27 s (0.26–0.35) | 0.25 s (0.24–0.43) | 128 MiB (128–128) | 175 MiB (174–176) |
| Filled line (10), after | 0.32 s (0.31–0.37) | 0.27 s (0.27–0.28) | 0.25 s (0.24–0.27) | 128 MiB (126–128) | 174 MiB (174–176) |
| Error bars, before | 0.32 s (0.30–0.36) | 0.25 s (0.25–0.32) | 0.26 s (0.26–0.28) | 129 MiB (129–129) | 177 MiB (177–177) |
| Error bars, after | 0.31 s (0.30–0.32) | 0.26 s (0.25–0.32) | 0.28 s (0.26–0.45) | 129 MiB (128–129) | 177 MiB (175–177) |
| Histogram, before | 0.33 s (0.31–0.40) | 0.27 s (0.25–0.34) | 0.24 s (0.23–0.26) | 140 MiB (140–140) | 169 MiB (167–169) |
| Histogram, after | 0.31 s (0.30–0.33) | 0.27 s (0.25–0.31) | 0.25 s (0.23–0.28) | 140 MiB (140–140) | 169 MiB (168–169) |
| Bars, before | 0.47 s (0.42–0.47) | 0.40 s (0.37–0.41) | 0.29 s (0.29–0.59) | 148 MiB (148–148) | 179 MiB (179–186) |
| Bars, after | 0.45 s (0.43–0.59) | 0.42 s (0.37–0.46) | 0.31 s (0.29–0.68) | 148 MiB (148–149) | 178 MiB (178–186) |
| Heatmap (10), before | 0.44 s (0.41–0.48) | 0.37 s (0.35–0.41) | 0.80 s (0.66–0.93) | 161 MiB (161–162) | 218 MiB (218–219) |
| Heatmap (10), after | 0.43 s (0.41–0.65) | 0.38 s (0.35–0.52) | 0.80 s (0.64–1.49) | 161 MiB (161–162) | 218 MiB (217–219) |

Headed Chromium with SwiftShader under Xvfb (`BROWSER_ARGS` as in
[ci/README.md](README.md)), the scenes of
`crates/web/tests/value_label_timing.rs` (one new: `xy`, 4,096 samples as
a filled line, markers and y error bars), the GPU process's peak RSS
sampled every 0.1 s, each run in a fresh browser, median (min–max):

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| XY (21 runs), before | 1.49 s (1.20–1.80) | 0.64 s (0.48–0.73) | 0.72 s (0.60–0.84) | 352 MiB (326–359) |
| XY (21 runs), after | 1.55 s (1.36–1.94) | 0.63 s (0.55–0.72) | 0.75 s (0.63–0.82) | 350 MiB (342–359) |
| Hexbin (3 runs), before | 1.85 s (1.71–1.98) | 0.36 s (0.35–0.40) | 0.42 s (0.37–0.51) | 441 MiB (439–441) |
| Hexbin (3 runs), after | 1.70 s (1.59–2.17) | 0.39 s (0.38–0.40) | 0.51 s (0.32–0.54) | 440 MiB (436–440) |
| Bar labels (3 runs), before | 1.54 s (1.44–1.68) | 0.10 s (0.09–0.12) | 1.14 s (0.94–1.25) | 389 MiB (378–398) |
| Bar labels (3 runs), after | 1.71 s (1.53–2.35) | 0.10 s (0.10–0.11) | 0.97 s (0.66–1.01) | 391 MiB (380–392) |
| Line (3 runs), before | 24.89 s (23.63–26.64) | 24.24 s (23.25–24.86) | 25.63 s (25.31–28.28) | 378 MiB (365–383) |
| Line (3 runs), after | 24.46 s (23.46–25.03) | 23.54 s (22.72–24.55) | 27.55 s (26.30–28.08) | 379 MiB (367–384) |

Every time is inside the spread of its runs. The XY scene's first frame
measured 1.44 s against 1.62 s over the first 11 runs, each pair started
with the before build; 10 more runs started with the after build measured
1.48 s against 1.51 s, so the first gap followed the run order (all 21
runs: 1.49 s against 1.55 s, ranges overlapping). The browser's line scene
picks first in 27.55 s against 25.63 s, inside ranges of 26.30–28.08 s and
25.31–28.28 s; its frames are unchanged. The release `figgy.wasm` grows
by 40 KB (code section 10,299,148 to 10,333,778 bytes): the per-member
creation functions the variants reuse.

## 4-byte single-lane columns (#630)

A resident column whose source declares `ColumnLanes::Single` (f32), and
the index lanes of ragged offsets and triangle indices, now keep 4 bytes
per value in the column pool; f64 columns keep their 8-byte `(hi, lo)`
pair even when every value is exact in f32. A single-lane column is staged
as the pool keeps it (`[16-byte header][values]`) and copied in once: the
compute expansion of #317 and its module `column_expand.wgsl` (1,386
bytes, one compute pipeline) are removed. No other WGSL module, bind group
layout or entry point changes; the vertex-buffer pipelines bind a
single-lane column through the lane variants of the previous section.

Pipelines. The prewarm contract goes from 253 to 278 pipelines: +26 render
pipelines (the all-single variant of each of the 13 vertex-buffer kinds,
at sample counts 1 and 4) and -1 compute pipeline (the expansion). Only a
full prewarm (`prewarm_all`) creates the all-single variants. A chart
whose columns are all f32 creates one variant per family it draws, beside
the pair pipeline the frame's needs scan still prepares; a mixed chart
creates the variant of its own mask. The worst case per family is the
table of the previous section. Export builds its own pipeline set for each
call, so an f32 export creates its variants on every export.

The browser's background compile queue schedules every contract
descriptor of a source, and a frame waits on a label until all of that
label's compiles have ended. The variants share their pair pipeline's
label, so a queued variant would hold back the first frame of every chart
drawing that label, f64 charts included. The queue and the per-feature
preparations leave out descriptors with a 4-byte vertex buffer (a test
checks that these are exactly the 26 variants, each with a pair twin);
the full prewarm still creates them on the page's thread, and a frame
that draws a single-lane column creates its variant.

lavapipe (Mesa, `MESA_SHADER_CACHE_DISABLE=true`, release), the nine
scenes of `crates/renderer/tests/column_lanes_measure.rs` with every
column registered as f64, as f32 (values rounded to f32) or mixed (odd
columns f32), before (integration/0.20 at 3a1abd51) and after
alternating, each run in a fresh process, each side built in its own
target directory; median (min–max) of 5 runs. Pixels at 1x and 2x and
picks over a 7×5 grid are byte-equal across the three registrations
(`f64_f32_and_mixed_columns_draw_and_pick_the_same`). Pool bytes are the
pool's used bytes after registration; the scenes' columns are small, so
the 256-byte region alignment keeps the saving under half (a 10,000-value
column goes from 80,128 to 40,192 bytes, `single_lane_columns_halve_the_pool_bytes`):

| Scene | Columns | First frame before → after (s) | Later frame before → after (s) | First pick before → after (s) | Peak RSS before → after (MiB) | Pool bytes before → after |
|---|---|---:|---:|---:|---:|---:|
| Scatter | f64 | 0.31 (0.30–0.36) → 0.32 (0.30–0.33) | 0.25 (0.22–0.29) → 0.25 (0.22–0.29) | 0.39 (0.31–0.56) → 0.45 (0.38–0.56) | 174 → 174 | 147 → 147 KiB |
| Scatter | f32 | 0.38 (0.32–0.41) → 0.37 (0.34–0.41) | 0.24 (0.23–0.32) → 0.29 (0.26–0.31) | 0.42 (0.34–0.45) → 0.45 (0.37–0.56) | 174 → 178 | 147 → 82 KiB |
| Scatter | mixed | 0.31 (0.28–0.42) → 0.36 (0.33–0.41) | 0.28 (0.23–0.31) → 0.34 (0.27–0.37) | 0.45 (0.33–0.50) → 0.41 (0.30–0.51) | 174 → 178 | 147 → 122 KiB |
| Solid line | f64 | 0.39 (0.32–0.43) → 0.36 (0.33–0.42) | 0.28 (0.27–0.34) → 0.29 (0.26–0.33) | 0.37 (0.33–0.44) → 0.48 (0.29–0.61) | 173 → 173 | 147 → 147 KiB |
| Solid line | f32 | 0.34 (0.34–0.42) → 0.35 (0.35–0.43) | 0.29 (0.24–0.33) → 0.29 (0.27–0.32) | 0.46 (0.39–0.62) → 0.35 (0.33–0.44) | 172 → 176 | 147 → 82 KiB |
| Solid line | mixed | 0.33 (0.32–0.34) → 0.36 (0.34–0.47) | 0.27 (0.25–0.36) → 0.29 (0.28–0.35) | 0.38 (0.33–0.43) → 0.50 (0.33–0.65) | 173 → 176 | 147 → 122 KiB |
| Dashed line | f64 | 0.52 (0.49–0.71) → 0.49 (0.47–0.60) | 0.28 (0.27–0.35) → 0.25 (0.24–0.32) | 0.46 (0.36–0.60) → 0.38 (0.30–0.53) | 176 → 177 | 147 → 147 KiB |
| Dashed line | f32 | 0.47 (0.46–0.59) → 0.53 (0.47–0.61) | 0.28 (0.24–0.33) → 0.28 (0.28–0.39) | 0.47 (0.32–0.57) → 0.33 (0.29–0.53) | 176 → 180 | 147 → 82 KiB |
| Dashed line | mixed | 0.51 (0.47–0.53) → 0.51 (0.48–0.57) | 0.26 (0.26–0.33) → 0.30 (0.27–0.37) | 0.34 (0.31–0.53) → 0.44 (0.31–0.71) | 176 → 180 | 147 → 122 KiB |
| Filled line | f64 | 0.47 (0.44–0.56) → 0.44 (0.43–0.46) | 0.41 (0.35–0.43) → 0.37 (0.36–0.42) | 0.40 (0.35–0.67) → 0.57 (0.31–0.67) | 175 → 175 | 147 → 147 KiB |
| Filled line | f32 | 0.45 (0.40–0.48) → 0.48 (0.43–0.57) | 0.39 (0.35–0.40) → 0.44 (0.39–0.47) | 0.55 (0.42–0.65) → 0.57 (0.33–0.76) | 175 → 180 | 147 → 82 KiB |
| Filled line | mixed | 0.48 (0.41–0.60) → 0.53 (0.48–0.60) | 0.41 (0.35–0.43) → 0.46 (0.40–0.47) | 0.44 (0.36–0.63) → 0.45 (0.33–0.77) | 175 → 179 | 147 → 122 KiB |
| Error bars | f64 | 0.40 (0.38–0.52) → 0.45 (0.41–0.55) | 0.37 (0.32–0.45) → 0.35 (0.32–0.42) | 0.42 (0.33–0.52) → 0.37 (0.32–0.49) | 177 → 177 | 147 → 147 KiB |
| Error bars | f32 | 0.43 (0.36–0.51) → 0.43 (0.42–0.55) | 0.36 (0.31–0.45) → 0.37 (0.35–0.51) | 0.41 (0.33–0.61) → 0.35 (0.32–0.49) | 176 → 182 | 147 → 82 KiB |
| Error bars | mixed | 0.43 (0.39–0.51) → 0.44 (0.42–0.60) | 0.35 (0.33–0.41) → 0.39 (0.34–0.48) | 0.41 (0.32–0.59) → 0.35 (0.32–0.54) | 177 → 182 | 147 → 122 KiB |
| Histogram | f64 | 0.45 (0.42–0.52) → 0.44 (0.41–0.50) | 0.38 (0.36–0.46) → 0.36 (0.33–0.44) | 0.33 (0.33–0.37) → 0.34 (0.32–0.38) | 169 → 169 | 147 → 147 KiB |
| Histogram | f32 | 0.45 (0.38–0.47) → 0.44 (0.42–0.46) | 0.34 (0.33–0.47) → 0.38 (0.33–0.44) | 0.34 (0.33–0.35) → 0.35 (0.33–0.46) | 169 → 170 | 147 → 82 KiB |
| Histogram | mixed | 0.43 (0.39–0.48) → 0.47 (0.43–0.55) | 0.36 (0.36–0.40) → 0.40 (0.34–0.43) | 0.39 (0.33–0.43) → 0.37 (0.33–0.42) | 167 → 170 | 147 → 122 KiB |
| Category bars | f64 | 0.57 (0.56–0.77) → 0.59 (0.58–0.66) | 0.54 (0.48–0.63) → 0.53 (0.52–0.66) | 0.45 (0.40–1.01) → 0.72 (0.42–1.02) | 179 → 184 | 147 → 147 KiB |
| Category bars | f32 | 0.67 (0.58–0.79) → 0.62 (0.58–0.73) | 0.54 (0.50–0.63) → 0.56 (0.47–0.65) | 0.78 (0.59–0.96) → 0.45 (0.41–1.02) | 186 → 180 | 147 → 82 KiB |
| Category bars | mixed | 0.61 (0.56–0.79) → 0.60 (0.59–0.80) | 0.55 (0.47–0.58) → 0.56 (0.50–0.69) | 0.43 (0.41–1.09) → 0.72 (0.43–0.75) | 180 → 185 | 147 → 122 KiB |
| Heatmap | f64 | 0.60 (0.54–0.69) → 0.59 (0.57–0.74) | 0.53 (0.49–0.65) → 0.50 (0.47–0.61) | 1.00 (0.88–1.46) → 1.20 (1.15–1.29) | 218 → 218 | 147 → 147 KiB |
| Heatmap | f32 | 0.57 (0.56–0.65) → 0.58 (0.56–0.73) | 0.50 (0.49–0.55) → 0.54 (0.50–0.69) | 1.20 (0.94–1.38) → 1.11 (0.90–1.35) | 218 → 218 | 147 → 82 KiB |
| Heatmap | mixed | 0.58 (0.56–0.66) → 0.60 (0.57–0.72) | 0.54 (0.48–0.55) → 0.51 (0.48–0.59) | 1.05 (0.95–1.43) → 1.18 (0.86–1.39) | 218 → 218 | 147 → 122 KiB |
| Hexagonal grid | f64 | 0.59 (0.56–0.71) → 0.58 (0.54–0.64) | 0.54 (0.48–0.58) → 0.55 (0.49–0.68) | 1.25 (0.98–1.42) → 1.24 (1.17–1.37) | 219 → 219 | 147 → 147 KiB |
| Hexagonal grid | f32 | 0.62 (0.55–0.72) → 0.61 (0.55–0.75) | 0.53 (0.50–0.76) → 0.51 (0.50–0.60) | 1.24 (1.15–1.39) → 1.24 (1.09–1.75) | 218 → 219 | 147 → 82 KiB |
| Hexagonal grid | mixed | 0.64 (0.55–0.79) → 0.63 (0.59–0.75) | 0.51 (0.51–0.58) → 0.52 (0.51–0.64) | 1.16 (1.03–1.19) → 1.19 (0.94–1.37) | 219 → 218 | 147 → 122 KiB |

Times are inside the spread of their runs, apart from the later export
frame of some f32 scenes (scatter 0.24 to 0.29 s, filled line 0.39 to
0.44 s): export builds its pipeline set on every call, so it creates the
variant there beside the pair pipeline. Peak RSS rises 4–6 MiB in the f32
and mixed runs, the variant pipelines themselves.

Headed Chromium with SwiftShader under Xvfb (`BROWSER_ARGS` as in
[ci/README.md](README.md)), the `xy`, `hexbin` and `line` scenes of
`crates/web/tests/value_label_timing.rs` with their data columns
registered as f64, f32 or mixed (`FIGGY_MEASURE_LANES`), each run in a
fresh browser, before and after alternating, both sides built from the
same checkout and target directory; the GPU process's peak RSS sampled
every 0.1 s; pool bytes from `gpuMemoryStatus().pool.used_bytes`. Median
(min–max):

| Scene, columns, side | First frame | Later frame | First pick | GPU process peak | Pool bytes |
|---|---:|---:|---:|---:|---:|
| XY, f64, before (5 runs) | 1.79 s (1.62–1.87) | 0.68 s (0.66–0.81) | 0.82 s (0.79–0.83) | 348 MiB (342–357) | 102.0 KiB |
| XY, f64, after (5 runs) | 1.80 s (1.55–1.90) | 0.69 s (0.65–0.71) | 0.82 s (0.72–0.87) | 346 MiB (345–354) | 102.0 KiB |
| XY, f32, before (5 runs) | 1.75 s (1.52–1.87) | 0.69 s (0.65–0.78) | 0.82 s (0.79–0.91) | 350 MiB (344–359) | 102.0 KiB |
| XY, f32, after (5 runs) | 2.02 s (1.64–2.15) | 0.70 s (0.64–0.74) | 0.79 s (0.76–0.82) | 346 MiB (342–353) | 54.0 KiB |
| XY, mixed, before (5 runs) | 1.74 s (1.50–1.91) | 0.69 s (0.66–0.77) | 0.80 s (0.72–0.84) | 351 MiB (348–355) | 102.0 KiB |
| XY, mixed, after (5 runs) | 1.93 s (1.68–2.06) | 0.68 s (0.67–0.77) | 0.83 s (0.76–0.90) | 347 MiB (340–356) | 86.0 KiB |
| Hexbin, f64, before (3 runs) | 2.20 s (2.15–2.33) | 0.45 s (0.45–0.51) | 0.81 s (0.66–0.82) | 439 MiB (434–439) | 258.2 KiB |
| Hexbin, f64, after (3 runs) | 2.11 s (2.11–2.59) | 0.47 s (0.47–0.50) | 0.84 s (0.77–0.93) | 435 MiB (434–435) | 258.2 KiB |
| Hexbin, f32, before (3 runs) | 2.55 s (2.06–2.59) | 0.49 s (0.45–0.53) | 0.84 s (0.72–0.86) | 436 MiB (434–442) | 258.2 KiB |
| Hexbin, f32, after (3 runs) | 2.03 s (2.01–2.62) | 0.45 s (0.43–0.49) | 0.81 s (0.66–1.07) | 435 MiB (433–435) | 157.0 KiB |
| Hexbin, mixed, before (3 runs) | 2.66 s (2.21–2.76) | 0.51 s (0.47–0.56) | 0.86 s (0.65–0.88) | 435 MiB (434–437) | 258.2 KiB |
| Hexbin, mixed, after (3 runs) | 2.61 s (2.08–2.61) | 0.49 s (0.40–0.49) | 0.87 s (0.79–0.89) | 435 MiB (432–439) | 207.8 KiB |
| Line (1M points), f64, before (2 runs) | 26.18 s (25.80–26.56) | 25.70 s (24.86–26.54) | 31.58 s (31.04–32.13) | 375 MiB (375–376) | 15630.8 KiB |
| Line (1M points), f64, after (2 runs) | 25.87 s (25.71–26.03) | 26.07 s (26.01–26.13) | 32.05 s (32.03–32.06) | 377 MiB (377–377) | 15630.8 KiB |
| Line (1M points), f32, before (2 runs) | 25.90 s (25.59–26.21) | 25.39 s (24.92–25.87) | 32.26 s (32.05–32.47) | 372 MiB (370–374) | 15630.8 KiB |
| Line (1M points), f32, after (2 runs) | 26.91 s (26.54–27.28) | 26.23 s (25.93–26.54) | 33.44 s (33.12–33.77) | 360 MiB (358–362) | 7818.2 KiB |
| Line (1M points), mixed, before (2 runs) | 26.90 s (26.75–27.05) | 25.66 s (25.50–25.83) | 31.46 s (29.66–33.25) | 371 MiB (371–371) | 15630.8 KiB |
| Line (1M points), mixed, after (2 runs) | 25.25 s (24.52–25.97) | 25.02 s (24.32–25.71) | 31.08 s (29.95–32.20) | 366 MiB (365–368) | 11724.5 KiB |

f64 charts are unchanged. An f32 or mixed chart's first frame creates its
lane variants on the page's thread after the background queue compiled
the pair pipelines its needs scan names. Over 5 runs the xy first frame
looked 0.19–0.27 s slower with f32 or mixed columns (ranges overlapping),
and the 1M-point line's f32 frames about 1 s of 26 s slower over 2 runs.
Measured again over 15 runs each, alternating, the f32 xy first frame is
1.85 s before (1.55–2.09) and 1.88 s after (1.60–2.06): the 5-run gap was
noise, which on this machine reaches 0.2 s for the f64 runs too. Three
ways of compiling the variants on the background queue instead were
measured and not kept: all variants scheduled at the queue's end when the
renderer is created (f32 first frame 1.64 to 1.49 s, but later frame
0.79 to 1.00 s, and f64-only pages compile variants they never draw);
scheduled when a frame first asks (first frame 2.15 s); scheduled when the
first f32 column is registered (first frame 2.21 s over 15 runs). A frame
that waits for a background compile pays at least one more frame round
trip, which costs more than the variant's compile on the page's thread.
The later frame does not change. The 1M-point line's pool goes from
15.3 MiB to 7.6 MiB (f32) and 11.4 MiB (mixed), and its GPU process peak
from 372 to 360 MiB. A
first browser run whose before side was built in a separate worktree and
target directory showed the f64 xy first frame 0.2 s slower after; built
from the same directory, six runs each measured 1.92 s before and 1.79 s
after.

## Map pipelines (#699)

The renderer's `map` feature (off by default) adds one WGSL module, `map`
(9,051 bytes: `data_render/common/map_tile.wgsl` and `map.wgsl`), and
three render pipelines (fill, line, point) per target format and sample
count. They are created only when a map chart is registered: one set at the
target's sample count and one at 4x for exports, so 6 pipelines in all. No
existing WGSL module, pipeline or bind group layout changes, so the tables
above are unchanged.

Median of three runs, shader cache disabled. Lavapipe: Mesa 25.2.8, Linux,
`MESA_SHADER_CACHE_DISABLE=true`. Chromium: headless with
`--use-webgpu-adapter=swiftshader`, through `ci/shader_compile.cjs` with
the map module and its six pipelines.

| Item | lavapipe | Chromium SwiftShader |
|---|---:|---:|
| Module `map` | 12.3 ms | 4.6 ms |
| Fill pipeline, 1x | 5.5 ms | 19.9 ms |
| Line pipeline, 1x | 5.3 ms | 16.9 ms |
| Point pipeline, 1x | 5.0 ms | 11.8 ms |
| Fill pipeline, 4x | 4.4 ms | 10.8 ms |
| Line pipeline, 4x | 7.2 ms | 13.4 ms |
| Point pipeline, 4x | 3.4 ms | 8.3 ms |

A repeated SwiftShader pipeline takes about 0.6 ms.

Frames, from `cargo run --release -p figgy-geo --example map_bench` on
lavapipe: a 240-step fly-through from zoom 1 to 7 at 1920 × 1080, median
of three runs, on Natural Earth 1:10m archives imported by `figgy-geo`.

| Archive | First frame | Frame median | Frame p99 | `prepare` median | Peak RSS |
|---|---:|---:|---:|---:|---:|
| Countries (11,370 tiles) | 0.192 s | 20.3 ms | 38.3 ms | 0.208 ms | 141 MiB |
| Roads (3,710 tiles) | 0.560 s | 64.7 ms | 232 ms | 0.220 ms | 194 MiB |
| Places (551 tiles) | 0.252 s | 9.9 ms | 36.1 ms | 0.159 ms | 121 MiB |

The tile arena stayed at its first 4 MiB in every run. A browser first
frame needs the web wrapper, which comes with the next phase of #699; it
will be measured there.

### Outlines and joins (#699)

The line entry points now also stroke fill rings, and they keep the join
pixels that two consecutive segments of a translucent line share for one of
them. The vertex stage reads the neighbouring segments' ends, and the
fragment stage measures two more distances. Both run only for a
translucent line. The `map` module grows from 9,051 to 12,357 bytes. The
pipeline count, the bind group layout and the fill and point entries do
not change.

Median of three runs, with the shader cache off. SwiftShader measured
before and after in the same session, alternating.

| Pipeline | lavapipe, before | lavapipe, after | SwiftShader, before | SwiftShader, after |
|---|---:|---:|---:|---:|
| Module `map` | 12.3 ms | 9.7 ms | 3.2 ms | 4.0 ms |
| Line, 1x | 5.3 ms | 9.0 ms | 17.1 ms | 29.6 ms |
| Line, 4x | 7.2 ms | 8.3 ms | 16.7 ms | 25.6 ms |
| Fill, 1x / 4x | 5.5 / 4.4 ms | 3.9 / 4.7 ms | 19.6 / 13.9 ms | 17.0 / 15.8 ms |
| Point, 1x / 4x | 5.0 / 3.4 ms | 3.7 / 4.8 ms | 12.4 / 8.0 ms | 13.9 / 8.8 ms |

The line pipelines are a real regression: about 12 ms (1x) and 9 ms (4x)
more on SwiftShader, and 1 to 4 ms more on lavapipe. They are paid once per
renderer, when the first map chart is registered. The cause is the ring
walk and the join test in `vs_line` and `fs_line`. The fill and point rows
are within noise (spreads of 4 to 5 ms on SwiftShader).

Frames, from `map_bench` on lavapipe with archives imported again by this
change (median of three runs):

| Archive | Frame median | Frame p99 | `prepare` median | Peak RSS |
|---|---:|---:|---:|---:|
| Countries, fills only | 17.4 ms | 32.1 ms | 0.115 ms | 141 MiB |
| Countries, fills and outlines | 39.9 ms | 88.3 ms | 0.158 ms | 183 MiB |
| Roads (opaque) | 69.4 ms | 250.8 ms | 0.156 ms | 201 MiB |

- Roads, all opaque, cost what they did before the change: 69.4 ms now,
  against 68.2 and 69.6 ms for the code before the change in the same
  session.
- The outlines of 1.6 M ring vertices cost about 22 ms a frame on lavapipe,
  which is bound by vertex work.
- Peak RSS grows with lavapipe's vertex buffers for the extra line draws.

### Map frame optimization (#699)

The map's frames get cheaper on a CPU rasterizer, with exports
byte-identical (the three Natural Earth archives' first and last views, and
every `map_render` image):

- Style colours are premultiplied, in the target's encoding, once per frame
  on the CPU; no fragment converts sRGB.
- A draw record (now 64 bytes) carries the section's stream words, widths
  and vertex count, so no vertex reads the section table.
- Opaque lines and translucent lines have their own pipelines
  (`vs_line`/`fs_line` and `vs_line_joined`/`fs_line_joined`). The opaque
  entry's outputs drop the join test's neighbours and flags, and the fill
  entry's drop the line shape: on lavapipe every interpolated output costs
  per triangle even when the fragment stage does not read it.
- Each fragment entry has a `_clipped` twin, used only at more than one
  sample, which discards a pixel outside the draw's clip. A single-sampled
  target relies on the scissor, whose whole-pixel edges are the clip
  (`single_sampled_targets_draw_buffered_geometry_once`). A pipeline
  constant did not remove the branch on lavapipe; separate entries do.

The `map` module grows from 12,357 to 14,627 bytes, and the map creates
eight pipelines instead of six. The bind group layout does not change.

Median of three runs, with the shader cache off, before and after
alternating in the same session:

| Pipeline | lavapipe, before | lavapipe, after | SwiftShader, before | SwiftShader, after |
|---|---:|---:|---:|---:|
| Module `map` | 6.7 ms | 6.5 ms | 3.4 ms | 4.0 ms |
| Fill, 1x / 4x | 3.6 / 3.0 ms | 2.5 / 2.5 ms | 15.3 / 10.0 ms | 11.3 / 8.7 ms |
| Line, 1x / 4x | 7.1 / 6.9 ms | 5.2 / 5.6 ms | 24.5 / 19.7 ms | 18.8 / 17.2 ms |
| Translucent line, 1x / 4x | (in Line) | 6.4 / 6.4 ms | (in Line) | 22.5 / 20.5 ms |
| Point, 1x / 4x | 3.4 / 3.4 ms | 2.5 / 2.7 ms | 11.0 / 7.4 ms | 8.5 / 7.9 ms |
| All pipelines | 27.4 ms | 33.8 ms | 87.9 ms | 115.4 ms |

Every pipeline that existed compiles faster, but the two translucent line
pipelines are new: creating the map's pipelines costs about 6 ms more on
lavapipe and 28 ms more on SwiftShader, once per renderer, when its first
map chart is registered. Repeat creations stay under 0.5 ms.

Frames, from `map_bench` on lavapipe at 1920×1080, median of three runs,
alternating with the code before the change:

| Archive | Frame median, before | after | First frame, before | after | Peak RSS, before | after |
|---|---:|---:|---:|---:|---:|---:|
| Countries, fills and outlines | 35.5 ms | 28.9 ms | 0.153 s | 0.147 s | 197 MiB | 190 MiB |
| Roads (opaque) | 65.0 ms | 58.9 ms | 0.325 s | 0.323 s | 215 MiB | 216 MiB |
| Places | 6.6 ms | 4.4 ms | 0.109 s | 0.110 s | 137 MiB | 139 MiB |

A map chart has no picking yet (phase 3 of #699), so there is no first-pick
row. In the same session MapLibre Native 6.4.1 (llvmpipe GL under Xvfb,
the same data cut by tippecanoe, the same fly-through) draws these in 18.1,
32.1 and 3.4 ms, with peak RSS of 368, 487 and 275 MiB.

### Map interactions (#699)

Phase 3 of #699 adds picks, the selected feature's highlight and the
decorations. The `map` module grows from 14,627 to 19,840 bytes (the
pick and highlight entries, the feature and layer reads); the globals grow
from 32 to 64 bytes and the draw record's padding word becomes the
section's feature stream, so the record stays 64 bytes. Seven pipelines
are new, created with the map's other pipelines when the first map chart
is registered: a line and a point highlight per sample count (their
fragment stages are the opaque line's and the point's) and three pick
pipelines into an `Rg32Uint` target. The title, legend and scale bar are
drawn with the existing fullscreen textured pipeline, created by the first
frame that has one; a map without decorations creates none.

Median of three runs, with the shader cache off, before (68695376) and
after; lavapipe from `all_shader_compilation_times_and_entry_coverage`,
SwiftShader from `ci/shader_compile.cjs` over the map module and its
pipelines alone:

| Pipeline | lavapipe, before | lavapipe, after | SwiftShader, before | SwiftShader, after |
|---|---:|---:|---:|---:|
| Module `map` | 12.4 ms | 12.3 ms | 6.8 ms | 6.7 ms |
| Fill, 1x / 4x | 3.5 / 4.6 ms | 4.2 / 3.6 ms | 19.5 / 14.8 ms | 16.1 / 14.8 ms |
| Line, 1x / 4x | 8.4 / 9.5 ms | 8.4 / 8.3 ms | 29.7 / 29.3 ms | 24.5 / 27.4 ms |
| Translucent line, 1x / 4x | 10.0 / 11.0 ms | 9.3 / 8.4 ms | 39.0 / 34.8 ms | 28.2 / 34.5 ms |
| Point, 1x / 4x | 4.3 / 3.7 ms | 4.0 / 5.3 ms | 14.4 / 13.0 ms | 16.2 / 14.9 ms |
| Line highlight, 1x / 4x | | 9.9 / 9.1 ms | | 33.2 / 29.6 ms |
| Point highlight, 1x / 4x | | 6.1 / 7.4 ms | | 21.0 / 12.2 ms |
| Fill / line / point pick | | 4.3 / 8.7 / 6.5 ms | | 20.3 / 28.4 / 18.1 ms |
| All pipelines | 56.4 ms (47.1–58.8) | 106.4 ms (94.6–110.3) | 201.9 ms (178.5–223.5) | 347.5 ms (322.1–357.3) |

The pipelines that existed compile in the same time; the seven new ones
cost about 50 ms on lavapipe and 146 ms on SwiftShader, once per renderer,
when its first map chart is registered. (This run's lavapipe totals are
higher than the previous section's because the whole compile test runs
beside them.)

Frames, from `map_bench` on lavapipe at 1920×1080, alternating the two
builds; a map without a selection or decorations draws the same calls as
before:

| Archive | Frame median, before | after | First frame, before | after | Peak RSS, before | after |
|---|---:|---:|---:|---:|---:|---:|
| Countries, fills and outlines | 33.5 ms (32.1–34.2) | 33.0 ms (32.7–36.9) | 0.177 s | 0.215 s | 195 MiB | 202 MiB |
| Roads (opaque), seven runs | 64.9 ms (62.6–74.6) | 68.9 ms (64.9–73.6) | 0.366 s | 0.399 s | 270 MiB | 276 MiB |
| Places | 6.9 ms (5.7–7.2) | 6.4 ms (6.0–6.9) | 0.145 s | 0.193 s | 148 MiB | 154 MiB |

Frame times are within the runs' spread (the normal entries pass a
constant zero widening, and no varying changed); the first frame pays the
new pipelines. Picks on the fly-through's last view (`map_bench` now
reports them), median of three runs: the first pick takes 9.7 ms
(countries), 9.8 ms (roads) and 8.2 ms (places), with one outlier per
archive's first run of 100.6 and 45.8 ms; later picks take 0.9, 2.7 and
0.4 ms. A pick draws the visible calls once more into a 1×1 target.

### Resident map tiles without their payload (#722)

A resident tile now draws from the section table the arena read when it
copied the payload in, without asking the source again, so a host may drop
the tile's bytes once it is resident. Charts registered on one archive
(`MapArchiveId`) share its resident tiles. No WGSL, pipeline or bind group
layout changed, so the shader table above stands. Frames, from `map_bench`
on lavapipe at 1920×1080, alternating the two builds, median of three runs
(range in brackets):

| Archive | Frame median, before | after | Prepare median, before | after | First frame, before | after | Peak RSS, before | after |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Countries | 38.4 ms (34.2–39.3) | 35.0 ms (33.6–37.8) | 0.225 ms | 0.209 ms | 0.239 s | 0.226 s | 201 MiB | 201 MiB |
| Roads | 66.1 ms (64.3–71.3) | 64.4 ms (59.7–66.6) | 0.218 ms | 0.202 ms | 0.449 s | 0.405 s | 276 MiB | 276 MiB |
| Places | 6.8 ms (6.6–7.1) | 6.9 ms (6.2–6.9) | 0.169 ms | 0.154 ms | 0.172 s | 0.182 s | 154 MiB | 154 MiB |

Frames are within the spread. The prepare is about 7 % faster, because it
no longer parses the section table of every resident tile on every frame.
First picks (11.7/12.6, 8.5/9.3 and 7.7/6.1 ms) and later picks (1.1/1.1,
2.6/2.9 and 0.3/0.3 ms) are unchanged.

### Fill edges a clip made (#699)

A fill's outline skips the ring edges a clip made, which the FGM fill
section now marks with edge flags (`crates/model/MAP.md`). The outline's
draw record carries the flags' arena word where a fill draw has its
indices (`widths` byte 3 says so), so the record stays 64 bytes; no
binding, buffer or pipeline is added. `map_segment` reads one flag word per
outline vertex, and the join test's neighbours only on the translucent
entries. The `map` module grows from 19,840 to 21,765 bytes; the pipeline
count stays 15.

A skipped edge's quad goes to the edge's own start, with no area. Sent off
the frame instead (`MAP_SKIPPED`, as a line run's gap between items still
is), lavapipe's clipper took the vertices' whole batches: Natural Earth
countries, whose low levels have a cut edge on most rings, drew 40 % slower
at zoom 1 to 3 in that form. A line run keeps `MAP_SKIPPED`: in-view
degenerate quads made the roads 10 % slower.

Median of three runs (range in brackets), with the shader cache off,
before (106417cc) and after alternating. Lavapipe from
`all_shader_compilation_times_and_entry_coverage` (`--features map`);
SwiftShader (headed Chromium under Xvfb) from `ci/shader_compile.cjs` over
the map module and its pipelines alone:

| Pipeline | lavapipe, before | lavapipe, after | SwiftShader, before | SwiftShader, after |
|---|---:|---:|---:|---:|
| Module `map` | 13.5 ms | 12.8 ms | 8.0 ms | 6.2 ms |
| Fill, 1x / 4x | 4.8 / 3.4 ms | 5.4 / 5.2 ms | 14.9 / 12.2 ms | 18.4 / 11.9 ms |
| Line, 1x / 4x | 7.4 / 7.3 ms | 8.8 / 9.1 ms | 26.3 / 23.2 ms | 26.7 / 33.6 ms |
| Translucent line, 1x / 4x | 9.5 / 8.2 ms | 11.6 / 10.1 ms | 36.4 / 31.2 ms | 43.7 / 33.2 ms |
| Point, 1x / 4x | 4.1 / 4.6 ms | 4.7 / 5.0 ms | 13.2 / 12.9 ms | 10.9 / 14.0 ms |
| Line highlight, 1x / 4x | 9.8 / 8.8 ms | 12.7 / 12.8 ms | 31.9 / 28.7 ms | 39.3 / 28.6 ms |
| Point highlight, 1x / 4x | 5.7 / 7.1 ms | 7.3 / 6.7 ms | 19.0 / 16.9 ms | 14.4 / 13.7 ms |
| Fill / line / point pick | 3.7 / 9.7 / 5.5 ms | 4.6 / 10.6 / 5.9 ms | 18.1 / 32.1 / 15.8 ms | 15.2 / 36.7 / 21.9 ms |
| All pipelines | 104.7 ms (91.1–108.8) | 127.8 ms (101.5–128.2) | 342.4 ms (313.2–350.9) | 365.1 ms (336.8–390.0) |

The line entries (outlines, highlight, pick) compile 1 to 4 ms slower each
on lavapipe; in all, creating the map's pipelines costs about 23 ms more on
both drivers, once per renderer, when its first map chart is registered.
The ranges overlap.

Frames, from `map_bench` on lavapipe at 1920×1080, five runs a side
alternating, each build with archives it imported (the countries payloads
grow from 20,493,408 to 20,823,152 bytes; roads have no fills and are
unchanged):

| Archive | Frame median, before | after | Frame p99, before | after | First frame, before | after | Peak RSS, before | after |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Countries, fills and outlines | 33.4 ms (32.4–35.1) | 35.7 ms (32.0–36.9) | 80.0 ms | 80.0 ms | 0.200 s | 0.205 s | 182 MiB | 183 MiB |
| Roads (opaque) | 60.1 ms (58.5–67.6) | 63.5 ms (61.3–72.0) | 246 ms | 244 ms | 0.373 s | 0.385 s | 257 MiB | 259 MiB |

Frames are within the spread. First picks are within it too (countries
10.9 → 12.4 ms, ranges 9.3–14.3 and 8.8–13.9 ms; roads 8.6 → 8.3 ms); a
later countries pick takes 1.5 ms instead of 0.8 ms, its outline pick
reading the flags. The fly-through's first and last views are byte-identical before
and after, with the new archives and with the old ones drawn by the new
build.

## Web Mercator axis (#699)

`AxisScale::WebMercator` adds the Mercator placement to the full shader
set's `probability.wgsl` (`merc_sin_versin`, `merc_bound`, `merc_atanh`,
`merc_delta`, `merc_data_t`, `merc_inverse`) and a code 4 branch to
`axis_data_t` and `t_to_pair`; `prob_in_domain` takes the scale code. The
basic set gains two stubs, unreached with code 0. No pipeline, bind group
layout or entry point is added or removed: the pipeline count is
unchanged. The prewarm contract is regenerated (the modules' sources
changed).

WGSL bytes of every assembled module (all of each module's text,
comments included, as `module_by_set` returns it):

| Modules | Basic set | Full set |
|---|---:|---:|
| The 24 other modules that place data (scatter, line, errorbar, field, meshes, surfaces, ternary, molecule, cartoon, line arc, vector, contour label, the pick kernels) | +558 to +636 each (scatter 80,653 → 81,243) | +5,912 to +5,990 each (scatter 91,058 → 97,002) |
| `bar` | 279,258 → 279,816 | 289,663 → 295,575 |
| `contour_anchor` | 68,645 → 69,403 | 84,579 → 90,691 |

Scenes (new in `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`): 1,000 markers on a linear y axis
(`points-linear`, the basic set), on a normal probability axis
(`points-probability`, the full set) and on a Web Mercator axis
(`points-mercator`, the full set; after only). Before is integration/0.20
at 79ebe134 with the same measurement files. Measured on 2026-12-23 as for
#692 (lavapipe, Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release,
480 × 360, each run in a fresh process; headed Chromium with SwiftShader
under Xvfb, 800 × 500, the GPU process's peak RSS sampled every 0.1 s, each
run in a fresh browser), before and after alternating, median (min–max).

lavapipe, 9 runs a side (3 for `points-mercator`):

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Linear, before | 0.35 s (0.30–0.38) | 0.26 s (0.22–0.33) | 0.50 s (0.31–0.61) | 184 MiB (183–184) |
| Linear, after | 0.35 s (0.31–0.51) | 0.26 s (0.23–0.31) | 0.40 s (0.32–0.67) | 184 MiB (182–184) |
| Probability, before | 0.42 s (0.39–0.51) | 0.33 s (0.28–0.44) | 0.78 s (0.55–0.81) | 208 MiB (207–208) |
| Probability, after | 0.45 s (0.39–0.56) | 0.38 s (0.33–0.50) | 0.66 s (0.56–0.96) | 212 MiB (209–212) |
| Web Mercator, after | 0.40 s (0.36–0.40) | 0.31 s (0.30–0.32) | 0.65 s (0.59–0.79) | 210 MiB (209–211) |

Chromium + SwiftShader, 3 runs a side:

| Scene | First frame | Later frame | Picker warm-up | First pick | GPU process peak |
|---|---:|---:|---:|---:|---:|
| Linear, before | 806 ms (753–1073) | 131 ms (112–192) | 15 ms (12–16) | 441 ms (394–487) | 365 MiB (363–371) |
| Linear, after | 828 ms (743–968) | 136 ms (129–156) | 12 ms (6–18) | 394 ms (283–464) | 367 MiB (366–368) |
| Probability, before | 1152 ms (959–1171) | 112 ms (110–120) | 618 ms (491–638) | 616 ms (474–703) | 451 MiB (449–460) |
| Probability, after | 1065 ms (998–1133) | 114 ms (108–139) | 728 ms (614–1339) | 550 ms (147–592) | 461 MiB (438–466) |
| Web Mercator, after | 981 ms (980–1002) | 117 ms (110–128) | 671 ms (534–752) | 534 ms (520–557) | 464 MiB (458–472) |

The basic set, which a chart with no break, probability or Web Mercator
axis and no polar coordinates uses, is unchanged within the spread. The
full set's times are within the spread. Its peak memory is higher: on
lavapipe by 4 MiB at the end of the run (208 → 212 MiB, the ranges do not
overlap), from compiling about 5.9 KB more WGSL into every full-set
pipeline; on SwiftShader the GPU process's median is 10 MiB higher, inside
a 28 MiB spread. A first Web Mercator run whose axis kept the default
`major_spacing` of 1 drew 140 labels a frame (later frame about 300 ms on
SwiftShader); the scenes give the axis 20° majors, as a host does.

## Map labels (#699)

Phase 5 draws map labels. Two WGSL modules are new: `map label`
(14,117 bytes: `map_tile.wgsl`, `map_label_types.wgsl`, `map_label.wgsl`)
and `map label placement` (18,219 bytes: `map_tile.wgsl`,
`map_label_types.wgsl`, `map_label_place.wgsl`). `map_quad_corner` moved
from `map.wgsl` into `map_tile.wgsl`, so the `map` module keeps its 20,110
bytes. Six pipelines are new: the label draw at the target's sample count
and at 4x for exports, the label pick, and three compute pipelines
(gather, sort, place). They are created by the first frame that places
labels, not with the map's other pipelines, so a map without labels
compiles none of them; no existing pipeline or bind group layout changed.

Before is d812fee4 (phase 5 part 1), after is the same with this change,
alternating, median of three runs (min–max). Lavapipe from
`all_shader_compilation_times_and_entry_coverage` with the shader cache
off; SwiftShader from `ci/shader_compile.cjs` over the map modules and
their pipelines alone:

| Item | lavapipe, before | lavapipe, after | SwiftShader, before | SwiftShader, after |
|---|---:|---:|---:|---:|
| The 15 map pipelines and their module | 72.1 ms (60.6–90.9) | 71.7 ms (67.3–82.2) | 274.3 ms (264.5–275.3) | 284.4 ms (238.1–295.7) |
| Module `map label` | | 1.6 ms | | 3.3 ms |
| Module `map label placement` | | 2.2 ms | | 3.7 ms |
| Label draw, 1x + 4x | | 8.1 ms | | 32.6 ms |
| Label pick | | 4.0 ms | | 14.5 ms |
| Gather / sort / place | | 5.9 / 1.0 / 4.0 ms | | 60.2 / 15.1 / 43.9 ms |
| All label modules and pipelines | | 26.7 ms (23.7–33.4) | | 174.0 ms (169.5–190.1) |

The existing map pipelines compile in the same time. The labels cost
about 27 ms on lavapipe and 174 ms on SwiftShader, once per renderer, on
the first frame that places labels. Peak RSS of the whole compile test:
1,293 MiB (1,291–1,319) before, 1,295 MiB (1,295–1,302) after.

Frames, from `map_bench` on lavapipe at 1920×1080, median of three runs.
Without labels, before and after alternating, on archives imported
without labels:

| Archive | Frame median, before | after | Prepare median, before | after | First frame, before | after | Peak RSS, before | after |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Countries | 28.0 ms (27.0–28.1) | 28.6 ms (28.3–29.9) | 0.174 ms | 0.165 ms | 0.153 s | 0.144 s | 181 MiB | 181 MiB |
| Roads | 56.5 ms (56.3–57.0) | 57.2 ms (53.1–57.8) | 0.194 ms | 0.194 ms | 0.324 s | 0.305 s | 256 MiB | 257 MiB |
| Places | 4.5 ms (4.5–4.6) | 4.7 ms (4.6–4.7) | 0.075 ms | 0.070 ms | 0.132 s | 0.135 s | 177 MiB | 177 MiB |

With labels: the same archives imported with labels (`NAME_KO`, then
`NAME`/`name`; countries by `LABELRANK`, places by `SCALERANK`), drawn
after this change without and with `MapLabelStyle::new()` on every layer
(`FIGGY_MAP_BENCH_LABELS=1`):

| Archive | Frame median, off | on | Prepare median, off | on | First frame, off | on | First pick, off | on | Peak RSS, off | on |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Countries | 28.3 ms (28.0–28.6) | 32.6 ms (31.3–34.2) | 0.176 ms | 0.509 ms | 0.153 s | 0.268 s | 10.7 ms | 12.9 ms | 181 MiB | 197 MiB |
| Roads | 56.9 ms (54.0–58.8) | 61.1 ms (55.4–61.4) | 0.205 ms | 0.283 ms | 0.324 s | 0.307 s | 8.2 ms | 13.9 ms | 257 MiB | 256 MiB |
| Places | 5.1 ms (5.1–5.3) | 7.7 ms (7.6–8.0) | 0.113 ms | 0.369 ms | 0.140 s | 0.227 s | 5.0 ms | 6.0 ms | 178 MiB | 197 MiB |

Without labels a frame costs the same as before. With labels a frame
pays the placement passes and the label draw (2.6 to 4.3 ms on lavapipe),
the prepare pays the bakes of the tiles that become resident, and the
first labelled frame pays the label pipelines and the atlas.

## Map label drag (#699)

Label drag changes three WGSL modules and no pipeline count or bind group
layout. The map pick target goes from `Rg32Uint` to `Rgba32Uint` (the
third word says whether a label's text was hit), so the three map pick
pipelines (fill, line, point) and the label pick write a four-word target; the label
placement sorts dragged labels first and keeps a dragged text inside the
data area. Module sizes, before and after: `map` 22,035 → 22,307 bytes,
`map label` 14,921 → 15,228, `map label placement` 19,023 → 19,600.

Before is 71c7bc66, after is the same with this change, alternating,
median of three runs (min–max). Lavapipe from
`all_shader_compilation_times_and_entry_coverage` with the shader cache
off; SwiftShader from `ci/shader_compile.cjs` over the three map modules
and their 21 pipelines alone:

| Item | lavapipe, before | lavapipe, after | SwiftShader, before | SwiftShader, after |
|---|---:|---:|---:|---:|
| `map` module and its 15 pipelines | 145.4 ms (115.9–164.3) | 127.9 ms (117.5–136.0) | 377.9 ms (368.8–403.2) | 349.5 ms (322.9–415.3) |
| of which the map pick pipelines | 24.3 ms (18.5–25.3) | 17.6 ms (17.3–22.1) | 83.2 ms (72.3–85.0) | 67.3 ms (60.3–68.7) |
| Label modules and their 6 pipelines | 38.2 ms (37.5–56.5) | 40.0 ms (36.8–42.2) | 242.3 ms (220.0–266.9) | 236.2 ms (219.3–243.5) |
| of which gather, sort and place | 16.8 ms (15.2–25.0) | 17.5 ms (15.5–17.5) | 163.3 ms (152.7–193.1) | 163.1 ms (148.6–166.2) |
| of which the label pick | 5.5 ms (5.4–7.1) | 5.2 ms (5.2–5.7) | 26.5 ms (19.0–29.4) | 19.8 ms (19.2–30.6) |

A first version moved the dragged text with a second copy of the box
code and cost 39 ms more on SwiftShader in gather, sort and place
(160.6 → 199.8 ms); computing the text's extent once for every placement
brought it back within the spread (the table). Peak RSS of the whole
lavapipe compile test: 1,294 MiB (1,294–1,296) before, 1,296 MiB
(1,294–1,296) after. The SwiftShader GPU process's memory was not
measured.

`map_bench` on lavapipe at 1920×1080, median of three runs, alternating
(countries without labels; places imported with labels, drawn with
`FIGGY_MAP_BENCH_LABELS=1`):

| Archive | Frame, before | after | First frame, before | after | First pick, before | after | Pick median, before | after | Peak RSS, before | after |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Countries | 34.4 ms (32.2–35.2) | 33.7 ms (33.6–35.1) | 0.231 s | 0.210 s | 11.2 ms | 11.4 ms | 1.11 ms | 0.95 ms | 183 MiB | 183 MiB |
| Places, labelled | 9.16 ms (9.05–9.41) | 9.48 ms (9.22–9.52) | 0.264 s | 0.276 s | 7.95 ms | 7.79 ms | 0.64 ms | 0.73 ms | 200 MiB | 199 MiB |

The labelled frame is 0.3 ms slower in the median, with overlapping
ranges; nothing else moved.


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

분자 시리즈(#560)는 원자와 결합을 구·원기둥 impostor로 그린다. 모듈 하나를 기존 공유 조각과 `data_render/molecule/`로만 조립하며
basic 세트에는 field, contour, polar, probability, axis-break 코드가 닿지 않는다. 렌더 파이프라인은 최대 두 개로, 원자와 결합을
인스턴싱 없는 사각형 draw 한 번으로 그리는 파이프라인은 3D 패널이 분자를 처음 그릴 때, 선택 강조용은 선택이 처음 생길 때 만든다.
프리웜에는 넣지 않고, 브라우저에서는 컴파일 큐로 필요할 때 컴파일한다. 첫 구현의 파이프라인 두 개를 하나로 합치고(lavapipe 1.11초 →
0.69초), 공유 material을 `material_light`와 `material_texture`로 나눠 impostor는 텍스처 없이 조명만 쓰게 했다(0.57초). 첫 구현이 그린
이미지와 비교한 허용 오차 테스트에서 모든 material이 1x·2x 모두 평균 0.00, 99백분위 0이다. 486개 원자의 첫 프레임은 lavapipe에서
0.60초(3D 산점도 0.38초), Chromium + SwiftShader에서 1.32초(0.97초)다. SwiftShader는 인스턴스마다 고정 비용을 내므로 사각형을
인스턴싱하지 않고 정점 번호로 그린다. 그 결과 100,116개 원자의 브라우저 이후 프레임이 16.2초에서 3.2초로, 첫 프레임이 17.1초에서
4.1초로 줄어 3D 산점도(7.0초, 7.4초)보다 빠르다.

카툰(#562)은 잔기 추적선에서 튜브·리본·원기둥·화살표를 정점 셰이더가 그리기마다 만든다. 파이프라인은 최대 두 개이고 피킹은
결합 커널의 trace 모드를 쓴다. 첫 구현(잔기당 비인덱스 정점 288개)은 100,016개 잔기에서 lavapipe 7.4초였다. 고정 격자 인덱스
버퍼로 정점을 한 번만 셰이딩해 3.2초로 줄였고, 넓은 단면이 2픽셀보다 작을 때 시선을 향한 띠로 그리는 얇은 LOD로 lavapipe 0.75초,
브라우저 50초에서 3.6초가 되었다. 리뷰 후 나선 리본의 넓은 면이 축 바깥을 향하도록 고치고 잔기당 단면을 12각 9개로 늘렸다.
실제 1URN 장면(117잔기)의 첫 프레임은 lavapipe 0.60초, 브라우저 1.60초로 분자(0.66초, 1.48초)와 비슷하고, 100,035잔기에서는
lavapipe 0.77초, 브라우저 3.72초로 분자(1.32초, 3.69초)와 같은 범위다.

값 라벨(#626)은 막대 모듈의 진입점 하나가 라벨 종류(막대, 박스, 레이더, 범위 막대)를 실행 중에 분기해서 모든 라벨
파이프라인이 네 종류의 배치를 다 컴파일했다. full 세트에서 `vs_value_label`은 `data_to_ndc`를 12번, 선택 상자와 픽
커널은 9번 인라인했고, 정점 진입점마다 범위 막대 전용 코드도 들어 있었다. 이제 종류마다 정점, 선택 상자, 픽 진입점을
따로 두고 차트가 그리는 종류의 파이프라인과 커널만 만든다. 그리기와 픽은 바꾸기 전 진입점과 바이트 단위로 같다.
레이더 라벨 차트의 첫 프레임은 lavapipe에서 5.18초에서 2.47초, Chromium + SwiftShader에서 13.15초에서 6.03초가
되었고 첫 픽은 3.37초에서 1.46초가 되었다. 대조군(라벨 없는 레이더)은 편차 안에 있다. 브라우저에서 막대 차트의 첫 픽은
0.60초에서 1.49초로 늘었는데, 첫 프레임이 짧아져 픽 커널 워밍업이 아직 끝나지 않았기 때문이다. 시리즈를 넣은 때부터
첫 픽 응답까지는 6.03초에서 3.55초로 줄었다.

#620에서는 셰이더 조각(fragment)을 바이너리에 한 번만 두었다. 예전에는 모듈마다 `concat!`으로 조각을 이어 붙인
문자열을 따로 만들어서 공통 조각이 모듈 수만큼 들어갔다(`projection.wgsl` 약 200번). 이제 조각 텍스트는 `static` 표
하나에만 있고, 모듈은 셰이더 모듈을 만들 때 조각을 한 번 이어 붙인다. 결과 셰이더는 바이트 단위로 같다.
`figgy.wasm`은 36.2 MB에서 18.7 MB로, gzip 기준 11.0 MB에서 6.0 MB로 줄었다. 이어 붙이는 비용은 모듈 전체에
0.5–2.5 ms이며, 첫 프레임과 첫 픽은 측정 편차 안에 있다.

데이터 셰이더 모듈 9개(line, scatter, errorbar, bar, field, 벡터 4종)는 `Renderer`를 만들 때 한꺼번에 컴파일하지 않고, 파이프라인이 처음 그 모듈을 읽을 때 컴파일한다(#692). Apple M4에서 첫 `Renderer::try_new`가 25.9 ms에서 0.5 ms로 줄었다. 대신 픽을 켤 때 픽 커널이 쓰는 모듈 4개를 컴파일해서 2.4 ms에서 20.1 ms가 되었다. 둘을 합치면 28 ms에서 21 ms다. WGSL, 파이프라인 서술자, 바인드 그룹 레이아웃, 예열 계약은 그대로이고, lavapipe 장면 측정의 시간 차이는 편차 안이며 첫 프레임 뒤 최대 메모리는 17–24 MiB 줄었다.

#630에서는 모든 풀 컬럼과 스트리밍 버퍼의 컬럼 앞에 16바이트 헤더 `[레인 워드 수, 0, 값 개수, 0]`를 두고, 저장 버퍼를 읽는 셰이더가 새 조각 `column_lanes.wgsl`로 헤더를 읽어 값을 읽는다. 이번 변경은 아직 모든 컬럼을 2워드 `(hi, lo)`로 쓰므로 픽셀과 픽은 같고, 파이프라인 수도 변하지 않는다. 같은 컬럼의 값을 여러 번 읽는 자리(필드 축 검색, 쌍선형 셀, 삼각형 꼭짓점, 막대 엔벌로프 루프)는 헤더를 컬럼당 한 번만 읽고, 두 번째 레인은 `select` 대신 비트 마스크로 남긴다. 그 결과 lavapipe 히트맵 첫 픽의 차이(+0.28초, 이어서 +0.15초)가 사라졌다. 모듈은 1.7–4.8 KB 커졌고, lavapipe와 Chromium + SwiftShader의 시간은 모두 편차 안에 있다. 최대 메모리는 최대 5 MiB 늘었다.

#630의 두 번째 단계에서는 풀 열을 정점 버퍼로 읽는 파이프라인(선, 면적, 산점도, 오차 막대, 줄기, 히스토그램과 그
삼원·3D·선택 고리 형태, 스케치·은하수·별자리 스타일)이 슬롯별 레인 마스크를 받는다. 4바이트 한 레인 열은 같은
두 성분 입력에 `Float32`나 `Uint32`로 묶이고 WebGPU가 빈 성분을 0으로 채우므로 WGSL은 바뀌지 않는다. 종류마다 쌍
파이프라인과 지연 생성 변형 표를 두고, 없는 변형은 빌드 뒤에 만들어 그 프레임의 레이어를 한 번 더 만든다. 이
변경은 아직 쌍 열만 쓰므로 변형은 하나도 만들어지지 않고 픽셀과 픽은 같다. lavapipe와 브라우저의 시간은 모두
측정 범위 안이고, 릴리스 wasm은 40 KB 늘었다.

#630의 세 번째 단계에서는 f32 컬럼(`ColumnLanes::Single`)과 가변 길이 오프셋·삼각형 인덱스 레인을 풀에 값당 4바이트로
저장한다. f64 컬럼은 값이 f32로 정확해도 8바이트 `(hi, lo)` 쌍을 유지한다. 단일 레인 컬럼은 풀에 놓일 모양 그대로
스테이징해 한 번 복사하므로 #317의 확장 컴퓨트 패스와 `column_expand.wgsl`(1,386바이트, 컴퓨트 파이프라인 1개)을 없앴다.
예열 계약은 253개에서 278개가 되었다(정점 버퍼 종류 13개의 전부-f32 변형 × 샘플 수 1과 4, 확장 파이프라인 −1). 이
변형은 전체 예열만 만들고, 브라우저의 백그라운드 컴파일 큐와 기능별 준비는 4바이트 정점 버퍼가 있는 서술자를 건너뛴다.
f64·f32·혼합으로 등록한 같은 값은 9개 장면에서 1x·2x 픽셀과 픽이 바이트 단위로 같다. 풀 크기는 lavapipe 장면에서 147 KiB가
82 KiB(f32), 122 KiB(혼합)가 되었고, 브라우저 100만 점 선은 15.3 MiB가 7.6 MiB가 되었다. f64 차트의 시간은 편차 안에
있다. f32 차트는 첫 프레임에서 변형을 만든다. 브라우저 xy 첫 프레임은 5회 측정에서 0.19–0.27초 늘어 보였지만 15회씩 다시
재니 1.85초와 1.88초로 차이가 없었다. 변형을 백그라운드 큐에서 컴파일하는 세 방법(렌더러 생성 때, 프레임이 요청할 때,
첫 f32 컬럼 등록 때)도 재 봤지만 모두 다음 프레임이나 첫 프레임이 더 느려서 채택하지 않았다. 매 호출마다 파이프라인
세트를 새로 만드는 내보내기의 나중 프레임은 lavapipe에서 약 0.05초 늘었다.

지도(#699)의 `map` 기능은 기본으로 꺼져 있다. 이 기능은 WGSL 모듈 `map` 하나(9,051바이트)와 채우기·선·점 파이프라인을
추가한다. 파이프라인은 지도 차트를 등록할 때만 만들며, 대상 표본 수용과 내보내기용 4x를 합쳐 6개다. 기존 모듈과 파이프라인은
바뀌지 않는다. 모듈 컴파일은 lavapipe에서 12.3 ms, SwiftShader에서 4.6 ms 걸린다. 파이프라인 하나는 lavapipe에서 3.4~7.2 ms,
SwiftShader에서 8.3~19.9 ms 걸린다. lavapipe의 1920 × 1080 비행 벤치마크에서 국가 경계 프레임 중앙값은 20.3 ms이고,
`prepare` 중앙값은 0.2 ms다.

지도 외곽선과 반투명 선 이음매(#699): 같은 레이어의 선 스타일로 채우기의 외곽선을 그리며, 외곽선은 채우기 정점을 그대로 쓴다.
반투명 선은 연속한 두 선분이 겹치는 이음매 픽셀을 한 선분에만 그린다. 선 파이프라인 컴파일은 SwiftShader에서 약 12 ms(1x)와
9 ms(4x) 늘었고, lavapipe에서 1~4 ms 늘었다. 지도 차트를 처음 등록할 때 한 번만 든다. 불투명 도로 프레임은 변경 전과 같고, 국가
외곽선은 lavapipe에서 프레임당 약 22 ms가 든다.

#603에서는 주석 레이어를 CPU 래스터 두 장 대신 GPU 마크로 그린다. 새 모듈 `annotation marks`(4,446바이트)와 대상 형식·샘플 수마다 파이프라인 하나가 생기며, 대상에 주석을 처음 그리는 프레임이 만든다. 컴파일은 대상마다 한 번, lavapipe 모듈 0.7 ms + 파이프라인 2.3 ms, SwiftShader 1.5 + 12.9 ms다. 1920 × 1080, 주석 60개의 팬에서 레이어 비용은 프레임당 26.3 ms에서 7.3 ms로 줄었고(lavapipe), 최대 RSS는 257에서 247 MiB로 줄었다. 주석이 있는 첫 프레임은 약 12 ms 늘었다.

같은 모듈의 `edge_cover`는 이제 픽셀 오른쪽이나 왼쪽에 통째로 있는 모서리 조각을 나눗셈 없이 1이나 0으로 처리하고, 나머지 경우는 양수 폭으로 나눈다. Metal에서 점선 점 하나 아래 한 줄이 타일 끝까지 번지던 문제(`decoration_oracle`, annotation_5 2x)가 없어졌다. 모듈은 4,446에서 4,811바이트가 되었고, 컴파일 시간 차이는 lavapipe와 SwiftShader 모두 측정 오차 안이다.

## Web Mercator low lanes joined last (#699)

`merc_delta` (`probability.wgsl`) no longer adds a latitude's two lanes
before the Mercator steps. The high lanes' difference drives the series and
`atanh`, and the low lanes' difference is added at the end through the slope
`1 / cos φ`. The old sum, `fma(1.0, v.hi − min_hi, v.lo − min_lo)`, could be
reassociated by an HLSL compiler (refactoring is allowed unless a value is
`precise`), which rounds the low lane to the latitude's ulp. WARP (DX12)
drew `web_mercator_axis_places_points_at_every_zoom` 0.68 px off at zoom 14
and 63.7° (full CI on cef1f970). Writing the reassociated sum into the
shader reproduces the same case on lavapipe (0.78 px). No pipeline, bind
group layout or entry point changes, and the prewarm contract is unchanged.

WGSL bytes: every full-set module that places data grows by 812 bytes
(scatter 97,002 → 97,814; bar 295,575 → 296,387), most of it the comment.
The basic set is unchanged.

Measured on 2026-12-23 as in "Web Mercator axis (#699)". Before is
integration/0.20 at cef1f970, after is the same with this change, with
before and after alternating, median (min–max).

lavapipe, 6 runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Web Mercator, before | 0.48 s (0.42–0.50) | 0.36 s (0.34–0.47) | 0.80 s (0.65–0.98) | 211 MiB (210–212) |
| Web Mercator, after | 0.44 s (0.41–0.48) | 0.37 s (0.34–0.47) | 0.82 s (0.62–0.94) | 211 MiB (211–212) |
| Probability, before | 0.46 s (0.42–0.55) | 0.38 s (0.33–0.43) | 0.69 s (0.65–1.01) | 211 MiB (210–212) |
| Probability, after | 0.44 s (0.40–0.53) | 0.39 s (0.34–0.46) | 0.88 s (0.67–1.13) | 212 MiB (210–212) |

Chromium + SwiftShader, 3 runs a side for Web Mercator and 6 for
probability:

| Scene | First frame | Later frame | Picker warm-up | First pick | GPU process peak |
|---|---:|---:|---:|---:|---:|
| Web Mercator, before | 1270 ms (1016–1308) | 123 ms (120–128) | 761 ms (632–942) | 684 ms (609–706) | 460 MiB (459–471) |
| Web Mercator, after | 1059 ms (1003–1377) | 124 ms (115–136) | 641 ms (552–936) | 581 ms (562–830) | 465 MiB (460–469) |
| Probability, before | 1163 ms (999–1299) | 132 ms (106–175) | 784 ms (570–2264) | 675 ms (200–754) | 467 MiB (449–469) |
| Probability, after | 1256 ms (1098–1430) | 139 ms (104–179) | 997 ms (657–1746) | 741 ms (172–785) | 465 MiB (439–468) |

Every difference is inside the spread. A first SwiftShader batch that ran
every "after" before every "before" showed later frames about 30 ms slower
after in both scenes. Probability never runs the changed code, and with the
order alternated the gap went both ways.

## Map link stretch (#699)

Phase 4 lets a chart stretch a linked map vertically. The map's globals
already had a spare lane: `widen.z` now carries the y/x ratio (1 unless a
link stretches the map), and `map_vertex` scales the tile size by it. The
`map` module grows from 19,840 to 20,110 bytes, all of it comments and the
one multiply. No pipeline, bind group layout or entry point changes; the
prewarm contract changes only in the map module's source hash.

Before is integration/0.20 at 106417cc, after is the same with this
change. Lavapipe from `all_shader_compilation_times_and_entry_coverage`,
six runs a side alternating, shader cache off; SwiftShader from
`ci/shader_compile.cjs` over the map module and its 15 pipelines, three
runs a side alternating. Median (min–max):

| Item | lavapipe, before | lavapipe, after | SwiftShader, before | SwiftShader, after |
|---|---:|---:|---:|---:|
| Module `map` | 13.9 ms (12.6–17.3) | 13.1 ms (11.8–13.9) | 6.5 ms (6.4–23.2) | 7.6 ms (5.4–9.0) |
| All 15 map pipelines | 117.9 ms (108.0–144.6) | 120.6 ms (102.1–125.2) | 354.6 ms (316.2–421.0) | 370.0 ms (358.5–400.1) |

Frames, from `map_bench` on lavapipe at 1920×1080, alternating the two
builds, median of three runs:

| Archive | Frame median, before | after | Prepare median, before | after | First frame, before | after | Peak RSS, before | after |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Countries | 34.3 ms (33.6–34.5) | 34.5 ms (33.3–35.9) | 0.198 ms | 0.203 ms | 0.232 s | 0.232 s | 203 MiB | 204 MiB |
| Roads | 64.5 ms (58.2–67.8) | 61.3 ms (61.1–67.3) | 0.202 ms | 0.205 ms | 0.389 s | 0.398 s | 277 MiB | 278 MiB |
| Places | 6.8 ms (5.8–7.0) | 6.7 ms (6.5–6.8) | 0.148 ms | 0.164 ms | 0.189 s | 0.178 s | 155 MiB | 156 MiB |

Everything is within the runs' spread. First picks (13.1/12.8, 9.3/8.2
and 6.9/7.3 ms, with one 66.6 ms outlier in the first after run of
countries) and later picks (1.0/0.95, 2.6/2.7 and 0.44/0.42 ms) are
unchanged.

## Web Mercator span joined by a ratio (#699)

`merc_range` (`probability.wgsl`) computes a Web Mercator axis' span for
`merc_data_t` and `merc_inverse` as `high · (1 + low / high)`, where it was
`fma(1.0, max_hi − min_hi, max_lo − min_lo)`. A compiler may regroup that
sum so the low lanes round away; near a pole at deep zoom the span is a few
hundred ulps of the latitude, and WARP (DX12) drew points 1.31 px off at
zoom 17 and 78.2° after #735. No pipeline, bind group layout or entry point
changes, and the prewarm contract is unchanged.

WGSL bytes: every full-set module that places data grows by 820 bytes
(scatter 97,814 → 98,634; bar 296,387 → 297,207), most of it the comment.
The basic set is unchanged.

Measured on 2026-12-23 as in "Web Mercator axis (#699)". Before is
integration/0.20 at 106417cc, after is the same with this change, with
before and after alternating, median (min–max).

lavapipe, 6 runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Web Mercator, before | 0.55 s (0.44–0.58) | 0.43 s (0.33–0.51) | 0.85 s (0.65–1.25) | 212 MiB (211–212) |
| Web Mercator, after | 0.49 s (0.45–0.78) | 0.44 s (0.38–0.52) | 0.79 s (0.63–1.05) | 212 MiB (211–212) |
| Probability, before | 0.49 s (0.45–0.59) | 0.42 s (0.38–0.59) | 0.78 s (0.67–1.11) | 212 MiB (210–212) |
| Probability, after | 0.51 s (0.47–0.54) | 0.42 s (0.34–0.47) | 0.76 s (0.66–1.17) | 212 MiB (210–212) |

Chromium + SwiftShader, 6 runs a side for Web Mercator and 3 for
probability:

| Scene | First frame | Later frame | Picker warm-up | First pick | GPU process peak |
|---|---:|---:|---:|---:|---:|
| Web Mercator, before | 1174 ms (1136–1443) | 142 ms (123–210) | 732 ms (648–918) | 692 ms (583–732) | 465 MiB (463–482) |
| Web Mercator, after | 1223 ms (1146–1267) | 144 ms (130–173) | 723 ms (650–822) | 651 ms (547–770) | 468 MiB (458–475) |
| Probability, before | 1256 ms (1210–1275) | 166 ms (146–187) | 692 ms (672–758) | 617 ms (607–637) | 476 MiB (468–481) |
| Probability, after | 1249 ms (1204–1301) | 135 ms (113–160) | 726 ms (694–870) | 709 ms (709–824) | 476 MiB (469–476) |

Every difference is inside the spread. The first three SwiftShader runs
of the Web Mercator scene put every "after" first frame above every
"before" (1168–1256 against 1136–1156 ms); three more, in the opposite
order, did not (1146–1267 against 1192–1443 ms), and the probability
scene, which compiles the same modules, shows no change.

## Vector data marks (#752)

The SVG export with `VectorData::Marks` places and styles every marker on
the GPU with a compute entry, `vector_emit_markers` (`scatter_emit.wgsl`),
assembled with the scatter module's own functions. So that the emit module
carries no draw entry, the scatter module's 27 vertex and fragment entries
move, unchanged, from `scatter_columnar.wgsl` to a fragment of their own,
`scatter_entry.wgsl`, spliced after it: the draw module holds the same
declarations in another order, plus the new fragment's header comment.
No draw binding, bind group layout, uniform, lane or pipeline changes;
the prewarm contract is regenerated for the scatter module's new source
keys and lists the emit pipeline. The emit adds one compute pipeline per
shader set, created by the first export with marks and never prewarmed.
Its group 3 is its own layout: the value map's two buffers, the pool as
one storage binding, the output and the parameters.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Scatter (`SCATTER_SHADER_BY_SET`), WGSL bytes | 81,844 | 82,128 | 99,235 | 99,519 |
| Marker emit (`SCATTER_EMIT_SHADER_BY_SET`), WGSL bytes | – | 78,045 | – | 95,436 |

The sizes are on integration/0.20 at c551de78, which brought the marker
anti-aliasing floor (#751, below) into both modules; this change still
adds 284 bytes to the scatter module, as it did on 9dc498de. The timings
below were taken on 9dc498de: the merge changes no line of this change's
draw path, and the floor's cost is measured in its own section.

Scenes `points-linear` (basic set) and `points-probability` (full set) of
`crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`: 1,000 markers, as for #699. The
lavapipe scenes now also time two SVG exports with marks after the first
pick. Before is integration/0.20 at 9dc498de; after is this change. Runs
alternate before and after, each in a fresh process or browser (lavapipe,
Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed
Chromium with SwiftShader under Xvfb, 800 × 500, the GPU process's peak
RSS sampled every 0.1 s). Medians (min–max). Measured on 2026-12-24.

lavapipe, six runs each:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Points, linear, before | 0.32 s (0.29–0.41) | 0.25 s (0.22–0.33) | 0.34 s (0.30–0.53) | 123 MiB (122–124) |
| Points, linear, after | 0.34 s (0.30–0.39) | 0.31 s (0.23–0.34) | 0.47 s (0.33–0.58) | 124 MiB (122–125) |
| Points, probability, before | 0.50 s (0.39–0.58) | 0.42 s (0.33–0.53) | 0.76 s (0.57–1.09) | 128 MiB (126–128) |
| Points, probability, after | 0.51 s (0.39–0.57) | 0.40 s (0.33–0.50) | 0.68 s (0.55–1.25) | 128 MiB (127–129) |

Every median lies inside the other's range. The process's peak at the end
of a run grows by 14–24 MiB after the change (linear 160 → 183 MiB,
probability 189 → 203 MiB): the after runs end with the two SVG exports
with marks, which compile the emit and hold the two 4 MiB chunk buffers.

The SVG export with marks, lavapipe, three runs (after only; the first
export compiles the emit, the later reuses it):

| Scene | First SVG export | Later SVG export |
|---|---:|---:|
| Points, linear | 0.29 s (0.29–0.30) | 0.06 s (0.05–0.06) |
| Points, probability | 0.47 s (0.46–0.48) | 0.07 s (0.06–0.07) |

Chromium + SwiftShader (linear eight runs each, probability three):

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Points, linear, before | 0.62 s (0.54–0.69) | 0.15 s (0.11–0.18) | 0.30 s (0.24–0.40) | 363 MiB (359–366) |
| Points, linear, after | 0.66 s (0.58–0.76) | 0.15 s (0.13–0.22) | 0.31 s (0.28–0.38) | 361 MiB (349–367) |
| Points, probability, before | 0.94 s (0.92–1.09) | 0.14 s (0.12–0.16) | 0.45 s (0.42–0.76) | 464 MiB (463–469) |
| Points, probability, after | 0.97 s (0.92–1.03) | 0.14 s (0.13–0.18) | 0.49 s (0.45–0.60) | 457 MiB (456–478) |

The first three linear runs put the after first frame at 0.69–0.76 s
against 0.61–0.69 s; five more of each (eight in all) overlap fully, and
every median lies inside the other's range.

The emit's own compile, from the compilation capture
(`all_shader_compilation_times_and_entry_coverage`) and
`ci/shader_compile.cjs` on Chromium with SwiftShader (three runs):

| Emit | Module, lavapipe | Pipeline, lavapipe | Module, SwiftShader | Pipeline, SwiftShader |
|---|---:|---:|---:|---:|
| Basic set | 7 ms | 51 ms | 17 ms (17–26) | 315 ms (293–432) |
| Full set | 12 ms | 78 ms | 20 ms (20–23) | 533 ms (503–607) |

A first build of the emit stored its record words through `bitcast<f32>`
of constants such as `0xffffffffu`, NaN patterns, which Tint refuses as a
constant expression ("value -nan cannot be represented as 'f32'") while
naga and lavapipe accept them. The output is now an array of words: floats
are stored by their bits (`bitcast<u32>`) and slot words directly.

## Marker anti-aliasing floor (#751)

The marker fragments (`precise_marker_alpha`, `mapped_marker_alpha`,
`fs_sketch`, the box plot's markers and the violin's points) take their
anti-aliasing width as `max(fwidth(d), MARKER_AA_MIN_PX)`, a new 0.5 px
constant in `marker.wgsl`, where they took `fwidth(d)`. SwiftShader's
coarse derivatives read `fwidth(d)` as exactly zero in a 2x2 block across
a square's diagonal, and `smoothstep` with equal edges drew no coverage
there. No binding, bind group layout, entry point or pipeline is added or
removed: the pipeline count is unchanged. The prewarm contract is
regenerated (only the changed modules' source keys move).

WGSL bytes of the assembled modules that change (the others are
unchanged):

| Module | Basic set | Full set |
|---|---:|---:|
| `scatter` | 81,243 → 81,844 | 98,634 → 99,235 |
| `bar` | 279,816 → 280,394 | 297,207 → 297,785 |
| `pick_marker` | 113,941 → 114,473 | 131,332 → 131,864 |
| `pick_marker_line` | 158,282 → 158,814 | 175,673 → 176,205 |

The pick modules gain only the constant and its comment, which they do
not use.

Scenes: `points-linear` (1,000 markers, the scatter module) and `candles`
(the bar module) of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`. Before is integration/0.20 at
9dc498de with its own contract; after is this change. Measured on
2026-12-24 as in "Web Mercator axis (#699)" (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360, each run in a fresh
process; headed Chromium 159 with SwiftShader under Xvfb, the GPU
process's peak RSS sampled every 0.1 s, each run in a fresh browser),
before and after alternating, median (min–max).

lavapipe, 3 runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Points, before | 0.33 s (0.28–0.33) | 0.23 s (0.22–0.25) | 0.33 s (0.29–0.51) | 161 MiB (159–161) |
| Points, after | 0.28 s (0.27–0.28) | 0.23 s (0.23–0.30) | 0.36 s (0.32–0.55) | 161 MiB (160–162) |
| Candles, before | 0.72 s (0.70–0.73) | 0.64 s (0.59–0.65) | 0.43 s (0.34–0.47) | 167 MiB (167–169) |
| Candles, after | 0.64 s (0.58–0.70) | 0.60 s (0.58–0.72) | 0.45 s (0.34–0.47) | 168 MiB (167–168) |

Chromium + SwiftShader, 6 runs a side:

| Scene | First frame | Later frame | Picker warm-up | First pick | GPU process peak |
|---|---:|---:|---:|---:|---:|
| Points, before | 807 ms (745–884) | 174 ms (131–250) | 12 ms (5–17) | 384 ms (323–432) | 364 MiB (356–365) |
| Points, after | 742 ms (713–875) | 157 ms (145–180) | 10 ms (6–14) | 378 ms (265–437) | 366 MiB (362–369) |
| Candles, before | 1727 ms (1467–2116) | 227 ms (149–285) | 11 ms (6–16) | 672 ms (470–930) | 398 MiB (397–399) |
| Candles, after | 1672 ms (1466–2290) | 203 ms (171–281) | 10 ms (9–13) | 719 ms (514–858) | 397 MiB (396–402) |

Every median is inside the other side's range. The first three browser
runs of each side put the candles' first pick at 857 against 560 ms and
the points' GPU peak at 368 against 365 MiB with ranges apart; three more
runs, in the opposite order, closed both gaps. The candles' first pick
falls in two groups (about 510 and about 860 ms) on both sides.

### The picked box and violin point's ring (#751, follow-up in #754)

The selection ring of a picked raw box or violin point
(`fs_box_point_selection`) floored its anti-aliasing width at `1e-4`
where every other marker ring and fill now uses `MARKER_AA_MIN_PX`. With
a floor above zero its edges were never equal, so it drew no hole, but its
corner pixels on a square's diagonal were hard where the fill's are
smoothed. It now takes `max(fwidth(d), MARKER_AA_MIN_PX)`. Only the `bar`
module changes, by 12 bytes in each set (basic 280,394 → 280,406, full
297,785 → 297,797); no binding, layout, entry point or pipeline changes,
and the pipeline count is the same. The prewarm contract is regenerated.

Scene `candles` (the bar module), before is 786bd9b3 (#754 before this
change), after is this change, measured on 2026-12-24 as above.

lavapipe, 3 runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Candles, before | 0.66 s (0.64–0.68) | 0.56 s (0.55–0.56) | 0.37 s (0.34–0.38) | 167 MiB (166–167) |
| Candles, after | 0.62 s (0.61–0.65) | 0.54 s (0.52–0.54) | 0.34 s (0.33–0.35) | 166 MiB (166–167) |

Chromium + SwiftShader, 6 runs a side (three in each order; the GPU
process's peak was not sampled this time, the lavapipe peak stands in):

| Scene | First frame | Later frame | Picker warm-up | First pick |
|---|---:|---:|---:|---:|
| Candles, before | 1534 ms (1235–1718) | 249 ms (182–294) | 10 ms (8–15) | 402 ms (344–683) |
| Candles, after | 1611 ms (1336–1899) | 196 ms (188–297) | 11 ms (8–13) | 420 ms (310–495) |

Every median is inside the other side's range.

## Vector data marks, phase 2 (#752)

Lines, area fills, error bars and stems in the SVG export with
`VectorData::Marks`. As for the markers, each emit runs in the module of its
draw without the draw's entries: the line and error-bar modules' 17 and 10
vertex and fragment entries move, unchanged, from `line_columnar.wgsl` and
`errorbar_columnar.wgsl` to `line_entry.wgsl` and `errorbar_entry.wgsl`,
spliced after them, so the draw modules hold the same declarations in
another order plus the new fragments' header comments. No draw binding,
bind group layout, uniform, lane or pipeline changes; the prewarm contract
is regenerated for the new source keys and lists the emit pipelines. Two
emit modules join the marker emit: `line_emit.wgsl` (`vector_emit_line_pieces`,
`vector_emit_area_pieces`) and `errorbar_emit.wgsl` (`vector_emit_errorbars`,
`vector_emit_stems`). The three share `common/vector_emit.wgsl` (bindings,
parameters, record writers) and one pipeline layout, whose group 3 gains
binding 5, a dashed line's arc pairs. Each emit module is compiled by the
first export with marks whose layers need it, never prewarmed.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Line (`LINE_SHADER_BY_SET`), WGSL bytes | 113,781 | 114,188 | 131,172 | 131,579 |
| Error bar (`ERRORBAR_SHADER_BY_SET`), WGSL bytes | 53,580 | 53,986 | 70,971 | 71,377 |
| Scatter (`SCATTER_SHADER_BY_SET`), WGSL bytes | 82,128 | 82,128 | 99,519 | 99,519 |
| Marker emit (`SCATTER_EMIT_SHADER_BY_SET`), WGSL bytes | 78,045 | 81,049 | 95,436 | 98,440 |
| Line emit (`LINE_EMIT_SHADER_BY_SET`), WGSL bytes | – | 86,670 | – | 104,061 |
| Error bar emit (`ERRORBAR_EMIT_SHADER_BY_SET`), WGSL bytes | – | 55,732 | – | 73,123 |

Before is the phase 1 branch at 3c343b26 (integration/0.20 at c551de78 with
#755); after is this change. The marker emit grows by the shared fragment's
text; its entry is unchanged.

Scene `xy-linear` (basic set) and `xy-probability` (full set) of
`crates/renderer/tests/value_label_measure.rs`, new in this change, are the
web timing's `xy` scene: 4,096 samples drawn as a line filled to a baseline,
filled-circle markers and y error bars. The lavapipe runs also time two SVG
exports with marks after the first pick (after only: before refuses lines).
Runs alternate before and after, each in a fresh process or browser
(lavapipe, Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release,
480 × 360; headed Chromium with SwiftShader under Xvfb, 800 × 500, the GPU
process's peak RSS sampled every 0.1 s). Medians (min–max). Measured on
2026-12-24.

lavapipe, six runs each:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| xy, linear, before | 0.93 s (0.83–1.05) | 0.90 s (0.71–0.95) | 0.48 s (0.35–0.97) | 144 MiB (143–144) |
| xy, linear, after | 1.06 s (0.89–1.09) | 0.91 s (0.85–1.01) | 0.44 s (0.43–0.97) | 143 MiB (143–144) |
| xy, probability, before | 2.46 s (2.17–3.25) | 2.41 s (2.04–2.62) | 0.84 s (0.73–2.47) | 168 MiB (164–168) |
| xy, probability, after | 2.37 s (2.07–2.75) | 2.47 s (2.25–2.56) | 0.76 s (0.71–3.10) | 168 MiB (164–168) |

Every median lies inside the other's range. The process's peak at the end
of a run grows after the change (linear 179 → 207 MiB, probability 218 →
272 MiB): the after runs end with the two SVG exports with marks, which
compile three emit modules and hold the two 4 MiB chunk buffers.

The SVG export with marks of the `xy` scenes, lavapipe, six runs (the first
export compiles the marker, line and error bar emits, the later reuses
them):

| Scene | First SVG export | Later SVG export |
|---|---:|---:|
| xy, linear | 0.92 s (0.76–1.02) | 0.15 s (0.14–0.17) |
| xy, probability | 3.36 s (2.95–4.09) | 0.35 s (0.31–0.38) |

The emit pipelines' creation, one run of the compile coverage capture on
lavapipe (module, then each entry):

| Emit | Basic | Full |
|---|---:|---:|
| Marker module, `vector_emit_markers` | 9 ms, 56 ms | 12 ms, 117 ms |
| Line module, `vector_emit_line_pieces`, `vector_emit_area_pieces` | 9 ms, 39 ms, 24 ms | 9 ms, 92 ms, 132 ms |
| Error bar module, `vector_emit_errorbars`, `vector_emit_stems` | 6 ms, 17 ms, 14 ms | 9 ms, 57 ms, 68 ms |

Chromium + SwiftShader, `ci/shader_compile.cjs` over the 106 captured
pipelines of the line, error-bar and emit modules, three runs, no shader
error; the emit pipelines (median, min–max):

| Entry | Basic | Full |
|---|---:|---:|
| `vector_emit_markers` | 473 ms (352–474) | 691 ms (579–809) |
| `vector_emit_line_pieces` | 251 ms (229–278) | 1,386 ms (1,186–1,520) |
| `vector_emit_area_pieces` | 186 ms (185–219) | 1,588 ms (1,529–2,091) |
| `vector_emit_errorbars` | 192 ms (170–192) | 1,139 ms (1,082–1,140) |
| `vector_emit_stems` | 100 ms (96–137) | 956 ms (693–1,150) |

The full set's emits are compiled only by a marks export of a chart with an
axis break or a probability axis, once per renderer; a marks export of an
xy series with every part there costs about 5.8 s of compilation on
SwiftShader the first time, and nothing a draw does waits for it.

Chromium + SwiftShader, the web timing's `xy` scene
(`crates/web/tests/value_label_timing.rs`), six runs each (three, then three
more because the later frame's first three medians fell outside each
other's ranges):

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| xy, before | 1.66 s (1.38–1.90) | 0.68 s (0.59–0.90) | 1.00 s (0.92–1.25) | 353 MiB (348–358) |
| xy, after | 1.72 s (1.53–1.99) | 0.71 s (0.68–0.76) | 1.02 s (0.96–1.07) | 353 MiB (351–358) |

Every median lies inside the other's range.

## Vector data marks, phase 3 (#752)

Histograms, category bars and range bars in the SVG export with
`VectorData::Marks`. As for the earlier phases, the emit runs in the module
of its draw without the draw's entries: the bar module's entry points move,
unchanged, from `bar_columnar.wgsl`, `category_bars.wgsl`,
`range_bars.wgsl` and `box_plot.wgsl` to `bar_entry.wgsl` (11),
`category_bars_entry.wgsl` (5), `range_bars_entry.wgsl` (5) and
`box_plot_entry.wgsl` (5), each spliced right after its source. The draw's
vertex stages now call five functions the emit calls too
(`bar_quad`, `bar_quad_corner`, `bar_envelope_quad`, `bar_selection_quad`
and `range_body_progress`), with the same placement.
No draw binding, bind group layout, uniform, lane or pipeline changes; the
prewarm contract is regenerated for the new source keys and lists the emit
pipelines. The bar emit module (`bar_emit.wgsl`, seven entries) splices the
bar module's functions with `common/vector_emit.wgsl` and leaves out the
violins, range links and value labels. Its pipeline layout is the draw's
groups 0 to 2 and a group 3 of its own (the envelope's bindings, the
output, the parameters, the category group's bindings and, at 12, a
highlight's ring style). It is compiled by the first export with marks
whose layers need it, never prewarmed.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Bar (`BAR_SHADER_BY_SET`), WGSL bytes | 280,406 | 283,579 | 297,797 | 300,970 |
| Bar emit (`BAR_EMIT_SHADER_BY_SET`), WGSL bytes | – | 177,973 | – | 195,364 |
| Marker, line and error bar emits | unchanged | unchanged | unchanged | unchanged |

Before is integration/0.20 at 3dee44a7 (#759); after is this change. The
bar module grows by 3,173 bytes: the entry fragments' header comments and
the five shared functions' signatures and comments.

Scenes of `crates/renderer/tests/value_label_measure.rs`: `bars-flat` (new:
two grouped flat category bar series over three categories, rounded corners
and an outline, no labels), `histogram-bins` (new: 256 bordered bins) and
`candles` (64 range bars with whiskers). The after runs also time two SVG
exports with marks after the first pick (`FIGGY_MEASURE_MARKS`; before
refuses bars). Runs alternate before and after, each in a fresh process
(lavapipe, Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release,
480 × 360). Medians (min–max) of six runs, measured on 2026-12-25.

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| bars-flat, before | 0.434 s (0.431–0.444) | 0.386 s (0.377–0.394) | 0.281 s (0.277–0.284) | 137 MiB (135–137) |
| bars-flat, after | 0.436 s (0.430–0.451) | 0.385 s (0.382–0.389) | 0.281 s (0.276–0.322) | 137 MiB (136–137) |
| histogram-bins, before | 0.311 s (0.306–0.316) | 0.263 s (0.260–0.265) | 0.215 s (0.214–0.220) | 129 MiB (128–129) |
| histogram-bins, after | 0.314 s (0.305–0.331) | 0.264 s (0.259–0.277) | 0.217 s (0.214–0.312) | 129 MiB (129–129) |
| candles, before | 0.482 s (0.475–0.539) | 0.426 s (0.425–0.432) | 0.265 s (0.262–0.282) | 139 MiB (139–140) |
| candles, after | 0.477 s (0.471–0.487) | 0.428 s (0.425–0.449) | 0.266 s (0.266–0.272) | 139 MiB (139–140) |

Every median lies inside the other's range. The process's peak at the end
of a run grows after the change (bars-flat 167 → 188 MiB, histogram-bins
156 → 174 MiB, candles 167 → 189 MiB): the after runs end with the two SVG
exports with marks, which compile the bar emit and hold the two 4 MiB
chunk buffers.

The SVG export with marks, lavapipe, six runs (the first compiles the bar
emit, the later reuses it):

| Scene | First SVG export | Later SVG export |
|---|---:|---:|
| bars-flat | 0.280 s (0.275–0.300) | 0.068 s (0.066–0.069) |
| histogram-bins | 0.283 s (0.272–0.294) | 0.093 s (0.092–0.099) |
| candles | 0.369 s (0.367–0.374) | 0.078 s (0.076–0.097) |

The emit pipelines' creation, one run of the compile coverage capture on
lavapipe:

| Emit | Basic | Full |
|---|---:|---:|
| Bar emit module | 13 ms | 14 ms |
| `vector_emit_bars` | 24 ms | 103 ms |
| `vector_emit_bar_envelope` | 16 ms | 54 ms |
| `vector_emit_bar_selection` | 35 ms | 179 ms |
| `vector_emit_category_bars` | 30 ms | 55 ms |
| `vector_emit_category_bar_selection` | 31 ms | 56 ms |
| `vector_emit_range_bars` | 51 ms | 185 ms |
| `vector_emit_range_bar_selection` | 34 ms | 94 ms |

Chromium + SwiftShader, `ci/shader_compile.cjs` over the 164 captured
pipelines of the bar and bar emit modules, three runs, no shader error; the
modules and the emit pipelines (median, min–max):

| Entry | Basic | Full |
|---|---:|---:|
| Bar module | 59 ms (56–74) | 60 ms (59–60) |
| Bar emit module | 34 ms (31–36) | 36 ms (35–37) |
| `vector_emit_bars` | 144 ms (141–146) | 1,501 ms (1,456–1,514) |
| `vector_emit_bar_envelope` | 85 ms (84–87) | 534 ms (525–579) |
| `vector_emit_bar_selection` | 186 ms (184–191) | 2,268 ms (2,265–3,345) |
| `vector_emit_category_bars` | 199 ms (195–204) | 396 ms (389–429) |
| `vector_emit_category_bar_selection` | 205 ms (202–215) | 414 ms (391–522) |
| `vector_emit_range_bars` | 566 ms (510–578) | 2,170 ms (2,000–2,704) |
| `vector_emit_range_bar_selection` | 265 ms (261–275) | 816 ms (776–926) |

The full set's emits are compiled only by a marks export of a chart with an
axis break or a probability axis, once per renderer, and only the entries
its layers use; nothing a draw does waits for them.

Chromium + SwiftShader, the web timing's `bars-labels` and `candles` scenes
(`crates/web/tests/value_label_timing.rs`), which draw with the bar module
(headed Chromium under Xvfb, 800 × 500, the GPU process's peak RSS sampled
every 0.1 s). `bars-labels` six runs each; `candles` twelve (six, then six
more because the first pick's after median fell outside the before range;
both sides' first picks fall in two clusters, near 0.21 s and near 0.45 s):

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| bars-labels, before | 1.34 s (1.14–1.87) | 0.11 s (0.10–0.13) | 0.97 s (0.32–1.09) | 394 MiB (385–396) |
| bars-labels, after | 1.31 s (1.19–1.83) | 0.10 s (0.09–0.15) | 0.96 s (0.36–1.11) | 393 MiB (381–399) |
| candles, before | 1.48 s (1.10–1.71) | 0.15 s (0.14–0.21) | 0.24 s (0.20–0.58) | 384 MiB (381–402) |
| candles, after | 1.49 s (1.09–1.66) | 0.15 s (0.13–0.22) | 0.33 s (0.21–0.60) | 385 MiB (381–400) |

Every median lies inside the other's range.

## Vector data marks, phases 4 and 5 (#752)

Box plots, violins and raw points in the SVG export with
`VectorData::Marks`. The violin and raw point entry points move,
unchanged, from `common/violin.wgsl` to `common/violin_entry.wgsl`,
spliced right after it, so the bar emit can splice the violin functions
without them; the marker outline table and record writers move from
`scatter_emit.wgsl` to `common/marker_emit.wgsl`, which the marker emit and
the bar emit both splice. No draw binding, bind group layout, uniform,
lane or pipeline changes; the prewarm contract is regenerated for the new
source keys and lists the six new emit pipelines. The bar emit gains six
entries (`vector_emit_box_plots`, `vector_emit_box_plot_selection`,
`vector_emit_violins`, `vector_emit_violin_selection`,
`vector_emit_box_points`, `vector_emit_box_point_selection`) on its
existing pipeline layout; a violin or box highlight binds the series' body
style as group 1 (`BarHighlightStyles`). The emit modules are compiled by
the first export with marks whose layers need them, never prewarmed.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Bar (`BAR_SHADER_BY_SET`), WGSL bytes | 283,579 | 283,897 | 300,970 | 301,288 |
| Bar emit (`BAR_EMIT_SHADER_BY_SET`), WGSL bytes | 177,973 | 219,027 | 195,364 | 236,418 |
| Marker emit (`SCATTER_EMIT_SHADER_BY_SET`), WGSL bytes | 81,049 | 82,100 | 98,440 | 99,491 |
| Scatter, line, error bar and their emits | unchanged | unchanged | unchanged | unchanged |

Before is integration/0.20 at ec1e8f8c (#761, #762); after is this change.
The bar module grows by 318 bytes (the entry fragment's header comment);
the marker emit by 1,051 bytes (the shared fragment's header and the two
slot-word helpers the bar emit uses); the bar emit by 41,054 bytes (the
violin functions, the marker outline table and the six entries).

Scenes of `crates/renderer/tests/value_label_measure.rs`: `box-plots`
(new: two flat notched box series over eight categories with means and
outliers) and `violins` (new: split violins over eight categories, each
with its box and 4,000 raw points). Runs alternate before and after, each
in a fresh process (lavapipe, Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`,
release, 480 × 360). Medians (min–max) of three runs, measured on
2026-12-25:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| box-plots, before | 0.560 s (0.554–0.588) | 0.509 s (0.506–0.513) | 0.387 s (0.382–0.390) | 145 MiB (145–145) |
| box-plots, after | 0.563 s (0.553–0.566) | 0.512 s (0.507–0.516) | 0.389 s (0.383–0.390) | 145 MiB (145–145) |
| violins, before | 0.900 s (0.889–0.900) | 0.841 s (0.833–0.852) | 0.813 s (0.802–0.813) | 155 MiB (155–155) |
| violins, after | 0.903 s (0.885–0.908) | 0.851 s (0.834–0.859) | 0.805 s (0.799–0.815) | 155 MiB (155–155) |

Every median lies inside the other's range.

The SVG export with marks, lavapipe, three runs with
`FIGGY_MEASURE_MARKS` (the first compiles the bar emit, the later reuses
it; the violin scene's file holds 4,000 points and 16 violin curves of 127
segments each):

| Scene | First SVG export | Later SVG export |
|---|---:|---:|
| box-plots | 0.597 s (0.593–0.600) | 0.119 s (0.118–0.120) |
| violins | 0.876 s (0.875–0.882) | 0.179 s (0.177–0.180) |

A picked box or violin costs one more pass over the panel's layers per
subset of the earlier highlights its region overlaps (a picked violin and
its box: three passes in all), each pass one emit dispatch per layer.

The emit pipelines' creation, one run of the compile coverage capture on
lavapipe (the bar emit module 15 ms basic, 17 ms full):

| Emit | Basic | Full |
|---|---:|---:|
| `vector_emit_box_plots` | 94 ms | 332 ms |
| `vector_emit_box_plot_selection` | 37 ms | 116 ms |
| `vector_emit_violins` | 47 ms | 183 ms |
| `vector_emit_violin_selection` | 42 ms | 116 ms |
| `vector_emit_box_points` | 45 ms | 82 ms |
| `vector_emit_box_point_selection` | 46 ms | 82 ms |

Chromium + SwiftShader, `ci/shader_compile.cjs` over the captured pipelines
of the bar, bar emit and marker emit modules (166 before, 178 after),
three runs each, no shader error. Median (min–max):

| Entry | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Bar module | 56 ms (54–56) | 54 ms (53–55) | 59 ms (58–60) | 57 ms (55–57) |
| Bar emit module | 34 ms (34–35) | 42 ms (41–42) | 35 ms (34–36) | 42 ms (42–43) |
| Marker emit module | 13 ms (13–13) | 12 ms (12–13) | 16 ms (16–17) | 15 ms (15–15) |
| `figgy violin columnar pipeline` | 274 ms (262–277) | 264 ms (253–264) | 1,584 ms (1,576–1,611) | 1,452 ms (1,357–1,656) |
| `figgy selected violin columnar pipeline` | 185 ms (182–192) | 176 ms (173–177) | 786 ms (780–786) | 761 ms (683–762) |
| `figgy box points columnar pipeline` | 109 ms (106–113) | 103 ms (103–104) | 289 ms (280–290) | 281 ms (262–281) |
| `figgy violin data pick pipeline` | 430 ms (408–433) | 408 ms (401–426) | 1,506 ms (1,499–1,552) | 1,408 ms (1,314–1,410) |
| `vector_emit_markers` | 264 ms (262–266) | 257 ms (237–260) | 466 ms (454–469) | 414 ms (408–418) |
| `vector_emit_box_plots` | – | 669 ms (616–713) | – | 3,016 ms (3,006–3,056) |
| `vector_emit_box_plot_selection` | – | 249 ms (234–249) | – | 1,191 ms (1,184–1,238) |
| `vector_emit_violins` | – | 383 ms (373–392) | – | 2,075 ms (2,072–2,132) |
| `vector_emit_violin_selection` | – | 251 ms (243–253) | – | 1,028 ms (1,007–1,047) |
| `vector_emit_box_points` | – | 191 ms (190–203) | – | 448 ms (440–449) |
| `vector_emit_box_point_selection` | – | 192 ms (185–209) | – | 441 ms (431–447) |

After the review of #763 the box plot emit reads the first record of a box
from the emit parameters' flags, so a box with more records than a chunk
holds is written in parts (one added term and a comment): the bar emit
module is 219,305 bytes basic and 236,696 full (278 bytes more each). No
pipeline, binding or layout changed. Chromium + SwiftShader over the bar
emit's 26 pipelines alone, three runs, no shader error: the module 36 ms
(36–37) basic and 38 ms (38–38) full. That run compiles only these
pipelines, so it is not directly comparable with the table above, which
compiled them after the bar module.

The bar emit module's creation grows by 8 ms with its 41 KB of added
source (the violin functions and the marker outline table); every draw
pipeline of the bar module and the marker emit lies within or below its
before range. The full set's emits are compiled only by a marks export of
a chart with an axis break or a probability axis, once per renderer, and
only the entries its layers use; nothing a draw does waits for them.

## Vector data marks, phase 6: the PDF writer (#752)

The PDF export with `VectorData::Marks` writes the marks the SVG export
writes, from the same emit dispatches and chunks. No WGSL, pipeline, binding
or bind group layout changed, so no module size or compile time moves; the
draw and the pick are untouched.

The exports, lavapipe (Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`,
release, 480 × 360), scenes of `crates/renderer/tests/value_label_measure.rs`
with `FIGGY_MEASURE_MARKS`, three runs each, measured on 2026-12-25. The
PDF export runs after the two SVG exports, with the emits compiled, so it
compares with the later SVG export. Medians (min–max); the files are the
same size in every run:

| Scene | Later SVG export | PDF export | SVG bytes | PDF bytes |
|---|---:|---:|---:|---:|
| points-linear | 0.034 s (0.033–0.034) | 0.051 s (0.051–0.053) | 81,168 | 66,696 |
| xy-linear | 0.083 s (0.083–0.086) | 0.336 s (0.335–0.340) | 1,370,021 | 545,212 |
| bars-flat | 0.061 s (0.061–0.062) | 0.061 s (0.061–0.062) | 42,701 | 13,129 |
| histogram-bins | 0.082 s (0.082–0.083) | 0.084 s (0.084–0.084) | 53,253 | 15,978 |
| candles | 0.072 s (0.070–0.074) | 0.072 s (0.072–0.073) | 68,552 | 21,038 |
| box-plots | 0.108 s (0.107–0.109) | 0.120 s (0.118–0.120) | 159,033 | 40,262 |
| violins | 0.159 s (0.159–0.162) | 0.243 s (0.242–0.245) | 617,737 | 295,469 |

Every PDF is smaller than its SVG: the content stream is deflated. Where the
content is large (the `xy-linear` lines, the `violins` points) the PDF takes
longer than the SVG; the writer deflates the content at the best
compression level, as it did for every PDF before this change. A marker is
written as its outline's path rather than as a reference to one outline,
so a PDF of many markers holds one path each; the measured sizes do not
call for a form XObject per outline (the PDF form of the SVG's `<use>`).

## Vector pivot fit and rose wedge labels (#712, #714)

Two shader changes, no binding, bind group layout, entry point or pipeline
added or removed: the pipeline count is unchanged. The prewarm contract is
regenerated (only the changed modules' source keys move).

- `gpu_errorbar.wgsl` (the extent kernel): the tips mode of a
  `Data`-scaled point vector joins the arrow's tail and tip after the pivot
  shift, `anchor + tail · (u, v)` and `anchor + tip · (u, v)`, the tail's
  factor read from the mode's unused x lower offset word (#712). The two
  ends run through one loop body, so the pair arithmetic is compiled once.
  A first version that wrote the four bounds out in full took the browser's
  first extent from 7.2 to 10.4 s (median of 9 runs a side, ranges apart);
  the loop brings it back within the spread below. 24,076 → 24,719 bytes.
- `common/value_label.wgsl` (the bar module): `value_label_wedge` moves an
  automatic label of a grouped rose wedge that would reach past the ring
  inside the wedge, or hides it (#714). Bar module 283,897 → 284,853 bytes
  (basic set), 301,288 → 302,244 (full set); every other module is
  unchanged.

Scenes (new in `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`): `bars-labels` (the existing
scene, the bar module's label entry), `rose-labels` (its bars as a grouped
rose with automatic labels, one wedge at the ring, light fill) and
`vector-fit` (1,000 data-scaled arrows centred on their anchors; the first
extent compiles the extent kernel: natively `ensure_errorbar_extent_engine`
with the series' extent, in the browser the first `autoFitAll`). Before is
integration/0.20 at fae35136 with the same measurement files; after is this
change. Measured on 2026-12-25 as in "Marker anti-aliasing floor (#751)"
(lavapipe, Mesa, `MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360, each
run in a fresh process; headed Chromium with SwiftShader under Xvfb,
800 × 500, each run in a fresh browser), before and after alternating,
median (min–max). The GPU process's peak was not sampled; the lavapipe
peak stands in.

lavapipe, 3 runs a side:

| Scene | First extent | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|---:|
| Bars, before | | 0.85 s (0.81–0.85) | 0.76 s (0.76–0.77) | 0.71 s (0.71–0.86) | 181 MiB |
| Bars, after | | 0.84 s (0.83–0.85) | 0.73 s (0.72–0.83) | 0.71 s (0.70–0.72) | 181 MiB |
| Rose, before | | 1.13 s (1.13–1.22) | 1.02 s (1.01–1.06) | 0.98 s (0.96–1.00) | 204 MiB |
| Rose, after | | 1.14 s (1.12–1.24) | 1.04 s (1.02–1.07) | 1.02 s (1.00–1.15) | 204 MiB (204–205) |
| Vectors, before | 0.83 s (0.82–0.87) | 0.25 s (0.24–0.27) | 0.19 s (0.19–0.20) | 0.25 s (0.25–0.28) | 176 MiB (176–177) |
| Vectors, after | 0.84 s (0.82–0.85) | 0.24 s (0.24–0.24) | 0.19 s (0.19–0.20) | 0.25 s (0.25–0.26) | 177 MiB |

Chromium + SwiftShader, 6 runs a side for bars and rose (three in each
order), 3 for vectors:

| Scene | First extent | First frame | Later frame | Picker warm-up | First pick |
|---|---:|---:|---:|---:|---:|
| Bars, before | | 1175 ms (1153–1189) | 110 ms (105–120) | 11 ms (7–14) | 794 ms (771–872) |
| Bars, after | | 1196 ms (1137–1489) | 110 ms (92–135) | 10 ms (7–16) | 803 ms (764–870) |
| Rose, before | | 2147 ms (1898–2850) | 116 ms (104–136) | 7 ms (6–14) | 946 ms (473–1280) |
| Rose, after | | 2120 ms (2088–2884) | 109 ms (102–130) | 6 ms (6–7) | 978 ms (415–1010) |
| Vectors, before | 7040 ms (6762–7284) | 578 ms (574–678) | 137 ms (124–169) | 8 ms (4–19) | 254 ms (124–311) |
| Vectors, after | 6954 ms (6941–7072) | 632 ms (562–647) | 154 ms (148–159) | 5 ms (3–8) | 178 ms (137–337) |

Every median is inside the other side's range but the browser bars' first
frame, whose after median (1196 ms) is 7 ms past the before range; the
before median is inside the after range. The rose's first frame and first
pick fall in two groups (about 2.1 and 2.8 s; about 0.45 and 1.0 s) on both
sides.

## Genomic coordinate axes (#645)

Part 1 of the genomic axis adds two modules, each compiled only when a
genomic chart is first drawn or picked (and by the full prewarm): the
genomic scatter module, the scatter module's functions without
`scatter_entry.wgsl` plus `common/genomic.wgsl`,
`common/genomic_draw_binding.wgsl` and `scatter_genomic_entry.wgsl`; and
the genomic nearest-datum pick module (`nearest_project_genomic.wgsl`).
Per shader set that is four render pipelines (marker, mapped marker, ring,
mapped ring) and one compute pipeline. The plain scatter module changes
only by moving the picked ring's fragment body, unchanged, into
`pick_ring_fragment` in `scatter_columnar.wgsl`, which `fs_pick_ring` now
calls; no binding, layout, lane or pipeline of an existing chart changes.
The prewarm contract is regenerated for the scatter module's new source
keys and lists the genomic pipelines.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Scatter (`SCATTER_SHADER_BY_SET`), WGSL bytes | 82,128 | 82,371 | 99,519 | 99,762 |
| Marker emit (`SCATTER_EMIT_SHADER_BY_SET`), WGSL bytes | 82,100 | 82,799 | 99,491 | 100,190 |
| Genomic scatter (`SCATTER_GENOMIC_SHADER_BY_SET`), WGSL bytes | – | 73,097 | – | 90,488 |

The marker emit grows by the whole `pick_ring_fragment` (it splices
`scatter_columnar.wgsl` but not the entries), the draw module by the
call only.

Scenes `points-linear` and the new `points-genomic` (the same 1,000
markers, x on a genomic axis of four 2.5-long segments) of
`crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`. Before is integration/0.20 at
fae35136, after is this change; runs alternate before, after and genomic,
each in a fresh process or browser (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium with
SwiftShader under Xvfb, 800 × 500, the GPU process's peak RSS sampled every
0.1 s). Three runs each, medians (min–max), measured on 2026-12-25. The
after builds register the genomic scene's two columns in every points scene
(16 KiB more pool in `points-linear`).

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Points, linear, before | 0.231 s (0.216–0.303) | 0.172 s (0.171–0.172) | 0.245 s (0.224–0.248) | 125 MiB (124–125) |
| Points, linear, after | 0.218 s (0.216–0.218) | 0.171 s (0.171–0.171) | 0.242 s (0.225–0.242) | 123 MiB (122–125) |
| Points, genomic | 0.255 s (0.251–0.256) | 0.205 s (0.204–0.209) | 0.232 s (0.227–0.314) | 128 MiB (128–131) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Points, linear, before | 0.60 s (0.58–0.60) | 0.12 s (0.12–0.13) | 0.29 s (0.25–0.31) | 367 MiB (364–370) |
| Points, linear, after | 0.59 s (0.56–0.62) | 0.11 s (0.11–0.16) | 0.26 s (0.25–0.28) | 365 MiB (362–367) |
| Points, genomic | 0.60 s (0.60–0.61) | 0.12 s (0.11–0.12) | 0.56 s (0.54–0.56) | 367 MiB (361–373) |

The linear scene's medians lie inside each other's ranges. The genomic
scene's first browser pick is about 0.3 s dearer: it compiles the genomic
nearest-datum kernel, which no other chart needs; the later frame of a
genomic chart is within the spread of a linear one.

The genomic modules' own compile, from the compilation capture
(`all_shader_compilation_times_and_entry_coverage`, lavapipe, one run) and
`ci/shader_compile.cjs` on Chromium with SwiftShader (one run):

| Pipeline | lavapipe basic | lavapipe full | SwiftShader basic |
|---|---:|---:|---:|
| Genomic scatter module | 4 ms | 7 ms | 11 ms |
| Genomic marker | 27 ms | 48 ms | 56 ms |
| Genomic mapped marker | 33 ms | 56 ms | 82 ms |
| Genomic ring | 10 ms | 30 ms | 41 ms |
| Genomic mapped ring | 17 ms | 38 ms | 65 ms |
| Genomic nearest-datum module | 3 ms | 5 ms | 6 ms |

That `shader_compile.cjs` run reported one pipeline over its 30 s budget,
the field contour data pick (44.5 s on SwiftShader), a module this change
does not touch.

## Thin-stroke one-pixel floor (#765)

Error bars and stems, box plot whiskers, caps and medians, range bar
whiskers (candle wicks) and connectors, and histogram bar borders and
bodies were flat quads of the exact width, so in a single-sample target a
quad narrower than a pixel that fell between two pixel centres drew
nothing. Their draw entries now draw a stroke thinner than one device pixel
one pixel wide across and weigh its colour by its width (`stroke_floor`,
`rect_floor`, `data_render/common/errorbar_segment.wgsl`); a stroke a pixel
or wider is drawn as before, byte for byte. The weight is folded into the
colour the vertex already passes (mapped error bars, box plots, range bars,
histograms), computed from the uniform width (stems) or passed as one flat
value (precise and sketch error bars). No binding, bind group layout,
vertex buffer, entry point or pipeline is added or removed (317 pipelines
in the prewarm contract, as before); the contract is regenerated.

The first version of this change (`028d318a`) grew each error-bar quad by
a 0.5 px fringe and computed a box-filter coverage per fragment. lavapipe
and SwiftShader showed it within their spread, but on Apple M4 (Metal) it
slowed the first draw of 1,048,576 error bars from 341 to 513 ms (+51 %)
and later draws by about 15 %; removing the fragment's `discard` alone
recovered only part of it (411 ms). The one-pixel floor has no
per-fragment coverage and replaced it.

WGSL bytes of the assembled modules that change (the others are
unchanged), before → after:

| Module | Basic set | Full set |
|---|---:|---:|
| `errorbar` | 53,986 → 57,533 | 71,377 → 74,924 |
| `errorbar_emit` | 55,732 → 59,520 | 73,123 → 76,911 |
| `bar` | 283,897 → 287,315 | 301,288 → 304,706 |
| `bar_emit` | 219,305 → 222,468 | 236,696 → 239,859 |
| `pick_marker` | 114,473 → 116,632 | 131,864 → 134,023 |
| `pick_marker_line` | 158,814 → 160,973 | 176,205 → 178,364 |

The emit and pick modules carry the shared floor functions as text (they
splice `errorbar_segment.wgsl`) and do not call them.

Before is integration/0.20 at fae35136; after is this change (2dbe450c).
Measured on 2026-12-25, before and after alternating, median (min–max).

lavapipe (Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release,
480 × 360, each run in a fresh process), scenes of
`crates/renderer/tests/value_label_measure.rs`, six runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| xy, linear, before | 0.70 s (0.63–0.83) | 0.69 s (0.58–0.93) | 0.37 s (0.32–0.46) | 142.5 MiB (142–143) |
| xy, linear, after | 0.78 s (0.64–0.81) | 0.66 s (0.55–0.70) | 0.37 s (0.34–0.41) | 144 MiB (143–145) |
| xy, probability, before | 1.65 s (1.54–2.08) | 1.65 s (1.47–1.93) | 0.63 s (0.57–0.66) | 167 MiB (166–167) |
| xy, probability, after | 1.67 s (1.46–2.62) | 1.64 s (1.58–2.37) | 0.63 s (0.60–0.72) | 169 MiB (165–169) |
| box plots, before | 0.65 s (0.63–0.79) | 0.59 s (0.55–0.61) | 0.46 s (0.42–0.62) | 144 MiB (143–144) |
| box plots, after | 0.65 s (0.64–0.87) | 0.61 s (0.54–0.65) | 0.46 s (0.41–0.53) | 144 MiB (144–145) |
| candles, before | 0.54 s (0.50–0.73) | 0.47 s (0.45–0.53) | 0.30 s (0.29–0.40) | 139 MiB (139–140) |
| candles, after | 0.57 s (0.52–0.72) | 0.51 s (0.46–0.68) | 0.30 s (0.28–0.40) | 140 MiB (139–140) |
| histogram bins, before | 0.36 s (0.33–0.46) | 0.29 s (0.27–0.36) | 0.26 s (0.23–0.32) | 129 MiB (128–129) |
| histogram bins, after | 0.36 s (0.35–0.38) | 0.30 s (0.29–0.40) | 0.26 s (0.23–0.27) | 129 MiB (129–129) |

Every time's median lies inside the other side's range. The `xy` scenes'
peak grows by 1.5 to 2 MiB: the precise error-bar fragment, which returned
a uniform colour, now reads its flat weight, and llvmpipe keeps
interpolation setup for every triangle whose fragment reads an input. It
grows with the bar count. A probe drawing N error bars 1 px wide (three
runs a side, process peak after the second draw; times of the first and a
later draw):

| N | Peak before | Peak after | First draw before → after | Later draw before → after |
|---|---:|---:|---:|---:|
| 65,536 | 247 MiB (246–247) | 265.6 MiB (264.9–265.6) | 298 → 296 ms | 277 → 295 ms |
| 1,048,576 | 1,677 MiB (1,627–1,678) | 1,823 MiB (1,823–1,823) | 5,845 → 5,228 ms | 5,277 → 5,247 ms |

A fragment that reads only a builtin (`front_facing`) keeps the before
peak, so the cost is the read itself, not the extra geometry; carrying the
weight in the position's depth instead of a varying did not change it. The
box plot, range bar and histogram entries fold the weight into a colour
they already pass and keep their peaks. Metal and SwiftShader show no
memory change (below).

Chromium 159 with SwiftShader under Xvfb, 800 × 500, each run in a fresh
browser, the GPU process's RSS sampled every 0.1 s, the web timing's
scenes (`crates/web/tests/value_label_timing.rs`):

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| xy, before (6 runs) | 1,657 ms (1,316–1,744) | 627 ms (512–751) | 808 ms (669–887) | 387 MiB (385–390) |
| xy, after (6 runs) | 1,451 ms (1,170–1,635) | 628 ms (596–675) | 785 ms (764–888) | 390 MiB (385–396) |
| candles, before (12 runs) | 1,422 ms (1,233–1,935) | 178 ms (142–254) | 693 ms (246–865) | 429 MiB (410–433) |
| candles, after (12 runs) | 1,720 ms (1,286–2,091) | 178 ms (152–222) | 413 ms (278–995) | 423 MiB (413–432) |

Every median lies inside the other side's range. The candles' first frame
is mostly pipeline compilation, so the pipelines that change were compiled
on their own on the same SwiftShader through `ci/shader_compile.cjs`
(three runs a side, the total of each pipeline label's creations, median):
range bar 3,581 → 3,348 ms, box plot 4,502 → 4,086 ms, histogram bar
4,871 → 5,209 ms (4,488–5,336 after, 4,836–5,407 before), mapped histogram
bar 5,271 → 5,144 ms, precise error bar 910 → 857 ms, mapped error bar
1,244 → 990 ms, stem 3,191 → 3,234 ms, category bar (unchanged, the
control) 1,089 → 1,184 ms, all without a shader error. No pipeline
compiles slower beyond its spread.

Apple M4 (Mac16,10), Metal, three runs a side. The error-bar probe, N
error bars 1 px wide (`/usr/bin/time -l` peak memory footprint, which
counts Metal's allocations):

| N | First draw | Later draw | Peak footprint |
|---|---:|---:|---:|
| 65,536, before | 19.7 ms (19.5–23.9) | 18.5 ms (18.2–21.4) | 280.0 MiB |
| 65,536, after | 20.6 ms (20.5–23.4) | 18.5 ms (18.3–18.9) | 280.7 MiB |
| 1,048,576, before | 340.9 ms (340.0–341.6) | 200.9 ms (192.8–218.9) | 531.5 MiB |
| 1,048,576, after | 342.9 ms (342.0–344.1) | 194.5 ms (192.7–232.8) | 531.5 MiB |

The `value_label_measure` scenes on Metal (rounds two and three; the
first round of each scene compiles for both sides): `xy-linear`,
`box-plots`, `candles` and `histogram-bins` keep their first frame, later
frame and first pick within 1 ms (the test prints whole milliseconds).

## Genomic two-sum kept against reassociation (#645)

`genomic_pair_add` (`common/genomic.wgsl`) writes each step of its two-sum
as an `fma` with the table's run-time 1.0 instead of a plain sum multiplied
by it, so Metal's fast math and DXC cannot regroup the sums (SHADER_COMMON.md
§5.31). Only the two modules that splice the fragment change, by its longer
comment and the calls; no binding, layout, entry point or pipeline is added
or removed, and the prewarm contract changes only in those modules' source
keys.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Genomic scatter (`SCATTER_GENOMIC_SHADER_BY_SET`), WGSL bytes | 73,097 | 73,380 | 90,488 | 90,771 |
| Genomic nearest-datum pick, WGSL bytes | 50,799 | 51,082 | 68,190 | 68,473 |

Scenes `points-linear` and `points-genomic`, as in "Genomic coordinate
axes (#645)" above. Before is integration/0.20 at c121fa87, after is this
change. On lavapipe the runs alternate before and after; in the browser the
scene is fixed at build time, so three before runs come first and three
after runs follow. Medians (min–max) of three runs, 2026-12-25.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Points, linear, before | 0.213 s (0.202–0.244) | 0.167 s (0.157–0.179) | 0.237 s (0.220–0.272) | 124 MiB (124–125) |
| Points, linear, after | 0.210 s (0.206–0.221) | 0.166 s (0.160–0.172) | 0.238 s (0.222–0.239) | 124 MiB (124–125) |
| Points, genomic, before | 0.243 s (0.236–0.252) | 0.197 s (0.190–0.202) | 0.213 s (0.209–0.309) | 129 MiB (129–130) |
| Points, genomic, after | 0.238 s (0.230–0.254) | 0.191 s (0.190–0.200) | 0.211 s (0.204–0.242) | 130 MiB (129–130) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Points, linear, before | 0.56 s (0.52–0.56) | 0.11 s (0.11–0.14) | 0.26 s (0.22–0.31) | 359 MiB (358–359) |
| Points, linear, after | 0.54 s (0.51–0.57) | 0.13 s (0.13–0.17) | 0.22 s (0.19–0.22) | 364 MiB (364–369) |
| Points, genomic, before | 0.60 s (0.59–0.61) | 0.13 s (0.13–0.14) | 0.57 s (0.51–0.57) | 371 MiB (367–373) |
| Points, genomic, after | 0.57 s (0.55–0.58) | 0.12 s (0.10–0.14) | 0.51 s (0.48–0.51) | 373 MiB (359–374) |

Every after median lies within or below its before range except the
browser's linear later frame and peak, which this change cannot reach: the
linear scene compiles no genomic module, so those are the order of the
runs (the after runs came last), not the shader.

## Trees and dendrograms (#646)

The tree series adds one module, compiled only when a tree is first drawn
or picked (and by the full prewarm): the tree module, the line module's
functions without `line_entry.wgsl` and `parallel_columnar.wgsl`, plus
`data_render/tree_columnar.wgsl`. Per shader set that is four render
pipelines (edges, node dots, collapsed wedges, the selected subtree), each
at the two sample counts the contract lists, and two compute pipelines
(the tree pick and its reduction): ten new contract entries, none removed.
No other module's source changes; no binding, layout, lane or pipeline of
an existing chart changes.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Tree (`TREE_SHADER_BY_SET`), WGSL bytes | – | 100,858 | – | 118,249 |
| Every other module | unchanged | unchanged | unchanged | unchanged |

Scenes `points-linear` (1,000 markers, the control) and the new `tree` (a
balanced binary tree of 512 leaves, 1,023 nodes, elbow edges with the
depth along x) of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`. Before is integration/0.20 at
799ef363, after is this change; runs alternate before and after, each in
a fresh process or browser (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium with
SwiftShader under Xvfb, 800 × 500, the GPU process's peak RSS sampled every
0.1 s). Medians (min–max), measured on 2026-12-26: seven runs of each
`points-linear` build on lavapipe, five in the browser; three `tree` runs
on lavapipe, six in the browser (three with the memory sampler).

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Points, linear, before | 0.352 s (0.346–0.374) | 0.279 s (0.273–0.282) | 0.395 s (0.392–0.410) | 125 MiB (123–126) |
| Points, linear, after | 0.349 s (0.344–0.354) | 0.277 s (0.272–0.288) | 0.396 s (0.385–0.541) | 124 MiB (124–125) |
| Tree | 0.430 s (0.430–0.464) | 0.355 s (0.342–0.355) | 0.366 s (0.359–0.374) | 132 MiB (132–132) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Points, linear, before | 0.87 s (0.80–0.92) | 0.20 s (0.16–0.24) | 0.44 s (0.38–0.51) | 395 MiB (394–398) |
| Points, linear, after | 0.88 s (0.86–0.94) | 0.21 s (0.20–0.22) | 0.47 s (0.41–0.51) | 396 MiB (394–397) |
| Tree | 0.92 s (0.89–0.98) | 0.19 s (0.18–0.21) | 1.18 s (0.98–1.29) | 410 MiB (405–413) |

The control scene's medians lie inside each other's ranges on both
adapters. The tree's first browser pick is about 0.7 s dearer than the
markers': it compiles the tree module's pick kernel, which no other chart
needs (the browser compiles a module per pipeline, and the kernel carries
the polar arc pieces and the collapsed-table search). Its first frame
compiles the tree's render pipelines; its later frame is within the
spread of the markers'. The `picker_ms` line of the browser scene (the
picker's own gate and reduce pipelines, before the timed pick) is 0.27 s
for the tree and under 0.02 s for the markers; it is not part of the
first pick above.

## Tree colours by node and tip leaders (#664)

Two opt-in tree features, both in the tree module: colours by node
(`TreeSeries::node_colors`) and tip leaders (`TreeSeries::tip_leaders`).
Each draws from its own vertex entry, `vs_tree_colored` and
`vs_tree_leader`, so a tree without them runs no new code per vertex: the
first try, the colour lookup inlined into `vs_tree`, slowed every
uncoloured frame on lavapipe by about 30 ms (0.38 to 0.41 s), even with
the lookup's flag off. That makes two more render pipelines per shader
set (`TreeColored`, `TreeLeader`), each at the two sample counts the
contract lists, compiled only for a series that uses them: four new
contract entries per set, none removed. No binding or layout changes;
`TreeParams` grows from 80 to 96 bytes. No other module's source changes.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Tree (`TREE_SHADER_BY_SET`), WGSL bytes | 102,446 | 106,197 | 119,837 | 123,588 |
| Every other module | unchanged | unchanged | unchanged | unchanged |

Scenes `tree` (as in #646), `tree-colors` (each node's edge in one of
four colours by a code column) and `tree-leaders` (dotted leaders from
all 512 tips) of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`. Before is 01d1a303 (the
integration/0.20 tree plus the #664 example), "colours only" is c25f8f52,
after is this change; runs alternate, each in a fresh process or browser
(lavapipe as for #646, release, 480 × 360; headed Chromium with
SwiftShader under Xvfb, 800 × 500). Medians (min–max), measured on
2026-12-26. This container was noisy that day: single runs on lavapipe
reached twice the median, so the ranges are wide.

lavapipe, ten alternating runs of `tree`, then six runs of each scene of
the after build:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Tree, before | 0.523 s (0.476–0.740) | 0.438 s (0.390–0.799) | 0.409 s (0.399–0.851) | 132 MiB (132–133) |
| Tree, after | 0.536 s (0.495–0.755) | 0.411 s (0.399–0.725) | 0.412 s (0.396–0.457) | 134 MiB (133–134) |
| Tree, after (second set) | 0.554 s (0.519–0.863) | 0.428 s (0.395–0.839) | 0.413 s (0.402–0.489) | 134 MiB (133–134) |
| Tree colours | 0.531 s (0.508–0.555) | 0.425 s (0.420–0.514) | 0.413 s (0.401–0.472) | 136 MiB (136–137) |
| Tip leaders | 0.744 s (0.732–0.822) | 0.802 s (0.652–1.216) | 0.423 s (0.408–0.679) | 140 MiB (140–140) |

Chromium + SwiftShader, `tree` 19 runs before and after, seven of the
colours-only build, four of each opt-in scene:

| Scene | First frame | Later frame | First pick |
|---|---:|---:|---:|
| Tree, before | 1.18 s (1.06–1.39) | 0.27 s (0.20–0.37) | 1.50 s (1.19–2.04) |
| Tree, colours only (c25f8f52) | 1.24 s (1.03–1.48) | 0.30 s (0.26–0.36) | 1.54 s (1.24–1.84) |
| Tree, after | 1.24 s (1.07–1.49) | 0.27 s (0.21–0.36) | 1.70 s (1.57–1.98) |
| Tree colours | 1.30 s (1.24–1.97) | 0.30 s (0.25–0.34) | 1.91 s (1.76–2.18) |
| Tip leaders | 1.86 s (1.71–2.16) | 0.30 s (0.26–0.33) | 1.82 s (1.69–1.91) |

A plain tree's frames are unchanged on both adapters. Its first browser
pick is about 0.2 s dearer by the median (the ranges overlap), after the
leaders commit and not after the colours one: the pick kernel compiles
the tree module, which grew by 3.7 KB (the two new entries, the colour
lookup and the extension's `skip` argument); the kernel's own work per
node is the same three pieces. This needs the maintainer's approval. The
opt-in scenes pay for their own pipelines on first use (the leaders' first
frame compiles `TreeLeader`) and for their ink: 512 leaders across the
plot cost about 0.25 s a frame on lavapipe, mostly the same as solid ones
(a solid-leader run measured 0.64–0.66 s for the later frame), and
nothing measurable on SwiftShader.

## Bar slots across layers (#770)

`CategoryBarParams` gains `slot` and `slots` (the uniform grows from 64
to 80 bytes, the reserved word included), and the geometry reads them
where it read `member` / `members`: `category_bar` and `category_wedge`
(`common/category_bars.wgsl`) and `box_slot` (`common/box_plot.wgsl`,
which places boxes, violins, raw points and range bars). Each
`select(…, grouped)` on the member goes: with the switch off, Rust fills
`slot = member, slots = members` in a grouped layer and `0 / 1` in a
stack, the values the selects produced. No binding, bind group layout,
entry point or pipeline is added or removed: 82 modules and 707
pipelines before and after. The prewarm contract is regenerated (only
the changed modules' source keys move).

WGSL bytes of the assembled modules that change (the others are
unchanged):

| Module | Basic set | Full set |
|---|---:|---:|
| `bar` | 288,271 → 288,680 | 305,662 → 306,071 |
| `bar_emit` (vector marks) | 222,468 → 222,877 | 239,859 → 240,268 |

Scenes: `bars-labels` (two grouped category bar series with value
labels, the bar module's category bars) and `candles` (range bars, which
`box_slot` places) of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`. Before is f88fdd42 (this
branch before #770, on integration/0.20 c121fa87) with its own contract;
after is this change. Measured on 2026-12-25 (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360, each run in a fresh
process; headed Chromium 159 with SwiftShader under Xvfb, 800 × 500, the
GPU process's peak RSS sampled every 0.1 s, each run in a fresh browser),
before and after alternating, median (min–max).

lavapipe, 3 runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Bars, before | 1.043 s (1.025–1.057) | 0.955 s (0.940–0.958) | 0.967 s (0.954–1.003) | 181 MiB (180–182) |
| Bars, after | 1.061 s (1.004–1.103) | 0.944 s (0.917–0.998) | 0.962 s (0.955–0.969) | 181 MiB (179–181) |
| Candles, before | 0.760 s (0.756–0.854) | 0.712 s (0.678–0.720) | 0.435 s (0.423–0.449) | 168 MiB (168–168) |
| Candles, after | 0.777 s (0.763–0.784) | 0.693 s (0.687–0.716) | 0.436 s (0.427–0.436) | 168 MiB (168–169) |

Chromium + SwiftShader (bars 3 runs a side, candles 6: three in each
order):

| Scene | First frame | Later frame | Picker warm-up | First pick | GPU process peak |
|---|---:|---:|---:|---:|---:|
| Bars, before | 1650 ms (1628–1762) | 150 ms (136–167) | 7 ms (7–20) | 1258 ms (1243–1293) | 423 MiB (420–425) |
| Bars, after | 1642 ms (1578–1707) | 151 ms (138–152) | 13 ms (13–15) | 1260 ms (1258–1406) | 424 MiB (420–429) |
| Candles, before | 2164 ms (1536–2358) | 221 ms (211–276) | 16 ms (8–22) | 730 ms (353–1423) | 424 MiB (410–425) |
| Candles, after | 2183 ms (1738–2539) | 215 ms (208–395) | 12 ms (8–19) | 435 ms (273–630) | 422 MiB (413–431) |

Every median is inside the other side's range. The first three candle
runs put the after side's first frame at 2226 against 1760 ms with the
median just past the before side's range; three more runs in the
opposite order closed the gap. The candles' first frame and first pick
spread widely on both sides, as in the earlier candle measurements.

## Radial visible window (#615)

`radial.wgsl` reads the corner of the frame's window in the chart from the
two unused lanes of `Globals.shadow` (the uniform stays 112 bytes): the
frame pixel adds it after the region's origin is subtracted, and the label
texture is read at the chart pixel minus it. A frame of the whole chart
has the corner at zero, so it draws as before. No binding, bind group
layout, entry point or pipeline is added or removed; the prewarm contract
is regenerated (only the radial module's source key moves).

| Module | WGSL bytes |
|---|---:|
| `radial` | 39,310 → 39,683 |
| `radial_pick` | 13,562 → 13,562 |

Scenes: `pie` (six slices, outside labels, a title and the floor shadow)
and `donut` (the same slices as a donut with inside labels) of
`crates/renderer/tests/radial_measure.rs` and
`crates/web/tests/radial_timing.rs`, at 480 × 360 and 1x. Before is
this branch before #615 (on integration/0.20 799ef363 with #587); after
is this change. Measured on 2026-12-26 (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, each run in a fresh process;
headed Chromium with SwiftShader under Xvfb, the GPU process's peak RSS
sampled every 0.1 s, each run in a fresh browser), before and after
alternating, median (min–max).

lavapipe, 3 runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Pie, before | 2.085 s (2.036–2.176) | 0.019 s (0.018–0.020) | 0.068 s (0.064–0.086) | 188 MiB (188–189) |
| Pie, after | 2.027 s (2.012–2.158) | 0.020 s (0.015–0.022) | 0.064 s (0.064–0.073) | 189 MiB (188–189) |
| Donut, before | 2.275 s (2.121–2.343) | 0.018 s (0.018–0.019) | 0.067 s (0.066–0.069) | 188 MiB (188–188) |
| Donut, after | 2.120 s (2.088–2.148) | 0.018 s (0.018–0.020) | 0.066 s (0.063–0.068) | 189 MiB (188–189) |

Chromium + SwiftShader, pie, 6 runs a side (three in each order; the
first frame counts from the page's creation, the radial pipelines'
compile included; the later frame follows a slice value edit):

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Pie, before | 10703 ms (10493–10890) | 1454 ms (1267–1645) | 5.5 ms (3.5–5.6) | 541 MiB (539–554) |
| Pie, after | 10597 ms (10233–10670) | 1575 ms (1404–1698) | 5.0 ms (3.5–6.9) | 546 MiB (538–550) |

Every median is inside the other side's range. The first three browser
runs put the after side's GPU peak at 547 against 540 MiB, just past the
before side's range; three more runs in the opposite order closed the
gap (the before side reached 554 MiB). The window path adds no pipeline
and a frame of the whole chart takes the same texture as before; a
windowed frame's label texture is the window's size instead of the
chart's.

## Annotation marks (#603)

The annotation layer is drawn as GPU marks instead of two uploaded CPU
rasters (`crates/renderer/ARCHITECTURE.md`, "Annotation marks"). One
module is new, `annotation marks` (4,446 bytes: `annotation_marks.wgsl`),
with one render pipeline per target format and sample count: created by
the first frame that draws an annotation on the target, never with the
renderer and never prewarmed. A renderer drawing annotations on one
target compiles one pipeline more than before; the radial and map charts'
annotation layers use the same pair (single-sample and the target's
multisampled one) in place of their fullscreen texture pipeline, which the
map keeps for its decoration raster. No existing module, pipeline or bind
group layout changed. The Cartesian layer used to draw with the panel's
fullscreen textured pipeline, so on that path there is no "before" for the
compile.

Compile times, median of three runs (min–max). Lavapipe (Mesa, shader
cache off) from `all_shader_compilation_times_and_entry_coverage`, the
1x and 4x pipelines of both shader sets; SwiftShader from
`ci/shader_compile.cjs` over the module and its two pipelines alone
(Chromium, `--use-angle=vulkan --enable-unsafe-swiftshader`):

| Item | lavapipe | SwiftShader |
|---|---:|---:|
| Module `annotation marks` | 0.74 ms (0.60–1.29) | 1.5 ms (1.5–10.2) |
| Marks pipeline, 1x | 2.36 ms (2.26–2.87) | 12.9 ms (12.2–31.0) |
| Marks pipeline, 4x | 2.25 ms (2.14–2.44) | 10.2 ms (9.9–15.2) |

Frames, from `cargo run --release -p figgy-renderer --example
annotation_pan_bench` on lavapipe (shader cache off) at 1920 × 1080: a
line of 2,000 points and 60 data-anchored annotation items (boxed notes,
labelled arrows, dashed reference lines, ellipses, dotted polygons,
spans), panned by 0.37 of an x unit per frame through one kept view, 20
frames after 3 warm-up frames. Before is 718a2c18, after is the same with
this change, alternating, median of three runs (min–max):

| Measure | before | after |
|---|---:|---:|
| Pan frame with the layer | 56.10 ms (54.67–57.10) | 36.25 ms (36.20–38.82) |
| Pan frame without annotations | 29.82 ms (29.06–30.41) | 30.23 ms (28.92–30.32) |
| The layer's share of a pan frame | 26.28 ms (25.62–26.69) | 7.29 ms (6.02–8.50) |
| First annotated frame (view, prepare, paint, compiles) | 282.7 ms (278.5–286.4) | 294.2 ms (282.5–299.8) |
| Peak RSS of the run | 257 MiB (256–257) | 247 MiB (245–247) |

A pan frame pays the placement on the CPU (outlines and tiles) and one
instanced draw instead of a full-document canvas paint and texture upload;
the first annotated frame pays the marks pipeline and the text atlas, about
12 ms more, once per target. A pick is unchanged: the annotation hit map
is the same CPU map, and the GPU pick pass draws no annotation. The SwiftShader
browser frames were not measured; the compile table above is the browser
side.


## Genomic lines, fills and range bars (#645)

Part 2 of the genomic axis draws lines, fills to a baseline, dashed
strokes and range bars on a genomic axis. It adds no binding and no
layout an existing chart uses: a line or fill reads its segment column at
the stroke's free vertex slots 6/7, the dash scan reads the axis from the
former padding word of `ArcParams`, and range bars read the segment lane
base from `CategoryBarParams`' former reserved word. Two modules are new,
each compiled only when a genomic chart first draws or picks the family
(and by the full prewarm): the genomic line module
(`line_genomic_entry.wgsl` over the line functions) and the genomic range
bar module (`range_place_genomic.wgsl` with the range bar entries, also
the source of its pick kernel). Per shader set that is six line and fill
render pipelines (x or y genomic), the genomic dash scan, two range bar
render pipelines (draw and selection) and one compute pipeline (the range
bar pick). The prewarm contract goes from 326 to 340 pipelines and from
65 to 68 layouts.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Line (`LINE_SHADER_BY_SET`), WGSL bytes | 114,188 | 114,685 | 131,579 | 132,076 |
| Line emit, WGSL bytes | 86,670 | 88,258 | 104,061 | 105,649 |
| Line arc (dash scan), WGSL bytes | 45,765 | 51,505 | 63,156 | 68,896 |
| Bar (`BAR_SHADER_BY_SET`), WGSL bytes | 288,680 | 289,650 | 306,071 | 307,041 |
| Bar emit, WGSL bytes | 222,877 | 223,847 | 240,268 | 241,238 |
| Genomic line, WGSL bytes | – | 86,248 | – | 103,639 |
| Genomic range bar, WGSL bytes | – | 176,281 | – | 193,672 |

Sizes are integration/0.20 at 799ef363 (with the genomic two-sum of

## Linked selection across charts (#651)

A series that names a row set (`SeriesConfig::highlight_rows`) draws those
rows as its picked selection draws them. Families whose picked entry reads
its row from vertex slots get their own highlight entries under one new bind
group layout (`highlight_rows.wgsl`: style, pool, `HighlightRows`) and 11
pipelines (`HighlightPipeline`): the ring kinds plain, mapped, ternary,
ternary mapped, 3D, 3D mapped, genomic and genomic mapped, the histogram's
plain and mapped bin outlines, and the monotonic line's column spans. Each
is created by the first frame that draws a highlight and is never
prewarmed; the maintainer approved the layout and the pipelines on #651.
Every other family reuses its selection or picked entry through a style
flag (`selection_rows.wgsl`), with no new pipeline or binding. Three
modules are new: the scatter highlight module, the genomic scatter
highlight module and the monotonic highlight module. The prewarm contract
goes from 741 to 785 pipelines (11 kinds × 4 shader set and sample count
combinations).

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Scatter, WGSL bytes | 81,790 | 82,120 | 98,971 | 99,301 |
| Bar, WGSL bytes | 288,544 | 294,972 | 305,725 | 312,153 |
| Field, WGSL bytes | 139,827 | 143,916 | 162,494 | 166,583 |
| Surface, WGSL bytes | 99,202 | 100,616 | 121,869 | 123,283 |
| Triangle surface, WGSL bytes | 103,173 | 104,349 | 125,840 | 127,016 |
| Triangle mesh, WGSL bytes | 109,199 | 110,447 | 131,866 | 133,114 |
| Molecule, WGSL bytes | 60,029 | 61,339 | 77,210 | 78,520 |
| Cartoon, WGSL bytes | 64,490 | 65,617 | 81,671 | 82,798 |
| Line, WGSL bytes | 113,443 | 114,478 | 130,624 | 131,659 |
| Range bar genomic, WGSL bytes | 175,343 | 177,396 | 192,524 | 194,577 |
| Scatter highlight, WGSL bytes | – | 74,788 | – | 91,969 |
| Genomic scatter highlight, WGSL bytes | – | 77,451 | – | 94,632 |
| Monotonic highlight, WGSL bytes | – | 23,545 | – | 40,726 |

Every module that splices `style.wgsl` grows 330 bytes (the
`SELECTION_ROWS_SHAPE` constant); the others grow by their row set branch.

### Compilation

The compilation capture (`all_shader_compilation_times_and_entry_coverage`,
lavapipe, Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`) and
`ci/shader_compile.cjs` on headed Chromium with SwiftShader, every module
and pipeline. Before is integration/0.20 at 01007e8c, after is this change
at a6593023; runs alternate before and after, three each, medians
(min–max), measured on 2026-12-26.

| Total | lavapipe | SwiftShader |
|---|---:|---:|
| Before, every pipeline | 65.8 s (65.5–73.3) | 390.3 s (380.3–399.4) |
| After, the pipelines that existed before | 67.8 s (67.5–68.7) | 394.4 s (383.3–407.5) |
| After, every pipeline | 70.4 s (70.1–71.3) | 408.5 s (397.5–422.9) |

The families whose entries changed, each the sum of its modules and
pipelines:

| Family | lavapipe before | lavapipe after | SwiftShader before | SwiftShader after |
|---|---:|---:|---:|---:|
| Bar | 2.53 s (2.51–2.74) | 2.60 s (2.59–2.62) | 9.3 s (8.9–9.3) | 9.0 s (8.9–9.4) |
| Field | 2.71 s (2.61–3.17) | 2.83 s (2.76–2.89) | 68.9 s (68.4–70.1) | 69.6 s (68.1–71.4) |
| Surface | 2.60 s (2.56–2.76) | 2.68 s (2.63–2.73) | 16.3 s (15.9–16.9) | 16.7 s (16.6–17.3) |
| Triangle mesh | 1.89 s (1.88–2.15) | 1.93 s (1.89–1.97) | 12.8 s (12.5–13.7) | 13.0 s (12.5–13.5) |
| Triangle surface | 1.10 s (1.08–1.43) | 1.08 s (1.08–1.11) | 4.6 s (4.5–4.9) | 4.8 s (4.7–5.8) |
| Molecule | 0.57 s (0.56–0.74) | 0.62 s (0.59–0.64) | 3.2 s (3.1–3.3) | 3.3 s (3.2–3.6) |
| Cartoon | 0.47 s (0.46–0.52) | 0.50 s (0.48–0.51) | 2.1 s (2.1–2.2) | 2.1 s (2.1–2.3) |
| Line | 0.84 s (0.84–0.87) | 0.84 s (0.83–0.90) | 3.3 s (3.3–3.7) | 3.3 s (3.3–3.4) |
| Scatter | 0.46 s (0.45–0.50) | 0.46 s (0.46–0.48) | 1.0 s (1.0–1.1) | 1.0 s (1.0–1.0) |
| Range bar genomic | 1.35 s (1.34–1.38) | 1.36 s (1.32–1.38) | 6.7 s (6.4–6.7) | 6.7 s (6.4–6.7) |
| Vector | 1.87 s (1.84–2.06) | 1.90 s (1.87–1.95) | 11.1 s (10.8–11.7) | 11.4 s (10.9–12.3) |

Every after median lies inside the before range. On lavapipe most
families' medians sit 2–7 % above the before median (the selection entries
gained a branch), within the before spread; SwiftShader shows no
direction.

A first version called each selection entry's large vertex function from
two branches (the picked row and the row set row). The compilers inlined
it twice, and SwiftShader then compiled the selection pipelines up to
twice as slowly (molecule picked 664 → 1,406 ms, cartoon 409 → 796 ms,
triangle surface 714 → 1,910 ms, field 3,479 → 5,143 ms, the full set);
lavapipe barely showed it. Each entry now picks the row first and calls
the vertex function once (`c12886b8`), and the field selection's four
boundary calls run in a loop; the tables above are of that version.

The new pipelines, created only when a chart first draws a highlight of
their kind (medians of three, ms; basic and full shader sets, 1 and 4
samples):

| Pipeline | lavapipe basic ×1 / ×4 | lavapipe full ×1 / ×4 | SwiftShader basic ×1 / ×4 | SwiftShader full ×1 / ×4 |
|---|---:|---:|---:|---:|
| Ring | 14 / 13 | 35 / 35 | 51 / 54 | 187 / 191 |
| Mapped ring | 23 / 21 | 44 / 43 | 96 / 87 | 246 / 237 |
| Ternary ring | 12 / 12 | 17 / 16 | 50 / 46 | 53 / 54 |
| Ternary mapped ring | 22 / 22 | 25 / 26 | 82 / 82 | 92 / 92 |
| 3D ring | 15 / 15 | 60 / 62 | 76 / 77 | 435 / 439 |
| 3D mapped ring | 25 / 24 | 74 / 72 | 116 / 112 | 517 / 521 |
| Genomic ring | 15 / 15 | 35 / 34 | 65 / 65 | 228 / 214 |
| Genomic mapped ring | 26 / 23 | 47 / 47 | 105 / 105 | 286 / 291 |
| Histogram bin | 57 / 56 | 322 / 287 | 182 / 145 | 1,850 / 1,898 |
| Mapped histogram bin | 63 / 64 | 308 / 316 | 154 / 153 | 1,916 / 1,940 |
| Monotonic line | 8 / 8 | 33 / 35 | 37 / 38 | 245 / 256 |

The histogram bin outlines are the dearest: their entries carry the bin
geometry of the histogram's own selection entry.

### Frames in the browser

Scenes `points-linear`, `xy` and the new `points-highlight` (the linear
points with every eighth of the 1,000 rows highlighted through a row set)
of `crates/web/tests/value_label_timing.rs`, release builds, headed
Chromium with SwiftShader under Xvfb, 800 × 500, the GPU process's peak
RSS sampled every 0.1 s. Before is 01007e8c, after is a6593023; three runs
each, alternating, each in a fresh browser, medians (min–max), measured on
2026-12-26.

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Points, linear, before | 0.71 s (0.70–0.72) | 0.12 s (0.10–0.13) | 0.34 s (0.34–0.40) | 402 MiB (388–407) |
| Points, linear, after | 0.71 s (0.66–0.80) | 0.13 s (0.12–0.17) | 0.33 s (0.33–0.36) | 395 MiB (394–400) |
| XY, before | 1.57 s (1.56–1.63) | 0.67 s (0.65–0.69) | 0.83 s (0.81–0.87) | 386 MiB (376–388) |
| XY, after | 1.37 s (1.34–1.52) | 0.68 s (0.59–0.69) | 0.81 s (0.74–0.88) | 391 MiB (390–393) |
| Points, highlighted | 0.85 s (0.80–0.91) | 0.16 s (0.15–0.19) | 0.31 s (0.29–0.31) | 404 MiB (403–405) |

An existing chart draws and picks as before: each after median lies in
or near the before range. The highlighted scene's first frame is about
0.14 s dearer, the ring highlight pipeline it compiles; its later frame
draws the 125 highlighted rings in one more draw.

### Frames on lavapipe

Scenes of `crates/renderer/tests/column_lanes_measure.rs` (f64 columns;
`trimesh`, `parallel` and `surface` are new, with their `-highlight`
twins and `scatter-highlight` and `histogram-highlight`, each highlighting
every eighth row through row set `hl`), `value_label_measure.rs`,
`molecule_measure.rs` and `cartoon_measure.rs`; lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, one scene per process. Before
is 01007e8c, after is a6593023; three runs each, alternating, medians
(min–max), measured on 2026-12-26.

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Scatter, before | 0.271 s (0.269–0.350) | 0.212 s (0.201–0.213) | 0.289 s (0.285–0.303) | 125 MiB (124–126) |
| Scatter, after | 0.263 s (0.261–0.270) | 0.212 s (0.205–0.213) | 0.311 s (0.287–0.392) | 126 MiB (126–127) |
| Histogram, before | 0.379 s (0.353–0.386) | 0.327 s (0.313–0.330) | 0.306 s (0.305–0.310) | 141 MiB (141–141) |
| Histogram, after | 0.384 s (0.373–0.384) | 0.314 s (0.298–0.326) | 0.301 s (0.295–0.305) | 143 MiB (143–143) |
| Category bars, before | 0.539 s (0.510–0.552) | 0.461 s (0.450–0.472) | 0.702 s (0.669–0.702) | 149 MiB (149–149) |
| Category bars, after | 0.530 s (0.518–0.548) | 0.465 s (0.463–0.474) | 0.676 s (0.671–0.680) | 151 MiB (150–151) |
| Heatmap, before | 0.529 s (0.529–0.544) | 0.458 s (0.456–0.467) | 1.099 s (0.826–1.111) | 162 MiB (162–163) |
| Heatmap, after | 0.513 s (0.509–0.526) | 0.456 s (0.456–0.459) | 1.090 s (1.079–1.103) | 163 MiB (163–164) |
| Hexbin, before | 0.510 s (0.498–0.512) | 0.455 s (0.449–0.460) | 1.083 s (1.040–1.155) | 163 MiB (163–163) |
| Hexbin, after | 0.517 s (0.504–0.526) | 0.448 s (0.442–0.477) | 1.093 s (1.073–1.119) | 164 MiB (164–164) |
| Triangle mesh, before | 0.295 s (0.290–0.303) | 0.230 s (0.222–0.232) | 0.671 s (0.610–0.690) | 139 MiB (139–139) |
| Triangle mesh, after | 0.297 s (0.296–0.297) | 0.232 s (0.226–0.233) | 0.677 s (0.601–0.685) | 141 MiB (140–141) |
| 3D surface, before | 0.947 s (0.941–0.968) | 0.871 s (0.868–0.873) | 0.371 s (0.364–0.373) | 195 MiB (195–195) |
| 3D surface, after | 0.956 s (0.947–0.981) | 0.836 s (0.818–0.855) | 0.384 s (0.368–0.795) | 197 MiB (196–197) |
| Molecule, 500 atoms, before | 0.529 s (0.513–0.585) | 0.417 s (0.417–0.422) | 1.222 s (1.201–1.253) | – |
| Molecule, 500 atoms, after | 0.512 s (0.471–0.535) | 0.414 s (0.375–0.421) | 1.237 s (0.948–1.277) | – |
| Cartoon, 1URN, before | 0.442 s (0.432–0.477) | 0.331 s (0.331–0.334) | 0.949 s (0.829–0.982) | – |
| Cartoon, 1URN, after | 0.446 s (0.442–0.450) | 0.337 s (0.296–0.343) | 1.001 s (0.911–1.011) | – |
| Points, linear, before | 0.270 s (0.264–0.275) | 0.212 s (0.207–0.215) | 0.391 s (0.390–0.427) | 126 MiB (126–126) |
| Points, linear, after | 0.274 s (0.262–0.328) | 0.208 s (0.207–0.215) | 0.415 s (0.281–0.438) | 125 MiB (125–126) |
| Bars, flat, before | 0.538 s (0.501–0.563) | 0.480 s (0.449–0.485) | 0.354 s (0.352–0.367) | 138 MiB (138–138) |
| Bars, flat, after | 0.547 s (0.533–0.589) | 0.481 s (0.475–0.490) | 0.369 s (0.332–0.373) | 138 MiB (138–138) |
| Box plots, before | 0.700 s (0.686–0.706) | 0.650 s (0.647–0.661) | 0.496 s (0.490–0.514) | 145 MiB (145–145) |
| Box plots, after | 0.724 s (0.695–0.740) | 0.636 s (0.629–0.645) | 0.496 s (0.488–0.511) | 145 MiB (144–146) |
| Violins, before | 1.128 s (1.097–1.141) | 1.099 s (1.074–1.180) | 1.037 s (1.033–1.056) | 155 MiB (155–155) |
| Violins, after | 1.168 s (1.117–1.174) | 1.035 s (1.028–1.082) | 1.028 s (1.010–1.076) | 155 MiB (155–155) |
| Histogram bins, before | 0.394 s (0.386–0.401) | 0.328 s (0.319–0.328) | 0.278 s (0.268–0.282) | 130 MiB (130–130) |
| Histogram bins, after | 0.388 s (0.383–0.417) | 0.326 s (0.319–0.330) | 0.272 s (0.272–0.290) | 130 MiB (130–130) |
| Candles, before | 0.590 s (0.579–0.596) | 0.521 s (0.514–0.560) | 0.337 s (0.336–0.341) | 141 MiB (141–141) |
| Candles, after | 0.590 s (0.588–0.605) | 0.539 s (0.536–0.550) | 0.339 s (0.339–0.341) | 141 MiB (141–141) |
| Parallel coordinates, before | 0.365 s (0.354–0.370) | 0.281 s (0.273–0.300) | 0.240 s (0.239–0.392) | 146 MiB (146–146) |
| Parallel coordinates, after | 0.368 s (0.357–0.374) | 0.292 s (0.291–0.293) | 0.243 s (0.231–0.379) | 148 MiB (148–148) |
| Scatter, highlighted | 0.389 s (0.372–0.392) | 0.314 s (0.309–0.320) | 0.302 s (0.279–0.308) | 146 MiB (146–146) |
| Histogram, highlighted | 0.507 s (0.505–0.523) | 0.443 s (0.442–0.444) | 0.310 s (0.307–0.323) | 149 MiB (149–149) |
| Triangle mesh, highlighted | 0.424 s (0.419–0.457) | 0.351 s (0.337–0.360) | 0.663 s (0.609–0.702) | 146 MiB (146–147) |
| Parallel coordinates, highlighted | 0.517 s (0.515–0.518) | 0.439 s (0.432–0.448) | 0.233 s (0.231–0.396) | 155 MiB (155–155) |
| 3D surface, highlighted | 1.531 s (1.526–1.548) | 1.416 s (1.396–1.452) | 0.796 s (0.363–0.826) | 217 MiB (217–217) |

No existing scene is slower: every after median lies inside or near the
before range. The parallel coordinates' first pick is bimodal on both
sides (about 0.24 s or 0.38 s). The peak RSS of most column scenes is 1–2
MiB higher after, the same pool bytes: the larger modules (the
`SELECTION_ROWS_SHAPE` constant and the row set branches) take more
compiler memory; the browser's GPU process peak above shows no change.

A highlight costs its first frame the highlight pipeline's compile and
each later frame one more instanced draw of the set's rows: the scatter
highlights 512 of 4,096 points in 0.10 s more per later frame on
lavapipe, a CPU rasterizer drawing 512 rings. The 3D surface highlight
adds about 0.58 s per later frame whatever the row count; a single picked
surface sample costs the same before and after this change, so it is the
selected surface pass's own cost, not the row set's.
#776) before and this change after. The line modules grow by the fragment bodies moved, unchanged, into
`line_fragment`, `area_vertex` and `area_fragment` (the emit splices
`line_columnar.wgsl` but not the entries); the dash scan by
`line_arc_genomic.wgsl` and its entry; the bar modules by
`range_place.wgsl`, an identity the compiler inlines.

Scenes of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`: `track-linear` and
`track-genomic`, one dashed line of 4,096 samples filled to its baseline,
on a linear x and on a genomic x of four segments; `genes-linear` and
`genes-genomic`, 1,000 horizontal range bars with whiskers on four
tracks, the same two x axes. Before is PR #767 at cf57a529, after is this
change on that base, before the two-sum of #776 (whose own section shows
no timing change); runs alternate before and after, each in a fresh
process or
browser (lavapipe, Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`,
release, 480 × 360; headed Chromium with SwiftShader under Xvfb, 800 ×
500, the GPU process's peak RSS sampled every 0.1 s). Medians (min–max)
of three runs, six for `genes-linear` on SwiftShader, measured on
2026-12-25.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Track, linear, before | 0.437 s (0.431–0.447) | 0.278 s (0.274–0.284) | 0.229 s (0.223–0.251) | 136 MiB (134–136) |
| Track, linear, after | 0.440 s (0.430–0.443) | 0.276 s (0.273–0.297) | 0.235 s (0.230–0.245) | 136 MiB (136–137) |
| Track, genomic | 0.479 s (0.473–0.484) | 0.300 s (0.296–0.306) | 0.219 s (0.216–0.220) | 140 MiB (137–140) |
| Genes, linear, before | 0.475 s (0.469–0.477) | 0.419 s (0.417–0.429) | 0.264 s (0.261–0.270) | 139 MiB (139–139) |
| Genes, linear, after | 0.474 s (0.468–0.478) | 0.420 s (0.418–0.425) | 0.265 s (0.263–0.269) | 139 MiB (139–139) |
| Genes, genomic | 0.502 s (0.501–0.510) | 0.457 s (0.451–0.459) | 0.313 s (0.306–0.314) | 140 MiB (140–140) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Track, linear, before | 1.09 s (1.06–1.15) | 0.36 s (0.36–0.38) | 0.35 s (0.32–0.38) | 375 MiB (373–375) |
| Track, linear, after | 1.12 s (1.09–1.14) | 0.36 s (0.34–0.36) | 0.33 s (0.32–0.35) | 377 MiB (375–377) |
| Track, genomic | 1.37 s (1.30–1.50) | 0.37 s (0.36–0.38) | 0.55 s (0.49–0.61) | 403 MiB (384–409) |
| Genes, linear, before | 1.49 s (1.47–1.54) | 0.16 s (0.15–0.18) | 0.28 s (0.28–0.30) | 381 MiB (378–383) |
| Genes, linear, after | 1.45 s (1.29–1.51) | 0.17 s (0.14–0.23) | 0.29 s (0.26–0.34) | 381 MiB (375–385) |
| Genes, genomic | 0.98 s (0.98–1.04) | 0.14 s (0.14–0.15) | 0.99 s (0.95–1.01) | 413 MiB (409–414) |

The linear scenes' medians lie inside each other's ranges on both
drivers; the browser's `genes-linear` later frame overlaps background
compilation by a varying amount (its first three after runs read
0.19–0.23 s, the next three 0.14–0.16 s), so it was run six times. A
genomic chart pays for its own modules once. On lavapipe that is about
40 ms of first frame for a track and 30 ms of first frame plus 50 ms of
first pick for range bars. In the browser a genomic track's first frame
is about 0.25 s dearer (the genomic dash scan and line pipelines) and
its first pick 0.2 s (its genomic pick kernel). Genomic range bars draw
their first frame sooner than linear ones (their module is 40 % smaller
than the bar module), but their first pick is about 0.7 s dearer: the pick kernel
compiles from the genomic range bar module, which no other chart has
compiled, where a linear chart's kernel comes from the bar module already
in use. Later frames of a genomic chart are within the spread of a linear
one, and no pipeline of a chart without a genomic axis changes.

## Tile matrices (#648)

The tile matrix adds one module, `tile_matrix` (the shared fragments,
`tile_matrix/tile_input.wgsl` and `tile_matrix/tile_entry.wgsl`), compiled
only when a tile matrix is first drawn or picked (and by the full
prewarm), over the category bar pipeline layout: no binding or bind group
layout is added or changed. Per shader set it holds two render pipelines
(the draw and the picked entry's ring, each at the target's sample count)
and two compute pipelines (the typed pick and its reduction). Every other
module is byte-identical before and after (`MODULES_BY_SET`, both sets),
and so is every existing pipeline; the prewarm contract is regenerated to
list the new ones.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Tile matrix (`TILE_MATRIX_SHADER_BY_SET`), WGSL bytes | – | 54,582 | – | 71,973 |

Scenes `bars-flat` (lavapipe) and `bars-labels` (browser), the control,
and the new `tiles`, an oncoprint of 40 samples by 10 genes with 200
entries of three glyphs over grey background cells, of
`crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`. Before is integration/0.20 at
799ef363, after is this change; each run in a fresh process or browser
(lavapipe, Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release,
480 × 360; headed Chromium with SwiftShader under Xvfb, the GPU process's
peak RSS sampled every 0.1 s). Three runs each, medians (min–max),
measured on 2026-12-26. The lavapipe after build registers the tile
scene's three 200-value columns in every scene.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Bars, before | 0.441 s (0.434–0.463) | 0.383 s (0.383–0.468) | 0.283 s (0.283–0.289) | 137 MiB (136–137) |
| Bars, after | 0.436 s (0.433–0.437) | 0.384 s (0.383–0.393) | 0.281 s (0.281–0.282) | 138 MiB (138–138) |
| Tiles | 0.299 s (0.298–0.301) | 0.255 s (0.252–0.256) | 0.165 s (0.164–0.169) | 133 MiB (133–134) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Bars, before | 1.20 s (1.16–1.40) | 0.10 s (0.09–0.10) | 0.84 s (0.83–1.01) | 417 MiB (416–425) |
| Bars, after | 1.18 s (1.11–1.19) | 0.10 s (0.10–0.11) | 0.91 s (0.88–0.99) | 419 MiB (396–424) |
| Tiles | 0.48 s (0.47–0.48) | 0.03 s (0.03–0.03) | 0.67 s (0.66–0.71) | 396 MiB (394–400) |

The bar scene's medians lie inside each other's ranges: no existing module
changed. The tile scene's first pick includes the compile of its own pick
kernels, which no other chart needs.

The tile matrix module's own compile, from the compilation capture
(`all_shader_compilation_times_and_entry_coverage`, lavapipe, one run):

| Pipeline | Basic, 1 sample | Basic, 4 samples | Full, 1 sample | Full, 4 samples |
|---|---:|---:|---:|---:|
| Tile matrix module | 3.7 ms | 4.0 ms | 5.5 ms | 6.5 ms |
| Draw | 33 ms | 35 ms | 68 ms | 74 ms |
| Picked entry ring | 14 ms | 14 ms | 33 ms | 35 ms |
| Typed pick | 19 ms | – | 45 ms | – |
| Pick reduction | 6 ms | – | 7 ms | – |

The first browser measurement failed: Tint refused the draw's `fwidth`
after a branch on a fragment input (uniform control flow), which naga, the
validator of the WGSL tests, does not check. The derivative is now taken
before any branch; the numbers above are after that fix.

## Polygon series (#650)

The polygon series draws filled polygons with exact even-odd area
coverage in the fragment (SHADER_COMMON §5.35). One module is new,
`polygon` (`POLYGON_SHADER_BY_SET`), compiled only when a panel first
draws a polygon series (and by the full prewarm): a draw and a highlight
render pipeline per target, and a pick kernel with its reduction, created
by the first polygon pick. `edge_cover` and `ramp_integral` moved
unchanged from `annotation_marks.wgsl` into
`data_render/common/area_coverage.wgsl`, which the annotation marks
module now splices first; no other existing module changed. The prewarm
contract goes from 342 to 348 pipelines (255 → 259 render, 87 → 89
compute) and from 69 to 72 layouts. The renderer creates one bind group
layout more at start (the polygon layout) and the data pick bundle one
pipeline layout more; neither compiles a shader.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Polygon, WGSL bytes | – | 39,564 | – | 56,955 |
| Annotation marks, WGSL source bytes | 4,446 | 5,028 | 4,446 | 5,028 |

The annotation marks module grows by the shared fragment's header
comment; its functions are the same.

Scenes of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`: `cells`, 2,000 hexagonal
polygons (every fifth with a hexagonal hole, 13,600 vertices) coloured by
eight categories at fill opacity 0.8 with a 1 px outline; `points-linear`
and `bars-labels`, existing scenes, before and after. Before is
integration/0.20 at 01007e8c, after is this change; runs alternate before
and after, each in a fresh process or browser (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium
with SwiftShader under Xvfb, 800 × 500, the GPU process's peak RSS
sampled every 0.1 s). Medians (min–max) of three runs, measured on
2026-12-26.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Cells (polygons) | 0.242 s (0.240–0.263) | 0.189 s (0.187–0.199) | 0.162 s (0.160–0.163) | 127 MiB (126–128) |
| Points, linear, before | 0.218 s (0.215–0.236) | 0.172 s (0.170–0.172) | 0.245 s (0.244–0.246) | 125 MiB (123–125) |
| Points, linear, after | 0.220 s (0.216–0.221) | 0.169 s (0.168–0.172) | 0.241 s (0.241–0.243) | 124 MiB (124–125) |
| Bars with labels, before | 0.673 s (0.671–0.676) | 0.617 s (0.610–0.620) | 0.592 s (0.589–0.595) | 149 MiB (149–149) |
| Bars with labels, after | 0.672 s (0.671–0.675) | 0.615 s (0.615–0.617) | 0.591 s (0.584–0.601) | 149 MiB (149–149) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Cells (polygons) | 0.81 s (0.79–0.86) | 0.39 s (0.38–0.41) | 0.40 s (0.38–0.41) | 382 MiB (377–393) |
| Points, linear, before | 0.56 s (0.52–0.58) | 0.16 s (0.11–0.16) | 0.23 s (0.19–0.29) | 394 MiB (392–395) |
| Points, linear, after | 0.50 s (0.48–0.55) | 0.09 s (0.09–0.10) | 0.26 s (0.22–0.27) | 393 MiB (384–397) |

The existing scenes' medians lie inside each other's ranges on lavapipe;
in the browser every after range overlaps its before range except the
later frame, which is faster after and has nothing in this change that
reaches it (the scene draws no polygon and compiles no polygon pipeline):
browser background noise. The cells scene's later frame is the fragment
walk over each hexagon's 6 or 12 edges at 800 × 500 on a software
rasterizer; a polygon's cost is its box pixels times its edges (§5.35).

## Ribbons and arcs (#649)

Ribbons add two modules and no binding, layout or pipeline any other chart
uses. The ribbon module (`common/ribbon.wgsl`, `ribbon_place.wgsl` and
`ribbon_entry.wgsl` over the category bar group 3 and the bar pick
plumbing) and the genomic ribbon module (the same with
`ribbon_place_genomic.wgsl` and the genomic binding fragment) are each
compiled when a chart first draws or picks ribbons; neither is prewarmed.
The prewarm contract lists their pipeline descriptors, as it lists the
molecule pipelines, because the compilation test measures them; no
prewarm compiles them. Per shader set and target that is
two render pipelines per module (draw and the picked highlight), and one
compute pipeline per module (the typed pick).

| Module | Basic | Full |
|---|---:|---:|
| Ribbon, WGSL bytes | 151,716 | 169,107 |
| Genomic ribbon, WGSL bytes | 156,085 | 173,476 |

Every other module is byte for byte the size it was at 0cd3310b (the
measurement binary prints them all; they match the "after" column of
"Genomic lines, fills and range bars" above).

Scenes of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`: `ribbon-bands`, 1,000
translucent bands between two lanes on a linear x; `ribbon-genomic`, the
same on a genomic x of four segments; `ribbon-chords`, 1,000 chords on a
polar chart; `ribbon-arcs`, 1,000 dashed arcs over one lane. The controls
`genes-linear` and `points-linear` (lavapipe only for the latter) run
before (integration/0.20 at 0cd3310b) and after, alternating, each in a
fresh process or browser (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium
with SwiftShader under Xvfb, 800 × 500, the GPU process's peak RSS sampled
every 0.1 s). Medians (min–max) of three runs, six for the browser
control, measured on 2026-12-26.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Genes, linear, before | 0.665 s (0.647–0.687) | 0.581 s (0.580–0.587) | 0.365 s (0.363–0.376) | 141 MiB (140–142) |
| Genes, linear, after | 0.671 s (0.651–0.676) | 0.579 s (0.576–0.606) | 0.371 s (0.364–0.381) | 141 MiB (140–141) |
| Points, linear, before | 0.299 s (0.294–0.304) | 0.233 s (0.231–0.234) | 0.342 s (0.340–0.343) | 126 MiB (126–127) |
| Points, linear, after | 0.308 s (0.305–0.314) | 0.235 s (0.232–0.241) | 0.343 s (0.334–0.434) | 126 MiB (125–126) |
| Ribbon bands | 0.578 s (0.559–0.599) | 0.476 s (0.471–0.482) | 0.428 s (0.423–0.433) | 160 MiB (160–161) |
| Ribbon bands, genomic | 0.641 s (0.627–0.671) | 0.555 s (0.543–0.579) | 0.485 s (0.480–0.507) | 161 MiB (161–162) |
| Ribbon chords | 1.170 s (1.164–1.198) | 1.072 s (1.067–1.076) | 1.280 s (1.254–1.283) | 198 MiB (198–198) |
| Ribbon arcs, dashed | 0.602 s (0.592–0.618) | 0.510 s (0.488–0.515) | 0.470 s (0.467–0.476) | 160 MiB (160–160) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Genes, linear, before | 2.01 s (1.62–2.31) | 0.25 s (0.24–0.45) | 0.87 s (0.35–1.52) | 420 MiB (416–427) |
| Genes, linear, after | 1.81 s (1.46–1.96) | 0.25 s (0.22–0.36) | 0.50 s (0.38–0.73) | 426 MiB (410–434) |
| Ribbon bands | 1.18 s (1.16–1.19) | 0.64 s (0.63–0.67) | 1.33 s (1.18–1.36) | 433 MiB (432–433) |
| Ribbon bands, genomic | 1.25 s (1.21–1.25) | 0.65 s (0.62–0.67) | 1.30 s (1.26–1.32) | 443 MiB (442–447) |
| Ribbon chords | 3.00 s (2.93–3.13) | 1.75 s (1.73–1.80) | 4.63 s (4.49–5.00) | 556 MiB (552–558) |
| Ribbon arcs, dashed | 1.16 s (1.08–1.17) | 0.67 s (0.67–0.70) | 1.34 s (1.21–1.35) | 440 MiB (437–442) |

The controls' before and after medians lie inside each other's ranges on
lavapipe; in the browser the control is noisy (its first pick spans 0.35
to 1.52 s before) and the after runs are no slower. A ribbon chart pays
for its module once, about the cost of the bar module's first use.

Cost that grows with the data (rule 10: measured, not capped). Every link
is `6 × (K + caps)` vertices, `K` 32 to 256 from the plot's size, so the
vertex work is proportional to the links: on lavapipe 2,000,000 bands
export in 92 s and 2,000,000 strokes in 151 s at 480 × 320
(`two_million_links_draw_and_pick`). The pick walks each link's outline
(`2K + 2` points, plus `K / 2` cap points through the polar transform on a
polar chart): a rectangular link outside the cursor's reach leaves after
its control polygons' box, while a polar chord walks its outline whole.
The chord scene's pick lands where all 1,000 chords cross, which is its
worst case: about 0.8 s more than the band scene on lavapipe and 3.3 s on
SwiftShader. A box for the polar caps was tried; it made the kernel's
compile dearer (lavapipe first pick 2.1 s) than the walks it saved, so it
was not kept. The chord scene's later frame is fill-bound: each of the
1,000 translucent chords crosses the circle.
## Polygon edge index (#650)

A polygon's fragment walked every edge of its polygon, so a polygon of many
vertices over much of the plot cost its box pixels times its edges: on an
Apple M4 (Metal) a polygon of 100,000 vertices took 5.5 s to export at 1x
and 20.9 s at 2x, and one of 1,000,000 was not drawn at all (the GPU
stopped the draw). Each draw and pick of a polygon longer than one run now
first builds an edge index on the GPU, in its own pixel frame, and the walk
skips the runs of vertices whose box misses the square around the pixel, adds a run wholly left of the
pixel from its two ends, and draws a run under 1/16 pixel as its chord
(SHADER_COMMON §5.35). The image is the full walk's, bit for bit
(`the_edge_index_draws_the_same_pixels_wherever_the_runs_fall`), except
where runs are drawn as chords, within one level
(`a_small_circle_of_a_million_vertices_draws_as_a_coarse_one`). A series
whose polygons all have at most 33 vertices builds no index and walks as
before.

The `polygon` module gains one compute entry, `polygon_index_build`, one
pipeline for its three levels (the dispatch's depth names the level), and
one read binding (4) in its group 2; the build binds its own group 2 (the
pool, the params and the index it writes at binding 5). Each polygon pass
(fill, highlight, pick) now has two entries: the plain one walks every
edge and never reaches the index code, the `_indexed` one walks through
the index. A series gets the indexed pipelines and the build only when one
of its polygons has more than 33 vertices, so a chart of small polygons
compiles only the plain ones, as small as before the index. The prewarm
contract goes from 374 to 380 pipelines (283 render, 95 → 97 compute) and
from 74 to 75 layouts. The screen's target and the exports share the
index pipeline; the pick bundle creates its own with the first pick of an
indexed series. Scratch per draw: 32 B per 32, per 1,024 and per 32,768
vertices, about one byte per vertex, dropped after the draw.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Polygon, WGSL bytes | 39,929 | 58,311 | 57,320 | 75,702 |

Pipeline compile times on lavapipe (`all_shader_compilation_times_and_entry_coverage`,
release, Mesa's cache off, two runs each, both sets of a run shown; for a
polygon series the full set is the module of a chart with a probability
axis, as polygons refuse axis breaks and polar coordinates):

| Pipeline | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Fill | 12 ms | 13–14 ms | 45–46 ms | 49–62 ms |
| Highlight | 9–12 ms | 10 ms | 40–43 ms | 44–49 ms |
| Pick | 12–13 ms | 12–14 ms | 34–39 ms | 31–34 ms |
| Fill, indexed (new) | – | 21–23 ms | – | 96–105 ms |
| Highlight, indexed (new) | – | 18–21 ms | – | 95–111 ms |
| Pick, indexed (new) | – | 24 ms | – | 109–111 ms |
| Index build (new) | – | 5 ms | – | 20–25 ms |

Scenes of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`: `cells` (2,000 hexagons, as in the
polygon series section), `polygon-ring` (new: one polygon of 5,000 vertices
with a hole of 500 over most of the plot) and `points-linear` (no polygon),
before (a7947e5c) and after, alternating, each in a fresh process (lavapipe:
Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; browser:
Chromium with SwiftShader). Medians (min–max) of three runs, measured on
2026-12-26.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Cells, before | 0.244 s (0.243–0.337) | 0.032 s (0.029–0.033) | 0.163 s (0.163–0.169) | 127 MiB (126–127) |
| Cells, after | 0.245 s (0.241–0.246) | 0.030 s (0.029–0.030) | 0.176 s (0.159–0.187) | 128 MiB (128–129) |
| One ring of 5,500 vertices, before | 0.982 s (0.973–1.033) | 0.752 s (0.725–0.818) | 0.160 s (0.159–0.161) | 127 MiB (127–127) |
| One ring of 5,500 vertices, after | 0.369 s (0.360–0.386) | 0.034 s (0.034–0.039) | 0.278 s (0.275–0.285) | 135 MiB (134–135) |
| Points, linear, before | 0.258 s (0.234–0.333) | 0.019 s (0.018–0.019) | 0.262 s (0.261–0.272) | 127 MiB (126–127) |
| Points, linear, after | 0.230 s (0.227–0.326) | 0.019 s (0.018–0.022) | 0.310 s (0.240–0.325) | 125 MiB (125–125) |

The points rows were measured on 33c94f64 (the scene draws no polygon at
all); the polygon rows on the final code. The ring's first pick adds the
indexed pick kernel and the index build (+0.12 s), the price of its index.

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Cells, before | 0.97 s (0.85–0.99) | 0.49 s (0.46–0.49) | 0.50 s (0.49–0.62) | 390 MiB (384–396) |
| Cells, after | 0.91 s (0.90–0.92) | 0.48 s (0.47–0.49) | 0.38 s (0.37–0.50) | 385 MiB (383–399) |
| One ring of 5,500 vertices, before | device lost (2 of 3); the third 19.8 s | 21.1 s | 28.6 s | 381 MiB (378–383) |
| One ring of 5,500 vertices, after | 2.71 s (2.55–2.94) | 1.85 s (1.75–1.87) | 2.30 s (2.29–2.68) | 406 MiB (404–407) |

Apple M4 (Metal, `cargo run --release -p figgy-renderer --example
polygon_bench`, 1200 × 900, medians of three runs, later export at 1x /
2x), on 3cda137e (before the plain and indexed entries were split, which
changes no indexed draw). Before is 663e41be (the polygon series without
the index):

| Case | Before | After |
|---|---:|---:|
| 1 polygon, 10,000 vertices | 0.58 / 2.23 s | 16 / 58 ms |
| 1 polygon, 100,000 vertices | 5.53 / 20.9 s | 19 / 68 ms |
| 1 polygon, 1,000,000 vertices | not drawn (GPU reset) | 31 / 85 ms |
| 10 polygons, 100,000 vertices each | 4.76 / 17.9 s | 30 / 83 ms |
| 2,000,000 cells of 14 vertices | 0.61 / 0.67 s | 0.48 / 0.57 s |

On the M4 every `polygon_render` test passes (three runs), among them a
circle a few pixels across of a million vertices, which Metal had reset
the GPU on (an empty frame) before the index and before the chords; its
walk now takes 127 to 383 steps per pixel.

**No regression for small polygons.** A first version compiled the
indexed walk into every polygon pipeline: a chart of 2,000 hexagons, which
never uses the index, drew its first frame 75 ms later on lavapipe and
0.33 s later on SwiftShader. Since the plain and indexed entries are apart,
such a chart compiles only the plain pipelines and its first frame, later
frame, first pick and memory lie within the before runs' ranges on both.
A series with a polygon longer than 33 vertices compiles the indexed
pipelines (about twice the plain ones' compile time, table above) and
pays the index build per draw and pick; its draws are tens to hundreds of
times faster (Metal, lavapipe), the ring SwiftShader lost the device on
draws, and a polygon of a million vertices draws at all. The points scene,
which draws no polygon, is unchanged.

## Export fixes (#790, #792, #795)

`material_surface` and `material_texture` (`common/material.wgsl`) take the
display scale, so Hatch's stripe limit reads the unit in logical pixels, and
a stripe lightens a fill darker than luminance 0.2 (`MATERIAL_HATCH_DARK`).
A bar passes its `effects.y`, a sector its formerly reserved `effects.x`
(now the display scale), a surface `SurfaceParams.display_scale` (a former
padding word; the uniform stays 80 bytes). No binding, bind group layout,
entry point or pipeline is added or removed; the prewarm contract is
regenerated (source keys only). On the Rust side the bar emit compiles only
the entries an export's layers use (was: all 13 with the first bar layer),
and an export builds its pipelines over the renderer's shader modules and
keeps the modules it compiled.

WGSL bytes of the assembled modules that change (every other module is
unchanged):

| Module | Basic set | Full set |
|---|---:|---:|
| `bar` | 289,650 → 290,357 | 307,041 → 307,748 |
| `bar_emit` | 223,847 → 224,554 | 241,238 → 241,945 |
| `bar_range_genomic` | 176,281 → 176,988 | 193,672 → 194,379 |
| `field` | 140,567 → 141,262 | 163,487 → 164,182 |
| `surface` | 100,188 → 100,981 | 123,108 → 123,901 |
| `tri_surface` | 104,204 → 104,997 | 127,124 → 127,917 |
| `molecule` | 60,409 → 61,056 | 77,800 → 78,447 |
| `cartoon` | 64,868 → 65,515 | 82,259 → 82,906 |
| `radial` (own assembly) | +707 | |

Scenes: `bars-flat` with `FIGGY_MEASURE_MARKS` (flat rounded bars, the
bar module and the bar emit) of `crates/renderer/tests/value_label_measure.rs`,
`pie` of `radial_measure.rs`; in the browser `bars-labels` of
`crates/web/tests/value_label_timing.rs`, built with the new
`FIGGY_MEASURE_EXPORTS` (two PNG exports and a PDF export after the screen
drew), and `pie` of `radial_timing.rs`. Before is integration/0.20 at
7ddc6d6a; after is this change. Measured on 2026-12-26 (lavapipe, Mesa
25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release, each run in a fresh
process; headed Chromium with SwiftShader under Xvfb, each run in a fresh
browser), before and after alternating, median (min–max).

lavapipe, 3 runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Bars, before | 0.445 s (0.444–0.506) | 0.394 s (0.393–0.398) | 0.293 s (0.290–0.306) | 202 MiB (200–202) |
| Bars, after | 0.451 s (0.450–0.459) | 0.388 s (0.384–0.444) | 0.297 s (0.296–0.377) | 174 MiB (174–175) |
| Pie, before | 1.686 s (1.675–1.782) | 0.016 s (0.015–0.018) | 0.053 s (0.053–0.056) | 188 MiB (188–188) |
| Pie, after | 1.682 s (1.675–1.710) | 0.015 s (0.014–0.016) | 0.054 s (0.052–0.054) | 189 MiB (188–189) |

The bars' SVG export with marks, lavapipe: the first export 0.448 s
(0.427–0.487) before, 0.198 s (0.193–0.199) after; a later one 0.074 s
(0.073–0.082) before, 0.054 s (0.051–0.054) after; the PDF export with
marks 0.087 s (0.077–0.104) before, 0.054 s (0.053–0.059) after. The
first export compiles one of the bar emit's 13 entries (the category
bars'). The peak RSS at the end falls by 28 MiB for the same
reason. The files are byte for byte the same (42,701 B SVG, 13,129 B PDF).

Chromium + SwiftShader, bars 6 runs a side (three in each order), pie 3:

| Scene | First frame | Later frame | First pick | First PNG export | Later PNG export | PDF export |
|---|---:|---:|---:|---:|---:|---:|
| Bars, before | 2127 ms (1543–2618) | 117 ms (108–166) | 1207 ms (468–1684) | 1476 ms (1272–1760) | 255 ms (217–1272) | 282 ms (256–311) |
| Bars, after | 2087 ms (1454–2630) | 132 ms (107–141) | 879 ms (509–1617) | 1575 ms (1342–1747) | 242 ms (187–281) | 291 ms (248–318) |
| Pie, before | 10013 ms (9478–11225) | 1278 ms (1224–1650) | 2.9 ms (2.8–2.9) | | | |
| Pie, after | 10974 ms (9668–11437) | 1428 ms (1284–1532) | 3.8 ms (2.7–5.5) | | | |

Every median is inside the other side's range. The first three bar runs
put the after side's first frame at 2431 against 1559 ms, past the before
side's range; three more in the opposite order closed it (the first frame
and the first pick trade places with the picker's warm-up on both sides).
In the browser the PNG export does not get faster: the screen had already
compiled the modules the export reuses, and the export's pipelines are
still created per export; keeping them is #795's approved design.

## Tile matrix marker orientation (#660)

A tile matrix marker glyph flips its cell offset to the marker shapes' y-up
frame (`tile_distance` in `tile_matrix/tile_input.wgsl`), so a filled
triangle points up. Only the `tile_matrix` module changes; no binding,
pipeline or other module does.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Tile matrix (`TILE_MATRIX_SHADER_BY_SET`), WGSL bytes | 54,582 | 54,659 | 71,973 | 72,050 |

Scene `tiles` of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs` (#648). Before is integration/0.20
at a671909f, after is this change, each run in a fresh process or browser
(lavapipe, `MESA_SHADER_CACHE_DISABLE=true`, release; headed Chromium with
SwiftShader under Xvfb, the GPU process's peak RSS sampled every 0.1 s).
Three runs each, medians (min–max), measured on 2026-12-26.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Tiles, before | 0.308 s (0.305–0.334) | 0.260 s (0.258–0.260) | 0.168 s (0.167–0.172) | 134 MiB (132–134) |
| Tiles, after | 0.311 s (0.308–0.326) | 0.264 s (0.260–0.298) | 0.171 s (0.167–0.172) | 133 MiB (132–133) |

Chromium + SwiftShader, before and after runs interleaved:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Tiles, before | 0.50 s (0.46–0.53) | 0.03 s (0.03–0.04) | 0.55 s (0.51–0.56) | 393 MiB (381–394) |
| Tiles, after | 0.49 s (0.47–0.52) | 0.04 s (0.03–0.04) | 0.54 s (0.51–0.55) | 399 MiB (391–399) |

A first batch that ran the three after runs and then the three before runs,
right after the builds, measured the after first pick at 0.75 s
(0.74–0.80) against 0.54 s (0.53–0.54); the interleaved runs above do not
repeat it, and each range holds the other's median.

## Annotation marks: edge coverage on Metal (#603)

`edge_cover` (now in the shared fragment
`data_render/common/area_coverage.wgsl`) settles a part of an edge that
lies wholly right of the pixel (coverage 1) or wholly left of it (coverage
0) before the general formula, and the general formula takes the part's
ends in order, so its divisor is positive. On Metal, one pixel row of a
coverage tile could keep a winding of about 0.8 from a dot of a dotted
stroke to the tile's right edge (`decoration_oracle`
`auto_layout_i2_every_hit_region_is_the_drawn_outline`, annotation_5 at
2x). The tile's edges were the same to the bit on Metal and lavapipe, so
the backend's arithmetic made the difference; with this change the test
passes on Metal (Apple M4) and the image on lavapipe is unchanged within
the existing tolerance test. No binding, layout, entry point or pipeline
changed. The module grows from 4,446 to 4,811 bytes.

Compile times, before (0f2d0de0) and after, median of three runs.
Lavapipe (Mesa, shader cache off) from
`all_shader_compilation_times_and_entry_coverage`, the range over the
module's four compiles and the pipeline's four variants; SwiftShader from
`ci/shader_compile.cjs` over the module and its two pipelines alone:

| Item | before | after |
|---|---:|---:|
| lavapipe, module | 0.93–1.18 ms | 1.05–1.28 ms |
| lavapipe, pipeline | 3.22–4.73 ms | 3.08–3.40 ms |
| SwiftShader, module | 2.0 ms (1.8–7.1) | 1.9 ms (1.8–2.2) |
| SwiftShader, pipeline 1x | 15.8 ms (14.3–30.6) | 15.2 ms (15.1–15.8) |
| SwiftShader, pipeline 4x | 12.1 ms (11.9–15.4) | 12.3 ms (12.1–12.7) |

Within the spread of the runs.

The polygon series (#650) moved `edge_cover` into the shared
`area_coverage.wgsl` fragment while this fix was open, so the fix lands
there and reaches the polygon module too: its two modules grow by the same
365 bytes (39,564 to 39,929 and 56,955 to 57,320; the annotation marks
module, now with the fragment's header comment, 5,029 to 5,394). Lavapipe,
same test, median of three runs (range), before is 57958a60:

| Item | before | after |
|---|---:|---:|
| lavapipe, polygon module | 6.01 ms (5.49–6.60) | 5.35 ms (4.73–5.60) |
| lavapipe, polygon pipeline | 49.9 ms (43.4–51.7) | 41.7 ms (41.5–48.8) |
| lavapipe, selected polygon pipeline | 39.2 ms (38.1–39.7) | 36.4 ms (36.0–36.4) |
| lavapipe, polygon pick pipeline | 34.5 ms (27.9–35.7) | 31.9 ms (31.0–34.3) |
| lavapipe, polygon pick reduction | 8.8 ms (7.8–10.0) | 7.9 ms (7.5–8.5) |

Within the spread of the runs; SwiftShader was not run again for the
polygon module.

## Shared category order tables and ordered category bars (#647)

The tile matrix's inverse order tables move out of each series' lane table
into the column pool, one `u32` index column per `category_order`
allocation, read through the pool binding the module already has
(`tile_slot`: `bitcast<u32>(tile_pool[order + index])` where it read
`tile_lanes[order + index]`). Category bars read the same table:
`CategoryBarParams` names it in a word that was reserved (the uniform
stays 80 bytes), and `category_bar` (`common/category_bars.wgsl`) maps a
bar's category position to its slot through it when the word is set
(`category_order_slot`, `category_u32_pair`). No binding, bind group
layout, entry point or pipeline is added or removed; the prewarm contract
is regenerated (only the changed modules' source keys move).

WGSL bytes of the assembled modules that change (the others are
byte-identical):

| Module | Basic set | Full set |
|---|---:|---:|
| `bar` | 289,650 → 291,689 | 307,041 → 309,080 |
| `bar_emit` (vector marks) | 223,847 → 225,886 | 241,238 → 243,277 |
| `bar_range_genomic` | 176,281 → 178,320 | 193,672 → 195,711 |
| `tile_matrix` | 54,582 → 54,760 | 71,973 → 72,151 |

Scenes `bars-labels` (two grouped category bar series with value labels:
the bar module's category bars, which now carry the order branch) and
`tiles` (the oncoprint) of `crates/renderer/tests/value_label_measure.rs`
and `crates/web/tests/value_label_timing.rs`, neither on an ordered axis:
the cost of the new code where it is not used. Before is integration/0.20
at 43210f75 with its own contract, after is this change; each run in a
fresh process or browser, before and after alternating and the order
swapped every other pair. Measured on 2026-12-26 (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium
with SwiftShader under Xvfb, the GPU process's RSS sampled every 0.1 s).
Medians (min–max).

lavapipe (bars 9 runs a side, tiles 6):

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Bars, before | 0.839 s (0.710–0.899) | 0.756 s (0.669–1.065) | 0.746 s (0.649–0.768) | 181 MiB (180–182) |
| Bars, after | 0.887 s (0.776–1.209) | 0.800 s (0.670–1.173) | 0.761 s (0.702–0.836) | 182 MiB (181–184) |
| Tiles, before | 0.384 s (0.336–0.421) | 0.337 s (0.315–0.349) | 0.223 s (0.215–0.281) | 161 MiB (160–162) |
| Tiles, after | 0.391 s (0.359–0.448) | 0.314 s (0.264–0.357) | 0.222 s (0.214–0.292) | 161 MiB (161–162) |

Chromium + SwiftShader (bars 8 runs a side, tiles 3):

| Scene | First frame | Later frame | Picker warm-up | First pick | GPU process peak |
|---|---:|---:|---:|---:|---:|
| Bars, before | 1711 ms (1560–2084) | 123 ms (113–176) | 10 ms (7–19) | 1297 ms (969–1387) | 389 MiB (374–397) |
| Bars, after | 1772 ms (1610–3198) | 136 ms (92–142) | 12 ms (10–20) | 1245 ms (1153–1904) | 395 MiB (389–404) |
| Tiles, before | 671 ms (637–680) | 40 ms (38–49) | 338 ms (310–345) | 720 ms (709–900) | 372 MiB (367–372) |
| Tiles, after | 684 ms (671–689) | 42 ms (39–50) | 303 ms (297–315) | 662 ms (659–826) | 367 MiB (362–371) |

Every median lies inside the other side's range. The bar scene's first
frame spreads widely on SwiftShader on both sides (two after runs at
2.5 and 3.2 s, one before run at 2.1 s); the module grew by 2,039 bytes,
0.7%. A first browser run without the regenerated contract moved
SwiftShader's work between the first frame and the picker warm-up (the
prewarm skipped the bar module, whose source key had changed); the
numbers above are with the regenerated contract.

The changed pipelines' compile, from the compilation capture
(`all_shader_compilation_times_and_entry_coverage`, lavapipe, one run,
after): category bar draw 68 ms (basic, 1 sample) and 186 ms (full,
4 samples), its picked bar 59 and 106 ms, its typed pick 66 and 103 ms;
tile matrix draw 45 and 97 ms, its typed pick 29 and 62 ms.

## Kept export pipelines (#795)

No WGSL, pipeline descriptor, binding or layout changes: the export
target's pipeline set is kept by the renderer after an export instead of
being dropped, and `prepare_export` builds it ahead. Before = 0869f2dc
(the export fixes above), after = this change, median of three.

Lavapipe, `value_label_measure` scene `bars-flat` (release, with
`FIGGY_MEASURE_MARKS`). The scene's "frames" are PNG exports at 1x.

| | before | after |
|---|---|---|
| first PNG export | 0.427 s (0.424–0.434) | 0.426 s (0.426–0.429) |
| later PNG export | 0.361 s (0.361–0.364) | 0.015 s (0.015–0.015) |
| first pick | 0.279 s (0.278–0.282) | 0.273 s (0.271–0.281) |
| first SVG marks export | 0.185 s | 0.144 s (0.143–0.146) |
| later SVG marks export | 0.048 s (0.048–0.049) | 0.008 s |
| PDF marks export | 0.049 s (0.048–0.051) | 0.010 s |
| peak RSS after first export | 138 MiB | 138 MiB |
| RSS at the end | 176 MiB (176–177) | 176 MiB (175–176) |

Chromium with SwiftShader, `value_label_timing` scene `bars-labels`
(`FIGGY_MEASURE_EXPORTS`). In the browser the export's pipelines come
from the export compile queue's cache, so a later export was already
cheap; `prepareExport` moves most of the first export's cost ahead of it.

| | before | after | after, with `prepareExport` first |
|---|---|---|---|
| first frame | 1172.5 ms (1170.6–1180.8) | 1164.8 ms (1141.4–1179.4) | 1152.4 ms (1120.9–1218.7) |
| later frame | 102.5 ms (94.7–103.1) | 99.6 ms (96.3–106.9) | 99.0 ms (97.9–101.4) |
| first pick | 900.4 ms (847.6–970.6) | 910.3 ms (884.6–937.0) | 873.7 ms (830.8–1045.0) |
| `prepareExport` | | | 475.8 ms (440.1–498.2) |
| first PNG export | 1057.7 ms (1056.7–1133.8) | 1050.4 ms (1026.4–1066.0) | 643.3 ms (617.9–648.2) |
| later PNG export | 174.3 ms (163.2–189.0) | 180.8 ms (178.4–185.8) | 201.8 ms (179.6–203.2) |
| PDF export | 232.0 ms (224.6–242.8) | 229.9 ms (207.8–251.7) | 208.2 ms (207.0–210.5) |

Cost: the kept pipelines stay in driver memory until
`release_export_pipelines`; the end RSS above does not move.

## Edge series (#669)

The edge series draws a network's edges as a fifth input form of the
vector module (rule 9): one new module, `vector_edges`
(`VECTOR_EDGES_SHADER_BY_SET`, SHADER_COMMON "Edge form"), compiled only
when a panel first draws an edge series (and by the full prewarm): a draw
and a selection render pipeline per target, and a pick kernel with its
reduction, created by the first edge pick. No existing module changed:
every other module is byte for byte the size it was at a7947e5c (the
measurement binary prints them all). No new bind group layout; the data
pick bundle has one pipeline layout more. The prewarm contract goes from
374 to 380 pipelines (279 → 283 render, 95 → 97 compute) and from 74 to
75 layouts.

| Module | Basic | Full |
|---|---:|---:|
| Vector edges, WGSL bytes | 75,340 | 92,731 |

Scenes of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`: `edges`, 1,000 nodes on a
40 × 25 grid and 3,000 edges between rows `k` and `37k + 11` (mod
1,000), most of them crossing much of the plot: 2,000 straight with a bar
head and 1,000 bent (17 pieces each) with an arrow head; the controls
`points-linear` and `bars-labels` (lavapipe) and `points-linear`
(browser), before (integration/0.20 at a7947e5c) and after, alternating,
each in a fresh process or browser (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium
with SwiftShader under Xvfb, 800 × 500, the GPU process's peak RSS
sampled every 0.1 s). Medians (min–max) of three runs, measured on
2026-12-26.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Edges | 0.576 s (0.570–0.611) | 0.080 s (0.075–0.080) | 0.696 s (0.626–0.924) | 154 MiB (154–154) |
| Points, linear, before | 0.302 s (0.269–0.338) | 0.022 s (0.020–0.025) | 0.382 s (0.333–0.393) | 126 MiB (124–126) |
| Points, linear, after | 0.278 s (0.278–0.377) | 0.023 s (0.020–0.023) | 0.322 s (0.289–0.379) | 128 MiB (127–128) |
| Bars with labels, before | 0.873 s (0.788–0.955) | 0.020 s (0.020–0.021) | 0.792 s (0.790–0.804) | 151 MiB (150–152) |
| Bars with labels, after | 0.903 s (0.864–0.903) | 0.021 s (0.021–0.021) | 0.832 s (0.787–0.917) | 152 MiB (149–152) |

## Diagonal fields (#663)

`field_lookup` (`common/field_grid.wgsl`) maps a chart point `(x, d)` of a
diagonal field to the cell coordinates `(x − d/2, x + d/2)` behind a new flag
bit, `FIELD_DIAGONAL` (512), and the y coordinate column is located on the x
axis when the bit is set (`field_y_axis`); the picked outline measures its
distance to the diamond's edges through the lookup's gradients. No binding,
bind group layout, entry point or pipeline is added or removed; the prewarm
contract is regenerated (source keys only). Every module that includes the
field grid grows by 2,119 bytes, and `field`, whose pick and outline change
too, by 2,798:

| Module | Basic set | Full set |
|---|---:|---:|
| `field` | 141,262 → 144,060 | 164,182 → 166,980 |
| `tri_mesh` | 110,035 → 112,154 | 132,955 → 135,074 |
| `surface` | 100,981 → 103,100 | 123,901 → 126,020 |
| `tri_surface` | 104,997 → 107,116 | 127,917 → 130,036 |
| `contour_anchor` | 69,403 → 71,522 | 92,323 → 94,442 |

Scenes `heatmap` (a 200 × 200 grid heatmap, new), `hic-diagonal` (the same
matrix turned 45°, new; after only) and `hexbin` of
`crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`. Before is integration/0.20 at
a1b3faa7 with the two new scenes added; after is this change. Measured on
2026-12-26: lavapipe (Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`,
release, each run in a fresh process); headed Chromium with SwiftShader under
Xvfb (release wasm, each run in a fresh browser, the GPU process's resident
memory sampled every 0.1 s). Medians (min–max).

lavapipe, 3 runs a side (`hexbin` 8, in both orders):

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame | Peak RSS at the end |
|---|---:|---:|---:|---:|---:|
| Heatmap, before | 0.568 s (0.541–0.605) | 0.484 s (0.484–0.489) | 0.902 s (0.834–0.947) | 152 MiB | 208 MiB |
| Heatmap, after | 0.584 s (0.544–0.652) | 0.494 s (0.474–0.579) | 0.887 s (0.867–0.921) | 153 MiB (153–154) | 210 MiB |
| Hexbin, before | 0.517 s (0.460–0.537) | 0.454 s (0.404–0.461) | 0.821 s (0.700–0.851) | 153 MiB | 208 MiB (208–209) |
| Hexbin, after | 0.545 s (0.481–0.549) | 0.463 s (0.405–0.519) | 0.866 s (0.851–0.897) | 153 MiB (153–154) | 210 MiB (209–210) |
| Diagonal, after | 0.561 s (0.560–0.575) | 0.491 s (0.416–0.499) | 0.885 s (0.858–0.889) | 153 MiB (153–154) | 210 MiB (209–210) |

Chromium + SwiftShader, 3 runs a side, interleaved:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Heatmap, before | 1895 ms (1835–1923) | 461 ms (433–466) | 538 ms (392–810) | 472 MiB (472–480) |
| Heatmap, after | 1963 ms (1864–2025) | 420 ms (412–490) | 723 ms (504–795) | 476 MiB (475–477) |
| Hexbin, before | 1816 ms (1598–1847) | 234 ms (207–248) | 843 ms (733–1148) | 476 MiB (471–478) |
| Hexbin, after | 1795 ms (1730–1958) | 247 ms (243–256) | 856 ms (688–949) | 480 MiB (477–480) |
| Diagonal, after | 1868 ms (1780–1938) | 384 ms (361–437) | 805 ms (802–811) | 476 MiB (473–476) |

In the browser every median is inside the other side's range. On lavapipe
the hexbin's first pick is 45 ms (5 %) slower at the median and its first
frame 28 ms; the ranges touch (0.851 s) but the after side sits higher in all
eight runs. The heatmap's first pick does not show it. The likely cause is
the larger field module: the diagonal lookup is inlined at each
`field_lookup` call, the pick kernel's two among them. Peak memory is 1–2 MiB
higher on lavapipe and about 4 MiB in the GPU process, the size of the
larger modules. The diagonal field itself draws and picks in the time of the
grid heatmap of the same matrix.

## Channel images (#662)

The image path of the field fill (`common/field_paint.wgsl`,
`field_image_channel`, `field_image_color`, `field_image_paints`) reads
`image.z` channels at the channel stride instead of three, each channel's
window from the `levels` binding and its colour and gamma from
`level_colors`, and adds them. An `RgbImage` is three channels in pure
red, green and blue with its range as every window. No binding, bind group
layout, entry point or pipeline is added or removed; the prewarm contract
is regenerated (source keys only). The modules that splice the fill grow:

| Module | Basic set | Full set |
|---|---:|---:|
| `field` | 144,060 → 145,341 | 166,980 → 168,261 |
| `tri_mesh` | 112,154 → 113,435 | 135,074 → 136,355 |
| `surface` | 103,100 → 104,381 | 126,020 → 127,301 |
| `tri_surface` | 107,116 → 108,397 | 130,036 → 131,317 |
| `contour_anchor` | 71,522 → 71,786 | 94,442 → 94,706 |

Scenes `heatmap` (#663), `rgb-image` (the same 200 × 200 matrix as each
channel of an RGB image, new) and `channel-image` (the matrix as four
channels with their own colours and windows, one with a gamma; new, after
only) of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`. Before is this branch's #663
commit (25e5db0e) with the two new scenes added; after is this change.
Measured on 2026-12-26 as in [Diagonal fields](#diagonal-fields-663).
Medians (min–max) of 3 runs a side, interleaved.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame | Peak RSS at the end |
|---|---:|---:|---:|---:|---:|
| Heatmap, before | 0.598 s (0.589–0.605) | 0.529 s (0.483–0.658) | 0.988 s (0.930–1.108) | 153 MiB | 210 MiB (209–210) |
| Heatmap, after | 0.591 s (0.588–0.605) | 0.529 s (0.505–0.537) | 0.913 s (0.880–1.307) | 153 MiB (150–153) | 210 MiB (209–210) |
| RGB image, before | 0.729 s (0.604–0.743) | 0.533 s (0.521–0.554) | 0.901 s (0.893–0.955) | 153 MiB | 209 MiB (209–210) |
| RGB image, after | 0.599 s (0.597–0.609) | 0.519 s (0.502–0.539) | 0.945 s (0.918–1.309) | 153 MiB (151–153) | 210 MiB (209–210) |
| Four channels, after | 0.713 s (0.628–0.773) | 0.537 s (0.519–0.605) | 0.888 s (0.880–1.180) | 154 MiB (153–154) | 210 MiB |

## Field contour pick without column structs (#837)

The full shader set's field contour pick (`pick_field_contour`) compiled
in about 80 s on Chromium's SwiftShader, past the 30 s budget of
`ci/shader_compile.cjs`; figgy-renderer 0.19.8 compiled it in 9 s. Since
#701 (#630, column headers) the contour cell sample
(`contour_sample_cells`) read its four corners through two
`GridColumnRef` structs, so each column's header was read once, and the
pick inlines that sample in every step of its seed, corrections and
polar foot-point walk. `grid_value_in` now reads its value directly
(`pool_pair`, which reads the column's header with the value) and the
cell sample takes four `grid_value` reads: the same values, two more
header loads per cell. `GridColumnRef` stays for the heatmap fill's
bilinear cell, the field paint and the triangle mesh, whose pipelines did
not regress. `the_field_entries_inline_one_axis_transform_per_boundary`
pins that `pick_field_contour`, `fs_contour` and `fs_floor_contour`
inline no `grid_column_in` (4 copies before). No binding, layout or
pipeline changes; the prewarm contract is unchanged in pipelines and is
regenerated for the new sources.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Field, WGSL bytes | 141,262 | 141,828 | 164,182 | 164,748 |
| Triangle mesh, WGSL bytes | 110,035 | 110,601 | 132,955 | 133,521 |
| Surface, WGSL bytes | 100,981 | 101,547 | 123,901 | 124,467 |
| Triangle surface, WGSL bytes | 104,997 | 105,563 | 127,917 | 128,483 |
| Contour anchor, WGSL bytes | 69,403 | 69,969 | 92,323 | 92,889 |

Each grows by the comment that explains the direct read.

How the cause was found: the pipeline's assembled module and descriptor
from the compilation capture, compiled alone by `ci/shader_compile.cjs`,
with functions of the 0.19.8 module grafted in. Lane reads made constant
(`field_pool_lanes` returning 2) or the Web Mercator branch removed left
it at 80 s; the four corners read directly brought it to 10 s.

The pipeline alone (`ci/shader_compile.cjs`, headed Chromium with
SwiftShader, full set; three runs each, alternating, medians (min–max)):

| | Before | After |
|---|---:|---:|
| Field contour data pick, full set | 79.3 s (77.1–80.0) | 9.8 s (8.8–10.5) |

Scenes `contours-mercator` (new: a 64 × 48 grid filled and contoured at
five levels on a Web Mercator y axis, which the full set draws) and
`hexbin` (the control) of `crates/renderer/tests/value_label_measure.rs`
and `crates/web/tests/value_label_timing.rs`. Before is integration/0.20
at 94fd8b00, after is this change on it; runs alternate, each in a fresh
process or browser (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium with
SwiftShader under Xvfb, 800 × 500, the GPU process's peak RSS sampled every
0.1 s). Medians (min–max) of three runs, measured on 2026-12-26.

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Edges | 1.80 s (1.78–1.83) | 1.09 s (1.07–1.12) | 2.03 s (1.80–2.11) | 420 MiB (419–421) |
| Points, linear, before | 0.73 s (0.71–0.86) | 0.13 s (0.12–0.21) | 0.38 s (0.32–0.42) | 399 MiB (399–400) |
| Points, linear, after | 0.76 s (0.73–0.80) | 0.14 s (0.14–0.19) | 0.36 s (0.35–0.41) | 391 MiB (391–397) |

The controls' before and after ranges overlap in every column except the
lavapipe points scene's peak RSS, 1 to 4 MiB higher after, where the
edge module is neither compiled nor drawn; its cause is not established.
The edge scene's own first frame and first pick include the edge module's
compile and its pick kernels (the scatter nodes' pipelines too). Its
browser later frame is fill-bound: the 3,000 edges average about 300 px,
so SwiftShader runs the edge distance for roughly 16 times the plot's
pixels; the same scene without bends draws its later frame in 0.70 s
(one run). Before the head became its own piece, a straight edge with a
head drew a quad as wide as the head along its whole length (lavapipe
later frame 0.48 s on 94fd8b00 with the earlier export path).

| Heatmap, before | 2046 ms (2029–2074) | 461 ms (417–503) | 651 ms (533–747) | 474 MiB (473–478) |
| Heatmap, after | 1992 ms (1927–2127) | 514 ms (461–522) | 531 ms (436–664) | 476 MiB (473–477) |
| RGB image, before | 2175 ms (2167–2227) | 616 ms (583–618) | 548 ms (500–787) | 474 MiB (474–478) |
| RGB image, after | 2102 ms (2041–2351) | 553 ms (516–565) | 542 ms (469–974) | 476 MiB (475–478) |
| Four channels, after | 2202 ms (2096–2254) | 554 ms (541–646) | 630 ms (557–633) | 475 MiB (473–475) |

Every after median is inside the before range, or below it, on both
backends, except the heatmap's later frame in the browser: 514 ms against
461 ms (417–503 ms), the after runs spanning 461–522 ms. A heatmap's fill
takes the same branch as before and runs no image code, and its lavapipe
later frame is unchanged (0.529 s both), so this reads as the browser's
run-to-run spread; it is reported, not explained. The RGB image runs the
generalized path with three channels. Four channels cost one more channel read per pixel: the
four-channel image's first frame is 0.1 s slower than the RGB image's on
lavapipe (the ranges overlap) and its later frame the same. The draw cost
grows with the number of visible channels and is not capped (rule 10).
Peak memory moves by at most 2 MiB, inside the spread.

| Contours, Mercator, before | 91.0 s (89.2–96.4) | 4.37 s (4.08–4.47) | 85.3 s (82.2–87.5) | 1,224 MiB (1,218–1,235) |
| Contours, Mercator, after | 16.6 s (16.2–17.8) | 4.09 s (3.77–4.41) | 8.3 s (6.4–20.5) | 712 MiB (694–713) |
| Hexbin, before | 2.07 s (1.95–2.07) | 0.26 s (0.25–0.31) | 0.89 s (0.87–0.92) | 439 MiB (436–442) |
| Hexbin, after | 2.01 s (1.98–2.02) | 0.26 s (0.25–0.29) | 0.89 s (0.88–0.95) | 438 MiB (436–438) |

## Marker outlines (#821, #822)

The marker fragment (`common/marker.wgsl`) composites the fill or ground
and the outline from one distance (`marker_paint`) and reads the stroke's
half-width per draw instead of the constant `STROKE_HALF_PX`; the quad
margin grows with a wide outline (`marker_quad_margin`, equal to the old
margin at the default stroke); the tick adds one distance case. The scatter
style slot grows from 32 to 64 bytes and the override from 48 to 80, the
mapped vertex output gains four flat locations, vector-emit records grow
from three to five `vec4`s and the marker outline table gains a slot. No
binding, bind group layout, entry point or pipeline is added or removed;
the prewarm contract is regenerated (source keys only). Module sizes (WGSL
bytes, basic and full sets) that change:

| Module | Basic set | Full set |
|---|---:|---:|
| `scatter` | 82,371 → 89,643 | 99,762 → 107,034 |
| `scatter_genomic` | 73,380 → 80,538 | 90,771 → 97,929 |
| `scatter_emit` | 82,799 → 91,360 | 100,190 → 108,751 |
| `bar` | 293,950 → 297,436 | 311,341 → 314,827 |
| `bar_emit` | 228,147 → 232,652 | 245,538 → 250,043 |
| `bar_letter` | 201,400 → 204,858 | 218,791 → 222,249 |
| `bar_range_genomic` | 180,581 → 183,859 | 197,972 → 201,250 |
| `tile_matrix` | 59,189 → 62,270 | 76,580 → 79,661 |
| `vector_edges` | 75,340 → 78,256 | 92,731 → 95,647 |
| `pick_marker` | 116,632 → 120,508 | 134,023 → 137,899 |
| `pick_marker_line` | 160,973 → 164,849 | 178,364 → 182,240 |
| `line_emit`, `errorbar_emit` | +116 | +116 |
| `pick_gate`, `pick_line`, `pick_vector`, `pick_nearest*` | +300 | +300 |

Scenes `points-linear` (1,000 markers, with the SVG and PDF exports with
data marks) and `box-plots` of `crates/renderer/tests/value_label_measure.rs`
and `crates/web/tests/value_label_timing.rs`. Before is integration/0.20 at
cf958652; after is this change. Measured on 2026-12-26: lavapipe (Mesa
25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release, each run in a fresh
process, sides interleaved); headed Chromium with SwiftShader under Xvfb
(release wasm, each run in a fresh browser, sides interleaved). Medians
(min–max).

lavapipe, 3 runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame | Peak RSS at the end |
|---|---:|---:|---:|---:|---:|
| Points, before | 0.298 s (0.268–0.311) | 0.025 s (0.022–0.028) | 0.319 s (0.307–0.347) | 126 MiB | 183 MiB (183–184) |
| Points, after | 0.303 s (0.299–0.303) | 0.023 s (0.021–0.027) | 0.316 s (0.310–0.350) | 128 MiB (127–128) | 186 MiB (186–187) |
| Box plots, before | 0.746 s (0.742–1.011) | 0.025 s (0.024–0.038) | 0.519 s (0.511–0.546) | 146 MiB | 188 MiB |
| Box plots, after | 0.749 s (0.745–0.869) | 0.030 s (0.029–0.038) | 0.552 s (0.497–0.569) | 147 MiB | 189 MiB (189–190) |

The points scene's first SVG export with marks (which compiles the marker
emit): 0.303 s (0.270–0.311) before, 0.303 s (0.273–0.326) after; the PDF
export 0.035 s (0.034–0.045) and 0.041 s (0.037–0.041). The files are the
same size (SVG 81,168 B, PDF 66,696 B): the default markers write the same
marks.

Chromium + SwiftShader, `points-linear`, 6 runs a side (two sets of three):

| Side | First frame | Later frame | First pick |
|---|---:|---:|---:|
| Before | 798 ms (733–1069) | 138 ms (93–241) | 384 ms (249–478) |
| After | 827 ms (728–1142) | 162 ms (98–327) | 387 ms (309–507) |

Every median is inside the other side's range. Peak memory grows by 1–3 MiB
on lavapipe, the size of the larger modules. The GPU process's memory was
not sampled in this run (no sampler in this container session); the final
0.20 run's SwiftShader capture covers it.

## Residue letters and sequence logos (#672, #671)

Three modules change and one is added; no binding or bind group layout
changes. `tile_matrix` gains the letter glyph branch and splices
`area_coverage.wgsl`; `bar` and `bar_emit` gain the stack order
(`category_place`, `category_below`), which every stacked category bar
reads; `bar_letter` is new, compiled only when a letter bar is first drawn
(the category bar fragments, `area_coverage.wgsl` and
`bar_letter_entry.wgsl`). The prewarm contract lists 366 pipelines, two
more than before: the letter bar draw at one and four samples. Every other
module is byte-identical.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Bar (`BAR_SHADER_BY_SET`), WGSL bytes | 292,396 | 293,950 | 309,787 | 311,341 |
| Bar emit (`BAR_EMIT_SHADER_BY_SET`) | 226,593 | 228,147 | 243,984 | 245,538 |
| Tile matrix (`TILE_MATRIX_SHADER_BY_SET`) | 54,837 | 58,824 | 72,228 | 76,215 |
| Letter bar (`BAR_LETTER_SHADER_BY_SET`) | – | 201,035 | – | 218,426 |

Scenes of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`: `bars-flat` (lavapipe) and
`bars-stacked` (new, two flat bar series stacked over three categories),
`tiles` (#648), and the new after-only scenes `tile-letters` (a dense
tile matrix of 60 by 12 residue letters), `logo` (16 positions by 4
letter bar series stacked `Ascending`) and `logo-large` (30,000 positions
by 20 letters: 600,000 letter bars). Before is f2fa4241, after is this
change, each run in a fresh process or browser (lavapipe,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium
with SwiftShader under Xvfb, 800 × 500, the GPU process's peak RSS
sampled every 0.1 s). Three runs each, medians (min–max), measured on
2026-12-26. This container ran slower than on earlier days: the `tiles`
before numbers are about twice those recorded for #660.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Contours, Mercator, before | 4.10 s (3.55–4.61) | 3.46 s (3.43–3.82) | 6.12 s (6.10–6.39) | 264 MiB (263–265) |
| Contours, Mercator, after | 3.90 s (3.64–4.40) | 3.85 s (3.80–4.60) | 5.67 s (5.41–6.06) | 264 MiB (261–264) |
| Hexbin, before | 0.630 s (0.585–0.771) | 0.524 s (0.520–0.691) | 0.906 s (0.878–1.186) | 153 MiB (152–153) |
| Hexbin, after | 0.619 s (0.574–0.627) | 0.519 s (0.499–0.534) | 1.046 s (0.937–1.159) | 152 MiB (152–152) |

The browser's contour scene waited on this pipeline twice: its first
frame behind the background compile of the picker's kernels, and its
first pick. lavapipe never showed it; its ranges overlap. The control's
medians lie inside each other's ranges.

Every captured pipeline (`ci/shader_compile.cjs`, the full capture of
`all_shader_compilation_times_and_entry_coverage`, one run each; the
after run shared the machine with a release build, so its times are an
upper bound):

| | #817 (43f557b9) | This change |
|---|---:|---:|
| Pipelines | 805 | 805 |
| Wall time | 11 min 7 s | 8 min 12 s |
| Pipelines over 30 s | 1 (contour pick, 86.0 s) | 0 |
| Slowest pipeline | contour pick, 86.0 s | contour pick, 10.2 s |
| Next slowest | exact pick candidate, 11.5 s | exact pick candidate, 9.7 s |
| GPU process peak | 1,353 MiB | 1,051 MiB |

### The 0.20 shader set against 0.19.8

The audit that found this compared figgy-renderer 0.19.8 (594d732f),
integration/0.20 at 94fd8b00 and #817 (43f557b9) on lavapipe, Chromium
with SwiftShader and an Apple M4 (Metal, macOS 27.2.1), each in its own
worktree and target directory, release builds, on 2026-12-26.

Every pipeline, from the compilation capture (one run each; the capture
keeps every pipeline of four renderers alive, so memory is the worst
case, never a page):

| | 0.19.8 | integration/0.20 | #817 |
|---|---:|---:|---:|
| Modules / pipelines | 113 / 558 | 188 / 805 | 188 / 805 |
| lavapipe, capture wall time | 51 s | 91 s | 89 s |
| lavapipe, peak RSS | 998 MiB | 1,558 MiB | 1,560 MiB |
| SwiftShader, every pipeline (`shader_compile.cjs`) | 6 min 31 s | – | 11 min 7 s |
| SwiftShader, GPU process peak | 793 MiB | – | 1,353 MiB |
| SwiftShader, pipelines over 30 s | 0 | – | 1 (this section) |

On the Apple M4 (cold Metal cache) the capture took 28.4 s on 0.19.8 and
43.6 s on 0.20, the test process's peak footprint grew from 175 MiB to
299 MiB, and `MTLCompilerService` stayed near 250 MiB on both. The
slowest single pipeline on the M4 is the old exact pick candidate
kernel (0.5 s) on every version. Total compile time grows with the
pipeline count; nothing compiles every pipeline unless the host calls
`prewarm_all`.

Charts on their own (scenes of `value_label_measure.rs`, export, one per
process, three runs): on the M4 every scene that exists in 0.19.8 draws
its first frame and first pick within its spread or a few per cent of
0.19.8; on lavapipe the same, except `radar-plain`'s first frame (1.76 s
to 2.17 s). The 0.20 charts (genomic track and range bars, tree, tile
matrix, polygons, ribbons) draw their first frame in 0.09–0.35 s on the
M4. A page of eight existing charts drawn through the on-screen path
(`prepare_registered`, paint, wait) on lavapipe: first page 11.8 s
(0.19.8) to 14.0 s, the same pipelines compiling 30–60 % slower
(column header reads, material shading, stroke floors in the shared
fragments); the M4 shows +3 % for the same eight charts (export path).
A compile log of that page shows no module of a chart the page does not
draw (no tree, tile matrix, polygon, ribbon or genomic module), and the
browser's background compile list (`browser_render_sources`) still names
only the seven core modules of 0.19.8.

| Flat bars, before | 0.948 s (0.885–1.414) | 0.892 s (0.874–1.003) | 0.577 s (0.550–0.694) | 139 MiB (137–139) |
| Flat bars, after | 0.906 s (0.814–1.167) | 0.744 s (0.734–0.889) | 0.544 s (0.535–0.657) | 139 MiB (139–139) |
| Stacked bars, before | 0.809 s (0.804–0.833) | 0.690 s (0.686–0.696) | 0.542 s (0.539–0.562) | 138 MiB (138–139) |
| Stacked bars, after | 0.845 s (0.833–0.950) | 0.701 s (0.700–0.728) | 0.554 s (0.547–0.567) | 139 MiB (139–139) |
| Tiles, before | 0.589 s (0.568–0.759) | 0.508 s (0.501–0.617) | 0.331 s (0.316–0.642) | 133 MiB (133–133) |
| Tiles, after | 0.650 s (0.620–0.652) | 0.561 s (0.560–0.593) | 0.332 s (0.325–0.341) | 135 MiB (135–135) |
| Tile letters | 0.657 s (0.644–0.849) | 0.575 s (0.559–0.577) | 0.344 s (0.337–0.406) | 135 MiB (135–135) |
| Logo | 0.648 s (0.582–0.815) | 0.482 s (0.468–0.564) | 0.571 s (0.562–0.794) | 136 MiB (136–137) |
| Logo, 600,000 letter bars | 7.600 s (7.017–7.646) | 7.100 s (7.073–7.201) | 0.679 s (0.649–0.705) | 487 MiB (486–487) |

The 600,000 bar logo, one run each of two variants: stacked in series
order 8.080 s first and 7.982 s later (the ascending order costs nothing
measurable); the same bars without letters 3.267 s and 2.845 s. The
letters' fragment work (every covered pixel sums its letter's outline
segments) is the rest. The stacked scene's medians are 4 % (first) and
2 % (later) above before, at the edge of before's range.

Chromium + SwiftShader, two batches. The first, without memory sampling:

| Scene | First frame | Later frame | Picker warm-up | First pick |
|---|---:|---:|---:|---:|
| Stacked bars, before | 1.26 s (1.05–1.32) | 0.20 s (0.18–0.21) | 0.85 s (0.83–1.20) | 1.95 s (1.73–2.31) |
| Stacked bars, after | 1.16 s (1.11–1.31) | 0.24 s (0.22–0.28) | 0.89 s (0.85–0.95) | 1.76 s (1.68–1.90) |
| Tiles, before | 0.69 s (0.68–0.73) | 0.07 s (0.06–0.08) | 1.01 s (1.00–1.05) | 1.53 s (1.44–1.62) |
| Tiles, after | 0.76 s (0.73–0.79) | 0.07 s (0.06–0.08) | 1.03 s (0.94–1.03) | 1.63 s (1.32–1.72) |
| Tile letters | 1.14 s (1.08–1.22) | 0.07 s (0.07–0.08) | 0.91 s (0.87–0.94) | 1.47 s (1.44–1.52) |
| Logo | 0.92 s (0.90–1.16) | 0.16 s (0.14–0.16) | 0.97 s (0.96–1.06) | 1.90 s (1.72–1.96) |

The second, each scene built right before its runs, with the GPU
process's peak:

| Scene | First frame | Later frame | Picker warm-up | First pick | GPU process peak |
|---|---:|---:|---:|---:|---:|
| Stacked bars, before | 1.13 s (1.11–1.15) | 0.20 s (0.18–0.23) | 0.86 s (0.83–0.98) | 1.82 s (1.78–2.00) | 393 MiB (389–393) |
| Stacked bars, after | 1.64 s (1.57–1.94) | 0.33 s (0.22–0.36) | 0.02 s (0.01–0.03) | 1.35 s (0.80–1.36) | 417 MiB (413–417) |
| Tiles, before | 0.73 s (0.69–0.73) | 0.08 s (0.07–0.09) | 1.07 s (0.94–1.14) | 1.41 s (1.37–1.73) | 379 MiB (378–380) |
| Tiles, after | 1.15 s (1.00–1.15) | 0.09 s (0.08–0.10) | 0.53 s (0.49–0.54) | 1.32 s (1.24–1.41) | 407 MiB (403–409) |
| Tile letters | 1.54 s (1.52–1.66) | 0.09 s (0.09–0.10) | 0.53 s (0.49–0.56) | 1.83 s (1.41–1.83) | 407 MiB (403–407) |
| Logo | 1.06 s (1.06–1.17) | 0.18 s (0.16–0.18) | 0.49 s (0.43–0.50) | 1.66 s (1.58–1.83) | 424 MiB (424–425) |

In the second batch the after builds' picker pipelines compiled during
the first frame instead of after it: the first frame grows by about what
the picker warm-up loses (stacked bars 1.99 s → 1.66 s for the two
together, tiles 1.80 s → 1.68 s), and the GPU process's peak rises by
24 to 28 MiB with the overlapping compiles. The first batch, the same
builds, shows no such shift. The `logo` scene's first pick lands above its
stacks, so it times the pick kernels' compile with no hit.

The 600,000 bar logo lost the WebGPU device in its first frame on
SwiftShader (`OperationError: A valid external Instance reference no
longer exists`). The same scene without letters, and without letters in
series order (the path every stacked chart takes before this change),
lost it the same way, so the limit is the software device's with this
many stacked bars, not the letters'.

## Heat maps and radial slices as vector marks (#792)

What changed in WGSL: the field module's entry points moved unchanged into
`field_entry.wgsl` (spliced after `field_columnar.wgsl`), `field_paint.wgsl`
split `field_continuous_color` and `field_ramp_color` out of
`field_value_color` (same colours), and a new module, the field emit
(`field_emit.wgsl` with `vector_emit_field_cells` and
`vector_emit_field_selection`), compiled only by the first SVG or PDF export
with `VectorData::Marks` of a heat map. No draw pipeline, bind group layout
or pipeline count of a draw changes; the export adds one module and two
compute pipelines. Radial slices are written from the layout's sectors and
change no shader.

| Module | Before (Basic / Full) | After (Basic / Full) |
| --- | ---: | ---: |
| `field` | 141,430 / 164,350 B | 142,228 / 165,148 B |
| `field_emit` (new) | none | 142,094 / 165,014 B |

lavapipe (Mesa shader cache off, release, `value_label_measure`, median of
three, before = 88d51b72):

| Scene | First frame | Later frame | First pick | Peak after first frame |
| --- | ---: | ---: | ---: | ---: |
| `hexbin` (200 × 150 hexagons) | 0.434 → 0.442 s | 0.022 → 0.022 s | 0.659 → 0.667 s | 152 → 152 MiB |
| `heatmap-cells` (200 × 150 rectangles) | 0.426 → 0.438 s | 0.023 → 0.024 s | 0.660 → 0.664 s | 152 → 152 MiB |

Spread of the three runs: first frame ±0.017 s, later frame ±0.003 s.
`heatmap-cells` with marks: the first SVG export (compiles the field emit)
0.151 s, a later one 0.035 s, the PDF 0.078 s; SVG 325,187 B, PDF 79,871 B
for 30,000 cells. Peak at the end of that run 207 → 213 MiB (the emit's
module, pipelines and 4 MiB chunk). These numbers were taken before the
entry split, which leaves the draw module's text the same apart from the
order of its functions.

Still to measure in the final run on `integration/0.20`: Chromium with
SwiftShader (each changed module's compile, the field emit pipelines,
first frame and peak GPU process memory) and Metal.

## Fill patterns (#790)

A fill pattern (`FillPattern`, §5.37 of `SHADER_COMMON.md`) is drawn in the
fragment stage of category bars, range bars, box plots and radial slices,
from `common/fill_pattern.wgsl`. The bar style slot and override grow from
80 to 112 B and from 96 to 128 B, the category bar parameters from 80 to
112 B and a radial sector from 176 to 208 B. The bar emit module writes one
more record per category bar and range bar (the pattern of the shape). No
binding or pipeline is added: the pipeline count stays 773 on both sides.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Bars (`bar`), WGSL bytes | 290,357 | 296,560 | 307,748 | 313,951 |
| Bar emit (`bar_emit`), WGSL bytes | 224,554 | 231,671 | 241,945 | 249,062 |
| Genomic range bars, WGSL bytes | 176,988 | 183,056 | 194,379 | 200,447 |
| Field, WGSL bytes | 141,262 | 141,430 | 164,182 | 164,350 |
| Tile matrix, WGSL bytes | 54,659 | 54,798 | 72,050 | 72,189 |
| Radial, WGSL bytes | 40,390 | 44,600 | | |
| Radial pick, WGSL bytes | 14,257 | 14,377 | | |

Scenes `bars-flat` (`value_label_measure.rs`, with `FIGGY_MEASURE_MARKS`)
and `pie` (`radial_measure.rs`) on lavapipe, `bars-labels`
(`value_label_timing.rs`, with `FIGGY_MEASURE_EXPORTS`) and `pie`
(`radial_timing.rs`) in headed Chromium with SwiftShader under Xvfb. No
scene sets a pattern, so these are the costs every existing chart pays.
Before is integration/0.20 at 23d28f8f, after is this change, before and
after runs interleaved, each in a fresh process or browser. Medians
(min–max), measured on 2026-12-26.

lavapipe, three runs a side:

| Scene | First frame | Later frame | First pick | RSS at the end |
|---|---:|---:|---:|---:|
| Bars, before | 0.444 s (0.439–0.518) | 0.371 s (0.369–0.385) | 0.292 s (0.288–0.352) | 176 MiB (175–176) |
| Bars, after | 0.467 s (0.461–0.476) | 0.395 s (0.395–0.403) | 0.286 s (0.286–0.293) | 178 MiB (176–178) |
| Pie, before | 1.690 s (1.646–2.643) | 0.017 s | 0.052 s | 188 MiB |
| Pie, after | 1.694 s (1.621–1.875) | 0.015 s | 0.053 s | 192 MiB |

The marks exports of the bars scene: first SVG 0.194 → 0.209 s, later SVG
0.050 → 0.054 s, PDF 0.051 → 0.055 s; the files are byte for byte the
same (42,701 B SVG, 13,129 B PDF).

**Regression, for the maintainer's approval: the later bar frame on
lavapipe is 6.5 % slower** (0.371 → 0.395 s), and the first frame 5 %;
SwiftShader compiles a category bar pipeline 5–10 % longer. Metal shows
neither (below).
Removing only the call to the pattern coverage brings the later frame to
0.381–0.397 s, so about half is the pattern's fragment work, which
llvmpipe runs masked for every fragment even when the kind is 0; the rest
is the larger style records and the varyings that carry the pattern. A
uniform guard around the call (0.386–0.406 s) did not help and would skip
per-bar override patterns, and a select-based coverage costs the same as
a switch; the select form is kept because it compiles to straight-line
code.

Chromium + SwiftShader, every shader (`ci/shader_compile.cjs`, the
renderer's 91 modules and 773 pipelines), three runs a side, and two more
a side for the GPU process's peak RSS (sampled every 0.2 s):

| | Before | After |
|---|---:|---:|
| All pipelines, total | 315.4 s (298.8–322.3) | 309.7 s (303.9–357.9) |
| All modules, total | 1.20 s (1.12–1.28) | 1.28 s (1.18–1.33) |
| GPU process peak RSS | 1476 MiB (1476–1477) | 1476 MiB (1474–1477) |
| Category bar pipeline, four variants | 1066 ms | 1181 ms |
| Selected category bar pipeline, four variants | 959 ms | 978 ms |
| Bar value label pipeline, four variants | 1111 ms | 1095 ms |

The totals hold each other's medians; a category bar pipeline compiles
5–10 % longer in each run (180–200 ms against 200–214 ms for its first
variant). On both sides one pipeline passes the 30 s budget, the field
contour data pick pipeline (45.4–50.0 s), which this change does not
touch.

lavapipe, the same 773 pipelines (`all_shader_compilation_times_and_entry_coverage`,
three runs a side): 55.5 s (55.0–57.0) before, 55.5 s (55.2–57.3) after;
the process's peak RSS 1465 MiB (1464–1475) before, 1468 MiB (1467–1468)
after.

Chromium + SwiftShader pages, bars 8 runs a side, pie 3:

| Scene | First frame | Later frame | First pick | First PNG export | Later PNG export | PDF export |
|---|---:|---:|---:|---:|---:|---:|
| Bars, before | 1298 ms (1176–1353) | 127 ms (105–175) | 955 ms (360–1245) | 1174 ms (1089–1247) | 197 ms (179–227) | 242 ms (218–335) |
| Bars, after | 1283 ms (1265–1354) | 127 ms (106–165) | 994 ms (330–1612) | 1213 ms (1155–1369) | 203 ms (171–253) | 219 ms (199–339) |
| Pie, before | 8425 ms (8114–8439) | 1146 ms (1110–1272) | 2.6 ms (2.5–4.3) | | | |
| Pie, after | 9082 ms (8168–9321) | 1311 ms (1010–1677) | 4.8 ms (2.5–5.6) | | | |

The bar first frames are the last eight interleaved pairs, run on an
otherwise idle machine with the page's draw steps logged: on both sides
the first frame takes two draw steps, the second at 545–646 ms, once the
compiles finish. Earlier batches, run while builds and other browsers
shared the machine, were bimodal (about 1.3 s or about 2.1 s) on both
sides and put the after median at 1.91 s against 1.36 s; the slow mode
does not appear in the quiet runs on either side. The later frame, first
pick and export columns come from those earlier batches (10 and 6 runs a
side) and hold each other's medians. The GPU process's peak in the bar
page was 434 MiB (419–443) before and 432 MiB (424–448) after.

Metal (Mac mini, Apple silicon, 16 GB), release, three runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS |
|---|---:|---:|---:|---:|
| Bars, before | 21 ms (18–157) | 7 ms (6–7) | 4 ms (3–168) | 94.0 MiB |
| Bars, after | 21 ms (20–200) | 7 ms (7–8) | 4 ms (3–145) | 94.0 MiB |
| Pie, before | 15 ms (15–312) | 2 ms | 1 ms | 94.2 MiB |
| Pie, after | 20 ms (18–69) | 2 ms | 1 ms | 94.0 MiB |

The largest of each range is the first run, with a cold Metal shader
cache. Compiling every pipeline peaks at 301.5 MiB (301.3–307.6) before
and 305.6 MiB (304.7–310.7) after; no pipeline takes more than 526 ms.
The bar, box, range bar and radial pipelines take 7,486 ms before and
7,573 ms after on a cold cache (+1.2 %). The Metal binary cache is shared
by every process and keyed by the shader text, so only the first run of
each side compiles cold.

## Polar range bars (#666)

Range bars on a polar chart are drawn as annular sectors by a fragment and
entries of their own (`common/range_bars_polar.wgsl`,
`common/range_bars_polar_entry.wgsl`), spliced into two new modules,
`bar_range_polar` and `bar_range_polar_genomic` (the genomic placement),
which compile only when a chart draws range bars on polar axes. Six
pipelines are added: `PrecisePipeline::RangeBarPolar` and its selection,
`GenomicPipeline::RangeBarPolar` and its selection, and the
`RangeBarPolar` and `RangeBarPolarGenomic` pick kernels. No binding or
bind group layout is added; the prewarm contract is regenerated. The
pipelines' preparation key (`polar_range_bar`) is not a `bar` key, so the
browser's bars preparation does not queue them.

Two earlier forms were measured and dropped. A polar branch inside the
range bar fragment, never taken by a rectangular chart, made the
rectangular range bar draw slower on lavapipe (scene `genes-linear`: first
frame 0.55–0.66 s → 0.74–0.82 s, later frame +0.19 s, peak +6 MiB).
Polar entries in the bar module, with pipelines of their own, kept
lavapipe flat but put the polar pipelines into the bar module's contract
entries, which the browser's background compile builds for every bar
chart: SwiftShader's first frame of `genes-linear` grew by about 0.3 s.

WGSL bytes of the assembled modules (basic set / full set). The bar,
bar emit and genomic range bar modules change only by a helper moved out
of an entry (`range_selection_ring`) and the fragment's header comment:

| Module | Basic set | Full set |
|---|---:|---:|
| `bar` | 292,396 → 293,289 | 309,787 → 310,680 |
| `bar_emit` (vector marks) | 226,593 → 227,610 | 243,984 → 245,001 |
| `bar_range_genomic` | 179,027 → 179,920 | 196,418 → 197,311 |
| `bar_range_polar` (new) | 183,181 | 200,572 |
| `bar_range_polar_genomic` (new) | 187,559 | 204,950 |

Scenes of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`: `genes-linear` and
`genes-genomic` (rectangular range bars, the cost of the change where it
is not used), `rose-labels` (the rose wedges whose sector the polar bars
share) and the new `genes-polar` (the genes scene's range bars on a polar
chart with inner radius 0.3, without whiskers, which polar axes refuse).
Before is the ring dock commit (65580562, integration/0.20 with #803 and
#814) with its contract regenerated, after is this change; each run in a
fresh process or browser, before and after alternating and the order
swapped every other pair. Measured on 2026-12-26 (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, 480 × 360; headed Chromium
with SwiftShader under Xvfb, the GPU process's RSS sampled every 0.1 s).
Medians (min–max).

lavapipe (6 runs a side):

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Genes linear, before | 0.653 s (0.64–0.92) | 0.542 s (0.53–0.57) | 0.417 s (0.38–0.48) | 168 MiB (168–169) |
| Genes linear, after | 0.655 s (0.64–0.71) | 0.552 s (0.46–0.77) | 0.408 s (0.36–0.47) | 170 MiB (169–170) |
| Genes genomic, before | 0.699 s (0.67–0.76) | 0.615 s (0.53–0.64) | 0.422 s (0.40–0.69) | 179 MiB (177–180) |
| Genes genomic, after | 0.713 s (0.66–0.79) | 0.636 s (0.60–0.75) | 0.463 s (0.43–0.81) | 180 MiB (179–180) |
| Rose labels, before | 1.288 s (1.26–1.54) | 1.155 s (1.08–1.52) | 1.196 s (1.14–3.00) | 208 MiB (207–208) |
| Rose labels, after | 1.300 s (1.25–1.38) | 1.161 s (0.99–1.46) | 1.213 s (1.17–1.28) | 209 MiB (208–210) |
| Genes polar, after | 0.569 s (0.55–0.74) | 0.475 s (0.44–0.55) | 0.306 s (0.26–0.33) | 173 MiB (173–174) |

Chromium + SwiftShader (`genes-linear` 6 runs a side, `genes-polar` 3):

| Scene | First frame | Later frame | Picker warm-up | First pick | GPU process peak |
|---|---:|---:|---:|---:|---:|
| Genes linear, before | 2807 ms (2042–2924) | 239 ms (206–372) | 15 ms (7–20) | 1349 ms (496–1943) | 395 MiB (378–402) |
| Genes linear, after | 2067 ms (1809–2504) | 236 ms (202–252) | 12 ms (8–20) | 1196 ms (978–1354) | 394 MiB (393–399) |
| Genes polar, after | 1427 ms (1169–1675) | 210 ms (186–224) | 1150 ms (1080–1729) | 1463 ms (1372–1638) | 476 MiB (472–483) |

Every rectangular median lies inside the other side's range; the peak
RSS on lavapipe grows by about 1 MiB (the larger contract and the moved
helper). SwiftShader's `genes-linear` first frame spreads widely on both
sides: an earlier session's six before runs had a median of 1849 ms
(1649–2012). The polar scene's picker warm-up compiles the picker's own
pipelines after a first frame that did not wait for them.

The new pipelines' compile, from the compilation capture
(`all_shader_compilation_times_and_entry_coverage`, lavapipe, one run,
after; min–max over the variants): polar range bar draw 94–119 ms
(rectangular 99–441), its picked bar 53–90 ms (rectangular 78–176), its
typed pick 52–61 ms (rectangular 77–440); the genomic polar draw
100–176 ms, its picked bar 59–129 ms, its pick 57–62 ms; each new module
16–34 ms.
### Exact ends for meeting polar intervals (#666 fix)

`range_polar_coverage` tests a sample's angle (or radius) half-open
against each polar range bar's exact ends instead of the sector's edge
lines, so a million intervals round a ring leave no gap on WARP. Only
`range_bars_polar.wgsl` changes: 3,450 bytes more source in each of the
two polar range bar modules; no other module, pipeline, binding or
contract entry changes. lavapipe (Mesa 25.2.8, release, 480 × 360,
`MESA_SHADER_CACHE_DISABLE=true`), three runs a side, medians (min–max),
measured on 2026-12-26:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Genes polar, before | 0.658 s (0.53–0.75) | 0.023 s (0.022–0.027) | 0.357 s (0.29–0.42) | 176 MiB (176–177) |
| Genes polar, after | 0.579 s (0.55–0.66) | 0.023 s (0.023–0.026) | 0.402 s (0.29–0.45) | 177 MiB (177–178) |
| Genes linear, before | 0.837 s (0.69–0.87) | 0.023 s (0.021–0.029) | 0.357 s (0.35–0.45) | 170 MiB |
| Genes linear, after | 0.662 s (0.65–0.85) | 0.023 s (0.021–0.025) | 0.349 s (0.34–0.44) | 170 MiB (169–170) |

Every median lies inside the other side's range; the polar scene's peak
grows by about 1 MiB. The rectangular scene does not compile the changed
modules. SwiftShader was not measured for this fix; it runs with the
final measurement of the release.

### Exact ends for meeting rose wedges (#666 fix, second part)

`category_wedge_coverage` gives rose wedges the same half-open test of
exact ends, and both it and `range_polar_coverage` place their samples from
the pixel's exact centre. `category_bars.wgsl` grows by 3,214 bytes (about
half of it comments), spliced into the six bar modules and the three ribbon
modules; `range_bars_polar.wgsl` and its entry change by under 50 bytes.
No pipeline, binding or contract entry changes. lavapipe (Mesa 25.2.8,
release, 480 × 360, `MESA_SHADER_CACHE_DISABLE=true`), before = 913e8888
(the first part), nine runs a side in alternating order, medians
(min–max), measured on 2026-12-26:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Bars flat, before | 0.721 s (0.64–0.95) | 0.024 s (0.022–0.029) | 0.475 s (0.42–0.78) | 171 MiB |
| Bars flat, after | 0.805 s (0.66–0.99) | 0.025 s (0.022–0.028) | 0.444 s (0.38–0.65) | 171 MiB |
| Rose with labels, before | 1.629 s (1.28–2.68) | 0.030 s (0.025–0.035) | 1.245 s (1.15–1.65) | 208 MiB (208–209) |
| Rose with labels, after | 1.456 s (1.33–1.99) | 0.030 s (0.025–0.034) | 1.262 s (1.11–1.73) | 208 MiB (208–209) |
| Genes polar, before | 0.687 s (0.65–0.75) | 0.026 s (0.024–0.032) | 0.394 s (0.31–0.49) | 177 MiB |
| Genes polar, after | 0.820 s (0.49–1.01) | 0.028 s (0.023–0.034) | 0.324 s (0.28–0.46) | 178 MiB |

Every median lies inside the other side's range, and the first frame moves
both ways (bars and genes up, the rose down), so the change is within the
spread on lavapipe; peak memory moves by at most 1 MiB. SwiftShader was not
measured for this fix; it runs with the final measurement of the release.

### Rose wedge ends in data units (#666 fix, Metal)

`category_wedge_coverage` compares a sample in data units of the angle
axis instead of in angles, so Metal's fast math cannot make two
neighbours' ends differ. Only `category_bars.wgsl` changes, by a few
hundred bytes of code. No pipeline, binding or contract entry changes.
lavapipe (Mesa 25.2.8, release, 480 × 360, `MESA_SHADER_CACHE_DISABLE=true`),
before = 4157f2c3, six runs a side in alternating order, medians (min–max),
measured on 2026-12-27; peak RSS from one further run a side:

| Scene | First frame | Later frame | First pick | Peak RSS at the end |
|---|---:|---:|---:|---:|
| Bars flat, before | 0.565 s (0.51–0.60) | 0.019 s (0.016–0.039) | 0.339 s (0.31–0.41) | 172 MiB |
| Bars flat, after | 0.566 s (0.52–0.62) | 0.019 s (0.018–0.020) | 0.339 s (0.33–0.40) | 172 MiB |
| Rose with labels, before | 1.093 s (1.00–1.25) | 0.023 s (0.021–0.023) | 0.968 s (0.85–1.03) | 209 MiB |
| Rose with labels, after | 1.217 s (1.02–1.23) | 0.022 s (0.021–0.023) | 1.039 s (0.98–1.07) | 211 MiB |

Every median lies inside the other side's range. SwiftShader was not
measured for this fix; it runs with the final measurement of the release.

## Flow layout, stacked rows and compressed introns (#678, #668, #670)

Before = integration/0.20 at 4848167a (ribbons, #649), after = this
branch at 25f0a9f7, before its merge with the 0.20 batch (#817), so the
numbers show these changes only. No binding or bind group layout is
added.

**What compiles.** The flow layout (#678) adds a third ribbon module,
`ribbon_flow` (`ribbon_place_flow.wgsl` in place of the plain end
placement), compiled when a chart first draws or picks a flow, with two
render pipelines (draw, picked highlight) and its pick kernel. The node
names are value labels of a new kind in the bar module: two pipelines
(`ValueLabelFlow`, `ValueLabelFlowSelection`), which the full prewarm
creates as it does every value label kind, and a pick kernel
(`pick_value_labels_flow`). Stacked rows (#668) add no shader code. The
compression (#670) adds `genomic_compress` to `common/genomic.wgsl`,
reached only with the override `GENOMIC_COMPRESSED` on; every genomic
pipeline kind has a compressed form from the same module (ten genomic
draw kinds, two genomic ribbon kinds, two typed pick kernels, the nearest
pick and the dash scan's `seg_init_genomic`). A compressed form is
created only by a chart whose genomic axis compresses, one per kind that
chart draws (the `track-compressed` scene: stroke, fill, dash scan and
nearest pick), and never prewarmed;
`compressed_genomic_pipelines_are_created_only_for_a_compressed_axis`
checks that a chart without one creates none.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| bar | 290,357 | 294,813 | 307,748 | 312,204 |
| ribbon | 152,546 | 153,827 | 169,937 | 171,218 |
| ribbon_flow (new) | | 160,556 | | 177,947 |
| ribbon_genomic | 156,915 | 161,528 | 174,306 | 178,919 |
| scatter_genomic | 73,380 | 76,712 | 90,771 | 94,103 |
| line_genomic | 86,248 | 89,580 | 103,639 | 106,971 |
| bar_range_genomic | 176,988 | 180,320 | 194,379 | 197,711 |
| line_arc | 51,505 | 54,837 | 68,896 | 72,228 |
| pick_nearest_genomic | 51,082 | 54,414 | 68,473 | 71,805 |

Every other module is byte for byte the size it was.

**Two regressions found and fixed while measuring.** (1) With
`genomic_compress` compiled into every genomic pipeline behind a uniform
branch (`n > 0`), lavapipe drew every genomic chart about a tenth slower
even with no axis compressed: `track-genomic`, five alternating runs,
first frame 0.771 s before and 0.893 s after (medians), later frame
0.476 s and 0.533 s. With the search switched off by a constant, two
alternating runs gave 0.65–0.68 s and 0.39–0.41 s on both sides, hence
the compressed pipeline forms. (2) The flow node box and outline edge
sat in `common/ribbon.wgsl` behind `ribbon_flow_nodes()`, a constant
`false` outside the flow module; lavapipe still inlined the polar cap
walk they call before folding it, and `ribbon-chords` peaked at 240 MiB
(after the first frame) instead of 199 MiB. They are now hooks of the end
placement fragments (`ribbon_edge_at`, `ribbon_flow_node_cross`): 198 MiB
below.

Scenes of `crates/renderer/tests/value_label_measure.rs` and
`crates/web/tests/value_label_timing.rs`: the earlier ones as described
above (#645, #649, #752), `bars-flat`, `radar-labels` and `box-plots`
for the bar module; new: `track-compressed`, the `track-genomic` line on
an axis keeping two intervals of each segment, and `flow-sankey`, a
Sankey of 200 named nodes in four stages and 3,000 links in their
source's colour. Lavapipe (Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`,
release, 480 × 360), before and after alternating, each in a fresh
process, medians (min–max) of five runs, measured on 2026-12-26. The
container was busy during this run (the `track-linear` control spans
0.68–1.07 s for one binary), so the times overlap throughout; the peak
memory, which does not vary with load, is the comparison to read.

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame | RSS at the end |
|---|---:|---:|---:|---:|---:|
| `track-linear`, before | 0.827 s (0.684–0.895) | 0.558 s (0.422–0.800) | 0.671 s (0.347–0.725) | 139 MiB (139–139) | 169 MiB (168–169) |
| `track-linear`, after | 0.882 s (0.831–1.065) | 0.563 s (0.427–0.689) | 0.761 s (0.442–0.930) | 138 MiB (138–139) | 170 MiB (169–170) |
| `track-genomic`, before | 0.992 s (0.731–1.265) | 0.546 s (0.421–0.672) | 0.483 s (0.342–0.546) | 142 MiB (141–142) | 168 MiB (168–170) |
| `track-genomic`, after | 1.002 s (0.734–1.231) | 0.656 s (0.441–0.854) | 0.573 s (0.328–1.218) | 142 MiB (142–143) | 171 MiB (170–171) |
| `track-compressed`, after | 1.052 s (0.958–1.439) | 0.650 s (0.518–0.708) | 0.548 s (0.378–0.622) | 144 MiB (144–145) | 173 MiB (172–174) |
| `genes-genomic`, before | 1.301 s (0.902–1.564) | 0.842 s (0.682–1.473) | 0.626 s (0.480–0.944) | 142 MiB (141–142) | 178 MiB (177–180) |
| `genes-genomic`, after | 1.059 s (0.764–1.275) | 1.024 s (0.689–1.245) | 0.723 s (0.459–0.956) | 144 MiB (144–144) | 181 MiB (180–181) |
| `bars-flat`, before | 0.829 s (0.623–1.454) | 0.666 s (0.547–0.932) | 0.570 s (0.442–0.915) | 139 MiB (138–139) | 168 MiB (168–169) |
| `bars-flat`, after | 1.144 s (0.740–1.240) | 0.779 s (0.570–0.919) | 0.586 s (0.463–0.846) | 139 MiB (138–139) | 168 MiB (168–169) |
| `radar-labels`, before | 3.834 s (2.839–5.283) | 3.497 s (2.534–4.667) | 2.365 s (1.785–2.953) | 190 MiB (188–190) | 228 MiB (227–229) |
| `radar-labels`, after | 4.019 s (2.786–4.294) | 3.209 s (3.039–3.724) | 2.025 s (1.911–2.477) | 190 MiB (189–190) | 228 MiB (226–230) |
| `box-plots`, before | 1.279 s (0.856–1.501) | 0.881 s (0.756–1.364) | 0.847 s (0.614–1.053) | 146 MiB (146–146) | 189 MiB (189–189) |
| `box-plots`, after | 1.110 s (0.949–1.715) | 0.959 s (0.797–1.185) | 0.858 s (0.754–0.992) | 146 MiB (145–147) | 189 MiB (188–190) |
| `ribbon-bands`, before | 0.829 s (0.748–0.921) | 0.600 s (0.515–0.820) | 0.643 s (0.498–0.854) | 160 MiB (160–160) | 190 MiB (190–190) |
| `ribbon-bands`, after | 0.955 s (0.619–0.992) | 0.592 s (0.560–1.000) | 0.630 s (0.495–0.771) | 160 MiB (160–161) | 190 MiB (190–191) |
| `ribbon-genomic`, before | 0.734 s (0.702–1.157) | 0.660 s (0.574–0.880) | 0.695 s (0.636–0.837) | 161 MiB (161–162) | 192 MiB (192–192) |
| `ribbon-genomic`, after | 0.848 s (0.710–1.089) | 0.721 s (0.596–0.963) | 0.643 s (0.550–0.687) | 163 MiB (163–163) | 194 MiB (194–194) |
| `ribbon-chords`, before | 1.448 s (1.311–1.681) | 1.316 s (1.243–1.871) | 1.641 s (1.376–2.326) | 198 MiB (197–198) | 253 MiB (253–254) |
| `ribbon-chords`, after | 1.788 s (1.342–1.982) | 1.543 s (1.216–1.906) | 1.519 s (1.390–2.383) | 198 MiB (198–199) | 254 MiB (254–255) |
| `flow-sankey`, after | 1.103 s (0.855–1.282) | 0.828 s (0.681–1.203) | 0.997 s (0.987–1.233) | 154 MiB (153–154) | 186 MiB (186–187) |

Chromium with SwiftShader (headed under Xvfb, `--use-angle=vulkan
--enable-unsafe-swiftshader`, 800 × 500), the GPU process's peak RSS
sampled every 0.1 s, medians (min–max) of three runs alternating. For
`ribbon-chords` a third build, this branch merged with the 0.20 batch
(#817), separates the batch's own effect.

| Scene | First frame | Later frame | First pick | GPU process peak RSS |
|---|---:|---:|---:|---:|
| `track-genomic`, before | 2611 ms (2597–2657) | 681 ms (679–752) | 1062 ms (1006–1175) | 436 MiB (430–436) |
| `track-genomic`, after (merged) | 2638 ms (2568–2716) | 690 ms (620–716) | 1193 ms (1132–1226) | 437 MiB (435–443) |
| `track-compressed`, after (merged) | 2799 ms (2666–2825) | 663 ms (642–708) | 1474 ms (1218–1593) | 445 MiB (443–450) |
| `ribbon-chords`, before | 4261 ms (4231–4334) | 2515 ms (2489–2647) | 5672 ms (5449–5772) | 569 MiB (565–577) |
| `ribbon-chords`, after | 4094 ms (3920–4695) | 2568 ms (2548–2606) | 5904 ms (5803–6133) | 554 MiB (552–557) |
| `ribbon-chords`, after (merged) | 4306 ms (3834–4423) | 2584 ms (2297–2923) | 5862 ms (5839–6934) | 578 MiB (571–588) |

Reading: a genomic chart without a compressed axis compiles and draws as
before; its first pick on SwiftShader is within the spread
(pick_nearest_genomic is 3.3 KB larger in WGSL, the override off). A
compressed axis costs its own pipelines once: on SwiftShader about
+160 ms first frame and +280 ms first pick over the same chart
uncompressed, +8 MiB peak. The chord scene's first pick on SwiftShader is
232 ms (4%) slower after this branch alone, outside the before spread:
the ribbon module carries the flow hooks (+1.3 KB of WGSL). That is the
one regression left; the maintainer accepted it on 2026-12-26.

## Fish and Muller plots (#674)

The fish series draws from a module of its own, `fish`
(`FISH_SHADER_BY_SET`, SHADER_COMMON §5.36), over the polygon series' bind
group layout and pipeline layouts: a fill and a highlight render pipeline
per target and a pick kernel with its reduction, compiled only when a
panel first draws or picks a fish series. The polygon module's params,
colour and selection width moved unchanged into
`data_render/common/polygon_params.wgsl`, and its pick bindings, fold and
second pass into `data_render/common/polygon_pick.wgsl`; both modules
splice the two fragments. The prewarm contract goes from 396 to 402
pipelines (297 → 301 render, 99 → 101 compute); the layouts stay at 75.

A first build drew the bands through the polygon module's own entries,
behind a branch on the source. It made every polygon chart compile the
fish code: the polygon module and its six pipelines alone took 1,594 ms
(1,547–1,693) on lavapipe against 315 ms (315–415) before, and 100.4 MiB
(100.3–100.5) of peak memory against 17.9 MiB (17.8–18.0); the cells
scene's first pick went from 0.244 s to 0.419 s. That build is not kept.

| Module | Basic before | Basic after | Full before | Full after |
|---|---:|---:|---:|---:|
| Polygon, WGSL bytes | 39,564 | 40,696 | 56,955 | 58,087 |
| Fish, WGSL bytes | – | 43,093 | – | 60,484 |

The polygon module grows by the two fragments' header comments and the
reduction's helper call; its functions are the same.

Each module alone, compiled in a fresh process with its six pipelines
(fill and highlight at 1 and 4 samples, the pick and its reduction, the
full set), alternating before and after, three runs: on lavapipe
(`MESA_SHADER_CACHE_DISABLE=true`, release, a throwaway probe that creates
the module and the pipelines and reads `VmHWM` before and after); on
Chromium 159 with SwiftShader from `ci/shader_compile.cjs` over the
module's captured pipelines in both sets (twelve), the GPU process's peak
RSS sampled every 0.1 s. Medians (min–max), measured on 2026-12-26.

| Module | lavapipe, compile | lavapipe, peak memory | SwiftShader, compile | SwiftShader, GPU process peak |
|---|---:|---:|---:|---:|
| Polygon, before | 457 ms (332–506) | +18.0 MiB (17.9–18.0) | 4,761 ms (4,644–5,158) | 159 MiB (158–159) |
| Polygon, after | 339 ms (329–368) | +17.9 MiB (17.8–18.0) | 5,039 ms (4,812–5,363) | 159 MiB (159–162) |
| Fish | 339 ms (328–546) | +25.9 MiB (25.9–26.0) | 5,612 ms (5,248–5,759) | 169 MiB (168–170) |

Scenes `cells` (#650) and `fish` of `crates/renderer/tests/value_label_measure.rs`
and `crates/web/tests/value_label_timing.rs`; `fish` is 364 clones of a
six-level ternary tree over 24 times as one centred fish series (8,372
bands). Before is integration/0.20 at ec37b35c, after is this change, each
run in a fresh process or browser (lavapipe, release; headed Chromium 159
with SwiftShader under Xvfb, the test's debug build, the GPU process's
peak RSS sampled every 0.1 s). lavapipe five runs, the browser three, before
and after interleaved, medians (min–max), measured on 2026-12-26. This
machine ran about twice as slow as for the earlier sections' tables.

lavapipe:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Cells, before | 0.543 s (0.513–0.582) | 0.407 s (0.373–0.501) | 0.406 s (0.327–0.462) | 127 MiB (126–127) |
| Cells, after | 0.501 s (0.375–0.549) | 0.388 s (0.292–0.489) | 0.342 s (0.255–0.406) | 128 MiB (127–128) |
| Points, linear, before | 0.471 s (0.379–0.614) | 0.332 s (0.299–0.455) | 0.573 s (0.504–0.900) | 125 MiB (125–125) |
| Points, linear, after | 0.364 s (0.359–0.502) | 0.304 s (0.263–0.453) | 0.630 s (0.426–0.862) | 126 MiB (126–127) |
| Fish | 0.607 s (0.554–0.616) | 0.443 s (0.322–0.509) | 0.372 s (0.280–0.502) | 129 MiB (128–129) |

Chromium + SwiftShader:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| Cells, before | 1.75 s (1.70–1.89) | 0.99 s (0.94–1.03) | 0.95 s (0.56–0.97) | 389 MiB (389–399) |
| Cells, after | 1.71 s (1.69–1.94) | 0.98 s (0.85–1.11) | 0.96 s (0.90–1.07) | 399 MiB (387–399) |
| Fish | 1.87 s (1.82–2.01) | 1.26 s (1.12–1.26) | 1.62 s (1.52–1.78) | 401 MiB (400–402) |

Every after range of the polygon module and the existing scenes holds or
overlaps its before range: the split leaves polygon charts as they were.
The fish module costs about what the polygon module does, once, when a
chart first draws a fish series. A fish band's vertex walks its clone's
depth at four times and its fragment shades two cubic edges; the browser
later frame is that work over 8,372 bands on a software rasterizer.

## Highlighted rows in the vector export (#651)

The SVG and PDF exports with `VectorData::Marks` write a highlighted row
set through the emit entries that write picked rows (`SHADER_COMMON.md`
§5.30). Only the export's emit modules change; no draw module, pipeline,
bind group layout or binding changes, and the pipeline count is the same.
Source growth: `common/vector_emit.wgsl` +990 bytes (in every emit module),
`bar_emit.wgsl` +1,643, `field_emit.wgsl` +808, `scatter_emit.wgsl` +154.

Lavapipe, `all_shader_compilation_times_and_entry_coverage`, median of three
runs before and after (range in brackets), in ms:

| Emit module or entry | Before | After |
|---|---:|---:|
| marker emit module | 8.3 [6.5–10.2] | 7.6 [6.2–11.6] |
| `vector_emit_markers` | 70.7 [52.9–81.8] | 68.5 [50.4–128.9] |
| line emit module | 8.7 [6.2–13.2] | 8.5 [6.0–12.9] |
| error bar emit module | 5.8 [4.9–6.7] | 6.1 [4.5–11.4] |
| field emit module | 12.8 [11.3–17.5] | 14.2 [10.9–17.3] |
| `vector_emit_field_selection` | 46.3 [24.3–77.7] | 42.4 [25.6–56.3] |
| bar emit module | 25.3 [19.0–30.4] | 20.7 [19.2–22.6] |
| `vector_emit_bar_selection` | 166.6 [58.4–306.9] | 166.7 [58.9–421.8] |
| `vector_emit_category_bar_selection` | 67.9 [47.3–90.4] | 65.2 [50.2–84.8] |
| `vector_emit_range_bar_selection` | 94.0 [50.3–168.8] | 90.7 [51.1–167.1] |
| `vector_emit_box_plot_selection` | 105.4 [52.0–218.7] | 102.4 [52.4–164.2] |
| `vector_emit_violin_selection` | 122.6 [63.4–251.6] | 119.0 [61.1–170.0] |
| All 25 emit modules and entries | 2,026.7 | 1,977.7 |

Every change is inside the run-to-run spread. The emits compile only when a
document is exported with marks, so no frame, first pick or prewarm reads
them. Chromium with SwiftShader is left for the single full run at the end
of 0.20.

## Picture annotations (#830)

`annotation_marks.wgsl` gains piece kind 3, a picture sampled from its
chain of box-filtered levels in the layer's atlas (`image_sample` and three
small helpers). No module, pipeline, binding or bind group layout is
added; the marks pipeline keeps its two variants (single-sample and the
target's multisampled one). The module grows from 5,394 to 8,084 bytes,
about a third of that comments.

Compile times, before (the WGSL of 3f611a98) and after, median of three
runs (min–max). Lavapipe (Mesa, shader cache off) from
`all_shader_compilation_times_and_entry_coverage`, the module's four
compiles and the pipeline's four variants per run; SwiftShader from
`ci/shader_compile.cjs` over the module and its two pipelines alone
(Chromium, `--use-angle=vulkan --enable-unsafe-swiftshader`):

| Item | before | after |
|---|---:|---:|
| lavapipe, module | 1.16 ms (0.88–1.62) | 1.59 ms (1.29–1.97) |
| lavapipe, pipeline | 4.07 ms (3.01–6.29) | 5.41 ms (4.55–7.10) |
| SwiftShader, module | 2.1 ms (1.8–9.6) | 2.9 ms (2.6–3.0) |
| SwiftShader, pipeline 1x | 20.3 ms (20.2–25.2) | 24.6 ms (18.7–28.3) |
| SwiftShader, pipeline 4x | 12.7 ms (11.2–30.8) | 18.0 ms (14.1–19.4) |

The pipeline compiles 1.3 ms (lavapipe) to 5 ms (SwiftShader) longer, once
per target, for the new fragment branch.

Frames, from `cargo run --release -p figgy-renderer --example
annotation_pan_bench` on lavapipe (shader cache off) at 1920 × 1080 (60
items, no picture, so this is what every annotated chart pays), the
before and after binaries alternating, six runs a side, median (min–max):

| Measure | before | after |
|---|---:|---:|
| Pan frame with the layer | 33.67 ms (31.75–42.53) | 33.78 ms (32.51–36.40) |
| Pan frame without annotations | 26.78 ms (25.88–32.38) | 26.38 ms (24.97–27.09) |
| First annotated frame (view, prepare, paint, compiles) | 353.3 ms (314.7–410.8) | 381.8 ms (361.1–440.9) |
| Peak RSS of the run | 256.5 MiB (247–257) | 258 MiB (257–260) |

The pan frames are unchanged. The first annotated frame's medians differ
by 28 ms with ranges that overlap by most of their width; the compile
itself accounts for about 1.3 ms of it on lavapipe. A pick is unchanged:
the annotation hit map is the CPU map, and the GPU pick pass draws no
annotation. The SwiftShader browser frames were not measured; the compile
table above is the browser side.

A picture's own cost is outside this table: decoding the file and
building its levels when the atlas is built (once, not per pan or zoom),
and its atlas block, at most 1.5 × width × height × 4 bytes of GPU memory.

## Heat map cell style (#827)

A heat map's cell border, gaps after listed rows and columns and outlined
cells are drawn by their own fragment entry `fs_field_cell_style`
(`PrecisePipeline::FieldCellStyle`) and picked by their own compute entry
`pick_field_cell_style` (`DataPickKernel::FieldCellStyle`), both in the
`field` module and both created only when a heat map with a cell style is
drawn or picked. `fs_main`, `field_cell_sample` and `pick_field_cell`, which
a plain heat map uses, are unchanged; the cell style locates its cell
again in `field_cell_box`. `FieldParams` (`common/field_grid.wgsl`) grows
from 80 to 144 bytes (the list offsets and counts, the three widths and the
two colours); the lists ride in the grid table after the grid's columns. No
binding or bind group layout is added. The prewarm contract is
regenerated.

A first version drew the style in `fs_main` and tested gaps in
`pick_field_cell`. Plain heat maps then paid for it: lavapipe's first frame
0.764 → 0.843 s, and on SwiftShader the first pick 1.0 → 4.5 s (part of that
was a stale contract skipping the field module's prewarm). Both entries
were split off and `field_cell_sample` restored before the numbers below.

WGSL bytes of the assembled modules that change (the others are
byte-identical):

| Module | Basic set | Full set |
|---|---:|---:|
| `field` | 146,873 → 154,018 | 169,793 → 176,938 |
| `field_emit` (vector marks) | 146,739 → 147,507 | 169,659 → 170,427 |
| `contour_anchor` | 72,352 → 73,120 | 95,272 → 96,040 |
| `surface` | 105,521 → 106,289 | 128,441 → 129,209 |
| `tri_mesh` | 114,575 → 115,343 | 137,495 → 138,263 |
| `tri_surface` | 109,537 → 110,305 | 132,457 → 133,225 |

The cell style's functions and entries live in `field_entry.wgsl` (#792),
which only the `field` module splices; the other modules carry the 768
bytes of `FieldParams`' new fields and the flag. Sizes are on
integration/0.20 at bf668cbe; the timings below were taken on a7947e5c,
before #663, #662 and #792 moved the field entries, with the same code.

Pipelines: one more precise kind (`FieldCellStyle`, 59 in all) and one more data pick kernel (`FieldCellStyle`, 37 in all);
neither new one is created for a chart without a cell style.

A flat heat map from f64 columns with no cell style (the cost where the
feature is not used): scene `heatmap` of
`crates/renderer/tests/column_lanes_measure.rs` (64 × 64 cells) and scene
`heatmap-cells` of `crates/web/tests/value_label_timing.rs` (200 × 150; it
was named `heatmap` when measured, before #663 took that name); and in the
browser `heatmap-styled`
(the same with a 1 px white border, a 3 px gap after every tenth column and
row and 50 outlined cells at 2 px). Before is integration/0.20 at a7947e5c,
after is this change, each with its own contract; each run in a fresh
process or browser. Measured on 2026-12-26 (lavapipe, Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release; headed Chromium with SwiftShader
under Xvfb, the GPU process's RSS sampled every 0.1 s). Medians (min–max).

lavapipe, `heatmap`, 5 runs a side, alternating:

| | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| before | 0.717 s (0.689–0.737) | 0.042 s (0.041–0.045) | 1.273 s (1.133–1.551) | 162 MiB (162–162) |
| after | 0.727 s (0.701–0.832) | 0.043 s (0.041–0.049) | 1.231 s (1.120–1.554) | 164 MiB (163–164) |

The first pick is bimodal on both sides (about 1.15 s or 1.5 s). The 2 MiB
peak is the larger `field` module (+7,144 bytes, 5%; the cell style's helpers were in `field_columnar.wgsl` then).

Chromium + SwiftShader, 3 runs a side:

| Scene | First frame | Later frame | Picker warm-up | First pick | GPU process peak |
|---|---:|---:|---:|---:|---:|
| `heatmap-cells`, before | 3308 ms (3051–3469) | 773 ms (624–933) | 4 ms (4–6) | 1120 ms (914–1617) | 471 MiB (471–477) |
| `heatmap-cells`, after | 2554 ms (2544–3061) | 537 ms (513–664) | 4 ms (3–8) | 871 ms (607–1072) | 470 MiB (470–472) |
| `heatmap-styled`, after | 4166 ms (3683–4577) | 1210 ms (1107–1268) | 4 ms (3–5) | 1779 ms (1551–2017) | 588 MiB (585–590) |

The plain heat map's medians lie inside the other side's range (earlier
before runs on the same day: first frame 2.56–3.30 s, first pick
0.89–1.22 s). A styled heat map compiles its own draw pipeline and pick
kernel (the first frame and first pick above) and costs about twice the
plain later frame on SwiftShader: each fragment locates its cell a second
time and binary-searches the gap and outline lists.

## Region selection (#684)

The lasso and box selection adds one module, `pick_select_region`
(`REGION_SELECT_MODULE`: the nearest-datum pick's 2D fragments and
`gpu_pick/region_entry.wgsl`), and one compute pipeline per shader set,
created by the first region selection and never prewarmed, so a chart that
never selects compiles nothing new. No existing WGSL fragment changed, so
every other module is byte for byte what it was, and no bind group or
pipeline layout is added: the kernel runs on the point picker's exact
layout. The prewarm contract gains the new pipeline in both sets.

| Module | Basic | Full |
|---|---:|---:|
| Region selection, WGSL bytes | 52,769 | 70,160 |

`crates/renderer/tests/region_select.rs`, `measure_region_selection`
(ignored; run alone with `--ignored --nocapture`): 100,000 rows, a
64-vertex lasso, three fresh processes on lavapipe (Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`), 2026-12-26. The first selection of a
process includes the picker registry, the pipeline's compile and the
dispatch.

| | Median (min–max) |
|---|---:|
| First selection | 0.192 s (0.155–0.231) |
| Later selection | 0.008 s (0.006–0.008) |
| Peak RSS of the process | 186.7 MiB (186.4–187.1) |

Cost with the data (`a_million_rows_with_large_lassos`, lavapipe): one
million rows take 40–46 ms with a 64-vertex lasso and 0.51–0.68 s with a
1024-vertex one (rows times vertices; nothing is capped, rule 10). Chromium
with SwiftShader is measured in the 0.20 final run.

### Genomic axes (#684, #645)

A series on a genomic axis selects through `pick_select_region_genomic`:
the genomic nearest pick's fragments (`common/genomic.wgsl`,
`nearest_project_genomic.wgsl`) and the same `region_entry.wgsl`, with
one compute pipeline per shader set and one bind group layout (group 2:
the region, the start table and the segment columns), created by the
first selection of a genomic series and never prewarmed. No fragment
changed; a chart that selects no genomic series compiles nothing new.

| Module | Basic | Full |
|---|---:|---:|
| Genomic region selection, WGSL bytes | 51,033 | 68,424 |

`crates/renderer/tests/genomic_render.rs`,
`measure_genomic_region_selection` (ignored; run alone with
`--ignored --nocapture`): 100,000 rows on 23 segments, a 64-vertex lasso,
three fresh processes on lavapipe (Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`), 2026-12-26. The peak RSS is the test
process's, which also draws the chart for its pick ink, so it is not
comparable with the flat measurement above.

| | Median (min–max) |
|---|---:|
| First genomic selection | 0.148 s (0.140–0.150) |
| Later selection | 0.009 s (0.007–0.009) |
| Peak RSS of the process | 282.8 MiB (282.8–283.1) |

## Markers drawn whole at the plot edge (#895)

The transform uniform gains one `vec4` (`marker_window`, 304 → 320 bytes)
in every module that splices `common/transform.wgsl`; the scatter fragment
(`scatter_columnar.wgsl`) gains `marker_kept`, which the marker, mapped
marker, ring, sketch, constellation, planet and emit entries call, and the
pick core gains `pick_marker_kept` for the marker candidate. A chart that
keeps the default (`clip_markers` unset) has an empty window, so every
marker passes. No binding, bind group layout, entry point or pipeline is
added or removed; the prewarm contract is regenerated (source keys only).
Module sizes (WGSL bytes, basic and full sets):

| Module | Basic set | Full set |
|---|---:|---:|
| `scatter` | 89,974 → 91,082 | 107,365 → 108,473 |
| `scatter_emit` | 92,835 → 93,912 | 110,226 → 111,303 |
| `scatter_genomic`, `scatter_highlight`, `scatter_genomic_highlight` | +961 | +961 |
| `pick_marker`, `pick_marker_line` | +776 | +776 |
| other `pick_*` | +601 | +601 |
| every other module (the uniform field only) | +134 | +134 |

Scenes `points-linear` (1,000 markers, with the SVG and PDF exports with
data marks) and `box-plots` of `crates/renderer/tests/value_label_measure.rs`
and `crates/web/tests/value_label_timing.rs`. Before is integration/0.20 at
9ecf4b75; after is this change. Measured on 2026-12-27: lavapipe (Mesa
25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release, each run in a fresh
process, sides interleaved); headed Chromium with SwiftShader under Xvfb
(release wasm, each run in a fresh browser, sides interleaved). Medians
(min–max).

lavapipe, 3 runs a side:

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| Points, before | 0.340 s (0.320–0.479) | 0.028 s (0.028–0.030) | 0.388 s (0.308–0.461) | 127 MiB (127–128) |
| Points, after | 0.366 s (0.357–0.426) | 0.025 s (0.024–0.028) | 0.404 s (0.336–0.672) | 127 MiB (127–129) |
| Box plots, before | 1.257 s (1.140–1.280) | 0.035 s (0.031–0.035) | 0.714 s (0.633–0.735) | 148 MiB |
| Box plots, after | 1.123 s (0.870–1.217) | 0.036 s (0.030–0.037) | 0.641 s (0.573–0.738) | 149 MiB |

The points scene's first SVG export with marks: 0.473 s (0.423–0.517)
before, 0.519 s (0.417–0.521) after; the PDF export 0.044 s (0.038–0.048)
and 0.043 s (0.041–0.048). The files are the same size (SVG 81,168 B, PDF
66,696 B).

Chromium + SwiftShader, `points-linear`, 5 runs a side:

| Side | First frame | Later frame | First pick |
|---|---:|---:|---:|
| Before | 754 ms (582–1027) | 166 ms (94–260) | 290 ms (147–376) |
| After | 756 ms (545–878) | 138 ms (99–241) | 304 ms (161–446) |

Every difference is inside the spread of the other side.

## Boxes at numeric positions, log slots (#900)

`category_slot_edge` (`common/category_bars.wgsl`) multiplies the position
by `exp2(±slot_half.x)` when `CategoryBarParams::flags` has the new
`CATEGORY_FLAG_LOG_SLOT` (a range bar or box series with `slot_decades`),
and adds half the slot as before otherwise. No binding, bind group layout,
params field or pipeline is added; the prewarm contract is regenerated.

WGSL bytes of the assembled modules that change (the others are
byte-identical), basic and full sets alike: +552 bytes each in `bar`,
`bar_emit`, `bar_letter`, `bar_range_genomic`, `bar_range_polar`,
`bar_range_polar_genomic`, `ribbon`, `ribbon_flow` and `ribbon_genomic`
(for example `bar` full 337,979 → 338,531).

lavapipe (Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release), scene
`bars` of `crates/renderer/tests/column_lanes_measure.rs` (f64 columns),
before = integration/0.20 at c40e6903, 5 runs a side, alternating, each in
a fresh process. Medians (min–max):

| | First frame | Later frame | First pick | Peak RSS after the first frame |
|---|---:|---:|---:|---:|
| before | 0.465 s (0.455–0.471) | 0.013 s (0.013–0.014) | 0.304 s (0.301–0.588) | 150 MiB (150–151) |
| after | 0.475 s (0.464–0.481) | 0.013 s (0.013–0.014) | 0.311 s (0.308–0.328) | 152 MiB (152–153) |

The first frame's medians are 2% apart with overlapping ranges; the 2 MiB
peak is the larger bar module. Chromium with SwiftShader was not measured
for this change: a first run used a stale prewarm contract (so the bar
module compiled at the first pick, not in the prewarm) and is not valid.
The final 0.20 run compares the whole shader set with 0.19.8 there.

## Bar error bars (#902)

Two fragments join the bar module (`common/bar_errors.wgsl`,
`common/bar_errors_entry.wgsl`; `bar_errors.wgsl` also joins `bar_emit`):
the error bar's anchor from the bars' own slot rule, its three quads, the
vertex and fragment entries, the pick and the vector emit.
`errorbar_segment` gains `errorbar_cap_open` (a cap whose error is 0
collapses). `category_bars.wgsl` lifts the position and member lookups of
`category_bar` into `category_position` and `category_bar_member`, which
grows every module that splices it. Two render pipelines
(`vs_category_bar_errors`, `vs_range_bar_errors` with `fs_bar_errors`),
two pick kernels and one vector emit entry, each created only for a series
with errors; no binding or bind group layout is added (the error columns
and style ride at the end of the category lane table). The prewarm
contract is regenerated. Module sizes (WGSL bytes) that change, basic and
full sets alike:

| Module | Basic set | Full set |
|---|---:|---:|
| `bar` | 320,588 → 333,580 | 337,979 → 350,971 |
| `bar_emit` | 248,940 → 258,044 | 266,331 → 275,435 |
| `bar_letter`, `bar_range_genomic`, `bar_range_polar`, `bar_range_polar_genomic`, `ribbon`, `ribbon_flow`, `ribbon_genomic` | +1,797 | +1,797 |
| `errorbar_emit` | 60,957 → 61,968 | 78,348 → 79,359 |
| `errorbar`, `pick_marker`, `pick_marker_line` | +829 | +829 |

Scenes `bars-flat` and `bars-errors` (the same bars with symmetric error
bars) of `crates/renderer/tests/value_label_measure.rs`, with
`FIGGY_MEASURE_MARKS` set. Before is integration/0.20 at c40e6903; after is
this change. Measured on 2026-12-27 on lavapipe (Mesa 25.2.8,
`MESA_SHADER_CACHE_DISABLE=true`, release, each run in a fresh process,
sides interleaved), 3 runs a side. Medians (min–max).

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame | Peak RSS at the end |
|---|---:|---:|---:|---:|---:|
| Bars, before | 0.480 s (0.475–0.501) | 0.015 s | 0.296 s (0.294–0.301) | 141 MiB (139–141) | 179 MiB (178–179) |
| Bars, after | 0.480 s (0.478–0.481) | 0.015 s (0.014–0.015) | 0.291 s (0.290–0.297) | 140 MiB (139–140) | 178 MiB (178–179) |
| Bars with errors, after | 0.580 s (0.566–0.580) | 0.015 s | 0.380 s (0.379–0.380) | 142 MiB | 183 MiB (183–184) |

The first SVG export with marks: 0.178 s (0.178–0.180) before and 0.179 s
(0.178–0.181) after for the plain bars, whose SVG (42,701 B) and PDF
(13,129 B) are byte for byte the same; 0.286 s (0.285–0.286) with errors,
which compiles the error emit (SVG 43,723 B, PDF 13,485 B). Plain bars pay
nothing beyond the larger module; a chart with bar errors pays one render
pipeline (+0.10 s first frame), one pick kernel (+0.09 s first pick) and
one emit pipeline on lavapipe. Chromium with SwiftShader was not measured
for this change; the final 0.20 run compares the whole shader set with
0.19.8 there (`crates/web/tests/value_label_timing.rs` gains the
`bars-errors` scene for it).

## Violin and area fill patterns, dashed median (#901)

The violin fragment passes its half's pattern lanes (two flat locations)
and calls `fill_pattern_apply` in `fs_violin`; the box strokes entry keeps
a dashed median's on-spans through `dash_pattern_on`, now its own fragment
`common/dash_pattern.wgsl` (moved verbatim out of `line_stroke.wgsl`); the
line module's area fill reads its pattern from the `Style` lanes it did not
use and calls `fill_pattern_apply`, so the line and tree modules splice
`fill_pattern.wgsl`. The bar and line emits write the pattern and dash
lanes. No binding, bind group layout, entry point or pipeline is added
(121 modules, 1,015 pipelines before and after); the prewarm contract is
regenerated (source keys only). Module sizes (WGSL bytes, basic and full
sets) that change:

| Module | Basic set | Full set |
|---|---:|---:|
| `bar` | 320,588 → 325,556 | 337,979 → 342,947 |
| `bar_letter` | 217,496 → 217,828 | 234,887 → 235,219 |
| `bar_emit` | 248,940 → 251,171 | 266,331 → 268,562 |
| `line` | 115,721 → 121,093 | 133,112 → 138,484 |
| `line_genomic` | 89,911 → 95,283 | 107,302 → 112,674 |
| `line_emit` | 89,695 → 95,733 | 107,086 → 113,124 |
| `tree`, `tree` pick | 107,311 → 112,683 | 124,702 → 130,074 |
| `errorbar`, `errorbar_emit`, `ribbon*`, `pick_line`, `pick_marker*` | +425 | +425 |

The +425 bytes are the new fragment's header comment.

Scenes `box-plots` (two flat notched box series over eight categories with
means and outliers), `violins` (split violins over eight categories with a
box and 4,000 raw points) and `track-linear` (a dashed line of 4,096
samples filled to a baseline) of `crates/renderer/tests/value_label_measure.rs`,
with `FIGGY_MEASURE_MARKS=1`; none of them sets a pattern or a dashed
median, so they measure what plain charts pay. Before is integration/0.20
at c40e6903; after is this change. Measured on 2026-12-27: lavapipe (Mesa
25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release, each run in a fresh
process, sides interleaved), 3 runs a side. Medians (min–max).

| Scene | First frame | Later frame | First pick | Peak RSS after the first frame | Peak RSS at the end |
|---|---:|---:|---:|---:|---:|
| Box plots, before | 0.865 s (0.816–0.901) | 0.027 s (0.025–0.029) | 0.552 s (0.541–0.607) | 147 MiB (147–148) | 200 MiB (200–201) |
| Box plots, after | 0.886 s (0.859–0.888) | 0.025 s (0.025–0.026) | 0.539 s (0.525–0.546) | 149 MiB (149–150) | 202 MiB |
| Violins, before | 1.320 s (1.294–1.324) | 0.034 s (0.034–0.035) | 1.136 s (1.101–1.144) | 158 MiB | 221 MiB |
| Violins, after | 1.374 s (1.364–1.386) | 0.032 s (0.032–0.039) | 1.120 s (1.107–1.438) | 160 MiB (160–161) | 223 MiB (223–224) |
| Filled line, before | 0.662 s (0.653–0.663) | 0.035 s (0.033–0.037) | 0.348 s (0.334–0.612) | 139 MiB | 180 MiB (178–180) |
| Filled line, after | 0.652 s (0.637–0.655) | 0.034 s (0.033–0.036) | 0.329 s (0.320–0.594) | 140 MiB (138–140) | 182 MiB |

First SVG export with marks (compiles the bar emit): box plots 0.531 s
(0.526–0.543) before, 0.527 s (0.524–0.537) after; violins 0.904 s
(0.885–0.915) before, 0.943 s (0.934–1.115) after. PDF exports and file
sizes are unchanged (box plots SVG 159,033 B, PDF 40,262 B; violins SVG
617,737 B, PDF 295,469 B): plain charts write the same marks.

The violins' first frame is 54 ms (4 %) slower in every run: the bar
module, which the violin pipelines compile from, grows by 5 KB (the
pattern apply in `fs_violin` and the median dash), and lavapipe compiles
the larger module once. Later frames and picks do not change; the box plot
and filled line differences are within their spread. Chromium with
SwiftShader was not run for this change: the final 0.20 run compares the
whole shader set with 0.19.8 there.

## The 0.20 release against 0.19.8

The release check of the whole 0.20 shader set compared figgy-renderer 0.19.8
(594d732f) with the 0.20 freeze, integration/0.20 at bee6e081, on
2026-12-27. Each was built in its own worktree and target directory as a
release build in the same cloud container, and each figure is the median
of three runs with the range in brackets. Earlier sections measured on a
busier container, so compare only the runs within one table.

Every pipeline is compiled from the compilation capture (the lib test
`shader_compile_tests::all_shader_compilation_times_and_entry_coverage`
with `FIGGY_SHADER_COMPILE_REPORT`, then `ci/shader_compile.cjs` on its
output). The capture keeps every pipeline of four renderers alive, so its
memory is the worst case, not a page's:

| | 0.19.8 | 0.20 (bee6e081) |
|---|---:|---:|
| WGSL sources / bytes | 59 / 4.07 MB | 121 / 11.53 MB |
| Modules / pipelines created | 113 / 558 | 240 / 1,029 |
| lavapipe, capture wall time | 37.4 s (36.8–39.1) | 87.3 s (86.2–92.9) |
| lavapipe, peak RSS | 1,008 MiB (1,001–1,009) | 2,135 MiB (2,134–2,135) |
| SwiftShader, every pipeline, wall time | 4 min 12 s (4:10–4:16) | 10 min 30 s (10:16–10:46) |
| SwiftShader, GPU process peak | 796 MiB (792–800) | 1,489 MiB (1,487–1,501) |
| SwiftShader, pipelines over 30 s | 0 | 0 |
| SwiftShader, slowest pipeline | 7.0 s (6.8–7.2) | 12.2 s (11.5–12.4) |

The slowest pipelines on SwiftShader at 0.20 are `figgy field cell style data
pick pipeline` (#827) at 12.2 s, `figgy GPU pick exact candidate pipeline` at
9.2 s, `figgy field contour data pick pipeline` at 7.6 s, and
`vector_emit_box_plots` and `figgy field cell data pick pipeline` at 6.2 s
each. None comes near the 30 s limit.

Compile memory and time grow with the number of pipelines. The memory per
pipeline stays the same: about 1.8 MiB (0.19.8) and 2.1 MiB (0.20) on
lavapipe, and 1.4 MiB on SwiftShader for both. The 471 additional
pipelines come from the 0.20 charts and options. They have 179 new
labels, which take 30.6 s of lavapipe's create time. A host compiles all of them only when it calls
`prewarm_all`. The 0.19.8 pipelines that 0.20 keeps take 54.3 s of
lavapipe create time instead of 35.8 s, which is where a page of existing
charts pays (below). Where that time goes was measured afterwards (next
section): a pipeline-by-pipeline split, not the module sizes, names the
causes.

Existing charts, one per process, through the export path (`first_frame_and_first_pick`
in `value_label_measure.rs`), on lavapipe, in seconds:

| Scene | First frame | First pick | Peak at the end |
|---|---:|---:|---:|
| `bars-labels` | 0.861 → 0.992 | 0.835 → 0.881 | 180 → 186 MiB |
| `box-plots` | 0.712 → 0.871 | 0.487 → 0.547 | 187 → 191 MiB |
| `candles` | 0.575 → 0.710 | 0.332 → 0.373 | 167 → 169 MiB |
| `hexbin` | 0.515 → 0.602 | 0.782 → 0.997 | 202 → 210 MiB |
| `histogram-bins` | 0.383 → 0.418 | 0.275 → 0.296 | 157 → 159 MiB |
| `points-linear` | 0.314 → 0.304 | 0.383 → 0.314 | 161 → 187 MiB |
| `radar-plain` | 1.135 → 1.466 | 0.505 → 0.596 | 193 → 203 MiB |
| `xy-linear` | 0.658 → 0.743 | 0.325 → 0.769 | 179 → 222 MiB |

A later frame of every scene takes 0.02 to 0.05 s in 0.20, compared with
0.2 to 1.1 s in 0.19.8, because the export pipelines are kept (#811, #817).

A page of those eight charts goes through the on-screen path
(`prepare_registered`, paint into a 480 x 360 target, wait), all on one
renderer, on lavapipe:

| | 0.19.8 | 0.20 |
|---|---:|---:|
| First page | 7.59 s (7.57–7.60) | 11.26 s (11.18–11.50) |
| Later page | 0.084 s (0.082–0.085) | 0.081 s (0.079–0.083) |
| First picks, all eight | 9.15 s (8.98–9.25) | 12.49 s (12.41–12.72) |
| Peak after the first page | 295 MiB | 331 MiB |

On that page the box plot's first frame grows most (1.49 s to 2.62 s),
followed by candles (1.49 s to 2.24 s), histogram bins (1.33 s to 1.90 s)
and the hexagonal bins' first pick (3.79 s to 5.03 s). In each case these
are the same pipelines compiling more slowly, as described above, and
nothing extra is compiled. An earlier compile log of the page showed no
module of a chart that the page does not draw.

Chromium with SwiftShader, one scene per page, built with
`FIGGY_MEASURE_SCENE` (`value_label_timing.rs`), with the GPU process's
peak:

| Scene | First frame | Later frame | First pick | GPU process peak |
|---|---:|---:|---:|---:|
| `bars-labels`, 0.19.8 | 1.84 s (1.79–1.91) | 0.11 s (0.11–0.11) | 1.40 s (1.33–1.55) | 378 MiB (376–380) |
| `bars-labels`, 0.20 | 3.23 s (3.21–3.29) | 0.12 s (0.12–0.12) | 0.90 s (0.85–0.91) | 383 MiB (381–386) |
| `candles`, 0.19.8 | 1.62 s (1.56–1.83) | 0.10 s (0.10–0.10) | 1.04 s (0.78–1.08) | 379 MiB (379–381) |
| `candles`, 0.20 | 2.13 s (2.12–2.14) | 0.13 s (0.12–0.14) | 0.78 s (0.77–0.78) | 401 MiB (399–405) |
| `radar-plain`, 0.19.8 | 3.70 s (3.68–3.77) | 0.10 s (0.09–0.88) | 0.07 s (0.07–0.10) | 431 MiB (430–446) |
| `radar-plain`, 0.20 | 4.10 s (3.47–4.15) | 0.09 s (0.08–0.10) | 0.08 s (0.07–0.63) | 466 MiB (456–467) |
| `line` (1M points), 0.19.8 | 24.33 s (23.86–24.82) | 23.96 s (23.77–24.68) | 28.70 s (28.46–29.27) | 376 MiB (365–379) |
| `line` (1M points), 0.20 | 23.72 s (22.66–23.88) | 23.08 s (23.01–24.19) | 29.81 s (29.28–30.91) | 368 MiB (366–369) |

The bar chart's first frame is bimodal in 0.20: the picker's and the bar's
pick kernels are issued on the compile queue right after the screen's
draw pipelines (#299, the same order as 0.19.8), and whether one more of
them is compiled before the frame's own draw pipeline is a race that the
slower 0.20 compiles now lose about as often as they win. First frame plus
first pick is the stable figure: 3.3 s (0.19.8) and 3.7 to 4.1 s (0.20).
The million-point line is limited by vertex work on SwiftShader (each frame
about 24 s on both versions), not by compiling. The GPU process's peak
grows by at most 35 MiB for a single chart.

Summary: no pipeline reaches the 30 s budget on SwiftShader, and later
frames take no longer than in 0.19.8. Total compile time and memory roughly double,
in proportion to the pipeline count, and are paid in full only by
`prewarm_all` or the capture. A page of existing charts compiles 30 to
50 % longer on lavapipe; the causes are in the next section. Export frames
after the first are faster than in 0.19.8.

### Where the existing charts' compile time went

Measured on bee6e081 by removing one suspect at a time from the WGSL
(scratch builds, never committed) and by a bisect over the first-parent
merges of integration/0.20 since 0.19.8, on lavapipe and Chromium with
SwiftShader, three runs each.

- Fill patterns (#790, #901): `fill_pattern_apply` returning its input
  leaves the 8-chart lavapipe page at 11.3 s (11.2 s with patterns) and
  the browser bar scene's four bar pipelines at 2.01 s (2.02 s).
- Lane header reads (#630): every header read replaced by a constant
  2 lanes: 11.1 s on the page, 2.07 s on the bar pipelines. Both together:
  10.9 s, at most 0.35 s of the 3.7 s the page lost.
- Stroke floors (#765) touch only histogram, box plot and range bar
  strokes; category bars carry none.
- The Web Mercator axis scale (#732, 3004b248) is the largest single step.
  A page of bars, candles and a radar chart takes 3.7 s in 0.19.8, 3.8 s
  just before #732 and 4.4 s with it (4.8 s at the freeze). Its
  placement (`merc_data_t`: Taylor series, `atanh`) is in the full shader
  set's `axis_scale.wgsl` and is inlined at every placement call site, so
  every pipeline of the full set compiles it whether or not an axis is
  Web Mercator. A renderer moves to the full set as soon as a chart is
  polar (the radar) or has a probability axis or an axis break. With
  `merc_data_t` returning 0 the 8-chart page's first page goes from
  12.0 s to 10.0 s (0.19.8: 7.6 s) and `radar-plain`'s first frame from
  1.61 s to 1.31 s (0.19.8: 1.14 s); `merc_inverse` alone costs nothing
  measurable. The basic set already stubs both, so a page without such a
  chart, the browser bar scene among them, does not pay it.
- The browser bar scene (basic set) compiles the same 12 pipelines as
  0.19.8; they take 3.25 s and 3.73 s in total. The 0.48 s is spread over
  about 18 additions to `category_bars.wgsl`, `value_label.wgsl` and
  `material.wgsl` since 0.19.8 (overlay slots #770, the order table #647,
  baseline and gap #826, translucent fills #823, numeric slots #900, error
  bars #902 and others); about half was already in by 94fd8b00. A further
  0.13 s before the bar module is created is CPU work (configuration,
  layout and text), not compiling.

## The Web Mercator placement in a set of its own

The Web Mercator placement (`merc_data_t`, `merc_inverse`, #732) moves from
`probability.wgsl` to `mercator.wgsl`, with a basic twin
`mercator_basic.wgsl`. The renderer's sets become three, in order
(`shader_assembly::AssemblySet`): basic, full (every full fragment but
`mercator.wgsl`, which it takes as its basic twin) and Mercator (all of
them). A chart with a Web Mercator axis moves the renderer to the Mercator
set, any other full feature to the full set. The public `ShaderSet` is
unchanged: `shader_set()` reports `Full` for both, and a host that asks for
`Full` gets the Mercator set. No binding, layout, entry point or pipeline is
added; each set has the same 156 pipelines under `prewarm_all`, and the
prewarm contract is regenerated (source keys only).

integration/0.20 at d18a7dd7 against the change, lavapipe, release build,
`MESA_SHADER_CACHE_DISABLE=true`, median of three (spread in brackets),
seconds and MiB:

| Measure | Before | After |
|---|---|---|
| 8-chart page (with radar), first page | 11.18 (11.17 to 12.61) | 9.17 (9.14 to 9.39) |
| 8-chart page, first picks | 12.63 (12.56 to 13.02) | 10.47 (10.31 to 10.48) |
| 8-chart page, peak at the end | 516 | 478 |
| `radar-plain` first frame | 1.462 (1.443 to 1.467) | 1.281 (1.277 to 1.283) |
| `radar-plain` first pick | 0.589 (0.583 to 0.596) | 0.523 (0.516 to 0.524) |
| The page plus a Web Mercator chart, first page | 11.23 (11.17 to 11.39) | 11.12 (11.07 to 11.18) |
| The page plus a Web Mercator chart, first picks | 12.61 (12.50 to 12.78) | 12.40 (12.29 to 12.74) |
| `prewarm_all`, basic set | 4.86, 592 | 4.85, 592 |
| `prewarm_all`, full set | 18.03, 1,166 | 15.47, 1,051 |
| `prewarm_all`, Mercator set | (the full set above) | 18.06, 1,164 |

The 8-chart page is points, bars with labels, candles, hexbin, box plots,
`radar-plain`, histogram bins and an xy line (`page_of_charts`, a scratch
measurement, not committed); 0.19.8 drew its first page in 7.6 s. A page
that has a Web Mercator chart from the start compiles the Mercator set
once, as before.

A Web Mercator chart added after the page has drawn moves a renderer on
the full set to the Mercator set. Every pipeline it drew is compiled again
by the next draw and pick that needs it: the added chart's first frame
0.59 s (before 0.009 s), the eight charts' next frames 10.66 s (0.085 s),
their next picks 12.32 s (0.008 s). The old pipelines are dropped at the
move, not held beside the new ones: the process peak ends at 526 to
529 MiB against 516 MiB before. A host that knows a map overlay is coming
avoids the second compile by asking for `ShaderSet::Full` first
(`require_shader_set`, `WindowOptions::with_shader_set`, the web page's
`shaders: "full"`), as with every full feature.

Chromium with SwiftShader (`value_label_timing`, median of three):

| Scene | First frame before | After | GPU process peak before | After |
|---|---|---|---|---|
| `radar-plain` | 4.06 s | 3.75 s | 455 MiB | 455 MiB |
| `bars-labels` (basic set) | 2.99 s | 2.83 s | 391 MiB | 404 MiB |

The bar scene compiles the basic set, which this change does not touch; its
first frame is the compile-order race described above (2.2 to 3.2 s on
both builds) and its first pick moves the other way (0.56 to 1.95 s
before, 0.82 to 1.89 s after).

## A width for each heat map gap (#922)

Each gap entry of a heat map's cell style keeps its own width in the grid
table word that held 0 (`GridColumn.len`, f32 bits), and
`field_cell_gap_half` (`field_entry.wgsl`) returns it where
`field_cell_list_has` returned whether the gap exists. Only the cell
style's own entries (`fs_field_cell_style`, `pick_field_cell_style`) reach
this code; `fs_main` and `pick_field_cell` are unchanged. No binding,
layout, struct field, entry point or pipeline changes; the prewarm contract
is regenerated (only source keys move).

WGSL bytes of the assembled modules that change (integration/0.20 at
9948730b → this change); the modules other than `field` change only by the
`FieldParams` comment in `common/field_grid.wgsl` (+68 bytes):

| Module | Basic set | Full set |
|---|---:|---:|
| `field` | 158,399 → 158,681 | 181,319 → 181,601 |
| `field_emit` (vector marks) | 150,635 → 150,703 | 173,555 → 173,623 |
| `contour_anchor` | 73,254 → 73,322 | 96,174 → 96,242 |
| `surface` | 107,838 → 107,906 | 130,758 → 130,826 |
| `tri_mesh` | 116,727 → 116,795 | 139,647 → 139,715 |
| `tri_surface` | 111,616 → 111,684 | 134,536 → 134,604 |

Timings were not taken for this change: the pipelines a plain heat map
compiles run the same code as before (#827's table above holds for them),
and the styled entries differ by one f32 read per found gap. The final
0.20 run's shader capture covers both.

## One gap search per side in a loop (WARP lib regression after #922)

After #922 the `windows-2025 / dx12 / lib` job lost its WARP device near the
end of the heat map series in
`resident_display::mutation::every_leaf_that_changes_the_resident_bodies_changes_the_key`
(two runs, on f46f2f69 and 2e046f25; it passed on bee6e081). On lavapipe the
test passes, and neither the renderer's GPU ledger (live bytes after each
leaf, peak 3.6 MB) nor the process's resident memory (190 MB to 567 MB over
the panel suite, mostly pipelines compiled once per renderer) differs between
16275224 and 2e046f25: no leaf keeps a buffer it should free. The only change
#922 made on that path is the heat map cell style code, so
`field_cell_edge_px` (`field_entry.wgsl`) now runs one `field_cell_gap_half`
call in a loop body over the four sides instead of four inlined searches,
the mitigation that fixed the WARP entry size failure in #222. The result is
the same (`heatmap_cell_style_render`, `heatmap_gap_widths_render` pass
unchanged); only the cell style's own entries (`fs_field_cell_style`,
`pick_field_cell_style`, and the gap test the cell style selection reaches)
run this code. No binding, layout, struct, entry point or pipeline changes;
the prewarm contract is regenerated (only source keys move).

WGSL bytes: `field_entry.wgsl` grows by 345 bytes (the comment included),
spliced only into `field`: 158,681 → 159,026 (basic set), 181,601 → 181,946
(full set). Timings were not taken: plain heat maps do not reach this code,
and the final 0.20 run's shader capture covers the styled entries. Only the
WARP job can confirm the device no longer drops.

## Fill patterns over translucent fills (#936)

`fill_pattern_apply` (`common/fill_pattern.wgsl`, 3,845 → 4,414 bytes)
takes the fill's alpha and returns the straight colour and the grown
alpha (the ink over the fill); its six callers pass the alpha through, and
`bar_emit.wgsl` marks a patterned bar's body as keeping its alpha. Every
module that splices the fragment (bar, bar_emit, bar_letter, radial, line,
line_genomic, line_emit, tree) grows by about 0.6 KB. No binding, bind
group layout, entry point or pipeline is added; the prewarm contract is
regenerated (source keys only).

Scenes `bars-flat`, `violins` and `track-linear` of
`crates/renderer/tests/value_label_measure.rs` with `FIGGY_MEASURE_MARKS=1`
(no pattern set: what plain charts pay). Before is integration/0.20 at
c6ad7811; after is this change. Measured on 2026-12-27: lavapipe (Mesa
25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release, a fresh process per run,
sides interleaved), 3 runs a side. Medians (min–max).

| Scene | First frame | Later frame | First pick | First SVG with marks |
|---|---:|---:|---:|---:|
| Bars, before | 0.486 s (0.484–0.488) | 0.015 s | 0.297 s (0.295–0.298) | 0.187 s |
| Bars, after | 0.488 s (0.484–0.506) | 0.015 s | 0.296 s (0.291–0.307) | 0.186 s (0.186–0.189) |
| Violins, before | 1.019 s (1.003–1.020) | 0.025 s (0.024–0.026) | 0.824 s (0.814–0.832) | 0.691 s (0.683–0.694) |
| Violins, after | 1.021 s (0.992–1.035) | 0.024 s (0.023–0.024) | 0.810 s (0.809–0.845) | 0.694 s (0.673–0.775) |
| Filled line, before | 0.452 s (0.445–0.454) | 0.023 s | 0.249 s (0.247–0.253) | — |
| Filled line, after | 0.452 s (0.452–0.454) | 0.025 s (0.022–0.026) | 0.247 s (0.229–0.250) | — |

Every difference is within the runs' spread; peak memory is unchanged
(violins 161 MiB, filled line 138–140 MiB after the first frame). Chromium
with SwiftShader and the Windows WARP adapter were not run for this change:
the final 0.20 run covers them.

**Resolved (the section above named the wrong cause).** On a Windows PC with
CI's pinned WARP (`d3d10warp.dll` 1.0.20, the nuget package
`ci/setup_windows.py` installs; Windows' own WARP 10.0.26100 draws every
case) the device loss reproduces in `heatmap_cell_style_render` alone, at
the first draw, not at pipeline creation. Bisecting the entry there: #827's
shader draws; any form of using a gap's width read from the grid table
after the `while` binary search that ends on the data loses the device
(read inside or after the loop, whole-struct or per-field load, `bitcast`
or `f32()`, clamped, rounded through an integer, index clamped in range);
the same search returning a uniform width draws. `field_cell_gap_half` is
now a branch-free lower bound with a fixed 32 steps (enough for every
`u32` count, so no count limit) followed by one read, and
`field_cell_edge_px` is #922's four calls again. On WARP 1.0.20 that draws
`heatmap_cell_style_render` (8) and `heatmap_gap_widths_render` (4), and
`shader_consistency` passes. The outline search keeps its `while` (WARP
draws it). Cost: each styled fragment runs 32 steps per searched side
instead of about log2 of the gap count; only `fs_field_cell_style` and
`pick_field_cell_style` run it, plain heat maps do not. Timings were not
taken; the final 0.20 shader capture covers the styled entries.

## Fill patterns over translucent fills (#936)

`fill_pattern_apply` (`common/fill_pattern.wgsl`, 3,845 → 4,414 bytes)
takes the fill's alpha and returns the straight colour and the grown
alpha (the ink over the fill); its six callers pass the alpha through, and
`bar_emit.wgsl` marks a patterned bar's body as keeping its alpha. Every
module that splices the fragment (bar, bar_emit, bar_letter, radial, line,
line_genomic, line_emit, tree) grows by about 0.6 KB. No binding, bind
group layout, entry point or pipeline is added; the prewarm contract is
regenerated (source keys only).

Scenes `bars-flat`, `violins` and `track-linear` of
`crates/renderer/tests/value_label_measure.rs` with `FIGGY_MEASURE_MARKS=1`
(no pattern set: what plain charts pay). Before is integration/0.20 at
c6ad7811; after is this change. Measured on 2026-12-27: lavapipe (Mesa
25.2.8, `MESA_SHADER_CACHE_DISABLE=true`, release, a fresh process per run,
sides interleaved), 3 runs a side. Medians (min–max).

| Scene | First frame | Later frame | First pick | First SVG with marks |
|---|---:|---:|---:|---:|
| Bars, before | 0.486 s (0.484–0.488) | 0.015 s | 0.297 s (0.295–0.298) | 0.187 s |
| Bars, after | 0.488 s (0.484–0.506) | 0.015 s | 0.296 s (0.291–0.307) | 0.186 s (0.186–0.189) |
| Violins, before | 1.019 s (1.003–1.020) | 0.025 s (0.024–0.026) | 0.824 s (0.814–0.832) | 0.691 s (0.683–0.694) |
| Violins, after | 1.021 s (0.992–1.035) | 0.024 s (0.023–0.024) | 0.810 s (0.809–0.845) | 0.694 s (0.673–0.775) |
| Filled line, before | 0.452 s (0.445–0.454) | 0.023 s | 0.249 s (0.247–0.253) | — |
| Filled line, after | 0.452 s (0.452–0.454) | 0.025 s (0.022–0.026) | 0.247 s (0.229–0.250) | — |

Every difference is within the runs' spread; peak memory is unchanged
(violins 161 MiB, filled line 138–140 MiB after the first frame). Chromium
with SwiftShader and the Windows WARP adapter were not run for this change:
the final 0.20 run covers them.

**Step count (follow-up to #941).** A fixed 32 steps cost the styled entries
time where gaps are set. Lavapipe, release, a 1920×1080 export of a
256×256 heat map with a 1 px border, median of six frames, two runs each
(ms; plain = no cell style, border only = no gap list, so no search):

| Shader | plain | border only | 2 gaps per axis | 255 gaps per axis |
|---|---:|---:|---:|---:|
| before #922 (one width) | 200 / 209 | 256 / 242 | 248 / 266 | 268 / 249 |
| #922 (`while`) | 210 / 189 | 232 / 230 | 251 / 252 | 261 / 263 |
| #941 (32 fixed steps) | 207 / 202 | 269 / 228 | 321 / 292 | 337 / 291 |
| this change (bit length of the count) | 219 / 206 | 286 / 232 | 263 / 240 | 272 / 250 |

The loop now runs `32 - countLeadingZeros(count)` steps, the bit length of
the uniform gap count; every step at least halves what is left, so that is
enough for any count (no count limit). The bound is uniform, not read from
the data. The spread between runs is about ±20 ms (export and readback
included); the 32-step version was the only one slower with gaps.

On an NVIDIA GeForce RTX 4070 Ti (Vulkan, driver 617.14), the same scene and
the same four shaders measure within each other's run-to-run spread (about
74–76 ms per export in every case with fewer gaps, 49–50 ms with 255 gaps per
axis); there the export's other work hides the shader. WARP 1.0.20 draws
`heatmap_cell_style_render` (8), `heatmap_gap_widths_render` (4) and passes
`shader_consistency` (11) with this change, with no device loss.

**WARP pin.** #922's `while` search draws on WARP 1.0.21, 1.0.22 and 1.0.23
(`heatmap_cell_style_render` 8 of 8 each, checked on the same PC, the loaded
driver string confirming each DLL) and loses the device only on 1.0.20, so
the loss was a WARP defect fixed in 1.0.21. `ci/setup_windows.py` now pins
1.0.22 (nupkg SHA-256 checked there). Not 1.0.23: it is the first
redistributable build, and its README says that with Developer Mode off it
refuses to load from the executable's directory, which is where the tests
copy it; 1.0.22 keeps 1.0.20's loading rules. The fixed-bound search stays: it is as
fast as the `while` on lavapipe and draws on every WARP version tried.

The pin went back to 1.0.20 before the first 0.20 beta: on 1.0.22 the
Windows `scenes` job drew no ink for a line under the `milkyway` theme on
log and broken axes (`theme_matrix`, run 52166629588), while 1.0.20 passes
every job with the fixed-bound search. Why 1.0.22 drops that line is still
to be found.

## Chromium SwiftShader check after the 0.20 fix batch (bee6e081 → f3d3b00c)

Every captured pipeline (`ci/shader_compile.cjs`, the descriptors exported by
`all_shader_compilation_times_and_entry_coverage` at each commit), headless
Chromium 159.0.8154.112 on SwiftShader, 4-core container, three runs a side.
The span covers the heat map gap widths and their WARP-safe search (#922,
#941, #944), the Web Mercator shader set step (#933) and the pattern fill
alpha (#936). Both sides create 1,029 pipelines with no error.

| Measure | bee6e081, median (runs) | f3d3b00c, median (runs) |
|---|---:|---:|
| All pipeline creations | 409.1 s (438.6, 409.1, 360.1) | 404.5 s (408.1, 355.2, 404.5) |
| All module creations | 2.08 s (2.52, 2.08, 1.84) | 1.95 s (2.02, 1.93, 1.95) |
| Slowest single pipeline | 9.30 s (10.14, 9.30, 8.14) | 8.38 s (8.38, 8.03, 8.38) |

Every difference lies inside the other side's range. Per entry, the largest
moves are the field cell style data pick (11.8 → 10.4 s) and the selected
labelled field data pipeline (7.7 → 8.2 s), each within its own run-to-run
spread. No pipeline approaches the 30 s budget.

## FXC on native DX12 (#974)

wgpu falls back to FXC on DX12 when it finds no DXC (neither its
`static-dxc` feature nor `dxcompiler.dll`). CI always gives it DXC
(`ci/setup_windows.py`), so its Windows jobs never ran FXC. On FXC, the line
clip and the stem baseline failed to compile: each wrote a vector component
through a run-time index (`v[i] = x`), which FXC cannot address (X3511
inside a loop, X3500 elsewhere). naga's IR shows seven more such stores, all
in constant two- or four-step loops that FXC unrolls instead (category bar,
wedge, range, polar range, box and bar error slots, the path arrow pick).
All nine now select the value into the whole vector, which stores the same
value. `no_assembly_stores_through_a_run_time_vector_index`
scans every assembly, and the compile coverage test scans every module it
captures, those built at run time included; both fail on the old code.

Measured with `all_shader_compilation_times_and_entry_coverage` (1,029
pipelines, both shader sets) on a GitHub `windows-2025` runner, inbox WARP,
`WGPU_DX12_COMPILER=fxc` or `dxc` (DXC 1.9.2602, `ci/setup_windows.py`), one
run a side (run 52293211550):

| Side | FXC | DXC |
|---|---|---|
| Before (b661d069) | fails at the line columnar pipeline: X3511, 19 errors | 346 s of pipeline creation |
| After | every pipeline compiles, 1,465 s | 352 s (472 changed pipelines 177.3 → 180.8 s, the 557 unchanged 169.1 → 171.6 s) |

On lavapipe in the cloud container, median of three: pipeline creation
103.0 → 104.3 s (changed pipelines 64.7 → 65.7 s, unchanged 38.2 → 38.5 s,
each inside a run-to-run spread of about 3 s), slowest pipeline 1.29 →
1.35 s, peak memory 2,150 MiB on both sides. Every Cartesian playground
scene exports byte-identical pixels before and after, at 1x and 2x, through
the basic and the full shaders (188 images). Chromium SwiftShader is left to
the final 0.20 run.

### Slow FXC compiles

With FXC, 249 of the 1,029 pipelines take over 1 s and 31 over 5 s on that
runner (times include WARP's own compile). The slowest, against DXC:

| Pipeline | Entries | FXC | DXC |
|---|---|---:|---:|
| GPU pick exact candidate | `pick_exact_candidates` | 270.5 s | 4.42 s |
| field cell style data pick | `pick_field_cell_style` | 23.8 s | 5.59 s |
| selected labelled field data | `vs_field_selection / fs_data_selection_labelled` | 13.2 s | 4.71 s |
| selected field data | `vs_field_selection / fs_data_selection` | 11.7 s | 4.27 s |
| field cell data pick | `pick_field_cell` | 8.3 s | 3.08 s |
| box plot columnar | `vs_box_plot / fs_box_plot` | 7.7 s | 1.51 s |
| vector marks box plots | `vector_emit_box_plots` | 7.5 s | 1.65 s |
| labelled field contour | `vs_main / fs_contour_labelled` | 7.0 s | 2.66 s |
| radial surfaces | `vs / fs` | 5.9 s | 1.00 s |
| series fit initial | `reduce_values` | 4.4 s | 0.79 s |

The 270 s exact pick is the test's every-path variant of the marker-and-line
module (`PickExactKey::ALL_PATHS`, test only); exact picks serve only
streamed screens (#381), and a real pick compiles the paths its series
draw. The issue's Wine times (radial `fs` 76.6 s, `reduce_values` 21.1 s)
are several times what FXC takes on Windows (5.9 s, 4.4 s). None of the slow
ones has one contained cause: timing `fxc.exe -Ges` on naga's HLSL of
`reduce_values` (5.0 to 5.4 s) with parts removed, the shared-memory
reduction costs about 1 s, the series state (pair arithmetic for values,
error bars and vector tips, inlined) about 3.5 s, and the field state
about 2 s; the field modules are large on DXC too (3 to 5.6 s). Shrinking
them means restructuring those shaders, which would also move the other
backends' compile times, so hosts on Windows are told to use DXC instead
(`USAGE.md`, "Windows (DX12) shader compiler").

## Four 1-sample passes on Apple GPUs (#978)

On an Apple GPU a flat 2D panel (no camera, stencil or lighting pass) of a
multisampled target is drawn as four 1-sample passes, one per sample
position of the 4x pattern, and averaged into the target, instead of one 4x
pass. Blending at 4x is what made huge line series slow on tile-based Apple
GPUs (M4, 1,000,000 zigzag segments, warm: 4x 401 ms, four passes 92 ms).
Every other GPU draws exactly as before: its WGSL, pipelines and contract
entries are unchanged.

- On Apple GPUs only, each fragment entry point that reads an interpolated
  `f32`/`vecN<f32>` varying is wrapped (`data_render/centre.rs`) so that the
  varying is moved from the shifted pass's pixel centre back to the sample
  position (`v - dpdxFine(v)·o.x - dpdyFine(v)·o.y`); the pass index rides in
  the viewport's depth range. The wrapper is a text transform applied to the
  assembled module when it is compiled (`gpu_compile::shader_module`, and
  `browser_compile::shader` on an Apple browser device); no fragment file
  changes.
- The passes' pipelines are a second `TargetPipelines` at sample count 1,
  created by the first frame that draws a four-pass panel and sharing the
  renderer's shader modules both ways (`ShaderModules::adopt`), so no module is
  compiled twice. The average is one small module and pipeline
  (`renderer/frame/four_pass.wgsl`, in the prewarm contract; created only on
  Apple GPUs).

Module sizes, unwrapped → wrapped (Apple only; others compile the left
column), largest first among the changed modules:

| Module | Before | Apple | Change |
|---|---:|---:|---:|
| bar | 359,678 B | 364,894 B | +1.5 % |
| field | 182,126 B | 185,889 B | +2.1 % |
| line | 140,305 B | 146,182 B | +4.2 % |
| scatter | 108,473 B | 113,582 B | +4.7 % |
| errorbar | 76,730 B | 78,778 B | +2.7 % |
| polygon | 77,730 B | 80,091 B | +3.0 % |
| map | 22,307 B | 26,549 B | +19.0 % |

Compute, pick and vector-emit modules have no fragment entry and are
unchanged.

The cost on lavapipe (`resident_display_tests::four_pass_compile_cost`, a
fresh renderer drawing the 8 scenes of the tolerance test at 1x: dashed,
thin and translucent lines, markers, fills, error bars and stems, histogram
bars, a heat map with a colorbar and a polar panel; median of 3 processes).
"4x" is the path every other GPU keeps; "four passes" is the forced Apple
path (`FIGGY_TEST_FOUR_PASS` device):

| | 4x | four passes |
|---|---:|---:|
| Shader modules created | 11 | 13 (+ the average, once per shader set) |
| WGSL compiled | 1,037,024 B | 1,067,223 B (+2.9 %) |
| Module compile time | 78.4 ms | 76.0 ms |
| Render pipelines created | 12 | 25 |
| Render pipeline compile time | 286.5 ms | 648.3 ms |
| First frames (8 scenes, summed) | 628 ms | 1,121 ms |
| Later frame after a data edit | 3.9 ms | 8.5 ms |
| First pick's ink draw | 9.2 ms | 15.7 ms |
| Peak process memory | 247.4 MB | 282.2 MB |

- The first-frame cost is the 1-sample pipelines (+13 pipelines,
  +362 ms on lavapipe). The 4x pipelines of the same families are still
  created on an Apple GPU, because the frame's prepare builds them before it
  decides which panels take four passes; leaving them out is a later step.
- Later frames and picks on lavapipe draw each series four times on a CPU
  rasterizer; on an Apple GPU the four passes are the fast path (M4 numbers
  above, from the #978 trial with the same correction).
- Chromium/SwiftShader was not measured: SwiftShader is not an Apple
  device, so a browser on it compiles exactly the WGSL and pipelines it
  compiled before. An Apple browser has not been measured yet.

## Charts drawn offscreen on browsers that refuse outer viewports (#987)

Safari 27 refuses a render pass whose viewport reaches past its attachment,
which the WebGPU specification allows and Chromium and native wgpu draw. On
such a browser (a one-time probe at the first device: a 1x1 pass with a
viewport one pixel to its left inside a validation error scope) every
prepared chart is drawn whole into a texture of its own size at prepare, and
the paint blits the part on the target. The blit is one new module
(`renderer/frame/offscreen.wgsl`, 1,500 B, in the prewarm contract) and one
pipeline at the target's format and sample count, created by the first
prepare that draws offscreen. Every other device creates neither: its
modules, pipelines and frames are unchanged. In Chromium the probe answers
"drawn", so nothing in this table runs there.

lavapipe, `resident_display_tests::offscreen_paint_cost`, the 8 scenes of
the four-pass tolerance test on a 4x target, each painted 40 px left of and
26 px above the target; median of 3 processes. "off" is the direct paint
every other device keeps, "on" the forced offscreen path
(`caps.offscreen_paint`).

| | off | on |
|---|---:|---:|
| Shader modules | 11 (1,037,024 B) | 12 (1,038,524 B) |
| Render pipelines | 12, 349.7 ms | 13, 360.2 ms |
| First frames, 8 scenes | 760.8 ms | 767.4 ms |
| Later frame (data edit) | 4.6 ms | 5.4 ms |
| First pick draw | 10.8 ms | 9.6 ms |
| Peak RSS | 247,772 kB | 250,616 kB |

Spread over the three runs: first frames off 735.0 to 782.7 ms and on 743.1
to 775.5 ms, so the first-frame difference is within noise. The later frame
gains the offscreen pass and the blit (+0.8 ms here). Memory gains the
offscreen textures: a chart-sized one-sample texture per prepared frame,
plus the multisampled draw target, of which at most 4 sizes are kept.
Chromium with SwiftShader was not measured, because it never takes this
path. The browser test `offscreen_paint_browser` checks the probe's answer
and that both paths encode without a validation error.

## Antialiased charts in 1-sample hosts (#986)

`Renderer::try_new`, `try_new_async` and the headless constructors describe
a 1-sample host pass. Their chart pipelines now draw at the device's
preferred count (4, 2 or 1, as `for_window` uses), into the offscreen
texture of #987, and one blit at the host's count pastes the chart into the
host's pass. No new module: the blit is #987's `offscreen.wgsl`. Radial and
map frames, the blit and a configured streaming runtime keep the host's
count. Windows (`for_window`) and browsers are unchanged.

lavapipe, `resident_display_tests::four_pass_compile_cost`, the 8 scenes of
the four-pass tolerance test; median of 3 processes, interleaved. "1-sample
before" is a 1-sample host on 04240137 (no antialiasing), "1-sample after"
this change, "4x host" the shared 4x path for comparison. Version A, the
rejected design that kept a second pipeline set at 4x, measured 23
pipelines, 769 ms and 1,274 ms first frames on the same scenes.

| | 1-sample before | 1-sample after | 4x host |
|---|---:|---:|---:|
| Shader modules | 11 (1,037,024 B) | 12 (1,038,524 B) | 11 (1,037,024 B) |
| Render pipelines | 12, 374.7 ms | 13, 388.9 ms | 12, 378.8 ms |
| First frames, 8 scenes | 786.6 ms | 812.0 ms | 814.6 ms |
| Later frame (data edit) | 4.2 ms | 5.2 ms | 4.7 ms |
| First pick draw | 9.7 ms | 9.9 ms | 10.4 ms |
| Peak RSS | 241,948 kB | 253,484 kB | 249,968 kB |

Spread: first frames before 776.6 to 806.8 ms, after 810.4 to 812.7 ms, 4x
host 804.7 to 842.0 ms; pipelines after 385.0 to 389.2 ms. The first frames
cost what a 4x host's cost (+3.2% over the aliased 1-sample draw). The later
frame gains the offscreen pass and the blit. Peak RSS gains the 4x textures
(lavapipe keeps them in process memory).

GPU memory, `resident_display_tests::host_chart_memory`, 800x500 charts of
12 lines, by the renderer's ledger:

| | per chart kept | shared |
|---|---:|---:|
| 1-sample before | panel 4.8 MB | none |
| 1-sample after | panel with its 4x twin 6.4 MB, offscreen texture 1.6 MB | 4x draw target 6.4 MB per chart size (at most 4 sizes) |
| 4x host | panel with its 4x twin 6.4 MB | none (the host's own 4x target, 6.4 MB, is the host's) |

One chart: 19.2 MB after against 4.8 MB before (+14.4 MB). Ten charts of
one size: 134.4 MB against 48.0 MB (+86.4 MB, 8.0 MB a chart plus one shared
6.4 MB draw target).

Repaint of an unchanged chart, prepared and painted every frame as
egui_figure does (`one_sample_host_repaint_cost`, 800x500, 12 lines, 200
frames, median): 13.2 ms on a 1-sample host against 11.1 ms on a 4x host,
as each prepare draws the chart again into the offscreen texture (its
cached panel included) before the blit.

Chromium with SwiftShader was not measured: the web build uses
`for_window`, whose counts this change leaves alone.

## The 0.20 shader set after the first beta (62ba82ee → 21b93ba2)

The full-run check after 0.20.0-beta.1 compared the beta merge (62ba82ee)
with integration/0.20 at 21b93ba2, on 2026-12-29. The span covers split
stroke drawing and four 1-sample passes on Apple GPUs (#978), split PNG
export, the offscreen paint for browsers that refuse outer viewports (#987),
antialiased charts in 1-sample hosts (#986), DXIL packs (#975), FXC fixes
(#974) and the per-feature WGSL split (#620). Each side was built in its own
worktree and target directory as a release build in the same 4-core cloud
container; each figure is the median of three runs with the runs in
brackets. Compare only within this table: the container is not the one of
earlier sections.

The capture is the lib test `all_shader_compilation_times_and_entry_coverage`
with `FIGGY_SHADER_COMPILE_REPORT` on lavapipe (mesa 25.2.8); `ci/shader_compile.cjs`
then creates every captured pipeline in headless Chromium 159.0.8154.112 on
SwiftShader. "Apple set" is the same capture at 21b93ba2 with
`FIGGY_TEST_FOUR_PASS=on`, so every module is the pixel-centre wrapped one an
Apple GPU or Safari compiles. (In that mode the test reports `ink_mask.wgsl`
as uncompiled, because four-pass devices draw ink masks through the four
passes; the capture itself is complete.)

| | beta (62ba82ee) | 21b93ba2 | 21b93ba2, Apple set |
|---|---:|---:|---:|
| WGSL sources / bytes | 121 / 11.60 MB | 123 / 11.61 MB | 123 / 11.81 MB |
| Pipelines created | 1,029 | 1,033 | 1,033 |
| lavapipe, capture wall time | 86.4 s (84.3, 87.1, 86.4) | 81.0 s (76.7, 81.0, 87.2) | 84.4 s (95.8, 82.4, 84.4) |
| lavapipe, peak RSS | 2,143 MiB (2,143, 2,140, 2,144) | 2,146 MiB (2,146, 2,146, 2,146) | 2,175 MiB (2,175, 2,175, 2,168) |
| SwiftShader, every pipeline, sum | 585.5 s (585.5, 532.4, 586.0) | 534.1 s (534.1, 582.4, 518.7) | 506.4 s (506.4, 499.3, 558.1) |
| SwiftShader, wall time | 605 s (606, 551, 605) | 552 s (552, 602, 537) | 525 s (525, 516, 577) |
| SwiftShader, GPU process peak | 1,490 MiB (1,485, 1,490, 1,490) | 1,490 MiB (1,490, 1,490, 1,490) | 1,508 MiB (1,508, 1,508, 1,511) |
| SwiftShader, slowest pipeline | 10.45 s (10.45, 10.49, 10.24) | 11.92 s (10.43, 11.92, 12.14) | 10.35 s (10.35, 9.64, 10.58) |
| SwiftShader, pipelines over 30 s / errors | 0 / 0 | 0 / 0 | 0 / 0 |

The two new pipelines are `figgy four pass average pipeline` and `figgy
offscreen chart pipeline`. The slowest pipeline on every side is `figgy
field cell style data pick pipeline` (#827); its 21b93ba2 range overlaps
the beta's, and no other pipeline moved outside its spread. The pixel-centre
wrapper adds 0.2 MB of WGSL and about 20 MiB of compile memory; it is not
slower to compile on SwiftShader.

Existing charts, one per process, through the export path
(`value_label_measure.rs`, `MESA_SHADER_CACHE_DISABLE=true`), on lavapipe, in
seconds, beta → 21b93ba2:

| Scene | First frame | Later frame | First pick | Peak at the end |
|---|---:|---:|---:|---:|
| `bars-labels` | 1.194 → 1.150 | 0.025 → 0.022 | 1.090 → 0.954 | 187 → 188 MiB |
| `box-plots` | 1.011 → 0.970 | 0.031 → 0.030 | 0.635 → 0.602 | 192 → 193 MiB |
| `candles` | 0.743 → 0.851 | 0.035 → 0.028 | 0.446 → 0.398 | 169 → 171 MiB |
| `hexbin` | 0.785 → 0.694 | 0.030 → 0.035 | 1.067 → 0.965 | 211 → 212 MiB |
| `histogram-bins` | 0.506 → 0.476 | 0.022 → 0.022 | 0.320 → 0.320 | 159 → 160 MiB |
| `points-linear` | 0.453 → 0.339 | 0.023 → 0.026 | 0.330 → 0.396 | 188 → 198 MiB |
| `radar-plain` | 1.841 → 1.493 | 0.020 → 0.021 | 0.617 → 0.664 | 199 → 200 MiB |
| `xy-linear` | 0.897 → 0.806 | 0.062 → 0.051 | 0.477 → 0.401 | 223 → 237 MiB |

The export path draws at one sample, so these scenes do not exercise the
four passes. The `xy-linear` and `points-linear` peaks grow by 14 and 10 MiB
at the end of the run. Every first frame and first pick of 21b93ba2 lies
inside the beta's range of three runs (the widest: `candles` first frame,
beta 0.739–1.102 s, 21b93ba2 0.851 s).

## The monotonic column stroke (#999)

A solid monotonic line in a precise chart is drawn one quad per envelope
column (`monotonic_stroke_entry.wgsl`, in the monotonic highlight module)
instead of one quad per segment, so overlapping pieces are blended once.
A monotonic chart no longer compiles the line module for its stroke; the
monotonic highlight module grows by the stroke entry and the shared clip
(`common/solid_clip.wgsl`, moved out of `line_columnar.wgsl`).

| Module | Before | After | Change |
|---|---:|---:|---:|
| monotonic_highlight | 41,210 B | 63,077 B | +53.1 % |
| monotonic_highlight (Apple) | 43,160 B | 65,370 B | +51.5 % |
| line | 140,305 B | 140,591 B | +0.2 % |
| tree | 131,895 B | 132,181 B | +0.2 % |

The cost on lavapipe (`resident_display_tests::monotonic_stroke_cost`:
a fresh renderer, one 800 x 500 chart of 1,000,000 samples, the first
frame and 24 pan and zoom frames, each a full call, prepare and paint to
the GPU's completion; median of 3 processes). "4x" is a 4x host, "four"
the forced Apple path, "one" a 1-sample host:

| | 4x 1.5 px | 4x 3 px | four 1.5 px | four 3 px | one 1.5 px |
|---|---:|---:|---:|---:|---:|
| WGSL compiled | 125,179 → 48,049 B | same | 134,857 → 53,185 B | same | 126,679 → 49,549 B |
| Render pipelines | 2 → 2 | 2 → 2 | 5 → 5 | 5 → 5 | 3 → 3 |
| Pipeline compile | 42.9 → 43.6 ms | 32.5 → 40.8 ms | 84.0 → 83.6 ms | 91.7 → 81.3 ms | 49.3 → 129.3 ms |
| First frame | 127.7 → 207.4 ms | 112.8 → 214.3 ms | 186.7 → 303.7 ms | 190.7 → 370.8 ms | 119.7 → 179.0 ms |
| Pan/zoom frame, median | 27.3 → 37.6 ms | 29.5 → 48.9 ms | 42.0 → 63.8 ms | 47.1 → 88.8 ms | 30.2 → 36.4 ms |
| Pan/zoom frame, largest | 38.2 → 83.7 ms | 38.3 → 109.6 ms | 54.3 → 155.9 ms | 54.2 → 234.0 ms | 38.7 → 85.5 ms |
| Peak process memory | 165.6 → 226.8 MB | 165.6 → 226.7 MB | 172.5 → 235.9 MB | 172.4 → 233.6 MB | 180.1 → 240.2 MB |

- Frames are slower on lavapipe: each fragment evaluates every piece
  within reach (about 21 for a 1.5 px stroke on one-pixel columns), and a
  CPU rasterizer pays that in full. With the piece loop emptied the frames
  return to the base's time. A GPU run (RTX, Apple) is pending; the PR
  holds the commands.
- The memory is lavapipe making the whole column pool resident once it is
  bound as storage: the increase follows the pool's size (a 128 MiB pool
  adds 128 MB), and the monotonic highlight and the data picks bind the
  pool the same way. A GPU allocates nothing more.
- Chromium (Tint) compiles the module plain and wrapped for Apple; the
  derivative stays in uniform control flow.

### Repeated points (#999, follow-up)

The stroke no longer makes a piece of two equal points, and keeps a clipped
piece's equal ends equal after the division to pixels. On RTX 4070 Ti and
Apple M4 the same coordinate divided at two places landed an ulp apart, so
a repeated point became a tiny piece with a random direction and its
square cap turned (wide strokes up to 3 px past their edge, small dots on
thin ones). Lavapipe, 4x host, 1.5 px, median of 3 processes:

| | Before | After |
|---|---:|---:|
| WGSL compiled | 47,951 B | 48,909 B |
| Render pipelines | 2 (37.7 ms) | 2 (42.8 ms) |
| First frame | 226.6 ms | 228.0 ms |
| Pan/zoom frame, median | 39.9 ms | 40.0 ms |
| Pan/zoom frame, largest | 90.3 ms | 94.6 ms |
| Peak process memory | 224.4 MB | 225.2 MB |

Within the spread of the runs (pipelines 33.4 to 50.4 ms, largest frame
85.0 to 106.5 ms over all six). The basic preparation group now also
creates the stroke's pipeline, so a host that prepares or records that
group covers a monotonic chart's first frame as before this PR.

## Dimmed selection and draw order (#1040)

`DataSelectionsConfig::rows_look` (`RowsLook::Dim`) fades a series' bodies
through the transform's new `fade` and redraws its highlighted rows lit on
top; `SeriesConfig::draw_order` draws markers in a host-given row set's
order and picks them in that order. Every body fragment wraps its colour in
`faded()` (`common/transform.wgsl`), the category, histogram, heat map,
mesh and violin entries carry the lit-row branch, and the data picks read
the order lane (`FLAG_ROW_ORDER`).

Sizes (lavapipe, `all_shader_compilation_times_and_entry_coverage`):

| | Before (92383845) | After | Change |
|---|---:|---:|---:|
| Modules | 123 | 123 | 0 |
| Pipelines | 1,037 | 1,093 | +56 |
| WGSL, all modules | 6,779,654 B | 6,851,552 B | +1.1 % |
| scatter highlight | 84,088 B | 88,309 B | +5.0 % |
| pick gate | 49,639 B | 51,388 B | +3.5 % |
| field columnar | 159,720 B | 162,573 B | +1.8 % |
| bar (category, violin, box) | 342,801 B | 345,500 B | +0.8 % |
| field emit (vector marks) | 151,217 B | 151,732 B | +0.3 % |

Also pick nearest +3.3 %, scatter genomic highlight +2.4 %, tile matrix
+2.2 % and pick exact marker +1.5 %; every other changed module grows
about 0.5 to 2 % (the transform's fade).
The 56 new pipelines are the draw-order marker entries (plain, mapped,
genomic, genomic mapped, ternary, ternary mapped; 4 each) and the lit
highlighted-row entries (those six plus 3D and 3D mapped; 4 each). They are
created lazily, the first time a chart uses a draw order or a dimmed
highlight, so a chart that uses neither compiles none of them.

First round (release, lavapipe, `MESA_SHADER_CACHE_DISABLE=true`,
`value_label_measure` scenes, before and after interleaved; median, with
the range; 3 runs, points and violins 8):

| Scene | First frame | Later frame | First pick | Peak memory after the first frame |
|---|---:|---:|---:|---:|
| points-linear | 0.325 → 0.343 s (0.314–0.482 → 0.322–0.474) | 0.020 → 0.021 s | 0.344 → 0.333 s | 131 → 132 MiB |
| bars-flat | 0.683 → 0.737 s (0.680–0.721 → 0.679–0.750) | 0.018 → 0.019 s | 0.385 → 0.396 s | 147 → 147 MiB |
| violins | 1.510 → 1.693 s (1.463–2.180 → 1.543–2.303) | 0.029 → 0.030 s | 1.135 → 1.135 s | 169 → 169 MiB |
| heatmap-cells | 0.787 → 0.800 s (0.778–0.800 → 0.797–0.823) | 0.029 → 0.028 s | 1.869 → 1.812 s | 161 → 165 MiB |

- That first round ran two builds in turn and showed the first frame about
  +6 % (points), +8 % (bars), +12 % (violins) and +2 % (heat maps). To
  see whether charts that use neither feature could keep the old cost by a
  module assembled without the new code, a second round (after merging
  integration/0.20 at 2d1433d1, on a restarted host) ran three test
  executables in turn, 16 runs each: the base, this PR, and this PR with
  the new shader code switched off (`faded()` returning its colour,
  `selection_rows_on()` false, `SELECTION_LIT` zero, which is what such a
  module would compile):

  | Scene | Base | This PR | New code off |
  |---|---:|---:|---:|
  | points-linear, first frame | 0.450 s (0.419–0.653) | 0.449 s (0.418–0.532) | 0.446 s (0.422–0.582) |
  | bars-flat, first frame | 1.010 s (0.987–1.490) | 1.038 s (0.977–1.151) | 1.037 s (0.971–1.356) |
  | violins, first frame | 2.234 s (2.092–3.053) | 2.310 s (2.164–2.682) | 2.306 s (2.097–2.656) |
  | points-linear, first pick | 0.540 s | 0.521 s | 0.544 s |
  | bars-flat, first pick | 0.566 s | 0.573 s | 0.567 s |
  | violins, first pick | 1.645 s | 1.645 s | 1.648 s |

  With more runs the difference shrinks to 0 % (points), +2.8 % (bars) and
  +3.4 % (violins), inside every range. Switching the new code off does
  not move the first frame (bars 1.037 against 1.038 s, violins 2.306
  against 2.310 s), so a module without it would not bring the base's time
  back, and none is built. Later frames and memory stay within the spread.
- Vector export (`FIGGY_MEASURE_MARKS=1`) stays within the spread: points
  first SVG 0.356 → 0.355 s, bars 0.262 → 0.282 s, violins 1.012 → 1.038 s,
  heat map 0.222 → 0.217 s; the files are byte-identical in size.
- SwiftShader and WARP are left to the final 0.20 run.

## Lit bar bodies written as vector marks (Matte, Ceramic, Enamel)

`bar_emit.wgsl` gains `bar_emit_lit`: a flat body's fill in Matte, Ceramic or
Enamel is written as `material_light` of the base times
`material_texture_mean` (Flat returns the fill unchanged). The bar emit
module grows by 1,379 bytes (Basic 264,495 → 265,874, Full 275,587 →
276,966, Mercator 281,372 → 282,751); no other module changes. No binding,
bind group layout, entry point or pipeline is added; the prewarm contract is
regenerated (source keys only).

Scenes `box-plots` and `bars-flat` of
`crates/renderer/tests/value_label_measure.rs` with `FIGGY_MEASURE_MARKS=1`.
Before is integration/0.20 at 92383845; after is this change. Measured on
2026-12-31: lavapipe (Mesa 25.2.8, `MESA_SHADER_CACHE_DISABLE=true`,
release, a fresh process per run, sides interleaved), 3 runs a side.
Medians (min–max).

| Scene | First frame | Later frame | First pick | First SVG with marks | Peak after first frame |
|---|---:|---:|---:|---:|---:|
| Boxes, before | 0.762 s (0.753–0.836) | 0.023 s (0.022–0.023) | 0.505 s (0.485–0.514) | 0.501 s (0.494–0.517) | 151 MiB |
| Boxes, after | 0.835 s (0.777–0.851) | 0.023 s (0.022–0.024) | 0.471 s (0.456–0.472) | 0.446 s (0.434–0.511) | 151 MiB |
| Bars, before | 0.619 s (0.554–0.635) | 0.018 s (0.018–0.019) | 0.382 s (0.344–0.390) | 0.234 s (0.210–0.234) | 143 MiB |
| Bars, after | 0.558 s (0.535–0.606) | 0.018 s (0.017–0.018) | 0.381 s (0.375–0.386) | 0.239 s (0.230–0.246) | 143 MiB |

The first frame and the first pick do not compile the emit module; their
differences, and the first SVG's, lie within the runs' spread (the sides'
ranges overlap). Chromium with SwiftShader was not run for this change: the
final 0.20 run covers it.

## Lines drawn as one shape (#1028)

A precise line that is translucent, or dense (segments at least a quarter
of the plot's width and height in logical pixels), draws its pieces'
coverage into one channel of an `Rgba16Float` target with blend max and
blends its colour once (`fs_coverage_r` .. `_a`, `fs_coverage_composite_ms`,
`fs_coverage_composite_one` in the line module). Four such lines share a
coverage pass, one channel each. The pipelines are added on demand, by
the first frame that draws such a line: the composite and as many coverage
strokes as a panel draws such lines (one for one line, all four from four
on), per target sample count, and the ternary strokes likewise for a
ternary chart. A chart without such a line creates none of them. The
tables below were measured before the grouping; the grouping's own
numbers follow them.

| Module | Before | After | Change |
|---|---:|---:|---:|
| line | 125,465 B | 128,010 B | +2.0 % |
| line (Apple, wrapped) | 135,143 B | 138,299 B | +2.3 % |

The cost on lavapipe (`resident_display_tests::dense_line_cost`: a fresh
renderer, one 800 x 500 chart, the first frame and 24 pan and zoom frames,
each an x range edit, prepare and paint to the GPU's completion; median of
3 processes). "4x" is a 4x host, "four" the forced Apple path, "one" a
1-sample host (drawn offscreen at 4x, #986). Each line is 1.5 px:

| Case | Render pipelines (compile) | First frame | Pan/zoom median | Pan/zoom largest | Peak memory |
|---|---:|---:|---:|---:|---:|
| 4x, 100 points (sparse, unchanged path) | 2 → 2 (30.6 → 41.2 ms) | 167.3 → 187.5 ms | 24.9 → 25.3 ms | 107.9 → 107.8 ms | 145.3 → 149.3 MB |
| 4x, 300 points (just dense) | 2 → 4 (29.0 → 62.1 ms) | 74.4 → 122.4 ms | 22.2 → 25.8 ms | 141.1 → 147.0 ms | 147.4 → 158.1 MB |
| 4x, 1,000,000 points, opaque | 2 → 4 (28.8 → 64.6 ms) | 1,510.2 → 1,038.7 ms | 467.2 → 454.5 ms | 1,821.3 → 1,554.7 ms | 448.5 → 453.3 MB |
| 4x, 1,000,000 points, 50 % | 2 → 4 (30.1 → 61.4 ms) | 1,478.7 → 1,045.1 ms | 471.1 → 448.1 ms | 1,783.0 → 1,518.6 ms | 445.8 → 453.4 MB |
| 4x, 20 lines of 1,000 points, 50 % | 2 → 4 (29.4 → 60.9 ms) | 99.9 → 191.0 ms | 33.6 → 79.0 ms | 136.6 → 172.0 ms | 166.9 → 169.4 MB |
| four, 1,000,000 points, opaque | 5 → 9 (73.0 → 154.2 ms) | 2,435.4 → 2,561.3 ms | 1,329.6 → 1,334.2 ms | 2,325.6 → 2,365.7 ms | 207.8 → 220.8 MB |
| four, 1,000,000 points, 50 % | 5 → 9 (82.3 → 151.7 ms) | 2,571.5 → 2,581.4 ms | 1,442.9 → 1,346.5 ms | 2,422.3 → 2,410.9 ms | 215.4 → 225.5 MB |
| one, 1,000,000 points, opaque | 3 → 5 (1,852.3 → 967.1 ms) | 1,919.4 → 1,021.5 ms | 555.8 → 455.7 ms | 2,383.6 → 1,603.5 ms | 446.6 → 454.3 MB |
| one, 1,000,000 points, 50 % | 3 → 5 (1,733.7 → 989.9 ms) | 1,895.1 → 1,040.4 ms | 527.7 → 443.0 ms | 2,387.9 → 1,607.5 ms | 446.9 → 453.6 MB |

- A dense line costs about what it did: the coverage pass writes one
  channel with blend max where the stroke blended four, and the composite
  is one triangle. The lower "before" first frames and largest frames of
  the 1,000,000-point rows were measured in a separate worktree build and
  vary from process to process (1,430 to 1,791 ms for the same row); read
  them as "not slower", not as a speed-up.
- Each line drawn as one shape ends the panel's pass and starts it again,
  so a 4x target is stored and loaded once per such line: 20 translucent
  lines in one panel take 79 ms per frame against 34 ms on lavapipe. The
  cost follows the number of such lines in a panel, not their points.
- The memory is the coverage target, one per panel composite while it is
  drawn (2 bytes a sample: 3.2 MB for 800 x 500 at 4x, 0.8 MB per moved
  pass), released once the commands are submitted, and the new pipelines.

### Four lines per coverage pass

On real GPUs the cost of many translucent lines in a panel came from the
pass breaks (Apple M4, 20 lines of 1,000 points: 5.9 → 16.3 ms; RTX 4070
Ti 6.3 → 7.9 ms). The coverage target now has four channels and four shape
lines share one coverage pass, so a panel's pass breaks once per four such
lines instead of once per line. Each line still has its own composite in
its place among the draws, and the image is byte for byte the one a pass
per line draws (screen, export at 1x and 2x, the four 1-sample passes and
a split stroke pass, compared on lavapipe against the previous head).

| Module | Before | After | Change |
|---|---:|---:|---:|
| line (basic) | 127,493 B | 128,721 B | +1.0 % |
| line (Apple, wrapped, basic) | 135,566 B | 138,643 B | +2.3 % |

Lavapipe, the same measure (4x host, 50 % lines of 1,000 points, median of
3 processes), the previous head against this one:

| Lines | Render pipelines (compile) | First frame | Pan/zoom median | Pan/zoom largest | Peak memory |
|---:|---:|---:|---:|---:|---:|
| 1 | 4 → 7 (44.1 → 108.9 ms) | 107.0 → 188.0 ms | 17.7 → 21.2 ms | 39.9 → 44.1 ms | 156.4 → 199.2 MB |
| 5 | 4 → 7 (45.0 → 114.0 ms) | 126.8 → 203.2 ms | 35.5 → 36.2 ms | 56.5 → 56.0 ms | 158.2 → 203.1 MB |
| 10 | 4 → 7 (45.9 → 108.0 ms) | 147.4 → 213.9 ms | 49.4 → 52.7 ms | 67.7 → 69.2 ms | 162.0 → 202.9 MB |
| 20 | 4 → 7 (43.6 → 110.8 ms) | 184.9 → 254.5 ms | 83.8 → 80.3 ms | 105.2 → 112.0 ms | 167.9 → 206.1 MB |

- Lavapipe does not gain: a CPU rasteriser stores and loads a pass for
  little, and its time goes to shading each composite over the plot
  (about 2.3 ms a line at 800 x 500, 4x). The grouping is aimed at tiled
  GPUs (Apple), where a pass break writes and reads back the whole 4x
  target. On real GPUs (pan/zoom median, 50 % lines of 1,000 points,
  before #1028 / one pass per line / four lines per pass): Apple M4,
  1 line 8.8 / 8.9 / 9.8 ms, 5 lines 8.7 / 12.3 / 11.1, 10 lines
  8.8 / 15.4 / 13.1, 20 lines 9.2 / 21.3 / 15.6, one opaque 1M line
  20.0 / 20.4 / 20.1; RTX 4070 Ti, 20 lines 4.9 / 6.0 / 5.4 ms, 1 line
  4.4 / 4.5 / 4.3. The grouping roughly halves the added cost of many
  translucent lines on the M4; it does not remove it.
- The three extra coverage strokes cost lavapipe about 65 ms of compile in
  the first frame and about 40 MB of peak process memory (measured; most
  likely lavapipe's compiled code for three more pipelines over the line
  module, since the one-line row grows as much as the twenty-line row).
  They are created once per renderer, and only for the channels a panel
  fills: after the measurement above, a chart with one such line creates
  only the first channel's stroke (two lines two strokes, four or more all
  four; `want_line_coverage`, test
  `coverage_strokes_are_created_for_the_channels_a_panel_fills`).
- The coverage target is 8 bytes a sample: 12.8 MB for 800 x 500 at 4x
  (3.2 MB per moved pass), one per coverage pass while it is drawn,
  released once the commands are submitted.
- Not built: scissoring each composite to its line's bounding box. The
  lines measured here span the plot, so it would save nothing there, and
  an exact pixel bound needs its own path for log, polar, broken and
  ternary axes, caps and offsets (rule 7).
- Not measured here: Chromium with SwiftShader, and real GPUs (RTX, Apple
  M4). The coordinator's rule for feature PRs leaves SwiftShader to the
  0.20 run; a real-GPU run waits for the maintainer's go-ahead.
## Map features coloured and sized by a value (#1041)

A map layer style may colour its fills, lines and points and size its
points by a pool column (`map_values.wgsl`, SHADER_COMMON.md §5.42). That
code lives only in a second pair of modules, `MAP_VALUES_SHADER` and
`MAP_LABEL_VALUES_SHADER`; the plain map and map label modules splice
`map_values_off.wgsl` (fixed colour and radius) instead. A chart creates
the value pipelines with its first frame whose styles map a value, over
the plain set's bind group layout; a map without value mappings never
compiles them.

A first version put the value code in the one map module (and then behind
an override constant). Every map paid for it: lavapipe compiled the map
pipelines in 198 ms instead of 124 ms, and 146 ms with the override off.
The second module removes that cost.

Lavapipe (`/opt/lavapipe`), `MESA_SHADER_CACHE_DISABLE=true`, the map
pipelines of `all_shader_compilation_times_and_entry_coverage`, median of
three processes, before and after run alternately:

| WGSL source (fragments concatenated) | Before | After |
|---|---:|---:|
| Map module | 22,306 B | 24,092 B plain, 34,469 B value |
| Map label module | 15,226 B | 16,872 B plain, 27,249 B value |

| Compile, ms | Before | After, plain | Value variant (first use) |
|---|---:|---:|---:|
| map module | 10.0 | 9.2 | 4.6 |
| fill | 3.9 | 4.6 | 10.3 |
| line | 7.7 | 9.5 | 15.5 |
| line joined | 9.4 | 9.4 | 18.1 |
| point | 3.8 | 5.7 | 12.1 |
| line highlight | 8.7 | 11.0 | 14.5 |
| point highlight | 4.7 | 7.5 | 15.9 |
| fill pick | 3.9 | 3.8 | 5.1 |
| line pick | 11.6 | 9.1 | 11.9 |
| point pick | 5.8 | 6.7 | 11.8 |
| label module | 2.7 | 2.6 | 3.4 |
| label render | 6.9 | 0.4 | 0.3 |
| label pick | 7.1 | 0.3 | 0.4 |
| label placement module | 3.2 | 3.2 | 3.0 |
| label gather | 9.5 | 8.4 | 6.7 |
| label sort | 1.8 | 2.2 | 1.9 |
| label place | 6.9 | 6.2 | 5.0 |
| **Total** | **104.8 (97.0–121.5)** | **97.8 (90.6–107.0)** | **146.6 (120.1–160.6)** |

Render pipeline count: 9 map and 3 label render pipelines per target as
before; a chart that maps a value adds the same 12 once (the label set is
created again with its placement passes, about 15 ms of the value column).
The label render rows differ between the two binaries on every run; the
plain label module itself is unchanged apart from the two stub functions.

`cargo run --release -p figgy-geo --example map_bench`, Natural Earth
10 m countries (11,370 tiles), 1920 x 1080, lavapipe, three runs each.
`FIGGY_MAP_BENCH_VALUES=1` adds a hidden colour bar and, per layer, an f32
column that colours fills, lines and points and sizes the points:

| | First frame | Frame median | Frame p99 | Prepare median | First pick | Pick median | Peak RSS |
|---|---:|---:|---:|---:|---:|---:|---:|
| Before | 0.255–0.424 s | 11.29–11.56 ms | 20.2–25.0 ms | 0.061 ms | 90.2–98.1 ms | 0.43–0.60 ms | 167–171 MiB |
| After, plain | 0.257–0.460 s | 11.04–12.49 ms | 19.9–24.6 ms | 0.073 ms | 88.6–91.9 ms | 0.43–0.62 ms | 171–172 MiB |
| After, values | 0.511–0.533 s | 13.98–15.46 ms | 31.4–37.1 ms | 0.081–0.085 ms | 87.1–90.5 ms | 0.43–0.58 ms | 211–214 MiB |

- A plain map is where it was: the first frame's spread (one run near
  0.45 s in both) is the process's first device. Prepare grows by about
  12 µs for the value record and colour uploads.
- A map with value mappings pays its pipelines once (the first frame) and
  one header and one or two value reads per mapped vertex; lavapipe draws
  its frames about 3 ms slower. The memory is lavapipe making the bound
  column pool resident, as for the other pool-bound draws; a GPU
  allocates nothing more. Chromium with SwiftShader is left to the final
  0.20 run, as agreed for feature PRs.

## Dimmed highlights in their own entries (#1040, follow-up)

The full 0.20 measurement (06a33dd0 against aed858b2, Chromium with
SwiftShader) found PR 1046 made every heat map selection compile the
body's cell style: `data_selection_color` reached `field_body_color` for
the dimmed cells, so the "selected field" pipelines took 8 to 9 s longer
each (+39.6 s in all), and the histogram highlight entries reached the
body's `bar_vertex` (+5.9 s for "highlighted rows (mapped) histogram
bin"). The dimmed cells and bins now draw through their own entries,
`fs_data_selection_lit` (`PrecisePipeline::FieldSelectionLit`) and
`vs_bar_highlight_lit*` (`HighlightPipeline::BarLit`, `BarLitMapped`),
created only for a chart with the dimmed look; the outline entries are
again what they were before PR 1046. The exact pick pass no longer reads
a draw order: it serves streamed screens only, which refuse one, so its
scan loop is again the one before PR 1046.

Native SwiftShader (Subzero, Playwright's Chromium build), release, the
time of the export that first draws the selection after one export
without it (so it compiles the selection pipelines alone), median of 3
processes, before and after in turn. Before is integration/0.20 at
c26ca997:

| Chart | Before | After |
|---|---:|---:|
| Heat map, highlighted cells, outlined | 5.856 s (5.711–5.921) | 1.066 s (1.022–1.090) |
| Heat map, highlighted cells, dimmed | 5.578 s (5.470–5.739) | 4.486 s (4.449–4.638) |
| Histogram, highlighted bins, outlined | 0.306 s (0.287–0.314) | 0.196 s (0.193–0.199) |
| Histogram, highlighted bins, dimmed | 0.302 s (0.295–0.307) | 0.162 s (0.159–0.165) |
| Mapped histogram, outlined | 0.325 s (0.325–0.353) | 0.219 s (0.208–0.223) |
| Mapped histogram, dimmed | 0.343 s (0.322–0.343) | 0.193 s (0.181–0.194) |

A dimmed heat map still compiles the body's cell style once, in its lit
pipeline (about 3.4 s here), and the outline pipelines beside it. Three
render pipeline kinds are new (`FieldSelectionLit`, `BarLit`,
`BarLitMapped`), each created only when a dimmed chart draws it. Compiling every pipeline at once on
native SwiftShader needs more than the container's 14 GB, so the whole
table is left to the final 0.20 run.

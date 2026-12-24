# Build and rendering verification

## When CI runs

The full three-OS matrix runs only for **public, non-draft pull requests into
`master`** when opened, updated, reopened or marked ready for review, or when
started by hand (`workflow_dispatch`). A pull request into another branch, such
as an integration branch, does not start it; the work it collects runs on the
final pull request into `master`. Branch pushes without a PR, master/merge
pushes and tag pushes do not start it. A push to an open PR triggers
one PR run; a newer run cancels the older run for that PR. Draft PRs wait until
they are ready. Failed jobs can be rerun from that PR's Actions run. A master
commit has no run of its own: its results are in the last run of the pull
request that merged it.

A pull request that changes only standalone Markdown skips the package checks.
`ci/change_scope.py` compares the PR's merge commit with its base. If every
changed path is a `.md` file outside `crates/`, for example the root README,
CHANGELOG or this guide, the matrix and repository jobs still start and pass but
skip every step after the scope check. Markdown under `crates/` always runs the checks: it is
packaged, its links are checked, and the guides `include_str!` pulls into the
crate docs compile as doctests. Any other file in the change, an image
included, runs the full matrix too. CodeQL is unaffected.

CI sets `RUSTFLAGS` and `RUSTDOCFLAGS` to `-D warnings` in every job, so a
compiler or rustdoc warning in the libraries, examples, tests or extracted registry
packages fails the job. Test-only input adapters and inspection helpers compile
only with `cfg(test)`; the normal native and WASM libraries do not carry those
fixtures.

Prepare changes on a public candidate branch and open a PR into `master` to
request CI. All three backend jobs run on every such PR, including experimental
Metal. The separate Metal precision probe is manual-only.

GitHub's standard hosted runner compute is free for public repositories; artifact
storage has its own limits.

The public GitHub Actions workflow uses **standard hosted runners**:

| Runner | Requested backend | Rendering device |
| --- | --- | --- |
| `ubuntu-24.04` | Vulkan | Mesa lavapipe when no render device is present |
| `windows-2025` | DX12 | Microsoft WARP software adapter |
| `macos-15` (ARM64) | Metal | The runner's exposed Metal adapter, normally virtualized |

No larger, dedicated GPU or self-hosted runner is required. These jobs cover
backend behavior; they do not certify physical Intel/AMD/NVIDIA/Apple GPU drivers.
The actual adapter and backend are printed in each run. A missing adapter, rejected
device or failed render **fails the job**; there is no successful CPU-only fallback
for the Metal job and no skipped GPU initialization.

macOS / Metal support is currently **experimental, not stable**. Its full matrix
job remains required; see the PR run that tested the revision and the
[fix history](STATUS.md).
The separate, opt-in
[Metal precision experiment](metal-precision-probe/README.md) compares default WGSL
with fast and precise precompiled Metal shaders without patching wgpu. Success in
that narrowly scoped probe is not a passing renderer/package matrix.

Windows CI selects `WGPU_DX12_COMPILER=dxc` and installs pinned DXC DLLs beside
the extracted test executables. This variable takes a compiler name, not a DLL path.
wgpu's default validation flags stay enabled, and Windows uses the same GPU
completion deadlines and pixel tolerances as the other backends.
[Shader compilation](shader-compilation.md#windows-dx12-workgroup-initialization)
covers the shader changes that avoid WARP's slow first-use workgroup initialization.

## Security analysis

The separate `CodeQL` workflow runs only for public, non-draft pull requests,
using the same opened/updated/reopened/ready-for-review events as the package
matrix, into any branch. It has no push, scheduled or manual trigger. It
analyzes Rust, Python, JavaScript/TypeScript and GitHub Actions with the `security-extended` query suite
on standard Ubuntu runners. CodeQL actions, like every action in the other
workflows, are pinned to exact commit IDs.

The Rust analysis uses CodeQL's supported `none` build mode. This source analysis
does not run GPU tests, prove coverage of every feature/target configuration, or
analyze WGSL shaders. The native/WASM builds and renderer pixel regressions remain
in the package matrix. The other CodeQL languages also use analysis without a
project build. No application build script is explicitly run by this workflow.

Rust CodeQL can report incomplete procedural-macro expansion and internal type
inference diagnostics even when analysis/upload succeeds and the Rust compiler
checks pass. Inspect the SARIF diagnostics and extraction counts in the job log;
zero PR findings do not establish complete Rust coverage. Such
diagnostics are retained, and the compiler and GPU regressions remain independent
required checks.

The workflow uses `pull_request`, not `pull_request_target`, with read-only source
access and `security-events: write` for results. It requires no repository secret
and does not change source or merge a suggested fix. GitHub's PR code-scanning
results distinguish successful analysis from vulnerability findings; a green
analyzer job alone is not a claim that no alerts exist. Review the PR's findings
and the repository's configured severity thresholds. SARIF reports are retained
for seven days as `codeql-<language>` artifacts so results can also be inspected
without repository security-administration access.

There is no scan of every default-branch push or periodic rescan of unchanged
code under this PR-only policy. CodeQL reports a workflow warning recommending a
push trigger for default-branch alerts; this is expected with the chosen policy.
Use the PR findings view, rather than interpreting an empty default-branch alert
list as a clean scan. Dependabot alerts remain a separate source of
known dependency vulnerability reports. Report suspected vulnerabilities through
[the security policy](../SECURITY.md).

## What runs on every OS

Before compilation, `ci/verify.py static` runs the package-document regression
tests and checks package-local links using offline
`cargo package --list --exclude-lockfile`. Excluding generated lockfile work
avoids dependency resolution, including on runners with an empty Cargo cache;
normal release packaging still includes and validates `Cargo.lock`.
The tracked `.githooks/pre-push` runs the same checker against each outgoing
commit's archived source, so a repaired working tree cannot hide a broken branch
being pushed. See [hook installation](../CONTRIBUTING.md#build-and-test).
The extracted-archive audit reuses the same link rules after packaging.
`static` then checks that the lockfiles of the standalone crates
(`tools/playground`, `tools/loom-poller`, `examples/egui`) still resolve, with
`cargo metadata --locked` on each manifest: these crates are outside the root
workspace, so a root dependency bump does not refresh their `Cargo.lock`.

1. Native workspace checks with default and all optional features, including examples.
   The model and renderer libraries (and their unit tests) also build without
   the default `helpers` feature, native and WASM. The renderer library also
   builds with each bundled font feature alone (`font-sans`, `font-math`,
   `font-handwritten`) and with none, and the CPU-only `no_bundled_fonts`
   test checks that text without a face fails with `FiggyError::NoFont` and
   works once a font is registered. The optional `font-dashboard` feature
   (off by default) is checked alone, beside `bundled-fonts`, in the unit
   tests and through the web crate. A clippy gate fails on panic
   paths, dropped errors and lock types in product code (`PANIC_GATE_LINTS` in
   `verify.py`).
2. Compilation for `wasm32-unknown-unknown`, including every browser test target
   (`cargo check --workspace --target wasm32-unknown-unknown --test '*_browser'`), and strict Rust API documentation links on
   native and WASM targets. The WASM check catches links to native-only methods.
   The separate `browser` job runs them ([Browser tests](#browser-tests)).
3. Creation and Cargo verification of both `.crate` archives, without registry upload.
   Archive contents must include source resources, font/license notices, guides,
   examples and test fixtures. Gallery assets and unsupported integrations are
   excluded; relative guide links must resolve inside the extracted package.
   `package-audit.json` records exact sizes, SHA-256 values and file inventories.
4. Extraction outside the checkout, followed by model/renderer unit tests, integration
   tests and doctests with `serde` enabled, and the `dashboard_font` tests once
   more with `font-dashboard` on. This includes native GPU pixel, SSOT edit,
   cache reuse, streaming, picking and memory regressions, plus radial, categorical,
   boxplot, radar series, polar, vector-field, area/step-line, overlay-layer, subplot and
   annotation-layer rendering tests. Radial interaction regressions select and drag
   renderer-measured titles, axes, labels and legends, verify changed pixels and
   unchanged data geometry, and check serialization, scale and cache reuse. The
   normal suite also requests an unsupported device limit to test the device-error
   path.
5. Three subprocess checks with no enabled adapters: each must run its intended test
   and fail on adapter initialization. Linux additionally exercises an unavailable
   Vulkan driver.

Pixel checks compare rendered contents and edited/cached output with a fresh render
on the same backend. They are not an assertion that all drivers produce byte-identical
images. Existing opt-in stress/probe tests remain `#[ignore]` and are reported by Rust.
Tests run sequentially so GPU memory measurements do not overlap. These are headless
native renderer tests; WASM compilation is not a browser execution test.

The docs.rs metadata enables `serde`. Renderer API pages are built for native
Linux and WASM; the model needs only the native default target. These builds do not initialize a graphics adapter. docs.rs builds its
pages from each published crate version after publication, not from master.
Local rustdoc builds do not check what docs.rs hosts.

Each backend's checks run as several jobs at once (`--shard` and `--layout`;
`LAYOUTS` in `verify.py`). Every runner has these seven:

| Shard | Runs |
| --- | --- |
| `static` | `verify.py static` |
| `lib` | the library's `renderer::streaming_request_tests` |
| `lib-rest` | every other library test: the same name filter, skipped |
| `main` | the integration test binaries no other shard owns, the doctests, the GPU numeric and missing-adapter checks and the Dashboard Sans runs |
| `scenes` | `theme_matrix` and `shader_set_scenes` |
| `picks` | `pick_draw_agreement` |
| `decorations` | `decoration_oracle` and `vector_export` |

A runner splits further only where a job was long on it (#584), so the layouts
differ:

| Layout (`runner.os`) | Jobs | Extra shards |
| --- | --- | --- |
| `Linux` (lavapipe) | 7 | none: no job reached 26 minutes |
| `macOS` (Metal) | 8 | `picks-rest`: `pick_draw_agreement` took 57 minutes |
| `Windows` (WARP) | 11 | `picks-rest`, `main-rest`, `vector-export`, `shader-scenes` |

- `picks-rest`: `picks` runs five tests of `pick_draw_agreement` (`PICK_TESTS`,
  about half of its time) and `picks-rest` every other test, by skipping the
  same names.
- `main-rest`: `main` keeps half of its binaries and `main-rest` runs the
  other half. A binary goes to one of them by the first byte of the SHA-256 of
  its name (`main_shard`), so a new test file gets a shard without any list,
  and adding one moves no other binary. The unowned binaries took 47 minutes
  on WARP.
- `vector-export` runs `vector_export` (29 minutes on WARP) and leaves
  `decorations` with `decoration_oracle` (39 minutes).
- `shader-scenes` runs `shader_set_scenes` (9 minutes on WARP) and leaves
  `scenes` with `theme_matrix` (31 minutes).

The macOS shards run in a job of their own, `packages_macos`, with the same
environment and steps (YAML anchors) and `max-parallel: 2`, longest shard
first: the hosted macOS arm64 pool is small, and when every shard of two or
three overlapping runs was requested at once GitHub cancelled the jobs it could
not place ("not acquired by Runner of type hosted even after multiple
attempts", 2026-12-23). Every shard still runs; the job names are unchanged.

The `main` job keeps the name without a suffix (`ubuntu-24.04 / vulkan`,
`windows-2025 / dx12`, `macos-15 / metal`), which the branch ruleset requires.
A filtered pair (`lib` and `lib-rest`, `picks` and `picks-rest`) passes the same
strings to libtest, one as filters and one as `--skip`, so the two run each test
once and a new or renamed test runs in the `-rest` shard. The workflow's matrix
lists every shard and excludes the ones a runner does not have; `--layout`
(the workflow passes `runner.os`; the default is the local platform) tells
`verify.py` which set a shard belongs to, and a shard the layout lacks is an
error.

`ci/test_shards.py`, which the `static` stage runs, checks each layout against
the checkout's own targets: the layout's shards together run the library and
every integration test binary, each runs whole in one shard or in one filtered
pair, the checks of the whole run are in one shard, and each runner's part of
the workflow's matrix is its layout. A shard binary missing from the packages
fails the job, so a renamed suite cannot drop out, and so does a shard left
without a binary, which Cargo would read as every target.
`--shard all` (the default) runs everything in one job. Test builds optimize dependencies at `opt-level = 3` and the workspace crates
at `opt-level = 1` (`[profile.test]` in the root manifest, and the same profile in
the extracted workspace); debug assertions and overflow checks stay on. The jobs
extract the packages to a fixed `FIGGY_PACKAGE_DIR` beside the checkout and cache
the dependencies' build outputs there and in `target/` with `Swatinem/rust-cache`,
keyed by the lockfile and toolchain. A backend's shards restore one cache, and
only its `main` shard saves it, so the shards do not overwrite each other's.

Logs and generated diagnostic PNGs are uploaded as
`verification-<runner>-<backend>-<shard>` artifacts, including on failure, and
retained for seven days. The logs identify which
checks actually completed. The configured matrix alone is not evidence of a pass;
consult the Actions run of the PR that tested the commit and the
[recorded backend results](STATUS.md).
The GPU numeric tests run first, right after the adapter record: the CPU/GPU
placement agreement at every magnitude, the f64 residual pick, the projection
oracles and the shader consistency suite (`NUMERIC_TESTS` in `verify.py`). A red
one fails the job at once, so a precision regression shows within minutes instead
of after the hour of remaining tests; every listed test must produce its result
line, so a renamed test cannot drop out of the set. The extracted tests run with
the renderer's `test-internals` feature named explicitly, because `cargo package` strips
the path dev-dependency that enables it in the workspace. After that step, independent
test binaries, doctests and missing-adapter checks continue after a test failure,
while the final job still fails. This prevents one failing suite from hiding the
rest of the backend results.
Test output is streamed immediately, so a cancellation or timeout does not hide
panic details until the end of a large test binary.

## Repository checks

The package jobs test what is published: the extracted model and renderer
archives. A separate `repository` job, on Ubuntu with Vulkan (lavapipe when the
runner has no render device), tests the checkout itself under the same triggers
and scope check. It runs as three jobs at once (`verify.py repository --shard`,
`REPOSITORY_SHARDS`): `repository / ubuntu-24.04 / vulkan` (the `main` shard),
`... / lib` and `... / heavy`. Step 1 below is split between them; `main` alone
runs the other steps:

0. `cargo deny check` ([`deny.toml`](../deny.toml), through
   `EmbarkStudios/cargo-deny-action` pinned to a commit) on every change, not
   only within the scope check: a RustSec advisory, a license outside the
   allowed list, a wildcard version or an unknown source fails it.
1. `cargo test --locked --workspace --features figgy-renderer/serde,figgy-geo/geoparquet --no-fail-fast
   -- --test-threads=1`: every workspace member, including the browser wrapper
   `crates/web` (package `figgy`, `publish = false`, so the package jobs never
   build it), with the renderer's workspace-only test helpers. `lib` runs it
   with `--lib` and again with `--doc` (the unit tests of all three members
   and every doctest); `heavy` with `--test` for the five binaries the package
   shards own (`HEAVY`: `pick_draw_agreement`, `decoration_oracle`, `vector_export`,
   `theme_matrix`, `shader_set_scenes`); `main` with `--test` for every other
   test binary, and it builds the examples with `cargo build --profile test
   --examples`, as the unsharded command does. Every command keeps
   `--workspace` and the same features, so Cargo resolves the features the
   unsharded command resolves; `python3 ci/verify.py repository` (shard `all`)
   is that unsharded command. `ci/test_shards.py` checks that the three shards
   cover the libraries, the doctests, the examples and every test binary of
   the checkout once each. The three restore one build cache, which `main`
   saves.
2. `cargo run --locked -- --selftest` in `tools/playground`, which is not a
   workspace member: it commits every layer edit through the registry and
   exports each step as a PNG, failing on a rejected config.
3. `cargo check --locked --examples` in `examples/egui`, the standalone crate
   of the egui examples.
4. `cargo test --locked --release` in `tools/loom-poller`, which model-checks
   the native poll thread's protocol under loom.

The selftest PNGs are uploaded as the `playground-selftest` artifact, including
on failure, and kept for seven days, so a rendering change can be reviewed by
comparing them with a previous run.

## Semver check

The `semver / ubuntu-24.04` job runs `python3 ci/verify.py semver` under the
same triggers and scope check (#584): `cargo semver-checks` for `figgy-model`
and `figgy-renderer`, each against its latest version on crates.io. The
baseline is the published crate from the registry, not a git revision. The tool
reads the release type from the two versions and applies its default rules: a
breaking change to the public API fails when the version is unchanged or
patch-bumped, and passes under a 0.x minor bump (`0.19.x` to `0.20.0`). It
checks the API's shape (removed or renamed items, changed signatures and the
like), not behaviour, and it does not flag additions.

The tool's version is pinned: `SEMVER_CHECKS_VERSION` in `verify.py` and in the
workflow, which `ci/test_shards.py` keeps equal, and the stage refuses another
installed version. CI builds it with `cargo install --locked` and caches it
with the job's build cache, so a later run skips the build. Locally:

```sh
cargo install --locked cargo-semver-checks --version 0.52.0
python3 ci/verify.py semver
```

## Browser tests

The `browser` job runs every `*_browser` WASM test target of the workspace in
Chromium on Ubuntu, under the same triggers as the other jobs. Its scope check,
`ci/change_scope.py --browser`, runs the tests only when the change touches
what they build or run: anything under `crates/`, `Cargo.toml`, `Cargo.lock`,
`rust-toolchain.toml`, `clippy.toml`, `ci/wasm_browser_test.cjs`,
`ci/change_scope.py` or `.github/workflows/ci.yml`. Otherwise the job starts and
passes but skips every step after the scope check.

The job installs `wasm-bindgen-cli` at the `wasm-bindgen` version in
`Cargo.lock`, and Playwright with its Chromium. It builds the targets with
`cargo test --locked --target wasm32-unknown-unknown --no-run
--message-format=json` and runs `xvfb-run -a node ci/wasm_browser_test.cjs`,
which serves each binary with `wasm-bindgen-test-runner` and fails unless every
test passes and none is ignored. The runner has no GPU, so WebGPU runs on
SwiftShader. Headless Chromium has a SwiftShader adapter there but cannot
create a WebGPU canvas, so the browser runs headed on an X virtual display
(`BROWSER_HEADLESS=0`) with:

```sh
export BROWSER_ARGS='--use-webgpu-adapter=swiftshader --enable-features=Vulkan --use-vulkan=swiftshader --disable-gpu-watchdog'
export WASM_BROWSER_TEST_TIMEOUT=900
```

SwiftShader runs on the CPU. Chromium's GPU watchdog ends a GPU process that
is busy for 60 seconds, which the full shader set's prewarm and a draw of a
million-point line exceed there; the GPU process then restarts and the page's
WebGPU calls fail with "A valid external Instance reference no longer exists".
`--disable-gpu-watchdog` keeps the GPU process alive. `WASM_BROWSER_TEST_TIMEOUT`
is the seconds a test binary may take (default 180; the page waits a minute
longer): `device_release_browser` takes about six minutes on SwiftShader.

Two shards run at once: `slow` runs the two slowest targets,
`shader_prewarm_full_browser` and `device_release_browser`, and `main` runs
every other target. Each uploads its results,
with the browser version and each target's test output, as the
`browser-<shard>` artifact (`wasm-browser.json`), including on failure.

To run them locally the same way (Playwright as under
[Shader compilation regressions](#shader-compilation-regressions)):

```sh
cargo install --locked wasm-bindgen-cli --version 0.2.129  # Cargo.lock's version
cargo test --locked --workspace --target wasm32-unknown-unknown --test '*_browser' \
  --no-run --message-format=json > /tmp/figgy-wasm-build.jsonl
export BROWSER_HEADLESS=0 WASM_BROWSER_TEST_TIMEOUT=900
export BROWSER_ARGS='--use-webgpu-adapter=swiftshader --enable-features=Vulkan --use-vulkan=swiftshader --disable-gpu-watchdog'
xvfb-run -a node ci/wasm_browser_test.cjs /tmp/figgy-wasm-build.jsonl
```

The runner stops at the first failing target. On a machine with a GPU, leave
`BROWSER_ARGS`, `BROWSER_HEADLESS` and `WASM_BROWSER_TEST_TIMEOUT` unset to use
the browser's own adapter.

## Shader compilation regressions

The renderer unit suite measures the real shader and pipeline constructors with
`Instant`. It covers every shipped WGSL module and entry point, Cartesian pipelines
at sample counts 1 and 4, streaming/replay, picking/fit, and the radial, categorical
and boxplot renderers. A missing source or entry fails coverage. Repeating
`prewarm_all` must create no shaders or pipelines; a single-pipeline builder must
load only its own shader. No timing instrumentation is included in native release
builds.

The package job's `main` shard saves `shader-compilation-native.json` in the
`verification-<runner>-<backend>-main` artifact.
Each individual module or pipeline must finish within 30,000 ms by default.
`FIGGY_SHADER_COMPILE_MAX_MS` can set a positive per-operation budget. This is a
regression ceiling, not a performance guarantee across hardware or a timeout that
can interrupt a blocked driver. The job's overall timeout still applies. Measurements
include validation and backend compilation. The tests load no saved figgy
pipeline cache, but driver caches may already be warm.

To capture a standalone run (POSIX shell):

```sh
mkdir -p target/ci-results
FIGGY_SHADER_COMPILE_REPORT="$PWD/target/ci-results/shader-compilation-native.json" \
  cargo test --locked -p figgy-renderer --lib \
  all_shader_compilation_times_and_entry_coverage -- --nocapture --test-threads=1
```

`shader_pipeline_contract.json` contains generated descriptor metadata, without
WGSL source. WASM async prewarm uses the actual explicit layouts, vertex attributes
and blend state from this file. The unit test compares it with live Rust constructor
descriptors. After changing a shader or descriptor, regenerate it once with
`FIGGY_UPDATE_SHADER_CONTRACT=1` on the command above, then rerun **without** that
flag. Never set the regeneration flag in CI.

Browser shader-compilation measurements are a separate, opt-in check; the
three-OS matrix does not claim to execute a browser. Install Playwright in a temporary tools directory and
place its `node_modules` on `NODE_PATH`, or use an existing Playwright installation.
For example:

```sh
npm install --prefix /tmp/figgy-browser-tools --no-save --package-lock=false playwright@1.62.1
export NODE_PATH=/tmp/figgy-browser-tools/node_modules
# Supply an installed WebGPU-capable Chromium, or install Playwright's browser.
export BROWSER_EXECUTABLE_PATH=/path/to/chromium
node ci/shader_compile.cjs \
  target/ci-results/shader-compilation-native.json \
  target/ci-results/shader-compilation-browser.json
```

This script compiles every captured descriptor, then repeats each creation to
measure cache reuse. Shader errors, device loss, missing measurements, budget
overruns and operation timeouts fail the check. Partial measurements survive a
failure. `FIGGY_SHADER_COMPILE_TIMEOUT_MS` defaults to 90,000 ms. Driver selection
is left to the browser/environment; SwiftShader is not forced on hardware machines.

For actual renderer initialization and PNG pixels, build and run the WASM test:

```sh
cargo test --locked -p figgy-renderer --target wasm32-unknown-unknown \
  --test shader_prewarm_browser --no-run --message-format=json > /tmp/figgy-wasm-build.jsonl
# The runner must match Cargo.lock's wasm-bindgen version.
export WASM_BINDGEN_TEST_RUNNER=/path/to/wasm-bindgen-test-runner
node ci/wasm_browser_test.cjs /tmp/figgy-wasm-build.jsonl
```

On a machine without a GPU, headless Chromium has a SwiftShader WebGPU adapter but
cannot create a WebGPU canvas swap chain with its default flags: chart creation then
fails with "A valid external Instance reference no longer exists". Pass the Vulkan
SwiftShader flags through `BROWSER_ARGS`:

```sh
export BROWSER_ARGS='--enable-features=Vulkan --use-angle=vulkan --enable-unsafe-swiftshader --ignore-gpu-blocklist'
```

The canvas then needs a Vulkan driver for ANGLE (Mesa's lavapipe, from the
`mesa-vulkan-drivers` package listed under [Run locally](#run-locally)). With
lavapipe installed, Chromium blocklists that CPU driver and reports no WebGPU
adapter unless `--ignore-gpu-blocklist` is passed; WebGPU still runs on
SwiftShader. `ci/shader_compile.cjs` reads the same `BROWSER_ARGS`.

The test runs real window initialization and full prewarm, checks that a second
prewarm creates nothing, renders automatic contour labels, and decodes the exported
PNG to check its pixels. Change `--test` to run another renderer browser test the
same way, for example `radial_interaction_browser` or `radial_area_browser`. The `figgy`
wrapper's `startup_progress_browser` (`-p figgy`) checks initialization event
compatibility. See [optimization measurements and limitations](shader-compilation.md).

The `<figgy-chart>` element test needs no browser: it loads
`crates/web/figgy-chart.js` against a mock kernel in Node. The module is
loaded through `node:vm`, which needs a flag:

```sh
node --experimental-vm-modules --test crates/web/tests/figgy-chart.test.mjs
```

## Run locally

Requires Rust 1.99.0 with the `rustfmt` and `clippy` components and the
`wasm32-unknown-unknown` target (all pinned in `rust-toolchain.toml`), and Python
3.12 or newer. On Linux, CI also installs the Ubuntu packages `pkg-config
libx11-dev libxkbcommon-dev libwayland-dev libegl1-mesa-dev mesa-vulkan-drivers
libvulkan1`. On a machine
without a render device, set `VK_DRIVER_FILES` (and `VK_ICD_FILENAMES` for older
Vulkan loaders) to Mesa's `lvp_icd*.json` to test on lavapipe. `ci/verify.py` does
not set `RUSTFLAGS` or `RUSTDOCFLAGS`; export both as `-D warnings` to fail on
warnings as CI does. `static` runs `cargo fmt --all --check` before any build.
From the checkout root:

```sh
python3 ci/verify.py static
python3 ci/verify.py packages
```

The repository job's checks run from the checkout root, `tools/playground`,
`examples/egui` and `tools/loom-poller` as listed in
[Repository checks](#repository-checks).

On Windows, use `python` if `python3` is unavailable. Select a supported native backend
with `WGPU_BACKEND=vulkan`, `dx12` or `metal`. Without that variable, wgpu chooses from
available backends. A working adapter and device are required; no window is needed.
Production adapter selection is not changed by this test configuration.

Each extraction gets its own build directory so cached binaries cannot retain paths
to a deleted extraction; with `FIGGY_PACKAGE_DIR` set, the path is fixed, the sources
are replaced and its `target/` is kept, so a cached build stays valid. The extracted workspace patches the renderer's `figgy-model`
dependency (`[patch.crates-io]`) to the extracted model package, so the tests never
use the crates.io copy; external dependency versions remain locked. `cargo package`
refuses uncommitted changes, so commit first or, to review local edits only, run
`python3 ci/verify.py packages --allow-dirty`. Results go to `target/ci-results/`.

Windows CI installs pinned DXC and WARP builds from Microsoft, verifies their SHA-256
checksums, and copies WARP beside the extracted test executables. Local Windows users
can use their installed driver instead; the setup script is specific to GitHub runners.

## 한국어 안내

CI는 공개 저장소에서 `master`로 향하는 초안이 아닌 PR을 열거나 갱신하거나 다시 열 때, 그리고 초안 PR을
검토 준비 상태로 바꿀 때만 실행한다(수동 실행도 가능). 통합 브랜치로 향하는 PR에서는 실행하지 않는다.
브랜치, master, 태그 push로는 시작하지 않는다. CodeQL은 대상 브랜치와 상관없이 초안이 아닌 PR에서 실행한다.
로컬에서는 저장소 루트에서 `python3 ci/verify.py static`과 `python3 ci/verify.py packages`를
실행한다. CI는 백엔드마다 검사를 일곱 작업(`static`, `lib`, `lib-rest`, `main`, `scenes`, `picks`,
`decorations`)으로 나눠 동시에 돌리고, 작업이 길었던 러너에서만 더 나눈다. macOS는 `picks-rest`를,
Windows는 `picks-rest`, `main-rest`, `vector-export`, `shader-scenes`를 추가로 실행한다. macOS 작업은
호스티드 macOS arm64 러너가 부족해 한꺼번에 요청하면 배정되지 못하고 취소되므로, 같은 단계를 쓰는
`packages_macos` 작업에서 긴 것부터 두 개씩(`max-parallel: 2`) 실행한다. 테스트 빌드는
의존성을 최적화하며 의존성 빌드 결과를 캐시한다. `ci/test_shards.py`는 러너마다 이 작업들이 모든 테스트를
한 번씩 빠짐없이 실행하는지 확인한다.

패키지 작업은 배포되는 압축본만 검사한다. 별도의 `repository` 작업은 Ubuntu와
Vulkan(렌더 장치가 없으면 lavapipe)에서 체크아웃 자체를 검사한다. 이 작업도 세 작업(`main`, `lib`,
`heavy`)으로 나뉘어 동시에 실행된다. `semver` 작업은 `cargo semver-checks`로 `figgy-model`과
`figgy-renderer`의 공개 API를 crates.io의 최신 배포 버전과 비교해, 패치 버전에서 호환성이 깨지면 실패한다. 브라우저 래퍼 `crates/web`(패키지
`figgy`)을 포함한 워크스페이스 전체 테스트를 실행하고, 워크스페이스에 속하지 않는 `tools/playground`의
selftest, `examples/egui`의 egui 예제 빌드 검사, `tools/loom-poller`의 loom 검사를 실행한다.
`static` 단계는 이 독립 크레이트들의 `Cargo.lock`이 `--locked`로 여전히 해석되는지도 확인한다.
렌더러 라이브러리가 내장 글꼴 기능(`font-sans`, `font-math`, `font-handwritten`)을 하나씩만 켜거나
모두 끈 상태로도 빌드되는지 확인하고, CPU에서만 도는 `no_bundled_fonts` 테스트로 글꼴이 없을 때 텍스트가
`FiggyError::NoFont`로 실패하고 글꼴을 등록하면 그려지는지 확인한다.
기본값이 꺼진 선택 기능 `font-dashboard`도 단독으로, `bundled-fonts`와 함께, 단위 테스트에서, 웹 크레이트를 통해 빌드되는지 확인한다.
selftest가 단계마다 내보낸 PNG는 실패해도 `playground-selftest`
아티팩트로 7일간 남으므로 이전 실행과 비교해 렌더링 변화를 확인할 수 있다.
이 작업은 변경 범위와 상관없이 매번 `cargo deny check`(`deny.toml`)도 실행해서, RustSec
보안 권고, 허용 목록 밖의 라이선스, 와일드카드 버전, 알 수 없는 출처의 의존성을 막는다.
모든 워크플로의 액션은 커밋 ID로 고정한다.

별도의 `browser` 작업은 워크스페이스의 모든 `*_browser` WASM 테스트를 Ubuntu의 Chromium에서
실행한다. GPU가 없는 러너라 WebGPU는 SwiftShader로 돌리고, headless Chromium은 WebGPU 캔버스를
만들지 못하므로 `xvfb-run` 가상 화면에서 창을 띄워 실행한다. CPU에서 도는 SwiftShader가
GPU watchdog의 60초 제한을 넘기므로 `--disable-gpu-watchdog`을 켜고, 가장 느린
`shader_prewarm_full_browser`와 `device_release_browser`는 `slow` 샤드에서 따로 실행한다. `ci/change_scope.py --browser`가
`crates/`나 빌드 설정, 실행 스크립트, 워크플로가 바뀐 경우에만 테스트를 실행한다.

세 운영체제에서 네이티브 빌드와 WASM 컴파일(브라우저 테스트 대상 포함), API 문서 링크 검사, 압축을 푼 패키지의
단위·통합·문서 테스트를 실행하고, `dashboard_font` 테스트는 `font-dashboard`를 켜고 한 번 더 실행한다. Linux는 GPU가 없을 때 lavapipe를 쓰고,
Windows는 WARP, macOS는 러너에 노출된 Metal 장치를 쓴다. 유료 GPU 러너는 사용하지 않는다.
macOS / Metal은 아직 불안정한 실험 단계다. 정밀 Metal 셰이더 실험과 기존 전체 검사는
별도로 실행하며, 작은 실험의 성공으로 기존 실패를 통과 처리하지 않는다.

실제로 그린 픽셀, 설정 변경 후 화면, 캐시 재사용, 스트리밍과 메모리를 검사한다.
장치를 만들 수 없거나 렌더링에 실패하면 CI도 실패한다. 운영체제별 로그와 진단 이미지는
PR의 Actions 실행 아티팩트에서 확인할 수 있다. master 커밋은 따로 실행하지 않으므로 그 커밋을
병합한 PR의 마지막 실행 결과를 본다. 이 검사는 실제 GPU 제조사별 드라이버 검증이나
브라우저 실행 검사를 대신하지 않는다. [실행 결과와 확인된 문제](STATUS.md)도 함께 확인한다.
GPU 수치 테스트(모든 자릿수에서의 CPU·GPU 배치 일치, f64 잔차 픽, 투영 오라클,
셰이더 일관성)는 어댑터 기록 직후 가장 먼저 실행하며, 하나라도 실패하면 즉시 작업을
실패로 끝낸다. 그 뒤로는 한 테스트가 실패해도 다른 테스트 바이너리와 문서 테스트는 계속
실행하며, 최종 CI 결과는 실패로 남는다.

셰이더 컴파일 시간도 실제 생성 경로에서 잰다. 모든 WGSL 진입점이 검사에 포함됐는지,
예열을 한 번 더 해도 셰이더를 새로 만들지 않는지 확인한다. 각 컴파일이 기본 제한인 30초를 넘으면
실패하며, 측정값은 `shader-compilation-native.json`으로 남긴다. 브라우저 계측과 실제
WASM·PNG 검사는 위 명령으로 별도 실행한다. [최적화 내용과 측정 범위](shader-compilation.md)를
참고한다.

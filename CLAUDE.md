# Agent guide for figgy

Rules for coding agents working in this repository. They come from the
maintainer and override an agent's own defaults. When a plan or change would
break one of them, stop and ask instead of working around it. Before calling
a change done, check the diff against every rule and report each in the PR's
"Chart behavior" section. A missing item is a defect to fix, not a follow-up.

## Design rules

1. **The host computes data; the renderer computes appearance.** The
   renderer never produces new values the user reads as data: no binning,
   density estimates, integration (such as streamlines), running totals,
   statistics shown as data, or per-axis normalization. A gradient or
   magnitude shown as data, such as arrows of ∇f or a color by |v|, is host
   work. Hosts supply data in the dimensions the chart needs. Values that
   only decide how the given data looks are the renderer's: color mapping,
   antialiasing, shading normals and shadows, projection (including
   normalizing ternary components only to place them), dash phase, arrowhead
   direction along a drawn path, jitter, and display parameters chosen from
   column statistics, such as `auto_fit_*`, the tick plan or a size-domain
   fit.
2. **No data copies.** Copying is allowed only for SSOT configuration. A
   resident column's only copy is the GPU column pool; the CPU keeps scalar
   statistics only (`column_pool.rs`). Values derived per point, such as
   mapped colors or radii, are computed in the shader on every draw and
   never stored.
3. **No `Vec` that the plan does not name.** Prefer fixed-size data, borrowed
   slices or writing directly into mapped GPU memory. The PR lists every new
   `Vec`, `vec!` or `collect` outside tests.
4. **No lock-based synchronization.** No `Mutex`, `RwLock` or similar of
   our own. A host framework's lock around its own state (egui-wgpu's) is
   the host's.
5. **Per-point data enters only through `ColumnSource`.** No new data types
   or containers for incoming data. A new kind of data (for example vector
   components) extends `ColumnSource` and the pool's column types.
6. **New charts, features and drawn elements implement every interaction.**
   Nothing is left out or deferred. Each is implemented and tested, or the PR
   states why it does not apply: hover, click selection, `step_selection`,
   the picked highlight, decoration drag (title, legend, axes, tick labels,
   axis titles), plot-area drag and resize, the annotation layer, PNG export
   at 1x and 2x, serialization round trips, SSOT invalidation, overlay
   layers and subplots where the family supports them, and the WASM
   wrappers. An element a rectangular chart lets the user select or drag is
   selectable or draggable in the new chart too.
7. **No unplanned code paths.** Reuse the existing pattern for the job. A new
   path, binding, cache or module needs the maintainer's approval in the
   issue before it is written. Identity and staleness checks reuse a pattern
   from "Identity and staleness checks" in `crates/renderer/ARCHITECTURE.md`
   (issued number, allocation identity, shared storage, generation).
8. **Streaming is not extended.** Existing streaming support stays as it is.
   New features reject streamed sources with an explicit error.
9. **Vector fields use a layered shader assembled in Rust** (glyph, input,
   projection and entry fragments), so a later 3D projection can reuse the
   glyph (#25).
10. **Column-backed series have no count limits.** A series fed through
    `ColumnSource` draws every registered value: no cap on rows, groups,
    categories, series in a group, members, labels, slots or any other
    count, and no `MAX_*` check, fixed-size array, uniform or loop bound
    sized by one. The only failure allowed is at column registration, when
    the memory cannot be allocated or the device cannot hold the buffer. A
    cost that grows with the data (vertices, pick work) is the host's to
    budget: the renderer measures and documents it, and never caps it. A
    test of a column-backed feature registers past any size the code once
    capped and draws. A DataLess chart (SSOT only, such as the radial chart)
    may have a limit only with the maintainer's approval in the issue.
    Limits that are not data counts (text length, nesting depth, tick
    counts) still need the plan to name them (#107).
11. **The host decides where a chart is drawn.** Every paint path draws only
    inside the region, target and clip the host gives, at the target's
    sample count. A chart that reaches past the target or the clip keeps
    the place and size the host gave it and is cut, never squeezed, moved
    or dropped (#572, #573, #581). Scaling a document to fit a surface is
    done only where the host asks for it (`set_display`).

## Monotonic-x line series: rules M1–M7

For a `DataRenderType::MonotonicLine` series fed through `MonotonicSource`
(#271) only; rules 1, 2, 5 and 8 keep governing every other series.
`crates/model/MONOTONIC.md` describes the core and the renderer side.

- **M1. Input.** Data enters only through `MonotonicSource`, which carries
  the values, `start` and `interval`. It is lent to every call that reads it
  (`set_monotonic`, `append_monotonic` with the new samples, `resize`,
  `fit_layout`, an export at another scale) and never retained. No call
  takes `start` or `interval` separately. No other container, and no
  `ColumnSource` upload of the samples.
- **M2. Reduction is appearance.** The renderer may reduce to M4 per pixel
  column, at display resolution: after a full call or a whole-column change
  each column covers the span drawing every segment covers; while sliding by
  fractions of a column the image differs by less than one pixel column, and
  the next full call realigns it exactly; a NaN gap narrower than a column
  is drawn joined. A test compares the envelope draw with the full draw at
  1x and 2x.
- **M3. Cache bound.** The CPU cache holds only the M4 envelope (4 values
  per pixel column and channel, sized by the plot width and the channel
  count, never by the data length) and the scalars it was built with.
- **M4. Recompute.**
  - The full call reduces from scratch every time. Only `append_monotonic`
    merges new samples, and only a sliding append drops columns from the
    front. The scale never changes inside an append.
  - A chart with monotonic series is a monotonic chart
    (`register_monotonic_chart`), reached only through its
    `MonotonicChartId`: no general chart call takes it, and the general
    calls refuse a monotonic line series.
  - Only four calls move the x-to-pixel mapping, each taking the source:
    `set_monotonic` (the only x range or autoscale), `append_monotonic`,
    `resize` (chart area, plot area, display; atomic) and `fit_layout`. The
    document editor (`MonotonicConfig`) has no mapping setter and refuses an
    edit that would move it.
  - The margin beyond the plot's edges is a fixed 64 pixel columns, so a
    stroke width is a style edit (strokes wider than about 120 device px may
    miss edge ink). Draws and picks never fail for a missing source.
- **M5. Not streaming.** This source does not use, extend or depend on the
  streaming runtime (rule 8). A streamed source is not a `MonotonicSource`.
- **M6. Interactions.** Rule 6 applies in full. Picks, the picked highlight
  and `step_selection` work on the kept points and report logical sample
  indices, without the source.
- **M7. No count limits.** Rule 10 applies: no cap on samples, channels,
  series, columns or stride.

## Map charts: rules G1–G9

For the map chart (`MapChartId`, the renderer's `map` feature, #699) only;
`crates/model/MAP.md` describes the format and the renderer side. Every
other chart keeps rules 1–11.

- **G1. Input.** Tile data enters only through `MapSource`, lent to each
  call that reads tiles (`prepare`, the exports) and never retained. No
  `ColumnSource` upload of map geometry. A map chart reads one archive.
- **G2. Import computes geometry.** Projection, simplification per level,
  feature dropping, triangulation and quantization are host work
  (`figgy-geo`). The renderer does none of them (rule 1 holds).
- **G3. One copy.** A tile's payload is copied once, unchanged, into the
  GPU tile arena. On the CPU the renderer keeps only the resident-tile
  table (id, offset, length, last use), sized by the arena, never by the
  data; a frame's draw list is sized by the tiles and sections in view.
  Eviction never touches a tile a live frame may draw.
- **G4. Lossy by design, for maps only.** Quantization and LOD are declared
  in the format; the data fidelity contract of the scientific series does
  not apply to map layers. Overlay series keep that contract.
- **G5. Not streaming.** `MapSource` does not use or extend the streaming
  runtime (rule 8).
- **G6. Own handle.** A map chart is reached only through `MapChartId`;
  no general chart call takes it.
- **G7. Interactions.** Rule 6 applies in full (the table in #699).
- **G8. No count limits.** No cap on features, vertices, layers, tiles or
  attributes (rule 10). The only format limits: level ≤ 30 drawn (64-bit
  tile ids) and the per-section index width; a section draws in one call,
  so its vertex count times six fits 32 bits.
- **G9. Performance is measured.** A map change that touches WGSL,
  pipelines or the arena reports the shader table
  (`ci/shader-compilation.md`) and the map benchmark
  (`cargo run --release -p figgy-geo --example map_bench`).

## Working rules

- **Language.** Everything committed is in English: code, comments, docs,
  commit messages, issues and PRs. Keep the Korean sections of the guides.
  `README.ko.md` stays a short Korean entry page (introduction, install,
  quick start and links); the gallery, chart table and example list live in
  `README.md` only. No model identifiers in code or docs; a commit trailer
  or PR footer naming the model is fine.
- **Plan, then code.** Post a design note on the issue before code; a
  deviation from the approved plan goes back to the maintainer. Follow
  `CONTRIBUTING.md`: `cargo fmt --all`, `python3 ci/verify.py static` and
  the PR template. A feature PR runs the tests it touches; the full CI runs
  on the master PR. Only the maintainer approves a merge into master.
- **Shaders.** Shared shader code lives in
  `crates/renderer/src/data_render/common/`, one fragment per block, spliced
  by `wgsl_module!` (`shader_assembly.rs`); `SHADER_COMMON.md` documents the
  contracts. A CPU twin of a shader function is test support, never product
  code. A diff that touches WGSL, a pipeline or a bind group layout measures
  before and after, on lavapipe and Chromium with SwiftShader, median of
  three: each changed module's size, the pipeline count, the first frame, a
  later frame, the first pick, and peak process memory while compiling. The
  table goes into `ci/shader-compilation.md` and the PR. A regression needs
  its reason and the maintainer's approval; "within noise" shows the spread.
- **Bug fixes.** State where the bug came from (the commit or release) and
  what changed since, and add a test that fails on the old code.
- **Older documents keep working.** A document written by an earlier release
  parses, reads back as the same model value after a save, and exports the
  same image (PNG at 1x and 2x) before and after the save
  (`tests/released_documents.rs`, `tests/released_documents_render.rs`). Its
  JSON may be written in a newer form; once saved, it re-serializes
  unchanged. New serialized fields are `Option` or defaulted, with
  `skip_serializing_if`. A changed wire form and breaking Rust literals get
  a CHANGELOG migration note.
- **Appearance may change; data may not.** A renderer change may alter
  pixels that only decide how data looks (material texture and shading,
  highlights, bevel normals, soft shadows, antialiasing) when the result
  stays visually equivalent: a tolerance test pins the difference (a mean
  and a high-percentile colour difference), and nothing the user reads as
  data moves: values, positions, angles and extents, coverage edges beyond
  one pixel, series colours, labels and pick results. Byte equality still
  holds where a test compares one renderer with itself.
- **Releases.** A patch is additive: no public item or wire form changes,
  and released documents draw the same except for the fixed defect. Check
  the open issues first. Publish `figgy-model`, then `figgy-renderer`.
- **Evidence.** Check external facts at the source: publication state comes
  from the crates.io index, not from wording in the docs. Look at every
  image you produce before reporting it.

# DX12 shader packs (#975)

On DX12, wgpu turns every figgy shader from WGSL into HLSL and then into DXIL each time an app runs; its pipeline cache does nothing there. With DXC the second step takes 60 ms per shader at the median and up to 2.5 s; with FXC, wgpu's default compiler, it takes seconds per shader. A shader pack lets an app developer do that step once, on their own machine or CI, for the shaders their app uses, and ship the result with the app. figgy itself ships no compiled shaders: a build without the `dxil-pack` feature is unchanged.

## Workflow

1. **Record.** Build with figgy-renderer's `dxil-pack` feature and call `figgy_renderer::dxil_sources(|| { ... })` around code that creates a renderer, prepares the groups the app uses (`begin_preparation(..)` and `compile_blocking`) and draws or exports the charts it ships. Write the returned bytes to a file. Only modules and pipelines created on the calling thread inside the closure are recorded. The HLSL comes from figgy's own descriptors, so any backend can record, but record on DX12 (WARP will do) for a complete pack: there figgy zeroes the workgroup memory of some pick shaders itself (`FIGGY_EXPLICIT_WORKGROUP_ZERO`), so those stages differ from the ones another backend creates and would miss.
2. **Compile.** `figgy-dxil build app.dxilsrc -o app.dxilpack [--dxc <path>]` (crate `figgy-dxil`) runs DXC as an external program, Windows or Linux build, and writes the pack. A machine with the Windows SDK already has DXC (`dxc.exe` beside `dxil.dll` in the SDK's `bin\<version>\x64`); otherwise take a release from github.com/microsoft/DirectXShaderCompiler.
3. **Ship.** The app embeds the pack (`include_bytes!`) or reads it once and leaks it, and builds its renderers from `RendererDevice::...with_dxil_pack(pack)`. figgy reads it in place and never copies it.

```rust,ignore
static PACK: &[u8] = include_bytes!("../shaders/app.dxilpack");
let gpu = RendererDevice::request(&adapter).await?.with_dxil_pack(PACK);
let mut renderer = Renderer::try_new(gpu, format, pool_bytes)?;
```

`figgy-dxil build` refuses DXIL that DXC did not sign: keep `dxil.dll` (`libdxil.so`) beside DXC.

## Loading

`with_dxil_pack` does nothing (one `log::warn!` says why) off DX12, on a device without `Features::PASSTHROUGH_SHADERS`, and for a pack made for another figgy, wgpu-hal or mapping revision, or damaged in its header. The feature is experimental in wgpu 30: figgy's own device requests (`gpu::request_device`, `RendererDevice::request`, the window constructors) ask for it, with `ExperimentalFeatures::enabled()`, on a DX12 adapter that has it when `dxil-pack` is on; a host device needs both in its own descriptor.

While a pack is loaded on a device, figgy keeps three tables for it at the creation boundary (`gpu_compile.rs`): shader module to the hash of its WGSL (only modules the pack has stages of), bind group layout to the hash of its entries, pipeline layout to the hash of its groups. They hold hashes and handle clones only, sized by the objects figgy creates, never by data, and go when the last `RendererDevice` or `Renderer` holding the pack is dropped. At pipeline creation the stage's key is computed from them and looked up in the pack's index (binary search, in place); a stage found is created from its DXIL (`create_shader_module_passthrough`; wgpu-hal copies the blob into the module, as it keeps the DXIL it compiles itself). A vertex stage is looked up with its fragment partner.

A pack holds DXIL for shader model 6.0, compiled with DXC's default optimization. wgpu-hal writes and compiles its HLSL for the highest shader model the device has, and compiles it unoptimized (`-Zi -Od`) on an instance with `InstanceFlags::DEBUG` (wgpu sets it in debug builds), so its code can round differently in the last bits. Against wgpu-hal at shader model 6.0 without the debug flag the pictures and picks are byte for byte the same; at the device's highest model the picks are the same and a few antialiased edge bytes can differ by one (on WARP: the vector field scene, 10 of 3.2 million bytes at 1x and 33 at 2x, by 1; the other scenes the same). `tests/dxil_pack.rs` requires both.

Everything the pack cannot answer for compiles from WGSL as without a pack: a module, group or layout created before the call, a stage the pack does not hold, an entry whose checksum or stage kind does not match, and a pipeline D3D12 refuses (the compile thread's error scopes catch the refusal and the pipeline is created again from WGSL). `tests/dxil_pack.rs` exports the catalogue scenes at 1x and 2x and picks a grid on each, with no pack, a pack from a recording of the same scenes, a pack for another release, a pack with every blob damaged and one whose DXIL D3D12 refuses, and compares them byte for byte.

## Why the HLSL matches wgpu's

A precompiled shader must use exactly the registers wgpu-hal's root signature expects. wgpu-hal assigns them in `Device::create_pipeline_layout` and keeps the result private, so `src/dxil_pack/mapping.rs` is a copy of that assignment and of `load_shader`, for wgpu-hal 30.0.1. The feature pins `wgpu-hal` and `naga` to `=30.0.1`, so a build with it uses exactly that release. The Windows CI job records every figgy pipeline on a DX12 device forced to shader model 6.0 and requires the HLSL figgy writes to equal, byte for byte, the HLSL wgpu-hal logs for the same pipelines (`dxil_pack::tests::hlsl_equals_wgpu_hal_on_dx12`; first run on WARP: 830 stages, 0 differ). A wgpu upgrade that changes the assignment fails there. `MAPPING_REVISION` is raised whenever the copy changes what it writes, so older packs are not used.

## Files

All integers are little-endian. A string is a `u32` byte length followed by UTF-8 bytes.

### Source file (`dxil_sources`)

| Field | Type |
| --- | --- |
| magic | `FGDXSRC\0` |
| format | `u32`, 2 |
| figgy version | string |
| wgpu-hal version | string (`30.0.1`) |
| mapping revision | `u32` |
| shader model | string (`6_0`) |
| record count | `u32` |
| records | key `[u8; 16]`, WGSL hash `[u8; 16]`, stage `u8` (0 vertex, 1 fragment, 2 compute), entry point string (the name naga gave it), HLSL string |

Records are unique by key. Stages that write the same HLSL under different keys are kept apart, so the lookup never needs the HLSL.

### Pack (`figgy-dxil build`)

| Field | Type |
| --- | --- |
| magic | `FGDXPAK\0` |
| format | `u32`, 2 |
| figgy version, wgpu-hal version | strings, copied from the source file |
| mapping revision | `u32` |
| shader model | string |
| DXC version | string |
| entry count | `u32` |
| index | per entry, sorted by key: key `[u8; 16]`, WGSL hash `[u8; 16]`, stage `u8`, 3 bytes of padding, offset `u32`, length `u32`, checksum `u64` (FNV-1a 64 of the blob) |
| blobs | DXIL, each starting at a multiple of four bytes |

### Key

Two FNV-1a 64 hashes, from two offset bases, over length-prefixed fields: the mapping revision, the hash of the WGSL, the entry point, the stage kind and workgroup zeroing, the pipeline constants sorted by name, the fragment stage paired with a vertex stage (its WGSL hash and entry point: wgpu-hal drops vertex outputs it does not read) and the hash of the pipeline layout (the immediates size and, per group, the hash of every bind group layout entry). The renderer computes the same key at pipeline creation from its tables. The register assignment depends on nothing else, because wgpu-core always sets `FIRST_VERTEX_INSTANCE | NUM_WORK_GROUPS` on a DX12 pipeline layout. It is a content key, not a security digest; the checksum and D3D12's own DXIL hash check the bytes.

## Sizes and times

Every figgy stage (830 records, all features and `map`) at `7fa37e04`: the source file is 21 MB, the pack 11.7 MB (13.7 KB median per stage). `figgy-dxil build` with DXC 1.10 on four Linux cores takes 25 s. An app that records only what it draws gets a fraction of that.

What a pack saves on the user's machine, per run, measured on a GitHub `windows-2025` runner for the 751 distinct stages, one at a time (FXC through `D3DCompile` with wgpu-hal's flags, shader model 5.1; DXC 1.10, shader model 6.0):

| | FXC (wgpu's default) | DXC |
| --- | ---: | ---: |
| all stages | about 24 min | about 150 s |
| median stage | 0.2 to 0.3 s | 0.09 to 0.12 s |
| stages over 1 s | about 200 | 25 to 27 |
| slowest stage | up to 270 s (`pick_exact_candidates`) | 3.4 s |

A first start with and without a pack, measured by `tests/dxil_pack.rs`'s `first_start_time_with_and_without_a_pack` (run with `--ignored`) on a GitHub `windows-2025` runner, DX12 on WARP, DXC 1.9: a new device each time (wgpu-hal keeps the DXIL it compiles per device, in memory), and a renderer that prepares all its pipelines (`prewarm_all_blocking`).

| | without a pack | with the pack |
| --- | ---: | ---: |
| first start, round 1 | 18.8 s | 1.07 s |
| first start, round 2 | 19.0 s | 1.08 s |

The pack held the 236 stages that run recorded (1.9 MB); all 288 lookups were found, none refused. `figgy-dxil build` with one DXC job took 18.6 s for the same stages, so DXC's step is nearly all of a first start there, and the pack removes it. What is left is wgpu's own work and D3D12's pipeline creation; WARP turns DXIL into machine code when a pipeline first draws, so that step is not in these numbers.

The same test on an NVIDIA RTX 4070 Ti (native DX12, driver 32.0.16.1714, DXC 1.8 from the Windows SDK 26100), each run a new process:

| | without a pack | with the pack |
| --- | ---: | ---: |
| first run on the machine | 14.3 s | 6.08 s |
| later runs | 14.2 to 14.4 s | 0.38 to 0.40 s |

Again 288 lookups found, none missing or refused; building that pack (236 stages, 1.88 MB) took about 17 s. Without a pack every start pays wgpu's DXC step, and the driver's cache does not shorten it. With a pack the first run on a machine still pays the driver's step from DXIL to machine code (2.3 times faster than without), and later runs take it from the driver's disk cache (about 37 times faster).

The FXC column was measured before and after #974's shader fixes; its totals barely moved. The driver's own step from DXIL to machine code is not saved; desktop drivers cache it themselves.

# DX12 shader packs (#975)

On DX12, wgpu turns every figgy shader from WGSL into HLSL and then into DXIL each time an app runs; its pipeline cache does nothing there. With DXC the second step takes 60 ms per shader at the median and up to 2.5 s; with FXC, wgpu's default compiler, it takes seconds per shader. A shader pack lets an app developer do that step once, on their own machine or CI, for the shaders their app uses, and ship the result with the app. figgy itself ships no compiled shaders: a build without the `dxil-pack` feature is unchanged.

## Workflow

1. **Record.** Build with figgy-renderer's `dxil-pack` feature and call `figgy_renderer::dxil_sources(|| { ... })` around code that creates a renderer, prepares the groups the app uses (`begin_preparation(..)` and `compile_blocking`) and draws or exports the charts it ships. Write the returned bytes to a file. Only modules and pipelines created on the calling thread inside the closure are recorded. The HLSL comes from figgy's own descriptors, so any backend can record, but record on DX12 (WARP will do) for a complete pack: there figgy zeroes the workgroup memory of some pick shaders itself (`FIGGY_EXPLICIT_WORKGROUP_ZERO`), so those stages differ from the ones another backend creates and would miss.
2. **Compile.** `figgy-dxil build app.dxilsrc -o app.dxilpack [--dxc <path>]` (crate `figgy-dxil`) runs DXC as an external program, Windows or Linux build, and writes the pack.
3. **Ship.** The app ships the pack and hands it to the renderer. (Loading packs is the next step of #975 and is not part of this release yet.)

## Why the HLSL matches wgpu's

A precompiled shader must use exactly the registers wgpu-hal's root signature expects. wgpu-hal assigns them in `Device::create_pipeline_layout` and keeps the result private, so `src/dxil_pack/mapping.rs` is a copy of that assignment and of `load_shader`, for wgpu-hal 30.0.1. The feature pins `wgpu-hal` and `naga` to `=30.0.1`, so a build with it uses exactly that release. The Windows CI job records every figgy pipeline on a DX12 device forced to shader model 6.0 and requires the HLSL figgy writes to equal, byte for byte, the HLSL wgpu-hal logs for the same pipelines (`dxil_pack::tests::hlsl_equals_wgpu_hal_on_dx12`; first run on WARP: 830 stages, 0 differ). A wgpu upgrade that changes the assignment fails there. `MAPPING_REVISION` is raised whenever the copy changes what it writes, so older packs are not used.

## Files

All integers are little-endian. A string is a `u32` byte length followed by UTF-8 bytes.

### Source file (`dxil_sources`)

| Field | Type |
| --- | --- |
| magic | `FGDXSRC\0` |
| format | `u32`, 1 |
| figgy version | string |
| wgpu-hal version | string (`30.0.1`) |
| mapping revision | `u32` |
| shader model | string (`6_0`) |
| record count | `u32` |
| records | key `[u8; 16]`, stage `u8` (0 vertex, 1 fragment, 2 compute), entry point string (the name naga gave it), HLSL string |

Records are unique by key. Stages that write the same HLSL under different keys are kept apart, so the lookup never needs the HLSL.

### Pack (`figgy-dxil build`)

| Field | Type |
| --- | --- |
| magic | `FGDXPAK\0` |
| format | `u32`, 1 |
| figgy version, wgpu-hal version | strings, copied from the source file |
| mapping revision | `u32` |
| shader model | string |
| DXC version | string |
| entry count | `u32` |
| index | per entry, sorted by key: key `[u8; 16]`, stage `u8`, 3 bytes of padding, offset `u32`, length `u32`, checksum `u64` (FNV-1a 64 of the blob) |
| blobs | DXIL, each starting at a multiple of four bytes |

### Key

Two FNV-1a 64 hashes, from two offset bases, over length-prefixed fields: the mapping revision, the WGSL, the entry point, the stage kind and workgroup zeroing, the pipeline constants sorted by name, the fragment stage paired with a vertex stage (wgpu-hal drops vertex outputs it does not read), the immediates size and every bind group layout entry. The register assignment depends on nothing else, because wgpu-core always sets `FIRST_VERTEX_INSTANCE | NUM_WORK_GROUPS` on a DX12 pipeline layout. It is a content key, not a security digest; the checksum and D3D12's own DXIL hash check the bytes.

## Sizes and times

Every figgy stage (830 records, all features and `map`) at `7fa37e04`: the source file is 21 MB, the pack 11.7 MB (13.7 KB median per stage). `figgy-dxil build` with DXC 1.10 on four Linux cores takes 25 s. An app that records only what it draws gets a fraction of that.

What a pack saves on the user's machine, per run, measured on a GitHub `windows-2025` runner for the 751 distinct stages, one at a time (FXC through `D3DCompile` with wgpu-hal's flags, shader model 5.1; DXC 1.10, shader model 6.0):

| | FXC (wgpu's default) | DXC |
| --- | ---: | ---: |
| all stages | about 24 min | about 150 s |
| median stage | 0.2 to 0.3 s | 0.09 to 0.12 s |
| stages over 1 s | about 200 | 25 to 27 |
| slowest stage | up to 270 s (`pick_exact_candidates`) | 3.4 s |

The FXC column was measured before and after #974's shader fixes; its totals barely moved. The driver's own step from DXIL to machine code is not saved; desktop drivers cache it themselves.

# figgy-dxil

Compiles the DX12 shader sources a figgy app recorded into a DXIL pack the app ships (#975), so the people who run the app skip figgy's shader compilation on Windows (DX12) and need no DXC.

```text
figgy-dxil build app.dxilsrc -o app.dxilpack [--dxc <path>] [--jobs <n>]
```

1. Record: build the app with figgy-renderer's `dxil-pack` feature and call `figgy_renderer::dxil_sources(|| { ... })` around the code that prepares and draws the charts the app ships. Write the returned bytes to `app.dxilsrc`. Any backend works.
2. Compile: run this tool. It needs DXC (`dxc`, Windows or Linux build) on the developer's machine or CI only.
3. Ship the pack with the app. Loading it in the renderer comes with the next step of #975.

A pack is made for one figgy release and wgpu-hal 30.0.1; any other renderer ignores it and compiles as usual. `crates/renderer/DXIL_PACK.md` describes the files.

use super::*;

fn header(file: &[u8]) -> (u32, String, String, u32, String, u32, usize) {
    let mut at = 8;
    let u32_at = |at: &mut usize| {
        let v = u32::from_le_bytes(file[*at..*at + 4].try_into().unwrap());
        *at += 4;
        v
    };
    let str_at = |at: &mut usize| {
        let len = u32::from_le_bytes(file[*at..*at + 4].try_into().unwrap()) as usize;
        let s = std::str::from_utf8(&file[*at + 4..*at + 4 + len])
            .unwrap()
            .to_owned();
        *at += 4 + len;
        s
    };
    assert_eq!(&file[..8], SOURCES_MAGIC);
    let format = u32_at(&mut at);
    let figgy = str_at(&mut at);
    let hal = str_at(&mut at);
    let mapping = u32_at(&mut at);
    let model = str_at(&mut at);
    let count = u32_at(&mut at);
    (format, figgy, hal, mapping, model, count, at)
}

/// Every record of a source file: (key, kind, entry point, HLSL).
pub(crate) fn records(file: &[u8]) -> Vec<([u8; 16], u8, String, String)> {
    let (_, _, _, _, _, count, mut at) = header(file);
    let mut out = Vec::new();
    for _ in 0..count {
        let key: [u8; 16] = file[at..at + 16].try_into().unwrap();
        // The WGSL hash follows the key.
        let kind = file[at + 32];
        at += 33;
        let mut text = || {
            let len = u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            let s = std::str::from_utf8(&file[at + 4..at + 4 + len])
                .unwrap()
                .to_owned();
            at += 4 + len;
            s
        };
        let entry = text();
        let hlsl = text();
        out.push((key, kind, entry, hlsl));
    }
    assert_eq!(at, file.len());
    out
}

/// Nothing created outside the closure is recorded, and the header names
/// this figgy and the pinned wgpu-hal.
#[test]
fn an_empty_session_writes_only_the_header() {
    let file = dxil_sources(|| {});
    let (format, figgy, hal, mapping, model, count, at) = header(&file);
    assert_eq!(format, format::SOURCES_FORMAT);
    assert_eq!(figgy, env!("CARGO_PKG_VERSION"));
    assert_eq!(hal, format::WGPU_HAL_VERSION);
    assert_eq!(mapping, format::MAPPING_REVISION);
    assert_eq!(model, "6_0");
    assert_eq!(count, 0);
    assert_eq!(at, file.len());
}

fn device() -> (wgpu::Device, wgpu::Queue) {
    let instance = crate::data_render::create_instance();
    let adapter = crate::test_gpu::block_on(
        instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
    )
    .expect("dxil_pack test requires an adapter");
    crate::test_gpu::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .expect("device")
}

/// One compute and one render pipeline: three stages, HLSL with the
/// registers wgpu-hal assigns (storage buffers as UAV/SRV in space 0,
/// the uniform as a CBV, the special constants after them), distinct keys,
/// and a second identical pipeline adds nothing.
#[test]
fn records_the_stages_created_inside_the_closure() {
    let (device, _queue) = device();
    let source = "
        @group(0) @binding(0) var<storage, read> input: array<f32>;
        @group(0) @binding(1) var<storage, read_write> output: array<f32>;
        @group(0) @binding(2) var<uniform> scale: vec4<f32>;
        override factor: f32 = 1.0;
        @compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {
            output[id.x] = input[id.x] * scale.x * factor;
        }
        @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
            return vec4<f32>(f32(i), input[i], 0.0, 1.0);
        }
        @fragment fn fs() -> @location(0) vec4<f32> { return scale; }
    ";
    let file = dxil_sources(|| {
        let module = crate::gpu_compile::shader_module(
            &device,
            wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(source.into()),
            },
        );
        let entries = [
            crate::gpu_compile::storage_entry(0, true),
            crate::gpu_compile::storage_entry(1, false),
            crate::gpu_compile::uniform_entry(2),
        ]
        .map(|mut e| {
            e.visibility = wgpu::ShaderStages::all();
            e
        });
        // A vertex stage may not write storage.
        let mut entries = entries;
        entries[1].visibility = wgpu::ShaderStages::COMPUTE;
        let group = crate::gpu_compile::bind_group_layout(
            &device,
            &wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &entries,
            },
        );
        let layout = crate::gpu_compile::pipeline_layout(
            &device,
            &wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&group)],
                immediate_size: 0,
            },
        );
        for _ in 0..2 {
            crate::gpu_compile::compute_pipeline(
                &device,
                None,
                &wgpu::ComputePipelineDescriptor {
                    label: None,
                    layout: Some(&layout),
                    module: &module,
                    entry_point: Some("main"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[("factor", 2.0)],
                        ..Default::default()
                    },
                    cache: None,
                },
            );
            crate::gpu_compile::render_pipeline(
                &device,
                None,
                &wgpu::RenderPipelineDescriptor {
                    label: None,
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
                    }),
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                },
            );
        }
    });
    let records = records(&file);
    assert_eq!(records.len(), 3, "compute, vertex, fragment once each");
    let kinds: Vec<_> = records.iter().map(|r| r.1).collect();
    assert_eq!(kinds, [2, 0, 1]);
    let compute = &records[0].3;
    assert!(
        compute.contains("ByteAddressBuffer input : register(t0)"),
        "{compute}"
    );
    assert!(
        compute.contains("RWByteAddressBuffer output : register(u0)"),
        "{compute}"
    );
    assert!(compute.contains("register(b0)"), "{compute}");
    // The override is applied: 2.0 is in the source, `factor` is not.
    assert!(compute.contains("2.0"), "{compute}");
    // The special constants take the next CBV register.
    assert!(compute.contains("register(b1)"), "{compute}");
    let keys: std::collections::HashSet<_> = records.iter().map(|r| r.0).collect();
    assert_eq!(keys.len(), 3);
}

/// A pipeline whose bind group layout was created before the session began
/// is left out: that group's registers are unknown, and writing it as if
/// the group were empty would shift the registers of the groups after it.
#[test]
fn a_group_created_before_the_session_leaves_the_stage_out() {
    let (device, _queue) = device();
    let group = crate::gpu_compile::bind_group_layout(
        &device,
        &wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[crate::gpu_compile::storage_entry(0, true)],
        },
    );
    let file = dxil_sources(|| {
        let module = crate::gpu_compile::shader_module(
            &device,
            wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(
                    "@group(1) @binding(0) var<storage, read> input: array<f32>;
                     @compute @workgroup_size(1) fn main() { _ = input[0]; }"
                        .into(),
                ),
            },
        );
        let inner = crate::gpu_compile::bind_group_layout(
            &device,
            &wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[crate::gpu_compile::storage_entry(0, true)],
            },
        );
        let layout = crate::gpu_compile::pipeline_layout(
            &device,
            &wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&group), Some(&inner)],
                immediate_size: 0,
            },
        );
        crate::gpu_compile::compute_pipeline(
            &device,
            None,
            &wgpu::ComputePipelineDescriptor {
                label: None,
                layout: Some(&layout),
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            },
        );
    });
    assert!(records(&file).is_empty());
}

/// Every stage of every pipeline figgy has gets HLSL: none is refused by
/// the mapping copy or naga, so a pack can hold all of them.
#[test]
fn every_figgy_stage_gets_hlsl() {
    let (device, queue) = crate::data_render::shared_device().expect("required GPU adapter");
    let gpu = crate::RendererDevice::new(device.clone(), queue).expect("figgy poll thread");
    let file = dxil_sources(|| {
        // The constructors check the capture's counts as they go.
        let _capture = crate::gpu_compile::capture::Session::begin();
        crate::renderer::shader_compile_tests::create_every_pipeline(&device, &gpu)
    });
    let skipped = SKIPPED.with(|s| s.borrow().clone());
    assert!(skipped.is_empty(), "stages without HLSL: {skipped:?}");
    let records = records(&file);
    eprintln!(
        "DXIL_SOURCES {} stages, {} bytes",
        records.len(),
        file.len()
    );
    if let Some(path) = std::env::var_os("FIGGY_DXIL_SOURCES_OUT") {
        std::fs::write(path, &file).unwrap();
    }
    assert!(records.len() > 500, "{}", records.len());
}

/// A pack as `figgy-dxil build` writes it (`crates/dxil/src/format.rs`),
/// from a source file, with each stage's HLSL bytes standing in for its
/// DXIL: test support for the reading side.
fn test_pack(file: &[u8], figgy: &str) -> Vec<u8> {
    let (_, _, _, _, _, count, mut at) = header(file);
    let mut stages = Vec::new();
    for _ in 0..count {
        let key: [u8; 16] = file[at..at + 16].try_into().unwrap();
        let wgsl: [u8; 16] = file[at + 16..at + 32].try_into().unwrap();
        let kind = file[at + 32];
        at += 33;
        let mut text = || {
            let len = u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            let s = file[at + 4..at + 4 + len].to_vec();
            at += 4 + len;
            s
        };
        let _entry = text();
        let hlsl = text();
        stages.push((key, wgsl, kind, hlsl));
    }
    stages.sort_by_key(|s| s.0);
    let put = |out: &mut Vec<u8>, s: &str| {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    };
    let mut out = b"FGDXPAK\0".to_vec();
    out.extend_from_slice(&2u32.to_le_bytes());
    put(&mut out, figgy);
    put(&mut out, format::WGPU_HAL_VERSION);
    out.extend_from_slice(&format::MAPPING_REVISION.to_le_bytes());
    put(&mut out, "6_0");
    put(&mut out, "test");
    out.extend_from_slice(&(stages.len() as u32).to_le_bytes());
    let mut offset = (out.len() + stages.len() * 52).next_multiple_of(4);
    for (key, wgsl, kind, blob) in &stages {
        out.extend_from_slice(key);
        out.extend_from_slice(wgsl);
        out.extend_from_slice(&[*kind, 0, 0, 0]);
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        let sum = blob.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        out.extend_from_slice(&sum.to_le_bytes());
        offset = (offset + blob.len()).next_multiple_of(4);
    }
    for (_, _, _, blob) in &stages {
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend_from_slice(blob);
    }
    out
}

/// The key a renderer computes at pipeline creation from its tables is the
/// key the recorder wrote: with a pack of every figgy stage loaded, every
/// stage looked up is found, none is missing. The device here cannot take
/// DXIL (no DX12), so each one is refused and compiles from WGSL; the
/// pipelines all exist and the device reports no error.
#[test]
fn the_renderer_finds_every_recorded_stage() {
    let (device, queue) = device();
    let gpu = crate::RendererDevice::new(device.clone(), queue).expect("figgy poll thread");
    let every = || {
        let _capture = crate::gpu_compile::capture::Session::begin();
        crate::renderer::shader_compile_tests::create_every_pipeline(&device, &gpu)
    };
    let file = dxil_sources(every);
    let pack: &'static [u8] = Vec::leak(test_pack(&file, env!("CARGO_PKG_VERSION")));
    let hold = runtime::load_on_any_backend(&device, pack);
    let (found, missing, refused) = runtime::stats();
    every();
    let (found, missing, refused) = (
        runtime::stats().0 - found,
        runtime::stats().1 - missing,
        runtime::stats().2 - refused,
    );
    let tables = runtime::table_sizes(&device).unwrap();
    eprintln!("DXIL_LOOKUP found {found}, missing {missing}, refused {refused}, tables {tables:?}");
    assert_eq!(missing, 0, "stages the recorder wrote under another key");
    assert!(found > 500, "{found}");
    assert!(refused > 0);
    gpu.health().check().expect("no uncaptured GPU error");
    // The tables go with the last hold.
    drop(hold);
    assert!(runtime::table_sizes(&device).is_none());
}

/// A pack is read only when it was made for this figgy, wgpu-hal and
/// mapping; a damaged entry or one of another stage kind is skipped, and
/// the rest of the pack stays in use.
#[test]
fn a_foreign_or_damaged_pack_is_not_used() {
    let (device, _queue) = device();
    let file = dxil_sources(|| {
        let module = crate::gpu_compile::shader_module(
            &device,
            wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(
                    "@group(0) @binding(0) var<storage, read_write> out: array<u32>;
                     @compute @workgroup_size(1) fn main() { out[0] = 1u; }
                     @compute @workgroup_size(1) fn other() { out[1] = 2u; }"
                        .into(),
                ),
            },
        );
        let group = crate::gpu_compile::bind_group_layout(
            &device,
            &wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[crate::gpu_compile::storage_entry(0, false)],
            },
        );
        let layout = crate::gpu_compile::pipeline_layout(
            &device,
            &wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&group)],
                immediate_size: 0,
            },
        );
        for entry in ["main", "other"] {
            crate::gpu_compile::compute_pipeline(
                &device,
                None,
                &wgpu::ComputePipelineDescriptor {
                    label: None,
                    layout: Some(&layout),
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                },
            );
        }
    });
    let keys: Vec<[u8; 16]> = records(&file).iter().map(|r| r.0).collect();
    assert_eq!(keys.len(), 2);
    let pack = test_pack(&file, env!("CARGO_PKG_VERSION"));
    let read = |bytes: Vec<u8>| runtime::Pack::parse(Vec::leak(bytes));
    let good = read(pack.clone()).unwrap();
    for key in &keys {
        assert!(good.find(key, StageKind::Compute).is_some());
        assert!(good.find(key, StageKind::Vertex).is_none(), "another kind");
    }
    assert!(good.find(&[0; 16], StageKind::Compute).is_none());
    // Another release, a truncated pack, not a pack: refused whole.
    let foreign = read(test_pack(&file, "0.0.0")).err().unwrap();
    assert!(foreign.contains("figgy 0.0.0"), "{foreign}");
    assert!(
        read(pack[..pack.len() - 200].to_vec()).is_ok(),
        "blobs are read lazily"
    );
    assert!(read(pack[..60].to_vec()).is_err());
    assert!(read(b"FGDXSRC\0".to_vec()).is_err());
    // A damaged blob: that entry is skipped, the other still found.
    let mut damaged = pack.clone();
    let last = damaged.len() - 1;
    damaged[last] ^= 0xff;
    let damaged = read(damaged).unwrap();
    let found: Vec<bool> = keys
        .iter()
        .map(|k| damaged.find(k, StageKind::Compute).is_some())
        .collect();
    assert_eq!(found.iter().filter(|&&f| f).count(), 1, "{found:?}");
}

/// The HLSL figgy writes for a stage is the HLSL wgpu-hal's DX12 backend
/// writes for the same pipeline, byte for byte (#975): the register
/// mapping copy matches the pinned wgpu-hal. wgpu-hal logs every shader it
/// generates at debug level; the test captures that log while it records
/// the same pipelines on a DX12 device forced to the pack's shader model.
#[cfg(target_os = "windows")]
#[test]
fn hlsl_equals_wgpu_hal_on_dx12() {
    use std::sync::Arc;
    // The test's logger: wgpu-hal's shader log lands in a lock-free queue.
    struct Capture(Arc<concurrent_queue::ConcurrentQueue<String>>);
    impl log::Log for Capture {
        fn enabled(&self, m: &log::Metadata<'_>) -> bool {
            m.target().starts_with("wgpu_hal")
        }
        fn log(&self, r: &log::Record<'_>) {
            if self.enabled(r.metadata()) {
                let text = r.args().to_string();
                if let Some(rest) = text.strip_prefix("Naga generated shader for ") {
                    if let Some((_, source)) = rest.split_once(":\n") {
                        let _ = self.0.push(source.to_owned());
                    }
                }
            }
        }
        fn flush(&self) {}
    }
    let shaders = Arc::new(concurrent_queue::ConcurrentQueue::unbounded());
    log::set_boxed_logger(Box::new(Capture(shaders.clone()))).expect("the test's logger");
    log::set_max_level(log::LevelFilter::Debug);

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    descriptor.backends = wgpu::Backends::DX12;
    // SAFETY: test only; figgy's WGSL uses nothing beyond shader model 6.0.
    descriptor.backend_options.dx12.force_shader_model =
        unsafe { wgpu::ForceShaderModelToken::with_shader_model(wgpu::DxcShaderModel::V6_0) };
    assert!(
        matches!(
            descriptor.backend_options.dx12.shader_compiler,
            wgpu::Dx12Compiler::DynamicDxc { .. }
        ),
        "set WGPU_DX12_COMPILER=dxc: FXC writes shader model 5.1"
    );
    let instance = wgpu::Instance::new(descriptor);
    let adapter = crate::test_gpu::adapter(&instance);
    assert_eq!(adapter.get_info().backend, wgpu::Backend::Dx12);
    let (device, queue) = crate::test_gpu::request_device(&adapter, &Default::default());
    let gpu = crate::RendererDevice::new(device.clone(), queue).expect("figgy poll thread");
    let file = dxil_sources(|| {
        // The constructors check the capture's counts as they go.
        let _capture = crate::gpu_compile::capture::Session::begin();
        crate::renderer::shader_compile_tests::create_every_pipeline(&device, &gpu)
    });
    let logged: std::collections::HashSet<String> = shaders.try_iter().collect();
    assert!(
        !logged.is_empty(),
        "wgpu-hal logged no shader: is its debug log compiled in?"
    );
    let records = records(&file);
    let mut differ = Vec::new();
    for (_, kind, entry, hlsl) in &records {
        if !logged.contains(hlsl) {
            // The logged shader of the same entry point, to show the first
            // line that differs.
            let near = logged.iter().find(|l| l.contains(&format!(" {entry}(")));
            let line = near.and_then(|near| {
                hlsl.lines()
                    .zip(near.lines())
                    .enumerate()
                    .find(|(_, (a, b))| a != b)
                    .map(|(i, (a, b))| format!("line {}: ours `{a}`, wgpu-hal `{b}`", i + 1))
            });
            differ.push(format!(
                "{entry} (kind {kind}): {}",
                line.unwrap_or_else(|| "no logged shader with this entry".into())
            ));
        }
    }
    eprintln!(
        "DXIL_EQUALITY {} stages, {} logged, {} differ",
        records.len(),
        logged.len(),
        differ.len()
    );
    assert!(
        differ.is_empty(),
        "{} of {} stages differ:\n{}",
        differ.len(),
        records.len(),
        differ.join("\n")
    );
}

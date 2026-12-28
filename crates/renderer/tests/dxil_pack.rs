//! DX12 shader packs (#975), through the public API: the stages a renderer
//! creates for the catalogue scenes are recorded (`dxil_sources`), compiled
//! by `figgy-dxil build` with DXC, and loaded on a new bundle
//! (`RendererDevice::with_dxil_pack`). The renderer built from it exports
//! the same pictures at 1x and 2x and picks the same points as one without
//! a pack, byte for byte, and its stages really come from the pack. A pack
//! from another release, a damaged entry and DXIL that D3D12 refuses each
//! fall back to WGSL and still draw the same.
//!
//! The pack needs DX12, DXC and `figgy-dxil`: on Windows the test requires
//! `FIGGY_DXIL_TOOL` (the built `figgy-dxil`) and `FIGGY_TEST_DXC_DIR`
//! (`dxc.exe` with `dxcompiler.dll` and `dxil.dll`), as `ci/verify.py` and
//! `ci/setup_windows.py` set them. On another backend a pack is never used,
//! and the test checks only that loading one changes nothing.
#![cfg(all(feature = "dxil-pack", not(target_arch = "wasm32")))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/playground_scenes.rs"]
mod scenes;
#[path = "support/gpu.rs"]
mod test_gpu;

use harness::ShowForPick as _;
use renderer::layout::Rect;
use renderer::{Chart, ExportOptions, GpuPickRequest, Renderer, RendererDevice};
use scenes::SceneKind;

const POOL_BYTES: u64 = 64 * 1024 * 1024;

/// The pipeline cache test's scenes (`tests/pipeline_cache.rs`): field,
/// contour, polar, probability, broken-axis, line, scatter, histogram,
/// vector, triangle mesh and 3D surface pipelines between them.
const SCENES: [SceneKind; 10] = [
    SceneKind::Lines,
    SceneKind::Scatter,
    SceneKind::Histogram,
    SceneKind::Field,
    SceneKind::PolarHeatmap,
    SceneKind::VectorField,
    SceneKind::Surface,
    SceneKind::TriMesh,
    SceneKind::ProbabilityPaper,
    SceneKind::BrokenAxes,
];

/// A bundle on a device figgy opened itself, which asks for
/// `Features::PASSTHROUGH_SHADERS` on DX12.
///
/// The instance has no `InstanceFlags::DEBUG`: with it wgpu-hal compiles
/// DXIL unoptimized (`-Zi -Od`), while a pack holds what DXC writes with its
/// default optimization, as wgpu-hal does for an app's release build. With
/// `pack_model`, wgpu-hal also compiles for the pack's shader model (6.0)
/// instead of the highest the device has, so its DXIL and the pack's come
/// from the same HLSL, compiler and flags.
fn bundle(pack_model: bool) -> RendererDevice {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    descriptor.flags.remove(wgpu::InstanceFlags::DEBUG);
    if pack_model {
        // SAFETY: test only; figgy's WGSL needs nothing beyond 6.0.
        descriptor.backend_options.dx12.force_shader_model =
            unsafe { wgpu::ForceShaderModelToken::with_shader_model(wgpu::DxcShaderModel::V6_0) };
    }
    let instance = wgpu::Instance::new(descriptor);
    let adapter = test_gpu::adapter(&instance);
    let (device, queue) = renderer::gpu::request_device(&adapter)
        .block_on()
        .expect("required GPU test: device initialization failed");
    RendererDevice::new(device, queue).expect("figgy poll thread")
}

/// What a renderer drew and picked: every scene exported at 1x and 2x,
/// then a grid of picks on each scene without monotonic groups.
#[derive(PartialEq)]
struct Seen {
    images: Vec<(SceneKind, f32, u32, u32, Vec<u8>)>,
    picks: Vec<String>,
}

fn draw_and_pick(r: &mut Renderer) -> Seen {
    let mut images = Vec::new();
    let mut picks = Vec::new();
    for kind in SCENES {
        let scene = scenes::build(r, kind, 0).expect("scene builds");
        let chart = Chart::new(scene.config.clone());
        for scale in [1.0f32, 2.0] {
            let image =
                scenes::export_scene(r, &chart, &scene.series, &scene.monotonic, |r, source| {
                    r.export_rgba(source, ExportOptions::panel(scale))
                        .block_on()
                })
                .expect("export");
            images.push((kind, scale, image.width, image.height, image.rgba));
        }
        if !scene.monotonic.is_empty() {
            continue;
        }
        let display = Rect {
            x: 0,
            y: 0,
            width: scenes::DOC_W,
            height: scenes::DOC_H,
        };
        let id = r
            .register_chart(scene.config.clone(), scene.series.clone())
            .expect("register");
        for i in 1..6 {
            for j in 1..6 {
                let at = [
                    scenes::DOC_W as f32 * i as f32 / 6.0,
                    scenes::DOC_H as f32 * j as f32 / 6.0,
                ];
                let request = GpuPickRequest::new(at, display, 1.0, 6.0);
                let picked = r
                    .shown(id, &request)
                    .chart_mut(id)
                    .expect("chart")
                    .pick(request)
                    .expect("pick")
                    .resolve()
                    .block_on()
                    .expect("pick result");
                picks.push(format!("{kind:?} {at:?}: {picked:?}"));
            }
        }
        r.chart_mut(id).expect("chart").remove().expect("remove");
    }
    Seen { images, picks }
}

fn seen(gpu: RendererDevice) -> Seen {
    let mut r = Renderer::try_new(gpu, wgpu::TextureFormat::Rgba8Unorm, POOL_BYTES)
        .expect("required GPU test: renderer initialization failed");
    draw_and_pick(&mut r)
}

/// The differences between two runs: per image, how many bytes differ and
/// by how much at most; and every pick that differs.
fn differences(got: &Seen, want: &Seen) -> (Vec<(usize, usize, u8)>, Vec<String>) {
    assert_eq!(got.images.len(), want.images.len());
    let mut images = Vec::new();
    for (a, b) in got.images.iter().zip(&want.images) {
        assert_eq!((a.2, a.3), (b.2, b.3), "{:?} {}x", a.0, a.1);
        let (count, most) =
            a.4.iter()
                .zip(&b.4)
                .filter(|(x, y)| x != y)
                .fold((0usize, 0u8), |(n, m), (x, y)| {
                    (n + 1, m.max(x.abs_diff(*y)))
                });
        images.push((a.4.len(), count, most));
    }
    let picks = got
        .picks
        .iter()
        .zip(&want.picks)
        .filter(|(a, b)| a != b)
        .map(|(a, b)| format!("{a} / without: {b}"))
        .collect();
    (images, picks)
}

fn report(what: &str, got: &Seen, want: &Seen) -> (Vec<(usize, usize, u8)>, Vec<String>) {
    let (images, picks) = differences(got, want);
    for ((len, count, most), seen) in images.iter().zip(&got.images) {
        if *count > 0 {
            eprintln!(
                "DXIL_COMPARE {what}: {:?} at {}x: {count} of {len} bytes, by up to {most}",
                seen.0, seen.1
            );
        }
    }
    for pick in &picks {
        eprintln!("DXIL_COMPARE {what}: pick {pick}");
    }
    (images, picks)
}

/// Byte for byte the same pictures and the same picks.
fn assert_same(what: &str, got: &Seen, want: &Seen) {
    let (images, picks) = report(what, got, want);
    let differ = images.iter().filter(|i| i.1 > 0).count() + picks.len();
    assert_eq!(differ, 0, "{what}: {differ} differences");
}

/// `figgy-dxil build` on `sources`: the pack's bytes, kept for the
/// process (`with_dxil_pack` borrows them).
fn build_pack(sources: &[u8]) -> &'static [u8] {
    build_pack_with(sources, &[])
}

/// [`build_pack`] with more `figgy-dxil build` arguments.
fn build_pack_with(sources: &[u8], more: &[&str]) -> &'static [u8] {
    let tool = std::env::var_os("FIGGY_DXIL_TOOL").expect("FIGGY_DXIL_TOOL: the built figgy-dxil");
    let dxc = std::path::Path::new(
        &std::env::var_os("FIGGY_TEST_DXC_DIR").expect("FIGGY_TEST_DXC_DIR: DXC"),
    )
    .join("dxc.exe");
    let dir = std::env::temp_dir().join(format!("figgy-dxil-pack-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (input, output) = (dir.join("scenes.dxilsrc"), dir.join("scenes.dxilpack"));
    std::fs::write(&input, sources).unwrap();
    let status = std::process::Command::new(tool)
        .arg("build")
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .arg("--dxc")
        .arg(&dxc)
        .args(more)
        .status()
        .expect("figgy-dxil runs");
    assert!(status.success(), "figgy-dxil build failed");
    let pack = std::fs::read(&output).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Vec::leak(pack)
}

/// FNV-1a 64, the pack's per-entry checksum.
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

/// The index of a pack: (entry offset, blob offset, blob length) per entry.
fn index(pack: &[u8]) -> Vec<(usize, usize, usize)> {
    let mut at = 12;
    let u32_at = |at: usize| u32::from_le_bytes(pack[at..at + 4].try_into().unwrap()) as usize;
    for _ in 0..2 {
        at += 4 + u32_at(at);
    }
    at += 4;
    for _ in 0..2 {
        at += 4 + u32_at(at);
    }
    let count = u32_at(at);
    at += 4;
    (0..count)
        .map(|i| {
            let e = at + i * 52;
            (e, u32_at(e + 36), u32_at(e + 40))
        })
        .collect()
}

#[test]
fn a_dxil_pack_draws_and_picks_the_same() {
    let gpu = bundle(true);
    let backend = gpu.device().adapter_info().backend;
    let started = std::time::Instant::now();
    let without = seen(gpu.clone());
    let without_time = started.elapsed();
    let sources = renderer::dxil_sources(|| {
        seen(gpu.clone());
    });
    if backend != wgpu::Backend::Dx12 {
        // No DXIL here: a pack is never loaded, whatever its bytes.
        let bytes: &'static [u8] = Vec::leak(sources);
        let before = renderer::dxil_pack_stats();
        assert_same(
            "a pack off DX12",
            &seen(gpu.clone().with_dxil_pack(bytes)),
            &without,
        );
        assert_eq!(renderer::dxil_pack_stats(), before);
        return;
    }
    assert!(
        gpu.device()
            .features()
            .contains(wgpu::Features::PASSTHROUGH_SHADERS),
        "figgy's DX12 device asks for PASSTHROUGH_SHADERS"
    );
    let pack = build_pack(&sources);

    // The pack in use: the same pictures and picks, stages from the pack,
    // none refused, and the tables do not grow when the same scenes are
    // drawn again.
    let (found, missing, refused) = renderer::dxil_pack_stats();
    let packed = gpu.clone().with_dxil_pack(pack);
    let mut r = Renderer::try_new(packed.clone(), wgpu::TextureFormat::Rgba8Unorm, POOL_BYTES)
        .expect("renderer");
    let started = std::time::Instant::now();
    let first = draw_and_pick(&mut r);
    let with_time = started.elapsed();
    // Not asserted: the time a first draw of the scenes takes, pipelines
    // compiled from WGSL against created from the pack.
    eprintln!("DXIL_TIME without a pack {without_time:?}, with the pack {with_time:?}");
    let stats = renderer::dxil_pack_stats();
    let (found, missing, refused) = (stats.0 - found, stats.1 - missing, stats.2 - refused);
    let tables = renderer::dxil_pack_table_sizes(packed.device());
    eprintln!(
        "DXIL_PACK {} bytes, found {found}, missing {missing}, refused {refused}, tables {tables:?}",
        pack.len()
    );
    assert_same("with the pack", &first, &without);
    assert!(found > 0, "no stage came from the pack");
    assert_eq!(missing, 0, "stages the recording did not hold");
    assert_eq!(refused, 0, "D3D12 refused DXIL from the pack");
    assert_same("drawn again", &draw_and_pick(&mut r), &without);
    // Drawing the same scenes again makes no new shader module. A chart
    // registered again makes some of its bind group and pipeline layouts
    // again (on WARP 4 and 10 per pass); those tables start again empty
    // when full (`TABLE_RESTART`, `dxil_pack::runtime`).
    let again = renderer::dxil_pack_table_sizes(packed.device());
    eprintln!("DXIL_TABLES first {tables:?}, again {again:?}");
    assert_eq!(again.map(|t| t.0), tables.map(|t| t.0), "new modules");
    drop(r);
    drop(packed);
    assert_eq!(renderer::dxil_pack_table_sizes(gpu.device()), None);

    // On a device left at its highest shader model, wgpu-hal compiles the
    // same HLSL for that model, and DXC's code for it can round differently
    // from the pack's (6.0) in antialiased edge pixels. Pinned: picks are
    // the same, and at most one byte in ten thousand of a picture differs,
    // by at most 2. Measured on WARP: the vector field, 10 and 33 bytes, by
    // 1; every other scene the same.
    let highest = bundle(false);
    let without_highest = seen(highest.clone());
    let with_highest = seen(highest.with_dxil_pack(pack));
    let (images, picks) = report("highest model", &with_highest, &without_highest);
    assert!(picks.is_empty(), "picks differ at the highest model");
    for (len, count, most) in images {
        assert!(
            count * 10_000 <= len && most <= 2,
            "{count} of {len} bytes, by {most}"
        );
    }

    // A pack for another release: not loaded.
    let mut foreign = pack.to_vec();
    let at = 12 + 4;
    foreign[at] ^= 0x01;
    let foreign: &'static [u8] = Vec::leak(foreign);
    let before = renderer::dxil_pack_stats();
    assert_same(
        "a foreign pack",
        &seen(gpu.clone().with_dxil_pack(foreign)),
        &without,
    );
    assert_eq!(
        renderer::dxil_pack_stats().0,
        before.0,
        "nothing from a foreign pack"
    );

    // Every blob damaged (checksum off): every entry skipped.
    let mut damaged = pack.to_vec();
    for (_, offset, len) in index(pack) {
        damaged[offset + len / 2] ^= 0xff;
    }
    let damaged: &'static [u8] = Vec::leak(damaged);
    let before = renderer::dxil_pack_stats();
    assert_same(
        "a damaged pack",
        &seen(gpu.clone().with_dxil_pack(damaged)),
        &without,
    );
    assert_eq!(
        renderer::dxil_pack_stats().0,
        before.0,
        "nothing from damaged entries"
    );

    // DXIL D3D12 refuses, with a matching checksum: each pipeline is
    // refused and compiles from WGSL.
    let mut refused = pack.to_vec();
    for (entry, offset, len) in index(pack) {
        refused[offset + len / 2] ^= 0xff;
        let sum = checksum(&refused[offset..offset + len]);
        refused[entry + 44..entry + 52].copy_from_slice(&sum.to_le_bytes());
    }
    let refused: &'static [u8] = Vec::leak(refused);
    let before = renderer::dxil_pack_stats();
    // An uncaptured device error would fail an export or pick above.
    assert_same(
        "refused DXIL",
        &seen(gpu.clone().with_dxil_pack(refused)),
        &without,
    );
    let after = renderer::dxil_pack_stats();
    assert!(after.2 > before.2, "D3D12 accepted damaged DXIL");
}

/// Not run by default (`--ignored`): how long a first start takes, with
/// and without a pack. Each run opens a new device (wgpu-hal keeps the
/// DXIL it compiles per device, in memory) and prepares every figgy
/// pipeline (`prewarm_all`). With the pack, the HLSL and DXC steps are
/// skipped; the driver's own step from DXIL to machine code is not. The
/// pack is built with one DXC job, so `figgy-dxil` prints the DXC time of
/// the same stages, one after another, for comparison.
#[test]
#[ignore = "a measurement; run on DX12 with --ignored --nocapture"]
fn first_start_time_with_and_without_a_pack() {
    let prewarm = |gpu: RendererDevice| {
        let started = std::time::Instant::now();
        let mut r =
            Renderer::try_new(gpu, wgpu::TextureFormat::Rgba8Unorm, POOL_BYTES).expect("renderer");
        r.prewarm_all_blocking(renderer::PrewarmOptions::new())
            .expect("prewarm");
        started.elapsed()
    };
    let recorder = bundle(false);
    assert_eq!(
        recorder.device().adapter_info().backend,
        wgpu::Backend::Dx12
    );
    let sources = renderer::dxil_sources(|| {
        prewarm(recorder.clone());
    });
    drop(recorder);
    let pack = build_pack_with(&sources, &["--jobs", "1"]);
    for round in 1..=2 {
        let without = prewarm(bundle(false));
        let before = renderer::dxil_pack_stats();
        let with = prewarm(bundle(false).with_dxil_pack(pack));
        let after = renderer::dxil_pack_stats();
        eprintln!(
            "DXIL_FIRST_START round {round}: without a pack {without:?}, with {with:?} \
             ({} stages from the pack, {} missing, {} refused)",
            after.0 - before.0,
            after.1 - before.1,
            after.2 - before.2
        );
    }
}

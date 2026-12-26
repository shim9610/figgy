//! First-frame, later-frame and first-pick measurements of the radial
//! chart (#615), recorded in `ci/shader-compilation.md`. Run one scene per
//! process, so every run compiles from nothing, with Mesa's shader cache
//! off:
//!
//! ```sh
//! for run in 1 2 3; do
//!   MESA_SHADER_CACHE_DISABLE=true FIGGY_MEASURE_SCENE=pie \
//!     cargo test --release -p figgy-renderer --test radial_measure -- --ignored --nocapture
//! done
//! ```
//!
//! `pie` is a pie of six slices with outside labels, a title and the floor
//! shadow; `donut` the same slices as a donut with inside labels. Each is
//! drawn at 480 × 360 logical pixels and 1x: the first and a later export,
//! then the first GPU pick of a prepared frame.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/gpu.rs"]
mod test_gpu;

use renderer::{
    Color, RadialChart, RadialKind, RadialLabels, RadialSlice, RadialStyle, Renderer,
    RendererDevice,
};

const SIZE: (u32, u32) = (480, 360);

fn scene(name: &str) -> RadialChart {
    let colors = [
        Color::new(0.85, 0.25, 0.2, 1.0),
        Color::new(0.2, 0.45, 0.85, 1.0),
        Color::new(0.3, 0.7, 0.35, 1.0),
        Color::new(0.95, 0.7, 0.2, 1.0),
        Color::new(0.55, 0.35, 0.75, 1.0),
        Color::new(0.3, 0.75, 0.8, 1.0),
    ];
    let slices = ["North", "East", "South", "West", "Centre", "Other"]
        .iter()
        .zip(colors)
        .enumerate()
        .map(|(i, (label, color))| RadialSlice::new(*label, 10.0 + 7.0 * i as f64, color))
        .collect();
    let mut chart = RadialChart::new()
        .with_slices(slices)
        .with_style(RadialStyle::new().with_shadow(true));
    chart = match name {
        "donut" => chart
            .with_labels(RadialLabels::Inside)
            .with_kind(RadialKind::Donut { inner_radius: 0.45 }),
        _ => chart.with_labels(RadialLabels::Outside),
    };
    chart.set_title_text("Regions");
    chart.format_labels();
    chart
}

/// The process's peak resident memory, in MiB (Linux).
fn peak_mib() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("VmHWM:"))
                .and_then(|line| line.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .map_or(f64::NAN, |kib| kib / 1024.0)
}

#[test]
#[ignore = "a measurement, run one scene per process (module docs)"]
fn first_frame_and_first_pick() {
    let name = std::env::var("FIGGY_MEASURE_SCENE").unwrap_or_else(|_| "pie".into());
    let (device, queue) = test_gpu::device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        64 * 1024,
    )
    .expect("renderer init");
    let id = r.register_radial_chart(scene(&name)).expect("radial chart");
    let export = |r: &mut Renderer| {
        test_gpu::block_on(
            r.radial_chart(id)
                .unwrap()
                .export_rgba(SIZE, renderer::ExportOptions::document(1.0)),
        )
        .unwrap()
    };
    let started = std::time::Instant::now();
    let image = export(&mut r);
    let first_frame = started.elapsed();
    let peak_after_frame = peak_mib();
    assert!(image.rgba.iter().any(|&b| b != 0));
    let started = std::time::Instant::now();
    let _ = export(&mut r);
    let later_frame = started.elapsed();
    let frame = r.radial_chart(id).unwrap().prepare(SIZE, 1.0).unwrap();
    let started = std::time::Instant::now();
    let picked = test_gpu::block_on(frame.pick([290.0, 190.0]).unwrap().resolve()).unwrap();
    let first_pick = started.elapsed();
    assert!(
        picked.is_some(),
        "the point right of the centre is on a slice"
    );
    for (module, assembled) in renderer::shader_assembly::MODULES {
        if module.starts_with("radial") {
            eprintln!(
                "MEASURE {module} module: {} WGSL bytes",
                assembled.source().len()
            );
        }
    }
    eprintln!(
        "MEASURE {name}: first frame {:.3} s, later frame {:.3} s, first pick {:.3} s, peak {:.0} MiB after the first frame, {:.0} MiB at the end",
        first_frame.as_secs_f64(),
        later_frame.as_secs_f64(),
        first_pick.as_secs_f64(),
        peak_after_frame,
        peak_mib(),
    );
}

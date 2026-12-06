//! First-frame, later-frame and first-pick measurements of the cartoon
//! series (#562) beside the molecule series and the 3D scatter at the same
//! row count, recorded in `ci/shader-compilation.md`. Run one scene per
//! process, so every run compiles from nothing, with Mesa's shader cache
//! off:
//!
//! ```sh
//! for scene in cartoon-1urn molecule-1urn scatter-1urn \
//!              cartoon-100k molecule-100k scatter-100k; do
//!   for run in 1 2 3; do
//!     MESA_SHADER_CACHE_DISABLE=true FIGGY_MEASURE_SCENE=$scene \
//!       cargo test --release -p figgy-renderer --test cartoon_measure -- --ignored --nocapture
//!   done
//! done
//! ```
//!
//! The scene is the U1A–RNA complex of PDB 1URN as a host reads it
//! (`tests/support/cartoon_scene.rs::complex`: chain A's 96 Cα rows and
//! chain P's 21 RNA rows, 117 residues), or 855 copies of it on a lattice
//! (100,035 residues). The molecule draws one atom per residue
//! with the host's bonds between consecutive residues of a chain
//! (ball-and-stick), the scatter one marker per residue.

use test_gpu::BlockOn as _;
#[path = "support/cartoon_scene.rs"]
mod cartoon_scene;
#[path = "support/gpu.rs"]
mod test_gpu;
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CartoonSeries, Chart, Config, DataRenderType, MoleculeBonds, MoleculeSeries, Renderer,
    RendererDevice, SeriesConfig, View3d,
};

fn config_for(t: &cartoon_scene::Trace) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 480,
    });
    config.legend.visible = false;
    let e = cartoon_scene::extent(t);
    let span = e.iter().map(|(lo, hi)| hi - lo).fold(0.0, f64::max) + 8.0;
    for (k, axis) in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ]
    .into_iter()
    .enumerate()
    {
        let mid = 0.5 * (e[k].0 + e[k].1);
        axis.min = mid - 0.5 * span;
        axis.max = mid + 0.5 * span;
        axis.major_spacing = span / 4.0;
    }
    config.set_view_3d(Some(View3d::default()));
    config
}

/// The host's bonds of the molecule scene: consecutive rows of one chain.
fn chain_bonds(t: &cartoon_scene::Trace) -> (Vec<f64>, Vec<f64>) {
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for i in 1..t.len() {
        if t.chain[i] == t.chain[i - 1] {
            from.push((i - 1) as f64);
            to.push(i as f64);
        }
    }
    (from, to)
}

#[test]
#[ignore = "a measurement, run one scene per process (module docs)"]
fn first_frame_and_first_pick() {
    let scene = std::env::var("FIGGY_MEASURE_SCENE").unwrap_or_else(|_| "cartoon-1urn".into());
    let (kind, size) = scene.split_once('-').expect("kind-size");
    let copies = match size {
        "1urn" => 1,
        "100k" => 855,
        other => panic!("size {other}"),
    };
    let started = std::time::Instant::now();
    let (device, queue) = test_gpu::device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        64 * 1024 * 1024,
    )
    .expect("renderer init");
    let init = started.elapsed();
    let t = cartoon_scene::lattice(copies);
    let per_copy = t.len() / copies;
    for (id, values) in [
        ("cx", &t.x),
        ("cy", &t.y),
        ("cz", &t.z),
        ("ss", &t.structure),
        ("chain", &t.chain),
    ] {
        r.add_column(id, values).unwrap();
    }
    r.add_column("el", &vec![6.0; t.len()]).unwrap();
    let (from, to) = chain_bonds(&t);
    r.add_column("from", &from).unwrap();
    r.add_column("to", &to).unwrap();
    let config = config_for(&t);
    let series = match kind {
        "cartoon" => SeriesConfig::cartoon("s", "cx", "cy", "cz", "ss").with_render_type(
            DataRenderType::Cartoon(CartoonSeries::new("ss").with_chain(Some("chain".into()))),
        ),
        "molecule" => SeriesConfig::molecule("s", "cx", "cy", "cz", "el").with_render_type(
            DataRenderType::Molecule(
                MoleculeSeries::new("el").with_bonds(Some(MoleculeBonds::new("from", "to"))),
            ),
        ),
        "scatter" => SeriesConfig::scatter("s", "cx", "cy").with_z_column(Some("cz".into())),
        other => panic!("kind {other}"),
    };
    let series = vec![series];
    // The first complete frame: the first export at 1x.
    let started = std::time::Instant::now();
    let image = r
        .export_rgba(
            renderer::ExportSource::chart(&Chart::new(config.clone()), &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let first_frame = started.elapsed();
    assert!(image.width > 0);
    // `FIGGY_MEASURE_PNG=<dir>` keeps the frame for a look.
    if let Ok(dir) = std::env::var("FIGGY_MEASURE_PNG") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{scene}.png")),
            renderer::encode_png(&image).unwrap(),
        )
        .unwrap();
    }
    // A later frame: the same export with every pipeline compiled.
    let started = std::time::Instant::now();
    r.export_rgba(
        renderer::ExportSource::chart(&Chart::new(config.clone()), &series),
        renderer::ExportOptions::panel(1.0),
    )
    .block_on()
    .unwrap();
    let later_frame = started.elapsed();
    // The first pick: picking enabled, the chart drawn on screen for its
    // ink, then the first typed pick of a residue, timed alone.
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.clone()).unwrap();
    // A strand residue of the first copy's sheet.
    let a = t.point(per_copy.min(t.len()) / 8);
    let tf = |v: f64, axis: &renderer::config::AxisOptions| (v - axis.min) / (axis.max - axis.min);
    let p = config
        .project_3d([
            tf(a[0], &config.bottom_x),
            tf(a[1], &config.left_y),
            tf(a[2], &config.right_y),
        ])
        .unwrap();
    let request =
        renderer::GpuPickRequest::new([p[0] as f32, p[1] as f32], config.chart_area.0, 1.0, 4.0);
    let chart = Chart::new(config.clone());
    let mut view = r
        .create_chart_view(&chart, config.chart_area.0, renderer::ViewOptions::new())
        .unwrap();
    r.prepare_registered(&mut [renderer::RegisteredChartDrawItem {
        chart_id: id,
        view: &mut view,
    }])
    .unwrap();
    let started = std::time::Instant::now();
    let picked = r
        .chart_mut(id)
        .unwrap()
        .pick_data(request)
        .unwrap()
        .resolve_blocking()
        .unwrap();
    let first_pick = started.elapsed();
    println!(
        "MEASURE scene={scene} rows={} init_ms={:.1} first_frame_ms={:.1} later_frame_ms={:.1} first_pick_ms={:.1}",
        t.len(),
        init.as_secs_f64() * 1e3,
        first_frame.as_secs_f64() * 1e3,
        later_frame.as_secs_f64() * 1e3,
        first_pick.as_secs_f64() * 1e3,
    );
    assert!(picked.is_some(), "the pick answers");
}

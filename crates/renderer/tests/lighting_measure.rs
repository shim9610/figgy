//! First-frame, later-frame and first-pick measurements of a 3D panel's
//! lighting (#564), each effect off and on, recorded in
//! `ci/shader-compilation.md`. Run one scene per process, so every run
//! compiles from nothing, with Mesa's shader cache off:
//!
//! ```sh
//! for kind in cartoon-1urn molecule-100k cartoon-100k; do
//!   for effect in off cue outline occlusion all; do
//!     for run in 1 2 3; do
//!       MESA_SHADER_CACHE_DISABLE=true FIGGY_MEASURE_SCENE=$kind-$effect \
//!         cargo test --release -p figgy-renderer --test lighting_measure -- --ignored --nocapture
//!     done
//!   done
//! done
//! ```
//!
//! `cartoon-1urn` is the gallery scene (`examples/cartoon_complex.rs`): the
//! U1A–RNA complex of PDB 1URN as a cartoon, with the RNA's nucleotides as
//! licorice beside it, at the gallery's camera. The 100k scenes are those
//! of `cartoon_measure.rs`: 855 copies of the complex's trace on a lattice
//! (100,035 residues), as a cartoon or as a ball-and-stick molecule of one
//! atom per residue.

use test_gpu::BlockOn as _;
#[path = "support/cartoon_scene.rs"]
mod cartoon_scene;
#[path = "support/gpu.rs"]
mod test_gpu;
use renderer::layout::{ChartArea, Rect};
use renderer::view3d::{AmbientOcclusion, DepthCue, Outline3d};
use renderer::{
    CartoonColor, CartoonSeries, CartoonStyle, Chart, Config, DataRenderType, MoleculeBonds,
    MoleculeRepresentation, MoleculeSeries, MoleculeStyle, Renderer, RendererDevice, SeriesConfig,
    View3d,
};

fn config_for(t: &cartoon_scene::Trace, view: View3d) -> Config {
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
    config.set_view_3d(Some(view));
    config
}

/// The camera with the scene's effect: `off`, one effect, or `all`.
fn view_for(effect: &str) -> View3d {
    let view = View3d::new()
        .with_azimuth_degrees(30.0)
        .with_elevation_degrees(16.0);
    let (cue, outline, occlusion) = match effect {
        "off" => (false, false, false),
        "cue" => (true, false, false),
        "outline" => (false, true, false),
        "occlusion" => (false, false, true),
        "all" => (true, true, true),
        other => panic!("effect {other}"),
    };
    view.with_depth_cue(cue.then(DepthCue::new))
        .with_outline(outline.then(Outline3d::new))
        .with_ambient_occlusion(occlusion.then(AmbientOcclusion::new))
}

#[test]
#[ignore = "a measurement, run one scene per process (module docs)"]
fn first_frame_and_first_pick() {
    let scene = std::env::var("FIGGY_MEASURE_SCENE").unwrap_or_else(|_| "cartoon-1urn-all".into());
    let mut parts = scene.splitn(3, '-');
    let (kind, size, effect) = (
        parts.next().unwrap(),
        parts.next().expect("kind-size-effect"),
        parts.next().expect("kind-size-effect"),
    );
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
    let (t, bases) = if copies == 1 {
        let (t, bases) = cartoon_scene::complex();
        (t, Some(bases))
    } else {
        (cartoon_scene::lattice(copies), None)
    };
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
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for i in 1..t.len() {
        if t.chain[i] == t.chain[i - 1] {
            from.push((i - 1) as f64);
            to.push(i as f64);
        }
    }
    r.add_column("from", &from).unwrap();
    r.add_column("to", &to).unwrap();
    let config = config_for(&t, view_for(effect));
    let cartoon = SeriesConfig::cartoon("s", "cx", "cy", "cz", "ss").with_render_type(
        DataRenderType::Cartoon(
            CartoonSeries::new("ss")
                .with_chain(Some("chain".into()))
                .with_style(Some(
                    CartoonStyle::new()
                        .with_color(CartoonColor::Structure)
                        .with_material(renderer::Material::Ceramic),
                )),
        ),
    );
    let mut series = match kind {
        "cartoon" => vec![cartoon],
        "molecule" => vec![
            SeriesConfig::molecule("s", "cx", "cy", "cz", "el").with_render_type(
                DataRenderType::Molecule(
                    MoleculeSeries::new("el").with_bonds(Some(MoleculeBonds::new("from", "to"))),
                ),
            ),
        ],
        other => panic!("kind {other}"),
    };
    // The gallery scene's nucleotides, as licorice.
    if let Some(bases) = bases {
        for (id, values) in [
            ("bx", bases.x.clone()),
            ("by", bases.y.clone()),
            ("bz", bases.z.clone()),
            ("bel", bases.element.clone()),
            ("bfrom", bases.from.iter().map(|v| f64::from(*v)).collect()),
            ("bto", bases.to.iter().map(|v| f64::from(*v)).collect()),
        ] {
            r.add_column(id, &values).unwrap();
        }
        series.push(
            SeriesConfig::molecule("bases", "bx", "by", "bz", "bel").with_render_type(
                DataRenderType::Molecule(
                    MoleculeSeries::new("bel")
                        .with_bonds(Some(MoleculeBonds::new("bfrom", "bto")))
                        .with_style(Some(
                            MoleculeStyle::new()
                                .with_representation(MoleculeRepresentation::Licorice),
                        )),
                ),
            ),
        );
    }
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
    // ink (and its lit composite), then the first typed pick of a residue,
    // timed alone.
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.clone()).unwrap();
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

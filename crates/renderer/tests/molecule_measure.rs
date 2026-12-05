//! First-frame and first-pick measurements of the molecule series (#560)
//! beside the 3D scatter of the same point count, recorded in
//! `ci/shader-compilation.md`. Run one scene per process, so every run
//! compiles from nothing, with Mesa's shader cache off:
//!
//! ```sh
//! for scene in molecule-500 scatter-500 molecule-100k scatter-100k; do
//!   for run in 1 2 3; do
//!     MESA_SHADER_CACHE_DISABLE=true FIGGY_MEASURE_SCENE=$scene \
//!       cargo test --release -p figgy-renderer --test molecule_measure -- --ignored --nocapture
//!   done
//! done
//! ```
//!
//! The scene is a synthetic B-DNA dodecamer shaped like PDB 1BNA (two
//! strands of twelve nucleotides, 486 atoms with the waters left out), or
//! 206 copies of it on a lattice (100,116 atoms). The bonds are the host's:
//! the helper joins atoms closer than 1.9 Å, as a host's file reader
//! would; the renderer infers none.

use test_gpu::BlockOn as _;
#[path = "support/gpu.rs"]
mod test_gpu;
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Config, DataRenderType, MoleculeBonds, MoleculeSeries, Renderer, RendererDevice,
    SeriesConfig, View3d,
};

/// One nucleotide's atoms in its own frame: (element, radius from the helix
/// axis in Å, angle offset in degrees, height offset in Å). The backbone
/// sits near 9 Å, the sugar near 7 Å and the base reaches in towards the
/// axis, as in B-DNA.
const NUCLEOTIDE: [(f64, f64, f64, f64); 20] = [
    (15.0, 8.9, 0.0, 0.0),
    (8.0, 9.9, -6.0, 0.6),
    (8.0, 9.6, 7.0, -0.6),
    (8.0, 8.6, -8.0, -1.0),
    (6.0, 8.3, -16.0, -1.5),
    (6.0, 7.6, -22.0, -1.0),
    (8.0, 7.0, -14.0, -0.6),
    (6.0, 6.6, -28.0, -0.4),
    (8.0, 6.8, -36.0, -1.4),
    (6.0, 5.8, -20.0, 0.2),
    (6.0, 5.6, -10.0, 0.4),
    (7.0, 4.6, -12.0, 0.3),
    (6.0, 3.6, -20.0, 0.3),
    (7.0, 2.8, -10.0, 0.3),
    (6.0, 3.2, 6.0, 0.3),
    (6.0, 4.3, 12.0, 0.3),
    (8.0, 2.4, -32.0, 0.3),
    (7.0, 1.8, 18.0, 0.3),
    (6.0, 4.8, -2.0, 0.3),
    (8.0, 5.3, 24.0, 0.3),
];

/// The atoms (x, y, z in Å and atomic number) of `copies` dodecamers, the
/// k-th shifted by 30 Å steps on a square lattice.
fn dna(copies: usize) -> (Vec<[f64; 3]>, Vec<f64>) {
    let per_copy = 24 * NUCLEOTIDE.len() + 6;
    let side = (copies as f64).sqrt().ceil() as usize;
    let mut atoms = Vec::with_capacity(copies * per_copy);
    let mut elements = Vec::with_capacity(copies * per_copy);
    for copy in 0..copies {
        let (ox, oy) = ((copy % side) as f64 * 30.0, (copy / side) as f64 * 30.0);
        for strand in 0..2 {
            for n in 0..12 {
                let step = n as f64;
                let twist = (36.0 * step + if strand == 1 { 180.0 } else { 0.0 }).to_radians();
                let rise = 3.38 * step;
                for &(element, r, angle, dz) in &NUCLEOTIDE {
                    let a = twist + angle.to_radians() * if strand == 1 { -1.0 } else { 1.0 };
                    atoms.push([ox + r * a.cos(), oy + r * a.sin(), rise + dz]);
                    elements.push(element);
                }
            }
        }
        // Six ions along the groove, as 1BNA's few non-water heteroatoms.
        for k in 0..6 {
            let a = (60.0 * k as f64).to_radians();
            atoms.push([ox + 11.0 * a.cos(), oy + 11.0 * a.sin(), 6.0 * k as f64]);
            elements.push(11.0);
        }
    }
    (atoms, elements)
}

/// The host's bonds: every pair of atoms of one copy closer than 1.9 Å.
fn bonds(atoms: &[[f64; 3]], per_copy: usize) -> (Vec<u32>, Vec<u32>) {
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for start in (0..atoms.len()).step_by(per_copy) {
        let end = (start + per_copy).min(atoms.len());
        for i in start..end {
            for j in i + 1..end {
                let d = (0..3)
                    .map(|k| (atoms[i][k] - atoms[j][k]).powi(2))
                    .sum::<f64>();
                if d < 1.9 * 1.9 {
                    from.push(i as u32);
                    to.push(j as u32);
                }
            }
        }
    }
    (from, to)
}

fn config_for(atoms: &[[f64; 3]]) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 480,
    });
    config.legend.visible = false;
    let extent = |k: usize| {
        atoms
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), a| {
                (lo.min(a[k]), hi.max(a[k]))
            })
    };
    // One span on every axis, so the molecule keeps its shape.
    let spans: Vec<(f64, f64)> = (0..3).map(extent).collect();
    let span = spans.iter().map(|(lo, hi)| hi - lo).fold(0.0, f64::max) + 4.0;
    for (axis, (lo, hi)) in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ]
    .into_iter()
    .zip(spans)
    {
        let mid = 0.5 * (lo + hi);
        axis.min = mid - 0.5 * span;
        axis.max = mid + 0.5 * span;
        axis.major_spacing = span / 4.0;
    }
    config.set_view_3d(Some(View3d::default()));
    config
}

#[test]
#[ignore = "a measurement, run one scene per process (module docs)"]
fn first_frame_and_first_pick() {
    let scene = std::env::var("FIGGY_MEASURE_SCENE").unwrap_or_else(|_| "molecule-500".into());
    let (kind, size) = scene.split_once('-').expect("kind-size");
    let copies = match size {
        "500" => 1,
        "100k" => 206,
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
    let (atoms, elements) = dna(copies);
    let per_copy = atoms.len() / copies;
    for (k, id) in ["ax", "ay", "az"].into_iter().enumerate() {
        r.add_column(id, &atoms.iter().map(|a| a[k]).collect::<Vec<f64>>())
            .unwrap();
    }
    r.add_column("el", &elements).unwrap();
    let (from, to) = bonds(&atoms, per_copy);
    r.add_column("from", &from).unwrap();
    r.add_column("to", &to).unwrap();
    let config = config_for(&atoms);
    let series = match kind {
        "molecule" => SeriesConfig::new(
            "s",
            "ax",
            "ay",
            DataRenderType::Molecule(
                MoleculeSeries::new("el").with_bonds(Some(MoleculeBonds::new("from", "to"))),
            ),
        )
        .with_z_column(Some("az".into())),
        "scatter" => SeriesConfig::scatter("s", "ax", "ay").with_z_column(Some("az".into())),
        "spacefill" => SeriesConfig::new(
            "s",
            "ax",
            "ay",
            DataRenderType::Molecule(
                MoleculeSeries::new("el").with_style(Some(
                    renderer::MoleculeStyle::new()
                        .with_representation(renderer::MoleculeRepresentation::Spacefill),
                )),
            ),
        )
        .with_z_column(Some("az".into())),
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
    // ink, then the first typed pick of an atom, timed alone.
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.clone()).unwrap();
    let a = atoms[per_copy / 2];
    let t = |v: f64, axis: &renderer::config::AxisOptions| (v - axis.min) / (axis.max - axis.min);
    let p = config
        .project_3d([
            t(a[0], &config.bottom_x),
            t(a[1], &config.left_y),
            t(a[2], &config.right_y),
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
    assert!(picked.is_some(), "the pick answers");
    println!(
        "MEASURE scene={scene} atoms={} bonds={} init_ms={:.1} first_frame_ms={:.1} later_frame_ms={:.1} first_pick_ms={:.1}",
        atoms.len(),
        from.len(),
        init.as_secs_f64() * 1e3,
        first_frame.as_secs_f64() * 1e3,
        later_frame.as_secs_f64() * 1e3,
        first_pick.as_secs_f64() * 1e3,
    );
}

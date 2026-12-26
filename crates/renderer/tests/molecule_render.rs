//! Molecules on a 3D chart (#560) through the public renderer API: atoms as
//! sphere impostors and the host's bonds as cylinder impostors, the three
//! representations and the colour modes, the depth they write, the export
//! at 1x and 2x, picks, `step_selection`, the picked highlight and the
//! registration rules.
//!
//! House pattern (as `surface_render.rs`): one process-wide device, a
//! renderer per test, assertions on the pixel an atom lands on through
//! `Config::project_3d`.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{pixel_at_polar as pixel, renderer_bgra as renderer, save, show_for_pick};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, Config, DataRenderType, DataSelectionsConfig, MoleculeBonds, MoleculeColor,
    MoleculeRepresentation, MoleculeSeries, MoleculeStyle, PickedDataRef, RasterImage, Renderer,
    SeriesConfig, View3d,
};

const WIDTH: u32 = 520;
const HEIGHT: u32 = 440;

/// A small molecule in a 10 Å box: a water and a methane, with bonds.
/// Atom rows: 0 O, 1 H, 2 H, 3 C, 4..8 H.
struct Scene {
    atoms: Vec<[f64; 3]>,
    elements: Vec<f64>,
    bonds: Vec<[u32; 2]>,
}

fn scene() -> Scene {
    let atoms = vec![
        [3.0, 5.0, 5.0],
        [3.76, 5.59, 5.0],
        [2.24, 5.59, 5.0],
        [7.0, 5.0, 5.0],
        [7.63, 5.63, 5.63],
        [6.37, 4.37, 5.63],
        [6.37, 5.63, 4.37],
        [7.63, 4.37, 4.37],
    ];
    let elements = vec![8.0, 1.0, 1.0, 6.0, 1.0, 1.0, 1.0, 1.0];
    let bonds = vec![[0, 1], [0, 2], [3, 4], [3, 5], [3, 6], [3, 7]];
    Scene {
        atoms,
        elements,
        bonds,
    }
}

fn upload(r: &mut Renderer, scene: &Scene) {
    let column = |k: usize| scene.atoms.iter().map(|a| a[k]).collect::<Vec<f64>>();
    for (id, values) in [
        ("ax", column(0)),
        ("ay", column(1)),
        ("az", column(2)),
        ("el", scene.elements.clone()),
        (
            "from",
            scene.bonds.iter().map(|b| f64::from(b[0])).collect(),
        ),
        ("to", scene.bonds.iter().map(|b| f64::from(b[1])).collect()),
    ] {
        let _ = r.remove_column(id);
        r.add_column(id, &values).unwrap();
    }
}

fn molecule(style: MoleculeStyle) -> SeriesConfig {
    SeriesConfig::new(
        "mol",
        "ax",
        "ay",
        DataRenderType::Molecule(
            MoleculeSeries::new("el")
                .with_bonds(Some(MoleculeBonds::new("from", "to")))
                .with_style(Some(style)),
        ),
    )
    .with_z_column(Some("az".into()))
}

/// A 3D chart over the 10 Å box, every axis 0..10.
fn chart_3d() -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.min = 0.0;
        axis.max = 10.0;
        axis.major_spacing = 2.5;
    }
    config.set_view_3d(Some(View3d::default()));
    config
}

fn export(r: &mut Renderer, config: &Config, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(&Chart::new(config.clone()), series),
        renderer::ExportOptions::panel(scale),
    )
    .block_on()
    .unwrap()
}

fn at(config: &Config, p: [f64; 3]) -> (f64, f64) {
    let q = config
        .project_3d([p[0] / 10.0, p[1] / 10.0, p[2] / 10.0])
        .unwrap();
    (q[0], q[1])
}

fn is_oxygen_red(p: [u8; 4]) -> bool {
    p[0] > 150 && p[1] < 90 && p[2] < 90
}

fn is_carbon_grey(p: [u8; 4]) -> bool {
    let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
    (60..220).contains(&r) && (r - g).abs() < 20 && (r - b).abs() < 20
}

#[test]
fn ball_and_stick_draws_atoms_in_their_element_colours() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    let config = chart_3d();
    let series = vec![molecule(MoleculeStyle::new())];
    let img = export(&mut r, &config, &series, 1.0);
    save("molecule_ball_and_stick", &img);
    let o = pixel(&img, at(&config, scene.atoms[0]));
    assert!(is_oxygen_red(o), "oxygen {o:?}");
    let c = pixel(&img, at(&config, scene.atoms[3]));
    assert!(is_carbon_grey(c), "carbon {c:?}");
}

/// The chart zoomed onto the molecules: every axis `1.5..8.5`.
fn close_chart() -> Config {
    let mut config = chart_3d();
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.min = 1.5;
        axis.max = 8.5;
    }
    config
}

fn at_in(config: &Config, p: [f64; 3]) -> (f64, f64) {
    let t = |v: f64, axis: &renderer::config::AxisOptions| (v - axis.min) / (axis.max - axis.min);
    let q = config
        .project_3d([
            t(p[0], &config.bottom_x),
            t(p[1], &config.left_y),
            t(p[2], &config.right_y),
        ])
        .unwrap();
    (q[0], q[1])
}

fn lerp(a: [f64; 3], b: [f64; 3], f: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * f,
        a[1] + (b[1] - a[1]) * f,
        a[2] + (b[2] - a[2]) * f,
    ]
}

/// The pixels `img` differs from `base` in.
fn changed(img: &RasterImage, base: &RasterImage) -> usize {
    img.rgba
        .chunks_exact(4)
        .zip(base.rgba.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count()
}

#[test]
fn the_representations_size_atoms_and_bonds() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    let config = close_chart();
    let empty = export(&mut r, &config, &[], 1.0);
    let ink = |r: &mut Renderer, rep: MoleculeRepresentation| {
        let series = vec![molecule(MoleculeStyle::new().with_representation(rep))];
        let img = export(r, &config, &series, 1.0);
        save(&format!("molecule_{rep:?}"), &img);
        (changed(&img, &empty), img)
    };
    let (ball, ball_img) = ink(&mut r, MoleculeRepresentation::BallAndStick);
    let (space, _) = ink(&mut r, MoleculeRepresentation::Spacefill);
    let (licorice, licorice_img) = ink(&mut r, MoleculeRepresentation::Licorice);
    assert!(
        space > 3 * ball,
        "spacefill {space} vs ball-and-stick {ball}"
    );
    assert!(
        licorice < ball,
        "licorice {licorice} vs ball-and-stick {ball}"
    );
    // A C–H bond past the carbon's ball is drawn, in the carbon's half
    // colour; in licorice too.
    let on_bond = at_in(&config, lerp(scene.atoms[3], scene.atoms[5], 0.45));
    for (name, img) in [("ball", &ball_img), ("licorice", &licorice_img)] {
        let p = pixel(img, on_bond);
        assert!(is_carbon_grey(p), "{name}: C–H bond near C {p:?}");
    }
}

#[test]
fn colour_modes_colour_the_atoms() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    r.add_column("chain", &vec![1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 2.0])
        .unwrap();
    r.add_column("v", &vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0])
        .unwrap();
    let mut config = close_chart();
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = renderer::ColorMap::Custom {
        stops: vec![Color::from_rgb8(0, 0, 255), Color::from_rgb8(0, 255, 0)],
    };
    bar.axis.min = 0.0;
    bar.axis.max = 1.0;
    config.colorbar = Some(bar);
    let with = |color: MoleculeColor| {
        let mut series = molecule(MoleculeStyle::new().with_color(color));
        if let DataRenderType::Molecule(m) = &mut series.render_type {
            m.chain = Some("chain".into());
            m.value = Some("v".into());
        }
        series
    };
    let o = at_in(&config, scene.atoms[0]);
    let c = at_in(&config, scene.atoms[3]);
    // Uniform: one colour.
    let img = export(
        &mut r,
        &config,
        &[with(MoleculeColor::Uniform(Color::from_rgb8(0, 160, 0)))],
        1.0,
    );
    for p in [pixel(&img, o), pixel(&img, c)] {
        assert!(p[1] > 100 && p[0] < 80 && p[2] < 80, "uniform green {p:?}");
    }
    // Value: the colourbar's ends.
    let img = export(&mut r, &config, &[with(MoleculeColor::Value)], 1.0);
    let (po, pc) = (pixel(&img, o), pixel(&img, c));
    assert!(po[2] > 120 && po[1] < 80, "value 0 is blue {po:?}");
    assert!(pc[1] > 120 && pc[2] < 80, "value 1 is green {pc:?}");
    // Chain: one colour per chain, different between them.
    let img = export(&mut r, &config, &[with(MoleculeColor::Chain)], 1.0);
    let (po, pc) = (pixel(&img, o), pixel(&img, c));
    let diff: i32 = (0..3)
        .map(|k| (i32::from(po[k]) - i32::from(pc[k])).abs())
        .sum();
    assert!(diff > 60, "chains differ: {po:?} {pc:?}");
}

#[test]
fn the_2x_export_draws_the_1x_molecule() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    let config = close_chart();
    let series = vec![molecule(MoleculeStyle::new())];
    let one = export(&mut r, &config, &series, 1.0);
    let two = export(&mut r, &config, &series, 2.0);
    save("molecule_2x", &two);
    assert_eq!((two.width, two.height), (2 * one.width, 2 * one.height));
    for atom in [0, 3] {
        let (x, y) = at_in(&config, scene.atoms[atom]);
        let a = pixel(&one, (x, y));
        let b = pixel(&two, (2.0 * x, 2.0 * y));
        for k in 0..3 {
            assert!(
                (i32::from(a[k]) - i32::from(b[k])).abs() < 40,
                "atom {atom}: 1x {a:?} 2x {b:?}"
            );
        }
    }
}

/// The impostors write the depth of each hit: a 3D marker inside an
/// oxygen's space-filling sphere is hidden, and shows without the sphere.
#[test]
fn atoms_are_depth_tested_against_other_3d_series() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    let config = close_chart();
    let o = scene.atoms[0];
    r.add_column("mx", &vec![o[0]]).unwrap();
    r.add_column("my", &vec![o[1]]).unwrap();
    r.add_column("mz", &vec![o[2]]).unwrap();
    let mut marker = harness::markers("m", "mx", "my", Color::from_rgb8(0, 0, 255));
    marker.z_column = Some("mz".into());
    let spacefill =
        molecule(MoleculeStyle::new().with_representation(MoleculeRepresentation::Spacefill));
    let blue = |p: [u8; 4]| p[2] > 150 && p[0] < 100;
    let centre = at_in(&config, o);
    // Drawn before and after the molecule: the depth decides, not the order.
    for series in [
        vec![spacefill.clone(), marker.clone()],
        vec![marker.clone(), spacefill.clone()],
    ] {
        let img = export(&mut r, &config, &series, 1.0);
        save("molecule_depth", &img);
        assert!(!blue(pixel(&img, centre)), "hidden inside the sphere");
        assert!(is_oxygen_red(pixel(&img, centre)));
    }
    let img = export(&mut r, &config, &[marker], 1.0);
    assert!(blue(pixel(&img, centre)), "shown without the sphere");
}

fn request(config: &Config, at: (f64, f64)) -> renderer::GpuPickRequest {
    renderer::GpuPickRequest::new([at.0 as f32, at.1 as f32], config.chart_area.0, 1.0, 2.0)
}

/// Hover and click: the point pick answers the atom under the cursor, the
/// typed pick the atom or the bond, each by its row.
#[test]
fn atoms_and_bonds_pick_by_their_rows() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let config = close_chart();
    let id = r
        .register_chart(config.clone(), vec![molecule(MoleculeStyle::new())])
        .unwrap();
    let typed = |r: &mut Renderer, at: (f64, f64)| {
        let request = request(&config, at);
        show_for_pick(r, id, &request);
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve_blocking()
            .unwrap()
    };
    for atom in [0, 3] {
        let at = at_in(&config, scene.atoms[atom]);
        match typed(&mut r, at) {
            Some(renderer::PickedData::Point { point_index, .. }) => {
                assert_eq!(point_index, atom)
            }
            other => panic!("atom {atom}: {other:?}"),
        }
        let request = request(&config, at);
        let hit = r
            .chart_mut(id)
            .unwrap()
            .pick(request)
            .unwrap()
            .resolve_blocking()
            .unwrap()
            .expect("hover hits the atom");
        assert_eq!((hit.series_id.as_str(), hit.point_index), ("mol", atom));
    }
    // The C–H bond (row 3, atoms 3 and 5), past the carbon's ball.
    let on_bond = at_in(&config, lerp(scene.atoms[3], scene.atoms[5], 0.55));
    match typed(&mut r, on_bond) {
        Some(renderer::PickedData::MoleculeBond { bond_index, .. }) => assert_eq!(bond_index, 3),
        other => panic!("bond: {other:?}"),
    }
    // Away from the molecule: no hit.
    let request = request(&config, (5.0, 5.0));
    show_for_pick(&mut r, id, &request);
    assert_eq!(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve_blocking()
            .unwrap(),
        None
    );
}

/// The picked atom and the picked bond are highlighted in the live slot,
/// and `step_selection` walks the atoms and the bonds.
#[test]
fn the_picked_atom_and_bond_are_highlighted_and_step() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    let config = close_chart();
    let series = vec![molecule(MoleculeStyle::new())];
    let plain = export(&mut r, &config, &series, 1.0);
    let select = |picked: PickedDataRef| {
        let mut config = config.clone();
        config.picked_data = Some(DataSelectionsConfig::new().with_refs(vec![picked]));
        config
    };
    let atom = select(PickedDataRef::Point {
        source_id: None,
        series_id: "mol".into(),
        point_index: 3,
    });
    let img = export(&mut r, &atom, &series, 1.0);
    save("molecule_picked_atom", &img);
    let c = at_in(&config, scene.atoms[3]);
    let near = |img: &RasterImage, centre: (f64, f64)| {
        let mut n = 0;
        for dy in -14..=14 {
            for dx in -14..=14 {
                let p = (centre.0 + f64::from(dx), centre.1 + f64::from(dy));
                if pixel(img, p) != pixel(&plain, p) {
                    n += 1;
                }
            }
        }
        n
    };
    assert!(near(&img, c) > 20, "the carbon is highlighted");
    let o = at_in(&config, scene.atoms[0]);
    assert_eq!(near(&img, o), 0, "the oxygen is not");
    let bond = select(PickedDataRef::MoleculeBond {
        source_id: None,
        series_id: "mol".into(),
        bond_index: 3,
    });
    let img = export(&mut r, &bond, &series, 1.0);
    save("molecule_picked_bond", &img);
    let mid = at_in(&config, lerp(scene.atoms[3], scene.atoms[5], 0.55));
    assert!(near(&img, mid) > 10, "the bond is highlighted");
    // Stepping: atoms as points, bonds by their rows.
    let len = |id: &str| match id {
        "ax" | "ay" | "az" | "el" => Some(8),
        "from" | "to" => Some(6),
        _ => None,
    };
    let mut stepped = atom.clone();
    assert_eq!(stepped.step_selection(&series, 1, 0, len), Ok(true));
    assert!(matches!(
        stepped.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { point_index: 4, .. }
    ));
    let mut stepped = bond.clone();
    assert_eq!(stepped.step_selection(&series, 2, 0, len), Ok(true));
    assert!(matches!(
        stepped.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::MoleculeBond { bond_index: 5, .. }
    ));
    assert_eq!(stepped.step_selection(&series, 1, 0, len), Ok(false));
}

/// A 3D subplot draws its molecule beside a flat panel, at 1x and 2x.
#[test]
fn a_3d_subplot_draws_a_molecule_beside_a_flat_panel() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    let mut flat = chart_3d();
    flat.set_view_3d(None);
    let mut subplot = close_chart();
    subplot.chart_area = ChartArea(Rect {
        x: WIDTH,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    let mut parent = Chart::new(flat);
    parent.config_mut().subplots.push(
        renderer::Subplot::new(subplot.clone(), &["mol"]).with_text_scale(Default::default()),
    );
    let series = [molecule(MoleculeStyle::new())];
    for scale in [1.0f32, 2.0] {
        let document = r
            .export_rgba(
                renderer::ExportSource::chart(&parent, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save(&format!("molecule_subplot_{scale}x"), &document);
        let displayed = subplot.scaled(scale);
        let (x, y) = at_in(&displayed, scene.atoms[0]);
        assert!(
            is_oxygen_red(pixel(&document, (x, y))),
            "{scale}x: the oxygen in the 3D subplot"
        );
    }
}

/// A plot-area resize moves the molecule with the box: the draw follows
/// the chart area, as every 3D series does.
#[test]
fn a_resized_plot_area_moves_the_molecule() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    let mut config = close_chart();
    let series = vec![molecule(MoleculeStyle::new())];
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH - 120,
        height: HEIGHT,
    });
    let img = export(&mut r, &config, &series, 1.0);
    assert!(is_oxygen_red(pixel(&img, at_in(&config, scene.atoms[0]))));
}

/// Registration: a bond naming an atom past the last, an atom column that
/// is streamed, and a molecule on a flat chart are refused with their
/// rules; the draw info counts the atoms.
#[test]
fn registration_holds_a_molecule_to_its_rules() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    let config = close_chart();
    let id = r
        .register_chart(config.clone(), vec![molecule(MoleculeStyle::new())])
        .unwrap();
    let info = r.chart(id).unwrap().series_draw_info("mol").unwrap();
    assert_eq!((info.drawn_count, info.truncated), (8, false));
    r.chart_mut(id).unwrap().remove().unwrap();
    let rule = |result: renderer::Result<renderer::ChartId>| match result {
        Err(renderer::FiggyError::InvalidSeriesConfig { kind, .. }) => kind,
        Err(renderer::FiggyError::InvalidConfig { kind, .. }) => kind,
        other => panic!("{:?}", other.map(|_| ())),
    };
    r.add_column("far", &vec![0.0, 8.0]).unwrap();
    let mut past = molecule(MoleculeStyle::new());
    if let DataRenderType::Molecule(m) = &mut past.render_type {
        m.bonds = Some(MoleculeBonds::new("far", "far"));
    }
    assert_eq!(
        rule(r.register_chart(config.clone(), vec![past])),
        renderer::RuleKind::MoleculeBondIndex
    );
    let mut flat = config.clone();
    flat.set_view_3d(None);
    assert_eq!(
        rule(r.register_chart(flat, vec![molecule(MoleculeStyle::new())])),
        renderer::RuleKind::MoleculeNeedsView3d
    );
    r.register_streamed_columns(vec![renderer::StreamColumn {
        id: "st_x".into(),
        len: 8,
        revision: 1,
        encoding: renderer::StreamEncoding::ScalarF32,
        replay: renderer::StreamReplay::RandomAccess,
        statistics: renderer::StreamStatistics::Unknown,
    }])
    .unwrap();
    let mut streamed = molecule(MoleculeStyle::new());
    streamed.x_column = "st_x".into();
    assert_eq!(
        rule(r.register_chart(config, vec![streamed])),
        renderer::RuleKind::StreamedMolecule
    );
}

/// Rule 10: `n` atoms and a bond between the last two. Every row but the
/// last two is a NaN atom the draw skips; the bond's indices are exact
/// through their `(hi, lo)` split, so it joins the last two atoms, draws
/// and picks, and the last atom picks by its row.
fn many_atoms_draw_bond_and_pick(mut r: Renderer, n: usize) {
    let (a, b) = ([3.0, 5.0, 5.0], [7.0, 5.0, 5.0]);
    let column = |k: usize| {
        let mut v = vec![f64::NAN; n];
        v[n - 2] = a[k];
        v[n - 1] = b[k];
        v
    };
    let started = std::time::Instant::now();
    r.upsert_column("ax", &column(0)).unwrap();
    r.upsert_column("ay", &column(1)).unwrap();
    r.upsert_column("az", &column(2)).unwrap();
    r.upsert_column("el", &vec![6.0; n]).unwrap();
    let last = u32::try_from(n - 1).unwrap();
    r.upsert_column("from", &vec![last - 1]).unwrap();
    r.upsert_column("to", &vec![last]).unwrap();
    eprintln!("{n} atoms: upload {:?}", started.elapsed());
    let config = close_chart();
    let series = vec![molecule(MoleculeStyle::new())];
    let started = std::time::Instant::now();
    let img = export(&mut r, &config, &series, 1.0);
    eprintln!("{n} atoms: export {:?}", started.elapsed());
    save(&format!("molecule_{n}_atoms"), &img);
    let mid = at_in(&config, lerp(a, b, 0.5));
    assert!(
        is_carbon_grey(pixel(&img, mid)),
        "the bond joins the last two atoms"
    );
    assert!(
        is_carbon_grey(pixel(&img, at_in(&config, b))),
        "the last atom"
    );

    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.clone()).unwrap();
    let info = r.chart(id).unwrap().series_draw_info("mol").unwrap();
    assert_eq!(info.drawn_count, n as u64);
    for (at, bond) in [(at_in(&config, b), false), (mid, true)] {
        let request = request(&config, at);
        show_for_pick(&mut r, id, &request);
        let started = std::time::Instant::now();
        let picked = r
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve_blocking()
            .unwrap();
        eprintln!("{n} atoms: pick {:?}", started.elapsed());
        match (picked, bond) {
            (Some(renderer::PickedData::Point { point_index, .. }), false) => {
                assert_eq!(point_index, n - 1)
            }
            (Some(renderer::PickedData::MoleculeBond { bond_index, .. }), true) => {
                assert_eq!(bond_index, 0)
            }
            other => panic!("{other:?}"),
        }
    }
}

/// Rule 10 at a million atoms, on the shared device: nothing caps the rows.
#[test]
fn a_million_atoms_draw_bond_and_pick() {
    let (device, queue) = test_gpu::shared_device();
    let r = Renderer::try_new(
        renderer::RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        64 * 1024 * 1024,
    )
    .expect("renderer init");
    many_atoms_draw_bond_and_pick(r, (1 << 20) + 2);
}

/// Rule 10 past `2^24` atoms, where an `f32` index would round `2^24 + 1`
/// onto `2^24` and the bond would join the wrong atoms. The four atom
/// columns take about 540 MB of pool, so the test is run manually:
///
/// `cargo test -p figgy-renderer --features serde --test molecule_render -- --ignored`
#[test]
#[ignore = "large scale: about 540 MB of pool, run manually"]
fn past_2_pow_24_atoms_draw_bond_and_pick() {
    let n = (1usize << 24) + 2;
    // The shared device holds 128 MiB per storage binding: open one with the
    // adapter's own limits.
    let instance = test_gpu::instance();
    let adapter = test_gpu::adapter(&instance);
    let limits = adapter.limits();
    let (device, queue) = test_gpu::request_device(
        &adapter,
        &wgpu::DeviceDescriptor {
            required_limits: limits.clone(),
            ..Default::default()
        },
    );
    let mut r = Renderer::try_new(
        renderer::RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        64 * 1024 * 1024,
    )
    .expect("renderer init");
    if (n as u64) * 8 * 4
        > limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size)
    {
        // A device that cannot hold the columns refuses them at
        // registration, the one failure rule 10 allows.
        let error = (0..4)
            .find_map(|k| r.upsert_column(&format!("c{k}"), &vec![0.0; n]).err())
            .expect("columns past the device's buffer limit are refused");
        println!("{n} atoms: refused on this device: {error}");
        return;
    }
    many_atoms_draw_bond_and_pick(r, n);
}

/// The molecule drawn in every material at `scale`, each image cropped to
/// the box of its atoms' projections (with a margin) and stacked top to
/// bottom, and the empty chart cropped and stacked alike: the scene of the
/// tolerance test below.
fn every_material(r: &mut Renderer, scale: f32) -> (RasterImage, RasterImage) {
    let scene = scene();
    upload(r, &scene);
    let config = close_chart();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &atom in &scene.atoms {
        let (x, y) = at_in(&config, atom);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let margin = 45.0;
    let crop = |img: &RasterImage, into: &mut RasterImage| {
        let s = f64::from(scale);
        let left = ((x0 - margin) * s).max(0.0) as u32;
        let top = ((y0 - margin) * s).max(0.0) as u32;
        let right = (((x1 + margin) * s) as u32).min(img.width);
        let bottom = (((y1 + margin) * s) as u32).min(img.height);
        into.width = right - left;
        for y in top..bottom {
            let row = (y * img.width) as usize * 4;
            into.rgba
                .extend_from_slice(&img.rgba[row + left as usize * 4..row + right as usize * 4]);
        }
        into.height += bottom - top;
    };
    let empty = export(r, &config, &[], scale);
    let new = || RasterImage {
        width: 0,
        height: 0,
        rgba: Vec::new(),
    };
    let (mut stacked, mut background) = (new(), new());
    for &material in renderer::Material::ALL {
        let style = MoleculeStyle::new().with_material(material);
        let img = export(r, &config, &[molecule(style)], scale);
        crop(&img, &mut stacked);
        crop(&empty, &mut background);
    }
    (stacked, background)
}

fn fixture(scale: u32) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "tests/fixtures/molecule_full_material_{scale}x.png"
    ))
}

/// The impostors are shaded with the material's lighting of the texture's
/// mean colour, without the texture, one quad per bond trimmed to the
/// length between the spheres, in one pipeline (#560): the look stays
/// visually equivalent to the first implementation (the full material, two
/// pipelines, two quads per bond over its full length), which rendered
/// `tests/fixtures/molecule_full_material_{1,2}x.png` (every material,
/// cropped and stacked). Over the pixels either image inks, the worst
/// channel difference per pixel keeps a small mean and 99th percentile, and
/// the ink covers the same pixels. `FIGGY_UPDATE_MOLECULE_REFERENCE=1`
/// rewrites the references from the current renderer.
#[test]
fn the_impostor_look_stays_within_tolerance_of_the_full_material() {
    for scale in [1u32, 2] {
        let mut r = renderer();
        let (img, background) = every_material(&mut r, scale as f32);
        save(&format!("molecule_every_material_{scale}x"), &img);
        if std::env::var_os("FIGGY_UPDATE_MOLECULE_REFERENCE").is_some() {
            let png = renderer::encode_png(&img).unwrap();
            std::fs::write(fixture(scale), png).unwrap();
            continue;
        }
        let bytes = std::fs::read(fixture(scale)).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut reference = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut reference).unwrap();
        assert_eq!((info.width, info.height), (img.width, img.height));
        let ink =
            |rgba: &[u8], i: usize| rgba[4 * i..4 * i + 4] != background.rgba[4 * i..4 * i + 4];
        let (w, h) = (img.width as usize, img.height as usize);
        let inked: [Vec<bool>; 2] =
            [&img.rgba, &reference].map(|rgba| (0..w * h).map(|i| ink(rgba, i)).collect());
        // The 3x3 neighbourhood of pixel `i`.
        let around = |i: usize| {
            let (x, y) = (i % w, i / w);
            (y.saturating_sub(1)..=(y + 1).min(h - 1)).flat_map(move |v| {
                (x.saturating_sub(1)..=(x + 1).min(w - 1)).map(move |u| v * w + u)
            })
        };
        // A pixel of an ink edge: one of its neighbours is inked otherwise,
        // in either image. Antialiasing settles these pixels, and adapters
        // round their coverage differently (WARP: about 1% of the ink).
        let on_edge = |i: usize| {
            inked
                .iter()
                .any(|mask| around(i).any(|j| mask[j] != mask[i]))
        };
        let mut all = Vec::new();
        let mut interior = Vec::new();
        let mut stray = 0usize;
        let (mut only_new, mut only_reference) = (0usize, 0usize);
        for i in 0..w * h {
            let (a, b) = (inked[0][i], inked[1][i]);
            if !(a || b) {
                continue;
            }
            only_new += usize::from(a && !b);
            only_reference += usize::from(b && !a);
            // Coverage moves by at most a pixel: a pixel inked in one image
            // only touches the other image's ink.
            if a != b && !around(i).any(|j| inked[usize::from(a)][j]) {
                stray += 1;
            }
            let worst = (0..4)
                .map(|c| img.rgba[4 * i + c].abs_diff(reference[4 * i + c]))
                .max()
                .unwrap();
            all.push(worst);
            if !on_edge(i) {
                interior.push(worst);
            }
        }
        all.sort_unstable();
        interior.sort_unstable();
        let mean = all.iter().map(|&d| f64::from(d)).sum::<f64>() / all.len() as f64;
        let p99 = interior[interior.len() * 99 / 100];
        println!(
            "{scale}x: {} ink pixels ({} off an edge), mean {mean:.2}, interior p99 {p99}, \
             inked only now {only_new}, only before {only_reference}, beyond a pixel {stray}",
            all.len(),
            interior.len()
        );
        // Measured on lavapipe: mean 0.00 and p99 0 at both scales, no
        // channel off by more than 1 but at ten 2x pixels where a Toon
        // light band steps a pixel over, and the ink covers the same
        // pixels. WARP (DX12) rounds edge coverage differently: mean 0.76,
        // and its edge pixels alone, over 1% of the ink, would set the
        // p99. The shading off the edges keeps the bound; the ink covers
        // the same pixels to within one.
        assert!(mean < 2.0, "{scale}x mean {mean}");
        assert!(p99 <= 8, "{scale}x interior p99 {p99}");
        assert_eq!(stray, 0, "{scale}x: ink moved beyond a pixel");
    }
}

/// A row set highlights its atoms (#651) exactly as the same atoms picked,
/// at 1x and 2x; a row past the atoms draws nothing.
#[test]
fn highlighted_rows_draw_as_picked_atoms() {
    let mut r = renderer();
    let scene = scene();
    upload(&mut r, &scene);
    let chart = renderer::Chart::new(close_chart());
    let series = vec![molecule(MoleculeStyle::new())];
    harness::assert_highlight_draws_as_picked(
        &mut r,
        &chart,
        &series,
        "mol",
        &[3, 0, 99],
        harness::RowRefs::Points,
    );
}

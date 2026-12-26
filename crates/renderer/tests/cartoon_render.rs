//! Cartoons on a 3D chart (#562) through the public renderer API: the coil
//! tube, helix ribbons and cylinders, strand arrows and the nucleic tube,
//! built in the vertex shader from the residue trace; the export at 1x and
//! 2x, picks, `step_selection`, the picked highlight, the 3D chrome, a 3D
//! subplot and the registration rules.
//!
//! House pattern (as `molecule_render.rs`): one process-wide device, a
//! renderer per test, assertions on the pixel a residue lands on through
//! `Config::project_3d`.

use test_gpu::BlockOn as _;
#[path = "support/cartoon_scene.rs"]
mod cartoon_scene;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use cartoon_scene::{COIL, HELIX, STRAND, Trace};
use harness::{pixel_at_polar as pixel, renderer_bgra as renderer, save, show_for_pick};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CartoonColor, CartoonHelix, CartoonSeries, CartoonStyle, Chart, Color, Config, DataRenderType,
    DataSelectionsConfig, MoleculeBonds, MoleculeRepresentation, MoleculeSeries, MoleculeStyle,
    PickedDataRef, RasterImage, Renderer, SeriesConfig, View3d,
};

const WIDTH: u32 = 560;
const HEIGHT: u32 = 460;

fn upload(r: &mut Renderer, t: &Trace) {
    for (id, values) in [
        ("cx", &t.x),
        ("cy", &t.y),
        ("cz", &t.z),
        ("ss", &t.structure),
        ("chain", &t.chain),
    ] {
        r.upsert_column(id, values).unwrap();
    }
}

fn cartoon(style: CartoonStyle) -> SeriesConfig {
    SeriesConfig::cartoon("cartoon", "cx", "cy", "cz", "ss").with_render_type(
        DataRenderType::Cartoon(
            CartoonSeries::new("ss")
                .with_chain(Some("chain".into()))
                .with_style(Some(style)),
        ),
    )
}

/// A 3D chart over a cube `lo..hi` on every axis.
fn chart(lo: [f64; 3], span: f64) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    for (k, axis) in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ]
    .into_iter()
    .enumerate()
    {
        axis.min = lo[k];
        axis.max = lo[k] + span;
        axis.major_spacing = span / 4.0;
    }
    config.set_view_3d(Some(View3d::default()));
    config
}

/// The chart around a trace: a cube over its extent with a margin.
fn chart_for(t: &Trace) -> Config {
    let e = cartoon_scene::extent(t);
    let span = e.iter().map(|(lo, hi)| hi - lo).fold(0.0, f64::max) + 8.0;
    let lo = [0, 1, 2].map(|k| 0.5 * (e[k].0 + e[k].1) - 0.5 * span);
    chart(lo, span)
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

/// A strand of six residues along +x (pleated in z) between two coil
/// residues each side, chain 0; a fourteen-residue ideal α-helix along +x
/// at `y = 14`, chain 1, its first and last residue coil (the caps a real
/// helix has). Rows: 0..2 coil, 2..8 strand, 8..10 coil, 10 coil, 11..23
/// helix, 23 coil.
fn strand_and_helix() -> Trace {
    let mut t = Trace::default();
    let mut push = |p: [f64; 3], ss: f64, chain: f64| {
        t.x.push(p[0]);
        t.y.push(p[1]);
        t.z.push(p[2]);
        t.structure.push(ss);
        t.chain.push(chain);
    };
    push([-7.0, -2.0, 0.0], COIL, 0.0);
    push([-3.6, -0.5, 0.0], COIL, 0.0);
    for k in 0..6 {
        let pleat = if k % 2 == 0 { 0.9 } else { -0.9 };
        push([3.3 * k as f64, 0.0, pleat], STRAND, 0.0);
    }
    push([20.0, 1.0, 0.0], COIL, 0.0);
    push([23.0, 3.0, 0.0], COIL, 0.0);
    for k in 0..14 {
        let a = (100.0 * k as f64).to_radians();
        push(
            [1.5 * k as f64, 14.0 + 2.3 * a.cos(), 2.3 * a.sin()],
            if k == 0 || k == 13 { COIL } else { HELIX },
            1.0,
        );
    }
    t
}

/// The scene's chart, seen from above (the sheet faces the camera).
fn top_chart() -> Config {
    let mut config = chart([-6.0, -9.0, -15.0], 30.0);
    config.set_view_3d(Some(
        View3d::default()
            .with_azimuth_degrees(-90.0)
            .with_elevation_degrees(85.0),
    ));
    config
}

fn is_red(p: [u8; 4]) -> bool {
    let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
    r > 110 && r > g + 50 && r > b + 40
}

fn is_yellow(p: [u8; 4]) -> bool {
    let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
    r > 140 && g > 100 && b < r - 60 && b < g - 40
}

fn is_ink(p: [u8; 4]) -> bool {
    !(p[0] > 235 && p[1] > 235 && p[2] > 235)
}

/// The extent in data units across the trace (along y at `x`, `z`) over
/// which `class` holds, scanning `-reach..reach` around `y`.
fn extent_across(
    img: &RasterImage,
    config: &Config,
    scale: f64,
    (x, y, z): (f64, f64, f64),
    reach: f64,
    class: fn([u8; 4]) -> bool,
) -> f64 {
    let steps = 240;
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for k in 0..=steps {
        let dy = -reach + 2.0 * reach * k as f64 / steps as f64;
        let (px, py) = at(config, [x, y + dy, z]);
        if class(pixel(img, (px * scale, py * scale))) {
            lo = lo.min(dy);
            hi = hi.max(dy);
        }
    }
    if hi >= lo { hi - lo } else { 0.0 }
}

/// The largest red extent across the helix's axis over its middle
/// residues.
fn helix_extent(img: &RasterImage, config: &Config, scale: f64) -> f64 {
    (0..40)
        .map(|k| {
            let x = 3.0 + 0.25 * f64::from(k);
            extent_across(img, config, scale, (x, 14.0, 0.0), 5.0, is_red)
        })
        .fold(0.0, f64::max)
}

/// A strand ends in an arrowhead at its last residue, and a helix ribbon
/// winds around its axis while a helix cylinder covers it: pixel checks at
/// 1x and 2x.
#[test]
fn a_strand_ends_in_an_arrow_and_a_helix_winds_round_its_axis() {
    let mut r = renderer();
    let t = strand_and_helix();
    upload(&mut r, &t);
    let config = top_chart();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &config, &[cartoon(CartoonStyle::new())], scale);
        save(&format!("cartoon_strand_helix_{scale}x"), &img);
        let s = f64::from(scale);
        // The strand: 1.6 wide along its body, 2.6 at the arrowhead's base
        // (the last strand residue's start, x = 16.5 - 1.65), narrowing
        // towards the tube at its end.
        let body = extent_across(&img, &config, s, (6.6, 0.0, 0.0), 3.0, is_yellow);
        let base = extent_across(&img, &config, s, (15.0, 0.0, 0.0), 3.0, is_yellow);
        let tip = extent_across(&img, &config, s, (17.6, 0.2, 0.0), 3.0, is_yellow);
        assert!((1.2..2.2).contains(&body), "{scale}x: strand body {body}");
        assert!(
            (2.1..3.1).contains(&base),
            "{scale}x: arrowhead base {base}"
        );
        assert!(base > body + 0.6, "{scale}x: the arrowhead is wider");
        assert!(tip < base - 0.8, "{scale}x: the arrowhead narrows ({tip})");
        // The helix ribbon: red within the helix radius plus half the
        // ribbon's width about the axis, on both sides of it.
        let width = helix_extent(&img, &config, s);
        assert!(
            (3.0..6.6).contains(&width),
            "{scale}x: ribbon across the axis {width}"
        );
    }
    let cylinder = cartoon(CartoonStyle::new().with_helix(CartoonHelix::Cylinder));
    let img = export(&mut r, &config, &[cylinder], 1.0);
    save("cartoon_helix_cylinder", &img);
    for k in 2..10 {
        let p = at(&config, [1.5 * k as f64, 14.0, 0.0]);
        assert!(
            is_red(pixel(&img, p)),
            "the cylinder covers its axis at {k}"
        );
    }
    let width = helix_extent(&img, &config, 1.0);
    assert!((3.4..4.8).contains(&width), "cylinder width {width}");
}

/// A helix ribbon keeps its broad face turned out from the helix axis along
/// the whole helix: seen down the axis, the middle residues' ribbon is a
/// thin ring, its ink within a band about as wide as the ribbon's thickness
/// (plus the spline's sag between residues), never its 1.6 Å width turned
/// across. The middle residues (11 to 16 of the helix) take a residue
/// colour of their own (`CartoonColor::Residue`), so the helix's end faces
/// are left out of the measure.
#[test]
fn a_helix_ribbon_faces_out_from_its_axis() {
    let mut r = renderer();
    let t = strand_and_helix();
    upload(&mut r, &t);
    let ids: Vec<f64> = (0..t.len())
        .map(|k| if (14..20).contains(&k) { 1.0 } else { 0.0 })
        .collect();
    r.upsert_column("cres", &ids).unwrap();
    // The whole helix inside the box (a row outside it is not placed).
    let mut config = chart([-4.0, 2.0, -12.0], 24.0);
    config.set_view_3d(Some(
        View3d::default()
            .with_azimuth_degrees(0.0)
            .with_elevation_degrees(0.0)
            .with_box_aspect(Some([1.0, 1.0, 1.0])),
    ));
    let mut series = cartoon(CartoonStyle::new().with_color(CartoonColor::Residue));
    if let DataRenderType::Cartoon(c) = &mut series.render_type {
        c.residue = Some("cres".into());
    }
    // Residue id 1's colour is blue, id 0's orange (the golden-angle hues).
    let middle = |p: [u8; 4]| i32::from(p[2]) > i32::from(p[0]) + 40;
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &config, &[series.clone()], scale);
        save(&format!("cartoon_helix_axis_{scale}x"), &img);
        let centre = at(&config, [8.0, 14.0, 0.0]);
        let unit = {
            let p = at(&config, [8.0, 15.0, 0.0]);
            (p.0 - centre.0).hypot(p.1 - centre.1) * s
        };
        let (mut lo, mut hi, mut n) = (f64::INFINITY, 0.0f64, 0);
        for y in 0..img.height {
            for x in 0..img.width {
                let i = ((y * img.width + x) * 4) as usize;
                let p = [
                    img.rgba[i],
                    img.rgba[i + 1],
                    img.rgba[i + 2],
                    img.rgba[i + 3],
                ];
                if middle(p) {
                    let d = (f64::from(x) + 0.5 - centre.0 * s)
                        .hypot(f64::from(y) + 0.5 - centre.1 * s)
                        / unit;
                    lo = lo.min(d);
                    hi = hi.max(d);
                    n += 1;
                }
            }
        }
        assert!(n > 50, "{scale}x: the middle residues are drawn ({n})");
        assert!(hi > 2.0 && hi < 2.8, "{scale}x: the ring's outside {hi}");
        assert!(
            hi - lo < 0.9,
            "{scale}x: the ribbon's radial spread {}",
            hi - lo
        );
    }
}

/// Two coil chains, the second starting 12 Å after the first ends: rows
/// 0..5 chain 0 along x to (0, 0, 0), rows 5..10 chain 1 from (12, 0, 0).
fn two_chains() -> Trace {
    let mut t = Trace::default();
    for k in 0..10 {
        let x = if k < 5 {
            -3.8 * (4 - k) as f64
        } else {
            12.0 + 3.8 * (k - 5) as f64
        };
        t.x.push(x);
        t.y.push(if k % 2 == 0 { 0.6 } else { -0.6 });
        t.z.push(0.0);
        t.structure.push(COIL);
        t.chain.push(if k < 5 { 0.0 } else { 1.0 });
    }
    t
}

fn two_chain_chart() -> Config {
    chart([-18.0, -14.0, -14.0], 46.0)
}

/// The trace never joins two chains: between the last residue of chain 0
/// and the first of chain 1 there is no ink, while the same rows in one
/// chain are joined there; each chain ends in a cap.
#[test]
fn the_trace_never_joins_across_chains() {
    let mut r = renderer();
    let t = two_chains();
    upload(&mut r, &t);
    let config = two_chain_chart();
    let split = cartoon(CartoonStyle::new().with_tube_radius(0.6));
    let empty = export(&mut r, &config, &[], 2.0);
    let img = export(&mut r, &config, &[split.clone()], 2.0);
    save("cartoon_two_chains", &img);
    let px = |img: &RasterImage, p: (f64, f64)| pixel(img, (p.0 * 2.0, p.1 * 2.0));
    let drawn = |img: &RasterImage, p: [f64; 3]| {
        let q = at(&config, p);
        px(img, q) != px(&empty, q)
    };
    for x in [2.0, 4.0, 6.0, 8.0, 10.0] {
        assert!(
            !drawn(&img, [x, 0.0, 0.0]),
            "no ink between the chains at {x}"
        );
    }
    assert!(drawn(&img, [-1.9, 0.0, 0.0]), "chain 0");
    assert!(drawn(&img, [13.9, 0.0, 0.0]), "chain 1");
    // One chain (no chain column): the same rows are joined.
    let mut joined = split.clone();
    if let DataRenderType::Cartoon(c) = &mut joined.render_type {
        c.chain = None;
    }
    let img = export(&mut r, &config, &[joined], 2.0);
    assert!(drawn(&img, [6.0, 0.0, 0.0]), "one chain joins the gap");
}

/// Seen from far away (the widest section under two pixels) the cartoon is
/// drawn at the thin level: a band along the same trace, still never
/// joined across chains, and picked by its residues, at 1x and 2x.
#[test]
fn a_distant_cartoon_draws_at_the_thin_level() {
    let mut r = renderer();
    let t = two_chains();
    upload(&mut r, &t);
    // 46 Å seen over 1,200 Å: the 2.6 Å arrowhead width is about one pixel.
    let config = chart([-600.0, -600.0, -600.0], 1200.0);
    let series = cartoon(CartoonStyle::new());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let empty = export(&mut r, &config, &[], scale);
        let img = export(&mut r, &config, &[series.clone()], scale);
        save(&format!("cartoon_thin_{scale}x"), &img);
        let px = |img: &RasterImage, p: [f64; 3]| {
            let q = at(&config, p);
            pixel(img, (q.0 * s, q.1 * s))
        };
        for p in [t.point(1), t.point(3), t.point(6), t.point(8)] {
            assert_ne!(px(&img, p), px(&empty, p), "{scale}x: {p:?} drawn");
        }
        assert_eq!(
            px(&img, [6.0, 0.0, 0.0]),
            px(&empty, [6.0, 0.0, 0.0]),
            "{scale}x: no ink between the chains"
        );
    }
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), vec![series]).unwrap();
    let request = request(&config, at(&config, t.point(8)));
    show_for_pick(&mut r, id, &request);
    match r
        .chart_mut(id)
        .unwrap()
        .pick_data(request)
        .unwrap()
        .resolve_blocking()
        .unwrap()
    {
        Some(renderer::PickedData::Point { point_index, .. }) => {
            assert!((7..=9).contains(&point_index), "{point_index}")
        }
        other => panic!("{other:?}"),
    }
}

fn request(config: &Config, at: (f64, f64)) -> renderer::GpuPickRequest {
    renderer::GpuPickRequest::new([at.0 as f32, at.1 as f32], config.chart_area.0, 1.0, 2.0)
}

/// Hover and click: the point pick and the typed pick answer the residue
/// under the cursor by its row, in either chain; nothing away from it.
#[test]
fn residues_pick_by_their_rows() {
    let mut r = renderer();
    let t = two_chains();
    upload(&mut r, &t);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let config = two_chain_chart();
    let series = cartoon(CartoonStyle::new().with_tube_radius(0.8));
    let id = r.register_chart(config.clone(), vec![series]).unwrap();
    for residue in [1, 3, 4, 5, 8] {
        let p = t.point(residue);
        // A little along the trace, inside the residue's span.
        let at_p = at(&config, [p[0] + 0.6, p[1], p[2]]);
        let request = request(&config, at_p);
        show_for_pick(&mut r, id, &request);
        match r
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve_blocking()
            .unwrap()
        {
            Some(renderer::PickedData::Point {
                point_index,
                series_id,
                ..
            }) => assert_eq!((series_id.as_str(), point_index), ("cartoon", residue)),
            other => panic!("residue {residue}: {other:?}"),
        }
        let hit = r
            .chart_mut(id)
            .unwrap()
            .pick(request)
            .unwrap()
            .resolve_blocking()
            .unwrap()
            .expect("hover hits the residue");
        assert_eq!(
            (hit.series_id.as_str(), hit.point_index),
            ("cartoon", residue)
        );
    }
    // Between the chains and far away: no hit.
    for away in [at(&config, [6.0, 0.0, 0.0]), (5.0, 5.0)] {
        let request = request(&config, away);
        show_for_pick(&mut r, id, &request);
        assert_eq!(
            r.chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve_blocking()
                .unwrap(),
            None,
            "{away:?}"
        );
    }
}

/// The picked residue is highlighted in the live slot (its span only), at
/// 1x and 2x, and `step_selection` walks the residues.
#[test]
fn the_picked_residue_is_highlighted_and_steps() {
    let mut r = renderer();
    let t = two_chains();
    upload(&mut r, &t);
    let config = two_chain_chart();
    let series = vec![cartoon(CartoonStyle::new().with_tube_radius(0.8))];
    let mut picked = config.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
            source_id: None,
            series_id: "cartoon".into(),
            point_index: 2,
        }]),
    );
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let plain = export(&mut r, &config, &series, scale);
        let img = export(&mut r, &picked, &series, scale);
        save(&format!("cartoon_picked_{scale}x"), &img);
        let near = |centre: (f64, f64)| {
            let mut n = 0;
            for dy in -10..=10 {
                for dx in -10..=10 {
                    let p = (
                        centre.0 * s + f64::from(dx) * s,
                        centre.1 * s + f64::from(dy) * s,
                    );
                    if pixel(&img, p) != pixel(&plain, p) {
                        n += 1;
                    }
                }
            }
            n
        };
        assert!(near(at(&config, t.point(2))) > 20, "{scale}x: residue 2");
        assert_eq!(
            near(at(&config, t.point(7))),
            0,
            "{scale}x: residue 7 is not"
        );
    }
    let len = |id: &str| match id {
        "cx" | "cy" | "cz" | "ss" | "chain" => Some(10),
        _ => None,
    };
    let mut stepped = picked.clone();
    assert_eq!(stepped.step_selection(&series, 3, 0, len), Ok(true));
    assert!(matches!(
        stepped.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { point_index: 5, .. }
    ));
    assert_eq!(stepped.step_selection(&series, 9, 0, len), Ok(true));
    assert_eq!(stepped.step_selection(&series, 1, 0, len), Ok(false));
}

/// The 3D chrome moves the cartoon with the box: an orbit turns it, a
/// plot-area resize and a decoration drag move it with the chart area, as
/// every 3D series; a 3D subplot draws it at 1x and 2x.
#[test]
fn the_3d_chrome_moves_the_cartoon_and_a_subplot_draws_it() {
    let mut r = renderer();
    let t = strand_and_helix();
    upload(&mut r, &t);
    let series = [cartoon(CartoonStyle::new())];
    let base = top_chart();
    let mid_strand = [6.6, 0.0, 0.0];
    // The panel export's pixels are the chart area's.
    let check = |r: &mut Renderer, config: &Config, what: &str| {
        let img = export(r, config, &series, 1.0);
        let (x, y) = at(config, mid_strand);
        let origin = config.chart_area.0;
        let p = (x - f64::from(origin.x), y - f64::from(origin.y));
        assert!(
            is_yellow(pixel(&img, p)),
            "{what}: the strand where the box puts it"
        );
    };
    check(&mut r, &base, "top");
    let mut orbited = base.clone();
    assert!(orbited.orbit_view(30.0, 20.0));
    check(&mut r, &orbited, "orbit");
    let mut resized = base.clone();
    resized.chart_area = ChartArea(Rect {
        x: 40,
        y: 20,
        width: WIDTH - 140,
        height: HEIGHT - 60,
    });
    check(&mut r, &resized, "resized plot area");
    // Decoration drags move the chrome and leave the cartoon in place.
    {
        use renderer::layout::{Element, NudgeResult, Side};
        let mut dragged = base.clone();
        let measure = renderer::CpuTextMeasure::for_style(&dragged.draw_style);
        for (element, dx, dy) in [
            (Element::AxisLabel(Side::Bottom), 0.0, 8.0),
            (Element::AxisLabel(Side::Left), -8.0, 0.0),
        ] {
            assert_eq!(
                dragged.nudge(element.clone(), &measure, dx, dy),
                NudgeResult::Moved,
                "{element:?}"
            );
        }
        for scale in [1.0f32, 2.0] {
            let before = export(&mut r, &base, &series, scale);
            let after = export(&mut r, &dragged, &series, scale);
            assert_ne!(before.rgba, after.rgba, "the drags moved the chrome");
            let s = f64::from(scale);
            let (x, y) = at(&base, mid_strand);
            assert_eq!(
                pixel(&after, (x * s, y * s)),
                pixel(&before, (x * s, y * s)),
                "{scale}x: the cartoon stayed"
            );
        }
    }

    let mut flat = chart([0.0; 3], 10.0);
    flat.set_view_3d(None);
    let mut subplot = top_chart();
    subplot.chart_area = ChartArea(Rect {
        x: WIDTH,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    let mut parent = Chart::new(flat);
    parent.config_mut().subplots.push(
        renderer::Subplot::new(subplot.clone(), &["cartoon"]).with_text_scale(Default::default()),
    );
    for scale in [1.0f32, 2.0] {
        let document = r
            .export_rgba(
                renderer::ExportSource::chart(&parent, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save(&format!("cartoon_subplot_{scale}x"), &document);
        let displayed = subplot.scaled(scale);
        assert!(
            is_yellow(pixel(&document, at(&displayed, mid_strand))),
            "{scale}x: the strand in the 3D subplot"
        );
    }
}

/// Colour modes: structure, chain, uniform and value colours.
#[test]
fn colour_modes_colour_the_residues() {
    let mut r = renderer();
    let t = strand_and_helix();
    upload(&mut r, &t);
    let values: Vec<f64> = (0..t.len()).map(|k| k as f64).collect();
    r.upsert_column("cval", &values).unwrap();
    let mut config = top_chart();
    let strand = at(&config, [6.6, 0.0, 0.0]);
    let img = export(&mut r, &config, &[cartoon(CartoonStyle::new())], 1.0);
    assert!(is_yellow(pixel(&img, strand)));
    let blue = Color::from_rgb8(30, 60, 220);
    let img = export(
        &mut r,
        &config,
        &[cartoon(
            CartoonStyle::new().with_color(CartoonColor::Uniform(blue)),
        )],
        1.0,
    );
    let p = pixel(&img, strand);
    assert!(p[2] > p[0] + 60 && p[2] > p[1] + 40, "uniform {p:?}");
    let chain = export(
        &mut r,
        &config,
        &[cartoon(CartoonStyle::new().with_color(CartoonColor::Chain))],
        1.0,
    );
    assert!(!is_yellow(pixel(&chain, strand)), "chain colours");
    config.colorbar = Some(renderer::default::default_colorbar_options());
    let mut by_value = cartoon(CartoonStyle::new().with_color(CartoonColor::Value));
    if let DataRenderType::Cartoon(c) = &mut by_value.render_type {
        c.value = Some("cval".into());
    }
    let img = export(&mut r, &config, &[by_value], 1.0);
    assert!(is_ink(pixel(&img, strand)), "value colours draw");
    assert_ne!(pixel(&img, strand), pixel(&chain, strand));
}

/// Registration: a cartoon on a flat chart and one reading a streamed
/// column are refused with their rules; the draw info counts the
/// residues.
#[test]
fn registration_holds_a_cartoon_to_its_rules() {
    let mut r = renderer();
    let t = strand_and_helix();
    upload(&mut r, &t);
    let config = top_chart();
    let id = r
        .register_chart(config.clone(), vec![cartoon(CartoonStyle::new())])
        .unwrap();
    let info = r.chart(id).unwrap().series_draw_info("cartoon").unwrap();
    assert_eq!((info.drawn_count, info.truncated), (t.len() as u64, false));
    r.chart_mut(id).unwrap().remove().unwrap();
    let rule = |result: renderer::Result<renderer::ChartId>| match result {
        Err(renderer::FiggyError::InvalidSeriesConfig { kind, .. }) => kind,
        Err(renderer::FiggyError::InvalidConfig { kind, .. }) => kind,
        other => panic!("{:?}", other.map(|_| ())),
    };
    let mut flat = config.clone();
    flat.set_view_3d(None);
    assert_eq!(
        rule(r.register_chart(flat, vec![cartoon(CartoonStyle::new())])),
        renderer::RuleKind::CartoonNeedsView3d
    );
    r.register_streamed_columns(vec![renderer::StreamColumn {
        id: "st_ss".into(),
        len: t.len() as u64,
        revision: 1,
        encoding: renderer::StreamEncoding::ScalarF32,
        replay: renderer::StreamReplay::RandomAccess,
        statistics: renderer::StreamStatistics::Unknown,
    }])
    .unwrap();
    let mut streamed = cartoon(CartoonStyle::new());
    if let DataRenderType::Cartoon(c) = &mut streamed.render_type {
        c.structure = "st_ss".into();
    }
    assert_eq!(
        rule(r.register_chart(config, vec![streamed])),
        renderer::RuleKind::StreamedCartoon
    );
}

/// Rule 10: `n` residues, every one a NaN row the draw skips but the last
/// three, a coil in its own chain. They draw and the last picks by its row.
fn many_residues_draw_and_pick(mut r: Renderer, n: usize) {
    let tail = [[-3.0, 0.5, 0.0], [0.5, -0.5, 0.0], [4.0, 0.5, 0.0]];
    let column = |k: usize| {
        let mut v = vec![f64::NAN; n];
        for (j, p) in tail.iter().enumerate() {
            v[n - 3 + j] = p[k];
        }
        v
    };
    let started = std::time::Instant::now();
    r.upsert_column("cx", &column(0)).unwrap();
    r.upsert_column("cy", &column(1)).unwrap();
    r.upsert_column("cz", &column(2)).unwrap();
    r.upsert_column("ss", &vec![COIL; n]).unwrap();
    eprintln!("{n} residues: upload {:?}", started.elapsed());
    let config = chart([-10.0, -10.0, -10.0], 20.0);
    let series = vec![
        SeriesConfig::cartoon("cartoon", "cx", "cy", "cz", "ss").with_render_type(
            DataRenderType::Cartoon(
                CartoonSeries::new("ss")
                    .with_style(Some(CartoonStyle::new().with_tube_radius(0.6))),
            ),
        ),
    ];
    let started = std::time::Instant::now();
    let img = export(&mut r, &config, &series, 1.0);
    eprintln!("{n} residues: export {:?}", started.elapsed());
    save(&format!("cartoon_{n}_residues"), &img);
    for p in tail {
        assert!(is_ink(pixel(&img, at(&config, p))), "{p:?} drawn");
    }
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.clone()).unwrap();
    let info = r.chart(id).unwrap().series_draw_info("cartoon").unwrap();
    assert_eq!(info.drawn_count, n as u64);
    let request = request(&config, at(&config, [3.6, 0.45, 0.0]));
    show_for_pick(&mut r, id, &request);
    let started = std::time::Instant::now();
    let picked = r
        .chart_mut(id)
        .unwrap()
        .pick_data(request)
        .unwrap()
        .resolve_blocking()
        .unwrap();
    eprintln!("{n} residues: pick {:?}", started.elapsed());
    match picked {
        Some(renderer::PickedData::Point { point_index, .. }) => assert_eq!(point_index, n - 1),
        other => panic!("{other:?}"),
    }
}

/// Rule 10 at a million residues on the shared device: nothing caps the
/// rows (288 vertices each, 302 million in the draw).
#[test]
fn a_million_residues_draw_and_pick() {
    let (device, queue) = test_gpu::shared_device();
    let r = Renderer::try_new(
        renderer::RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        64 * 1024 * 1024,
    )
    .expect("renderer init");
    many_residues_draw_and_pick(r, (1 << 20) + 3);
}

/// Rule 10 past one draw's residues (`CARTOON_DRAW_RESIDUES`, 2^22): the
/// last residues are drawn by the second draw, the one size where the
/// draw splits. The four columns take about 134 MB of pool, past the
/// shared device's binding limit, so the test opens a device with the
/// adapter's limits and is run manually:
///
/// `cargo test --release -p figgy-renderer --test cartoon_render -- --ignored`
#[test]
#[ignore = "large scale: about 134 MB of pool, run manually"]
fn past_one_draw_of_residues_draw_and_pick() {
    let n = (1usize << 22) + 3;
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
        let error = (0..4)
            .find_map(|k| r.upsert_column(&format!("c{k}"), &vec![0.0; n]).err())
            .expect("columns past the device's buffer limit are refused");
        println!("{n} residues: refused on this device: {error}");
        return;
    }
    many_residues_draw_and_pick(r, n);
}

/// The protein–RNA complex with licorice bases from a molecule series, as
/// the gallery draws it, at 1x and 2x: the helices, strands and the RNA
/// tube are inked where their trace atoms project.
#[test]
fn the_complex_draws_beside_licorice_bases() {
    let mut r = renderer();
    let (trace, bases) = cartoon_scene::complex();
    upload(&mut r, &trace);
    for (id, values) in [
        ("bx", bases.x.clone()),
        ("by", bases.y.clone()),
        ("bz", bases.z.clone()),
        ("bel", bases.element.clone()),
        ("bfrom", bases.from.iter().map(|v| f64::from(*v)).collect()),
        ("bto", bases.to.iter().map(|v| f64::from(*v)).collect()),
    ] {
        r.upsert_column(id, &values).unwrap();
    }
    let config = chart_for(&trace);
    let bases = SeriesConfig::molecule("bases", "bx", "by", "bz", "bel").with_render_type(
        DataRenderType::Molecule(
            MoleculeSeries::new("bel")
                .with_bonds(Some(MoleculeBonds::new("bfrom", "bto")))
                .with_style(Some(
                    MoleculeStyle::new().with_representation(MoleculeRepresentation::Licorice),
                )),
        ),
    );
    for (name, style) in [
        ("ribbon", CartoonStyle::new()),
        (
            "cylinder",
            CartoonStyle::new().with_helix(CartoonHelix::Cylinder),
        ),
    ] {
        for scale in [1.0f32, 2.0] {
            let img = export(
                &mut r,
                &config,
                &[cartoon(style.clone()), bases.clone()],
                scale,
            );
            save(&format!("cartoon_complex_{name}_{scale}x"), &img);
            let inked = img
                .rgba
                .chunks_exact(4)
                .filter(|p| is_ink([p[0], p[1], p[2], p[3]]))
                .count();
            assert!(inked > 1000, "{name} {scale}x");
        }
    }
}

/// A row set highlights its residues (#651) exactly as the same residues
/// picked, at 1x and 2x; a row past the residues draws nothing.
#[test]
fn highlighted_rows_draw_as_picked_residues() {
    let mut r = renderer();
    let t = two_chains();
    upload(&mut r, &t);
    let chart = renderer::Chart::new(two_chain_chart());
    let series = vec![cartoon(CartoonStyle::new().with_tube_radius(0.8))];
    harness::assert_highlight_draws_as_picked(
        &mut r,
        &chart,
        &series,
        "cartoon",
        &[2, 7, 999],
        harness::RowRefs::Points,
    );
}

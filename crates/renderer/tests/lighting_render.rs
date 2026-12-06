//! The lighting of a 3D panel (#564) through the public renderer API: the
//! depth cue, outlines and ambient occlusion on the cartoon, molecule,
//! scatter, line, surface and vector series; colour only (the export's
//! alpha, which carries every coverage edge, is unchanged), picks, the
//! picked highlight, the export at 1x and 2x, a 3D subplot with its own
//! settings and the rules.
//!
//! House pattern (as `cartoon_render.rs`): one process-wide device, a
//! renderer per test, panel exports on a transparent background.

use test_gpu::BlockOn as _;
#[path = "support/cartoon_scene.rs"]
mod cartoon_scene;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    pixel_at_polar as pixel, renderer_bgra as renderer, save, screen_rgba, show_for_pick,
};
use renderer::layout::{ChartArea, Rect};
use renderer::view3d::{AmbientOcclusion, DepthCue, Outline3d};
use renderer::{
    CartoonColor, CartoonSeries, CartoonStyle, Chart, Color, Config, DataRenderType,
    DataSelectionsConfig, MoleculeBonds, MoleculeRepresentation, MoleculeSeries, MoleculeStyle,
    PickedDataRef, RasterImage, Renderer, SeriesConfig, View3d,
};

const WIDTH: u32 = 520;
const HEIGHT: u32 = 520;

/// The lighting variants every scene is drawn in: off, then each effect
/// alone, then all three.
fn variants() -> [(&'static str, View3d); 5] {
    let base = View3d::new()
        .with_azimuth_degrees(30.0)
        .with_elevation_degrees(16.0);
    [
        ("off", base.clone()),
        ("cue", base.clone().with_depth_cue(Some(DepthCue::new()))),
        ("outline", base.clone().with_outline(Some(Outline3d::new()))),
        (
            "occlusion",
            base.clone()
                .with_ambient_occlusion(Some(AmbientOcclusion::new())),
        ),
        (
            "all",
            base.with_depth_cue(Some(DepthCue::new()))
                .with_outline(Some(Outline3d::new()))
                .with_ambient_occlusion(Some(AmbientOcclusion::new())),
        ),
    ]
}

/// A 3D chart over a cube `lo..lo + span` on every axis.
fn chart(lo: [f64; 3], span: f64, view: View3d) -> Config {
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
    config.set_view_3d(Some(view));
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

/// The 1URN complex as the gallery draws it: the cartoon, and the RNA's
/// nucleotides as licorice; its chart is a cube over the trace.
fn complex(r: &mut Renderer) -> (cartoon_scene::Trace, Vec<SeriesConfig>, [f64; 3], f64) {
    let (trace, bases) = cartoon_scene::complex();
    for (id, values) in [
        ("cx", trace.x.clone()),
        ("cy", trace.y.clone()),
        ("cz", trace.z.clone()),
        ("ss", trace.structure.clone()),
        ("chain", trace.chain.clone()),
        ("bx", bases.x.clone()),
        ("by", bases.y.clone()),
        ("bz", bases.z.clone()),
        ("bel", bases.element.clone()),
        ("bfrom", bases.from.iter().map(|v| f64::from(*v)).collect()),
        ("bto", bases.to.iter().map(|v| f64::from(*v)).collect()),
    ] {
        r.upsert_column(id, &values).unwrap();
    }
    let e = cartoon_scene::extent(&trace);
    let span = e.iter().map(|(lo, hi)| hi - lo).fold(0.0, f64::max) + 8.0;
    let lo = [0, 1, 2].map(|k| 0.5 * (e[k].0 + e[k].1) - 0.5 * span);
    let series = vec![
        SeriesConfig::cartoon("cartoon", "cx", "cy", "cz", "ss").with_render_type(
            DataRenderType::Cartoon(
                CartoonSeries::new("ss")
                    .with_chain(Some("chain".into()))
                    .with_style(Some(
                        CartoonStyle::new()
                            .with_color(CartoonColor::Structure)
                            .with_material(renderer::Material::Ceramic),
                    )),
            ),
        ),
        SeriesConfig::molecule("bases", "bx", "by", "bz", "bel").with_render_type(
            DataRenderType::Molecule(
                MoleculeSeries::new("bel")
                    .with_bonds(Some(MoleculeBonds::new("bfrom", "bto")))
                    .with_style(Some(
                        MoleculeStyle::new().with_representation(MoleculeRepresentation::Licorice),
                    )),
            ),
        ),
    ];
    (trace, series, lo, span)
}

/// The pixels where two images differ in colour, and whether their alpha
/// (every coverage edge of every series) is the same byte for byte.
fn compare(a: &RasterImage, b: &RasterImage) -> (usize, bool) {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let mut changed = 0;
    let mut alpha = true;
    for (p, q) in a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)) {
        if p[..3] != q[..3] {
            changed += 1;
        }
        alpha &= p[3] == q[3];
    }
    (changed, alpha)
}

/// Rule 1: each effect, and all three, change only colour. The alpha of
/// the export, which carries every series' coverage edge, is the same byte
/// for byte as with the effects off, at 1x and 2x; the colour changes.
#[test]
fn each_effect_changes_colour_only() {
    let mut r = renderer();
    let (_, series, lo, span) = complex(&mut r);
    for scale in [1.0f32, 2.0] {
        let mut off = None;
        for (name, view) in variants() {
            let config = chart(lo, span, view);
            let img = export(&mut r, &config, &series, scale);
            save(&format!("lighting_complex_{name}_{scale}x"), &img);
            let Some(off) = &off else {
                off = Some(img);
                continue;
            };
            let (changed, alpha) = compare(off, &img);
            assert!(alpha, "{name} {scale}x: coverage moved");
            let need = (200.0 * scale * scale) as usize;
            assert!(changed > need, "{name} {scale}x: {changed} pixels changed");
        }
    }
}

/// Every 3D series kind takes the depth cue in its composite entry: a 3D
/// scatter, line and vector series, a surface, a molecule and a cartoon
/// each draw differently with a full-strength cue, and keep their alpha.
#[test]
fn the_depth_cue_reaches_every_3d_series() {
    let mut r = renderer();
    let (_, complex, lo, span) = complex(&mut r);
    // A helix of points across the box, with an arrow at each.
    let n = 40;
    let t: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
    let column = |f: &dyn Fn(f64) -> f64| t.iter().map(|&t| f(t)).collect::<Vec<f64>>();
    for (id, values) in [
        (
            "px",
            column(&|t| lo[0] + span * (0.5 + 0.35 * (6.0 * t).cos())),
        ),
        (
            "py",
            column(&|t| lo[1] + span * (0.5 + 0.35 * (6.0 * t).sin())),
        ),
        ("pz", column(&|t| lo[2] + span * (0.1 + 0.8 * t))),
        ("pu", column(&|_| span * 0.05)),
        ("pv", column(&|_| 0.0)),
        ("pw", column(&|_| span * 0.05)),
    ] {
        r.upsert_column(id, &values).unwrap();
    }
    // A surface over the box floor's grid.
    let g = 12;
    let gx: Vec<f64> = (0..g)
        .map(|i| lo[0] + span * i as f64 / (g - 1) as f64)
        .collect();
    let gy: Vec<f64> = (0..g)
        .map(|j| lo[1] + span * j as f64 / (g - 1) as f64)
        .collect();
    r.upsert_column("gx", &gx).unwrap();
    r.upsert_column("gy", &gy).unwrap();
    for (i, x) in gx.iter().enumerate() {
        let z: Vec<f64> = gy
            .iter()
            .map(|y| {
                lo[2] + span * (0.3 + 0.2 * ((x - lo[0]) / span * 3.0 + (y - lo[1]) / span).sin())
            })
            .collect();
        r.upsert_column(&format!("g{i}"), &z).unwrap();
    }
    let surface = SeriesConfig::new(
        "surface",
        "gx",
        "gy",
        DataRenderType::Field(
            renderer::data_config::FieldSeries::new(renderer::data_config::MatrixRef::new(
                (0..g).map(|i| format!("g{i}")).collect(),
                renderer::data_config::MatrixOrientation::ColumnsAreX,
            ))
            .with_fill(Some(
                renderer::data_config::FieldFillConfig::new()
                    .with_mode(renderer::data_config::FillMode::Continuous)
                    .with_opacity(1.0),
            )),
        ),
    );
    let points = SeriesConfig::scatter("points", "px", "py").with_z_column(Some("pz".into()));
    let line = SeriesConfig::line("line", "px", "py").with_z_column(Some("pz".into()));
    let arrows = SeriesConfig::vectors_3d("arrows", "px", "py", "pz", "pu", "pv", "pw");
    let mut cue = View3d::new()
        .with_azimuth_degrees(30.0)
        .with_elevation_degrees(16.0);
    let off = chart(lo, span, cue.clone());
    cue = cue.with_depth_cue(Some(DepthCue::new().with_start(0.0).with_strength(1.0)));
    let on = chart(lo, span, cue);
    for (name, series) in [
        ("scatter", vec![points]),
        ("line", vec![line]),
        ("vector", vec![arrows]),
        ("surface", vec![surface]),
        ("molecule", vec![complex[1].clone()]),
        ("cartoon", vec![complex[0].clone()]),
    ] {
        let mut off = off.clone();
        let mut on = on.clone();
        if name == "surface" {
            let mut bar = renderer::default::default_colorbar_options();
            bar.axis.min = lo[2];
            bar.axis.max = lo[2] + span;
            off.colorbar = Some(bar.clone());
            on.colorbar = Some(bar);
        }
        let a = export(&mut r, &off, &series, 1.0);
        let b = export(&mut r, &on, &series, 1.0);
        save(&format!("lighting_cue_{name}"), &b);
        let (changed, alpha) = compare(&a, &b);
        assert!(alpha, "{name}: the cue moved coverage");
        assert!(changed > 50, "{name}: the cue reached {changed} pixels");
    }
}

/// The cue's ends are the box's: a point keeps its colour when the other
/// data moves inside the same box, and a far point fades more than a near
/// one of the same colour.
#[test]
fn the_depth_cue_follows_the_box_not_the_data() {
    let mut r = renderer();
    let view = View3d::new()
        .with_azimuth_degrees(30.0)
        .with_elevation_degrees(16.0)
        .with_depth_cue(Some(DepthCue::new().with_start(0.0).with_strength(0.8)));
    let config = chart([0.0; 3], 1.0, view);
    // The eye is towards +x, +y (azimuth 30°) and up: the near corner is
    // (1, 1, 1) and the far one (0, 0, 0).
    let near = [0.85, 0.75, 0.8];
    let far = [0.15, 0.2, 0.2];
    let style = renderer::DataScatterStyleConfig::new()
        .with_point_color(Color::rgb(0.1, 0.3, 0.8))
        .with_point_size(14.0);
    let series = |id: &str| {
        let mut s = SeriesConfig::scatter(id, format!("{id}x"), format!("{id}y"))
            .with_z_column(Some(format!("{id}z").into()));
        s.render_type = DataRenderType::Xy(renderer::data_config::XySeries::scatter(style.clone()));
        s
    };
    let mut put = |id: &str, points: &[[f64; 3]]| {
        for (k, axis) in ["x", "y", "z"].into_iter().enumerate() {
            let values: Vec<f64> = points.iter().map(|p| p[k]).collect();
            r.upsert_column(&format!("{id}{axis}"), &values).unwrap();
        }
    };
    put("a", &[near, far]);
    put("b", &[near, [0.5, 0.5, 0.5]]);
    let a = export(&mut r, &config, &[series("a")], 1.0);
    let b = export(&mut r, &config, &[series("b")], 1.0);
    let p_near = pixel(&a, at(&config, near));
    assert_eq!(
        p_near,
        pixel(&b, at(&config, near)),
        "the data moved the cue"
    );
    let p_far = pixel(&a, at(&config, far));
    let lightness = |p: [u8; 4]| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);
    assert!(
        lightness(p_far) > lightness(p_near) + 60,
        "far {p_far:?} fades more than near {p_near:?}"
    );
}

/// Picks, hover, the picked highlight and `step_selection` with every
/// effect on: the residues under the cursor pick as with the effects off,
/// and the highlight is drawn over the outlines and the occlusion.
#[test]
fn picks_and_the_highlight_work_with_the_effects_on() {
    let mut r = renderer();
    let (trace, series, lo, span) = complex(&mut r);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let [(_, off_view), .., (_, all_view)] = variants();
    let mut answers = Vec::new();
    for view in [off_view, all_view] {
        let config = chart(lo, span, view);
        let id = r.register_chart(config.clone(), series.clone()).unwrap();
        let mut picked = Vec::new();
        for residue in [5, 20, 40, 60, 90] {
            let p = [trace.x[residue], trace.y[residue], trace.z[residue]];
            let at_p = at(&config, p);
            let request = renderer::GpuPickRequest::new(
                [at_p.0 as f32, at_p.1 as f32],
                config.chart_area.0,
                1.0,
                2.0,
            );
            show_for_pick(&mut r, id, &request);
            let data = r
                .chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve_blocking()
                .unwrap();
            let hover = r
                .chart_mut(id)
                .unwrap()
                .pick(request)
                .unwrap()
                .resolve_blocking()
                .unwrap()
                .map(|hit| (hit.series_id, hit.point_index));
            picked.push((format!("{data:?}"), hover));
        }
        answers.push(picked);
    }
    assert_eq!(answers[0], answers[1], "the effects moved a pick");
    assert!(answers[1].iter().any(|(_, hover)| hover.is_some()));

    // The picked residue is highlighted over the effects, at 1x and 2x.
    let [.., (_, all_view)] = variants();
    let config = chart(lo, span, all_view);
    let mut picked = config.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
            source_id: None,
            series_id: "cartoon".into(),
            point_index: 40,
        }]),
    );
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let plain = export(&mut r, &config, &series, scale);
        let img = export(&mut r, &picked, &series, scale);
        save(&format!("lighting_picked_{scale}x"), &img);
        let centre = at(&config, [trace.x[40], trace.y[40], trace.z[40]]);
        let mut n = 0;
        for dy in -8..=8 {
            for dx in -8..=8 {
                let p = (
                    (centre.0 + f64::from(dx)) * s,
                    (centre.1 + f64::from(dy)) * s,
                );
                if pixel(&img, p) != pixel(&plain, p) {
                    n += 1;
                }
            }
        }
        assert!(
            n > 20,
            "{scale}x: the highlight shows over the effects ({n})"
        );
    }
    let len = |id: &str| {
        (id == "cx" || id == "cy" || id == "cz" || id == "ss" || id == "chain")
            .then_some(trace.x.len())
    };
    let mut stepped = picked.clone();
    assert_eq!(stepped.step_selection(&series, 1, 0, len), Ok(true));
}

/// Outline widths and occlusion radii are logical pixels: the 2x export,
/// box-filtered down, matches the 1x one as closely as it does with the
/// effects off.
#[test]
fn widths_scale_with_the_export() {
    let mut r = renderer();
    let (_, series, lo, span) = complex(&mut r);
    let distance = |one: &RasterImage, two: &RasterImage| {
        let mut sum = 0u64;
        let mut n = 0u64;
        for y in 0..one.height {
            for x in 0..one.width {
                let i = ((y * one.width + x) * 4) as usize;
                for c in 0..3 {
                    let mut v = 0u32;
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let j = (((2 * y + dy) * two.width + 2 * x + dx) * 4) as usize;
                        v += u32::from(two.rgba[j + c]);
                    }
                    sum +=
                        u64::from((i64::from(one.rgba[i + c]) - i64::from(v / 4)).unsigned_abs());
                    n += 1;
                }
            }
        }
        sum as f64 / n as f64
    };
    let [(_, off_view), .., (_, all_view)] = variants();
    let off = chart(lo, span, off_view);
    let base = distance(
        &export(&mut r, &off, &series, 1.0),
        &export(&mut r, &off, &series, 2.0),
    );
    let on = chart(lo, span, all_view);
    let lit = distance(
        &export(&mut r, &on, &series, 1.0),
        &export(&mut r, &on, &series, 2.0),
    );
    assert!(
        lit < base * 1.6 + 0.5,
        "2x lighting departs from 1x: {lit:.3} against {base:.3} with the effects off"
    );
}

/// A 3D subplot draws its own lighting: the subplot with outlines differs
/// from one without, at 1x and 2x, and the parent panel does not.
#[test]
fn a_subplot_draws_its_own_lighting() {
    let mut r = renderer();
    let (_, series, lo, span) = complex(&mut r);
    let mut flat = chart(lo, span, View3d::new());
    flat.set_view_3d(None);
    let subplot = |view: View3d| {
        let mut c = chart(lo, span, view);
        c.chart_area = ChartArea(Rect {
            x: WIDTH,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        });
        c
    };
    let [(_, off_view), .., (_, all_view)] = variants();
    let ids: Vec<&str> = series.iter().map(|s| s.series_id.as_str()).collect();
    for scale in [1.0f32, 2.0] {
        let mut images = Vec::new();
        for view in [off_view.clone(), all_view.clone()] {
            let mut parent = Chart::new(flat.clone());
            parent.config_mut().subplots.push(
                renderer::Subplot::new(subplot(view), &ids).with_text_scale(Default::default()),
            );
            images.push(
                r.export_rgba(
                    renderer::ExportSource::chart(&parent, &series),
                    renderer::ExportOptions::document(scale),
                )
                .block_on()
                .unwrap(),
            );
        }
        save(&format!("lighting_subplot_{scale}x"), &images[1]);
        let (changed, alpha) = compare(&images[0], &images[1]);
        assert!(alpha, "{scale}x: the subplot's lighting moved coverage");
        assert!(changed > 100, "{scale}x: the subplot is lit ({changed})");
    }
}

/// The rules: each effect is held to its range when the chart is drawn.
#[test]
fn the_rules_hold_the_effects_to_their_ranges() {
    let mut r = renderer();
    let (_, series, lo, span) = complex(&mut r);
    let bad = [
        View3d::new().with_depth_cue(Some(DepthCue::new().with_strength(1.5))),
        View3d::new().with_depth_cue(Some(DepthCue::new().with_start(f32::NAN))),
        View3d::new().with_outline(Some(Outline3d::new().with_width(0.0))),
        View3d::new().with_outline(Some(Outline3d::new().with_width(9.0))),
        View3d::new().with_ambient_occlusion(Some(AmbientOcclusion::new().with_radius(0.5))),
        View3d::new().with_ambient_occlusion(Some(AmbientOcclusion::new().with_strength(-0.1))),
    ];
    for view in bad {
        let config = chart(lo, span, view.clone());
        let drawn = r
            .export_rgba(
                renderer::ExportSource::chart(&Chart::new(config), &series),
                renderer::ExportOptions::panel(1.0),
            )
            .block_on();
        assert!(drawn.is_err(), "{view:?} drew");
    }
    let [.., (_, all_view)] = variants();
    export(&mut r, &chart(lo, span, all_view), &series, 1.0);
}

/// SSOT invalidation on screen: a registered chart's cached composite is
/// drawn again when an effect is turned on, edited or turned off, and each
/// first frame matches a fresh renderer's.
#[test]
fn an_effect_edit_redraws_the_registered_chart() {
    let mut r = renderer();
    let (_, series, lo, span) = complex(&mut r);
    let [(_, off_view), .., (_, all_view)] = variants();
    let mut config = chart(lo, span, off_view.clone());
    let id = r.register_chart(config.clone(), series.clone()).unwrap();
    let request = renderer::GpuPickRequest::new([1.0, 1.0], config.chart_area.0, 1.0, 2.0);
    let mut previous = screen_rgba(&mut r, id, &request);
    let edits: [(&str, View3d); 5] = [
        (
            "occlusion",
            off_view
                .clone()
                .with_ambient_occlusion(Some(AmbientOcclusion::new())),
        ),
        (
            "occlusion strength",
            off_view
                .clone()
                .with_ambient_occlusion(Some(AmbientOcclusion::new().with_strength(1.0))),
        ),
        ("all", all_view.clone()),
        (
            "outline colour",
            all_view.with_outline(Some(Outline3d::new().with_color(Color::rgb(0.2, 0.0, 0.4)))),
        ),
        ("off", off_view),
    ];
    for (name, view) in edits {
        config.set_view_3d(Some(view));
        r.chart_mut(id).unwrap().set_config(config.clone()).unwrap();
        let actual = screen_rgba(&mut r, id, &request);
        assert_ne!(
            actual.rgba, previous.rgba,
            "{name}: the edit must be visible"
        );
        let mut fresh = renderer();
        complex(&mut fresh);
        let fresh_id = fresh
            .register_chart(config.clone(), series.clone())
            .unwrap();
        let expected = screen_rgba(&mut fresh, fresh_id, &request);
        assert_eq!(
            actual.rgba, expected.rgba,
            "{name}: first frame must match a fresh renderer"
        );
        previous = actual;
    }
}

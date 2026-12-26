//! Mutation lollipop plots (#656) and annotated MS/MS spectra (#657)
//! through the public renderer API: stems from zero with a head per
//! position (or none, for spectrum peaks), one series per class (the
//! host's split), a domain track of range bars in a subplot that follows
//! the parent's x, and a reference spectrum mirrored below the axis by a
//! subplot whose intensity axis is inverted. Nothing here is new renderer
//! code: the tests pin that the existing parts compose into both charts,
//! at 1x and 2x.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, ORANGE, RED, data_to_px, export, is_blue, is_green, is_magenta,
    is_orange, is_red, pixel_at, renderer_bgra as renderer, save,
};

use harness::ShowForPick as _;
use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::data_config::{
    BarGroups, CategoryBarDirection, DataRenderType, DataScatterStyleConfig, RangeBarSeries,
    RangeColor, ScatterShape, Stem, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{CellRef, Chart, Color, Config, Renderer, SeriesConfig, Subplot};
use test_gpu::BlockOn as _;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

/// A panel with no grid, legend, axes or labels over `x` and `y`, placed
/// `top` pixels down.
fn panel(x: (f64, f64), y: (f64, f64), top: u32) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: top,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.top_x,
        &mut config.right_y,
    ] {
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
        axis.title_option.visible = false;
    }
    (config.bottom_x.min, config.bottom_x.max) = x;
    (config.left_y.min, config.left_y.max) = y;
    config
}

/// A stem series of `x` against `y`: stems in `stem`, heads of `size` px
/// in `head` (size 0 for spectrum peaks).
fn stems(id: &str, x: &str, y: &str, head: Color, size: f32, stem: Color) -> SeriesConfig {
    SeriesConfig::new(
        id,
        x,
        y,
        DataRenderType::Xy(
            XySeries::scatter(
                DataScatterStyleConfig::new()
                    .with_point_color(head)
                    .with_point_shape(ScatterShape::CircleFilled)
                    .with_point_size(size)
                    .with_point_style_table(None)
                    .with_point_style_index_column(None)
                    .with_point_style_overrides(None)
                    .with_point_color_map(None)
                    .with_point_size_map(None),
            )
            .with_stem(Some(Stem::new().with_color(stem).with_width(3.0))),
        ),
    )
}

/// (residue, samples) of each class: missense in red, truncating in blue.
const MUTATIONS: [&[(f64, f64)]; 2] = [&[(60.0, 30.0), (210.0, 12.0)], &[(140.0, 20.0)]];
const HEADS: [Color; 2] = [RED, BLUE];
const IDS: [&str; 2] = ["missense", "truncating"];

fn upload(r: &mut Renderer, prefix: &str, classes: &[&[(f64, f64)]]) {
    for (k, class) in classes.iter().enumerate() {
        let x: Vec<f64> = class.iter().map(|m| m.0).collect();
        let y: Vec<f64> = class.iter().map(|m| m.1).collect();
        for (name, column) in [("x", &x), ("y", &y)] {
            let id = format!("{prefix}.{name}.{k}");
            r.remove_column(&id).unwrap();
            r.add_column(id, column).unwrap();
        }
    }
}

/// The lollipops of each class: green stems, heads in the class colour.
fn lollipops() -> Vec<SeriesConfig> {
    (0..2)
        .map(|k| {
            stems(
                IDS[k],
                &format!("mut.x.{k}"),
                &format!("mut.y.{k}"),
                HEADS[k],
                14.0,
                GREEN,
            )
        })
        .collect()
}

fn lollipop_config() -> Config {
    panel((0.0, 300.0), (0.0, 40.0), 0)
}

/// Each position draws its head in its class colour at its count and a
/// stem from zero below it, and nothing above the head, at 1x and 2x.
#[test]
fn lollipops_draw_a_stem_and_a_head_per_position() {
    let mut r = renderer();
    upload(&mut r, "mut", &MUTATIONS);
    let chart = Chart::new(lollipop_config());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &lollipops(), scale);
        save(&format!("lollipop-{scale}x"), &img);
        for (k, class) in MUTATIONS.iter().enumerate() {
            for &(residue, samples) in *class {
                let head = pixel_at(&img, data_to_px(&chart, residue, samples, s));
                let painted = if k == 0 {
                    is_red(&head)
                } else {
                    is_blue(&head)
                };
                assert!(painted, "head {k} at {residue} ({scale}x): {head:?}");
                let stem = pixel_at(&img, data_to_px(&chart, residue, samples * 0.4, s));
                assert!(is_green(&stem), "stem at {residue} ({scale}x): {stem:?}");
                let above = pixel_at(&img, data_to_px(&chart, residue, samples + 6.0, s));
                assert!(
                    !is_green(&above) && !is_red(&above) && !is_blue(&above),
                    "above {residue} ({scale}x): {above:?}"
                );
            }
        }
    }
}

/// The domain track: two domains as range bars on one lane, coloured by
/// row (magenta, orange), in a subplot below the lollipops that follows
/// their x.
fn with_track() -> (Config, Vec<SeriesConfig>) {
    let mut track = panel((0.0, 300.0), (-0.6, 0.6), HEIGHT);
    track.set_bar_groups(Some(
        BarGroups::new()
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.8)
            .with_bar_gap(0.0),
    ));
    let mut document = lollipop_config();
    let mut subplot = Subplot::new(track, &["domains"]);
    subplot.link_x = Some(CellRef::Parent);
    document.subplots.push(subplot);
    let domains = SeriesConfig::new(
        "domains",
        "dom.lane",
        "dom.end",
        DataRenderType::RangeBars(
            RangeBarSeries::new(MAGENTA, "dom.start")
                .with_slot_width(Some(1.0))
                .with_color_by(RangeColor::ByRow {
                    colors: vec![MAGENTA, ORANGE],
                }),
        ),
    );
    let mut all = lollipops();
    all.push(domains);
    (document, all)
}

fn upload_domains(r: &mut Renderer) {
    for (id, values) in [
        ("dom.lane", vec![0.0, 0.0]),
        ("dom.start", vec![40.0, 160.0]),
        ("dom.end", vec![120.0, 260.0]),
    ] {
        r.remove_column(id).unwrap();
        r.add_column(id, &values).unwrap();
    }
}

/// The domains draw in the track under the lollipops, each in its row's
/// colour and over its residues, at 1x and 2x; the document reads back
/// from JSON as the same value and draws the same pixels.
#[test]
fn a_domain_track_draws_under_the_lollipops_and_round_trips() {
    let mut r = renderer();
    upload(&mut r, "mut", &MUTATIONS);
    upload_domains(&mut r);
    let (document, all) = with_track();
    let track = Chart::new(document.subplot_config(0).unwrap());
    let draw = |r: &mut Renderer, config: &Config, scale: f32| {
        r.export_rgba(
            renderer::ExportSource::chart(&Chart::new(config.clone()), &all),
            renderer::ExportOptions::document(scale),
        )
        .block_on()
        .unwrap()
    };
    let json = serde_json::to_string(&document).unwrap();
    let read: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(read, document);
    assert_eq!(serde_json::to_string(&read).unwrap(), json);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = draw(&mut r, &document, scale);
        save(&format!("lollipop-track-{scale}x"), &img);
        let first = pixel_at(&img, data_to_px(&track, 80.0, 0.0, s));
        assert!(is_magenta(&first), "first domain ({scale}x): {first:?}");
        let second = pixel_at(&img, data_to_px(&track, 210.0, 0.0, s));
        assert!(is_orange(&second), "second domain ({scale}x): {second:?}");
        let gap = pixel_at(&img, data_to_px(&track, 140.0, 0.0, s));
        assert!(
            !is_magenta(&gap) && !is_orange(&gap),
            "between the domains ({scale}x): {gap:?}"
        );
        // The lollipops still draw above, in the parent.
        let head = pixel_at(
            &img,
            data_to_px(&Chart::new(document.clone()), 60.0, 30.0, s),
        );
        assert!(is_red(&head), "a head over the track ({scale}x)");
        assert!(img.rgba == draw(&mut r, &read, scale).rgba, "{scale}x");
    }
}

/// The GPU pick at `at` (document pixels at `scale`).
fn pick(
    r: &mut Renderer,
    config: &Config,
    series: &[SeriesConfig],
    scale: f32,
    at: (f64, f64),
) -> Option<(String, usize)> {
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
    let area = config.document_area();
    let request = renderer::GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: (area.width as f32 * scale) as u32,
            height: (area.height as f32 * scale) as u32,
        },
        scale,
        6.0,
    );
    let hit = test_gpu::block_on(
        r.shown(id, &request)
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
    match hit {
        Some(renderer::PickedData::Point {
            series_id,
            point_index,
            ..
        }) => Some((series_id, point_index)),
        None => None,
        Some(other) => panic!("picked {other:?}"),
    }
}

/// A click on a head picks its row in its class's series at 1x and 2x;
/// the picked position is ringed and the selection steps within its class.
#[test]
fn a_lollipop_picks_rings_and_steps_in_its_class() {
    let mut r = renderer();
    upload(&mut r, "mut", &MUTATIONS);
    let config = lollipop_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        for (k, class) in MUTATIONS.iter().enumerate() {
            for (row, &(residue, samples)) in class.iter().enumerate() {
                let at = data_to_px(&chart, residue, samples, f64::from(scale));
                assert_eq!(
                    pick(&mut r, &config, &lollipops(), scale, at),
                    Some((IDS[k].into(), row)),
                    "class {k} row {row} ({scale}x)"
                );
            }
        }
    }
    let mut picked = config.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "missense".into(),
                point_index: 0,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0)
            .with_point_radius_extra_px(3.0),
    );
    let ringed = Chart::new(picked.clone());
    let (residue, samples) = MUTATIONS[0][0];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &ringed, &lollipops(), scale);
        save(&format!("lollipop-ring-{scale}x"), &img);
        let (cx, cy) = data_to_px(&ringed, residue, samples, s);
        let (mut near, mut far) = (0, 0);
        for (i, px) in img.rgba.chunks_exact(4).enumerate() {
            if is_magenta(px) {
                let x = (i as u32 % img.width) as f64 + 0.5;
                let y = (i as u32 / img.width) as f64 + 0.5;
                if (x - cx).hypot(y - cy) < 24.0 * s {
                    near += 1;
                } else {
                    far += 1;
                }
            }
        }
        assert!(near > 20, "{scale}x: {near} ring pixels");
        assert_eq!(far, 0, "{scale}x: ring pixels away from the position");
    }
    let len = |id: &str| id.ends_with(".0").then_some(MUTATIONS[0].len());
    assert_eq!(picked.step_selection(&lollipops(), 1, 0, len), Ok(true));
    assert!(matches!(
        &picked.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { series_id, point_index: 1, .. } if series_id == "missense"
    ));
}

/// (m/z, intensity) of the measured b and y peaks, and the library's.
const MEASURED: [&[(f64, f64)]; 2] = [&[(300.0, 40.0), (900.0, 70.0)], &[(600.0, 100.0)]];
const LIBRARY: [&[(f64, f64)]; 2] = [&[(450.0, 60.0)], &[(1200.0, 90.0)]];

/// The spectrum: measured peaks as head-less stems (b red, y blue) over
/// 0..110 %, and the library's in a subplot below with its intensity axis
/// inverted, in green and orange.
fn mirrored() -> (Config, Vec<SeriesConfig>) {
    let mut mirror = panel((100.0, 1400.0), (0.0, 110.0), HEIGHT);
    mirror.left_y.inverted = true;
    let mut document = panel((100.0, 1400.0), (0.0, 110.0), 0);
    let mut subplot = Subplot::new(mirror, &["lib.b", "lib.y"]);
    subplot.link_x = Some(CellRef::Parent);
    document.subplots.push(subplot);
    let mut all: Vec<SeriesConfig> = (0..2)
        .map(|k| {
            let color = HEADS[k];
            stems(
                ["b", "y"][k],
                &format!("ms.x.{k}"),
                &format!("ms.y.{k}"),
                color,
                0.0,
                color,
            )
        })
        .collect();
    for (k, color) in [GREEN, ORANGE].into_iter().enumerate() {
        all.push(stems(
            ["lib.b", "lib.y"][k],
            &format!("lib.x.{k}"),
            &format!("lib.y.{k}"),
            color,
            0.0,
            color,
        ));
    }
    (document, all)
}

/// The mirrored subplot's pixel of (m/z, intensity): its intensity axis
/// is inverted, so zero lies at the top of its plot and the maximum at the
/// bottom.
fn mirror_px(mirror: &Chart, mz: f64, intensity: f64, scale: f64) -> (f64, f64) {
    let cfg = mirror.config();
    let (x, top) = data_to_px(mirror, mz, cfg.left_y.max, scale);
    let (_, bottom) = data_to_px(mirror, mz, cfg.left_y.min, scale);
    let t = (intensity - cfg.left_y.min) / (cfg.left_y.max - cfg.left_y.min);
    (x, top + t * (bottom - top))
}

fn upload_spectra(r: &mut Renderer) {
    upload(r, "ms", &MEASURED);
    upload(r, "lib", &LIBRARY);
}

/// The measured peaks rise from the parent's zero, the library's hang
/// down from the mirror's zero, each in its class colour and as tall as
/// its intensity, at 1x and 2x; the document round-trips through JSON.
#[test]
fn a_mirrored_library_spectrum_hangs_below_the_measured_one() {
    let mut r = renderer();
    upload_spectra(&mut r);
    let (document, all) = mirrored();
    let chart = Chart::new(document.clone());
    let mirror = Chart::new(document.subplot_config(0).unwrap());
    let draw = |r: &mut Renderer, config: &Config, scale: f32| {
        r.export_rgba(
            renderer::ExportSource::chart(&Chart::new(config.clone()), &all),
            renderer::ExportOptions::document(scale),
        )
        .block_on()
        .unwrap()
    };
    let json = serde_json::to_string(&document).unwrap();
    let read: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(read, document);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = draw(&mut r, &document, scale);
        save(&format!("msms-{scale}x"), &img);
        for (k, class) in MEASURED.iter().enumerate() {
            for &(mz, intensity) in *class {
                let mid = pixel_at(&img, data_to_px(&chart, mz, intensity * 0.5, s));
                let painted = if k == 0 { is_red(&mid) } else { is_blue(&mid) };
                assert!(painted, "measured {mz} ({scale}x): {mid:?}");
                let past = pixel_at(&img, data_to_px(&chart, mz, intensity + 6.0, s));
                assert!(!is_red(&past) && !is_blue(&past), "past {mz} ({scale}x)");
            }
        }
        for (k, class) in LIBRARY.iter().enumerate() {
            for &(mz, intensity) in *class {
                let mid = pixel_at(&img, mirror_px(&mirror, mz, intensity * 0.5, s));
                let painted = if k == 0 {
                    is_green(&mid)
                } else {
                    is_orange(&mid)
                };
                assert!(painted, "library {mz} ({scale}x): {mid:?}");
                // Below its tip (further down) nothing of it.
                let past = pixel_at(&img, mirror_px(&mirror, mz, intensity + 8.0, s));
                assert!(
                    !is_green(&past) && !is_orange(&past),
                    "past {mz} ({scale}x)"
                );
            }
        }
        assert!(img.rgba == draw(&mut r, &read, scale).rgba, "{scale}x");
    }
    // A click on a library peak's tip picks it in the mirror, and a click
    // on a measured tip picks the measured peak.
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let at = mirror_px(&mirror, 1200.0, 90.0, s);
        assert_eq!(
            pick(&mut r, &document, &all, scale, at),
            Some(("lib.y".into(), 0)),
            "library tip ({scale}x)"
        );
        let at = data_to_px(&chart, 900.0, 70.0, s);
        assert_eq!(
            pick(&mut r, &document, &all, scale, at),
            Some(("b".into(), 1)),
            "measured tip ({scale}x)"
        );
    }
}

/// A million stems draw and pick with no cap or thinning (CLAUDE.md rule
/// 10): the one tall position, alone above the others, draws where it
/// belongs and a click on its head picks its row, at 1x and 2x.
#[test]
fn a_million_stems_draw_and_pick() {
    let mut r = harness::renderer_with(256 * 1024 * 1024);
    let n = 1_000_000usize;
    let lead = 654_321usize;
    let rows: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            if i == lead {
                (150.0, 35.0)
            } else {
                (300.0 * i as f64 / n as f64, 1.0 + (i % 7) as f64)
            }
        })
        .collect();
    upload(&mut r, "mut", &[&rows, &[(140.0, 20.0)]]);
    let config = lollipop_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &lollipops(), scale);
        save(&format!("lollipop-1m-{scale}x"), &img);
        let at = data_to_px(&chart, 150.0, 35.0, f64::from(scale));
        assert!(is_red(&pixel_at(&img, at)), "the tall head ({scale}x)");
        assert_eq!(
            pick(&mut r, &config, &lollipops(), scale, at),
            Some(("missense".into(), lead)),
            "{scale}x"
        );
    }
}

//! Ridgeline and PCA biplot views (#681, #682) through the public renderer
//! API: densities as filled lines stacked by `Config::line_offsets`, and
//! sample scores as markers with gene loadings as a vector series of arrows
//! from the origin. The panel export of a chart with line offsets drew none
//! of its members before #681: the tests pin it against the document
//! export. Everything else is existing renderer code, composed at 1x and
//! 2x.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, RED, data_to_px, export, is_blue, is_green, is_red, pick_at, pixel_at,
    renderer_bgra as renderer, save,
};

use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::data_config::{
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, LineFill, LineOffsets,
    ScatterShape, VectorPivot, VectorScale, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, Config, ExportOptions, ExportSource, OverlayLayer, Renderer, SeriesConfig,
};
use test_gpu::BlockOn as _;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

/// A panel with no grid, legend, axes or labels.
fn panel(x: (f64, f64), y: (f64, f64)) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
        axis.title_option.visible = false;
    }
    (config.bottom_x.min, config.bottom_x.max) = x;
    (config.left_y.min, config.left_y.max) = y;
    config
}

// ── Ridgeline ──────────────────────────────────────────────────────────

/// The ridges' step: member `k` is drawn `k` steps down.
const STEP: f64 = -1.0;
const RIDGE_COLORS: [Color; 3] = [RED, GREEN, BLUE];

/// Three ridges over x 0..10: a bump of height 0.8 centred at 2, 5 and 8.
fn upload_ridges(r: &mut Renderer) {
    let x: Vec<f64> = (0..=200).map(|i| f64::from(i) * 0.05).collect();
    r.remove_column("ridge.x").unwrap();
    r.add_column("ridge.x", &x).unwrap();
    for k in 0..3 {
        let centre = 2.0 + 3.0 * k as f64;
        let y: Vec<f64> = x
            .iter()
            .map(|&x| {
                let d = (x - centre) / 0.8;
                if d.abs() < 3.0 {
                    0.8 * (-0.5 * d * d).exp()
                } else {
                    0.0
                }
            })
            .collect();
        let id = format!("ridge.y.{k}");
        r.remove_column(&id).unwrap();
        r.add_column(id, &y).unwrap();
    }
}

fn ridge_series() -> Vec<SeriesConfig> {
    RIDGE_COLORS
        .iter()
        .enumerate()
        .map(|(k, &color)| {
            SeriesConfig::new(
                format!("ridge.{k}"),
                "ridge.x",
                format!("ridge.y.{k}"),
                DataRenderType::Xy(XySeries::line(
                    DataLineStyleConfig::new()
                        .with_line_color(color)
                        .with_line_width(2.0)
                        .with_fill(Some(LineFill::ToBaseline(0.0)))
                        .with_fill_color(Some(color)),
                )),
            )
        })
        .collect()
}

fn ridgeline_config() -> Config {
    let mut config = panel((0.0, 10.0), (-2.4, 1.2));
    config.line_offsets = Some(
        LineOffsets::new()
            .with_series((0..3).map(|k| format!("ridge.{k}").into()).collect())
            .with_step_y(STEP),
    );
    config
}

fn export_scoped(
    r: &mut Renderer,
    config: &Config,
    series: &[SeriesConfig],
    options: ExportOptions,
) -> renderer::RasterImage {
    r.export_rgba(
        ExportSource::chart(&Chart::new(config.clone()), series),
        options,
    )
    .block_on()
    .unwrap()
}

/// Each ridge is drawn under its peak, shifted down by its member's step,
/// in a panel export as in a document export, at 1x and 2x. A panel export
/// kept only the first internal panel, so it drew none of the members:
/// this test fails on the old export.
#[test]
fn a_panel_export_draws_every_ridge() {
    let mut r = renderer();
    upload_ridges(&mut r);
    let config = ridgeline_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export_scoped(
            &mut r,
            &config,
            &ridge_series(),
            ExportOptions::panel(scale),
        );
        save(&format!("ridgeline-{scale}x"), &img);
        for k in 0..3 {
            let centre = 2.0 + 3.0 * k as f64;
            // Halfway up the peak, in the member's shifted place.
            let at = pixel_at(&img, data_to_px(&chart, centre, STEP * k as f64 + 0.4, s));
            let painted = [is_red, is_green, is_blue][k];
            assert!(painted(&at), "ridge {k} ({scale}x): {at:?}");
        }
        let document = export_scoped(
            &mut r,
            &config,
            &ridge_series(),
            ExportOptions::document(scale),
        );
        assert!(
            img.rgba == document.rgba,
            "a chart without overlays or subplots exports the same panel and document \
             ({scale}x)"
        );
    }
}

/// A panel export leaves out an overlay and the members it scales, and
/// keeps the members the base scales.
#[test]
fn a_panel_export_leaves_out_overlay_members() {
    let mut r = renderer();
    upload_ridges(&mut r);
    let mut config = ridgeline_config();
    config.overlays.push(
        OverlayLayer::new()
            .with_link_x(true)
            .with_link_y(true)
            .with_series(vec!["ridge.2".into()]),
    );
    let chart = Chart::new(config.clone());
    let panel = export_scoped(&mut r, &config, &ridge_series(), ExportOptions::panel(1.0));
    let document = export_scoped(
        &mut r,
        &config,
        &ridge_series(),
        ExportOptions::document(1.0),
    );
    save("ridgeline-overlay-panel-1x", &panel);
    for (k, base) in [(0usize, true), (1, true), (2, false)] {
        let centre = 2.0 + 3.0 * k as f64;
        let at = data_to_px(&chart, centre, STEP * k as f64 + 0.4, 1.0);
        let painted = [is_red, is_green, is_blue][k];
        assert_eq!(
            painted(&pixel_at(&panel, at)),
            base,
            "ridge {k} in the panel"
        );
        assert!(
            painted(&pixel_at(&document, at)),
            "ridge {k} in the document"
        );
    }
}

/// A click on a ridge picks its member at its unshifted sample, at 1x and
/// 2x.
#[test]
fn a_ridge_picks_its_member() {
    let mut r = renderer();
    upload_ridges(&mut r);
    let config = ridgeline_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        for k in 0..3 {
            let centre = 2.0 + 3.0 * k as f64;
            // The peak's top, on the stroke.
            let (x, y) = data_to_px(&chart, centre, STEP * k as f64 + 0.8, f64::from(scale));
            let hit = pick_at(
                &mut r,
                &config,
                &ridge_series(),
                (x as f32, y as f32),
                scale,
            );
            let (series, index) = hit.expect("the ridge picks");
            assert_eq!(series, format!("ridge.{k}"), "{scale}x");
            assert_eq!(index, (centre / 0.05).round() as usize, "{scale}x");
        }
    }
}

// ── PCA biplot ─────────────────────────────────────────────────────────

/// The scores of two conditions.
const SCORES: [&[(f64, f64)]; 2] = [&[(-5.0, 2.0), (-4.0, -3.0)], &[(5.0, 3.0), (4.0, -4.0)]];
const SCORE_COLORS: [Color; 2] = [RED, BLUE];
/// The loadings, drawn `LOADING_SCALE` score units per unit.
const LOADINGS: [(f64, f64); 2] = [(0.5, 0.0), (0.0, -0.5)];
const LOADING_SCALE: f64 = 10.0;

fn upload_biplot(r: &mut Renderer, scores: [&[(f64, f64)]; 2], loadings: &[(f64, f64)]) {
    let mut columns: Vec<(String, Vec<f64>)> = Vec::new();
    for (k, group) in scores.iter().enumerate() {
        columns.push((format!("score.x.{k}"), group.iter().map(|s| s.0).collect()));
        columns.push((format!("score.y.{k}"), group.iter().map(|s| s.1).collect()));
    }
    // The tips: each arrow's anchor and components.
    columns.push((
        "tip.x".into(),
        loadings.iter().map(|l| l.0 * LOADING_SCALE).collect(),
    ));
    columns.push((
        "tip.y".into(),
        loadings.iter().map(|l| l.1 * LOADING_SCALE).collect(),
    ));
    for (id, column) in columns {
        r.remove_column(&id).unwrap();
        r.add_column(id, &column).unwrap();
    }
}

fn biplot_series() -> Vec<SeriesConfig> {
    let mut series: Vec<SeriesConfig> = SCORE_COLORS
        .iter()
        .enumerate()
        .map(|(k, &color)| {
            SeriesConfig::new(
                format!("scores.{k}"),
                format!("score.x.{k}"),
                format!("score.y.{k}"),
                DataRenderType::Xy(XySeries::scatter(
                    DataScatterStyleConfig::new()
                        .with_point_color(color)
                        .with_point_shape(ScatterShape::SquareFilled)
                        .with_point_size(10.0),
                )),
            )
        })
        .collect();
    series.push(
        SeriesConfig::vectors("loadings", "tip.x", "tip.y", "tip.x", "tip.y")
            .pivot(VectorPivot::Tip)
            .style_vectors(|style| {
                style.color = GREEN;
                style.width_px = 3.0;
                style.scale = VectorScale::Data { factor: 1.0 };
                style.head_length_px = 10.0;
                style.head_width_px = 10.0;
            }),
    );
    series
}

fn biplot_config() -> Config {
    panel((-8.0, 8.0), (-8.0, 8.0))
}

/// Each score sits in its condition's colour and each loading's arrow runs
/// from the origin toward its tip, at 1x and 2x.
#[test]
fn scores_and_loadings_draw_in_place() {
    let mut r = renderer();
    upload_biplot(&mut r, SCORES, &LOADINGS);
    let chart = Chart::new(biplot_config());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &biplot_series(), scale);
        save(&format!("biplot-{scale}x"), &img);
        for (k, group) in SCORES.iter().enumerate() {
            for &(x, y) in *group {
                let at = pixel_at(&img, data_to_px(&chart, x, y, s));
                let painted = [is_red, is_blue][k];
                assert!(painted(&at), "score ({x}, {y}) ({scale}x): {at:?}");
            }
        }
        for &(u, v) in &LOADINGS {
            // Halfway along the shaft.
            let (x, y) = (u * LOADING_SCALE * 0.5, v * LOADING_SCALE * 0.5);
            let at = pixel_at(&img, data_to_px(&chart, x, y, s));
            assert!(is_green(&at), "loading ({u}, {v}) ({scale}x): {at:?}");
            // Past the tip, nothing.
            let (x, y) = (u * LOADING_SCALE * 1.3, v * LOADING_SCALE * 1.3);
            let past = pixel_at(&img, data_to_px(&chart, x, y, s));
            assert!(!is_green(&past), "past loading ({u}, {v}) ({scale}x)");
        }
    }
}

/// A click on a score picks its row in its condition's series and a click
/// on an arrow's shaft picks its loading (a vector's datum is its anchor,
/// here the tip, #381), at 1x and 2x; the selection steps through the
/// loadings.
#[test]
fn scores_and_loadings_pick_and_step() {
    let mut r = renderer();
    upload_biplot(&mut r, SCORES, &LOADINGS);
    let config = biplot_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        for (k, group) in SCORES.iter().enumerate() {
            for (row, &(x, y)) in group.iter().enumerate() {
                let (px, py) = data_to_px(&chart, x, y, s);
                assert_eq!(
                    pick_at(
                        &mut r,
                        &config,
                        &biplot_series(),
                        (px as f32, py as f32),
                        scale
                    ),
                    Some((format!("scores.{k}"), row)),
                    "score {k}/{row} ({scale}x)"
                );
            }
        }
        for (row, &(u, v)) in LOADINGS.iter().enumerate() {
            let (px, py) = data_to_px(&chart, u * LOADING_SCALE * 0.6, v * LOADING_SCALE * 0.6, s);
            assert_eq!(
                pick_at(
                    &mut r,
                    &config,
                    &biplot_series(),
                    (px as f32, py as f32),
                    scale
                ),
                Some(("loadings".into(), row)),
                "loading {row} ({scale}x)"
            );
        }
    }
    let mut picked = config.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "loadings".into(),
                point_index: 0,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0),
    );
    // The picked arrow is ringed at its datum, the tip, and nothing else.
    let ringed = Chart::new(picked.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &ringed, &biplot_series(), scale);
        save(&format!("biplot-ring-{scale}x"), &img);
        let centre = data_to_px(
            &ringed,
            LOADINGS[0].0 * LOADING_SCALE,
            LOADINGS[0].1 * LOADING_SCALE,
            s,
        );
        let (mut near, mut far) = (0, 0);
        for (i, px) in img.rgba.chunks_exact(4).enumerate() {
            if harness::is_magenta(px) {
                let x = (i as u32 % img.width) as f64 + 0.5;
                let y = (i as u32 / img.width) as f64 + 0.5;
                if (x - centre.0).hypot(y - centre.1) < 20.0 * s {
                    near += 1;
                } else {
                    far += 1;
                }
            }
        }
        assert!(near > 20, "{scale}x: {near} highlight pixels");
        assert_eq!(far, 0, "{scale}x: highlight pixels away from the pick");
    }
    let len = |id: &str| ["tip.x", "tip.y"].contains(&id).then_some(LOADINGS.len());
    assert_eq!(picked.step_selection(&biplot_series(), 1, 0, len), Ok(true));
    assert!(matches!(
        &picked.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { series_id, point_index: 1, .. } if series_id == "loadings"
    ));
}

/// Both documents and their series read back from JSON as the same values
/// and draw the same pixels at 1x and 2x.
#[test]
fn the_documents_round_trip() {
    let mut r = renderer();
    upload_ridges(&mut r);
    upload_biplot(&mut r, SCORES, &LOADINGS);
    for (config, series) in [
        (ridgeline_config(), ridge_series()),
        (biplot_config(), biplot_series()),
    ] {
        let json = serde_json::to_string(&config).unwrap();
        let read: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(read, config);
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
        let json = serde_json::to_string(&series).unwrap();
        let read_series: Vec<SeriesConfig> = serde_json::from_str(&json).unwrap();
        assert_eq!(read_series, series);
        for scale in [1.0f32, 2.0] {
            let before = export(&mut r, &Chart::new(config.clone()), &series, scale);
            let after = export(&mut r, &Chart::new(read.clone()), &read_series, scale);
            assert!(before.rgba == after.rgba, "{scale}x");
        }
    }
}

/// A million scores and a hundred thousand loadings draw and pick with no
/// cap or thinning (CLAUDE.md rule 10): a lone score far from the others
/// and a lone loading pointing away from the rest pick their rows, at 1x
/// and 2x.
#[test]
fn many_scores_and_loadings_draw_and_pick() {
    let mut r = harness::renderer_with(128 * 1024 * 1024);
    let n = 1_000_000usize;
    let lone = 654_321usize;
    let scores: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            if i == lone {
                (6.0, 6.0)
            } else {
                (
                    -6.0 + (i % 1000) as f64 * 0.004,
                    -6.0 + (i / 1000) as f64 * 0.004,
                )
            }
        })
        .collect();
    let m = 100_000usize;
    let lone_loading = 54_321usize;
    let loadings: Vec<(f64, f64)> = (0..m)
        .map(|i| {
            if i == lone_loading {
                (-0.6, 0.6)
            } else {
                (0.3, -0.3)
            }
        })
        .collect();
    upload_biplot(&mut r, [&scores, &[(0.0, 7.5)]], &loadings);
    let config = biplot_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &biplot_series(), scale);
        save(&format!("biplot-many-{scale}x"), &img);
        let (x, y) = data_to_px(&chart, 6.0, 6.0, s);
        assert!(is_red(&pixel_at(&img, (x, y))), "the lone score ({scale}x)");
        assert_eq!(
            pick_at(
                &mut r,
                &config,
                &biplot_series(),
                (x as f32, y as f32),
                scale
            ),
            Some(("scores.0".into(), lone)),
            "{scale}x"
        );
        let (x, y) = data_to_px(&chart, -3.0, 3.0, s);
        assert_eq!(
            pick_at(
                &mut r,
                &config,
                &biplot_series(),
                (x as f32, y as f32),
                scale
            ),
            Some(("loadings".into(), lone_loading)),
            "{scale}x"
        );
    }
}

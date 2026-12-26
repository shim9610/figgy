//! Single-cell trajectories and pseudotime trends (#680) through the
//! public renderer API: cells coloured by their pseudotime column through
//! the colourbar, the host's trajectory curve as a line over them with an
//! arrowhead annotation along it, and a gene's expression against
//! pseudotime with its host-smoothed trend. Nothing here is new renderer
//! code: the tests pin that the existing parts compose into the charts,
//! at 1x and 2x.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    MAGENTA, RED, data_to_px, export, is_magenta, is_red, pixel_at, renderer_bgra as renderer, save,
};

use harness::ShowForPick as _;
use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::data_config::{
    DataLineStyleConfig, DataRenderType, DataScatterStyleConfig, PointColorMap, ScatterShape,
    XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Anchor, Annotation, AnnotationKind, AnnotationLineStyle, ArrowStyle, Chart, Color, ColorMap,
    Config, Renderer, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

/// A panel with no grid, legend, axes or labels over `x` and `y`, the
/// colourbar mapping 0..1 through viridis but not drawn.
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
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Viridis;
    bar.axis.min = 0.0;
    bar.axis.max = 1.0;
    bar.visible = false;
    config.colorbar = Some(bar);
    config
}

/// Viridis' ends: dark purple at 0, yellow at 1.
fn is_early(p: &[u8]) -> bool {
    p[3] > 200 && p[0] < 110 && p[1] < 60 && p[2] > 60 && p[2] < 140
}

fn is_late(p: &[u8]) -> bool {
    p[3] > 200 && p[0] > 200 && p[1] > 190 && p[2] < 90
}

fn is_ink(p: &[u8]) -> bool {
    p[3] > 200 && p[0] < 60 && p[1] < 60 && p[2] < 60
}

/// (x, y, pseudotime) of the cells.
const CELLS: [(f64, f64, f64); 4] = [
    (-8.0, 4.0, 0.0),
    (-4.0, -4.0, 0.05),
    (6.0, 5.0, 1.0),
    (7.0, -5.0, 0.95),
];

fn upload(r: &mut Renderer, cells: &[(f64, f64, f64)]) {
    let x: Vec<f64> = cells.iter().map(|c| c.0).collect();
    let y: Vec<f64> = cells.iter().map(|c| c.1).collect();
    let t: Vec<f64> = cells.iter().map(|c| c.2).collect();
    for (id, column) in [("x", &x), ("y", &y), ("t", &t)] {
        r.remove_column(id).unwrap();
        r.add_column(id, column).unwrap();
    }
    for (id, values) in [("path.x", vec![-9.0, 0.0, 9.0]), ("path.y", vec![0.0; 3])] {
        r.remove_column(id).unwrap();
        r.add_column(id, &values).unwrap();
    }
}

fn cells() -> SeriesConfig {
    SeriesConfig::new(
        "cells",
        "x",
        "y",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(RED)
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(14.0)
                .with_point_color_map(Some(PointColorMap::new("t"))),
        )),
    )
}

/// The trajectory: a black line along y = 0 with an arrowhead at x = 4.
fn path() -> SeriesConfig {
    SeriesConfig::new(
        "path",
        "path.x",
        "path.y",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(Color::BLACK)
                .with_line_width(4.0),
        )),
    )
}

fn trajectory_config() -> Config {
    let mut config = panel((-10.0, 10.0), (-8.0, 8.0));
    config.annotations.items = vec![Annotation::new(AnnotationKind::Arrow {
        from: Anchor::Data { x: 3.0, y: 0.0 },
        to: Anchor::Data { x: 4.0, y: 0.0 },
        style: ArrowStyle::new()
            .with_line(
                AnnotationLineStyle::new()
                    .with_color(Color::BLACK)
                    .with_width(4.0),
            )
            .with_head_length(16.0)
            .with_head_width(16.0),
        text: None,
    })];
    config
}

/// Each cell takes its pseudotime's colour (early purple, late yellow);
/// the trajectory line and its arrowhead draw over them, at 1x and 2x.
#[test]
fn cells_take_their_pseudotime_colour_under_the_trajectory() {
    let mut r = renderer();
    upload(&mut r, &CELLS);
    let chart = Chart::new(trajectory_config());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &[cells(), path()], scale);
        save(&format!("trajectory-{scale}x"), &img);
        for &(x, y, t) in &CELLS {
            let p = pixel_at(&img, data_to_px(&chart, x, y, s));
            let ok = if t < 0.5 { is_early(&p) } else { is_late(&p) };
            assert!(ok, "cell at ({x}, {y}), time {t} ({scale}x): {p:?}");
        }
        for x in [-6.0, 7.0] {
            let p = pixel_at(&img, data_to_px(&chart, x, 0.0, s));
            assert!(is_ink(&p), "the path at {x} ({scale}x): {p:?}");
        }
        // The arrowhead widens the path around its tip: ink above the line.
        let (hx, hy) = data_to_px(&chart, 4.0, 0.0, s);
        let p = pixel_at(&img, (hx - 12.0 * s, hy - 4.0 * s));
        assert!(is_ink(&p), "the arrowhead ({scale}x): {p:?}");
        let (lx, ly) = data_to_px(&chart, -6.0, 0.0, s);
        let p = pixel_at(&img, (lx, ly - 5.0 * s));
        assert!(!is_ink(&p), "no head elsewhere ({scale}x): {p:?}");
    }
}

/// The GPU pick at `at` (canvas pixels at `scale`).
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
    let request = renderer::GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale) as u32,
            height: (HEIGHT as f32 * scale) as u32,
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

/// A click on a cell picks its row at 1x and 2x; the picked cell is ringed,
/// the selection steps to the next cell, and the document reads back from
/// JSON as the same value and draws the same pixels.
#[test]
fn a_cell_picks_rings_steps_and_round_trips() {
    let mut r = renderer();
    upload(&mut r, &CELLS);
    let config = trajectory_config();
    let chart = Chart::new(config.clone());
    let series = [cells(), path()];
    for scale in [1.0f32, 2.0] {
        for (row, &(x, y, _)) in CELLS.iter().enumerate() {
            let at = data_to_px(&chart, x, y, f64::from(scale));
            assert_eq!(
                pick(&mut r, &config, &series, scale, at),
                Some(("cells".into(), row)),
                "row {row} ({scale}x)"
            );
        }
    }
    let mut picked = config.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "cells".into(),
                point_index: 2,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0)
            .with_point_radius_extra_px(3.0),
    );
    let ringed = Chart::new(picked.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &ringed, &series, scale);
        save(&format!("trajectory-ring-{scale}x"), &img);
        let (cx, cy) = data_to_px(&ringed, CELLS[2].0, CELLS[2].1, s);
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
        assert_eq!(far, 0, "{scale}x: ring pixels away from the cell");
    }
    let len = |id: &str| ["x", "y", "t"].contains(&id).then_some(CELLS.len());
    assert_eq!(picked.step_selection(&series, 1, 0, len), Ok(true));
    assert!(matches!(
        &picked.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { series_id, point_index: 3, .. } if series_id == "cells"
    ));

    let json = serde_json::to_string(&config).unwrap();
    let read: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(read, config);
    for scale in [1.0f32, 2.0] {
        let a = export(&mut r, &chart, &series, scale);
        let b = export(&mut r, &Chart::new(read.clone()), &series, scale);
        assert!(a.rgba == b.rgba, "{scale}x");
    }
}

/// A gene's expression against pseudotime: the cells in red and the
/// host's trend as a magenta line through them, at 1x and 2x.
#[test]
fn a_trend_runs_through_the_expression() {
    let mut r = renderer();
    let time = [0.1, 0.3, 0.5, 0.7, 0.9];
    let value = [3.0, 2.0, 2.5, 2.0, 0.5];
    for (id, column) in [
        ("expr.t", &time[..]),
        ("expr.v", &value[..]),
        ("trend.t", &[0.0, 1.0][..]),
        ("trend.v", &[3.5, 0.0][..]),
    ] {
        r.remove_column(id).unwrap();
        r.add_column(id, &column).unwrap();
    }
    let mut config = panel((0.0, 1.0), (0.0, 4.0));
    config.colorbar = None;
    let chart = Chart::new(config);
    let points = harness::markers("expr", "expr.t", "expr.v", RED);
    let trend = SeriesConfig::new(
        "trend",
        "trend.t",
        "trend.v",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(MAGENTA)
                .with_line_width(4.0),
        )),
    );
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &[points.clone(), trend.clone()], scale);
        save(&format!("pseudotime-{scale}x"), &img);
        for (t, v) in time.iter().zip(value) {
            let p = pixel_at(&img, data_to_px(&chart, *t, v, s));
            assert!(is_red(&p), "cell at {t} ({scale}x): {p:?}");
        }
        let p = pixel_at(&img, data_to_px(&chart, 0.6, 3.5 * 0.4, s));
        assert!(is_magenta(&p), "trend ({scale}x): {p:?}");
    }
}

/// A million cells coloured by pseudotime draw and pick with no cap or
/// thinning (CLAUDE.md rule 10): the one late cell, alone in a corner,
/// draws in the late colour and a click there picks its row, at 1x and 2x.
#[test]
fn a_million_cells_draw_and_pick() {
    let mut r = harness::renderer_with(256 * 1024 * 1024);
    let n = 1_000_000usize;
    let lead = 777_777usize;
    let many: Vec<(f64, f64, f64)> = (0..n)
        .map(|i| {
            if i == lead {
                (8.0, 6.0, 1.0)
            } else {
                let u = i as f64 / n as f64;
                (
                    -9.0 + 8.0 * u,
                    -6.0 + 5.0 * ((i * 7919) % n) as f64 / n as f64,
                    0.0,
                )
            }
        })
        .collect();
    upload(&mut r, &many);
    let config = trajectory_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[cells()], scale);
        save(&format!("trajectory-1m-{scale}x"), &img);
        let at = data_to_px(&chart, 8.0, 6.0, f64::from(scale));
        assert!(is_late(&pixel_at(&img, at)), "the late cell ({scale}x)");
        assert_eq!(
            pick(&mut r, &config, &[cells()], scale, at),
            Some(("cells".into(), lead)),
            "{scale}x"
        );
    }
}

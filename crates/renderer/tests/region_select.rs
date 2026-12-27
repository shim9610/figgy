//! The region selection (#684, `ChartMut::select_region`) through the
//! public renderer API, at 1x and 2x: a box and a lasso select exactly the
//! rows drawn inside them (checked against the axes' own placement), on a
//! logarithmic axis, on an overlay with axes of its own and on a subplot;
//! rows outside the axis ranges (clipped) are never selected; a series past
//! the direct-scan size and past many 64-row words answers every row; the
//! result combines, steps and uploads as the row set the highlight draws;
//! and the refusals (an unknown series, a non-finite vertex, a 3D series, a
//! streamed source).
#![cfg(feature = "region_select")]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{BLUE, RED, markers, upload};
use test_gpu::BlockOn as _;
use test_gpu::shared_device;

use renderer::config::AxisOptions;
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Config, FiggyError, GpuPickError, OverlayLayer, RegionSelectRequest, Renderer,
    RendererDevice, RowSelection, RowSetSource, SelectionMode, SelectionRegion, View3d,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        64 * 1024 * 1024,
    )
    .expect("renderer init");
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    r
}

/// A bare chart at `(x, 0)`: x over 0..10, y over 0..100.
fn bare_at(x: u32) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 100.0);
    chart.config().clone()
}

fn bare() -> Config {
    bare_at(0)
}

/// Where `(x, y)` lands at `scale` on the axes `axes` gives for `config`.
fn placed(
    config: &Config,
    axes: impl Fn(&Config) -> (AxisOptions, AxisOptions),
    x: f64,
    y: f64,
    scale: f32,
) -> [f32; 2] {
    let scaled = config.scaled(scale);
    let area = scaled.data_area().unwrap().0;
    let (ax, ay, aw, ah) = (
        area.x as f32,
        area.y as f32,
        area.width as f32,
        area.height as f32,
    );
    let (x_axis, y_axis) = axes(&scaled);
    let fx = renderer::layout::axis_fraction(x, &x_axis, aw);
    let fy = renderer::layout::axis_fraction(y, &y_axis, ah);
    [ax + aw * fx, ay + ah * (1.0 - fy)]
}

fn base_axes(c: &Config) -> (AxisOptions, AxisOptions) {
    (c.bottom_x.clone(), c.left_y.clone())
}

fn overlay_axes(c: &Config) -> (AxisOptions, AxisOptions) {
    let (x, y) = c.scaling_axes(Some(0));
    (x.clone(), y.clone())
}

fn panel(config: &Config, scale: f32) -> Rect {
    let document = config.document_area();
    Rect {
        x: 0,
        y: 0,
        width: ((document.x + document.width) as f32 * scale) as u32,
        height: ((document.y + document.height) as f32 * scale) as u32,
    }
}

fn select(
    r: &mut Renderer,
    id: renderer::ChartId,
    config: &Config,
    series: &str,
    region: SelectionRegion<'_>,
    scale: f32,
) -> Result<RowSelection, FiggyError> {
    r.chart_mut(id)?
        .select_region(RegionSelectRequest::new(
            series,
            region,
            panel(config, scale),
            scale,
        ))?
        .resolve_blocking()
        .map_err(FiggyError::from)
}

/// Even-odd crossing test, the test's own twin of the kernel's rule.
fn inside(polygon: &[[f32; 2]], p: [f32; 2]) -> bool {
    let mut inside = false;
    let mut previous = polygon[polygon.len() - 1];
    for &current in polygon {
        if (current[1] > p[1]) != (previous[1] > p[1]) {
            let t = (p[1] - current[1]) / (previous[1] - current[1]);
            if p[0] < current[0] + t * (previous[0] - current[0]) {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

/// The distance from `p` to the polygon's nearest edge: rows closer than
/// a pixel are left out of the comparison (the draw's f32 placement and
/// the test's f64 one may round to either side).
fn edge_distance(polygon: &[[f32; 2]], p: [f32; 2]) -> f32 {
    let mut best = f32::INFINITY;
    let mut previous = polygon[polygon.len() - 1];
    for &current in polygon {
        let (dx, dy) = (current[0] - previous[0], current[1] - previous[1]);
        let len = dx * dx + dy * dy;
        let t = if len > 0.0 {
            (((p[0] - previous[0]) * dx + (p[1] - previous[1]) * dy) / len).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (x, y) = (previous[0] + t * dx, previous[1] + t * dy);
        best = best.min((p[0] - x).hypot(p[1] - y));
        previous = current;
    }
    best
}

/// A deterministic scatter of `n` points over x 0..10, y 0..100.
fn scatter(n: usize, seed: u64) -> (Vec<f64>, Vec<f64>) {
    let mut state = seed;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut xs = Vec::with_capacity(n);
    let mut ys = Vec::with_capacity(n);
    for _ in 0..n {
        xs.push(next() * 10.0);
        ys.push(next() * 100.0);
    }
    (xs, ys)
}

/// Every row the selection answers matches the oracle, except rows within
/// a pixel of an edge.
fn assert_matches(
    selection: &RowSelection,
    points: &[[f32; 2]],
    polygon: &[[f32; 2]],
    label: &str,
) {
    assert_eq!(selection.series_len() as usize, points.len(), "{label}");
    let mut checked = 0;
    for (row, &p) in points.iter().enumerate() {
        if edge_distance(polygon, p) < 1.0 {
            continue;
        }
        checked += 1;
        assert_eq!(
            selection.contains(row as u32),
            inside(polygon, p),
            "{label}: row {row} at {p:?}"
        );
    }
    assert!(checked > points.len() / 2, "{label}: most rows compared");
    assert_eq!(
        selection.rows().count() as u32,
        selection.len(),
        "{label}: len counts the rows"
    );
}

/// A box and a lasso (a concave, self-crossing star) select exactly the
/// rows drawn inside them at 1x and 2x, on a series past the direct-scan
/// size whose length is not a multiple of 64.
#[test]
fn a_box_and_a_lasso_select_the_rows_drawn_inside() {
    let mut r = renderer();
    let (xs, ys) = scatter(20_003, 7);
    upload(&mut r, "x", xs.clone());
    upload(&mut r, "y", ys.clone());
    let config = bare();
    let id = r
        .register_chart(config.clone(), vec![markers("cells", "x", "y", BLUE)])
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let points: Vec<[f32; 2]> = xs
            .iter()
            .zip(&ys)
            .map(|(&x, &y)| placed(&config, base_axes, x, y, scale))
            .collect();
        let [x0, y0] = placed(&config, base_axes, 2.0, 70.0, scale);
        let [x1, y1] = placed(&config, base_axes, 6.5, 15.0, scale);
        // Corners in either order.
        let boxed = select(
            &mut r,
            id,
            &config,
            "cells",
            SelectionRegion::Box([x1, y0, x0, y1]),
            scale,
        )
        .unwrap();
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        assert_matches(&boxed, &points, &corners, &format!("{scale}x box"));
        assert!(!boxed.is_empty());

        // A five-pointed star drawn in one stroke: its centre is enclosed
        // twice, so the even-odd rule leaves it out.
        let [cx, cy] = placed(&config, base_axes, 5.0, 50.0, scale);
        let radius = 140.0 * scale;
        let star: Vec<[f32; 2]> = (0..5)
            .map(|k| {
                let angle =
                    std::f32::consts::FRAC_PI_2 + k as f32 * 4.0 * std::f32::consts::PI / 5.0;
                [cx + radius * angle.cos(), cy - radius * angle.sin()]
            })
            .collect();
        let lasso = select(
            &mut r,
            id,
            &config,
            "cells",
            SelectionRegion::Lasso(&star),
            scale,
        )
        .unwrap();
        assert_matches(&lasso, &points, &star, &format!("{scale}x lasso"));
        assert!(
            !lasso.contains(
                points
                    .iter()
                    .position(|p| (p[0] - cx).hypot(p[1] - cy) < 10.0 * scale)
                    .unwrap() as u32
            ),
            "{scale}x: the twice-enclosed centre is out"
        );
    }
}

/// A row drawn outside the axis ranges is clipped and never selected, even
/// by a region that covers the whole canvas; a logarithmic axis places rows
/// as the draw does.
#[test]
fn clipped_rows_are_not_selected_and_log_axes_place_rows() {
    let mut r = renderer();
    upload(&mut r, "x", vec![1.0, 5.0, 12.0, -3.0, 9.0]);
    upload(&mut r, "y", vec![10.0, 50.0, 50.0, 50.0, 150.0]);
    let config = bare();
    let id = r
        .register_chart(config.clone(), vec![markers("s", "x", "y", BLUE)])
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let everything = SelectionRegion::Box([-1e6, -1e6, 1e6, 1e6]);
        let all = select(&mut r, id, &config, "s", everything, scale).unwrap();
        assert_eq!(all.rows().collect::<Vec<_>>(), vec![0, 1], "{scale}x");
    }

    let (xs, ys) = scatter(3_000, 11);
    let ys: Vec<f64> = ys.iter().map(|y| 1.0 + y * 99.0).collect();
    upload(&mut r, "lx", xs.clone());
    upload(&mut r, "ly", ys.clone());
    let mut chart = Chart::new(bare());
    chart.config_mut().left_y.scale = renderer::config::AxisScale::Logarithmic;
    chart.set_y_range(1.0, 10_000.0);
    let log = chart.config().clone();
    let id = r
        .register_chart(log.clone(), vec![markers("log", "lx", "ly", RED)])
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let points: Vec<[f32; 2]> = xs
            .iter()
            .zip(&ys)
            .map(|(&x, &y)| placed(&log, base_axes, x, y, scale))
            .collect();
        let a = placed(&log, base_axes, 1.0, 3_000.0, scale);
        let b = placed(&log, base_axes, 9.0, 30.0, scale);
        let c = placed(&log, base_axes, 3.0, 4.0, scale);
        let triangle = [a, b, c];
        let selection = select(
            &mut r,
            id,
            &log,
            "log",
            SelectionRegion::Lasso(&triangle),
            scale,
        )
        .unwrap();
        assert_matches(&selection, &points, &triangle, &format!("{scale}x log"));
    }
}

/// An overlay series is placed by its own axes, and a subplot's series
/// by its subplot's, routed by the region's first vertex.
#[test]
fn overlays_and_subplots_place_rows_on_their_own_axes() {
    let mut r = renderer();
    upload(&mut r, "bx", vec![2.0, 8.0]);
    upload(&mut r, "by", vec![20.0, 80.0]);
    upload(&mut r, "ox", vec![130.0, 150.0, 175.0]);
    upload(&mut r, "oy", vec![10.0, 25.0, 35.0]);
    let mut x_axis = AxisOptions::overlay_x("own x", RED);
    x_axis.out_margin = 50.0;
    let mut chart = Chart::new(bare());
    chart.config_mut().overlays.push(
        OverlayLayer::new()
            .with_y_axis(AxisOptions::overlay_y("own y", RED))
            .with_link_x(false)
            .with_x_axis(x_axis)
            .with_series(vec!["over".into()]),
    );
    chart.set_overlay_x_range(0, 100.0, 200.0);
    chart.set_overlay_y_range(0, 0.0, 50.0);
    let config = chart.config().clone();
    let series = vec![
        markers("base", "bx", "by", BLUE),
        markers("over", "ox", "oy", RED),
    ];
    let id = r.register_chart(config.clone(), series).unwrap();
    for scale in [1.0f32, 2.0] {
        // A box around the overlay's middle point only, in its own units.
        let [x0, y0] = placed(&config, overlay_axes, 140.0, 30.0, scale);
        let [x1, y1] = placed(&config, overlay_axes, 160.0, 20.0, scale);
        let region = SelectionRegion::Box([x0, y0, x1, y1]);
        let over = select(&mut r, id, &config, "over", region, scale).unwrap();
        assert_eq!(over.rows().collect::<Vec<_>>(), vec![1], "{scale}x overlay");
        let base = select(&mut r, id, &config, "base", region, scale).unwrap();
        assert!(base.is_empty(), "{scale}x: no base point in the box");
    }

    // A subplot beside the base panel: a box over it selects its series.
    let mut config = bare();
    config
        .subplots
        .push(renderer::Subplot::new(bare_at(WIDTH), &["side"]));
    let sub = config.subplots[0].config.clone();
    let id = r
        .register_chart(
            config.clone(),
            vec![
                markers("base", "bx", "by", BLUE),
                markers("side", "bx", "by", RED),
            ],
        )
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let [x0, y0] = placed(&sub, base_axes, 7.0, 90.0, scale);
        let [x1, y1] = placed(&sub, base_axes, 9.0, 70.0, scale);
        let region = SelectionRegion::Box([x0, y0, x1, y1]);
        let side = select(&mut r, id, &config, "side", region, scale).unwrap();
        assert_eq!(side.rows().collect::<Vec<_>>(), vec![1], "{scale}x subplot");
        assert!(matches!(
            select(&mut r, id, &config, "base", region, scale),
            Err(FiggyError::GpuPick(GpuPickError::RegionNotSupported { .. }))
        ));
    }
}

/// Selections combine by mode, step in data order, and upload as a row
/// set: the highlight drawn from a selection is the one drawn from the
/// same rows written as a plain list.
#[test]
fn selections_combine_step_and_draw_as_a_row_set() {
    let mut r = renderer();
    let xs: Vec<f64> = (0..200).map(|i| f64::from(i % 20) * 0.5 + 0.2).collect();
    let ys: Vec<f64> = (0..200).map(|i| f64::from(i / 20) * 10.0 + 4.0).collect();
    upload(&mut r, "x", xs.clone());
    upload(&mut r, "y", ys.clone());
    let config = bare();
    let id = r
        .register_chart(config.clone(), vec![markers("g", "x", "y", BLUE)])
        .unwrap();
    let left = |r: &mut Renderer| {
        let [x0, y0] = placed(&config, base_axes, 0.0, 100.0, 1.0);
        let [x1, y1] = placed(&config, base_axes, 5.0, 0.0, 1.0);
        select(
            r,
            id,
            &config,
            "g",
            SelectionRegion::Box([x0, y0, x1, y1]),
            1.0,
        )
        .unwrap()
    };
    let low = |r: &mut Renderer| {
        let [x0, y0] = placed(&config, base_axes, 0.0, 50.0, 1.0);
        let [x1, y1] = placed(&config, base_axes, 10.0, 0.0, 1.0);
        select(
            r,
            id,
            &config,
            "g",
            SelectionRegion::Box([x0, y0, x1, y1]),
            1.0,
        )
        .unwrap()
    };
    let is_left = |row: u32| xs[row as usize] < 5.0;
    let is_low = |row: u32| ys[row as usize] < 50.0;
    for (mode, rule) in [
        (
            SelectionMode::Replace,
            &(|_: bool, b: bool| b) as &dyn Fn(bool, bool) -> bool,
        ),
        (SelectionMode::Add, &|a, b| a || b),
        (SelectionMode::Subtract, &|a, b| a && !b),
        (SelectionMode::Intersect, &|a, b| a && b),
    ] {
        let mut combined = left(&mut r);
        combined.combine(&low(&mut r), mode).unwrap();
        let expected: Vec<u32> = (0..200)
            .filter(|&row| rule(is_left(row), is_low(row)))
            .collect();
        assert_eq!(combined.rows().collect::<Vec<_>>(), expected, "{mode:?}");
        assert_eq!(combined.len() as usize, expected.len(), "{mode:?}");
    }
    let selection = left(&mut r);
    let rows: Vec<u32> = selection.rows().collect();
    assert_eq!(selection.step(None, 1), Some(rows[0]));
    assert_eq!(selection.step(None, -1), rows.last().copied());
    assert_eq!(selection.step(Some(rows[3]), 2), Some(rows[5]));
    assert_eq!(selection.step(Some(rows[3]), -3), Some(rows[0]));
    assert_eq!(selection.step(Some(rows[0]), -1), None);
    assert_eq!(selection.step(Some(rows[1] - 1), 1), Some(rows[1]));
    // A selection built from rows a host holds is the same selection.
    assert_eq!(
        RowSelection::from_rows(200, rows.iter().copied().chain([rows[0], 900])).unwrap(),
        selection
    );
    // Mismatched series lengths are refused.
    assert!(
        selection
            .clone()
            .combine(&RowSelection::empty(7).unwrap(), SelectionMode::Add)
            .is_err()
    );

    // The selection uploads as a row set; the highlight it draws is the
    // highlight of the same rows written as a list.
    let highlighted = vec![markers("g", "x", "y", BLUE).with_highlight_rows(Some("sel".into()))];
    let mut images = Vec::new();
    for source in [true, false] {
        if source {
            r.upsert_row_set("sel", &RowSetSource { rows: &selection })
                .unwrap();
        } else {
            r.upsert_row_set("sel", &RowSetSource { rows: &rows })
                .unwrap();
        }
        for scale in [1.0f32, 2.0] {
            images.push(
                r.export_rgba(
                    renderer::ExportSource::chart(&Chart::new(config.clone()), &highlighted),
                    renderer::ExportOptions::document(scale),
                )
                .block_on()
                .unwrap(),
            );
        }
    }
    assert_eq!(images[0].rgba, images[2].rgba, "1x");
    assert_eq!(images[1].rgba, images[3].rgba, "2x");
    let plain = r
        .export_rgba(
            renderer::ExportSource::chart(
                &Chart::new(config.clone()),
                &[markers("g", "x", "y", BLUE)],
            ),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    assert_ne!(plain.rgba, images[0].rgba, "the selection is drawn");
}

/// The refusals: a series the chart does not have, a non-finite vertex, a
/// 3D series and a streamed source (rule 8). A lasso of fewer than three
/// vertices selects nothing.
#[test]
fn refusals_and_degenerate_regions() {
    let mut r = renderer();
    upload(&mut r, "x", vec![1.0, 2.0, 3.0]);
    upload(&mut r, "y", vec![10.0, 20.0, 30.0]);
    upload(&mut r, "z", vec![0.1, 0.2, 0.3]);
    let config = bare();
    let id = r
        .register_chart(config.clone(), vec![markers("s", "x", "y", BLUE)])
        .unwrap();
    let everything = SelectionRegion::Box([0.0, 0.0, 2000.0, 2000.0]);
    assert!(matches!(
        select(&mut r, id, &config, "missing", everything, 1.0),
        Err(FiggyError::InvalidSeriesConfig {
            kind: renderer::RuleKind::SeriesNotInChart,
            ..
        })
    ));
    assert!(matches!(
        select(
            &mut r,
            id,
            &config,
            "s",
            SelectionRegion::Lasso(&[[0.0, 0.0], [f32::NAN, 5.0], [9.0, 9.0]]),
            1.0
        ),
        Err(FiggyError::GpuPick(GpuPickError::InvalidRegion(_)))
    ));
    let two = select(
        &mut r,
        id,
        &config,
        "s",
        SelectionRegion::Lasso(&[[0.0, 0.0], [2000.0, 2000.0]]),
        1.0,
    )
    .unwrap();
    assert!(two.is_empty());
    assert_eq!(two.series_len(), 3);
    assert_eq!(
        select(&mut r, id, &config, "s", everything, 1.0)
            .unwrap()
            .len(),
        3
    );

    let mut cloud = markers("cloud", "x", "y", RED);
    cloud.z_column = Some("z".into());
    let mut view = bare();
    view.set_view_3d(Some(View3d::default()));
    let id3 = r.register_chart(view.clone(), vec![cloud]).unwrap();
    assert!(matches!(
        select(&mut r, id3, &view, "cloud", everything, 1.0),
        Err(FiggyError::GpuPick(GpuPickError::RegionNotSupported { .. }))
    ));

    r.register_streamed_columns(vec![stream_column("sx", 4), stream_column("sy", 4)])
        .unwrap();
    let ids = r
        .register_chart(config.clone(), vec![markers("st", "sx", "sy", BLUE)])
        .unwrap();
    assert!(matches!(
        select(&mut r, ids, &config, "st", everything, 1.0),
        Err(FiggyError::GpuPick(GpuPickError::ColumnNotResident(_)))
    ));
}

fn stream_column(id: &str, len: u64) -> renderer::StreamColumn {
    renderer::StreamColumn {
        id: id.into(),
        len,
        encoding: renderer::StreamEncoding::ScalarF32,
        replay: renderer::StreamReplay::RandomAccess,
        revision: 1,
        statistics: renderer::StreamStatistics::Unknown,
    }
}

/// The cost (rule 10: measured, never capped): one million rows with a
/// 64- and a 1024-vertex lasso. Printed, not asserted; the count is
/// checked against the oracle.
#[test]
fn a_million_rows_with_large_lassos() {
    let mut r = renderer();
    let (xs, ys) = scatter(1_000_000, 3);
    upload(&mut r, "x", xs.clone());
    upload(&mut r, "y", ys.clone());
    let config = bare();
    let id = r
        .register_chart(config.clone(), vec![markers("m", "x", "y", BLUE)])
        .unwrap();
    // Warm the registry and the pipeline.
    select(
        &mut r,
        id,
        &config,
        "m",
        SelectionRegion::Box([0.0, 0.0, 10.0, 10.0]),
        1.0,
    )
    .unwrap();
    let [cx, cy] = placed(&config, base_axes, 5.0, 50.0, 1.0);
    for vertices in [64usize, 1024] {
        let lasso: Vec<[f32; 2]> = (0..vertices)
            .map(|k| {
                let angle = k as f32 / vertices as f32 * std::f32::consts::TAU;
                let wobble = 1.0 + 0.3 * (angle * 7.0).sin();
                [
                    cx + 150.0 * wobble * angle.cos(),
                    cy + 120.0 * wobble * angle.sin(),
                ]
            })
            .collect();
        let started = std::time::Instant::now();
        let selection = select(
            &mut r,
            id,
            &config,
            "m",
            SelectionRegion::Lasso(&lasso),
            1.0,
        )
        .unwrap();
        let elapsed = started.elapsed();
        eprintln!(
            "region selection: 1,000,000 rows, {vertices} vertices: {elapsed:?}, {} selected",
            selection.len()
        );
        let points: Vec<[f32; 2]> = xs
            .iter()
            .zip(&ys)
            .map(|(&x, &y)| placed(&config, base_axes, x, y, 1.0))
            .collect();
        assert_matches(&selection, &points, &lasso, &format!("{vertices} vertices"));
    }
}

/// The measurement for `ci/shader-compilation.md` (run alone, in a fresh
/// process each time, `--ignored --nocapture`): the module's size in both
/// sets, the first selection of a process (the picker registry, the
/// pipeline's compile and the dispatch), a later one, and the process's
/// peak RSS after them, over 100,000 rows with a 64-vertex lasso.
#[test]
#[ignore = "measurement"]
fn measure_region_selection() {
    for set in [renderer::ShaderSet::Basic, renderer::ShaderSet::Full] {
        let set = renderer::shader_assembly::AssemblySet::from(set);
        let source = renderer::shader_assembly::module_by_set("pick_select_region", set).unwrap();
        eprintln!("measure: module {set:?} {} bytes", source.len());
    }
    let mut r = renderer();
    let (xs, ys) = scatter(100_000, 5);
    upload(&mut r, "x", xs);
    upload(&mut r, "y", ys);
    let config = bare();
    let id = r
        .register_chart(config.clone(), vec![markers("m", "x", "y", BLUE)])
        .unwrap();
    let [cx, cy] = placed(&config, base_axes, 5.0, 50.0, 1.0);
    let lasso: Vec<[f32; 2]> = (0..64)
        .map(|k| {
            let angle = k as f32 / 64.0 * std::f32::consts::TAU;
            [cx + 150.0 * angle.cos(), cy + 120.0 * angle.sin()]
        })
        .collect();
    for label in ["first", "later"] {
        let started = std::time::Instant::now();
        let selection = select(
            &mut r,
            id,
            &config,
            "m",
            SelectionRegion::Lasso(&lasso),
            1.0,
        )
        .unwrap();
        eprintln!(
            "measure: {label} selection {:.3} s ({} rows)",
            started.elapsed().as_secs_f64(),
            selection.len()
        );
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    if let Some(line) = status.lines().find(|line| line.starts_with("VmHWM")) {
        eprintln!("measure: peak {line}");
    }
}

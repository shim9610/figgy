//! A diagonal field (`FieldProjection::Diagonal`, #663, a Hi-C contact map)
//! through the public renderer API: the cells turned 45°, the mirror half
//! left undrawn, the cell pick, the selection outline, the fit and the
//! registration rules.
//!
//! The matrix is `N × N` bins of width 1 on centres `0.5, 1.5, …`, read by
//! both coordinate columns. Cell `(i, j)` is the diamond centred at
//! `((x_i + y_j) / 2, y_j − x_i)` with corners one bin to the left, right,
//! top and bottom; every assertion names the point it reads through that
//! geometry, so a cell drawn on the grid, at the mirror position or one
//! bin off fails rather than passes.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{cell, data_to_px, pixel_at as pixel, renderer_16mib as renderer, rule_of, to8};

use renderer::ColumnSource;
use renderer::config::AxisScale;
use renderer::data_config::{
    FieldFillConfig, FieldProjection, FillMode, GridLayout, MatrixOrientation, MatrixRef, Shading,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, ColorBarOptions, ColorMap, DataRenderType, DataSelectionsConfig, GpuPickRequest,
    PickedDataRef, RasterImage, Renderer, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const N: usize = 6;

const LOW: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
const HIGH: Color = Color {
    r: 0.0,
    g: 1.0,
    b: 0.0,
    a: 1.0,
};

/// Bin `k`'s centre.
fn at(k: usize) -> f64 {
    0.5 + k as f64
}

/// A distinct value per upper cell; the mirror half holds the top of the
/// ramp, which no upper cell has, so a mirror cell drawn anywhere shows.
fn z(i: usize, j: usize) -> f64 {
    if j >= i { (i * N + j) as f64 } else { 100.0 }
}

/// The diamond centre of cell `(i, j)`: `((x_i + y_j) / 2, y_j − x_i)`.
fn centre(i: usize, j: usize) -> (f64, f64) {
    ((at(i) + at(j)) / 2.0, at(j) - at(i))
}

fn upload(r: &mut Renderer) -> Vec<String> {
    let bins: Vec<f64> = (0..N).map(at).collect();
    let grid: Vec<Vec<f64>> = (0..N).map(|i| (0..N).map(|j| z(i, j)).collect()).collect();
    let ids: Vec<String> = (0..N).map(|i| format!("hic{i}")).collect();
    let mut batch: Vec<(&str, &dyn ColumnSource)> = vec![("bins", &bins)];
    for (id, column) in ids.iter().zip(&grid) {
        batch.push((id.as_str(), column));
    }
    r.add_columns(&batch).expect("matrix upload");
    ids
}

fn colorbar() -> ColorBarOptions {
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Custom {
        stops: vec![LOW, HIGH],
    };
    bar.axis.min = 0.0;
    bar.axis.max = (N * N) as f64;
    bar.axis.major_spacing = 10.0;
    bar.visible = false;
    bar
}

/// Grid, legend, colour bar and axis ink off; x covers the bins, y the
/// distances from below the diagonal (−1) to past the top corner (N).
fn chart() -> Chart {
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
    config.colorbar = Some(colorbar());
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, N as f64);
    chart.set_y_range(-1.0, N as f64 + 1.0);
    chart
}

fn diagonal(ids: &[String], layout: GridLayout, shading: Shading) -> SeriesConfig {
    SeriesConfig::new(
        "hic",
        "bins",
        "bins",
        DataRenderType::Field(
            renderer::data_config::FieldSeries::new(
                MatrixRef::new(ids.to_vec(), MatrixOrientation::ColumnsAreX)
                    .with_grid_layout(layout),
            )
            .with_fill(Some(
                FieldFillConfig::new()
                    .with_mode(FillMode::Continuous)
                    .with_shading(shading)
                    .with_opacity(1.0),
            ))
            .with_projection(FieldProjection::Diagonal),
        ),
    )
}

fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::panel(scale),
    )
    .block_on()
    .unwrap()
}

fn assert_colour_at(img: &RasterImage, at: (f64, f64), want: Color, what: &str) {
    let got = pixel(img, at).map(i32::from);
    let expected = [to8(want.r), to8(want.g), to8(want.b), to8(want.a)];
    assert!(
        got.iter().zip(expected).all(|(g, e)| (*g - e).abs() <= 2),
        "{what} at px {at:?}: got {got:?}, expected {expected:?}"
    );
}

/// No cell's colour: the ramp runs from pure red to pure green.
fn unpainted(p: [u8; 4]) -> bool {
    !(p[3] > 40 && p[2] < 40 && (p[0] > 40 || p[1] > 40))
}

/// Every upper cell is its colour at its diamond's centre and up to just
/// inside each of its four corners; just past a side corner is the
/// diagonal neighbour; below the diagonal nothing is drawn, at 1x and 2x.
#[test]
fn every_cell_is_a_diamond_above_the_diagonal() {
    let mut r = renderer();
    let ids = upload(&mut r);
    let chart = chart();
    let bar = colorbar();
    let series = [diagonal(&ids, GridLayout::Centers, Shading::Flat)];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save(&format!("diagonal-cells-{scale}x"), &img);
        assert_eq!(
            (img.width, img.height),
            (WIDTH * scale as u32, HEIGHT * scale as u32)
        );
        let px = |x: f64, y: f64| data_to_px(&chart, x, y, f64::from(scale));
        for i in 0..N {
            for j in i..N {
                let (x, d) = centre(i, j);
                let want = bar.color_for_z(z(i, j));
                let what = format!("({i}, {j}) at {scale}x");
                // A diagonal cell's lower half is cut at distance 0.
                let d_mid = if i == j { 0.5 } else { d };
                assert_colour_at(&img, px(x, d_mid), want, &format!("the centre of {what}"));
                assert_colour_at(&img, px(x, d + 0.85), want, &format!("the top of {what}"));
                // The side corners: at distance d (or, for a diagonal cell,
                // halfway up its upper half, where it is half as wide).
                let side = if i == j { 0.2 } else { 0.4 };
                assert_colour_at(
                    &img,
                    px(x - side, d_mid),
                    want,
                    &format!("the left of {what}"),
                );
                assert_colour_at(
                    &img,
                    px(x + side, d_mid),
                    want,
                    &format!("the right of {what}"),
                );
                if i != j {
                    assert_colour_at(
                        &img,
                        px(x, d - 0.85),
                        want,
                        &format!("the bottom of {what}"),
                    );
                }
                // Past the right corner: the next bin of both, (i+1, j+1).
                if j + 1 < N && d > 0.0 {
                    assert_colour_at(
                        &img,
                        px(x + 0.6, d),
                        bar.color_for_z(z(i + 1, j + 1)),
                        &format!("past the right corner of {what}"),
                    );
                }
            }
        }
        // Below the diagonal: the mirror half is not drawn.
        for k in 0..N {
            assert!(
                unpainted(pixel(&img, px(at(k), -0.5))),
                "{scale}x: below the diagonal at bin {k}"
            );
        }
    }
}

/// Edges coordinates (`n + 1` per axis) draw the same diamonds, and an
/// inverted distance axis hangs them below the diagonal.
#[test]
fn edges_and_an_inverted_axis_draw_the_same_cells() {
    let mut r = renderer();
    let ids = upload(&mut r);
    let edges: Vec<f64> = (0..=N).map(|k| k as f64).collect();
    r.add_column("edges", &edges).unwrap();
    let bar = colorbar();
    let mut series = diagonal(&ids, GridLayout::Edges, Shading::Flat);
    series.x_column = "edges".into();
    series.y_column = "edges".into();
    let mut chart = chart();
    let flat = export(&mut r, &chart, std::slice::from_ref(&series), 1.0);
    chart.config_mut().left_y.inverted = true;
    let hanging = export(&mut r, &chart, std::slice::from_ref(&series), 1.0);
    harness::save("diagonal-inverted", &hanging);
    let cfg = chart.config();
    let da = cfg.data_area().unwrap();
    // The inverted y axis maps the distance d from the top down.
    let down = |x: f64, d: f64| {
        let (px, _) = data_to_px(&chart, x, d, 1.0);
        let t = (d - cfg.left_y.min) / (cfg.left_y.max - cfg.left_y.min);
        (px, f64::from(da.y) + t * f64::from(da.height))
    };
    for (i, j) in [(0, 0), (1, 3), (2, 5), (4, 5)] {
        let (x, d) = centre(i, j);
        let d = if i == j { 0.5 } else { d };
        let want = bar.color_for_z(z(i, j));
        assert_colour_at(
            &flat,
            data_to_px(&chart, x, d, 1.0),
            want,
            &format!("edges ({i}, {j})"),
        );
        assert_colour_at(&hanging, down(x, d), want, &format!("inverted ({i}, {j})"));
    }
}

fn request(at: (f64, f64)) -> GpuPickRequest {
    GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        },
        1.0,
        0.0,
    )
}

/// The pick answers the diamond the fill painted, with the matrix indices
/// `(i, j)`, and nothing below the diagonal; the picked cell steps as any
/// matrix cell.
#[test]
fn the_pick_answers_the_painted_diamond() {
    let mut r = renderer();
    let ids = upload(&mut r);
    let chart = chart();
    let series = vec![diagonal(&ids, GridLayout::Centers, Shading::Flat)];
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(chart.config().clone(), series).unwrap();
    let mut pick = |x: f64, y: f64| {
        cell(
            test_gpu::block_on(
                r.chart_mut(id)
                    .unwrap()
                    .pick_data(request(data_to_px(&chart, x, y, 1.0)))
                    .unwrap()
                    .resolve(),
            )
            .unwrap(),
        )
    };
    for i in 0..N {
        for j in i..N {
            let (x, d) = centre(i, j);
            let d = if i == j { 0.5 } else { d };
            assert_eq!(pick(x, d), Some((i, j)), "the centre of ({i}, {j})");
        }
    }
    let (x, d) = centre(1, 3);
    assert_eq!(pick(x + 0.6, d), Some((2, 4)), "past the right corner");
    assert_eq!(pick(x - 0.6, d), Some((0, 2)), "past the left corner");
    assert_eq!(pick(x, d + 1.1), Some((0, 4)), "past the top corner");
    assert_eq!(pick(x, d - 1.1), Some((2, 2)), "past the bottom corner");
    assert_eq!(pick(at(2), -0.5), None, "below the diagonal");

    let mut stepped = chart.config().clone();
    stepped.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::MatrixCell {
                source_id: None,
                series_id: "hic".into(),
                x_index: 1,
                y_index: 3,
            }]),
        );
    let series = vec![diagonal(&ids, GridLayout::Centers, Shading::Flat)];
    assert_eq!(stepped.step_selection(&series, 1, 0, |_| Some(N)), Ok(true));
    assert!(matches!(
        stepped.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::MatrixCell {
            x_index: 2,
            y_index: 3,
            ..
        }
    ));
}

/// The selected cell's outline runs inside its diamond along the four
/// edges: every highlight pixel lies in the diamond within the stroke of
/// an edge (with a pixel of antialiasing), each edge carries some, and the
/// middle stays the cell's colour.
#[test]
fn the_selected_diamond_outlines_its_four_edges() {
    let mut r = renderer();
    let ids = upload(&mut r);
    let mut chart = chart();
    let width_px = 3.0f64;
    chart.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::MatrixCell {
                source_id: None,
                series_id: "hic".into(),
                x_index: 1,
                y_index: 4,
            }])
            .with_highlight_color(Color::new(1.0, 0.0, 1.0, 1.0))
            .with_outline_width_px(width_px as f32)
            .with_point_radius_extra_px(0.0)
            .with_contour_width_extra_px(0.0),
    );
    let bar = colorbar();
    let series = [diagonal(&ids, GridLayout::Centers, Shading::Flat)];
    let img = export(&mut r, &chart, &series, 1.0);
    harness::save("diagonal-selected", &img);
    let is_selection = |p: [u8; 4]| p[3] > 180 && p[0] > 180 && p[2] > 180 && p[1] < 80;
    // The diamond's corners on screen; its four edges as lines.
    let (x, d) = centre(1, 4);
    let px = |x: f64, y: f64| data_to_px(&chart, x, y, 1.0);
    let corners = [
        px(x - 0.5, d),
        px(x, d + 1.0),
        px(x + 0.5, d),
        px(x, d - 1.0),
    ];
    // Signed distance in pixels to edge `k` (positive inside).
    let edge = |k: usize, p: (f64, f64)| {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let len = ex.hypot(ey);
        ((p.0 - a.0) * ey - (p.1 - a.1) * ex) / len
    };
    let mut on_edge = [0usize; 4];
    let mut selected = 0usize;
    for y in 0..img.height {
        for xp in 0..img.width {
            let p = (f64::from(xp) + 0.5, f64::from(y) + 0.5);
            if !is_selection(pixel(&img, p)) {
                continue;
            }
            selected += 1;
            let distances: Vec<f64> = (0..4).map(|k| edge(k, p)).collect();
            let sign = if distances.iter().sum::<f64>() < 0.0 {
                -1.0
            } else {
                1.0
            };
            let inside: Vec<f64> = distances.iter().map(|v| v * sign).collect();
            let nearest = inside.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                nearest >= -1.0 && nearest <= width_px + 1.0,
                "highlight pixel {p:?} is {nearest:.2} px from the nearest edge"
            );
            let k = inside.iter().position(|v| *v == nearest).unwrap();
            on_edge[k] += 1;
        }
    }
    assert!(selected > 40, "the outline painted {selected} pixels");
    for (k, count) in on_edge.iter().enumerate() {
        assert!(
            *count >= 4,
            "edge {k} carries {count} of the outline's pixels"
        );
    }
    assert_colour_at(
        &img,
        px(x, d),
        bar.color_for_z(z(1, 4)),
        "the selected cell's middle",
    );
}

/// The fit covers the diamonds: x from the first bin's left edge to the
/// last one's right edge, y from the diagonal to the top corner of the
/// corner cell, whose distance is the span.
/// The cells a row set highlights (#651) on a turned heatmap are outlined
/// exactly as the same cells picked, at 1x and 2x: each diamond keeps the
/// full quad, since its grid bounds are not where it lies on screen.
#[test]
fn highlighted_diamonds_outline_as_picked_ones() {
    let mut r = renderer();
    let ids = upload(&mut r);
    let cells = [(1usize, 4usize), (3, 3), (0, 5)];
    let rows: Vec<u32> = cells
        .iter()
        .map(|&(x, y)| (y * N + x) as u32)
        .chain([10_000])
        .collect();
    r.upsert_row_set("sel", &renderer::RowSetSource { rows: &rows })
        .unwrap();
    let plain = vec![diagonal(&ids, GridLayout::Centers, Shading::Flat)];
    let mut highlighted = plain.clone();
    highlighted[0].highlight_rows = Some("sel".into());
    let look = DataSelectionsConfig::new()
        .with_highlight_color(Color::new(1.0, 0.0, 1.0, 1.0))
        .with_outline_width_px(3.0);
    let mut picked = chart();
    picked.config_mut().picked_data = Some(
        look.clone().with_refs(
            cells
                .iter()
                .map(|&(x_index, y_index)| PickedDataRef::MatrixCell {
                    source_id: None,
                    series_id: "hic".into(),
                    x_index,
                    y_index,
                })
                .collect(),
        ),
    );
    let mut linked = chart();
    linked.config_mut().picked_data = Some(look);
    for scale in [1.0f32, 2.0] {
        let want = export(&mut r, &picked, &plain, scale);
        assert!(
            want.rgba != export(&mut r, &chart(), &plain, scale).rgba,
            "{scale}x: the picked outlines draw"
        );
        let got = export(&mut r, &linked, &highlighted, scale);
        assert!(
            got.rgba == want.rgba,
            "{scale}x: highlighted diamonds outline as picked ones"
        );
    }
}

#[test]
fn the_fit_covers_the_triangle() {
    let mut r = renderer();
    let ids = upload(&mut r);
    let chart = chart();
    let series = vec![diagonal(&ids, GridLayout::Centers, Shading::Flat)];
    let id = r.register_chart(chart.config().clone(), series).unwrap();
    r.ensure_errorbar_extent_engine_blocking().unwrap();
    let resolved = r
        .chart(id)
        .unwrap()
        .begin_auto_fit_all(0.0)
        .unwrap()
        .resolve_blocking()
        .unwrap();
    r.commit_auto_fit_all(resolved).unwrap();
    let cfg = r.chart(id).unwrap().config().clone();
    assert_eq!((cfg.bottom_x.min, cfg.bottom_x.max), (0.0, N as f64));
    assert_eq!((cfg.left_y.min, cfg.left_y.max), (0.0, N as f64));
}

/// The registration rules: a logarithmic or broken axis, a 3D chart and a
/// contour are refused with their reasons; a grid heatmap on the same
/// chart is not.
#[test]
fn the_rules_name_each_rejection() {
    let mut r = renderer();
    let ids = upload(&mut r);
    let refused = |r: &mut Renderer, config: renderer::Config, series: SeriesConfig| {
        let error = r.register_chart(config, vec![series]).expect_err("refused");
        rule_of(&error).cloned()
    };
    let mut log = chart().config().clone();
    log.left_y.scale = AxisScale::Logarithmic;
    log.left_y.min = 0.1;
    assert_eq!(
        refused(
            &mut r,
            log,
            diagonal(&ids, GridLayout::Centers, Shading::Flat)
        ),
        Some(renderer::RuleKind::DiagonalAxes)
    );
    let mut three_d = chart().config().clone();
    three_d.set_view_3d(Some(renderer::View3d::default()));
    assert_eq!(
        refused(
            &mut r,
            three_d,
            diagonal(&ids, GridLayout::Centers, Shading::Flat)
        ),
        Some(renderer::RuleKind::DiagonalChart)
    );
    assert_eq!(
        refused(
            &mut r,
            chart().config().clone(),
            diagonal(&ids, GridLayout::Hexagonal, Shading::Flat)
        ),
        Some(renderer::RuleKind::DiagonalHexagonalGrid)
    );
    let mut grid = diagonal(&ids, GridLayout::Centers, Shading::Flat);
    if let DataRenderType::Field(field) = &mut grid.render_type {
        field.projection = FieldProjection::Grid;
    }
    r.register_chart(chart().config().clone(), vec![grid])
        .expect("a grid heatmap registers");
}

/// Interpolated shading blends between the four sample points around the
/// back-mapped position, as it does on the grid: halfway between the
/// centres of (1, 3) and its right neighbour (2, 4) the value is their mean.
#[test]
fn interpolated_shading_reads_the_turned_cells() {
    let mut r = renderer();
    let ids = upload(&mut r);
    let chart = chart();
    let bar = colorbar();
    let series = [diagonal(&ids, GridLayout::Centers, Shading::Interpolated)];
    let img = export(&mut r, &chart, &series, 1.0);
    let (x, d) = centre(1, 3);
    assert_colour_at(
        &img,
        data_to_px(&chart, x + 0.5, d, 1.0),
        bar.color_for_z((z(1, 3) + z(2, 4)) / 2.0),
        "halfway to the diagonal neighbour",
    );
}

//! A width for each heat map gap (#922): 2 px gaps after most rows, 8 px
//! after two chosen rows and a third width along x, at 1x and 2x; a pointer
//! in any of them picks nothing; the widths survive the document round
//! trip; and a width list of the wrong length is refused by name.
#![cfg(feature = "field")]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{pixel, to8, try_renderer};

use renderer::data_config::{
    CellGaps, FieldFillConfig, FieldSeries, GridLayout, MatrixOrientation, MatrixRef,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, ColorBarOptions, ColorMap, DataRenderType, PickedData, RasterImage, Renderer,
    SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 400;
/// Cells along x and along y.
const COLS: usize = 4;
const ROWS: usize = 6;
/// Gaps after every row but the last; rows 1 and 3 end a group.
const ROW_GAPS: [f32; ROWS - 1] = [2.0, 8.0, 2.0, 8.0, 2.0];
/// Gaps after every column but the last, all of a third width.
const COLUMN_GAP: f32 = 5.0;

fn colorbar() -> ColorBarOptions {
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Custom {
        stops: vec![
            Color::new(1.0, 0.0, 0.0, 1.0),
            Color::new(0.0, 0.0, 1.0, 1.0),
        ],
    };
    bar.axis.min = 0.0;
    bar.axis.max = (COLS * ROWS - 1) as f64;
    bar.axis.major_spacing = 4.0;
    bar
}

fn z(c: usize, row: usize) -> f64 {
    (c * ROWS + row) as f64
}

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
    chart.set_x_range(0.0, COLS as f64);
    chart.set_y_range(0.0, ROWS as f64);
    chart
}

fn fixture(r: &mut Renderer) {
    r.add_column("gx", &(0..=COLS).map(|c| c as f64).collect::<Vec<_>>())
        .unwrap();
    r.add_column("gy", &(0..=ROWS).map(|y| y as f64).collect::<Vec<_>>())
        .unwrap();
    for c in 0..COLS {
        let column: Vec<f64> = (0..ROWS).map(|row| z(c, row)).collect();
        r.add_column(&format!("z{c}"), &column).unwrap();
    }
}

fn gaps() -> CellGaps {
    CellGaps::new(
        (0..COLS as u32 - 1).collect(),
        (0..ROWS as u32 - 1).collect(),
        2.0,
    )
    .with_widths(Some(vec![COLUMN_GAP; COLS - 1]), Some(ROW_GAPS.to_vec()))
}

fn heatmap(gaps: CellGaps) -> SeriesConfig {
    let matrix = MatrixRef::new(
        (0..COLS).map(|c| format!("z{c}")).collect(),
        MatrixOrientation::ColumnsAreX,
    )
    .with_grid_layout(GridLayout::Edges);
    SeriesConfig::new(
        "field",
        "gx",
        "gy",
        DataRenderType::Field(
            FieldSeries::new(matrix)
                .with_fill(Some(FieldFillConfig::new().with_cell_gaps(Some(gaps)))),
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

/// Data `(x, y)` to export pixels at `scale`, unrounded.
fn to_px(chart: &Chart, x: f64, y: f64, scale: f32) -> (f64, f64) {
    let cfg = chart.config();
    let da = cfg.data_area().expect("data area");
    let tx = (x - cfg.bottom_x.min) / (cfg.bottom_x.max - cfg.bottom_x.min);
    let ty = (y - cfg.left_y.min) / (cfg.left_y.max - cfg.left_y.min);
    (
        (f64::from(da.x) + tx * f64::from(da.width)) * f64::from(scale),
        (f64::from(da.y + da.height) - ty * f64::from(da.height)) * f64::from(scale),
    )
}

fn at(img: &RasterImage, p: (f64, f64)) -> [i32; 4] {
    let q = pixel(img, p.0 as u32, p.1 as u32);
    [q[0].into(), q[1].into(), q[2].into(), q[3].into()]
}

fn near(got: [i32; 4], want: Color, tol: i32) -> bool {
    let want = [to8(want.r), to8(want.g), to8(want.b), to8(want.a)];
    got.iter().zip(want).all(|(g, w)| (g - w).abs() <= tol)
}

/// At 1x and 2x every gap is clear across its own width, centred on its
/// edge, and the cells beside it keep their colour just past it: 2 px and
/// 8 px gaps between rows, 5 px between columns.
#[test]
fn each_gap_draws_its_own_width_at_1x_and_2x() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    let chart = chart();
    let bar = colorbar();
    let series = vec![heatmap(gaps())];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save(&format!("heatmap_gap_widths_{scale}x"), &img);
        let under = export(&mut r, &chart, &[], scale);
        let s = f64::from(scale);
        // Rows: inside the band (half width less 0.75 px) clear, a pixel
        // and a half past it the cells' colour.
        for (row, width) in ROW_GAPS.iter().enumerate() {
            let half = f64::from(*width) * 0.5;
            let edge = to_px(&chart, 0.5, row as f64 + 1.0, scale);
            for dy in [-(half - 0.75), 0.0, half - 0.75] {
                let p = (edge.0, edge.1 + dy * s);
                assert_eq!(at(&img, p), at(&under, p), "{scale}x row gap {row} at {dy}");
            }
            // y grows upward: the row below the edge is lower on screen.
            let below = (edge.0, edge.1 + (half + 1.5) * s);
            let above = (edge.0, edge.1 - (half + 1.5) * s);
            assert!(
                near(at(&img, below), bar.color_for_z(z(0, row)), 2),
                "{scale}x row {row} {:?}",
                at(&img, below)
            );
            assert!(
                near(at(&img, above), bar.color_for_z(z(0, row + 1)), 2),
                "{scale}x row {} {:?}",
                row + 1,
                at(&img, above)
            );
        }
        // Columns: the third width.
        let half = f64::from(COLUMN_GAP) * 0.5;
        for c in 0..COLS - 1 {
            let edge = to_px(&chart, c as f64 + 1.0, 0.5, scale);
            for dx in [-(half - 0.75), 0.0, half - 0.75] {
                let p = (edge.0 + dx * s, edge.1);
                assert_eq!(
                    at(&img, p),
                    at(&under, p),
                    "{scale}x column gap {c} at {dx}"
                );
            }
            let left = (edge.0 - (half + 1.5) * s, edge.1);
            let right = (edge.0 + (half + 1.5) * s, edge.1);
            assert!(near(at(&img, left), bar.color_for_z(z(c, 0)), 2));
            assert!(near(at(&img, right), bar.color_for_z(z(c + 1, 0)), 2));
        }
        // The 8 px gap is wider than the 2 px one: 2 px from its edge is
        // clear, where the 2 px gap's cells are already drawn.
        let wide = to_px(&chart, 0.5, 2.0, scale);
        let narrow = to_px(&chart, 0.5, 1.0, scale);
        let p = (wide.0, wide.1 + 2.5 * s);
        assert_eq!(at(&img, p), at(&under, p), "{scale}x wide gap");
        let p = (narrow.0, narrow.1 + 2.5 * s);
        assert!(
            near(at(&img, p), bar.color_for_z(z(0, 0)), 2),
            "{scale}x narrow"
        );
    }
}

fn pick_at(r: &mut Renderer, id: renderer::ChartId, p: (f64, f64)) -> Option<(usize, usize)> {
    let request = renderer::GpuPickRequest::new(
        [p.0 as f32, p.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        },
        1.0,
        0.0,
    );
    match test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap()
    {
        Some(PickedData::MatrixCell {
            x_index, y_index, ..
        }) => Some((x_index, y_index)),
        None => None,
        other => panic!("{other:?}"),
    }
}

/// A pointer anywhere in a gap, at its own width, picks nothing; just past
/// it, the cell beside it.
#[test]
fn a_pointer_in_any_gap_picks_nothing() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let chart = chart();
    let id = r
        .register_chart(chart.config().clone(), vec![heatmap(gaps())])
        .unwrap();
    for (row, width) in ROW_GAPS.iter().enumerate() {
        let half = f64::from(*width) * 0.5;
        let edge = to_px(&chart, 1.5, row as f64 + 1.0, 1.0);
        for dy in [-(half - 0.75), 0.0, half - 0.75] {
            let hit = pick_at(&mut r, id, (edge.0, edge.1 + dy));
            assert_eq!(hit, None, "row gap {row} at {dy}");
        }
        let below = pick_at(&mut r, id, (edge.0, edge.1 + half + 1.5));
        assert_eq!(below, Some((1, row)), "below row gap {row}");
    }
    let half = f64::from(COLUMN_GAP) * 0.5;
    let edge = to_px(&chart, 2.0, 2.5, 1.0);
    for dx in [-(half - 0.75), 0.0, half - 0.75] {
        assert_eq!(
            pick_at(&mut r, id, (edge.0 + dx, edge.1)),
            None,
            "column gap at {dx}"
        );
    }
    assert_eq!(
        pick_at(&mut r, id, (edge.0 + half + 1.5, edge.1)),
        Some((2, 2))
    );
    r.chart_mut(id).unwrap().remove().unwrap();
}

/// The width lists survive a JSON round trip and draw the same; gaps
/// without them write neither key.
#[cfg(feature = "serde")]
#[test]
fn gap_widths_round_trip_and_draw_the_same() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    let chart = chart();
    let series = vec![heatmap(gaps())];
    let json = serde_json::to_string(&series).unwrap();
    assert!(
        json.contains("widths_x") && json.contains("widths_y"),
        "{json}"
    );
    let back: Vec<SeriesConfig> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, series);
    let plain = serde_json::to_string(&heatmap(CellGaps::new(vec![0], vec![0], 2.0))).unwrap();
    assert!(!plain.contains("widths_"), "{plain}");
    for scale in [1.0f32, 2.0] {
        let a = export(&mut r, &chart, &series, scale);
        let b = export(&mut r, &chart, &back, scale);
        assert!(a.rgba == b.rgba, "{scale}x");
    }
}

/// A width list whose length differs from its index list is refused with a
/// rule that names both; a width out of range with the cell style's rule.
#[test]
fn a_width_list_of_the_wrong_length_is_refused_by_name() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    let chart = chart();
    let mut message =
        |gaps: CellGaps| match r.register_chart(chart.config().clone(), vec![heatmap(gaps)]) {
            Err(error) => error.to_string(),
            Ok(_) => String::from("registered"),
        };
    let short_x = CellGaps::new(vec![0, 1], vec![], 2.0).with_widths(Some(vec![4.0]), None);
    let got = message(short_x);
    assert!(got.contains("widths_x as many as after_x"), "{got}");
    let long_y = CellGaps::new(vec![], vec![0], 2.0).with_widths(None, Some(vec![4.0, 4.0]));
    let got = message(long_y);
    assert!(got.contains("widths_y as many as after_y"), "{got}");
    let wide = CellGaps::new(vec![0], vec![], 2.0).with_widths(Some(vec![65.0]), None);
    let got = message(wide);
    assert!(got.contains("its gaps 0..=64"), "{got}");
}

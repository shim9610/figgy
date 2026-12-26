//! Large single-cell embeddings (#653) through the public renderer API:
//! cells as one scatter series over `f32` coordinate columns, coloured by a
//! cluster code column through the point style table or by an expression
//! column through the colourbar. Apart from the pick range check below,
//! nothing here is new renderer code: the tests pin that the existing parts
//! compose into the chart, at 1x and 2x, and that every cell draws and
//! picks at ten million.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, RED, data_to_px, export, is_blue, is_green, is_magenta, is_red, pick_at,
    pixel_at, renderer_bgra as renderer, save,
};

use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::data_config::{
    DataRenderType, DataScatterPointStyleConfig, DataScatterStyleConfig, PointColorMap,
    ScatterShape, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{Chart, Color, ColorMap, Config, Renderer, SeriesConfig};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

/// A panel with no grid, legend, axes or labels over −10..10 on both axes.
fn panel() -> Config {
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
        (axis.min, axis.max) = (-10.0, 10.0);
    }
    config
}

/// (x, y, cluster, expression) of each cell.
const CELLS: [(f32, f32, f32, f32); 6] = [
    (-6.0, 5.0, 0.0, 0.0),
    (-4.0, -3.0, 0.0, 4.0),
    (0.0, 6.0, 1.0, 0.0),
    (2.0, -5.0, 1.0, 4.0),
    (6.0, 2.0, 2.0, 0.0),
    (7.0, -6.0, 2.0, 4.0),
];
const CLUSTER_COLORS: [Color; 3] = [RED, BLUE, GREEN];

fn upload(r: &mut Renderer, cells: &[(f32, f32, f32, f32)]) {
    let columns: [(&str, Vec<f32>); 4] = [
        ("x", cells.iter().map(|c| c.0).collect()),
        ("y", cells.iter().map(|c| c.1).collect()),
        ("cluster", cells.iter().map(|c| c.2).collect()),
        ("expression", cells.iter().map(|c| c.3).collect()),
    ];
    for (id, column) in columns {
        r.remove_column(id).unwrap();
        r.add_column(id, &column).unwrap();
    }
}

fn style() -> DataScatterStyleConfig {
    DataScatterStyleConfig::new()
        .with_point_color(Color::from_rgb8(128, 128, 128))
        .with_point_shape(ScatterShape::SquareFilled)
        .with_point_size(8.0)
}

/// Every cell, coloured by its cluster through the style table.
fn by_cluster() -> Vec<SeriesConfig> {
    let table = CLUSTER_COLORS
        .iter()
        .map(|&c| DataScatterPointStyleConfig::new().with_point_color(Some(c)))
        .collect();
    vec![SeriesConfig::new(
        "cells",
        "x",
        "y",
        DataRenderType::Xy(XySeries::scatter(
            style()
                .with_point_style_table(Some(table))
                .with_point_style_index_column(Some("cluster".into())),
        )),
    )]
}

/// Every cell, coloured by its expression through a blue-to-red colourbar
/// over 0..4.
fn by_expression() -> (Config, Vec<SeriesConfig>) {
    let mut config = panel();
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Custom {
        stops: vec![BLUE, RED],
    };
    bar.axis.min = 0.0;
    bar.axis.max = 4.0;
    bar.visible = false;
    config.colorbar = Some(bar);
    let series = vec![SeriesConfig::new(
        "cells",
        "x",
        "y",
        DataRenderType::Xy(XySeries::scatter(
            style().with_point_color_map(Some(PointColorMap::new("expression"))),
        )),
    )];
    (config, series)
}

fn painted(k: usize, p: &[u8]) -> bool {
    match k {
        0 => is_red(p),
        1 => is_blue(p),
        _ => is_green(p),
    }
}

/// Each cell takes its cluster's slot colour at its position, at 1x and 2x.
#[test]
fn cells_take_their_cluster_colour() {
    let mut r = renderer();
    upload(&mut r, &CELLS);
    let chart = Chart::new(panel());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &by_cluster(), scale);
        save(&format!("single-cell-clusters-{scale}x"), &img);
        for &(x, y, k, _) in &CELLS {
            let pixel = pixel_at(&img, data_to_px(&chart, x.into(), y.into(), s));
            assert!(
                painted(k as usize, &pixel),
                "cluster {k} at ({x}, {y}) ({scale}x): {pixel:?}"
            );
        }
    }
}

/// Each cell takes its expression's colour from the colourbar: blue at 0,
/// red at 4, at 1x and 2x.
#[test]
fn cells_take_their_expression_colour() {
    let mut r = renderer();
    upload(&mut r, &CELLS);
    let (config, series) = by_expression();
    let chart = Chart::new(config);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("single-cell-expression-{scale}x"), &img);
        for &(x, y, _, level) in &CELLS {
            let pixel = pixel_at(&img, data_to_px(&chart, x.into(), y.into(), s));
            let expected = if level > 0.0 { is_red } else { is_blue };
            assert!(
                expected(&pixel),
                "expression {level} at ({x}, {y}) ({scale}x): {pixel:?}"
            );
        }
    }
}

/// A click on a cell picks its row at 1x and 2x, in either colouring; the
/// picked cell is ringed and the selection steps through the rows.
#[test]
fn a_cell_picks_rings_and_steps() {
    let mut r = renderer();
    upload(&mut r, &CELLS);
    let config = panel();
    let chart = Chart::new(config.clone());
    let (expression, expression_series) = by_expression();
    for scale in [1.0f32, 2.0] {
        for (row, &(x, y, ..)) in CELLS.iter().enumerate() {
            let (px, py) = data_to_px(&chart, x.into(), y.into(), f64::from(scale));
            let at = (px as f32, py as f32);
            assert_eq!(
                pick_at(&mut r, &config, &by_cluster(), at, scale),
                Some(("cells".into(), row)),
                "cluster colouring, row {row} ({scale}x)"
            );
            assert_eq!(
                pick_at(&mut r, &expression, &expression_series, at, scale),
                Some(("cells".into(), row)),
                "expression colouring, row {row} ({scale}x)"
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
    let (x, y, ..) = CELLS[2];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &ringed, &by_cluster(), scale);
        save(&format!("single-cell-ring-{scale}x"), &img);
        let (cx, cy) = data_to_px(&ringed, x.into(), y.into(), s);
        let (mut near, mut far) = (0, 0);
        for (i, px) in img.rgba.chunks_exact(4).enumerate() {
            if is_magenta(px) {
                let x = (i as u32 % img.width) as f64 + 0.5;
                let y = (i as u32 / img.width) as f64 + 0.5;
                if (x - cx).hypot(y - cy) < 20.0 * s {
                    near += 1;
                } else {
                    far += 1;
                }
            }
        }
        assert!(near > 20, "{scale}x: {near} ring pixels");
        assert_eq!(far, 0, "{scale}x: ring pixels away from the cell");
    }
    let len = |id: &str| ["x", "y", "cluster"].contains(&id).then_some(CELLS.len());
    assert_eq!(picked.step_selection(&by_cluster(), 1, 0, len), Ok(true));
    assert!(matches!(
        &picked.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { series_id, point_index: 3, .. } if series_id == "cells"
    ));
}

/// Both documents and their series read back from JSON as the same values
/// and draw the same pixels at 1x and 2x.
#[test]
fn the_documents_round_trip() {
    let mut r = renderer();
    upload(&mut r, &CELLS);
    let (expression, expression_series) = by_expression();
    for (config, series) in [(panel(), by_cluster()), (expression, expression_series)] {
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

/// `f32` columns that fill the column pool pick (#630): the pick checked
/// each column's range at 8 bytes a value, so a single-lane column in the
/// back half of a full pool read as running past the pool's end and every
/// pick of its series failed with a device limit error.
#[test]
fn f32_columns_that_fill_the_pool_pick() {
    let n = 400_000usize;
    let mut r = harness::renderer_with(4 * 1024 * 1024);
    // Two columns of 400,000 `f32` values take 3.2 MB of the 4 MiB pool;
    // at 8 bytes a value the second would end at 4.8 MB.
    let x: Vec<f32> = (0..n).map(|i| -9.0 + 18.0 * i as f32 / n as f32).collect();
    let mut y = vec![-9.0f32; n];
    let lone = n - 7;
    y[lone] = 8.0;
    r.add_column("x", &x).unwrap();
    r.add_column("y", &y).unwrap();
    let config = panel();
    let chart = Chart::new(config.clone());
    let series = [harness::markers("cells", "x", "y", RED)];
    for scale in [1.0f32, 2.0] {
        let (px, py) = data_to_px(&chart, x[lone].into(), 8.0, f64::from(scale));
        assert_eq!(
            pick_at(&mut r, &config, &series, (px as f32, py as f32), scale),
            Some(("cells".into(), lone)),
            "{scale}x"
        );
    }
}

/// Ten million cells draw and pick with no cap or thinning (CLAUDE.md
/// rule 10): a lone cell, far from the others, is drawn in its cluster's
/// colour where it belongs, and a click there picks its row, at 1x and 2x.
#[test]
fn ten_million_cells_draw_and_pick() {
    // Three columns of ten million `f32` values, 120 MB, fit a 128 MiB
    // storage binding (lavapipe's).
    let mut r = harness::renderer_with(128 * 1024 * 1024);
    let n = 10_000_000usize;
    let lone = 7_654_321usize;
    let mut x: Vec<f32> = Vec::with_capacity(n);
    let mut y: Vec<f32> = Vec::with_capacity(n);
    let mut cluster: Vec<f32> = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        if i == lone {
            x.push(7.0);
            y.push(7.0);
            cluster.push(1.0);
        } else {
            // A band across the lower half, in clusters 0 and 2.
            x.push(-9.0 + 18.0 * t);
            y.push(-8.0 + 6.0 * ((i % 1000) as f32 / 1000.0));
            cluster.push(if i % 2 == 0 { 0.0 } else { 2.0 });
        }
    }
    r.add_column("x", &x).unwrap();
    r.add_column("y", &y).unwrap();
    r.add_column("cluster", &cluster).unwrap();
    drop((x, y, cluster));
    let config = panel();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &by_cluster(), scale);
        save(&format!("single-cell-10m-{scale}x"), &img);
        let (px, py) = data_to_px(&chart, 7.0, 7.0, f64::from(scale));
        assert!(
            is_blue(&pixel_at(&img, (px, py))),
            "the lone cell ({scale}x)"
        );
        assert_eq!(
            pick_at(
                &mut r,
                &config,
                &by_cluster(),
                (px as f32, py as f32),
                scale
            ),
            Some(("cells".into(), lone)),
            "{scale}x"
        );
    }
}

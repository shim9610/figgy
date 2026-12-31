//! End-to-end pixel verification of a heat map's cell style (#827): a
//! border along every cell edge, gaps after chosen columns and rows, and
//! outlined cells, through the public renderer API and the headless
//! `export_rgba`, at 1x and 2x; the pick over a gap, a border and an
//! outline; edits of a registered chart; the document round trip; the
//! refusals; and lists past any size the code could once have capped
//! (rule 10).
//!
//! The colourmap is a red to green ramp; the border is blue-grey and the
//! outline magenta, so each pixel's source reads off its colour.
#![cfg(feature = "field")]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{pixel, to8, try_renderer};

use renderer::data_config::{
    CellBorder, CellGaps, CellOutlines, FieldFillConfig, FieldSeries, GridLayout,
    MatrixOrientation, MatrixRef, Shading,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, ColorBarOptions, ColorMap, DataRenderType, PickedData, RasterImage, Renderer,
    SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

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
const BORDER: Color = Color {
    r: 0.2,
    g: 0.2,
    b: 0.8,
    a: 1.0,
};
const OUTLINE: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 1.0,
    a: 1.0,
};

/// A 3 x 2 grid over x edges 0..=3 and y edges 0..=2, z 0..5.
const Z: [[f64; 2]; 3] = [[0.0, 1.0], [2.0, 3.0], [4.0, 5.0]];

fn colorbar() -> ColorBarOptions {
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Custom {
        stops: vec![LOW, HIGH],
    };
    bar.axis.min = 0.0;
    bar.axis.max = 5.0;
    bar.axis.major_spacing = 1.0;
    bar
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
    chart.set_x_range(0.0, 3.0);
    chart.set_y_range(0.0, 2.0);
    chart
}

fn fixture(r: &mut Renderer) {
    r.add_column("gx", &vec![0.0f64, 1.0, 2.0, 3.0]).unwrap();
    r.add_column("gy", &vec![0.0f64, 1.0, 2.0]).unwrap();
    for (c, column) in Z.iter().enumerate() {
        r.add_column(&format!("z{c}"), &column.to_vec()).unwrap();
    }
}

fn heatmap(fill: FieldFillConfig) -> SeriesConfig {
    let matrix = MatrixRef::new(
        vec!["z0".into(), "z1".into(), "z2".into()],
        MatrixOrientation::ColumnsAreX,
    )
    .with_grid_layout(GridLayout::Edges);
    SeriesConfig::new(
        "field",
        "gx",
        "gy",
        DataRenderType::Field(FieldSeries::new(matrix).with_fill(Some(fill))),
    )
}

/// A border 2 px wide, gaps 8 px wide after x cell 0 and y cell 0, and cell
/// (2, 1) outlined 4 px wide.
fn styled() -> FieldFillConfig {
    FieldFillConfig::new()
        .with_cell_border(Some(CellBorder::new(BORDER, 2.0)))
        .with_cell_gaps(Some(CellGaps::new(vec![0], vec![0], 8.0)))
        .with_outlined_cells(Some(CellOutlines::new(vec![[2, 1]], OUTLINE, 4.0)))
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

/// At 1x and 2x: each cell keeps its value's colour at its centre; a gap
/// shows what lies under the heat map (the same pixel of a chart without
/// it), half its width on each side of the edge; the border colours an edge
/// without a gap; and the outlined cell's stroke lies inside its edges.
#[test]
fn borders_gaps_and_outlines_draw_at_1x_and_2x() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    let chart = chart();
    let bar = colorbar();
    let series = vec![heatmap(styled())];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save(&format!("heatmap_cell_style_{scale}x"), &img);
        let under = export(&mut r, &chart, &[], scale);
        let s = f64::from(scale);
        for (c, column) in Z.iter().enumerate() {
            for (row, z) in column.iter().enumerate() {
                let p = to_px(&chart, c as f64 + 0.5, row as f64 + 0.5, scale);
                assert!(
                    near(at(&img, p), bar.color_for_z(*z), 2),
                    "{scale}x cell ({c},{row}) {:?}",
                    at(&img, p)
                );
            }
        }
        // The gap after x cell 0 (x = 1), 8 px: clear 3 px either side of
        // the edge, the cells' colour 6 px away.
        let gap = to_px(&chart, 1.0, 1.5, scale);
        for dx in [-3.0, 0.0, 3.0] {
            let p = (gap.0 + dx * s, gap.1);
            assert_eq!(at(&img, p), at(&under, p), "{scale}x x gap at {dx}");
        }
        assert!(near(
            at(&img, (gap.0 - 7.0 * s, gap.1)),
            bar.color_for_z(1.0),
            2
        ));
        assert!(near(
            at(&img, (gap.0 + 7.0 * s, gap.1)),
            bar.color_for_z(3.0),
            2
        ));
        // The gap after y cell 0 (y = 1).
        let gap = to_px(&chart, 0.5, 1.0, scale);
        for dy in [-3.0, 0.0, 3.0] {
            let p = (gap.0, gap.1 + dy * s);
            assert_eq!(at(&img, p), at(&under, p), "{scale}x y gap at {dy}");
        }
        // The border on the edge x = 2 (no gap) in the bottom row.
        let edge = to_px(&chart, 2.0, 0.5, scale);
        assert!(
            near(at(&img, edge), BORDER, 3),
            "{scale}x border {:?}",
            at(&img, edge)
        );
        // Cell (2, 1)'s outline: 2 px inside its left edge (x = 2) is
        // magenta, 8 px inside it the cell's colour.
        let left = to_px(&chart, 2.0, 1.5, scale);
        assert!(
            near(at(&img, (left.0 + 2.5 * s, left.1)), OUTLINE, 3),
            "{scale}x outline {:?}",
            at(&img, (left.0 + 2.5 * s, left.1))
        );
        assert!(near(
            at(&img, (left.0 + 8.0 * s, left.1)),
            bar.color_for_z(5.0),
            2
        ));
        // Cell (1, 1), not outlined, has no magenta at the same inset.
        let other = to_px(&chart, 1.0, 1.5, scale);
        assert!(!near(at(&img, (other.0 + 6.5 * s, other.1)), OUTLINE, 40));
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

/// A pointer in a gap picks nothing; on a border or an outline it picks the
/// cell under it.
#[test]
fn a_gap_picks_nothing_and_a_border_picks_its_cell() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let chart = chart();
    let id = r
        .register_chart(chart.config().clone(), vec![heatmap(styled())])
        .unwrap();
    let gap = to_px(&chart, 1.0, 1.5, 1.0);
    assert_eq!(pick_at(&mut r, id, gap), None, "x gap");
    assert_eq!(pick_at(&mut r, id, (gap.0 + 7.0, gap.1)), Some((1, 1)));
    let gap = to_px(&chart, 0.5, 1.0, 1.0);
    assert_eq!(pick_at(&mut r, id, gap), None, "y gap");
    let edge = to_px(&chart, 2.0, 0.5, 1.0);
    let hit = pick_at(&mut r, id, (edge.0 + 0.5, edge.1));
    assert_eq!(hit, Some((2, 0)), "border");
    let left = to_px(&chart, 2.0, 1.5, 1.0);
    assert_eq!(pick_at(&mut r, id, (left.0 + 2.5, left.1)), Some((2, 1)));
    r.chart_mut(id).unwrap().remove().unwrap();
}

/// Editing the cell style of a registered chart redraws it as a fresh chart
/// of the edited state draws, at 1x and 2x; removing it restores the plain
/// heat map exactly.
#[test]
fn a_registered_heat_map_follows_cell_style_edits() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    let chart = chart();
    let plain = vec![heatmap(FieldFillConfig::new())];
    let id = r
        .register_chart(chart.config().clone(), plain.clone())
        .unwrap();
    let registered = |r: &mut Renderer, scale: f32| {
        r.export_rgba(
            renderer::ExportSource::Registered(id),
            renderer::ExportOptions::panel(scale),
        )
        .block_on()
        .unwrap()
    };
    let before = registered(&mut r, 1.0);
    let styled = vec![heatmap(styled())];
    r.chart_mut(id).unwrap().set_series(styled.clone()).unwrap();
    for scale in [1.0f32, 2.0] {
        let a = registered(&mut r, scale);
        let b = export(&mut r, &chart, &styled, scale);
        assert!(a.rgba == b.rgba, "styled {scale}x");
    }
    assert!(registered(&mut r, 1.0).rgba != before.rgba);
    r.chart_mut(id).unwrap().set_series(plain).unwrap();
    assert!(registered(&mut r, 1.0).rgba == before.rgba, "plain again");
    r.chart_mut(id).unwrap().remove().unwrap();
}

/// The cell style survives a JSON round trip and draws the same; a plain
/// fill writes none of its keys.
#[cfg(feature = "serde")]
#[test]
fn a_cell_style_round_trips_and_draws_the_same() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    let chart = chart();
    let series = vec![heatmap(styled())];
    let json = serde_json::to_string(&series).unwrap();
    for key in ["cell_border", "cell_gaps", "outlined_cells"] {
        assert!(json.contains(key), "{json}");
    }
    let back: Vec<SeriesConfig> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, series);
    let plain = serde_json::to_string(&heatmap(FieldFillConfig::new())).unwrap();
    assert!(!plain.contains("cell_"), "{plain}");
    for scale in [1.0f32, 2.0] {
        let a = export(&mut r, &chart, &series, scale);
        let b = export(&mut r, &chart, &back, scale);
        assert!(a.rgba == b.rgba, "{scale}x");
    }
}

/// Refused: a width out of range, an unsorted list, a hexagonal lattice,
/// interpolated shading and a polar chart.
#[test]
fn a_cell_style_refuses_what_it_cannot_draw() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    let chart = chart();
    // Registration validates the series; the export draws it.
    let mut try_export = |chart: &Chart, series: SeriesConfig| {
        let series = [series];
        if let Err(error) = r.register_chart(chart.config().clone(), series.to_vec()) {
            return error.to_string();
        }
        match r
            .export_rgba(
                renderer::ExportSource::chart(chart, &series),
                renderer::ExportOptions::panel(1.0),
            )
            .block_on()
        {
            Err(error) => error.to_string(),
            Ok(_) => String::from("drawn"),
        }
    };
    let style_rule = "its gap and outline lists are strictly increasing";
    let lattice_rule = "flat-shaded heat map of rectangular cells";
    for fill in [
        FieldFillConfig::new().with_cell_border(Some(CellBorder::new(BORDER, 65.0))),
        FieldFillConfig::new().with_cell_gaps(Some(CellGaps::new(vec![1, 0], vec![], 2.0))),
        FieldFillConfig::new().with_outlined_cells(Some(CellOutlines::new(
            vec![[1, 1], [1, 1]],
            OUTLINE,
            1.0,
        ))),
        FieldFillConfig::new()
            .with_cell_border(Some(CellBorder::new(Color::new(2.0, 0.0, 0.0, 1.0), 1.0))),
    ] {
        let message = try_export(&chart, heatmap(fill));
        assert!(message.contains(style_rule), "{message}");
    }
    let interpolated = styled().with_shading(Shading::Interpolated);
    let message = try_export(&chart, heatmap(interpolated));
    assert!(message.contains(lattice_rule), "{message}");
    let mut hex = heatmap(styled());
    if let DataRenderType::Field(field) = &mut hex.render_type {
        field.matrix.grid_layout = GridLayout::Hexagonal;
    }
    let message = try_export(&chart, hex);
    assert!(message.contains(lattice_rule), "{message}");
    // A heat map turned 45° (#663) has no cell edges on the chart's axes.
    let mut diagonal = heatmap(styled());
    if let DataRenderType::Field(field) = &mut diagonal.render_type {
        field.projection = renderer::data_config::FieldProjection::Diagonal;
    }
    let message = try_export(&chart, diagonal);
    assert!(message.contains(lattice_rule), "{message}");
    let mut polar = chart.config().clone();
    polar.set_polar(Some(renderer::PolarOptions::new()));
    let message = try_export(&Chart::new(polar), heatmap(styled()));
    assert!(message.contains(lattice_rule), "{message}");
}

/// Gaps after every one of 4,000 columns and an outline on each of its
/// 8,000 cells, past any size the code could once have capped (rule 10):
/// the heat map draws, and a gap between two columns is clear.
#[test]
fn every_column_gapped_and_every_cell_outlined_draws() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    const N: u32 = 4000;
    let xs: Vec<f64> = (0..=N).map(f64::from).collect();
    r.add_column("gx", &xs).unwrap();
    r.add_column("gy", &vec![0.0f64, 1.0, 2.0]).unwrap();
    let row: Vec<f64> = (0..N).map(|i| f64::from(i % 6)).collect();
    r.add_column("r0", &row).unwrap();
    r.add_column("r1", &row).unwrap();
    let matrix = MatrixRef::new(
        vec!["r0".into(), "r1".into()],
        MatrixOrientation::ColumnsAreY,
    )
    .with_grid_layout(GridLayout::Edges);
    let cells: Vec<[u32; 2]> = (0..N).flat_map(|x| [[x, 0], [x, 1]]).collect();
    let fill = FieldFillConfig::new()
        .with_cell_gaps(Some(CellGaps::new((0..N).collect(), vec![0], 2.0)))
        .with_outlined_cells(Some(CellOutlines::new(cells, OUTLINE, 1.0)));
    let series = vec![SeriesConfig::new(
        "field",
        "gx",
        "gy",
        DataRenderType::Field(FieldSeries::new(matrix).with_fill(Some(fill))),
    )];
    let mut chart = chart();
    // Ten columns across the plot, so a gap is wider than a pixel apart.
    chart.set_x_range(100.0, 110.0);
    let img = export(&mut r, &chart, &series, 1.0);
    let under = export(&mut r, &chart, &[], 1.0);
    let gap = to_px(&chart, 105.0, 0.5, 1.0);
    assert_eq!(at(&img, gap), at(&under, gap), "gap after column 104");
    let cell = to_px(&chart, 105.5, 0.5, 1.0);
    assert!(near(
        at(&img, (cell.0, cell.1)),
        colorbar().color_for_z(3.0),
        2
    ));
}

/// Borders, gaps and outlined cells are as wide in logical pixels in a 2x
/// export as at 1x: they change about four times the ink at 2x.
#[test]
fn cell_styles_keep_their_width_at_2x() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    let chart = chart();
    let parts = [
        (
            "border",
            FieldFillConfig::new().with_cell_border(Some(CellBorder::new(BORDER, 2.0))),
        ),
        (
            "gaps",
            FieldFillConfig::new().with_cell_gaps(Some(CellGaps::new(vec![0], vec![0], 8.0))),
        ),
        (
            "outline",
            FieldFillConfig::new().with_outlined_cells(Some(CellOutlines::new(
                vec![[2, 1]],
                OUTLINE,
                4.0,
            ))),
        ),
    ];
    for (name, fill) in parts {
        let ink = |r: &mut Renderer, scale: f32| {
            let plain = export(r, &chart, &[heatmap(FieldFillConfig::new())], scale);
            let styled = export(r, &chart, &[heatmap(fill.clone())], scale);
            harness::changed_ink(&styled, &plain)
        };
        let (one, two) = (ink(&mut r, 1.0), ink(&mut r, 2.0));
        harness::assert_highlight_scales(&format!("cell {name}"), one, two);
    }
}

/// A picked cell of a styled heat map keeps its outline's logical width
/// in a 2x export.
#[test]
fn a_styled_cell_highlight_keeps_its_width_at_2x() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    harness::check_highlight_scales(
        "styled heat map",
        &mut r,
        chart().config(),
        &heatmap(styled()),
        &[],
        renderer::config::PickedDataRef::MatrixCell {
            source_id: None,
            series_id: "field".into(),
            x_index: 0,
            y_index: 1,
        },
        None,
    );
}

/// A dimmed heat map with a cell style (#1040) repaints its highlighted
/// cells with their borders, gaps and outlines (`fs_data_selection_lit`,
/// `field_body_color`): every cell highlighted over a body at opacity 0
/// draws the plain chart, at 1x and 2x.
#[test]
fn a_dimmed_cell_style_redraws_its_highlighted_cells() {
    let Some(mut r) = try_renderer() else {
        return;
    };
    fixture(&mut r);
    let chart = chart();
    let series = [heatmap(styled())];
    harness::assert_dim_redraws_rows(
        &mut r,
        &chart,
        &series,
        "field",
        &[0, 1, 2, 3, 4, 5],
        &[5, 0],
    );
}

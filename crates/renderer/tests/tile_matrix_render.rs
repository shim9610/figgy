//! End-to-end pixel verification of tile matrix series
//! (`DataRenderType::TileMatrix`, #648) through the public renderer API and
//! the headless `export_rgba`: an oncoprint (background cells, stacked
//! glyphs of one cell in entry order, a gap), a category order that moves
//! cells without touching a column, a dense heatmap through the colour bar,
//! a dot plot sized by a value column, marker glyphs, numeric axes and
//! their fit, the pick of an entry and its highlight, the streaming
//! rejection, and a registration past every size the code could once have
//! capped (rule 10).
//!
//! Every glyph has its own pure colour, flat with no outline unless a test
//! asks for one, so a colour predicate attributes every pixel. Expected
//! places come from the same data area and axis ranges the renderer draws
//! with.
#![cfg(feature = "tile_matrix")]

use std::sync::Arc;

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, RED, YELLOW, bbox, is_blue, is_green, is_magenta, is_red, is_yellow,
    pixel,
};
use test_gpu::shared_device;

use renderer::config::Category;
use renderer::data_config::{TileGlyph, TileMatrixSeries, TileOutline, TileShape, TileSizeMap};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, DataRenderType, DataSelectionsConfig, PickedDataRef, Renderer, RendererDevice,
    SeriesConfig,
};

const WIDTH: u32 = 400;
const HEIGHT: u32 = 300;
const GREY: Color = Color::from_rgb8(128, 128, 128);

fn is_grey(p: &[u8]) -> bool {
    p[3] > 200 && (i32::from(p[0]) - 128).abs() <= 6 && p[0] == p[1] && p[1] == p[2]
}

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        16 * 1024 * 1024,
    )
    .expect("renderer init")
}

fn names(prefix: &str, n: usize) -> Arc<[Category]> {
    (0..n)
        .map(|i| Category::new(format!("{prefix}{i}"), format!("{prefix} {i}")))
        .collect::<Vec<_>>()
        .into()
}

/// Grid, legend, title and axis lines off; `nx` categories along x and
/// `ny` along y.
fn chart(nx: usize, ny: usize) -> Chart {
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
    config.chart_title.visible = false;
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.line_visible = false;
    }
    config.bottom_x.categories = Some(names("s", nx));
    config.left_y.categories = Some(names("g", ny));
    Chart::new(config)
}

/// Data `(x, y)` to export pixels at `scale`: a categorical axis spans its
/// slots, `-0.5..n - 0.5`; a numeric one its range.
fn to_px(chart: &Chart, x: f64, y: f64, scale: f32) -> (f64, f64) {
    let cfg = chart.config();
    let range = |axis: &renderer::config::AxisOptions| match axis.categories.as_deref() {
        Some(names) => (-0.5, names.len() as f64 - 0.5),
        None => (axis.min, axis.max),
    };
    let (x0, x1) = range(&cfg.bottom_x);
    let (y0, y1) = range(&cfg.left_y);
    let da = cfg.data_area().expect("data area");
    let tx = (x - x0) / (x1 - x0);
    let ty = (y - y0) / (y1 - y0);
    (
        (f64::from(da.x) + tx * f64::from(da.width)) * f64::from(scale),
        (f64::from(da.y + da.height) - ty * f64::from(da.height)) * f64::from(scale),
    )
}

/// The oncoprint glyphs: an amplification (the whole cell, red), a
/// deletion (the whole cell, blue) and a mutation (the middle third, green).
fn glyphs() -> Arc<[TileGlyph]> {
    vec![
        TileGlyph::new("Amplification", RED),
        TileGlyph::new("Deletion", BLUE),
        TileGlyph::new("Missense", GREEN).with_bounds([0.0, 1.0 / 3.0, 1.0, 2.0 / 3.0]),
    ]
    .into()
}

/// Four samples by three genes: sample 0 gene 0 amplified and mutated (two
/// entries in that order), sample 1 gene 2 deleted, sample 3 gene 1
/// mutated.
fn oncoprint(r: &mut Renderer) -> SeriesConfig {
    r.add_column("col", &vec![0u32, 0, 1, 3]).unwrap();
    r.add_column("row", &vec![0u32, 0, 2, 1]).unwrap();
    r.add_column("glyph", &vec![0u32, 2, 1, 2]).unwrap();
    SeriesConfig::new(
        "onco",
        "col",
        "row",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(glyphs())
                .with_glyph_column(Some("glyph".into()))
                .with_background(Some(GREY))
                .with_cell_gap([2.0, 2.0]),
        ),
    )
}

fn export(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
) -> renderer::RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::panel(scale),
    )
    .block_on()
    .unwrap()
}

/// The export pixel at the centre of cell `(x, y)` plus `(dx, dy)` cell
/// fractions.
fn at(chart: &Chart, x: f64, y: f64, scale: f32) -> (u32, u32) {
    let (px, py) = to_px(chart, x, y, scale);
    (px as u32, py as u32)
}

/// The region of cell `(x, y)` in export pixels, end exclusive.
fn cell(chart: &Chart, x: f64, y: f64, scale: f32) -> (u32, u32, u32, u32) {
    let (x0, y1) = to_px(chart, x - 0.5, y - 0.5, scale);
    let (x1, y0) = to_px(chart, x + 0.5, y + 0.5, scale);
    (x0 as u32, y0 as u32, x1.ceil() as u32, y1.ceil() as u32)
}

/// An oncoprint draws its grey background in every empty cell, a cell's
/// glyphs over one another in entry order (the mutation bar over the
/// amplification), every glyph inside its cell less the gap, at 1x and 2x.
#[test]
fn an_oncoprint_draws_background_cells_and_stacked_glyphs() {
    let mut r = renderer();
    let series = oncoprint(&mut r);
    let chart = chart(4, 3);
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        harness::save(&format!("tile_oncoprint_{scale}x"), &img);
        // Empty cells are grey.
        for (x, y) in [(1.0, 0.0), (2.0, 1.0), (3.0, 2.0), (0.0, 2.0)] {
            let (px, py) = at(&chart, x, y, scale);
            assert!(
                is_grey(pixel(&img, px, py)),
                "{scale}x empty cell {x},{y}: {:?}",
                pixel(&img, px, py)
            );
        }
        // Sample 0 gene 0: red amplification with the green bar across its
        // middle third.
        let region = cell(&chart, 0.0, 0.0, scale);
        let red = bbox(&img, region, is_red).expect("amplification");
        let green = bbox(&img, region, is_green).expect("mutation bar");
        let (cx, cy) = at(&chart, 0.0, 0.0, scale);
        assert!(
            is_green(pixel(&img, cx, cy)),
            "{scale}x the bar is drawn over the tile"
        );
        let third = (region.3 - region.1) as f32 / 3.0;
        let bar_h = (green.3 - green.1 + 1) as f32;
        assert!(
            (bar_h - third).abs() <= 2.0 * scale,
            "{scale}x bar height {bar_h}, a third is {third}"
        );
        assert!(
            red.1 < green.1 && red.3 > green.3,
            "{scale}x red above and below the bar"
        );
        // The gap: one pixel of the gap (half of 2 px each side) at the
        // cell's edge is not red.
        let gap = (2.0 * scale) as u32;
        assert!(
            red.0 >= region.0 + gap / 2 - 1 && red.2 + gap / 2 + 1 >= region.2.saturating_sub(1),
            "{scale}x red {red:?} in cell {region:?}"
        );
        // Sample 1 gene 2 deleted, sample 3 gene 1 a bar on grey.
        let (bx, by) = at(&chart, 1.0, 2.0, scale);
        assert!(is_blue(pixel(&img, bx, by)), "{scale}x deletion");
        let (mx, my) = at(&chart, 3.0, 1.0, scale);
        assert!(is_green(pixel(&img, mx, my)), "{scale}x mutation");
        let quarter =
            ((cell(&chart, 3.0, 1.0, scale).3 - cell(&chart, 3.0, 1.0, scale).1) / 4) as u32;
        assert!(
            is_grey(pixel(&img, mx, my - quarter - 2)),
            "{scale}x grey above the bar"
        );
    }
}

/// A category order moves cells, not columns: with the samples reversed,
/// sample 0's amplification draws in the last slot and the first slot shows
/// sample 3's mutation. The columns are the same registered columns.
#[test]
fn a_category_order_moves_cells_without_touching_a_column() {
    let mut r = renderer();
    let series = oncoprint(&mut r);
    let mut chart = chart(4, 3);
    chart.config_mut().bottom_x.category_order = Some(Arc::from([3u32, 2, 1, 0]));
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        harness::save(&format!("tile_order_{scale}x"), &img);
        // Sample 0 (gene 0) now sits in slot 3.
        let region = cell(&chart, 3.0, 0.0, scale);
        assert!(bbox(&img, region, is_red).is_some(), "{scale}x moved tile");
        assert!(
            bbox(&img, cell(&chart, 0.0, 0.0, scale), is_red).is_none(),
            "{scale}x slot 0 holds no amplification"
        );
        // Sample 3 (gene 1) in slot 0, sample 1 (gene 2) in slot 2.
        let (mx, my) = at(&chart, 0.0, 1.0, scale);
        assert!(is_green(pixel(&img, mx, my)), "{scale}x mutation moved");
        let (bx, by) = at(&chart, 2.0, 2.0, scale);
        assert!(is_blue(pixel(&img, bx, by)), "{scale}x deletion moved");
    }
}

const LOW: Color = Color::from_rgb8(0, 0, 255);
const HIGH: Color = Color::from_rgb8(255, 0, 0);
const NAN_PAINT: Color = Color::from_rgb8(255, 255, 0);

fn colorbar() -> renderer::ColorBarOptions {
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = renderer::ColorMap::Custom {
        stops: vec![LOW, HIGH],
    };
    bar.nan_color = NAN_PAINT;
    bar.axis.min = 0.0;
    bar.axis.max = 1.0;
    bar
}

/// A dense heatmap reads only its value column: entry `i` sits at row
/// `i / 3`, column `i % 3`, coloured through the colour bar, a NaN in the
/// colour bar's `nan_color`.
#[test]
fn a_dense_heatmap_colours_cells_through_the_colour_bar() {
    let mut r = renderer();
    r.add_column("v", &vec![0.0f32, 0.5, 1.0, f32::NAN, 1.0, 0.0])
        .unwrap();
    let series = SeriesConfig::new(
        "heat",
        "",
        "",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![TileGlyph::new("value", GREY)])
                .with_dense_columns(Some(3))
                .with_color_map(Some(renderer::data_config::PointColorMap::new("v"))),
        ),
    );
    let mut chart = chart(3, 2);
    chart.config_mut().colorbar = Some(colorbar());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        harness::save(&format!("tile_dense_{scale}x"), &img);
        let px = |x: f64, y: f64| {
            let (px, py) = at(&chart, x, y, scale);
            pixel(&img, px, py).to_vec()
        };
        assert!(is_blue(&px(0.0, 0.0)), "{scale}x low: {:?}", px(0.0, 0.0));
        assert!(is_red(&px(2.0, 0.0)), "{scale}x high: {:?}", px(2.0, 0.0));
        let mid = px(1.0, 0.0);
        assert!(
            mid[0] > 60 && mid[0] < 200 && mid[2] > 60 && mid[2] < 200,
            "{scale}x middle: {mid:?}"
        );
        assert!(is_yellow(&px(0.0, 1.0)), "{scale}x nan: {:?}", px(0.0, 1.0));
        assert!(is_red(&px(1.0, 1.0)), "{scale}x row 1 high");
        assert!(is_blue(&px(2.0, 1.0)), "{scale}x row 1 low");
        // Tiles with no gap meet: the boundary between two cells is ink.
        let (ex, ey) = to_px(&chart, 0.5, 0.0, scale);
        assert!(
            pixel(&img, ex as u32, ey as u32)[3] > 200,
            "{scale}x seamless"
        );
        // The pick reports the entry from its row and column.
        assert_eq!(
            pick(
                &mut r,
                &chart,
                std::slice::from_ref(&series),
                scale,
                at(&chart, 1.0, 1.0, scale)
            ),
            Some(("heat".into(), 4)),
            "{scale}x dense pick"
        );
    }
    // `step_selection` walks the value column's entries.
    chart.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "heat".into(),
                point_index: 4,
            }]),
    );
    let id = r
        .register_chart(chart.config().clone(), vec![series.clone()])
        .unwrap();
    assert!(r.chart_mut(id).unwrap().step_selection(5, 0).unwrap());
    match r
        .chart(id)
        .unwrap()
        .config()
        .picked_data
        .as_ref()
        .map(|s| &s.refs[0])
    {
        Some(PickedDataRef::Point { point_index, .. }) => assert_eq!(*point_index, 5),
        other => panic!("{other:?}"),
    }
}

/// Every column of a series holds one value per entry: a short glyph
/// column is refused when the series is registered, naming the column.
#[test]
fn a_column_of_another_length_is_refused() {
    let mut r = renderer();
    let mut series = oncoprint(&mut r);
    r.add_column("short", &vec![0u32, 1]).unwrap();
    if let DataRenderType::TileMatrix(tiles) = &mut series.render_type {
        tiles.glyph_column = Some("short".into());
    }
    let err = r
        .register_chart(chart(4, 3).config().clone(), vec![series])
        .unwrap_err();
    assert!(
        matches!(
            &err,
            renderer::FiggyError::InvalidSeriesConfig {
                kind: renderer::RuleKind::TileMatrixColumnLength { column, len: 2, entries: 4 },
                ..
            } if column == "short"
        ),
        "{err:?}"
    );
}

/// Rule 10: no count is capped. Two million entries over a hundred
/// thousand samples with ten thousand glyphs, and a dense matrix of two
/// thousand by a thousand cells, register, draw every entry and pick the
/// last one.
#[test]
fn large_matrices_register_draw_and_pick_without_a_cap() {
    let mut r = Renderer::try_new(
        RendererDevice::new(shared_device().0, shared_device().1).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        128 * 1024 * 1024,
    )
    .expect("renderer init");
    const ENTRIES: u32 = 2_000_000;
    const SAMPLES: u32 = 100_000;
    const GLYPHS: u32 = 10_000;
    // Twenty full rows of a hundred thousand samples; the last entry
    // alone in row 20, which the order puts in the first slot.
    const GENES: u32 = 21;
    let last = ENTRIES - 1;
    let col: Vec<u32> = (0..ENTRIES).map(|i| i % SAMPLES).collect();
    let row: Vec<u32> = (0..ENTRIES)
        .map(|i| if i == last { GENES - 1 } else { i / SAMPLES })
        .collect();
    let glyph: Vec<u32> = (0..ENTRIES).map(|i| i % GLYPHS).collect();
    r.add_column("col", &col).unwrap();
    r.add_column("row", &row).unwrap();
    r.add_column("glyph", &glyph).unwrap();
    let glyphs: Vec<TileGlyph> = (0..GLYPHS)
        .map(|g| TileGlyph::new(format!("g{g}"), if g % 2 == 0 { RED } else { BLUE }))
        .collect();
    let series = SeriesConfig::new(
        "big",
        "col",
        "row",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(glyphs)
                .with_glyph_column(Some("glyph".into()))
                .with_background(Some(GREY)),
        ),
    );
    let order = |n: u32, first: u32| -> Arc<[u32]> {
        std::iter::once(first)
            .chain((0..n).filter(|&i| i != first))
            .collect()
    };
    let mut chart = chart(SAMPLES as usize, GENES as usize);
    chart.config_mut().bottom_x.category_order = Some(order(SAMPLES, last % SAMPLES));
    chart.config_mut().left_y.category_order = Some(order(GENES, GENES - 1));
    let img = export(&mut r, &chart, std::slice::from_ref(&series), 1.0);
    harness::save("tile_large_sparse", &img);
    // A hundred thousand samples in a few hundred pixels: every full row
    // is ink from the plot's left edge to its right.
    let da = chart.config().data_area().unwrap();
    let (_, y) = at(&chart, 0.0, 10.0, 1.0);
    let band = (da.x, y - 1, da.x + da.width, y + 1);
    let ink = bbox(&img, band, |p| is_red(p) || is_blue(p) || p[0] > 40).expect("row 10");
    assert!(
        ink.0 <= da.x + 1 && ink.2 + 2 >= da.x + da.width,
        "row 10 spans {ink:?} of {da:?}"
    );
    // The last entry is alone in the first row slot, at its left edge.
    let (_, y0) = at(&chart, 0.0, 0.0, 1.0);
    assert_eq!(
        pick(
            &mut r,
            &chart,
            std::slice::from_ref(&series),
            1.0,
            (da.x + 1, y0)
        ),
        Some(("big".into(), last as usize)),
        "the last entry picks"
    );
    // Dense: two thousand columns by a thousand rows of one value column.
    let values: Vec<f32> = (0..2_000_000u32).map(|i| (i % 7) as f32 / 6.0).collect();
    r.add_column("v", &values).unwrap();
    let dense = SeriesConfig::new(
        "dense",
        "",
        "",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![TileGlyph::new("value", GREY)])
                .with_dense_columns(Some(2_000))
                .with_color_map(Some(renderer::data_config::PointColorMap::new("v"))),
        ),
    );
    let mut heat = self::chart(2_000, 1_000);
    heat.config_mut().colorbar = Some(colorbar());
    let img = export(&mut r, &heat, std::slice::from_ref(&dense), 1.0);
    harness::save("tile_large_dense", &img);
    let (cx, cy) = at(&heat, 1_000.0, 500.0, 1.0);
    assert!(pixel(&img, cx, cy)[3] > 200, "the dense matrix draws");
    let (lx, ly) = at(&heat, 1_999.0, 999.0, 1.0);
    let hit = pick(&mut r, &heat, std::slice::from_ref(&dense), 1.0, (lx, ly));
    let (_, index) = hit.expect("a dense entry");
    assert!(index >= 1_997_000, "picked {index} near the last row");
}

/// A dot plot: circle glyphs sized by a value column on numeric axes, the
/// fit giving each integer position a whole cell.
#[test]
fn a_dot_plot_sizes_marker_glyphs_on_fitted_numeric_axes() {
    let mut r = renderer();
    r.add_column("x", &vec![0u32, 1, 2]).unwrap();
    r.add_column("y", &vec![0u32, 0, 0]).unwrap();
    r.add_column("size", &vec![0.0f32, 0.5, 1.0]).unwrap();
    let series = SeriesConfig::new(
        "dots",
        "x",
        "y",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![TileGlyph::new("dot", RED).with_shape(
                TileShape::Marker(renderer::data_config::ScatterShape::CircleFilled),
            )])
            .with_size_map(Some(TileSizeMap::new("size", 0.0, 1.0, 0.2, 1.0))),
        ),
    );
    let mut chart = chart(0, 0);
    chart.config_mut().bottom_x.categories = None;
    chart.config_mut().left_y.categories = None;
    chart
        .auto_fit_layer_union(
            &r,
            renderer::LayerRef::Base,
            std::slice::from_ref(&series),
            0.0,
        )
        .unwrap();
    let cfg = chart.config();
    assert_eq!((cfg.bottom_x.min, cfg.bottom_x.max), (-0.5, 2.5));
    assert_eq!((cfg.left_y.min, cfg.left_y.max), (-0.5, 0.5));
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        harness::save(&format!("tile_dots_{scale}x"), &img);
        let widths: Vec<u32> = (0..3)
            .map(|i| {
                let b = bbox(&img, cell(&chart, f64::from(i), 0.0, scale), is_red)
                    .expect("a dot in every cell");
                b.2 - b.0 + 1
            })
            .collect();
        let full = {
            let c = cell(&chart, 2.0, 0.0, scale);
            (c.2 - c.0).min(c.3 - c.1)
        };
        assert!(
            widths[0] < widths[1] && widths[1] < widths[2],
            "{scale}x {widths:?}"
        );
        // By area: the side grows with the square root of the fraction.
        // By area: the squared side fraction is linear in the value,
        // `0.2² + (1 - 0.2²) t`.
        let expect = |t: f32| (full as f32 * (0.04 + 0.96 * t).sqrt()) as i64;
        for (w, f) in widths.iter().zip([0.0f32, 0.5, 1.0]) {
            assert!(
                (i64::from(*w) - expect(f)).abs() <= (3.0 * scale) as i64,
                "{scale}x width {w} for fraction {f}, expected {}",
                expect(f)
            );
        }
        // A circle: the cell's corner is empty.
        let c = cell(&chart, 2.0, 0.0, scale);
        assert!(!is_red(pixel(&img, c.0 + 2, c.1 + 2)), "{scale}x round");
    }
}

/// A glyph outline strokes inside the glyph's box, over its fill.
#[test]
fn a_glyph_outline_strokes_the_box_edge() {
    let mut r = renderer();
    r.add_column("x", &vec![0u32]).unwrap();
    r.add_column("y", &vec![0u32]).unwrap();
    let series = SeriesConfig::new(
        "outlined",
        "x",
        "y",
        DataRenderType::TileMatrix(TileMatrixSeries::new(vec![
            TileGlyph::new("box", RED).with_outline(Some(TileOutline::new(YELLOW, 4.0))),
        ])),
    );
    // The cell at the left and bottom: its outline is cut at the plot's
    // edge there (rule 11) and drawn whole on the right and top.
    let chart = chart(2, 2);
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        harness::save(&format!("tile_outline_{scale}x"), &img);
        let (x0, y0, x1, y1) = cell(&chart, 0.0, 0.0, scale);
        let pad = (6.0 * scale) as u32;
        let region = (x0, y0 - pad, x1 + pad, y1);
        let ring = bbox(&img, region, is_yellow).expect("outline");
        let fill = bbox(&img, region, is_red).expect("fill");
        assert!(
            ring.0 < fill.0 && ring.2 > fill.2 && ring.1 < fill.1 && ring.3 > fill.3,
            "{scale}x outline {ring:?} around fill {fill:?}"
        );
        // Centred on the box edge: as wide outside the cell as inside.
        let width = (ring.2 - fill.2) as f32;
        assert!(
            (width - 4.0 * scale).abs() <= 1.5 * scale,
            "{scale}x outline width {width}"
        );
        let (cx, cy) = at(&chart, 0.0, 0.0, scale);
        assert!(is_red(pixel(&img, cx, cy)), "{scale}x filled centre");
    }
}

fn pick(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
    at: (u32, u32),
) -> Option<(String, usize)> {
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.to_vec())
        .unwrap();
    let request = renderer::GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale) as u32,
            height: (HEIGHT as f32 * scale) as u32,
        },
        scale,
        4.0,
    );
    let hit = test_gpu::block_on(
        r.chart_mut(id)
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

/// A pick reports the entry under the cursor, the later of two entries in
/// one cell, nothing on a background cell; the highlight rings the picked
/// entry's box; `step_selection` moves in entry order.
#[test]
fn picks_highlight_and_steps_report_entries() {
    let mut r = renderer();
    let series = oncoprint(&mut r);
    let chart = chart(4, 3);
    for scale in [1.0f32, 2.0] {
        let s = std::slice::from_ref(&series);
        assert_eq!(
            pick(&mut r, &chart, s, scale, at(&chart, 3.0, 1.0, scale)),
            Some(("onco".into(), 3)),
            "{scale}x the mutation"
        );
        assert_eq!(
            pick(&mut r, &chart, s, scale, at(&chart, 0.0, 0.0, scale)),
            Some(("onco".into(), 1)),
            "{scale}x the bar over the amplification"
        );
        let (x0, _) = at(&chart, 0.0, 0.0, scale);
        let (_, top) = to_px(&chart, 0.0, 0.4, scale);
        assert_eq!(
            pick(&mut r, &chart, s, scale, (x0, top as u32)),
            Some(("onco".into(), 0)),
            "{scale}x the amplification above the bar"
        );
        assert_eq!(
            pick(&mut r, &chart, s, scale, at(&chart, 2.0, 1.0, scale)),
            None,
            "{scale}x a background cell"
        );
    }
    // A margin of empty slots, so the ring is not cut at the plot's edge.
    let mut chart = self::chart(5, 4);
    chart.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "onco".into(),
                point_index: 2,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0),
    );
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        harness::save(&format!("tile_highlight_{scale}x"), &img);
        let (x0, y0, x1, y1) = cell(&chart, 1.0, 2.0, scale);
        let pad = (6.0 * scale) as u32;
        let ring = bbox(&img, (x0 - pad, y0 - pad, x1 + pad, y1 + pad), is_magenta)
            .expect("highlight ring");
        let blue = bbox(&img, (x0, y0, x1, y1), is_blue).expect("deletion");
        assert!(
            ring.0 < blue.0 && ring.2 > blue.2 && ring.1 < blue.1 && ring.3 > blue.3,
            "{scale}x ring {ring:?} around {blue:?}"
        );
        assert!(
            bbox(&img, cell(&chart, 0.0, 0.0, scale), is_magenta).is_none(),
            "{scale}x only the picked entry"
        );
    }
    let id = r
        .register_chart(chart.config().clone(), vec![series.clone()])
        .unwrap();
    assert!(r.chart_mut(id).unwrap().step_selection(1, 0).unwrap());
    let selected = |r: &Renderer| match r
        .chart(id)
        .unwrap()
        .config()
        .picked_data
        .as_ref()
        .and_then(|s| s.refs.first().cloned())
    {
        Some(PickedDataRef::Point { point_index, .. }) => point_index,
        other => panic!("{other:?}"),
    };
    assert_eq!(selected(&r), 3);
    assert!(
        !r.chart_mut(id).unwrap().step_selection(1, 0).unwrap(),
        "last entry"
    );
    assert!(r.chart_mut(id).unwrap().step_selection(-3, 0).unwrap());
    assert_eq!(selected(&r), 0);
}

/// The entries a row set highlights (#651) are ringed exactly as the same
/// entries picked, at 1x and 2x; a row past the series draws nothing and a
/// hidden selection layer hides the highlight.
#[test]
fn highlighted_rows_ring_as_picked_entries() {
    let mut r = renderer();
    let plain = oncoprint(&mut r);
    let rows = [3u32, 2, 40];
    r.upsert_row_set("sel", &renderer::RowSetSource { rows: &&rows[..] })
        .unwrap();
    let mut highlighted = plain.clone();
    highlighted.highlight_rows = Some("sel".into());
    let look = DataSelectionsConfig::new()
        .with_highlight_color(MAGENTA)
        .with_outline_width_px(3.0);
    let with = |look: DataSelectionsConfig| {
        let mut chart = chart(5, 4);
        chart.config_mut().picked_data = Some(look);
        chart
    };
    let picked = with(
        look.clone().with_refs(
            [2, 3]
                .into_iter()
                .map(|point_index| PickedDataRef::Point {
                    source_id: None,
                    series_id: "onco".into(),
                    point_index,
                })
                .collect(),
        ),
    );
    let linked = with(look.clone());
    let hidden = with(look.with_visible(false));
    for scale in [1.0f32, 2.0] {
        let want = export(&mut r, &picked, std::slice::from_ref(&plain), scale);
        let before = export(&mut r, &chart(5, 4), std::slice::from_ref(&plain), scale);
        assert!(want.rgba != before.rgba, "{scale}x: the picked rings draw");
        let got = export(&mut r, &linked, std::slice::from_ref(&highlighted), scale);
        assert!(
            got.rgba == want.rgba,
            "{scale}x: highlighted entries ring as picked ones"
        );
        let got = export(&mut r, &hidden, std::slice::from_ref(&highlighted), scale);
        assert!(got.rgba == before.rgba, "{scale}x: a hidden layer hides it");
    }
    // Dimmed (#1040): the highlighted entries redraw as the body draws
    // them, over a background that stays at full opacity.
    harness::assert_dim_redraws_rows(
        &mut r,
        &chart(5, 4),
        std::slice::from_ref(&plain),
        "onco",
        &(0..256).collect::<Vec<u32>>(),
        &[3, 2],
    );
}

/// A tile matrix document survives a JSON round trip: the series (glyph
/// table, glyph column, background, gap) and the chart's category order
/// read back equal and export the same image at 1x and 2x.
#[cfg(feature = "serde")]
#[test]
fn a_tile_matrix_document_round_trips_and_draws_the_same() {
    let mut r = renderer();
    let series = oncoprint(&mut r);
    let mut chart = chart(4, 3);
    chart.config_mut().bottom_x.category_order = Some(Arc::from([1u32, 0, 3, 2]));
    let back_series: SeriesConfig =
        serde_json::from_str(&serde_json::to_string(&series).unwrap()).unwrap();
    let back_config: renderer::Config =
        serde_json::from_str(&serde_json::to_string(chart.config()).unwrap()).unwrap();
    assert_eq!(back_series, series);
    assert_eq!(&back_config, chart.config());
    let back = Chart::new(back_config);
    for scale in [1.0f32, 2.0] {
        let a = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        let b = export(&mut r, &back, std::slice::from_ref(&back_series), scale);
        assert!(a.rgba == b.rgba, "{scale}x the same image");
    }
}

/// An UpSet matrix (#648): dots of every set membership and a connector,
/// a plain line series over the same categorical axes with a NaN between
/// intersections. The line joins the dots of one intersection only.
#[test]
fn an_upset_matrix_joins_its_dots_with_a_line_series() {
    let mut r = renderer();
    // Intersection 0 holds sets 0 and 2, intersection 1 set 1 alone,
    // intersection 2 sets 0, 1 and 2.
    r.add_column("ix", &vec![0u32, 0, 1, 2, 2, 2]).unwrap();
    r.add_column("set", &vec![0u32, 2, 1, 0, 1, 2]).unwrap();
    r.add_column("lx", &vec![0.0f32, 0.0, f32::NAN, 2.0, 2.0])
        .unwrap();
    r.add_column("ly", &vec![0.0f32, 2.0, f32::NAN, 0.0, 2.0])
        .unwrap();
    let dots = SeriesConfig::new(
        "dots",
        "ix",
        "set",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![
                TileGlyph::new("member", BLUE)
                    .with_shape(TileShape::Marker(
                        renderer::data_config::ScatterShape::CircleFilled,
                    ))
                    .with_bounds([0.25, 0.25, 0.75, 0.75]),
            ])
            .with_background(Some(GREY)),
        ),
    );
    let line = SeriesConfig::new(
        "links",
        "lx",
        "ly",
        DataRenderType::Xy(renderer::data_config::XySeries::line(
            renderer::DataLineStyleConfig::new()
                .with_line_color(RED)
                .with_line_width(3.0),
        )),
    );
    let chart = chart(3, 3);
    let series = [dots, line];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save(&format!("tile_upset_{scale}x"), &img);
        // The connector runs between the dots of intersection 0 and 2.
        for x in [0.0, 2.0] {
            let (px, py) = at(&chart, x, 1.0, scale);
            assert!(is_red(pixel(&img, px, py)), "{scale}x connector at {x}");
        }
        // Intersection 1 has one dot and no line; its empty cells are grey.
        let (px, py) = at(&chart, 1.0, 1.0, scale);
        assert!(is_blue(pixel(&img, px, py)), "{scale}x lone dot");
        let (px, py) = at(&chart, 1.0, 0.0, scale);
        assert!(is_grey(pixel(&img, px, py)), "{scale}x empty cell");
        // Members' dots draw under the connector, round inside the cell.
        let region = cell(&chart, 0.0, 0.0, scale);
        assert!(bbox(&img, region, is_blue).is_some(), "{scale}x dot");
        assert!(
            is_grey(pixel(&img, region.0 + 3, region.1 + 3)),
            "{scale}x corner"
        );
    }
}

/// What a tile matrix does not do, refused or skipped explicitly: a vector
/// marks export (it has no emit; the image export draws it), and a draw
/// style other than Precise draws no tile, as category bars do.
#[test]
fn vector_marks_are_refused_and_stylized_draw_styles_draw_no_tile() {
    let mut r = renderer();
    let series = oncoprint(&mut r);
    let mut chart = chart(4, 3);
    let refused = r
        .export_svg(
            renderer::ExportSource::chart(&chart, std::slice::from_ref(&series)),
            renderer::ExportOptions::document(1.0).with_vector_data(renderer::VectorData::Marks),
        )
        .block_on();
    assert!(
        matches!(&refused, Err(renderer::FiggyError::VectorDataUnsupported { series_id, .. }) if series_id == "onco"),
        "{refused:?}"
    );
    chart.config_mut().draw_style = renderer::config::DrawStyle::Sketch(Default::default());
    let img = export(&mut r, &chart, std::slice::from_ref(&series), 1.0);
    let da = chart.config().data_area().unwrap();
    let region = (da.x, da.y, da.x + da.width, da.y + da.height);
    for pred in [is_red, is_blue, is_green, is_grey] {
        assert!(bbox(&img, region, pred).is_none(), "a sketched tile drew");
    }
}

/// An overlay that links x reads its own categorical y axis, and a
/// subplot its own axes (the annotation tracks of #647 are subplots): each
/// draws its entries in its cells, picks them by entry and rings the
/// picked one, at 1x and 2x.
#[test]
fn overlays_and_subplots_draw_and_pick_on_their_own_axes() {
    let mut r = renderer();
    let base_series = oncoprint(&mut r);
    r.add_column("ocol", &vec![2u32]).unwrap();
    r.add_column("orow", &vec![1u32]).unwrap();
    r.add_column("scol", &vec![0u32, 3]).unwrap();
    r.add_column("srow", &vec![0u32, 0]).unwrap();
    let single = |id: &str, x: &str, y: &str, color: Color| {
        SeriesConfig::new(
            id,
            x,
            y,
            DataRenderType::TileMatrix(TileMatrixSeries::new(vec![TileGlyph::new("mark", color)])),
        )
    };
    let base = chart(4, 3).config().clone();
    // The overlay: two categories along its own y over the same plot.
    let mut overlay = renderer::OverlayLayer::default();
    overlay.link_x = true;
    overlay.y_axis.categories = Some(names("o", 2));
    overlay.series = vec!["ov".into()];
    // The subplot below: one track row over the same four samples.
    let mut sub = chart(4, 1).config().clone();
    sub.chart_area.0.y = HEIGHT;
    let mut document = base.clone();
    document.overlays.push(overlay);
    document
        .subplots
        .push(renderer::Subplot::new(sub.clone(), &["sub"]).with_text_scale(Default::default()));
    let series = [
        base_series,
        single("ov", "ocol", "orow", MAGENTA),
        single("sub", "scol", "srow", YELLOW),
    ];
    let chart = Chart::new(document.clone());
    let sub_chart = Chart::new(sub);
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        harness::save(&format!("tile_overlay_subplot_{scale}x"), &img);
        // Overlay row 1 of 2 is the plot's upper half: in the base's three
        // slots, its centre is at 1.75.
        let (px, py) = at(&chart, 2.0, 1.75, scale);
        assert!(is_magenta(pixel(&img, px, py)), "{scale}x overlay cell");
        let (px, py) = at(&chart, 2.0, 0.25, scale);
        assert!(
            is_grey(pixel(&img, px, py)),
            "{scale}x below the overlay cell"
        );
        for x in [0.0, 3.0] {
            let (px, py) = at(&sub_chart, x, 0.0, scale);
            assert!(is_yellow(pixel(&img, px, py)), "{scale}x subplot cell {x}");
        }
        let (px, py) = at(&sub_chart, 1.0, 0.0, scale);
        assert!(!is_yellow(pixel(&img, px, py)), "{scale}x empty track cell");
    }
    // Picks over the whole document.
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(document.clone(), series.to_vec()).unwrap();
    let pick_at = |r: &mut Renderer, (x, y): (u32, u32)| {
        let request = renderer::GpuPickRequest::new(
            [x as f32, y as f32],
            Rect {
                x: 0,
                y: 0,
                width: WIDTH,
                height: 2 * HEIGHT,
            },
            1.0,
            4.0,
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
            Some(renderer::PickedData::Point {
                series_id,
                point_index,
                ..
            }) => Some((series_id, point_index)),
            None => None,
            Some(other) => panic!("picked {other:?}"),
        }
    };
    // A pick reads the active layer, as for every layered chart.
    r.chart_mut(id)
        .unwrap()
        .set_active_layer(renderer::LayerRef::Overlay(0))
        .unwrap();
    assert_eq!(
        pick_at(&mut r, at(&chart, 2.0, 1.75, 1.0)),
        Some(("ov".into(), 0)),
        "overlay pick"
    );
    r.chart_mut(id)
        .unwrap()
        .set_active_layer(renderer::LayerRef::Subplot(0))
        .unwrap();
    assert_eq!(
        pick_at(&mut r, at(&sub_chart, 3.0, 0.0, 1.0)),
        Some(("sub".into(), 1)),
        "subplot pick"
    );
    // The picked subplot entry is ringed.
    let mut picked = document.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "sub".into(),
                point_index: 0,
            }])
            .with_highlight_color(BLUE)
            .with_outline_width_px(3.0),
    );
    let img = r
        .export_rgba(
            renderer::ExportSource::chart(&Chart::new(picked), &series),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    let (x0, y0, x1, y1) = cell(&sub_chart, 0.0, 0.0, 1.0);
    let ring = bbox(&img, (x0, y0.saturating_sub(6), x1 + 6, y1), is_blue);
    assert!(ring.is_some(), "the picked subplot entry is ringed");
}

/// The legend shows a tile matrix as its first glyph: a red swatch in the
/// legend box (over the top right cells, where no entry is red), gone with
/// the legend hidden.
#[test]
fn the_legend_shows_the_first_glyph() {
    let mut r = renderer();
    let series = oncoprint(&mut r);
    let mut chart = chart(4, 3);
    chart.config_mut().legend.visible = true;
    // The host builds the legend from the series' symbol.
    renderer::legend::append_legend_entry(
        &mut chart.config_mut().legend.content,
        renderer::legend::series_symbol_segments(&series, None),
        "Alterations",
    );
    let outside = |img: &renderer::RasterImage, chart: &Chart| {
        // The top right cells: the legend's corner.
        let (x0, y0, _, _) = cell(chart, 2.0, 2.0, 1.0);
        let (_, _, x1, y1) = cell(chart, 3.0, 2.0, 1.0);
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| is_red(pixel(img, x, y)))
            .count()
    };
    let img = export(&mut r, &chart, std::slice::from_ref(&series), 1.0);
    harness::save("tile_legend_1x", &img);
    assert!(outside(&img, &chart) > 9, "a red swatch in the legend");
    chart.config_mut().legend.visible = false;
    let img = export(&mut r, &chart, std::slice::from_ref(&series), 1.0);
    assert_eq!(outside(&img, &chart), 0, "no swatch without the legend");
}

/// The renderer's whole-chart fit reads a tile matrix as the device-less
/// fit does (#648): a dense heatmap on numeric axes fits its cells (it has
/// no index columns to read), and a fit begun over categorical axes is
/// refused after the host clears their categories.
#[test]
fn the_whole_chart_fit_reads_dense_and_categorical_tile_matrices() {
    let mut r = renderer();
    r.add_column("v", &vec![0.0f32, 0.5, 1.0, 0.25, 1.0, 0.0])
        .unwrap();
    let heat = SeriesConfig::new(
        "heat",
        "",
        "",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![TileGlyph::new("value", GREY)])
                .with_dense_columns(Some(3))
                .with_color_map(Some(renderer::data_config::PointColorMap::new("v"))),
        ),
    );
    let mut numeric = chart(0, 0);
    numeric.config_mut().bottom_x.categories = None;
    numeric.config_mut().left_y.categories = None;
    numeric.config_mut().colorbar = Some(colorbar());
    let id = r
        .register_chart_as_given(numeric.config().clone(), vec![heat])
        .unwrap();
    r.ensure_errorbar_extent_engine_blocking().unwrap();
    r.chart(id).unwrap().begin_fit_commit().unwrap();
    let resolved = r
        .chart(id)
        .unwrap()
        .begin_auto_fit_all(0.0)
        .unwrap()
        .resolve_blocking()
        .unwrap();
    r.commit_auto_fit_all(resolved).unwrap();
    let cfg = r.chart(id).unwrap().config().clone();
    assert_eq!((cfg.bottom_x.min, cfg.bottom_x.max), (-0.5, 2.5));
    assert_eq!((cfg.left_y.min, cfg.left_y.max), (-0.5, 1.5));
    r.chart_mut(id).unwrap().remove().unwrap();

    // A sparse matrix on numeric axes: giving x categories keeps every
    // range but changes what the fit measures, so the earlier token is
    // stale.
    r.add_column("col", &vec![0u32, 1, 2]).unwrap();
    r.add_column("row", &vec![0u32, 0, 1]).unwrap();
    let dots = SeriesConfig::new(
        "dots",
        "col",
        "row",
        DataRenderType::TileMatrix(TileMatrixSeries::new(vec![TileGlyph::new("hit", RED)])),
    );
    let mut config = chart(0, 0).config().clone();
    config.bottom_x.categories = None;
    config.left_y.categories = None;
    let id = r.register_chart_as_given(config, vec![dots]).unwrap();
    let token = r.chart(id).unwrap().begin_fit_commit().unwrap();
    let mut config = r.chart(id).unwrap().config().clone();
    config.bottom_x.categories = chart(3, 0).config().bottom_x.categories.clone();
    r.chart_mut(id).unwrap().set_config(config).unwrap();
    let extent = renderer::FitExtent::EMPTY;
    let stale =
        r.commit_auto_fit_all_if_current(&token, renderer::AutoFitCommit::new(&extent, &extent));
    assert!(
        matches!(stale, Err(renderer::FiggyError::StaleStateToken { .. })),
        "{stale:?}"
    );
    r.chart_mut(id).unwrap().remove().unwrap();
}

/// A marker glyph keeps the marker's orientation: a filled triangle points
/// up, as a scatter marker of that shape does. It pointed down from the
/// tile matrix's first release (#786) until the y-down cell frame was
/// flipped for the marker's y-up shape.
#[test]
fn a_triangle_glyph_points_up() {
    let mut r = renderer();
    r.add_column("x", &vec![0u32]).unwrap();
    r.add_column("y", &vec![0u32]).unwrap();
    let series = SeriesConfig::new(
        "fusion",
        "x",
        "y",
        DataRenderType::TileMatrix(TileMatrixSeries::new(vec![
            TileGlyph::new("fusion", RED).with_shape(TileShape::Marker(
                renderer::data_config::ScatterShape::TriangleFilled,
            )),
        ])),
    );
    let chart = chart(1, 1);
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        let region = cell(&chart, 0.0, 0.0, scale);
        let (x0, y0, x1, y1) = bbox(&img, region, is_red).expect("a triangle");
        let width_at = |y: u32| (x0..=x1).filter(|&x| is_red(pixel(&img, x, y))).count();
        let (top, bottom) = (width_at(y0 + (y1 - y0) / 5), width_at(y1 - (y1 - y0) / 5));
        assert!(
            top < bottom,
            "{scale}x top row {top} px, bottom row {bottom} px"
        );
    }
}

/// An oncoprint's gene order (#660): the host sorts both axes, and each
/// cell keeps its gene and sample while the rows and columns move.
#[test]
fn an_oncoprint_orders_genes_and_samples_together() {
    let mut r = renderer();
    let series = oncoprint(&mut r);
    let mut chart = chart(4, 3);
    chart.config_mut().bottom_x.category_order = Some(Arc::from([3u32, 2, 1, 0]));
    chart.config_mut().left_y.category_order = Some(Arc::from([2u32, 1, 0]));
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        // Sample 0, gene 0 (the amplification) in slot (3, 2); sample 3,
        // gene 1 (the mutation) in slot (0, 1); sample 1, gene 2 (the
        // deletion) in slot (2, 0).
        assert!(
            bbox(&img, cell(&chart, 3.0, 2.0, scale), is_red).is_some(),
            "{scale}x amplification"
        );
        let (mx, my) = at(&chart, 0.0, 1.0, scale);
        assert!(is_green(pixel(&img, mx, my)), "{scale}x mutation");
        let (bx, by) = at(&chart, 2.0, 0.0, scale);
        assert!(is_blue(pixel(&img, bx, by)), "{scale}x deletion");
    }
    // A pick reports the entry, not the slot.
    assert_eq!(
        pick(
            &mut r,
            &chart,
            std::slice::from_ref(&series),
            1.0,
            at(&chart, 2.0, 0.0, 1.0)
        ),
        Some(("onco".into(), 2))
    );
}

/// The bars and the matrix of an UpSet plot (#660): intersection sizes as
/// category bars in the parent, the membership matrix in a subplot below
/// that follows the parent's x. Each bar stands over its column of dots;
/// a pick on the active subplot reports the membership entry.
#[test]
fn an_upset_plot_stands_each_bar_over_its_column_of_dots() {
    let mut r = renderer();
    r.add_column("pos", &vec![0.0f32, 1.0, 2.0]).unwrap();
    r.add_column("size", &vec![3.0f32, 2.0, 1.0]).unwrap();
    r.add_column("ix", &vec![0u32, 1, 1, 2]).unwrap();
    r.add_column("set", &vec![0u32, 0, 1, 1]).unwrap();
    let bars = SeriesConfig::category_bars("sizes", "pos", "size").color(RED);
    let dots = SeriesConfig::new(
        "dots",
        "ix",
        "set",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![
                TileGlyph::new("member", BLUE)
                    .with_shape(TileShape::Marker(
                        renderer::data_config::ScatterShape::CircleFilled,
                    ))
                    .with_bounds([0.25, 0.25, 0.75, 0.75]),
            ])
            .with_background(Some(GREY)),
        ),
    );
    let mut parent = chart(3, 0).config().clone();
    parent.left_y.categories = None;
    parent.left_y.min = 0.0;
    parent.left_y.max = 4.0;
    let mut matrix = chart(3, 2).config().clone();
    matrix.chart_area.0.y = HEIGHT;
    let mut cell_ = renderer::Subplot::new(matrix.clone(), &["dots"]);
    cell_.link_x = Some(renderer::CellRef::Parent);
    parent.subplots.push(cell_);
    let document = Chart::new(parent);
    let matrix = Chart::new(matrix);
    let series = [bars, dots];
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&document, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        harness::save(&format!("tile_upset_bars_{scale}x"), &img);
        for (i, size) in [3.0, 2.0, 1.0].into_iter().enumerate() {
            let x = i as f64;
            // The bar's top, and the dot below it in the same pixel column.
            let (px, below) = to_px(&document, x, size - 0.2, scale);
            let (_, above) = to_px(&document, x, size + 0.2, scale);
            assert!(
                is_red(pixel(&img, px as u32, below as u32)),
                "{scale}x bar {i}"
            );
            assert!(
                !is_red(pixel(&img, px as u32, above as u32)),
                "{scale}x bar {i} top"
            );
            let set = if i == 2 { 1.0 } else { 0.0 };
            let (dx, dy) = at(&matrix, x, set, scale);
            assert!(
                (dx as f64 - px).abs() <= 1.0,
                "{scale}x column {i} {dx} vs {px}"
            );
            assert!(is_blue(pixel(&img, dx, dy)), "{scale}x dot {i}");
        }
    }
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(document.config().clone(), series.to_vec())
        .unwrap();
    r.chart_mut(id)
        .unwrap()
        .set_active_layer(renderer::LayerRef::Subplot(0))
        .unwrap();
    let (x, y) = at(&matrix, 1.0, 1.0, 1.0);
    let request = renderer::GpuPickRequest::new(
        [x as f32, y as f32],
        Rect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: 2 * HEIGHT,
        },
        1.0,
        4.0,
    );
    let hit = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    assert!(
        matches!(
            &hit,
            Some(renderer::PickedData::Point { series_id, point_index: 2, .. }) if series_id == "dots"
        ),
        "{hit:?}"
    );
    r.chart_mut(id).unwrap().remove().unwrap();
}

/// A dot plot's size key (#654): a second tile matrix in a subplot with
/// the same size map and cell size draws a fraction's dot as large as the
/// plot's dot of that fraction.
#[test]
fn a_dot_plot_key_draws_each_fraction_as_the_plot_does() {
    let mut r = renderer();
    r.add_column("gene", &vec![0u32, 1]).unwrap();
    r.add_column("cell", &vec![0u32, 0]).unwrap();
    r.add_column("fraction", &vec![0.25f32, 1.0]).unwrap();
    r.add_column("key", &vec![1.0f32, 0.25]).unwrap();
    let dots = |id: &str, size: &str, color: Color| {
        SeriesConfig::new(
            id,
            "gene",
            "cell",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![TileGlyph::new("dot", color).with_shape(
                    TileShape::Marker(renderer::data_config::ScatterShape::CircleFilled),
                )])
                .with_size_map(Some(TileSizeMap::new(size, 0.0, 1.0, 0.1, 1.0))),
            ),
        )
    };
    let plot = chart(2, 1).config().clone();
    let mut key = plot.clone();
    key.chart_area.0.y = HEIGHT;
    let mut document = plot.clone();
    document
        .subplots
        .push(renderer::Subplot::new(key.clone(), &["key"]).with_text_scale(Default::default()));
    let document = Chart::new(document);
    let key = Chart::new(key);
    let series = [dots("plot", "fraction", RED), dots("key", "key", BLUE)];
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&document, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        harness::save(&format!("tile_dot_key_{scale}x"), &img);
        let width = |region, pred: fn(&[u8]) -> bool| {
            let b = bbox(&img, region, pred).expect("a dot");
            b.2 - b.0
        };
        // The key lists the fractions the other way round.
        let plot_small = width(cell(&document, 0.0, 0.0, scale), is_red);
        let plot_large = width(cell(&document, 1.0, 0.0, scale), is_red);
        let key_small = width(cell(&key, 1.0, 0.0, scale), is_blue);
        let key_large = width(cell(&key, 0.0, 0.0, scale), is_blue);
        assert!(plot_small < plot_large, "{scale}x");
        // Within a logical pixel: the subplot's cell is placed on its own
        // pixel grid, and the axis line covers a full dot's edge.
        let tolerance = 2 * scale as u32;
        assert!(
            plot_small.abs_diff(key_small) <= tolerance,
            "{scale}x {plot_small} vs {key_small}"
        );
        assert!(
            plot_large.abs_diff(key_large) <= tolerance,
            "{scale}x {plot_large} vs {key_large}"
        );
    }
}

/// An oncoprint's frequency bars and an UpSet plot's set-size bars (#660)
/// dock beside a reordered matrix as a track of category bars (#647): each
/// gene's bar keeps its gene index and the shared order places it on the
/// row its cells are drawn in, is as long as its value says, grows away from the
/// plot (to the right, or to the left on an inverted axis) at 1x and 2x,
/// and its pick reports the gene's bar.
#[cfg(feature = "tracks")]
#[test]
fn marginal_bars_dock_beside_the_reordered_rows() {
    use renderer::data_config::{BarGroups, CategoryBarDirection, CategoryBarMode};
    use renderer::{CellRef, DockSide, LayerRef, Subplot, TrackDock};
    const GENES: usize = 4;
    // Slot -> gene, bottom slot first.
    const ORDER: [u32; GENES] = [2, 0, 3, 1];
    let mut r = renderer();
    // One full red cell per gene, in sample 0.
    r.add_column("mcol", &vec![0u32; GENES]).unwrap();
    r.add_column("mrow", &(0..GENES as u32).collect::<Vec<_>>())
        .unwrap();
    let mut slot = [0f32; GENES];
    for (s, &g) in ORDER.iter().enumerate() {
        slot[g as usize] = s as f32;
    }
    r.add_column("gene", &(0..GENES).map(|g| g as f32).collect::<Vec<_>>())
        .unwrap();
    // Gene g's value is g + 1 of 4.
    r.add_column("value", &(1..=GENES).map(|v| v as f32).collect::<Vec<_>>())
        .unwrap();
    let cells = SeriesConfig::new(
        "cells",
        "mcol",
        "mrow",
        DataRenderType::TileMatrix(TileMatrixSeries::new(vec![TileGlyph::new("cell", RED)])),
    );
    let bars = SeriesConfig::new(
        "bars",
        "value",
        "gene",
        DataRenderType::CategoryBars(
            renderer::CategoryBarSeries::new(BLUE).with_style(harness::flat_style()),
        ),
    );
    let series = [cells, bars];
    for (side, inverted) in [(DockSide::Right, false), (DockSide::Left, true)] {
        let mut config = chart(1, GENES).config().clone();
        config.left_y.category_order = Some(ORDER.to_vec().into());
        config.left_y.out_margin = 90.0;
        config.right_y.out_margin = 90.0;
        let mut track = renderer::default::default_config();
        track.legend.visible = false;
        track.chart_title.visible = false;
        track.bottom_x.min = 0.0;
        track.bottom_x.max = 4.0;
        track.bottom_x.inverted = inverted;
        track.set_bar_groups(Some(
            BarGroups::new()
                .with_mode(CategoryBarMode::Grouped)
                .with_direction(CategoryBarDirection::Horizontal)
                .with_group_width(0.5),
        ));
        config.subplots.push(
            Subplot::docked(track, CellRef::Parent, side, 60.0)
                .with_dock(Some(
                    TrackDock::new(CellRef::Parent, side, 60.0).with_gap(4.0),
                ))
                .with_series(vec!["bars".into()]),
        );
        let document = Chart::new(config);
        let mut placed = document.config().clone();
        placed.place_docked_tracks();
        let origin = placed.document_area();
        let da = placed.data_area().unwrap().0;
        let ta = placed.subplot_config(0).unwrap().data_area().unwrap().0;
        for scale in [1.0f32, 2.0] {
            let img = r
                .export_rgba(
                    renderer::ExportSource::chart(&document, &series),
                    renderer::ExportOptions::document(scale),
                )
                .block_on()
                .unwrap();
            harness::save(&format!("tile_marginal_bars_{side:?}_{scale}x"), &img);
            let s = |v: i64| (v as f32 * scale).round() as u32;
            let (tx0, tx1) = (
                s(i64::from(ta.x) - i64::from(origin.x)),
                s(i64::from(ta.x + ta.width) - i64::from(origin.x)),
            );
            let (px0, px1) = (
                s(i64::from(da.x) - i64::from(origin.x)),
                s(i64::from(da.x + da.width) - i64::from(origin.x)),
            );
            for gene in 0..GENES {
                let row = slot[gene] as f64;
                // The gene's cell, found where its slot is drawn.
                let (_, cy) = to_px(&document, 0.0, row, scale);
                let cy = cy as u32 - s(i64::from(origin.y));
                let red = bbox(&img, (px0, cy - s(3), px1, cy + s(3)), is_red);
                assert!(red.is_some(), "{side:?} {scale}x gene {gene} cell");
                let bar = bbox(&img, (tx0, cy - s(3), tx1, cy + s(3)), is_blue)
                    .unwrap_or_else(|| panic!("{side:?} {scale}x gene {gene} bar"));
                let want = (gene as f32 + 1.0) / 4.0 * (tx1 - tx0) as f32;
                let got = (bar.2 + 1 - bar.0) as f32;
                assert!(
                    (got - want).abs() <= 2.0 * scale,
                    "{side:?} {scale}x gene {gene}: {got} vs {want}"
                );
                // The bar starts at the plot side of the track.
                let base = if inverted {
                    tx1 - 1 - bar.2
                } else {
                    bar.0 - tx0
                };
                assert!(
                    base <= 2 * scale as u32,
                    "{side:?} {scale}x gene {gene} base {bar:?}"
                );
            }
        }
        // The pick of the top slot's bar reports its gene.
        r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
            .unwrap();
        let id = r
            .register_chart(document.config().clone(), series.to_vec())
            .unwrap();
        r.chart_mut(id)
            .unwrap()
            .set_active_layer(LayerRef::Subplot(0))
            .unwrap();
        let stored = r.chart(id).unwrap().config().clone();
        let ta = stored.subplot_config(0).unwrap().data_area().unwrap().0;
        let row_h = ta.height as f32 / GENES as f32;
        let x = if inverted {
            (ta.x + ta.width) as f32 - 3.0
        } else {
            ta.x as f32 + 3.0
        };
        let request = renderer::GpuPickRequest::new(
            [x, ta.y as f32 + row_h * 0.5],
            stored.document_area(),
            1.0,
            0.0,
        );
        harness::show_for_pick(&mut r, id, &request);
        let picked = test_gpu::block_on(
            r.chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve(),
        )
        .unwrap();
        match picked {
            Some(renderer::PickedData::HistogramBin {
                series_id,
                bin_index,
                ..
            }) => {
                assert_eq!(series_id, "bars");
                assert_eq!(bin_index, ORDER[GENES - 1] as usize, "{side:?}");
            }
            other => panic!("{side:?}: expected the top bar, got {other:?}"),
        }
        r.chart_mut(id).unwrap().remove().unwrap();
    }
}

/// A clustered heatmap (#659): a dense matrix whose rows and columns the
/// host's clusterings order, a dendrogram docked to the left whose leaf `r`
/// sits in row slot `r`, and a sample strip docked on top that follows the
/// column order. Every cell picks its own entry from the ordered slot it
/// is drawn in, each leaf's edge meets the middle of its row and not the
/// boundary between rows, and each strip cell's colour is its sample's, at
/// 1x and 2x.
#[cfg(all(feature = "tracks", feature = "hierarchy"))]
#[test]
fn a_clustered_heatmap_aligns_its_dendrogram_and_strip_with_the_order() {
    use renderer::hierarchy::{TreeAxis, TreeSeries};
    use renderer::{CellRef, DockSide, Subplot, TREE_ROOT, TrackDock};
    const GENES: usize = 4;
    const SAMPLES: usize = 3;
    // Slot -> gene (bottom row first) and slot -> sample: the leaves of
    // the host's trees in order.
    const ROWS: [u32; GENES] = [3, 1, 0, 2];
    const COLS: [u32; SAMPLES] = [2, 0, 1];
    let mut r = renderer();
    let values: Vec<f32> = (0..GENES * SAMPLES).map(|i| i as f32).collect();
    r.add_column("z", &values).unwrap();
    // Root (0); A (1) over leaves 2, 3; B (4) over leaves 5, 6.
    let parent = vec![TREE_ROOT, 0, 1, 1, 0, 4, 4];
    r.upsert_tree("tree", &renderer::TreeSource { parent: &parent })
        .unwrap();
    r.add_column("height", &vec![2.0f32, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
        .unwrap();
    r.add_column("strip.sample", &(0..SAMPLES as u32).collect::<Vec<_>>())
        .unwrap();
    r.add_column("strip.row", &vec![0u32; SAMPLES]).unwrap();
    // Sample 0 red, 1 blue, 2 yellow.
    r.add_column("strip.glyph", &vec![0u32, 1, 2]).unwrap();
    let series = [
        SeriesConfig::new(
            "heat",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![TileGlyph::new("value", GREY)])
                    .with_dense_columns(Some(SAMPLES as u32))
                    .with_color_map(Some(renderer::data_config::PointColorMap::new("z"))),
            ),
        ),
        SeriesConfig::new(
            "tree",
            "height",
            "tree",
            DataRenderType::Tree(
                TreeSeries::new(
                    renderer::data_config::DataLineStyleConfig::new()
                        .with_line_style(renderer::line::LineStylePreset::Solid)
                        .with_line_color(GREEN)
                        .with_line_width(3.0)
                        .with_fill(None),
                )
                .with_depth_axis(TreeAxis::X),
            ),
        ),
        SeriesConfig::new(
            "strip",
            "strip.sample",
            "strip.row",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![
                    TileGlyph::new("s0", RED),
                    TileGlyph::new("s1", BLUE),
                    TileGlyph::new("s2", YELLOW),
                ])
                .with_glyph_column(Some("strip.glyph".into())),
            ),
        ),
    ];
    let bare = |max: f64, categories: Option<Arc<[Category]>>| {
        let mut track = renderer::default::default_config();
        track.legend.visible = false;
        track.chart_title.visible = false;
        for axis in [
            &mut track.bottom_x,
            &mut track.top_x,
            &mut track.left_y,
            &mut track.right_y,
        ] {
            axis.out_margin = 0.0;
            axis.label_style.visible = false;
            axis.line_visible = false;
            axis.tick = renderer::config::TickVisibility::None;
        }
        track.grid.show_major_x = false;
        track.grid.show_major_y = false;
        track.grid.show_minor_x = false;
        track.grid.show_minor_y = false;
        track.bottom_x.min = 0.0;
        track.bottom_x.max = max;
        track.left_y.categories = categories;
        track
    };
    let mut config = chart(SAMPLES, GENES).config().clone();
    config.bottom_x.category_order = Some(COLS.to_vec().into());
    config.left_y.category_order = Some(ROWS.to_vec().into());
    config.left_y.out_margin = 110.0;
    config.top_x.out_margin = 50.0;
    config.colorbar = Some(colorbar());
    config.colorbar.as_mut().unwrap().axis.max = (GENES * SAMPLES - 1) as f64;
    config.colorbar.as_mut().unwrap().visible = false;
    config.subplots.push(
        Subplot::docked(bare(2.0, None), CellRef::Parent, DockSide::Left, 80.0)
            .with_dock(Some(
                TrackDock::new(CellRef::Parent, DockSide::Left, 80.0).with_gap(4.0),
            ))
            .with_series(vec!["tree".into()]),
    );
    config.subplots.push(
        Subplot::docked(
            bare(1.0, Some(names("strip", 1))),
            CellRef::Parent,
            DockSide::Top,
            20.0,
        )
        .with_dock(Some(
            TrackDock::new(CellRef::Parent, DockSide::Top, 20.0).with_gap(4.0),
        ))
        .with_series(vec!["strip".into()]),
    );
    let document = Chart::new(config);
    let mut placed = document.config().clone();
    placed.place_docked_tracks();
    assert_eq!(placed.document_area(), document.config().document_area());
    let da = placed.data_area().unwrap().0;
    let tree = placed.subplot_config(0).unwrap().data_area().unwrap().0;
    let strip = placed.subplot_config(1).unwrap().data_area().unwrap().0;
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&document, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        harness::save(&format!("tile_clustered_heatmap_{scale}x"), &img);
        let s = |v: f32| (v * scale) as u32;
        let row_h = da.height as f32 / GENES as f32;
        // Halfway along each leaf's edge (height 0.5 of 2).
        let edge_x = s(tree.x as f32 + tree.width as f32 * 0.25);
        for slot in 0..GENES {
            let mid = da.y as f32 + row_h * (GENES - 1 - slot) as f32 + row_h * 0.5;
            let leaf = bbox(
                &img,
                (edge_x - 1, s(mid - 4.0), edge_x + 2, s(mid + 4.0)),
                is_green,
            );
            assert!(leaf.is_some(), "{scale}x leaf in slot {slot}");
            if slot > 0 {
                let between = da.y as f32 + row_h * (GENES - slot) as f32;
                assert!(
                    bbox(
                        &img,
                        (edge_x - 1, s(between - 2.0), edge_x + 2, s(between + 2.0)),
                        is_green
                    )
                    .is_none(),
                    "{scale}x no leaf between slots {} and {slot}",
                    slot - 1
                );
            }
        }
        let col_w = da.width as f32 / SAMPLES as f32;
        let strip_y = s(strip.y as f32 + strip.height as f32 * 0.5);
        for (slot, &sample) in COLS.iter().enumerate() {
            let x = s(da.x as f32 + col_w * (slot as f32 + 0.5));
            let p = pixel(&img, x, strip_y);
            let ok = [is_red, is_blue, is_yellow][sample as usize](p);
            assert!(ok, "{scale}x strip slot {slot}: {p:?}");
        }
    }
    // Each ordered slot picks its gene's and sample's entry.
    for (sy, &gene) in ROWS.iter().enumerate() {
        for (sx, &sample) in COLS.iter().enumerate() {
            assert_eq!(
                pick(
                    &mut r,
                    &document,
                    &series,
                    1.0,
                    at(&document, sx as f64, sy as f64, 1.0)
                ),
                Some(("heat".into(), gene as usize * SAMPLES + sample as usize)),
                "slot ({sx}, {sy})"
            );
        }
    }
}

/// A substitution spectrum (#673): one category bar series whose bars take
/// their class' colour through per-bar overrides, under a class band drawn
/// as a one-row tile matrix in a track docked on top. Each context's bar
/// has the colour of the band cell over it, at 1x and 2x, and a bar picks
/// its context.
#[cfg(feature = "tracks")]
#[test]
fn a_spectrum_colours_each_bar_as_the_band_over_it() {
    use renderer::data_config::{CategoryBarOverride, CategoryBarTarget};
    use renderer::{CellRef, DockSide, LayerRef, Subplot, TrackDock};
    const CONTEXTS: usize = 12;
    const PER_CLASS: usize = 4;
    let classes = [RED, BLUE, GREEN];
    let mut r = renderer();
    r.add_column(
        "context",
        &(0..CONTEXTS).map(|i| i as f32).collect::<Vec<_>>(),
    )
    .unwrap();
    r.add_column("share", &vec![3.0f32; CONTEXTS]).unwrap();
    r.add_column("band.context", &(0..CONTEXTS as u32).collect::<Vec<_>>())
        .unwrap();
    r.add_column("band.row", &vec![0u32; CONTEXTS]).unwrap();
    r.add_column(
        "band.class",
        &(0..CONTEXTS as u32)
            .map(|i| i / PER_CLASS as u32)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let overrides = (PER_CLASS..CONTEXTS)
        .map(|i| {
            CategoryBarOverride::new(CategoryBarTarget::new(format!("s{i}"), "spectrum"))
                .with_color(Some(classes[i / PER_CLASS]))
        })
        .collect();
    let series = [
        SeriesConfig::new(
            "spectrum",
            "context",
            "share",
            DataRenderType::CategoryBars(
                renderer::CategoryBarSeries::new(classes[0])
                    .with_style(harness::flat_style())
                    .with_overrides(Some(overrides)),
            ),
        ),
        SeriesConfig::new(
            "band",
            "band.context",
            "band.row",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(
                    classes
                        .iter()
                        .enumerate()
                        .map(|(k, &c)| TileGlyph::new(format!("class {k}"), c))
                        .collect::<Vec<_>>(),
                )
                .with_glyph_column(Some("band.class".into())),
            ),
        ),
    ];
    let mut config = chart(CONTEXTS, 0).config().clone();
    config.left_y.categories = None;
    config.left_y.min = 0.0;
    config.left_y.max = 4.0;
    config.top_x.out_margin = 40.0;
    let mut band = renderer::default::default_config();
    band.legend.visible = false;
    band.chart_title.visible = false;
    for axis in [
        &mut band.bottom_x,
        &mut band.top_x,
        &mut band.left_y,
        &mut band.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = renderer::config::TickVisibility::None;
    }
    band.left_y.categories = Some(names("band", 1));
    config.subplots.push(
        Subplot::docked(band, CellRef::Parent, DockSide::Top, 16.0)
            .with_dock(Some(
                TrackDock::new(CellRef::Parent, DockSide::Top, 16.0).with_gap(4.0),
            ))
            .with_series(vec!["band".into()]),
    );
    let document = Chart::new(config);
    let placed = document.config().clone();
    let da = placed.data_area().unwrap().0;
    let strip = placed.subplot_config(0).unwrap().data_area().unwrap().0;
    let preds = [is_red, is_blue, is_green];
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&document, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        harness::save(&format!("tile_spectrum_{scale}x"), &img);
        let s = |v: f32| (v * scale) as u32;
        let band_y = s(strip.y as f32 + strip.height as f32 * 0.5);
        for i in 0..CONTEXTS {
            let (x, bar_y) = at(&document, i as f64, 1.5, scale);
            let want = preds[i / PER_CLASS];
            assert!(want(pixel(&img, x, bar_y)), "{scale}x bar {i}");
            assert!(want(pixel(&img, x, band_y)), "{scale}x band over bar {i}");
        }
        assert!(s(strip.y as f32 + strip.height as f32) <= s(da.y as f32));
    }
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(document.config().clone(), series.to_vec())
        .unwrap();
    r.chart_mut(id)
        .unwrap()
        .set_active_layer(LayerRef::Base)
        .unwrap();
    let (x, y) = at(&document, 6.0, 1.5, 1.0);
    let request = renderer::GpuPickRequest::new(
        [x as f32, y as f32],
        document.config().document_area(),
        1.0,
        0.0,
    );
    harness::show_for_pick(&mut r, id, &request);
    let picked = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    match picked {
        Some(renderer::PickedData::HistogramBin {
            series_id,
            bin_index,
            ..
        }) => assert_eq!((series_id.as_str(), bin_index), ("spectrum", 6)),
        other => panic!("expected bar 6, got {other:?}"),
    }
}

/// A sequence alignment (#672): a dense tile matrix whose glyph column is
/// the residue code. Each cell draws its residue's glyph, a gap (a code
/// past the glyph table) leaves the background cell and picks nothing,
/// and a residue picks its entry, at 1x and 2x.
#[test]
fn an_alignment_draws_residues_by_code_and_leaves_gaps_empty() {
    const COLUMNS: usize = 3;
    // Two sequences: R B gap / gap R B, codes 0 red, 1 blue, 2 past the table.
    let codes = vec![0u32, 1, 2, 2, 0, 1];
    let mut r = renderer();
    r.add_column("residue", &codes).unwrap();
    let series = SeriesConfig::new(
        "msa",
        "",
        "",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![TileGlyph::new("R", RED), TileGlyph::new("B", BLUE)])
                .with_glyph_column(Some("residue".into()))
                .with_dense_columns(Some(COLUMNS as u32))
                .with_background(Some(GREY)),
        ),
    );
    let chart = chart(COLUMNS, 2);
    let preds: [fn(&[u8]) -> bool; 3] = [is_red, is_blue, is_grey];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        harness::save(&format!("tile_alignment_{scale}x"), &img);
        for (i, &code) in codes.iter().enumerate() {
            let (x, y) = ((i % COLUMNS) as f64, (i / COLUMNS) as f64);
            let (px, py) = at(&chart, x, y, scale);
            assert!(
                preds[code as usize](pixel(&img, px, py)),
                "{scale}x entry {i}: {:?}",
                pixel(&img, px, py)
            );
            let hit = pick(
                &mut r,
                &chart,
                std::slice::from_ref(&series),
                scale,
                (px, py),
            );
            let want = (code < 2).then(|| ("msa".to_string(), i));
            assert_eq!(hit, want, "{scale}x pick of entry {i}");
        }
    }
}

/// A letter glyph (#672) draws the bundled face's outline of its character
/// in its colour, as tall as the glyph box and centred, with its own
/// proportions where they fit: an
/// `H` inks its stems and crossbar and leaves the gaps between them, at 1x
/// and 2x. A box shorter than `letter_min_px` draws nothing, the pick
/// still reports the entry under a drawn letter, and a character the face
/// cannot draw or whitespace is refused.
#[cfg(feature = "sequence")]
#[test]
fn a_letter_glyph_draws_its_outline_and_hides_below_the_threshold() {
    let mut r = renderer();
    r.add_column("code", &vec![0u32]).unwrap();
    let letter = |ch: char, min: f32| {
        SeriesConfig::new(
            "letters",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(vec![
                    TileGlyph::new("H", RED).with_shape(TileShape::Letter(ch)),
                ])
                .with_glyph_column(Some("code".into()))
                .with_dense_columns(Some(1))
                .with_letter_min_px(min),
            ),
        )
    };
    let chart = chart(1, 1);
    let series = letter('H', 8.0);
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        harness::save(&format!("tile_letter_{scale}x"), &img);
        let (x0, y0, x1, y1) = cell(&chart, 0.0, 0.0, scale);
        let ink = bbox(&img, (x0, y0, x1, y1), is_red).expect("the letter draws");
        // As tall as the cell, narrower than it, centred.
        let (w, h) = (ink.2 + 1 - ink.0, ink.3 + 1 - ink.1);
        assert!(
            (h as i64 - (y1 - y0) as i64).abs() <= 2,
            "{scale}x height {h} of {}",
            y1 - y0
        );
        assert!(w < x1 - x0 && w * 2 > h, "{scale}x width {w}, height {h}");
        let cx = (ink.0 + ink.2) / 2;
        let cy = (ink.1 + ink.3) / 2;
        assert!(is_red(pixel(&img, cx, cy)), "{scale}x crossbar");
        assert!(
            !is_red(pixel(&img, cx, ink.1 + h / 8)),
            "{scale}x gap above the bar"
        );
        assert!(
            !is_red(pixel(&img, cx, ink.3 - h / 8)),
            "{scale}x gap below the bar"
        );
        assert!(
            is_red(pixel(&img, ink.0 + w / 16, ink.1 + h / 8)),
            "{scale}x left stem"
        );
        assert!(
            is_red(pixel(&img, ink.2 - w / 16, ink.3 - h / 8)),
            "{scale}x right stem"
        );
        assert_eq!(
            pick(
                &mut r,
                &chart,
                std::slice::from_ref(&series),
                scale,
                (cx, cy)
            ),
            Some(("letters".into(), 0)),
            "{scale}x pick"
        );
    }
    // Past the threshold: the cell is a few hundred pixels tall.
    let hidden = letter('H', 256.0);
    let img = export(&mut r, &chart, std::slice::from_ref(&hidden), 1.0);
    let (x0, y0, x1, y1) = cell(&chart, 0.0, 0.0, 1.0);
    assert_eq!(
        bbox(&img, (x0, y0, x1, y1), is_red),
        None,
        "below the threshold"
    );
    // A character the bundled face has no outline for is refused when the
    // series is drawn; whitespace by the model.
    for ch in ['\u{4e00}', ' '] {
        let err = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &[letter(ch, 8.0)]),
                renderer::ExportOptions::panel(1.0),
            )
            .block_on()
            .err()
            .unwrap_or_else(|| panic!("{ch:?} is refused"));
        assert!(err.to_string().contains("letter"), "{ch:?}: {err}");
    }
}

/// A picked entry's ring and a row set's keep their logical width in a 2x
/// export.
#[test]
fn tile_highlights_keep_their_width_at_2x() {
    let mut r = renderer();
    let series = oncoprint(&mut r);
    let chart = chart(5, 4);
    harness::check_highlight_scales(
        "tile matrix",
        &mut r,
        chart.config(),
        &series,
        &[],
        renderer::config::PickedDataRef::Point {
            source_id: None,
            series_id: "onco".into(),
            point_index: 2,
        },
        Some(&[0, 2]),
    );
}

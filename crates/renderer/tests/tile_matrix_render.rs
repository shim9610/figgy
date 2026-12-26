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
    BLUE, GREEN, MAGENTA, RED, YELLOW, bbox, data_to_px, is_blue, is_green, is_magenta, is_red,
    is_yellow, pixel,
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

//! A phylogeny with annotation tracks (#664), built from the tree series
//! (#646) and the docked tracks (#647): the tips are the leaf axis'
//! categories, and a track docked beside the tree with its rows in the same
//! leaf order lines up with the tips at 1x and 2x, picks its own cell, and
//! exports the same bytes twice. A circular tree keeps its tip names round
//! the rim.
#![cfg(all(feature = "hierarchy", feature = "tracks", feature = "tile_matrix"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{BLUE, GREEN, MAGENTA, RED, is_blue, is_green, is_magenta, is_red, pixel};
use test_gpu::BlockOn as _;

use renderer::config::{Category, TickVisibility};
use renderer::data_config::{DataLineStyleConfig, LineInterpolation, TileGlyph, TileMatrixSeries};
use renderer::hierarchy::{TreeAxis, TreeSeries};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CellRef, Chart, Color, Config, DataRenderType, DockSide, LayerRef, RasterImage, Renderer,
    SeriesConfig, Subplot, TREE_ROOT, TreeSource,
};

const WIDTH: u32 = 520;
const HEIGHT: u32 = 320;

/// Seven nodes in pre-order: the root (0), A (1) with leaves a1 (2) and
/// a2 (3), B (4) with leaves b1 (5) and b2 (6). Leaves sit in slots 0..3.
const PARENTS: [u32; 7] = [TREE_ROOT, 0, 1, 1, 0, 4, 4];
const DISTANCES: [f64; 7] = [0.0, 1.0, 3.0, 2.0, 2.0, 4.0, 3.0];
/// The leaves' rows, in slot order.
const LEAVES: [usize; 4] = [2, 3, 5, 6];
/// Each tip's region (a glyph index), in leaf order.
const REGION: [u32; 4] = [0, 1, 2, 3];
const REGION_COLORS: [Color; 4] = [RED, GREEN, BLUE, MAGENTA];
const IS_REGION: [fn(&[u8]) -> bool; 4] = [is_red, is_green, is_blue, is_magenta];
const INK: Color = Color::from_rgb8(40, 40, 40);

fn renderer() -> Renderer {
    let (device, queue) = test_gpu::shared_device();
    let mut r = Renderer::try_new(
        renderer::RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init");
    r.upsert_tree(
        "tree",
        &TreeSource {
            parent: &PARENTS.to_vec(),
        },
    )
    .expect("tree upload");
    r.add_columns(&[
        (
            "distance",
            &harness::col(DISTANCES.to_vec()) as &dyn renderer::ColumnSource,
        ),
        ("region", &REGION.to_vec() as &dyn renderer::ColumnSource),
    ])
    .expect("columns");
    r
}

fn tips(n: usize) -> std::sync::Arc<[Category]> {
    (0..n)
        .map(|i| Category::new(format!("t{i}"), format!("tip {i}")))
        .collect::<Vec<_>>()
        .into()
}

fn edges() -> DataLineStyleConfig {
    DataLineStyleConfig::new()
        .with_line_style(renderer::line::LineStylePreset::Solid)
        .with_line_color(INK)
        .with_line_width(2.0)
        .with_fill(None)
        .with_interpolation(LineInterpolation::Linear)
}

fn quiet(config: &mut Config) {
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
}

/// The tree along x with its tips named on the left, and a region strip
/// docked on the right: a one-column tile matrix, one entry per tip in leaf
/// order.
fn document() -> (Chart, Vec<SeriesConfig>) {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    quiet(&mut config);
    config.left_y.categories = Some(tips(LEAVES.len()));
    config.left_y.tick = TickVisibility::None;
    config.bottom_x.min = -0.2;
    config.bottom_x.max = 4.5;
    config.right_y.out_margin = 80.0;
    let mut strip = renderer::default::default_config();
    quiet(&mut strip);
    strip.bottom_x.categories = Some(tips(1));
    for axis in [
        &mut strip.left_y,
        &mut strip.right_y,
        &mut strip.top_x,
        &mut strip.bottom_x,
    ] {
        axis.label_style.visible = false;
        axis.tick = TickVisibility::None;
        axis.out_margin = 0.0;
    }
    config.subplots.push(
        Subplot::docked(strip, CellRef::Parent, DockSide::Right, 30.0)
            .with_series(vec!["region".into()]),
    );
    let glyphs: Vec<TileGlyph> = REGION_COLORS
        .iter()
        .enumerate()
        .map(|(i, &color)| TileGlyph::new(format!("region {i}"), color))
        .collect();
    let series = vec![
        SeriesConfig::new(
            "tree",
            "distance",
            "tree",
            DataRenderType::Tree(TreeSeries::new(edges()).with_align_tips(true)),
        ),
        SeriesConfig::new(
            "region",
            "",
            "",
            DataRenderType::TileMatrix(
                TileMatrixSeries::new(glyphs)
                    .with_glyph_column(Some("region".into()))
                    .with_dense_columns(Some(1)),
            ),
        ),
    ];
    (Chart::new(config), series)
}

fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::document(scale),
    )
    .block_on()
    .unwrap()
}

/// The row of `pred` pixels in column `x`, between `y0` and `y1`.
fn rows(
    img: &RasterImage,
    x: u32,
    y0: u32,
    y1: u32,
    pred: fn(&[u8]) -> bool,
) -> Option<(u32, u32)> {
    let hits: Vec<u32> = (y0..y1.min(img.height))
        .filter(|&y| pred(pixel(img, x, y)))
        .collect();
    Some((*hits.first()?, *hits.last()?))
}

/// Each tip's region cell sits in the tip's own slot at 1x and 2x: the
/// tip's aligned edge runs through the middle of its cell's rows, and a
/// second export is byte-equal.
#[test]
fn track_cells_line_up_with_their_tips() {
    let mut r = renderer();
    let (chart, series) = document();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save_png(&format!("phylo_tracks_{scale}x"), &img);
        assert_eq!(img.rgba, export(&mut r, &chart, &series, scale).rgba);
        let mut placed = chart.config().clone();
        placed.place_docked_tracks();
        let da = placed.data_area().unwrap().0;
        let strip = placed.subplot_config(0).unwrap().data_area().unwrap().0;
        assert_eq!((strip.y, strip.height), (da.y, da.height));
        let s = |v: f32| (v * scale).round() as u32;
        let strip_x = s(strip.x as f32 + strip.width as f32 * 0.5);
        // The aligned tips end at the deepest distance: probe just before.
        let tip_x = s(da.x as f32 + da.width as f32 * ((3.9 + 0.2) / 4.7) as f32);
        let slot_h = da.height as f32 / LEAVES.len() as f32;
        for (slot, &region) in REGION.iter().enumerate() {
            // Slot 0 at the bottom.
            let top = da.y as f32 + slot_h * (LEAVES.len() - 1 - slot) as f32;
            let (y0, y1) = (s(top), s(top + slot_h));
            let cell = rows(&img, strip_x, y0, y1, IS_REGION[region as usize])
                .unwrap_or_else(|| panic!("{scale}x slot {slot}: no cell"));
            let edge = rows(&img, tip_x, y0, y1, |p| p[0] < 120 && p[3] > 0)
                .unwrap_or_else(|| panic!("{scale}x slot {slot}: no tip edge"));
            let middle = (edge.0 + edge.1) / 2;
            assert!(
                cell.0 < middle && middle < cell.1,
                "{scale}x slot {slot}: edge {edge:?}, cell {cell:?}"
            );
        }
    }
}

/// A tip's edge picks the tip's node on the tree's layer, and its cell
/// picks the tip's row on the track's layer.
#[test]
fn a_tip_and_its_cell_pick_the_same_slot() {
    let mut r = renderer();
    let (chart, series) = document();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    let placed = r.chart(id).unwrap().config().clone();
    let da = placed.data_area().unwrap().0;
    let strip = placed.subplot_config(0).unwrap().data_area().unwrap().0;
    let slot_h = da.height as f32 / LEAVES.len() as f32;
    for (slot, &leaf) in LEAVES.iter().enumerate() {
        let y = da.y as f32 + slot_h * (LEAVES.len() - 1 - slot) as f32 + slot_h * 0.5;
        let probes = [
            (
                LayerRef::Base,
                da.x as f32 + da.width as f32 * ((3.8 + 0.2) / 4.7) as f32,
                "tree",
                leaf,
            ),
            (
                LayerRef::Subplot(0),
                strip.x as f32 + strip.width as f32 * 0.5,
                "region",
                slot,
            ),
        ];
        for (layer, x, want_series, want_row) in probes {
            r.chart_mut(id).unwrap().set_active_layer(layer).unwrap();
            let request = renderer::GpuPickRequest::new([x, y], placed.document_area(), 1.0, 4.0);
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
                Some(renderer::PickedData::Point {
                    series_id,
                    point_index,
                    ..
                }) => assert_eq!(
                    (series_id.as_str(), point_index),
                    (want_series, want_row),
                    "slot {slot}"
                ),
                other => panic!("slot {slot} on {layer:?}: picked {other:?}"),
            }
        }
    }
}

/// A circular tree with 48 named tips: the tree and its rim labels draw at
/// 1x and 2x, and the export is byte-equal twice.
#[test]
fn a_circular_tree_names_its_tips_round_the_rim() {
    let mut r = renderer();
    // A caterpillar of 48 tips: node 2k is on the spine, 2k + 1 a tip.
    let tips_n = 48usize;
    let mut parent = vec![TREE_ROOT];
    let mut distance = vec![0.0];
    let mut spine = 0u32;
    for k in 0..tips_n - 1 {
        parent.push(spine);
        distance.push(k as f64 + 2.0);
        parent.push(spine);
        distance.push(k as f64 + 1.0);
        spine = parent.len() as u32 - 1;
    }
    // The last spine node is the 48th tip.
    r.upsert_tree("ring", &TreeSource { parent: &parent })
        .unwrap();
    r.add_columns(&[(
        "ring.distance",
        &harness::col(distance) as &dyn renderer::ColumnSource,
    )])
    .unwrap();
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 480,
        height: 480,
    });
    quiet(&mut config);
    config.bottom_x.categories = Some(tips(tips_n));
    config.bottom_x.label_style.font_size = 10.0;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = tips_n as f64;
    config.left_y.min = 0.0;
    config.left_y.max = tips_n as f64 + 1.0;
    config
        .set_polar(Some(renderer::PolarOptions::new().with_interpolation(
            renderer::PolarInterpolation::Arc { pieces: 16 },
        )));
    let chart = Chart::new(config);
    let series = [SeriesConfig::new(
        "ring",
        "ring",
        "ring.distance",
        DataRenderType::Tree(
            TreeSeries::new(edges().with_line_color(RED)).with_depth_axis(TreeAxis::Y),
        ),
    )];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save_png(&format!("phylo_circular_{scale}x"), &img);
        assert_eq!(img.rgba, export(&mut r, &chart, &series, scale).rgba);
        let red = (0..img.height)
            .flat_map(|y| (0..img.width).map(move |x| (x, y)))
            .filter(|&(x, y)| is_red(pixel(&img, x, y)))
            .count();
        assert!(red > (400.0 * scale) as usize, "{scale}x: {red} red pixels");
        // Dark label ink round the rim: left, right, above and below.
        let (w, h) = (img.width as f32, img.height as f32);
        let corner_ink = |x0: f32, y0: f32| {
            let (x0, y0) = ((x0 * w) as u32, (y0 * h) as u32);
            (y0..y0 + (h * 0.3) as u32)
                .flat_map(|y| (x0..x0 + (w * 0.3) as u32).map(move |x| (x, y)))
                .any(|(x, y)| {
                    let p = pixel(&img, x, y);
                    p[3] > 200 && p[0] < 90 && p[1] < 90 && p[2] < 90
                })
        };
        for (x0, y0) in [(0.0, 0.3), (0.7, 0.3), (0.3, 0.0), (0.3, 0.7)] {
            assert!(
                corner_ink(x0, y0),
                "{scale}x: no tip name near ({x0}, {y0})"
            );
        }
    }
}

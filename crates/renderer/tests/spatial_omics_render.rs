//! The spatial omics view (#661) as the composition of three existing
//! series in one chart: a tissue image (`RgbImage`), the segmented cells
//! (`Polygons`, coloured by category) and the transcripts (a scatter
//! coloured through the point style table). Checks the layer order, the
//! pick across the layers at 1x and 2x and the PNG export at both scales.
#![cfg(all(feature = "polygon", feature = "field"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::to8;
use test_gpu::shared_device;

use std::sync::Arc;

use renderer::data_config::{
    DataScatterPointStyleConfig, DataScatterStyleConfig, MatrixRef, ScatterShape, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, DataRenderType, PickedData, PolygonCategory, PolygonColor, PolygonSeries,
    RaggedSource, RasterImage, Renderer, RendererDevice, SeriesConfig, encode_png,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const TISSUE: [f32; 3] = [0.9, 0.7, 0.8];
const CELL_A: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
const CELL_B: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 1.0,
    a: 1.0,
};
const GENE_0: Color = Color {
    r: 0.0,
    g: 0.6,
    b: 0.0,
    a: 1.0,
};
const GENE_1: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut renderer = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        64 * 1024 * 1024,
    )
    .expect("renderer init");
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .expect("GPU picking");
    renderer
}

/// Grid and legend off over `0..10 × 0..10`.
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
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 10.0);
    chart
}

/// A uniform 10 × 10 tissue image over `0..10²`, two square cells
/// (`1..4²`, cluster 0, and `6..9²`, cluster 1) and two transcripts, one
/// inside each cell.
fn register(renderer: &mut Renderer) -> Vec<SeriesConfig> {
    let centres: Vec<f32> = (0..10).map(|i| i as f32 + 0.5).collect();
    renderer.add_column("he.x", &centres).unwrap();
    renderer.add_column("he.y", &centres).unwrap();
    let mut channels: [Vec<String>; 3] = Default::default();
    for (k, level) in TISSUE.iter().enumerate() {
        for c in 0..10 {
            let id = format!("he.{k}.{c}");
            renderer.add_column(id.clone(), &vec![*level; 10]).unwrap();
            channels[k].push(id);
        }
    }
    let xs: Vec<f32> = vec![1.0, 4.0, 4.0, 1.0, 6.0, 9.0, 9.0, 6.0];
    let ys: Vec<f32> = vec![1.0, 1.0, 4.0, 4.0, 6.0, 6.0, 9.0, 9.0];
    let offsets: Vec<u32> = vec![0, 4, 8];
    renderer
        .upsert_ragged(
            "cell.x",
            &RaggedSource {
                values: &xs,
                offsets: &offsets,
            },
        )
        .unwrap();
    renderer.add_column("cell.y", &ys).unwrap();
    renderer
        .add_column("cell.cluster", &vec![0f32, 1.0])
        .unwrap();
    renderer.add_column("tx.x", &vec![2.0f32, 8.0]).unwrap();
    renderer.add_column("tx.y", &vec![2.0f32, 8.0]).unwrap();
    renderer.add_column("tx.gene", &vec![1f32, 0.0]).unwrap();
    let [red, green, blue] = channels.map(MatrixRef::columns_are_x);
    let categories: Arc<[PolygonCategory]> = [
        PolygonCategory::new("A", CELL_A),
        PolygonCategory::new("B", CELL_B),
    ]
    .into_iter()
    .collect();
    let table = [GENE_0, GENE_1]
        .into_iter()
        .map(|c| DataScatterPointStyleConfig::new().with_point_color(Some(c)))
        .collect();
    vec![
        SeriesConfig::rgb_image("tissue", "he.x", "he.y", red, green, blue),
        SeriesConfig::new(
            "cells",
            "cell.x",
            "cell.y",
            DataRenderType::Polygons(PolygonSeries::new(Color::BLACK).with_color_by(
                PolygonColor::Category {
                    column: "cell.cluster".into(),
                    categories,
                },
            )),
        ),
        SeriesConfig::new(
            "transcripts",
            "tx.x",
            "tx.y",
            DataRenderType::Xy(XySeries::scatter(
                DataScatterStyleConfig::new()
                    .with_point_shape(ScatterShape::CircleFilled)
                    .with_point_size(10.0)
                    .with_point_style_table(Some(table))
                    .with_point_style_index_column(Some("tx.gene".into())),
            )),
        ),
    ]
}

fn px(chart: &Chart, x: f64, y: f64, scale: f32) -> (u32, u32) {
    let cfg = chart.config();
    let da = cfg.data_area().expect("data area");
    let tx = x / 10.0;
    let ty = y / 10.0;
    let s = f64::from(scale);
    (
        ((da.x as f64 + tx * da.width as f64) * s) as u32,
        (((da.y + da.height) as f64 - ty * da.height as f64) * s) as u32,
    )
}

fn pixel(img: &RasterImage, (x, y): (u32, u32)) -> [i32; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    let p = &img.rgba[i..i + 4];
    [p[0] as i32, p[1] as i32, p[2] as i32, p[3] as i32]
}

fn assert_colour(img: &RasterImage, at: (u32, u32), want: [f32; 3], what: &str) {
    let got = pixel(img, at);
    let expected = want.map(to8);
    assert!(
        got.iter().zip(expected).all(|(g, e)| (*g - e).abs() <= 2),
        "{what} at {at:?}: got {got:?}, expected {expected:?}"
    );
}

fn rgb(c: Color) -> [f32; 3] {
    [c.r, c.g, c.b]
}

fn probe(name: &str, img: &RasterImage) {
    let dir = std::env::var("FIGGY_PROBE_DIR")
        .unwrap_or_else(|_| env!("CARGO_TARGET_TMPDIR").to_string());
    std::fs::create_dir_all(&dir).expect("probe directory");
    std::fs::write(
        format!("{dir}/probe_spatial_omics_{name}.png"),
        encode_png(img).expect("png"),
    )
    .expect("write probe");
}

/// The image underneath, the cells over it in their cluster's colour and
/// each transcript over its cell in its gene's colour, at 1x and 2x.
#[test]
fn image_cells_and_transcripts_draw_in_series_order() {
    let mut renderer = renderer();
    let series = register(&mut renderer);
    let chart = chart();
    for scale in [1.0f32, 2.0] {
        let img = renderer
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        probe(&format!("{scale}x"), &img);
        assert_colour(&img, px(&chart, 5.0, 5.0, scale), TISSUE, "tissue");
        assert_colour(&img, px(&chart, 3.3, 1.6, scale), rgb(CELL_A), "cell A");
        assert_colour(&img, px(&chart, 8.4, 6.6, scale), rgb(CELL_B), "cell B");
        assert_colour(&img, px(&chart, 2.0, 2.0, scale), rgb(GENE_1), "gene 1");
        assert_colour(&img, px(&chart, 8.0, 8.0, scale), rgb(GENE_0), "gene 0");
    }
}

/// A pick on a transcript reports its row, a pick on a cell away from its
/// transcript reports the cell. A pick at a display scale reads the scaled
/// display (`set_display`), which the polygon and scatter tests cover.
#[test]
fn picks_reach_the_top_layer_under_the_cursor() {
    let mut renderer = renderer();
    let series = register(&mut renderer);
    let chart = chart();
    let id = renderer
        .register_chart(chart.config().clone(), series)
        .unwrap();
    let scale = 1.0f32;
    // The point pick reads the ink an on-screen prepare draws (#498).
    let area = chart.config().chart_area.0;
    let mut view = renderer
        .create_chart_view(
            &chart,
            area,
            renderer::ViewOptions::new().with_display_scale(scale),
        )
        .unwrap();
    renderer
        .prepare_registered(&mut [renderer::RegisteredChartDrawItem {
            chart_id: id,
            view: &mut view,
        }])
        .unwrap();
    let mut pick = |x: f64, y: f64| {
        let (px, py) = px(&chart, x, y, scale);
        let request = renderer::GpuPickRequest::new(
            [px as f32 + 0.5, py as f32 + 0.5],
            Rect {
                x: 0,
                y: 0,
                width: (WIDTH as f32 * scale) as u32,
                height: (HEIGHT as f32 * scale) as u32,
            },
            scale,
            2.0,
        );
        renderer
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve_full()
            .block_on()
            .unwrap()
            .picked
    };
    match pick(8.0, 8.0) {
        Some(PickedData::Point {
            series_id,
            point_index,
            ..
        }) => {
            assert_eq!(series_id, "transcripts", "{scale}x");
            assert_eq!(point_index, 1, "{scale}x");
        }
        other => panic!("{scale}x: expected transcript 1, got {other:?}"),
    }
    match pick(3.3, 1.6) {
        Some(PickedData::Polygon {
            series_id,
            polygon_index,
            ..
        }) => {
            assert_eq!(series_id, "cells", "{scale}x");
            assert_eq!(polygon_index, 0, "{scale}x");
        }
        other => panic!("{scale}x: expected cell 0, got {other:?}"),
    }
}

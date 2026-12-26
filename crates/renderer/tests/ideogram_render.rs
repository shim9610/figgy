//! Chromosome ideograms (#679) are polygon series on a categorical x axis
//! with an inverted y axis: each band paints its stain colour where the
//! categorical slot and the inverted position place it, at 1x and 2x, and a
//! pick answers the band under the cursor.
#![cfg(feature = "polygon")]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::to8;
use test_gpu::shared_device;

use std::sync::Arc;

use renderer::config::Category;
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, DataRenderType, PickedData, PolygonCategory, PolygonColor, PolygonSeries,
    RaggedSource, RasterImage, Renderer, RendererDevice, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
const STAINS: [[f32; 3]; 2] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut renderer = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        16 * 1024 * 1024,
    )
    .expect("renderer init");
    renderer
        .enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .expect("GPU picking");
    renderer
}

/// Two chromosome slots, `0..100` Mb down the inverted y axis.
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
    config.bottom_x.categories =
        Some(vec![Category::new("1", "1"), Category::new("2", "2")].into());
    config.left_y.inverted = true;
    let mut chart = Chart::new(config);
    chart.set_y_range(0.0, 100.0);
    chart
}

/// Chromosome 2 (slot 1) has two bands: `0..40` Mb stained 0 and
/// `40..100` Mb stained 1, each 0.4 slots wide.
fn register(renderer: &mut Renderer) -> Vec<SeriesConfig> {
    let xs: Vec<f32> = vec![0.8, 1.2, 1.2, 0.8, 0.8, 1.2, 1.2, 0.8];
    let ys: Vec<f32> = vec![0.0, 0.0, 40.0, 40.0, 40.0, 40.0, 100.0, 100.0];
    let offsets: Vec<u32> = vec![0, 4, 8];
    renderer
        .upsert_ragged(
            "band.x",
            &RaggedSource {
                values: &xs,
                offsets: &offsets,
            },
        )
        .unwrap();
    renderer.add_column("band.y", &ys).unwrap();
    renderer.add_column("band.stain", &vec![0f32, 1.0]).unwrap();
    let categories: Arc<[PolygonCategory]> = STAINS
        .iter()
        .enumerate()
        .map(|(k, c)| PolygonCategory::new(format!("s{k}"), Color::from_rgb(c[0], c[1], c[2])))
        .collect();
    vec![SeriesConfig::new(
        "bands",
        "band.x",
        "band.y",
        DataRenderType::Polygons(PolygonSeries::new(Color::BLACK).with_color_by(
            PolygonColor::Category {
                column: "band.stain".into(),
                categories,
            },
        )),
    )]
}

/// Data `(slot, Mb)` to a pixel at `scale`: slot `i` sits at the middle of
/// the `i`-th of two equal slots, and 0 Mb at the top.
fn px(chart: &Chart, slot: f64, mb: f64, scale: f32) -> (u32, u32) {
    let da = chart.config().data_area().expect("data area");
    let s = f64::from(scale);
    (
        ((da.x as f64 + (slot + 0.5) / 2.0 * da.width as f64) * s) as u32,
        ((da.y as f64 + mb / 100.0 * da.height as f64) * s) as u32,
    )
}

fn pixel(img: &RasterImage, (x, y): (u32, u32)) -> [i32; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.rgba[i] as i32,
        img.rgba[i + 1] as i32,
        img.rgba[i + 2] as i32,
    ]
}

#[test]
fn bands_paint_in_their_slot_down_the_inverted_axis() {
    let mut renderer = renderer();
    let series = register(&mut renderer);
    let chart = chart();
    for scale in [1.0f32, 2.0] {
        let img = renderer
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::panel(scale).with_clear(Color::WHITE),
            )
            .block_on()
            .unwrap();
        for (mb, stain) in [(20.0, 0), (70.0, 1)] {
            let got = pixel(&img, px(&chart, 1.0, mb, scale));
            let want = STAINS[stain].map(to8);
            assert!(
                got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 2),
                "{scale}x band at {mb} Mb: got {got:?}, expected {want:?}"
            );
        }
        // Slot 0 holds no chromosome: the background shows.
        assert_eq!(pixel(&img, px(&chart, 0.0, 50.0, scale)), [255, 255, 255]);
    }
}

#[test]
fn a_pick_answers_the_band_under_the_cursor() {
    let mut renderer = renderer();
    let series = register(&mut renderer);
    let chart = chart();
    let id = renderer
        .register_chart(chart.config().clone(), series)
        .unwrap();
    for (mb, band) in [(20.0, 0), (70.0, 1)] {
        let (x, y) = px(&chart, 1.0, mb, 1.0);
        let request = renderer::GpuPickRequest::new(
            [x as f32 + 0.5, y as f32 + 0.5],
            Rect {
                x: 0,
                y: 0,
                width: WIDTH,
                height: HEIGHT,
            },
            1.0,
            0.0,
        );
        let hit = renderer
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve()
            .block_on()
            .unwrap();
        match hit {
            Some(PickedData::Polygon { polygon_index, .. }) => {
                assert_eq!(polygon_index, band, "{mb} Mb");
            }
            other => panic!("{mb} Mb: expected band {band}, got {other:?}"),
        }
    }
}

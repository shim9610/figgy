//! Edges whose nodes are not in a frame's pass (#669): a registered frame
//! leaves a series out while its pipelines compile in a browser (#299). An
//! edge series reads its ends and its nodes' marker sizes from its node
//! series, so it is left out of a pass its nodes are not in, and draws
//! with them once they draw. Natively every series is ready, so the test
//! leaves a series out through `pending_series_override`.
use super::*;
use crate::layout::{ChartArea, Rect};

const GREEN: Color = Color::from_rgb8(0, 255, 0);
const ORANGE: Color = Color::from_rgb8(255, 128, 0);

fn is_green(p: &[u8]) -> bool {
    p[1] > 200 && p[0] < 60 && p[2] < 60
}

fn is_orange(p: &[u8]) -> bool {
    p[0] > 200 && (90..170).contains(&p[1]) && p[2] < 60
}

fn count(pixels: &[u8], inked: fn(&[u8]) -> bool) -> usize {
    pixels.chunks_exact(4).filter(|p| inked(p)).count()
}

/// Two green nodes and an orange edge between them, installed together.
fn chart(r: &mut Renderer, edges_first: bool) -> ChartId {
    r.upsert_column("nx", &vec![1.0f64, 7.0]).unwrap();
    r.upsert_column("ny", &vec![2.0f64, 2.0]).unwrap();
    r.upsert_column("src", &vec![0u32]).unwrap();
    r.upsert_column("dst", &vec![1u32]).unwrap();
    let mut config = crate::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 320,
        height: 240,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 8.0;
    config.left_y.min = 0.0;
    config.left_y.max = 4.0;
    let nodes = SeriesConfig::scatter("nodes", "nx", "ny")
        .marker(crate::data_config::ScatterShape::CircleFilled, 12.0)
        .color(GREEN);
    let edges = SeriesConfig::new(
        "edges",
        "src",
        "dst",
        DataRenderType::Edges(crate::EdgeSeries::new("nodes", ORANGE, 4.0)),
    );
    let series = if edges_first {
        vec![edges, nodes]
    } else {
        vec![nodes, edges]
    };
    r.register_chart(config, series).unwrap()
}

/// Prepare and paint `id`'s registered frame: whether it drew every
/// series, and its pixels.
fn frame(r: &mut Renderer, id: ChartId, view: &mut ChartView) -> (bool, Vec<u8>) {
    let frame = r
        .prepare_registered(&mut [RegisteredChartDrawItem { chart_id: id, view }])
        .expect("a frame without the edges' nodes prepares");
    let pixels = super::paint_frame_pixels(r, &frame, 1);
    drop(frame);
    r.end_gpu_frame();
    (r.frame_complete(), pixels)
}

#[test]
fn edges_whose_nodes_are_not_in_the_pass_wait_for_them() {
    for edges_first in [false, true] {
        let (device, queue) = data_render::shared_device().expect("edge GPU required");
        let mut r = Renderer::try_new_with_sample_count(
            RendererDevice::new(device, queue).expect("figgy poll thread"),
            wgpu::TextureFormat::Rgba8Unorm,
            4096,
            1,
        )
        .unwrap();
        let id = chart(&mut r, edges_first);
        let config = r.chart_config(id).unwrap().clone();
        let mut view = r
            .create_chart_view(
                &Chart::new(config.clone()),
                config.chart_area.0,
                crate::ViewOptions::new(),
            )
            .unwrap();

        // The nodes wait for their pipelines: neither draws, and the frame
        // is not complete.
        r.pending_series_override = Some("nodes".into());
        let (complete, pixels) = frame(&mut r, id, &mut view);
        assert!(!complete, "{edges_first}: the nodes were left out");
        assert_eq!(count(&pixels, is_green), 0, "{edges_first}: no nodes");
        assert_eq!(count(&pixels, is_orange), 0, "{edges_first}: no edges");

        // The edges wait instead: the nodes draw alone.
        r.pending_series_override = Some("edges".into());
        let (complete, pixels) = frame(&mut r, id, &mut view);
        assert!(!complete, "{edges_first}: the edges were left out");
        assert!(
            count(&pixels, is_green) > 0,
            "{edges_first}: the nodes draw"
        );
        assert_eq!(count(&pixels, is_orange), 0, "{edges_first}: no edges");

        // Both ready: both draw.
        r.pending_series_override = None;
        let (complete, pixels) = frame(&mut r, id, &mut view);
        assert!(complete, "{edges_first}: every series drew");
        assert!(
            count(&pixels, is_green) > 0,
            "{edges_first}: the nodes draw"
        );
        assert!(
            count(&pixels, is_orange) > 0,
            "{edges_first}: the edges draw once their nodes do"
        );
    }
}

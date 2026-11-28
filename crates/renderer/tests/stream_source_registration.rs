#![cfg(not(target_arch = "wasm32"))]

#[path = "support/gpu.rs"]
mod test_gpu;

use renderer::default::default_config;
use renderer::{
    DataRenderType, DataScatterStyleConfig, FiggyError, LogicalColumn, Renderer, RendererDevice,
    SeriesConfig, StreamBounds, StreamColumn, StreamEncoding, StreamReplay, StreamStatistics,
};

fn renderer() -> Renderer {
    let (device, queue) = test_gpu::shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4096,
    )
    .expect("renderer creation")
}

#[test]
fn statistics_authority_starts_in_renderer_and_empty_sources_are_complete() {
    let mut renderer = renderer();
    let mut injected = source("injected", 4);
    injected.statistics = StreamStatistics::Known(Some(StreamBounds {
        min: 1.0,
        max: 4.0,
        min_positive: Some(1.0),
    }));
    assert!(matches!(
        renderer.register_streamed_columns(vec![injected]),
        Err(FiggyError::InvalidStreamSource { .. })
    ));
    renderer
        .register_streamed_columns(vec![source("empty", 0)])
        .unwrap();
    assert_eq!(
        renderer.logical_column("empty").unwrap().statistics(),
        StreamStatistics::Known(None)
    );
}

fn source(id: &str, len: u64) -> StreamColumn {
    StreamColumn {
        id: id.into(),
        len,
        encoding: StreamEncoding::ScalarF32,
        replay: StreamReplay::RandomAccess,
        revision: 1,
        statistics: StreamStatistics::Unknown,
    }
}

fn series(id: &str, x: &str, y: &str) -> SeriesConfig {
    SeriesConfig {
        series_id: id.into(),
        source_id: None,
        label: None,
        x_column: x.into(),
        y_column: y.into(),
        z_column: None,
        render_type: DataRenderType::Xy(renderer::data_config::XySeries {
            scatter: Some(
                DataScatterStyleConfig::new()
                    .with_point_color(renderer::Color::new(0.1, 0.2, 0.8, 1.0))
                    .with_point_shape(renderer::ScatterShape::CircleFilled)
                    .with_point_size(3.0)
                    .with_point_style_table(None)
                    .with_point_style_index_column(None)
                    .with_point_style_overrides(None)
                    .with_point_color_map(None)
                    .with_point_size_map(None),
            ),
            line: None,
            errors: None,
            stem: None,
        }),
    }
}

fn registered(renderer: &Renderer, id: &str) -> StreamColumn {
    match renderer.logical_column(id).expect("registered source") {
        LogicalColumn::Streamed(source) => source.clone(),
        LogicalColumn::Resident(_) => panic!("unexpected resident allocation"),
    }
}

#[test]
fn arbitrary_columns_register_without_allocating_payload_or_uploading() {
    let mut renderer = renderer();
    let before = renderer.gpu_memory_usage();
    let mut columns: Vec<_> = (0..17)
        .map(|i| source(&format!("column-{i}"), u32::MAX as u64))
        .collect();
    columns[3].encoding = StreamEncoding::HiLoF32;
    columns[3].replay = StreamReplay::Sequential;
    renderer.register_streamed_columns(columns.clone()).unwrap();
    assert_eq!(renderer.gpu_memory_usage(), before);
    for column in &columns {
        assert_eq!(registered(&renderer, &column.id), *column);
        assert!(renderer.pool().slot(&column.id).is_none());
    }
    let chart = renderer
        .register_chart(default_config(), vec![series("s", "column-0", "column-3")])
        .unwrap();
    assert_eq!(
        renderer
            .chart(chart)
            .unwrap()
            .series_draw_info("s")
            .unwrap()
            .drawn_count,
        u32::MAX as u64
    );
}

#[test]
fn batches_reject_invalid_late_members_without_partial_publication() {
    let mut renderer = renderer();
    renderer
        .register_streamed_columns(vec![source("x", 8), source("y", 8)])
        .unwrap();
    let chart = renderer
        .register_chart(default_config(), vec![series("s", "x", "y")])
        .unwrap();
    let stamp = renderer.chart(chart).unwrap().render_stamp();
    let memory = renderer.gpu_memory_usage();
    let mut invalid = source("overflow", u32::MAX as u64 + 1);
    for bad in [invalid.clone(), {
        invalid.len = 8;
        invalid.replay = StreamReplay::Unavailable;
        invalid
    }] {
        assert!(
            renderer
                .register_streamed_columns(vec![source("new", 8), bad])
                .is_err()
        );
        assert!(renderer.logical_column("new").is_none());
        assert!(renderer.logical_column("overflow").is_none());
    }
    assert!(
        renderer
            .register_streamed_columns(vec![source("duplicate", 8), source("duplicate", 9)])
            .is_err()
    );
    assert!(renderer.logical_column("duplicate").is_none());
    let mut newer_x = registered(&renderer, "x");
    newer_x.revision = 2;
    newer_x.len = 99;
    assert!(
        renderer
            .replace_streamed_columns(vec![newer_x, source("y", 100)])
            .is_err()
    );
    assert_eq!(registered(&renderer, "x"), source("x", 8));
    assert_eq!(registered(&renderer, "y"), source("y", 8));
    assert_eq!(renderer.chart(chart).unwrap().render_stamp(), stamp);
    assert_eq!(renderer.gpu_memory_usage(), memory);
}

#[test]
fn resident_and_streamed_ids_cannot_shadow_each_other() {
    let mut renderer = renderer();
    let values = vec![1.0f32, 2.0];
    renderer.add_column("resident", &values).unwrap();
    renderer
        .register_streamed_columns(vec![source("stream", 200)])
        .unwrap();
    let before = renderer.gpu_memory_usage();
    assert!(
        renderer
            .register_streamed_columns(vec![source("new", 4), source("resident", 4)])
            .is_err()
    );
    assert!(renderer.logical_column("new").is_none());
    assert!(matches!(
        renderer.add_column("stream", &values),
        Err(FiggyError::InvalidStreamSource { .. })
    ));
    assert!(matches!(
        renderer.logical_column("resident"),
        Some(LogicalColumn::Resident(_))
    ));
    assert_eq!(registered(&renderer, "stream"), source("stream", 200));
    assert_eq!(renderer.gpu_memory_usage(), before);
}

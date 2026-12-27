use super::*;

fn pump_with_selection(f: &mut Fixture, operation: StreamingOperation) {
    for _ in 0..10000 {
        match f
            .renderer
            .request_stream_operation_ranges(operation)
            .unwrap()
        {
            crate::AutoStreamingRangeRequest::Ready { ranges, .. } => {
                let values: Vec<_> = ranges
                    .iter()
                    .map(|range| {
                        let original = &f.columns.iter().find(|(id, _)| *id == range.id).unwrap().1;
                        column(
                            original[range.offset as usize..(range.offset + range.len) as usize]
                                .to_vec(),
                        )
                    })
                    .collect();
                let bindings: Vec<_> = ranges
                    .iter()
                    .zip(&values)
                    .map(|(range, values)| crate::StreamRangeSourceBinding {
                        id: &range.id,
                        revision: range.revision,
                        source_len: range.source_len,
                        offset: range.offset,
                        source: crate::StreamColumnSource::HiLo(values),
                    })
                    .collect();
                f.renderer
                    .submit_stream_operation_ranges(operation, &bindings)
                    .unwrap();
            }
            crate::AutoStreamingRangeRequest::Backpressure { .. } => {
                f.renderer.wait_idle().unwrap()
            }
            crate::AutoStreamingRangeRequest::Complete { .. } => return,
            crate::AutoStreamingRangeRequest::AllSubmitted { .. } => {
                f.renderer.wait_idle().unwrap()
            }
        }
    }
    panic!("field selection export did not terminate");
}

#[test]
fn heatmap_selection_matches_resident_with_bounded_axis_neighbours() {
    let _font = crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for (centers, interpolated, cy, same_axis) in [
        (false, false, false, false),
        (true, false, true, false),
        (false, true, true, false),
        (true, true, false, false),
        (false, false, false, true),
        (true, false, true, true),
        (false, true, true, true),
        (true, true, false, true),
    ] {
        let mut f = setup_columns(centers, interpolated, cy, 4, 8, 2);
        if same_axis {
            f.renderer.cancel_streaming_chart(f.id).unwrap();
            f.series[0].y_column = "x".into();
            f.renderer.set_chart_series(f.id, f.series.clone()).unwrap();
            f.renderer
                .request_auto_streaming_chart(
                    f.id,
                    &f.view,
                    crate::StreamingChartOptions {
                        size: (360, 240),
                        clear_color: Color::new(0.0, 0.0, 0.0, 0.0),
                        max_primitives_per_chunk: 8,
                    },
                )
                .unwrap();
        }
        finish_display(&mut f);
        // Completed data remains unchanged while a new selected-cell suffix is supplied.
        let original_job = f.renderer.active_stream_job(f.id);
        let mut config = f.chart.config().clone();
        config.picked_data = Some(
            crate::config::DataSelectionsConfig::new()
                .with_visible(true)
                .with_refs(
                    [0, 1, if interpolated { 1 } else { 2 }]
                        .into_iter()
                        .map(|index| PickedDataRef::MatrixCell {
                            source_id: Some("matrix".into()),
                            series_id: "heat".into(),
                            x_index: index,
                            y_index: 0,
                        })
                        .collect(),
                )
                .with_highlight_color(Color::new(0.9, 0.1, 0.6, 0.65))
                .with_outline_width_px(3.0),
        );
        // Selection uses two axis ranges, independently of the draw's one-column tickets.
        f.renderer.set_chart_config(f.id, config.clone()).unwrap();
        f.chart = Chart::new(config);
        let mut selected_ranges = 0;
        for _ in 0..30 {
            match f.renderer.request_stream_selection_ranges(f.id).unwrap() {
                crate::StreamingSelectionRequest::Ready { ticket, ranges, .. } => {
                    assert!(ranges.len() <= 2);
                    assert!(
                        ranges
                            .iter()
                            .all(|range| (range.id == "x" || range.id == "y") && range.len <= 3)
                    );
                    selected_ranges += 1;
                    let values: Vec<_> = ranges
                        .iter()
                        .map(|range| {
                            let original =
                                &f.columns.iter().find(|(id, _)| *id == range.id).unwrap().1;
                            column(
                                original
                                    [range.offset as usize..(range.offset + range.len) as usize]
                                    .to_vec(),
                            )
                        })
                        .collect();
                    let bindings: Vec<_> = ranges
                        .iter()
                        .zip(&values)
                        .map(|(range, values)| crate::StreamRangeSourceBinding {
                            id: &range.id,
                            revision: range.revision,
                            source_len: range.source_len,
                            offset: range.offset,
                            source: crate::StreamColumnSource::HiLo(values),
                        })
                        .collect();
                    f.renderer
                        .submit_stream_selection_ranges(ticket, &bindings)
                        .unwrap();
                }
                crate::StreamingSelectionRequest::Backpressure { .. } => {
                    f.renderer.wait_idle().unwrap()
                }
                crate::StreamingSelectionRequest::Complete { .. } => break,
                crate::StreamingSelectionRequest::Failed { .. } => panic!("selection failed"),
            }
        }
        assert_eq!(selected_ranges, 3);
        assert_eq!(f.renderer.active_stream_job(f.id), original_job);
        let (device, queue) = data_render::shared_device().unwrap();
        let mut resident = Renderer::try_new(
            RendererDevice::new(device, queue).expect("figgy poll thread"),
            wgpu::TextureFormat::Rgba8Unorm,
            4096,
        )
        .unwrap();
        for (id, data) in &f.columns {
            resident.add_hilo_column(*id, data).unwrap();
        }
        for scale in [1.0, 2.0] {
            let op = f
                .renderer
                .begin_stream_export(f.id, scale, Color::new(0.0, 0.0, 0.0, 0.0), 8)
                .unwrap();
            pump_with_selection(&mut f, op);
            let actual = crate::test_gpu::block_on(f.renderer.finish_stream_export(op)).unwrap();
            let expected = resident
                .export_rgba(
                    crate::ExportSource::chart(&f.chart, &f.series),
                    crate::ExportOptions::panel(scale),
                )
                .block_on()
                .unwrap();
            assert_eq!(
                actual.rgba, expected.rgba,
                "cell selection centers={centers} interpolated={interpolated} cy={cy} scale={scale}"
            );
        }
    }
}

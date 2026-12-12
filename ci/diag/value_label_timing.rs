
// ---- TEMPORARY WARP diagnostic (diag/warp-value-label, not for merge) ----

fn diag_ms(t: std::time::Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

/// The egui path without egui: prepare, paint into a pass of our own,
/// submit, wait without a timeout; twice. Then two data picks.
fn diag_run(name: &str, chart: Chart, series: Vec<SeriesConfig>, at: (f32, f32)) {
    eprintln!("DIAG ===== {name} =====");
    let t = std::time::Instant::now();
    let mut r = renderer();
    eprintln!("DIAG {name}: renderer, columns and picking enabled: {:.0} ms", diag_ms(t));
    let panel = chart.config().chart_area.0;
    let (w, h) = (panel.x + panel.width, panel.y + panel.height);
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    let mut view = r
        .create_chart_view(&chart, panel, renderer::ViewOptions::new())
        .unwrap();
    let (device, queue) = shared_device();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("diag target"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: r.surface_format(),
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    for frame in 1..=2 {
        eprintln!("DIAG {name} frame {frame}: prepare begins");
        let t = std::time::Instant::now();
        let prepared = r
            .prepare_registered(&mut [renderer::RegisteredChartDrawItem {
                chart_id: id,
                view: &mut view,
            }])
            .unwrap();
        let prepare = diag_ms(t);
        let t = std::time::Instant::now();
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let drain = diag_ms(t);
        let t = std::time::Instant::now();
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("diag paint"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            r.paint_prepared(&mut pass, (w, h), &prepared).unwrap();
        }
        let record = diag_ms(t);
        let t = std::time::Instant::now();
        queue.submit([encoder.finish()]);
        let submit = diag_ms(t);
        r.end_gpu_frame();
        let t = std::time::Instant::now();
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let wait = diag_ms(t);
        eprintln!(
            "DIAG TABLE | {name} | frame {frame} | prepare (CPU, incl. pipeline creation) {prepare:.0} ms | wait for figgy's own submits {drain:.0} ms | record paint {record:.0} ms | submit {submit:.0} ms | wait for the paint submission {wait:.0} ms |"
        );
    }
    for k in 1..=2 {
        let request = GpuPickRequest::new([at.0, at.1], panel, 1.0, 6.0);
        let t = std::time::Instant::now();
        let ticket = r.chart_mut(id).unwrap().pick_data(request).unwrap();
        let issue = diag_ms(t);
        let t = std::time::Instant::now();
        let hit = test_gpu::block_on(ticket.resolve()).unwrap();
        let resolve = diag_ms(t);
        eprintln!(
            "DIAG TABLE | {name} | pick {k} | issue (CPU, incl. pipeline creation) {issue:.0} ms | resolve (GPU wait) {resolve:.0} ms | hit {hit:?} |"
        );
    }
}

#[test]
fn diag_radar_with_value_labels() {
    let chart = radar_chart();
    let at = vertex(&chart, 1.0, 0.0, RADAR[0]);
    diag_run("radar with value labels", chart, vec![radar(RadarLabels::Values)], at);
}

#[test]
fn diag_radar_without_value_labels() {
    let chart = radar_chart();
    let at = vertex(&chart, 1.0, 0.0, RADAR[0]);
    let plain = SeriesConfig::new(
        "radar",
        "cat",
        "radar",
        DataRenderType::Radar(
            RadarPolygonSeries::new(RED).with_style(
                RadarSeriesStyle::new()
                    .with_line_width_px(Some(2.0))
                    .with_marker(Some(RadarMarker::None)),
            ),
        ),
    );
    diag_run("radar without value labels", chart, vec![plain], at);
}

#[test]
fn diag_bars_with_value_labels() {
    let direction = CategoryBarDirection::Vertical;
    let chart = bar_chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
    let panel = chart.config().chart_area.0;
    let at = (
        (panel.x + panel.width / 2) as f32,
        (panel.y + panel.height / 2) as f32,
    );
    let series = vec![
        bars("one", RED, direction, CategoryBarLabels::Outside, &["10", "20", "5"]),
        bars("two", BLUE, direction, CategoryBarLabels::Outside, &["20", "10", "15"]),
    ];
    diag_run("bars with value labels", chart, series, at);
}

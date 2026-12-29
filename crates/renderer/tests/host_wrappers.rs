//! The host-facing wrappers' frame loop and device loss (#469), built from
//! the reproduction file of the bug sweep (`sweep_window.rs`).
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;

use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, ChartDrawItem, ChartId, Config, FiggyError, GpuPickError, GpuPickRequest,
    RegisteredChartDrawItem, Renderer, RendererDevice, Series,
};

fn bare(width: u32, height: u32) -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width,
        height,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 100.0);
    chart.config().clone()
}

fn renderer_on(gpu: RendererDevice) -> Renderer {
    let mut r = Renderer::try_new(gpu, wgpu::TextureFormat::Rgba8Unorm, 4 * 1024 * 1024).unwrap();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    r
}

const STORED: Rect = Rect {
    x: 0,
    y: 0,
    width: 400,
    height: 300,
};

/// The request of a pick at the chart's centre, drawn as stored.
fn centre_request() -> GpuPickRequest {
    GpuPickRequest::new([200.0, 150.0], STORED, 1.0, 4.0)
}

fn registered(r: &mut Renderer) -> ChartId {
    harness::upload(r, "x", vec![5.0]);
    harness::upload(r, "y", vec![50.0]);
    let id = r
        .register_chart(
            bare(400, 300),
            vec![harness::markers("m", "x", "y", harness::RED)],
        )
        .unwrap();
    let chart = Chart::new(bare(400, 300));
    let mut view = r
        .create_chart_view(&chart, STORED, renderer::ViewOptions::new())
        .unwrap();
    r.prepare_registered(&mut [RegisteredChartDrawItem {
        chart_id: id,
        view: &mut view,
    }])
    .unwrap();
    id
}

/// The reproduction of #469 item 9: after the device is lost, every pick
/// call reports `GpuPickError::DeviceLost`, typed as the renderer's other
/// calls report `FiggyError::DeviceLost`, instead of a `Gpu(String)`. The
/// typed data pick's submit, whose error is a `FiggyError`, reports
/// `FiggyError::DeviceLost` itself.
///
/// The tickets taken before the loss race the device's poll thread: a
/// readback that completed before `destroy` returns its result (the device
/// was not lost before or during that pick), and one still pending reports
/// `DeviceLost` once the loss reaches the renderer (`try_resolve` may say
/// `Pending` until then). No other error is allowed. The calls made after
/// the loss report it deterministically.
#[test]
fn a_pick_on_a_lost_device_reports_device_lost() {
    let mut r = renderer_on(harness::fresh_gpu());
    let id = registered(&mut r);
    let pending = r.chart_mut(id).unwrap().pick(centre_request()).unwrap();
    let pending_resolve = r.chart_mut(id).unwrap().pick(centre_request()).unwrap();
    let pending_data = r
        .chart_mut(id)
        .unwrap()
        .pick_data(centre_request())
        .unwrap();
    r.device().destroy();
    let _ = r.device().poll(wgpu::PollType::Poll);

    let lost = |error: &GpuPickError| matches!(error, GpuPickError::DeviceLost { .. });
    // Done before the loss, or lost: never another error.
    let done_or_lost = |result: &Result<(), GpuPickError>| {
        result.as_ref().is_ok() || result.as_ref().is_err_and(lost)
    };
    // The loss can reach the renderer after `destroy` returns (Metal
    // reports it asynchronously), so `try_resolve` may still say
    // `Pending`; that ticket's final answer must then be done or lost.
    let tried = match pending.try_resolve() {
        Ok(renderer::TryResolve::Ready(_)) => Ok(()),
        Ok(renderer::TryResolve::Pending(ticket)) => ticket.resolve_blocking().map(|_| ()),
        Err(error) => Err(error),
    };
    assert!(done_or_lost(&tried), "try_resolve: {tried:?}");
    let resolved = pending_resolve.resolve_blocking().map(|_| ());
    assert!(done_or_lost(&resolved), "resolve_blocking: {resolved:?}");
    // A renderer call reports the loss as every other call does.
    let picked = r
        .chart_mut(id)
        .and_then(|mut chart| chart.pick(centre_request()));
    assert!(
        matches!(picked, Err(FiggyError::DeviceLost { .. })),
        "pick_chart: {:?}",
        picked.err()
    );
    let data = r
        .chart_mut(id)
        .and_then(|mut chart| chart.pick_data(centre_request()));
    assert!(
        matches!(data, Err(FiggyError::DeviceLost { .. })),
        "pick_chart_data: {:?}",
        data.err()
    );
    let data_resolved = pending_data.resolve_blocking().map(|_| ());
    assert!(
        done_or_lost(&data_resolved),
        "data pick resolve_blocking: {data_resolved:?}"
    );
    // A renderer call reports the same loss, and a pick error converted
    // into a `FiggyError` keeps it typed.
    assert!(matches!(r.wait_idle(), Err(FiggyError::DeviceLost { .. })));
    let error: FiggyError = GpuPickError::DeviceLost {
        reason: "gone".into(),
    }
    .into();
    assert!(matches!(error, FiggyError::DeviceLost { reason } if reason == "gone"));
}

/// The reproduction of #469 item 6, as the egui examples now run it: each
/// frame prepares with a moved area (a drag or a window resize), which
/// retires the previous raster, and the first prepare of the next frame
/// calls `end_gpu_frame` for the frame already submitted. Retired bytes
/// stay within a few frames' rasters, all are released once the GPU is
/// idle, and a column that fits the budget is still taken; before the fix
/// the examples never called it and the retired bytes grew by about
/// 1.5 MB a frame until the budget refused the column.
///
/// Retired bytes are released when the GPU completes the frame that used
/// them, so the loop is paced as a presenting host is: each frame's work
/// completes before the next frame starts (`wait_idle` stands in for the
/// swap chain's present). Unpaced, a CPU adapter such as WARP falls
/// further behind every frame and the level measures its lag, not the
/// release.
#[test]
fn an_egui_style_loop_with_end_gpu_frame_keeps_retired_bytes_bounded() {
    let mut r = renderer_on(harness::gpu());
    harness::upload(&mut r, "ex", vec![1.0, 2.0, 3.0]);
    harness::upload(&mut r, "ey", vec![1.0, 2.0, 3.0]);
    let series_cfg = harness::markers("m", "ex", "ey", harness::RED);
    let style = r
        .create_style_for_series(&series_cfg, renderer::StyleOptions::new())
        .unwrap();
    let mut chart = Chart::new(bare(400, 300));
    let mut view = r
        .create_chart_view(
            &chart,
            chart.config().chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    let series = [Series {
        config: &series_cfg,
        style: &style,
    }];
    let live = r.gpu_memory_usage().total_bytes();
    assert_eq!(r.set_memory_budget(Some(live + 32 * 1024 * 1024)), None);
    // The peak, and the most one frame added.
    let (mut peak, mut frame_bytes, mut last) = (0, 0, 0);
    for frame in 0..200u32 {
        // The first prepare of a frame ends the previous, submitted one.
        r.end_gpu_frame();
        chart.set_area(0, 0, 400 + (frame % 7) * 10, 300);
        r.prepare(&mut [ChartDrawItem {
            view: &mut view,
            chart: &chart,
            series: &series,
        }])
        .unwrap_or_else(|e| panic!("frame {frame}: {e}"));
        // The frame is presented before the next one starts.
        r.wait_idle().unwrap();
        r.service_gpu_completions().unwrap();
        let retired = r.gpu_memory_usage().retired_bytes();
        frame_bytes = frame_bytes.max(retired.saturating_sub(last));
        last = retired;
        peak = peak.max(retired);
    }
    r.end_gpu_frame();
    r.wait_idle().unwrap();
    r.service_gpu_completions().unwrap();
    // Without end_gpu_frame every frame's raster stays retired: about
    // 200 frames' bytes (over 300 MB on lavapipe).
    assert!(
        peak <= 3 * frame_bytes,
        "retired bytes reached {peak} with end_gpu_frame once a frame \
         ({frame_bytes} at most per frame)"
    );
    assert_eq!(r.gpu_memory_usage().retired_bytes(), 0);
    let big: Vec<f64> = (0..1_000_000).map(f64::from).collect();
    r.add_column("big", &big)
        .expect("a column that fits the budget is taken");
}

/// #512: a renderer built on a device that is already lost is refused with
/// `DeviceLost` before any GPU call, by the blocking and the async
/// constructor alike, instead of panicking inside wgpu's
/// `create_buffer_init`.
#[test]
fn a_renderer_on_a_lost_device_is_refused_with_device_lost() {
    use test_gpu::BlockOn as _;
    let gpu = harness::fresh_gpu();
    gpu.device().destroy();
    // The loss is recorded when wgpu runs the device-lost callback, on the
    // next poll.
    let _ = gpu.device().poll(wgpu::PollType::Poll);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Renderer::try_new(gpu.clone(), format, 64 * 1024).map(|_| ())
    }));
    assert!(
        matches!(built, Ok(Err(FiggyError::DeviceLost { .. }))),
        "try_new on a lost device: {:?}",
        built.as_ref().map(|r| r.as_ref().err())
    );
    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Renderer::try_new_async(gpu.clone(), format, 64 * 1024)
            .block_on()
            .map(|_| ())
    }));
    assert!(
        matches!(built, Ok(Err(FiggyError::DeviceLost { .. }))),
        "try_new_async on a lost device: {:?}",
        built.as_ref().map(|r| r.as_ref().err())
    );
}

/// A renderer with one marker series and a chart view, for the frame
/// boundary tests (#494).
struct FrameFixture {
    r: Renderer,
    series_cfg: renderer::SeriesConfig,
    style: renderer::ChartStyle,
    chart: Chart,
    view: renderer::ChartView,
}

impl FrameFixture {
    fn new() -> Self {
        Self::on(harness::gpu())
    }

    /// The fixture on `gpu`, so two fixtures can share one device bundle.
    fn on(gpu: RendererDevice) -> Self {
        let mut r = renderer_on(gpu);
        harness::upload(&mut r, "ex", vec![1.0, 2.0, 3.0]);
        harness::upload(&mut r, "ey", vec![1.0, 2.0, 3.0]);
        let series_cfg = harness::markers("m", "ex", "ey", harness::RED);
        let style = r
            .create_style_for_series(&series_cfg, renderer::StyleOptions::new())
            .unwrap();
        let chart = Chart::new(bare(400, 300));
        let view = r
            .create_chart_view(
                &chart,
                chart.config().chart_area.0,
                renderer::ViewOptions::new(),
            )
            .unwrap();
        Self {
            r,
            series_cfg,
            style,
            chart,
            view,
        }
    }

    /// Prepare at width `400 + step * 10`: a moved area redraws the raster
    /// and retires the previous one.
    fn prepare_at(r: &mut Renderer, fixture: &mut FrameParts<'_>, step: u32) -> PreparedFrame {
        fixture.chart.set_area(0, 0, 400 + step * 10, 300);
        let series = [Series {
            config: fixture.series_cfg,
            style: fixture.style,
        }];
        r.prepare(&mut [ChartDrawItem {
            view: fixture.view,
            chart: fixture.chart,
            series: &series,
        }])
        .unwrap()
    }

    fn split(&mut self) -> (&mut Renderer, FrameParts<'_>) {
        (
            &mut self.r,
            FrameParts {
                series_cfg: &self.series_cfg,
                style: &self.style,
                chart: &mut self.chart,
                view: &mut self.view,
            },
        )
    }
}

struct FrameParts<'a> {
    series_cfg: &'a renderer::SeriesConfig,
    style: &'a renderer::ChartStyle,
    chart: &'a mut Chart,
    view: &'a mut renderer::ChartView,
}

use renderer::PreparedFrame;

/// Wait for the GPU and run the completion callbacks, as a presenting host
/// does between frames; the retired bytes left.
///
/// The device is shared with the tests running in parallel and with the
/// renderer's poll thread, so a completion callback may run on a thread
/// that polled just before this one, shortly after this poll returns. The
/// reading is taken once two in a row agree, a millisecond apart.
fn settled_retired(r: &Renderer) -> u64 {
    let mut last = None;
    for _ in 0..1000 {
        r.wait_idle().unwrap();
        r.service_gpu_completions().unwrap();
        let retired = r.gpu_memory_usage().retired_bytes();
        if last == Some(retired) {
            return retired;
        }
        last = Some(retired);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    last.unwrap_or(0)
}

/// #494: the loop of `an_egui_style_loop_with_end_gpu_frame_…`, paced the
/// same way, without any `end_gpu_frame` call or frame guard. Each
/// `prepare` outside a frame retires the batch earlier frames left, so
/// once the GPU is idle the ledger holds only the raster the latest
/// prepare retired: about one frame's rasters, where before every frame's
/// raster stayed (over 300 MB on lavapipe).
///
/// Before the host submits, the ledger also counts the batch the prepare
/// handed to the queue's completion: at most the previous frame's raster
/// beside this frame's, until the GPU finishes the previous frame.
///
/// A 1-sample host draws its chart into an offscreen texture (#986). With
/// no boundary the renderer cannot tell whether the host has submitted the
/// pass that blits the last one, so each prepare takes a new texture and
/// the last one retires with the batch: each batch counted may hold one
/// offscreen texture beside its raster.
#[test]
fn a_loop_without_end_gpu_frame_keeps_retired_bytes_within_one_frame() {
    let mut fixture = FrameFixture::new();
    let (r, mut parts) = fixture.split();
    let live = r.gpu_memory_usage().total_bytes();
    assert_eq!(r.set_memory_budget(Some(live + 32 * 1024 * 1024)), None);
    // The largest single raster retired, the peak after the GPU is idle,
    // and the peak counted right after a prepare (before submit).
    let (mut raster, mut settled_peak, mut before_submit) = (0, 0, 0);
    // The largest offscreen texture a frame drew its chart into (#986).
    let mut offscreen = 0;
    let mut last = 0;
    for frame in 0..200u32 {
        let prepared = FrameFixture::prepare_at(r, &mut parts, frame % 7);
        before_submit = before_submit.max(r.gpu_memory_usage().retired_bytes());
        if prepared.drawn_offscreen() {
            offscreen = offscreen.max(u64::from(400 + (frame % 7) * 10) * 300 * 4);
        }
        drop(prepared);
        let retired = settled_retired(r);
        raster = raster.max(
            retired
                .saturating_sub(last)
                .max(if frame == 0 { retired } else { 0 }),
        );
        last = retired;
        settled_peak = settled_peak.max(retired);
    }
    assert!(raster > 0, "a moved area retires its raster");
    assert!(
        settled_peak <= 2 * raster,
        "retired bytes reached {settled_peak} without end_gpu_frame \
         ({raster} per raster at most)"
    );
    assert!(
        before_submit <= 3 * (raster + offscreen),
        "before submit the ledger counted {before_submit} retired bytes \
         ({raster} per raster and {offscreen} per offscreen texture at most)"
    );
    // A later boundary releases the rest.
    r.end_gpu_frame();
    assert_eq!(settled_retired(r), 0);
    let big: Vec<f64> = (0..1_000_000).map(f64::from).collect();
    r.add_column("big", &big)
        .expect("a column that fits the budget is taken");
}

/// #494: inside a frame, `prepare` retires nothing, so what a moved area
/// retired stays counted even once the GPU is idle; dropping the guard ends
/// the frame and the bytes are released.
#[test]
fn dropping_the_frame_guard_ends_the_frame() {
    let mut fixture = FrameFixture::new();
    let (r, mut parts) = fixture.split();
    let mut frame = r.begin_frame();
    for step in 1..4 {
        drop(FrameFixture::prepare_at(&mut frame, &mut parts, step));
    }
    assert!(
        settled_retired(&frame) > 0,
        "a frame holds what its prepares retired until it ends"
    );
    drop(frame);
    assert_eq!(settled_retired(r), 0);
    // `end_gpu_frame` is idempotent: a second boundary with nothing
    // retired since changes nothing.
    r.end_gpu_frame();
    r.end_gpu_frame();
    assert_eq!(settled_retired(r), 0);
}

/// #494: the renderer's own boundaries (an export here, also the pool
/// relayout and the streaming steps) leave a frame the host opened open:
/// the panel prepared before the export stays submittable, its retired
/// resources wait for the guard, and the count of held prepares goes on.
#[test]
fn an_export_inside_a_frame_leaves_the_frame_open() {
    let mut fixture = FrameFixture::new();
    let (r, mut parts) = fixture.split();
    let mut frame = r.begin_frame();
    drop(FrameFixture::prepare_at(&mut frame, &mut parts, 1));
    let first = FrameFixture::prepare_at(&mut frame, &mut parts, 2);
    assert_eq!(frame.frame_held_prepares(), 1);
    let series = [parts.series_cfg.clone()];
    let held = Chart::new(parts.chart.config().clone());
    frame
        .export_png_blocking(
            renderer::ExportSource::Chart {
                chart: &held,
                series: &series,
            },
            renderer::ExportOptions::document(1.0),
        )
        .unwrap();
    assert!(
        settled_retired(&frame) > 0,
        "the export retired nothing while the frame is open"
    );
    // The panel prepared before the export still records and submits.
    paint_and_submit(&frame, &first);
    drop(FrameFixture::prepare_at(&mut frame, &mut parts, 3));
    assert_eq!(frame.frame_held_prepares(), 2, "the frame is still open");
    drop(first);
    drop(frame);
    assert_eq!(settled_retired(r), 0);
    // Any validation error of that submit is reported here.
    drop(FrameFixture::prepare_at(r, &mut parts, 4));
}

/// #494: a guard opened through an open frame's guard ends nothing; the
/// outer guard ends the frame.
#[test]
fn a_nested_frame_guard_leaves_the_outer_frame_open() {
    let mut fixture = FrameFixture::new();
    let (r, mut parts) = fixture.split();
    let mut outer = r.begin_frame();
    {
        let mut inner = outer.begin_frame();
        drop(FrameFixture::prepare_at(&mut inner, &mut parts, 1));
    }
    drop(FrameFixture::prepare_at(&mut outer, &mut parts, 2));
    assert!(settled_retired(&outer) > 0, "the outer frame is still open");
    drop(outer);
    assert_eq!(settled_retired(r), 0);
}

/// #512: the frame state belongs to the device bundle. While one renderer
/// holds a frame open, another renderer on the same bundle retires nothing,
/// neither through its prepare nor through its export's boundary: the
/// first renderer's panel, prepared before, still submits without a
/// validation error, and the batch waits for the first renderer's guard.
#[test]
fn a_frame_on_one_renderer_holds_retirement_for_the_bundle() {
    let gpu = harness::gpu();
    let mut first = FrameFixture::on(gpu.clone());
    let mut second = FrameFixture::on(gpu);
    let (a, mut a_parts) = first.split();
    let (b, mut b_parts) = second.split();
    let mut frame = a.begin_frame();
    drop(FrameFixture::prepare_at(&mut frame, &mut a_parts, 1));
    let panel = FrameFixture::prepare_at(&mut frame, &mut a_parts, 2);
    let held = settled_retired(&frame);
    assert!(held > 0, "the first frame holds its retired raster");

    // The second renderer has no frame of its own: its prepare and its
    // export run their boundaries, and retire nothing of the first's frame.
    drop(FrameFixture::prepare_at(b, &mut b_parts, 1));
    drop(FrameFixture::prepare_at(b, &mut b_parts, 2));
    assert_eq!(
        b.frame_held_prepares(),
        2,
        "the second renderer's prepares were held by the first's frame"
    );
    let series = [b_parts.series_cfg.clone()];
    let chart = Chart::new(b_parts.chart.config().clone());
    b.export_png_blocking(
        renderer::ExportSource::Chart {
            chart: &chart,
            series: &series,
        },
        renderer::ExportOptions::document(1.0),
    )
    .unwrap();
    // b's own boundary closes no frame of b's and retires nothing either.
    b.end_gpu_frame();
    assert_eq!(b.frame_held_prepares(), 0);
    assert!(
        settled_retired(b) > held,
        "another renderer's boundary retired the first renderer's frame"
    );

    // The panel prepared before still records and submits.
    paint_and_submit(&frame, &panel);
    drop(panel);
    drop(frame);
    assert_eq!(settled_retired(a), 0, "the guard's end retires the bundle");
    // With no frame open on the bundle, b's prepare retires again.
    drop(FrameFixture::prepare_at(b, &mut b_parts, 3));
    assert_eq!(b.frame_held_prepares(), 0);
    // Any validation error of that submit is reported here.
    drop(FrameFixture::prepare_at(a, &mut a_parts, 3));
}

/// #512: a radial chart's prepare, cache clear, export and frame boundary
/// take the bundle's one retirement path, so a frame open on another
/// `Renderer` of the same bundle holds them as well.
#[test]
fn a_radial_chart_waits_for_a_frame_open_on_the_bundle() {
    let gpu = harness::gpu();
    let mut fixture = FrameFixture::on(gpu.clone());
    let (r, mut parts) = fixture.split();
    let mut radial = harness::RadialHost::new(gpu);
    let mut frame = r.begin_frame();
    drop(FrameFixture::prepare_at(&mut frame, &mut parts, 1));
    let panel = FrameFixture::prepare_at(&mut frame, &mut parts, 2);
    let held = settled_retired(&frame);
    assert!(held > 0, "the frame holds its retired raster");

    let pie = renderer::RadialChart::new()
        .with_labels(renderer::RadialLabels::None)
        .with_slices(vec![
            renderer::RadialSlice::new("A", 1.0, renderer::Color::new(1.0, 0.0, 0.0, 1.0)),
            renderer::RadialSlice::new("B", 2.0, renderer::Color::new(0.0, 0.0, 1.0, 1.0)),
        ]);
    drop(radial.radial_with(&pie).prepare((200, 200), 1.0).unwrap());
    radial.radial().clear_cache().unwrap();
    radial.end_gpu_frame();
    let usage = radial
        .radial_with(&pie)
        .export_png_blocking((200, 200), renderer::ExportOptions::document(1.0));
    usage.unwrap();
    assert!(
        settled_retired(&frame) > held,
        "the radial chart's renderer retired inside the open frame"
    );

    paint_and_submit(&frame, &panel);
    drop(panel);
    drop(frame);
    assert_eq!(
        settled_retired(r),
        0,
        "the guard's end retires the radial batch too"
    );
    drop(FrameFixture::prepare_at(r, &mut parts, 3));
}

/// Record `prepared` into a pass on a fresh target and submit it. A
/// validation error reaches the renderer's uncaptured-error handler, which
/// the next renderer call reports.
fn paint_and_submit(r: &Renderer, prepared: &PreparedFrame) {
    let device = r.device();
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("frame guard test target"),
        size: wgpu::Extent3d {
            width: 600,
            height: 300,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        r.paint_prepared(&mut pass, (600, 300), prepared).unwrap();
    }
    r.queue().submit(std::iter::once(encoder.finish()));
}

/// #494: a guard dropped without a submit is harmless. Its prepares'
/// commands were never recorded, so destroying what the frame retired
/// breaks nothing: the next frame records and submits without a
/// validation error, and every retired byte is released.
#[test]
fn a_frame_guard_dropped_without_a_submit_is_harmless() {
    let mut fixture = FrameFixture::new();
    let (r, mut parts) = fixture.split();
    {
        let mut frame = r.begin_frame();
        drop(FrameFixture::prepare_at(&mut frame, &mut parts, 1));
        // Dropped here: nothing was recorded or submitted.
    }
    assert_eq!(settled_retired(r), 0);
    {
        let mut frame = r.begin_frame();
        let prepared = FrameFixture::prepare_at(&mut frame, &mut parts, 2);
        paint_and_submit(&frame, &prepared);
        // A second panel's prepare inside the frame, after the first one's
        // commands were recorded and submitted.
        let second = FrameFixture::prepare_at(&mut frame, &mut parts, 3);
        paint_and_submit(&frame, &second);
    }
    assert_eq!(settled_retired(r), 0);
    // Any validation error of those submits is reported here.
    drop(FrameFixture::prepare_at(r, &mut parts, 4));
}

/// #494: `frame_held_prepares` counts the prepares inside an open frame
/// that found retired resources waiting, so a guard kept open across frames
/// shows as a growing count; every boundary resets it, and nothing is
/// refused at any count.
#[test]
fn frame_held_prepares_reports_a_frame_held_open() {
    let mut fixture = FrameFixture::new();
    let (r, mut parts) = fixture.split();
    // Outside a frame the count stays 0, retired resources or not.
    drop(FrameFixture::prepare_at(r, &mut parts, 1));
    drop(FrameFixture::prepare_at(r, &mut parts, 2));
    assert_eq!(r.frame_held_prepares(), 0);
    let mut frame = r.begin_frame();
    // The first prepare finds nothing waiting (opening the frame retired
    // it) and retires the previous raster.
    drop(FrameFixture::prepare_at(&mut frame, &mut parts, 3));
    assert_eq!(frame.frame_held_prepares(), 0);
    // A guard kept open across "frames": each later redraw finds the
    // earlier rasters still waiting, and is still drawn.
    for step in 0..300u32 {
        drop(FrameFixture::prepare_at(
            &mut frame,
            &mut parts,
            4 + step % 7,
        ));
    }
    assert_eq!(frame.frame_held_prepares(), 300);
    assert!(settled_retired(&frame) > 0, "the open frame holds them");
    drop(frame);
    assert_eq!(r.frame_held_prepares(), 0);
    assert_eq!(settled_retired(r), 0);
    // `end_gpu_frame` resets it too.
    let mut frame = r.begin_frame();
    drop(FrameFixture::prepare_at(&mut frame, &mut parts, 1));
    drop(FrameFixture::prepare_at(&mut frame, &mut parts, 2));
    assert_eq!(frame.frame_held_prepares(), 1);
    frame.end_gpu_frame();
    assert_eq!(frame.frame_held_prepares(), 0);
}

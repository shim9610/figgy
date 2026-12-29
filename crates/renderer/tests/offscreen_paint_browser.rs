//! #987: Safari 27 refuses a render pass whose viewport reaches past its
//! attachment (the WebGPU specification allows it, and Chromium draws it),
//! so the renderer asks the browser once, and where it refuses, draws each
//! prepared chart offscreen and blits the part on the target. In Chromium
//! the probe must answer "drawn", so charts keep the direct paint. In any
//! browser, every paint the renderer chooses for a chart reaching past the
//! target, and in Chromium the direct one and the forced offscreen one
//! both, must encode without a validation error. Their pixels are compared
//! natively (`an_offscreen_chart_is_cut_where_the_target_cuts_it`). The
//! same binary runs in Safari through safaridriver.
#![cfg(target_arch = "wasm32")]
use renderer::layout::{ChartArea, Rect};
use renderer::{PaintTarget, Renderer, RendererDevice, ViewOptions};
use wasm_bindgen_test::*;
wasm_bindgen_test_configure!(run_in_browser);

const SIZE: (u32, u32) = (320, 240);

/// Resolve after `ms` milliseconds, so the probe's async answer can land.
async fn sleep(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms)
            .unwrap();
    });
    wasm_bindgen_futures::JsFuture::from(promise).await.unwrap();
}

/// Paint `frame` into a fresh target of [`SIZE`], moved by `offset`, and
/// return the validation error the encoding raised, if any.
async fn paint_error(
    r: &Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    frame: &renderer::PreparedFrame,
    offset: [i32; 2],
) -> Option<String> {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen paint browser target"),
        size: wgpu::Extent3d {
            width: SIZE.0,
            height: SIZE.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        r.paint_prepared_to(&mut pass, PaintTarget::new(SIZE).with_offset(offset), frame)
            .unwrap();
    }
    queue.submit([encoder.finish()]);
    scope.pop().await.map(|error| error.to_string())
}

#[wasm_bindgen_test(async)]
async fn a_chart_past_the_target_paints_without_a_validation_error() {
    let instance = renderer::gpu::create_instance();
    let adapter = renderer::gpu::request_adapter(&instance).await.unwrap();
    let (device, queue) = renderer::gpu::request_device(&adapter).await.unwrap();
    let mut r = Renderer::try_new(
        RendererDevice::new(device.clone(), queue.clone()).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        1 << 20,
    )
    .unwrap();
    let mut answer = None;
    for _ in 0..100 {
        answer = Renderer::browser_outer_viewport_answer();
        if answer.is_some() {
            break;
        }
        sleep(10).await;
    }
    let agent = js_sys::Reflect::get(&js_sys::global(), &"navigator".into())
        .and_then(|navigator| js_sys::Reflect::get(&navigator, &"userAgent".into()))
        .ok()
        .and_then(|agent| agent.as_string())
        .unwrap_or_default();
    let refused = answer.expect("the browser answered the viewport probe");
    if agent.contains("Chrome") {
        assert!(!refused, "Chromium refused a viewport past the attachment");
    }

    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: SIZE.0,
        height: SIZE.1,
    });
    let id = r.register_chart(config.clone(), Vec::new()).unwrap();
    let mut view = r
        .create_chart_view(
            &renderer::Chart::new(config),
            config_rect(),
            ViewOptions::new(),
        )
        .unwrap();
    for forced in [false, true] {
        r.force_offscreen_paint(forced);
        let frame = r
            .prepare_registered(&mut [renderer::RegisteredChartDrawItem {
                chart_id: id,
                view: &mut view,
            }])
            .unwrap();
        // A refusing browser draws offscreen unforced.
        let offscreen = forced || refused;
        assert_eq!(frame.drawn_offscreen(), offscreen);
        for offset in [[0, 0], [-40, -26], [60, 30]] {
            assert_eq!(
                paint_error(&r, &device, &queue, &frame, offset).await,
                None,
                "offscreen {offscreen}, offset {offset:?}"
            );
        }
    }
}

fn config_rect() -> Rect {
    Rect {
        x: 0,
        y: 0,
        width: SIZE.0,
        height: SIZE.1,
    }
}

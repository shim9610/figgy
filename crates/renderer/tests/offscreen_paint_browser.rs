//! #987: Safari 27 refuses a render pass whose viewport reaches past its
//! attachment (the WebGPU specification allows it, and Chromium draws it),
//! so the renderer asks the browser once, and where it refuses, draws each
//! prepared chart offscreen and blits the part on the target. In Chromium
//! the probe must answer "drawn", so charts keep the direct paint. In any
//! browser, every paint the renderer chooses for a chart reaching past the
//! target, and in Chromium the direct one and the forced offscreen one
//! both, must encode without a validation error. Their pixels are compared
//! natively (`an_offscreen_chart_is_cut_where_the_target_cuts_it`, and
//! `an_offscreen_radial_frame_is_cut_where_the_target_cuts_it` and
//! `an_offscreen_map_frame_is_cut_where_the_target_cuts_it_and_picks_alike`
//! for the frames that draw themselves). The radial and map frames, their
//! annotation layers and the map pick (which places the frame past a
//! one-pixel target) take the same choice. The same binary runs in Safari,
//! served by the test runner's interactive mode.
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

/// Record `draw` into a fresh target of [`SIZE`] and return the validation
/// error the encoding raised, if any.
async fn paint_error(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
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
        draw(&mut pass);
    }
    queue.submit([encoder.finish()]);
    scope.pop().await.map(|error| error.to_string())
}

/// The placements every check paints at: on the target, past its left and
/// top edges, and past its right and bottom edges.
const OFFSETS: [[i32; 2]; 3] = [[0, 0], [-40, -26], [60, 30]];

/// The chart's area of [`SIZE`] at the target's corner.
fn area() -> Rect {
    Rect {
        x: 0,
        y: 0,
        width: SIZE.0,
        height: SIZE.1,
    }
}

/// One map tile filled over its middle, in layer 0, as feature 5.
struct Tile(Vec<u8>);

impl renderer::MapSource for Tile {
    fn max_level(&self) -> u8 {
        0
    }
    fn tile(&self, id: renderer::TileId) -> renderer::TileReply<'_> {
        if id == (renderer::TileId { z: 0, x: 0, y: 0 }) {
            renderer::TileReply::Ready(&self.0)
        } else {
            renderer::TileReply::Empty
        }
    }
}

fn tile() -> Tile {
    use model::map::fgm::{self, SectionData, SectionKind};
    let v = |x: f64, y: f64| {
        fgm::pack_vertex(
            fgm::quantize(x, fgm::DEFAULT_BUFFER),
            fgm::quantize(y, fgm::DEFAULT_BUFFER),
        )
    };
    let vertices = [v(0.2, 0.2), v(0.8, 0.2), v(0.8, 0.8), v(0.2, 0.8)];
    let mut out = Vec::new();
    fgm::write_tile(
        &[SectionData {
            layer: 0,
            kind: SectionKind::Fill,
            vertices: &vertices,
            indices: &[0, 1, 2, 0, 2, 3],
            item_starts: &[0, 4],
            item_features: &[5],
            edge_flags: &[],
            labels: &[],
            strings: &[],
        }],
        fgm::DEFAULT_BUFFER,
        &mut out,
    )
    .unwrap();
    Tile(out)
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
    // A 1-sample host draws its charts offscreen at the preferred count
    // whatever the browser (#986); with its pipelines at its own count it
    // draws offscreen only where the browser refuses (#987), or forced.
    for (host_count, forced) in [(false, false), (true, false), (true, true)] {
        if host_count {
            r.draw_at_host_sample_count().unwrap();
        }
        r.force_offscreen_paint(forced);
        let frame = r
            .prepare_registered(&mut [renderer::RegisteredChartDrawItem {
                chart_id: id,
                view: &mut view,
            }])
            .unwrap();
        // A refusing browser draws offscreen unforced.
        let offscreen = !host_count || forced || refused;
        assert_eq!(frame.drawn_offscreen(), offscreen);
        for offset in OFFSETS {
            let target = PaintTarget::new(SIZE).with_offset(offset);
            let error = paint_error(&device, &queue, |pass| {
                r.paint_prepared_to(pass, target, &frame).unwrap()
            })
            .await;
            assert_eq!(error, None, "offscreen {offscreen}, offset {offset:?}");
        }
    }

    // A pie with an annotation arrow: the frame and its layer.
    let mut pie = renderer::RadialChart::new()
        .with_slices(vec![
            renderer::RadialSlice::new("A", 25.0, renderer::Color::new(1.0, 0.0, 0.0, 1.0)),
            renderer::RadialSlice::new("B", 75.0, renderer::Color::new(0.0, 0.0, 1.0, 1.0)),
        ])
        .with_annotations(
            renderer::AnnotationLayer::new()
                .with_visible(true)
                .with_items(vec![renderer::Annotation::new(
                    renderer::AnnotationKind::Arrow {
                        from: renderer::Anchor::Ratio { x: 0.05, y: 0.9 },
                        to: renderer::Anchor::Ratio { x: 0.3, y: 0.7 },
                        style: Default::default(),
                        text: None,
                    },
                )]),
        );
    pie.format_labels();
    let radial = r.register_radial_chart_async(pie).await.unwrap();
    for forced in [false, true] {
        r.force_offscreen_paint(forced);
        let mut chart = r.radial_chart(radial).unwrap();
        let frame = chart.prepare(SIZE, 1.0).unwrap();
        let layer = chart
            .prepare_frame_annotations(&frame, Default::default())
            .unwrap();
        let offscreen = forced || refused;
        assert_eq!(frame.drawn_offscreen(), offscreen, "radial frame");
        assert_eq!(layer.drawn_offscreen(), offscreen, "radial layer");
        for offset in OFFSETS {
            let target = PaintTarget::new(SIZE).with_offset(offset);
            let error = paint_error(&device, &queue, |pass| {
                frame.draw_to(pass, target, area()).unwrap();
                layer.draw_overlay_to(pass, target, area()).unwrap();
            })
            .await;
            assert_eq!(
                error, None,
                "radial offscreen {offscreen}, offset {offset:?}"
            );
        }
    }

    // A map of one filled square: the frame and a pick, which places the
    // frame past a one-pixel target where the browser allows it.
    let source = tile();
    let map = r
        .register_map_chart(
            renderer::MapConfig::new(
                renderer::MapCamera::new(0.0, 0.0, 0.0),
                renderer::Color::WHITE,
            )
            .with_layer(
                renderer::MapLayerStyle::new(0).with_fill(renderer::Color::new(0.1, 0.2, 0.7, 1.0)),
            ),
        )
        .unwrap();
    for forced in [false, true] {
        r.force_offscreen_paint(forced);
        let frame = r
            .map_chart(map)
            .unwrap()
            .prepare(&source, SIZE, 1.0)
            .unwrap();
        let offscreen = forced || refused;
        assert_eq!(frame.drawn_offscreen(), offscreen, "map frame");
        for offset in OFFSETS {
            let target = PaintTarget::new(SIZE).with_offset(offset);
            let error = paint_error(&device, &queue, |pass| {
                frame.draw_to(pass, target, area()).unwrap()
            })
            .await;
            assert_eq!(error, None, "map offscreen {offscreen}, offset {offset:?}");
        }
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let middle = [SIZE.0 as f32 * 0.5, SIZE.1 as f32 * 0.5];
        let pick = frame.pick(middle).unwrap();
        let error = scope.pop().await.map(|error| error.to_string());
        assert_eq!(error, None, "map pick, offscreen {offscreen}");
        let pick = pick.resolve().await.unwrap();
        assert_eq!(
            pick.map(|p| p.feature),
            Some(renderer::MapFeature::new(0, 5)),
            "map pick, offscreen {offscreen}"
        );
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

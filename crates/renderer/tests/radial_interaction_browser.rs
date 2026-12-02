//! Real WebGPU round trips through the common renderer interaction API.
#![cfg(target_arch = "wasm32")]
use renderer::{
    Color, DecorationId, RadialChart, RadialFrame, RadialKind, RadialSlice, RadialTarget, Renderer,
    RendererDevice, layout::NudgeResult,
};
use wasm_bindgen_test::*;
wasm_bindgen_test_configure!(run_in_browser);
/// Select and drag a decoration of a radial frame, whose decorations place
/// their parts from the chart they edit.
fn edit_radial(frame: &RadialFrame, chart: &mut RadialChart, key: DecorationId) {
    let id = frame.decoration(&key).unwrap();
    let b = frame.decoration_bounds(chart, id).unwrap();
    // An outside label hits on its text and its leader line: press its text.
    let text = frame
        .decoration_selection_box(chart, id)
        .and_then(|s| match s.outline() {
            renderer::SelectionOutline::Parts(parts) => parts.iter().find_map(|p| match p {
                renderer::DrawnPart::Text(r) => Some(*r),
                _ => None,
            }),
            renderer::SelectionOutline::Rect => None,
            _ => unreachable!("a variant this test does not cover (#551)"),
        })
        .unwrap_or(b);
    assert_eq!(
        frame.decoration_at(
            chart,
            [text.x + text.width * 0.5, text.y + text.height * 0.5]
        ),
        Some(id)
    );
    assert_eq!(
        frame
            .decorations()
            .get(id)
            .unwrap()
            .as_draggable()
            .unwrap()
            .drag_by(chart, &renderer::CpuTextMeasure::default(), 0., 12.),
        NudgeResult::Moved
    );
    chart.decorations.selected = Some(key);
}
#[wasm_bindgen_test(async)]
async fn all_radial_decorations_select_drag_rerender_and_export_on_webgpu() {
    let instance = renderer::gpu::create_instance();
    let adapter = renderer::gpu::request_adapter(&instance).await.unwrap();
    let (device, queue) = renderer::gpu::request_device(&adapter).await.unwrap();
    assert!(device.as_webgpu().is_some());
    let gpu = RendererDevice::new(device, queue).expect("figgy poll thread");
    let mut r = Renderer::try_new(gpu, wgpu::TextureFormat::Rgba8Unorm, 64 * 1024).unwrap();
    let mut c = RadialChart::new()
        .with_kind(RadialKind::Donut { inner_radius: 0.5 })
        .with_slices(vec![
            RadialSlice::new("High", 35., Color::from_rgb8(110, 90, 170)),
            RadialSlice::new("Low", 65., Color::from_rgb8(75, 155, 170)),
        ]);
    c.set_title_text("Radial");
    c.format_labels();
    let id = r.register_radial_chart_async(c.clone()).await.unwrap();
    let frame = radial(&mut r, id, &c).prepare((800, 520), 2.).unwrap();
    let before = radial(&mut r, id, &c)
        .export_rgba((800, 520), renderer::ExportOptions::document(2.))
        .await
        .unwrap();
    edit_radial(
        &frame,
        &mut c,
        DecorationId::RadialLabel(RadialTarget::main(0)),
    );
    let after = radial(&mut r, id, &c)
        .export_rgba((800, 520), renderer::ExportOptions::document(2.))
        .await
        .unwrap();
    assert_ne!(before.rgba, after.rgba);
    assert!(
        renderer::encode_png(&after)
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n")
    );
    r.end_gpu_frame();
}

#[path = "support/radial_export.rs"]
mod radial_export;
#[wasm_bindgen_test(async)]
async fn radial_png_preserves_hover_progress_and_persistent_selection_on_webgpu() {
    let instance = renderer::gpu::create_instance();
    let adapter = renderer::gpu::request_adapter(&instance).await.unwrap();
    let (device, queue) = renderer::gpu::request_device(&adapter).await.unwrap();
    assert!(device.as_webgpu().is_some());
    radial_export::check(RendererDevice::new(device, queue).expect("figgy poll thread")).await;
}

/// The radial chart's calls, on `chart` stored as its document first
/// (#512): the check edits its own copy of the document and stores each
/// edit before it draws.
fn radial<'r>(
    r: &'r mut renderer::Renderer,
    id: renderer::RadialChartId,
    chart: &renderer::RadialChart,
) -> renderer::RadialChartMut<'r> {
    let mut radial = r.radial_chart(id).unwrap();
    radial.set_chart(chart.clone()).unwrap();
    radial
}

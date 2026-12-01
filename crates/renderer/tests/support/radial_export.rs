//! Shared native/WebGPU check of interaction state in actual decoded PNGs.
use renderer::{
    Color, RadialChart, RadialKind, RadialLabels, RadialSlice, RadialStyle, RadialTarget,
    RasterImage, Renderer, RendererDevice,
};

fn decoded(image: &RasterImage) -> Vec<u8> {
    let bytes = renderer::encode_png(image).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!((info.width, info.height), (image.width, image.height));
    rgba.truncate(info.buffer_size());
    assert_eq!(rgba, image.rgba);
    rgba
}
fn red_top(rgba: &[u8], width: u32) -> usize {
    rgba.chunks_exact(4)
        .position(|p| p[0] > 180 && p[1] < 100 && p[2] < 100)
        .unwrap()
        / width as usize
}

pub async fn check(gpu: RendererDevice) {
    let mut r = Renderer::try_new(gpu, wgpu::TextureFormat::Rgba8Unorm, 64 * 1024).unwrap();
    let mut chart = RadialChart::new()
        .with_kind(RadialKind::Donut { inner_radius: 0.45 })
        .with_labels(RadialLabels::Inside)
        .with_slices(vec![
            RadialSlice::new("A", 1., Color::from_rgb8(220, 70, 40)),
            RadialSlice::new("B", 1., Color::from_rgb8(40, 70, 220)),
        ])
        .with_style(
            RadialStyle::new()
                .with_depth(0.2)
                .with_tilt_degrees(55.)
                .with_hover_lift(0.18)
                .with_hover_brightness(0.)
                .with_bevel(0.02),
        );
    chart.format_labels();
    let id = r.register_radial_chart_async(chart.clone()).await.unwrap();
    for scale in [1., 2.] {
        chart.interaction = Default::default();
        let rest = radial(&mut r, id, &chart)
            .export_rgba((400, 320), renderer::ExportOptions::document(scale))
            .await
            .unwrap();
        let rest_png = decoded(&rest);
        r.end_gpu_frame();
        chart.interaction.hovered = Some(RadialTarget::main(0));
        chart.interaction.hover_progress = 0.5;
        let partial = radial(&mut r, id, &chart)
            .export_rgba((400, 320), renderer::ExportOptions::document(scale))
            .await
            .unwrap();
        let partial_png = decoded(&partial);
        assert_ne!(rest_png, partial_png, "PNG lost partial hover");
        r.end_gpu_frame();
        chart.interaction.hover_progress = 1.;
        let hover_frame = radial(&mut r, id, &chart)
            .prepare((400, 320), scale)
            .unwrap();
        let hover = radial(&mut r, id, &chart)
            .export_rgba((400, 320), renderer::ExportOptions::document(scale))
            .await
            .unwrap();
        let hover_png = decoded(&hover);
        assert_ne!(partial_png, hover_png, "PNG ignored hover progress");
        assert!(
            red_top(&rest_png, rest.width)
                > red_top(&hover_png, hover.width) + (5. * scale) as usize,
            "export did not preserve the actual raised geometry"
        );
        r.end_gpu_frame();
        // Click selection survives pointer leave and must export the same lift
        // as a completed hover, without needing an active hovered target.
        chart.interaction.selected = chart.interaction.hovered.take();
        chart.interaction.hover_progress = 0.;
        let selected_frame = radial(&mut r, id, &chart)
            .prepare((400, 320), scale)
            .unwrap();
        assert!(selected_frame.shares_annotations_with(&hover_frame));
        let selected = radial(&mut r, id, &chart)
            .export_rgba((400, 320), renderer::ExportOptions::document(scale))
            .await
            .unwrap();
        assert_eq!(
            decoded(&selected),
            hover_png,
            "PNG lost persistent selection"
        );
        #[cfg(not(target_arch = "wasm32"))]
        if let Ok(dir) = std::env::var("FIGGY_INTERACTION_ARTIFACTS") {
            std::fs::create_dir_all(&dir).unwrap();
            for (name, image) in [("rest", &rest), ("selected", &selected)] {
                std::fs::write(
                    format!("{dir}/radial-export-{name}-{scale}x.png"),
                    renderer::encode_png(image).unwrap(),
                )
                .unwrap();
            }
        }
        drop(hover_frame);
        drop(selected_frame);
        r.end_gpu_frame();
        chart.interaction.selected = None;
        assert_eq!(
            decoded(
                &radial(&mut r, id, &chart)
                    .export_rgba((400, 320), renderer::ExportOptions::document(scale))
                    .await
                    .unwrap()
            ),
            rest_png,
            "export retained a cleared selection"
        );
        r.end_gpu_frame();
    }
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

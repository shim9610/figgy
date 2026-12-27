//! The GPU annotation marks against the canvas raster they replace (#603):
//! the same document's layer, both slots, at 1x and 2x, within a pinned
//! colour tolerance. Nothing the user reads as data is in the layer, so the
//! tolerance is the appearance contract of `CLAUDE.md`: a mean and a
//! high-percentile difference over the pixels either side covers.

use super::*;
use crate::annotation::{Anchor, Annotation, AnnotationAxis, AnnotationKind};
use crate::config::Config;
use model::annotation::{AnnotationLineStyle, ArrowStyle, BoxStyle, ShapeStyle};
use model::line::LineStylePreset;

fn text(s: &str, size: f32) -> model::text::RichText {
    model::text::RichText::plain(s, Color::BLACK, size, "")
}

/// A document with every kind of part the layer places: a span below the
/// data, a boxed note, a labelled reference line, a dashed arrow, filled and
/// bordered shapes (one below), and a selection box over the note.
fn document() -> Config {
    let mut config = crate::default::default_config();
    let ratio = |x: f32, y: f32| Anchor::Ratio { x, y };
    let line = |color: Color, width: f32, style: LineStylePreset| {
        AnnotationLineStyle::new()
            .with_color(color)
            .with_width(width)
            .with_style(style)
    };
    config.annotations.items = vec![
        Annotation::new(AnnotationKind::Span {
            axis: AnnotationAxis::X,
            from: 0.2,
            to: 0.35,
            fill: Color::new(0.2, 0.4, 1.0, 0.35),
        }),
        Annotation::new(AnnotationKind::Text {
            anchor: ratio(0.55, 0.2),
            text: text("Peak at 4.2 ms", 13.0),
            box_style: Some(
                BoxStyle::new()
                    .with_fill(Color::new(1.0, 1.0, 0.9, 0.9))
                    .with_border_color(Color::BLACK)
                    .with_border_width(1.0)
                    .with_padding(6.0),
            ),
            align: Default::default(),
            angle_degrees: None,
        }),
        Annotation::new(AnnotationKind::ReferenceLine {
            below: false,
            axis: AnnotationAxis::Y,
            value: 0.6,
            style: line(Color::new(0.8, 0.1, 0.1, 1.0), 1.5, LineStylePreset::Dash),
            label: Some(text("limit", 11.0)),
        }),
        Annotation::new(AnnotationKind::Arrow {
            from: ratio(0.15, 0.85),
            to: ratio(0.45, 0.45),
            style: ArrowStyle::new().with_line(line(
                Color::new(0.1, 0.5, 0.1, 1.0),
                2.0,
                LineStylePreset::DashDot,
            )),
            text: Some(text("rise", 12.0)),
        }),
        Annotation::new(AnnotationKind::Ellipse {
            from: ratio(0.6, 0.55),
            to: ratio(0.9, 0.9),
            style: ShapeStyle::new()
                .with_fill(Some(Color::new(0.0, 0.7, 0.3, 0.5)))
                .with_border(line(Color::BLACK, 0.75, LineStylePreset::Solid)),
        }),
        Annotation::new(AnnotationKind::Polygon {
            vertices: vec![
                ratio(0.05, 0.1),
                ratio(0.3, 0.05),
                ratio(0.18, 0.2),
                ratio(0.3, 0.35),
                ratio(0.05, 0.3),
            ],
            style: ShapeStyle::new()
                .with_fill(Some(Color::new(0.9, 0.5, 0.0, 0.6)))
                .with_border(line(
                    Color::new(0.3, 0.1, 0.0, 1.0),
                    2.5,
                    LineStylePreset::Solid,
                ))
                .with_below(true),
        }),
    ];
    config
}

/// The layer's marks drawn into a cleared transparent target of `size`.
fn draw(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipeline: &wgpu::RenderPipeline,
    marks: Option<MarkDraw>,
    size: (u32, u32),
) -> Vec<u8> {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("annotation marks test target"),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let stride = (size.0 * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("annotation marks test readback"),
        size: u64::from(stride * size.1),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let view = texture.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("annotation marks test"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if let Some(marks) = &marks {
            marks.record(&mut pass, pipeline);
        }
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(size.1),
            },
        },
        wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .unwrap();
    let mapped = slice.get_mapped_range().unwrap();
    mapped
        .chunks_exact(stride as usize)
        .flat_map(|row| &row[..size.0 as usize * 4])
        .copied()
        .collect()
}

/// The mean and the 99.5th percentile of the largest channel difference,
/// in 0..1, over the pixels either image covers, and how many those are.
fn difference(a: &[u8], b: &[u8]) -> (f32, f32, usize) {
    let mut diffs: Vec<f32> = a
        .chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| p[3] > 0 || q[3] > 0)
        .map(|(p, q)| {
            p.iter()
                .zip(q)
                .map(|(x, y)| x.abs_diff(*y))
                .max()
                .unwrap_or(0) as f32
                / 255.0
        })
        .collect();
    if diffs.is_empty() {
        return (0.0, 0.0, 0);
    }
    diffs.sort_by(f32::total_cmp);
    let mean = diffs.iter().sum::<f32>() / diffs.len() as f32;
    let high = diffs[(diffs.len() - 1) * 995 / 1000];
    (mean, high, diffs.len())
}

fn save(name: &str, rgba: &[u8], size: (u32, u32)) {
    if let Ok(dir) = std::env::var("FIGGY_MARKS_PNG_DIR") {
        let image = crate::RasterImage {
            width: size.0,
            height: size.1,
            rgba: rgba.to_vec(),
        };
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{name}.png")),
            crate::encode_png(&image).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn the_marks_draw_what_the_canvas_drew_at_1x_and_2x() {
    let Some((device, queue)) = crate::data_render::shared_device() else {
        return;
    };
    let ledger = Arc::new(GpuLedger::new());
    let bindings = MarkBindings::new(&device, &ledger);
    let pipeline =
        create_mark_pipeline(&device, None, &bindings, wgpu::TextureFormat::Rgba8Unorm, 1);
    let gpu = MarkGpu {
        device: &device,
        queue: &queue,
        ledger: &ledger,
        bindings: &bindings,
        max_texture_dimension: device.limits().max_texture_dimension_2d,
    };
    for scale in [1.0f32, 2.0] {
        let config = document().scaled(scale);
        let mut request = crate::renderer::annotation_request_for_config(
            &config,
            None,
            crate::layout::SnapGuides::NONE,
            scale,
        );
        let selected = Some(1);
        request.selected = selected;
        let raster = crate::annotation::rasterize(&request).unwrap();
        let mut marks = LayerMarks::default();
        crate::annotation::place_marks(&request, &mut marks, gpu, false, &mut |_| Ok(())).unwrap();
        let size = request.size;
        let (below, above) = marks.draws();
        for (slot, canvas, drawn) in [
            ("below", raster.underlay, below),
            ("above", raster.overlay, above),
        ] {
            let canvas = canvas.expect("the document places both slots");
            let gpu_rgba = draw(&device, &queue, &pipeline, drawn, size);
            save(&format!("marks-{slot}-{scale}x-canvas"), &canvas, size);
            save(&format!("marks-{slot}-{scale}x-gpu"), &gpu_rgba, size);
            let (mean, high, covered) = difference(&canvas, &gpu_rgba);
            eprintln!("{scale}x {slot}: mean {mean:.4} p99.5 {high:.4} over {covered} px");
            assert!(covered > 1000, "{scale}x {slot}: the layer covers pixels");
            assert!(mean < 0.006, "{scale}x {slot}: mean {mean}");
            assert!(high < 0.26, "{scale}x {slot}: 99.5th percentile {high}");
        }
    }
}

/// A pan (#603): the data-anchored items move, the texts stay the same. The
/// second placement bakes no text (the atlas is the same allocation) and
/// writes the same buffers in place; only the moved geometry is new.
#[test]
fn a_pan_rewrites_the_marks_in_place_without_baking_text() {
    let Some((device, queue)) = crate::data_render::shared_device() else {
        return;
    };
    let ledger = Arc::new(GpuLedger::new());
    let bindings = MarkBindings::new(&device, &ledger);
    let gpu = MarkGpu {
        device: &device,
        queue: &queue,
        ledger: &ledger,
        bindings: &bindings,
        max_texture_dimension: device.limits().max_texture_dimension_2d,
    };
    let mut config = document();
    config
        .annotations
        .items
        .push(Annotation::new(AnnotationKind::Text {
            anchor: Anchor::Data { x: 0.4, y: 0.5 },
            text: text("moves with the data", 12.0),
            box_style: None,
            align: Default::default(),
            angle_degrees: None,
        }));
    let mut marks = LayerMarks::default();
    let place = |config: &Config, marks: &mut LayerMarks, reuse| {
        let request = crate::renderer::annotation_request_for_config(
            config,
            None,
            crate::layout::SnapGuides::NONE,
            1.0,
        );
        crate::annotation::place_marks(&request, marks, gpu, reuse, &mut |_| Ok(())).unwrap();
    };
    place(&config, &mut marks, true);
    let atlas = marks
        .cells
        .atlas
        .clone()
        .expect("the layer bakes its texts");
    let buffers = |marks: &LayerMarks| {
        let layer = marks.overlay.as_ref().expect("an overlay");
        (
            wgpu::Buffer::clone(&layer.pieces),
            wgpu::Buffer::clone(&layer.edges),
            wgpu::Buffer::clone(&layer.rows),
        )
    };
    let before = buffers(&marks);
    let pieces_before = marks.above.pieces.clone();
    let mut chart = crate::Chart::new(config);
    chart.set_x_range(0.013, 1.013);
    place(chart.config(), &mut marks, true);
    assert!(
        Arc::ptr_eq(&atlas, marks.cells.atlas.as_ref().unwrap()),
        "a pan baked text again"
    );
    let after = buffers(&marks);
    assert!(before == after, "a pan allocated new buffers");
    assert_ne!(
        pieces_before, marks.above.pieces,
        "the pan moved the data-anchored marks"
    );
}

/// A picture (#830): the GPU samples the same reduced level the canvas
/// paints from, within the layer's tolerance, for a picture shown larger
/// than its pixels and one shown far smaller; and a pan keeps the atlas,
/// so the file is decoded once, not per frame.
#[cfg(feature = "annotation-image")]
#[test]
fn pictures_draw_what_the_canvas_draws_and_a_pan_keeps_them() {
    let Some((device, queue)) = crate::data_render::shared_device() else {
        return;
    };
    let ledger = Arc::new(GpuLedger::new());
    let bindings = MarkBindings::new(&device, &ledger);
    let pipeline =
        create_mark_pipeline(&device, None, &bindings, wgpu::TextureFormat::Rgba8Unorm, 1);
    let gpu = MarkGpu {
        device: &device,
        queue: &queue,
        ledger: &ledger,
        bindings: &bindings,
        max_texture_dimension: device.limits().max_texture_dimension_2d,
    };
    let png = |side: u32, at: &dyn Fn(u32, u32) -> [u8; 4]| -> Arc<[u8]> {
        let mut rgba = Vec::new();
        for y in 0..side {
            for x in 0..side {
                rgba.extend_from_slice(&at(x, y));
            }
        }
        let image = crate::RasterImage {
            width: side,
            height: side,
            rgba,
        };
        Arc::from(crate::encode_png(&image).unwrap())
    };
    let gradient = png(24, &|x, y| [(x * 10) as u8, (y * 10) as u8, 128, 255]);
    let checks = png(300, &|x, y| {
        let v = if (x / 3 + y / 3) % 2 == 0 { 30 } else { 220 };
        [v, v, v, if x < 150 { 255 } else { 128 }]
    });
    let mut config = crate::default::default_config();
    let ratio = |x: f32, y: f32| Anchor::Ratio { x, y };
    config.annotations.items = vec![
        Annotation::new(AnnotationKind::Image {
            from: ratio(0.05, 0.1),
            to: ratio(0.5, 0.8),
            image: gradient,
            area: crate::ShapeArea::Plot,
            below: false,
        }),
        Annotation::new(AnnotationKind::Image {
            from: Anchor::Data { x: 0.6, y: 0.2 },
            to: Anchor::Data { x: 0.9, y: 0.6 },
            image: checks,
            area: crate::ShapeArea::Plot,
            below: false,
        }),
    ];
    for scale in [1.0f32, 2.0] {
        let scaled = config.scaled(scale);
        let request = crate::renderer::annotation_request_for_config(
            &scaled,
            None,
            crate::layout::SnapGuides::NONE,
            scale,
        );
        let raster = crate::annotation::rasterize(&request).unwrap();
        let mut marks = LayerMarks::default();
        crate::annotation::place_marks(&request, &mut marks, gpu, false, &mut |_| Ok(())).unwrap();
        let canvas = raster.overlay.expect("the pictures are above");
        let gpu_rgba = draw(&device, &queue, &pipeline, marks.draws().1, request.size);
        save(
            &format!("marks-pictures-{scale}x-canvas"),
            &canvas,
            request.size,
        );
        save(
            &format!("marks-pictures-{scale}x-gpu"),
            &gpu_rgba,
            request.size,
        );
        let (mean, high, covered) = difference(&canvas, &gpu_rgba);
        eprintln!("pictures {scale}x: mean {mean:.4} p99.5 {high:.4} over {covered} px");
        assert!(covered > 10_000, "{scale}x: the pictures cover pixels");
        assert!(mean < 0.006, "{scale}x: mean {mean}");
        assert!(high < 0.26, "{scale}x: 99.5th percentile {high}");
    }
    // A pan moves the data-anchored picture and keeps the atlas.
    let mut marks = LayerMarks::default();
    let place = |config: &Config, marks: &mut LayerMarks| {
        let request = crate::renderer::annotation_request_for_config(
            config,
            None,
            crate::layout::SnapGuides::NONE,
            1.0,
        );
        crate::annotation::place_marks(&request, marks, gpu, true, &mut |_| Ok(())).unwrap();
    };
    place(&config, &mut marks);
    let atlas = marks
        .cells
        .atlas
        .clone()
        .expect("the pictures are in the atlas");
    let pieces_before = marks.above.pieces.clone();
    let mut chart = crate::Chart::new(config);
    chart.set_x_range(0.05, 1.05);
    place(chart.config(), &mut marks);
    assert!(
        Arc::ptr_eq(&atlas, marks.cells.atlas.as_ref().unwrap()),
        "a pan decoded the pictures again"
    );
    assert_ne!(pieces_before, marks.above.pieces, "the picture moved");
}

//! A radial chart drawn into a region of a larger target and into a
//! multisampled target (#572): the region holds the full-target image byte
//! for byte, nothing outside it changes, and picks, hover and decorations
//! answer at the region's chart-local positions.
use super::*;
use crate::layout::Rect;
use crate::{Anchor, Annotation, AnnotationKind, AnnotationLayer};

/// The logical size of the chart in every test.
const SIZE: (u32, u32) = (320, 240);
/// The target's clear colour: no pixel the chart draws is this colour.
const CLEAR: crate::Color = crate::Color::new(0.0, 1.0, 0.0, 1.0);

fn cache(sample_count: u32) -> RadialCache {
    let (device, queue) = crate::test_gpu::device();
    let pipelines =
        RadialPipelines::create(&device, None, wgpu::TextureFormat::Rgba8Unorm, sample_count)
            .unwrap();
    RadialCache::new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        &pipelines,
    )
}

/// Two flat slices, outside labels, a title and an annotation arrow: the
/// frame, its label raster and the annotation layer all draw.
fn chart() -> RadialChart {
    let mut c = RadialChart::new()
        .with_slices(vec![
            RadialSlice::new("A", 25.0, crate::Color::new(1.0, 0.0, 0.0, 1.0)),
            RadialSlice::new("B", 75.0, crate::Color::new(0.0, 0.0, 1.0, 1.0)),
        ])
        .with_labels(RadialLabels::Outside)
        .with_annotations(AnnotationLayer::new().with_visible(true).with_items(vec![
            Annotation::new(AnnotationKind::Arrow {
                from: Anchor::Ratio { x: 0.05, y: 0.9 },
                to: Anchor::Ratio { x: 0.3, y: 0.7 },
                style: Default::default(),
                text: None,
            }),
        ]));
    c.set_title_text("Region");
    c.format_labels();
    c
}

/// The frame and its annotation layer at `scale`, drawn as a host draws
/// them into `area` of a `target`-sized attachment cleared to [`CLEAR`].
fn region_pixels(
    r: &mut RadialCache,
    chart: &RadialChart,
    scale: f32,
    target: (u32, u32),
    area: Rect,
) -> Vec<u8> {
    let frame = r.prepare(chart, SIZE, scale).unwrap();
    let annotations = r.prepare_annotations(chart, SIZE, scale).unwrap();
    assert!(
        annotations.draws_overlay(),
        "the fixture draws an annotation"
    );
    r.render_rgba_blocking(target, CLEAR, |pass| {
        frame.draw_in(pass, target, area).unwrap();
        annotations.draw_overlay_in(pass, target, area).unwrap();
    })
    .unwrap()
    .rgba
}

/// The frame and its annotation layer drawn with the full-target calls.
fn full_pixels(r: &mut RadialCache, chart: &RadialChart, scale: f32) -> (Vec<u8>, (u32, u32)) {
    let frame = r.prepare(chart, SIZE, scale).unwrap();
    let annotations = r.prepare_annotations(chart, SIZE, scale).unwrap();
    let size = frame.size();
    let rgba = r
        .render_rgba_blocking(size, CLEAR, |pass| {
            frame.draw(pass);
            annotations.draw_overlay(pass);
        })
        .unwrap()
        .rgba;
    (rgba, size)
}

/// The pixel at `(x, y)` of a `width`-wide RGBA8 image.
fn px(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = (y as usize * width as usize + x as usize) * 4;
    rgba[i..i + 4].try_into().unwrap()
}

const CLEAR_RGBA8: [u8; 4] = [0, 255, 0, 255];

/// The full-target draw is the export's image byte for byte: `draw` and the
/// export record the same commands as before the region was added.
#[test]
fn full_target_draw_matches_the_export() {
    let mut r = cache(1);
    let c = chart();
    for scale in [1.0, 2.0] {
        let (screen, size) = full_pixels(&mut r, &c, scale);
        let export = r
            .export_rgba_blocking(
                &c,
                SIZE,
                crate::ExportOptions::document(scale).with_clear(CLEAR),
            )
            .unwrap();
        assert_eq!((export.width, export.height), size);
        assert!(
            screen == export.rgba,
            "scale {scale}: draw and export differ"
        );
    }
}

/// Compare the region of `placed` (a `target`-sized image) at `area` with
/// `full`, and check that every pixel outside the area keeps the clear
/// colour: the region's per-channel differences, sorted.
fn region_differences(placed: &[u8], target: (u32, u32), area: Rect, full: &[u8]) -> Vec<u8> {
    let mut differences = Vec::new();
    for y in 0..target.1 {
        for x in 0..target.0 {
            let inside = (area.x..area.x + area.width).contains(&x)
                && (area.y..area.y + area.height).contains(&y);
            let got = px(placed, target.0, x, y);
            if inside {
                let want = px(full, area.width, x - area.x, y - area.y);
                let d = (0..4).map(|c| got[c].abs_diff(want[c])).max().unwrap();
                differences.push(d);
            } else {
                assert_eq!(got, CLEAR_RGBA8, "outside pixel ({x}, {y})");
            }
        }
    }
    differences.sort_unstable();
    differences
}

/// At an offset inside a larger target, the region holds the full-target
/// image, at 1x and 2x, and every pixel outside it keeps the clear colour.
/// At an even offset the region is the full image byte for byte. At an odd
/// one the GPU pairs the pixels of its 2x2 derivative quads differently,
/// so the edge antialiasing (`fwidth` of a slice's distance) may round
/// differently: only antialiasing moves, pinned by a mean and a
/// high-percentile difference, and no interior pixel changes.
#[test]
fn a_region_matches_the_full_image_and_leaves_the_rest_untouched() {
    let mut r = cache(1);
    let c = chart();
    for scale in [1.0, 2.0] {
        let (full, (w, h)) = full_pixels(&mut r, &c, scale);
        let target = (w + 101, h + 77);
        for (x, y) in [(38, 52), (37, 53), (37, 52), (0, 1)] {
            let area = Rect {
                x,
                y,
                width: w,
                height: h,
            };
            let placed = region_pixels(&mut r, &c, scale, target, area);
            let d = region_differences(&placed, target, area, &full);
            let changed = d.iter().filter(|v| **v > 0).count();
            if (x % 2, y % 2) == (0, 0) {
                assert_eq!(changed, 0, "scale {scale}: even offset ({x}, {y})");
                continue;
            }
            // Measured on lavapipe: at most 0.4% of the region's pixels, a
            // mean below 0.005 and a 99.9th percentile of 1 level.
            let mean = d.iter().map(|v| f64::from(*v)).sum::<f64>() / d.len() as f64;
            let p999 = d[d.len() * 999 / 1000];
            assert!(
                changed * 100 < d.len() && mean < 0.02 && p999 <= 2,
                "scale {scale} offset ({x}, {y}): {changed} changed, mean {mean}, p99.9 {p999}"
            );
            // Only antialiased pixels move: every changed pixel has a
            // neighbour of another colour in the full image.
            for py in 0..h {
                for px_ in 0..w {
                    let got = px(&placed, target.0, px_ + x, py + y);
                    let want = px(&full, w, px_, py);
                    if got == want {
                        continue;
                    }
                    let edge = (py.saturating_sub(1)..(py + 2).min(h)).any(|ny| {
                        (px_.saturating_sub(1)..(px_ + 2).min(w))
                            .any(|nx| px(&full, w, nx, ny) != want)
                    });
                    assert!(edge, "scale {scale}: interior pixel ({px_}, {py}) moved");
                }
            }
        }
    }
}

/// A region reaching past the target's edge is clipped there: what lies
/// inside the target is the full image's pixels at the region's offset; a
/// region wholly outside records nothing; a region of another size is
/// refused before anything is recorded.
#[test]
fn a_region_past_the_edge_clips_and_a_wrong_size_is_refused() {
    let mut r = cache(1);
    let c = chart();
    let (full, (w, h)) = full_pixels(&mut r, &c, 1.0);
    let target = (w, h);
    let area = Rect {
        x: w / 2,
        y: h / 3,
        width: w,
        height: h,
    };
    let placed = region_pixels(&mut r, &c, 1.0, target, area);
    for y in 0..h {
        for x in 0..w {
            let got = px(&placed, w, x, y);
            if x >= area.x && y >= area.y {
                assert_eq!(got, px(&full, w, x - area.x, y - area.y), "({x}, {y})");
            } else {
                assert_eq!(got, CLEAR_RGBA8, "({x}, {y})");
            }
        }
    }
    let away = Rect {
        x: w + 5,
        y: 0,
        width: w,
        height: h,
    };
    let none = region_pixels(&mut r, &c, 1.0, target, away);
    assert!(none.chunks_exact(4).all(|p| p == CLEAR_RGBA8));

    let frame = r.prepare(&c, SIZE, 1.0).unwrap();
    let annotations = r.prepare_annotations(&c, SIZE, 1.0).unwrap();
    let wrong = Rect {
        x: 0,
        y: 0,
        width: w - 1,
        height: h,
    };
    let refused = r
        .render_rgba_blocking(target, CLEAR, |pass| {
            assert!(matches!(
                frame.draw_in(pass, target, wrong),
                Err(crate::FiggyError::StalePreparedFrame { .. })
            ));
            assert!(matches!(
                annotations.draw_overlay_in(pass, target, wrong),
                Err(crate::FiggyError::StalePreparedFrame { .. })
            ));
        })
        .unwrap();
    assert!(refused.rgba.chunks_exact(4).all(|p| p == CLEAR_RGBA8));
}

/// Picks, hover hysteresis and decorations at an offset: a pointer at a
/// target pixel maps through the region to chart-local logical pixels, and
/// the slice picked there is the one the region draws under the pointer.
#[test]
fn picks_and_hover_answer_through_the_region() {
    let mut r = cache(1);
    // Without the white separators, so a white pixel is the background.
    let c = chart().with_style(RadialStyle::new().with_outline(RadialOutline::default()));
    let scale = 2.0;
    let frame = r.prepare(&c, SIZE, scale).unwrap();
    let (w, h) = frame.size();
    let target = (w + 64, h + 48);
    let area = Rect {
        x: 41,
        y: 29,
        width: w,
        height: h,
    };
    let placed = region_pixels(&mut r, &c, scale, target, area);
    let (mut red, mut blue, mut background) = (0, 0, 0);
    for ty in (area.y..area.y + h).step_by(23) {
        for tx in (area.x..area.x + w).step_by(19) {
            let pointer = [tx as f32 + 0.5, ty as f32 + 0.5];
            let local = [
                (pointer[0] - area.x as f32) / scale,
                (pointer[1] - area.y as f32) / scale,
            ];
            let drawn = px(&placed, target.0, tx, ty);
            let picked = frame.pick(local).unwrap().resolve_blocking().unwrap();
            let rest = frame
                .pick_at_rest(local)
                .unwrap()
                .resolve_blocking()
                .unwrap();
            let a = RadialTarget { group: 0, index: 0 };
            let b = RadialTarget { group: 0, index: 1 };
            let red_ink = drawn[0] > 250 && drawn[1] < 5 && drawn[2] < 5;
            let blue_ink = drawn[2] > 250 && drawn[0] < 5 && drawn[1] < 5;
            match drawn {
                _ if red_ink => {
                    red += 1;
                    assert_eq!(picked, Some(a), "pointer {pointer:?}");
                    assert_eq!(rest, Some(a), "pointer {pointer:?}");
                }
                _ if blue_ink => {
                    blue += 1;
                    assert_eq!(picked, Some(b), "pointer {pointer:?}");
                    assert_eq!(rest, Some(b), "pointer {pointer:?}");
                }
                // The chart's opaque white background, where no slice lies.
                [255, 255, 255, 255] => {
                    background += 1;
                    assert_eq!(picked, None, "pointer {pointer:?}");
                }
                _ => {}
            }
        }
    }
    assert!(
        red > 5 && blue > 5 && background > 5,
        "{red} {blue} {background}"
    );
    // The title, found at its drawn place through the same region.
    let title = frame.decoration(&model::DecorationId::ChartTitle).unwrap();
    let bounds = frame.decoration_bounds(&c, title).unwrap();
    let centre = [
        area.x as f32 + (bounds.x + bounds.width / 2.0) * scale,
        area.y as f32 + (bounds.y + bounds.height / 2.0) * scale,
    ];
    let local = [
        (centre[0] - area.x as f32) / scale,
        (centre[1] - area.y as f32) / scale,
    ];
    assert_eq!(frame.decoration_at(&c, local), Some(title));
}

/// Draw `draw` into a `samples`-sample target of `size`, cleared to
/// [`CLEAR`] and resolved into a single-sample texture, and read it back.
fn render_resolved(
    r: &RadialCache,
    size: (u32, u32),
    samples: u32,
    draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
) -> Vec<u8> {
    let device = r.gpu.device();
    let texture = |samples: u32, usage: wgpu::TextureUsages| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("radial msaa test"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
        })
    };
    let msaa = texture(samples, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let resolved = texture(
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let stride = (size.0 * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("radial msaa test readback"),
        size: u64::from(stride * size.1),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let msaa_view = msaa.create_view(&Default::default());
        let resolved_view = resolved.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("radial msaa test"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &msaa_view,
                depth_slice: None,
                resolve_target: Some(&resolved_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::GREEN),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            ..Default::default()
        });
        draw(&mut pass);
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &resolved,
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
    r.gpu.queue().submit([encoder.finish()]);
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

/// A renderer whose target is multisampled draws the chart, its labels and
/// its annotation layer into a 4x pass, at full size and in a region; the
/// resolve equals the single-sample image. The export of the same renderer
/// still renders single-sample and is unchanged.
#[test]
fn a_multisampled_target_draws_the_chart() {
    let c = chart();
    let mut single = cache(1);
    let (want, (w, h)) = full_pixels(&mut single, &c, 1.0);
    let want_export = single
        .export_rgba_blocking(&c, SIZE, crate::ExportOptions::document(1.0))
        .unwrap();

    let mut r = cache(4);
    let frame = r.prepare(&c, SIZE, 1.0).unwrap();
    let annotations = r.prepare_annotations(&c, SIZE, 1.0).unwrap();
    let full = render_resolved(&r, (w, h), 4, |pass| {
        frame.draw(pass);
        annotations.draw_overlay(pass);
    });
    assert!(full == want, "the 4x resolve differs from the 1x image");
    let target = (w + 30, h + 20);
    let area = Rect {
        x: 30,
        y: 20,
        width: w,
        height: h,
    };
    let placed = render_resolved(&r, target, 4, |pass| {
        frame.draw_in(pass, target, area).unwrap();
        annotations.draw_overlay_in(pass, target, area).unwrap();
    });
    for y in 0..target.1 {
        for x in 0..target.0 {
            let got = px(&placed, target.0, x, y);
            if x >= area.x && y >= area.y {
                assert_eq!(got, px(&want, w, x - area.x, y - area.y), "({x}, {y})");
            } else {
                assert_eq!(got, CLEAR_RGBA8, "({x}, {y})");
            }
        }
    }
    let export = r
        .export_rgba_blocking(&c, SIZE, crate::ExportOptions::document(1.0))
        .unwrap();
    assert!(
        export.rgba == want_export.rgba,
        "the export changed under 4x"
    );
}

// A host clip (#581) cuts the frame and its annotation layer: inside the
// clip the pixels are those of the unclipped region draw, byte for byte,
// outside it the target keeps its clear colour, at 1x and 4x. A clip that
// misses the region records nothing, and a wrong size is still refused.
// At 4x on llvmpipe, which applies the scissor per sample, the one-pixel
// ring on the clip's edge is not compared; every other adapter compares it.
#[test]
fn a_host_clip_cuts_the_region_and_leaves_the_rest_untouched() {
    let c = chart();
    for samples in [1, 4] {
        let mut r = cache(samples);
        let edge_ring = samples > 1 && r.gpu.device().adapter_info().name.contains("llvmpipe");
        let frame = r.prepare(&c, SIZE, 1.0).unwrap();
        let annotations = r.prepare_annotations(&c, SIZE, 1.0).unwrap();
        let (w, h) = frame.size();
        for (x, y) in [(40, 30), (41, 33)] {
            let target = (x + w + 20, y + h + 20);
            let area = Rect {
                x,
                y,
                width: w,
                height: h,
            };
            // Across the pie, the title and the annotation arrow.
            let clip = Rect {
                x: x + 11,
                y: y + 20,
                width: w / 2,
                height: h - 31,
            };
            let draw = |r: &mut RadialCache, to: crate::PaintTarget| {
                let record = |pass: &mut wgpu::RenderPass<'_>| {
                    frame.draw_to(pass, to, area).unwrap();
                    annotations.draw_overlay_to(pass, to, area).unwrap();
                };
                if samples == 1 {
                    r.render_rgba_blocking(target, CLEAR, record).unwrap().rgba
                } else {
                    render_resolved(r, target, samples, record)
                }
            };
            let whole = draw(&mut r, target.into());
            let clipped = draw(&mut r, crate::PaintTarget::new(target).with_clip(clip));
            let mut inked = 0usize;
            for py in 0..target.1 {
                for px_x in 0..target.0 {
                    let inside = px_x >= clip.x
                        && px_x < clip.x + clip.width
                        && py >= clip.y
                        && py < clip.y + clip.height;
                    // llvmpipe applies a multisampled pass's scissor per
                    // sample when it is smaller than the viewport, so
                    // there, and only there, the ring of pixels on the
                    // clip's edge is left out at 4x.
                    let near =
                        |v: u32, lo: u32, hi: u32| v + 1 == lo || v == lo || v + 1 == hi || v == hi;
                    if edge_ring
                        && px_x + 1 >= clip.x
                        && px_x <= clip.x + clip.width
                        && py + 1 >= clip.y
                        && py <= clip.y + clip.height
                        && (near(px_x, clip.x, clip.x + clip.width)
                            || near(py, clip.y, clip.y + clip.height))
                    {
                        continue;
                    }
                    let got = px(&clipped, target.0, px_x, py);
                    let want = if inside {
                        px(&whole, target.0, px_x, py)
                    } else {
                        CLEAR_RGBA8
                    };
                    assert_eq!(got, want, "{samples}x at ({x}, {y}): pixel ({px_x}, {py})");
                    inked += usize::from(inside && want != CLEAR_RGBA8);
                }
            }
            assert!(inked > 1000, "the clip holds ink ({inked} px)");
            let miss = Rect {
                x: 0,
                y: 0,
                width: x,
                height: target.1,
            };
            let nothing = draw(&mut r, crate::PaintTarget::new(target).with_clip(miss));
            assert!(
                nothing.chunks_exact(4).all(|p| p == CLEAR_RGBA8),
                "a clip beside the region records nothing"
            );
        }
        let wrong = Rect {
            x: 0,
            y: 0,
            width: w + 1,
            height: h,
        };
        let _ = render_resolved(&r, (w + 1, h), 4, |pass| {
            let to = crate::PaintTarget::new((w + 1, h)).with_clip(wrong);
            assert!(frame.draw_to(pass, to, wrong).is_err());
            assert!(annotations.draw_overlay_to(pass, to, wrong).is_err());
        });
    }
}

// A radial chart placed partly left of or above the target (#581) keeps its
// place and size and is cut by the target: drawn with a negative offset,
// the frame and its annotation layer are the same draw without one, moved,
// and the rest of the target keeps its clear colour. Out through the top,
// the left and both, even and odd offsets, 1x and 4x. An even offset is
// byte for byte; an odd one moves edge antialiasing only. Picks keep the
// frame's chart-local positions: the slice under a visible pixel is the
// one picked at that pixel's place in the frame.
#[test]
fn a_region_left_of_or_above_the_target_keeps_its_place_and_is_cut() {
    let c = chart().with_style(RadialStyle::new().with_outline(RadialOutline::default()));
    for samples in [1, 4] {
        let mut r = cache(samples);
        let frame = r.prepare(&c, SIZE, 1.0).unwrap();
        let annotations = r.prepare_annotations(&c, SIZE, 1.0).unwrap();
        let (w, h) = frame.size();
        let area = Rect {
            x: 40,
            y: 30,
            width: w,
            height: h,
        };
        let target = (area.x + w + 20, area.y + h + 20);
        let draw = |r: &mut RadialCache, to: crate::PaintTarget| {
            let record = |pass: &mut wgpu::RenderPass<'_>| {
                frame.draw_to(pass, to, area).unwrap();
                annotations.draw_overlay_to(pass, to, area).unwrap();
            };
            if samples == 1 {
                r.render_rgba_blocking(target, CLEAR, record).unwrap().rgba
            } else {
                render_resolved(r, target, samples, record)
            }
        };
        let whole = draw(&mut r, target.into());
        for (dx, dy) in [(0u32, 110u32), (130, 0), (130, 110), (131, 113)] {
            let context = format!("moved by (-{dx}, -{dy}) {samples}x");
            let to = crate::PaintTarget::new(target).with_offset([-(dx as i32), -(dy as i32)]);
            let moved = draw(&mut r, to);
            let even = dx % 2 == 0 && dy % 2 == 0;
            let (mut apart, mut far, mut compared, mut picked_slices) = (0usize, 0usize, 0usize, 0);
            for y in 0..target.1 {
                for x in 0..target.0 {
                    let got = px(&moved, target.0, x, y);
                    if x + dx >= target.0 || y + dy >= target.1 {
                        assert_eq!(got, CLEAR_RGBA8, "{context}: pixel ({x}, {y})");
                        continue;
                    }
                    let want = px(&whole, target.0, x + dx, y + dy);
                    let off = (0..4).map(|c| got[c].abs_diff(want[c])).max().unwrap();
                    compared += 1;
                    apart += usize::from(off > 0);
                    far += usize::from(off > 48);
                    assert!(
                        !even || off == 0,
                        "{context}: pixel ({x}, {y}): {got:?} for {want:?}"
                    );
                    // A pure slice colour on a coarse grid: the pick at
                    // the pixel's place in the frame answers that slice.
                    let red = got[0] > 250 && got[1] < 5 && got[2] < 5;
                    let blue = got[2] > 250 && got[0] < 5 && got[1] < 5;
                    if samples == 1 && x % 29 == 0 && y % 23 == 0 && (red || blue) {
                        let local = [
                            (x + dx - area.x) as f32 + 0.5,
                            (y + dy - area.y) as f32 + 0.5,
                        ];
                        let picked = frame.pick(local).unwrap().resolve_blocking().unwrap();
                        let index = usize::from(blue);
                        assert_eq!(
                            picked,
                            Some(RadialTarget { group: 0, index }),
                            "{context}: pixel ({x}, {y})"
                        );
                        picked_slices += 1;
                    }
                }
            }
            assert!(
                apart * 50 < compared && far * 2000 < compared,
                "{context}: {apart} of {compared} pixels differ, {far} by more than 48 levels"
            );
            assert!(
                samples != 1 || picked_slices > 5,
                "{context}: picks on the visible part ({picked_slices})"
            );
        }
    }
}

//! A radial frame drawn for a window of the chart (#615): the window holds
//! the whole chart's pixels there byte for byte, only the window has to fit
//! the device's texture limit, and picks and decorations still answer for
//! the whole chart.
use super::*;
use crate::layout::Rect;
use crate::{Anchor, Annotation, AnnotationKind, AnnotationLayer};

/// The logical size of the chart in every test.
const SIZE: (u32, u32) = (320, 240);
/// The target's clear colour: no pixel the chart draws is this colour.
const CLEAR: crate::Color = crate::Color::new(0.0, 1.0, 0.0, 1.0);
const CLEAR_RGBA8: [u8; 4] = [0, 255, 0, 255];

/// A cache on a device of its own whose largest 2D texture is `limit`
/// pixels, or the adapter's own limit for `None`.
fn cache(limit: Option<u32>) -> RadialCache {
    let instance = crate::test_gpu::instance();
    let adapter = crate::test_gpu::adapter(&instance);
    let mut limits = adapter.limits();
    if let Some(limit) = limit {
        limits.max_texture_dimension_2d = limit;
    }
    let (device, queue) = crate::test_gpu::request_device(
        &adapter,
        &wgpu::DeviceDescriptor {
            required_limits: limits,
            ..Default::default()
        },
    );
    let pipelines =
        RadialPipelines::create(&device, None, wgpu::TextureFormat::Rgba8Unorm, 1).unwrap();
    RadialCache::new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        &pipelines,
    )
}

/// Two flat slices, outside labels, a title and an annotation arrow in the
/// lower left: the frame, its label raster and the annotation layer draw.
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
    c.set_title_text("Window");
    c.format_labels();
    c
}

/// The whole chart and its annotation layer at `scale`, drawn into a
/// target of its own size.
fn whole(r: &mut RadialCache, chart: &RadialChart, scale: f32) -> (Vec<u8>, (u32, u32)) {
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

/// The frame for `window` and its annotation layer, drawn as a host whose
/// target is only the window draws them: the chart's area placed at minus
/// the window's corner, so the window lands on the target.
fn windowed(r: &mut RadialCache, chart: &RadialChart, scale: f32, window: Rect) -> Vec<u8> {
    let frame = r
        .prepare_visible(chart, SIZE, scale, window, crate::layout::SnapGuides::NONE)
        .unwrap();
    assert!(
        window.within(&frame.window()),
        "{window:?} in {:?}",
        frame.window()
    );
    let annotations = r
        .prepare_frame_annotations(&frame, chart, crate::layout::SnapGuides::NONE)
        .unwrap();
    // A window clear of the arrow has no marks to draw; the whole
    // chart's window has (`a_window_holds_the_whole_charts_pixels`).
    assert!(
        annotations.draws_overlay() || window != whole_chart(frame.size()),
        "the fixture draws an arrow"
    );
    assert_eq!(annotations.window(), frame.window());
    let size = (window.width, window.height);
    let corner = [-(window.x as i32), -(window.y as i32)];
    let (area, target) = crate::PaintTarget::new(size).place(corner, frame.size());
    r.render_rgba_blocking(size, CLEAR, |pass| {
        frame.draw_to(pass, target, area).unwrap();
        annotations.draw_overlay_to(pass, target, area).unwrap();
    })
    .unwrap()
    .rgba
}

/// The window of the whole chart of `size` physical pixels.
fn whole_chart(size: (u32, u32)) -> Rect {
    Rect {
        x: 0,
        y: 0,
        width: size.0,
        height: size.1,
    }
}

/// The pixel at `(x, y)` of a `width`-wide RGBA8 image.
fn px(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = (y as usize * width as usize + x as usize) * 4;
    rgba[i..i + 4].try_into().unwrap()
}

/// Asserts that `got`, the window's image, is `full` cut at `window`; `what`
/// names the case. The frame's sectors and its label raster match byte for
/// byte. A stroke of the annotation layer that the window cuts may round
/// its antialiasing differently at a few pixels: its marks are placed in
/// the window, which moves the edge coverage of the cut stroke. Measured
/// on lavapipe over the windows of [`a_window_holds_the_whole_charts_pixels`]
/// with the layer's earlier CPU raster: at most 3 pixels of a window, 13
/// levels, each on a stroke's edge; the bound holds for the GPU marks
/// (#603). Nothing else moves.
fn assert_cut(got: &[u8], full: &[u8], full_width: u32, window: Rect, what: &str) {
    let full_height = (full.len() / 4) as u32 / full_width;
    let mut ink = 0usize;
    let mut changed = 0usize;
    for y in 0..window.height {
        for x in 0..window.width {
            let (cx, cy) = (x + window.x, y + window.y);
            let want = px(full, full_width, cx, cy);
            ink += usize::from(want != [255, 255, 255, 255]);
            let have = px(got, window.width, x, y);
            if have == want {
                continue;
            }
            changed += 1;
            let worst = (0..4).map(|k| have[k].abs_diff(want[k])).max().unwrap();
            assert!(
                worst <= 16,
                "{what}: pixel ({cx}, {cy}) {have:?} for {want:?}"
            );
            // An edge pixel: a neighbour of another colour in the whole
            // chart's image.
            let edge = (cy.saturating_sub(1)..(cy + 2).min(full_height)).any(|ny| {
                (cx.saturating_sub(1)..(cx + 2).min(full_width))
                    .any(|nx| px(full, full_width, nx, ny) != want)
            });
            assert!(edge, "{what}: interior pixel ({cx}, {cy}) moved");
        }
    }
    assert!(changed <= 8, "{what}: {changed} pixels moved");
    assert!(ink > 100, "{what}: the window draws ink ({ink} pixels)");
}

/// A window of the chart holds the whole chart's pixels there, with its
/// labels and its annotation layer, at 1x and 2x ([`assert_cut`]); the
/// windows are at even corners, where the GPU pairs pixels for
/// derivatives as the whole draw does (an odd corner moves antialiasing
/// only, as a region at an odd offset does, #572). A window of the whole
/// chart is the whole draw.
#[test]
fn a_window_holds_the_whole_charts_pixels() {
    let mut r = cache(None);
    let c = chart();
    for scale in [1.0, 2.0] {
        let (full, (w, h)) = whole(&mut r, &c, scale);
        // Windows of half the chart at even corners across it, and the
        // whole chart, which is the whole draw byte for byte.
        for wx in (0..w / 2).step_by(26) {
            for wy in (0..h / 2).step_by(34) {
                let window = Rect {
                    x: wx,
                    y: wy,
                    width: w / 2,
                    height: h / 2,
                };
                let got = windowed(&mut r, &c, scale, window);
                assert_cut(&got, &full, w, window, &format!("{scale}x {window:?}"));
            }
        }
        let window = Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        assert!(
            windowed(&mut r, &c, scale, window) == full,
            "{scale}x whole"
        );
    }
}

/// A chart past the device's texture limit (640 x 480 px at 2x on a device
/// of 512) draws the window it shows, which holds the pixels a device with
/// a larger limit draws there; picks at the window's corners and the
/// decorations answer as the whole chart's frame does. The whole chart, an
/// export and a window past the limit are refused naming the size and the
/// limit; an empty window or one past the chart is refused.
#[test]
fn a_chart_past_the_texture_limit_draws_its_window() {
    let scale = 2.0;
    let c = chart();
    let mut large = cache(None);
    let (full, (w, h)) = whole(&mut large, &c, scale);
    assert_eq!((w, h), (640, 480));
    let reference = large.prepare(&c, SIZE, scale).unwrap();

    let mut small = cache(Some(512));
    let limit = |result: crate::Result<Arc<RadialFrame>>| match result {
        Err(crate::FiggyError::Radial(RadialError::TextureLimit { size, limit })) => (size, limit),
        other => panic!("expected the texture limit, got {:?}", other.map(|_| ())),
    };
    assert_eq!(limit(small.prepare(&c, SIZE, scale)), ((640, 480), 512));
    let export = small.export_rgba_blocking(
        &c,
        SIZE,
        crate::ExportOptions::document(scale).with_clear(CLEAR),
    );
    match export {
        Err(crate::FiggyError::Radial(RadialError::TextureLimit { size, limit })) => {
            assert_eq!((size, limit), ((640, 480), 512));
        }
        other => panic!("the export: {:?}", other.map(|_| ())),
    }
    let message = small.prepare(&c, SIZE, scale).err().unwrap().to_string();
    assert!(
        message.contains("640x480") && message.contains("512"),
        "{message}"
    );
    let window = Rect {
        x: 120,
        y: 60,
        width: 400,
        height: 360,
    };
    let past = Rect {
        width: 514,
        ..window
    };
    let past = small.prepare_visible(&c, SIZE, scale, Rect { x: 0, ..past }, Default::default());
    assert_eq!(limit(past), ((514, 360), 512));
    for refused in [
        Rect { width: 0, ..window },
        Rect {
            x: 300,
            width: 400,
            ..window
        },
    ] {
        match small.prepare_visible(&c, SIZE, scale, refused, Default::default()) {
            Err(crate::FiggyError::Radial(RadialError::Invalid(
                crate::RuleKind::RadialVisibleWindow,
            ))) => {}
            other => panic!("{refused:?}: {:?}", other.map(|_| ())),
        }
    }

    // The window on the smaller device is the window on the larger one,
    // byte for byte.
    let same = windowed(&mut large, &c, scale, window);
    let got = windowed(&mut small, &c, scale, window);
    assert!(got == same, "the window differs between the devices");
    assert_cut(&got, &full, w, window, "past the limit");
    let frame = small
        .prepare_visible(&c, SIZE, scale, window, Default::default())
        .unwrap();
    assert_eq!(frame.size(), (640, 480));
    // The window's corners and its centre, in chart-local logical pixels,
    // and points outside the window: the whole chart answers.
    let corners = [
        [window.x, window.y],
        [window.x + window.width - 1, window.y],
        [window.x, window.y + window.height - 1],
        [window.x + window.width - 1, window.y + window.height - 1],
        [window.x + window.width / 2, window.y + window.height / 2],
        [10, 10],
        [630, 470],
    ];
    let mut hits = 0;
    for [x, y] in corners {
        let local = [(x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale];
        let want = reference.pick(local).unwrap().resolve_blocking().unwrap();
        let picked = frame.pick(local).unwrap().resolve_blocking().unwrap();
        assert_eq!(picked, want, "pick at ({x}, {y})");
        hits += usize::from(want.is_some());
    }
    assert!(hits >= 1, "a corner lies on a slice");
    let title = frame.decoration(&model::DecorationId::ChartTitle).unwrap();
    assert_eq!(
        frame.decoration_bounds(&c, title),
        reference.decoration_bounds(
            &c,
            reference
                .decoration(&model::DecorationId::ChartTitle)
                .unwrap()
        )
    );
}

/// The frame of a window is cached like the whole chart's: the same
/// window returns the same frame, another window a new one, and a window
/// of the whole chart is the frame `prepare` returns.
#[test]
fn a_window_is_part_of_the_frame_cache() {
    let mut r = cache(None);
    let c = chart();
    let window = Rect {
        x: 20,
        y: 20,
        width: 200,
        height: 100,
    };
    let none = crate::layout::SnapGuides::NONE;
    let a = r.prepare_visible(&c, SIZE, 1.0, window, none).unwrap();
    let b = r.prepare_visible(&c, SIZE, 1.0, window, none).unwrap();
    assert!(Arc::ptr_eq(&a, &b));
    let moved = Rect { x: 22, ..window };
    let c2 = r.prepare_visible(&c, SIZE, 1.0, moved, none).unwrap();
    assert!(!Arc::ptr_eq(&a, &c2));
    let full = r.prepare(&c, SIZE, 1.0).unwrap();
    let whole = Rect {
        x: 0,
        y: 0,
        width: 320,
        height: 240,
    };
    assert_eq!(full.window(), whole);
    let same = r.prepare_visible(&c, SIZE, 1.0, whole, none).unwrap();
    assert!(Arc::ptr_eq(&full, &same));
    // Nothing outside the frame's window is drawn: the clear colour.
    let drawn = a.window();
    assert!(window.within(&drawn));
    let target = (320, 240);
    let rgba = r
        .render_rgba_blocking(target, CLEAR, |pass| {
            a.draw_in(pass, target, whole).unwrap();
        })
        .unwrap()
        .rgba;
    for y in 0..240 {
        for x in 0..320 {
            let inside = (drawn.x..drawn.x + drawn.width).contains(&x)
                && (drawn.y..drawn.y + drawn.height).contains(&y);
            if !inside {
                assert_eq!(px(&rgba, 320, x, y), CLEAR_RGBA8, "outside ({x}, {y})");
            }
        }
    }
    assert_ne!(px(&rgba, 320, 100, 60), CLEAR_RGBA8, "inside");
}

/// A hovered slice's inside label, lifted by the shader, reads its glyphs
/// from the rows below: a window whose bottom edge cuts the label still
/// draws it as the whole chart does, because the window takes the rows the
/// lift reads (#615).
#[test]
fn a_lifted_inside_label_at_the_windows_edge_draws_whole() {
    let mut r = cache(None);
    let mut c = RadialChart::new()
        .with_slices(vec![
            RadialSlice::new("Alpha", 40.0, crate::Color::new(1.0, 0.0, 0.0, 1.0)),
            RadialSlice::new("Beta", 60.0, crate::Color::new(0.0, 0.0, 1.0, 1.0)),
        ])
        .with_labels(RadialLabels::Inside)
        .with_style(
            RadialStyle::new()
                .with_tilt_degrees(50.0)
                .with_hover_lift(0.15),
        );
    c.format_labels();
    lifted_label_matches(&mut r, &c);
    // A slice that lifts by its own style, on a chart that cannot.
    c.style = c.style.clone().with_hover_lift(0.0);
    c.slices[0].style = Some(
        RadialStyle::new()
            .with_tilt_degrees(50.0)
            .with_hover_lift(0.15),
    );
    lifted_label_matches(&mut r, &c);
}

fn lifted_label_matches(r: &mut RadialCache, c: &RadialChart) {
    let mut c = c.clone();
    c.interaction.hovered = Some(RadialTarget { group: 0, index: 0 });
    c.interaction.hover_progress = 1.0;
    for scale in [1.0, 2.0] {
        let frame = r.prepare(&c, SIZE, scale).unwrap();
        let (w, h) = frame.size();
        let full = r
            .render_rgba_blocking((w, h), CLEAR, |pass| frame.draw(pass))
            .unwrap()
            .rgba;
        let label = frame
            .decoration(&model::DecorationId::RadialLabel(RadialTarget {
                group: 0,
                index: 0,
            }))
            .and_then(|hit| frame.decoration_bounds(&c, hit))
            .expect("the hovered slice's inside label");
        // The window's bottom edge through the middle of the label.
        let cut = ((label.y + label.height / 2.0) * scale) as u32 & !1;
        let window = Rect {
            x: 0,
            y: 0,
            width: w,
            height: cut,
        };
        let f = r
            .prepare_visible(&c, SIZE, scale, window, crate::layout::SnapGuides::NONE)
            .unwrap();
        assert!(f.window().height > cut, "the window takes the rows below");
        let (area, target) = crate::PaintTarget::new((w, cut)).place([0, 0], f.size());
        let got = r
            .render_rgba_blocking((w, cut), CLEAR, |pass| {
                f.draw_to(pass, target, area).unwrap()
            })
            .unwrap()
            .rgba;
        assert!(
            got[..] == full[..(w * cut * 4) as usize],
            "{scale}x: the window above the cut is the whole draw"
        );
    }
}

/// A windowed annotation layer answers the pointer across the whole chart,
/// as the whole chart's layer does: a host may hit-test the last frame's
/// layer after a scroll moved the shown part past its window (#615).
#[test]
fn a_windowed_annotation_layer_answers_across_the_chart() {
    let mut r = cache(None);
    let c = chart();
    for scale in [1.0, 2.0] {
        let frame = r.prepare(&c, SIZE, scale).unwrap();
        let full = r
            .prepare_frame_annotations(&frame, &c, crate::layout::SnapGuides::NONE)
            .unwrap();
        let (w, h) = frame.size();
        let hits = |layer: &crate::annotation::BoundedAnnotationFrame| {
            let map = layer.annotations();
            (0..SIZE.1)
                .step_by(2)
                .flat_map(|y| (0..SIZE.0).step_by(2).map(move |x| [x as f32, y as f32]))
                .map(|at| {
                    map.hit_test(at)
                        .and_then(|id| map.element(id))
                        .map(|e| e.index)
                })
                .collect::<Vec<_>>()
        };
        let want = hits(&full);
        assert!(
            want.iter().any(Option::is_some),
            "the fixture's arrow answers"
        );
        for window in [
            Rect {
                x: 0,
                y: 0,
                width: 64,
                height: 64,
            },
            Rect {
                x: w - 64,
                y: h - 64,
                width: 64,
                height: 64,
            },
        ] {
            let f = r
                .prepare_visible(&c, SIZE, scale, window, crate::layout::SnapGuides::NONE)
                .unwrap();
            let layer = r
                .prepare_frame_annotations(&f, &c, crate::layout::SnapGuides::NONE)
                .unwrap();
            assert!(hits(&layer) == want, "{scale}x {window:?}");
        }
    }
}

/// The image of `frame` and its annotation layer drawn into `target` with
/// the chart's area at the target's corner, by the target's own offset.
fn drawn_to(
    r: &RadialCache,
    frame: &RadialFrame,
    layer: &crate::annotation::BoundedAnnotationFrame,
    target: crate::PaintTarget,
) -> Vec<u8> {
    let area = Rect {
        x: 0,
        y: 0,
        width: frame.size().0,
        height: frame.size().1,
    };
    r.render_rgba_blocking(target.size(), CLEAR, |pass| {
        frame.draw_to(pass, target, area).unwrap();
        layer.draw_overlay_to(pass, target, area).unwrap();
    })
    .unwrap()
    .rgba
}

/// On a browser that refuses viewports past the attachment (#987), a frame
/// and its annotation layer are drawn offscreen at their prepare, and a
/// draw pastes the part on the target: the chart keeps its place and size
/// and is cut by the target and the clip, as the direct draw is (rule 11),
/// within the rounding of one 8-bit store (both blend premultiplied). The
/// placements are at even offsets, where the GPU pairs pixels for
/// derivatives as the direct draw does; an odd one moves antialiasing only
/// (`an_offscreen_chart_is_cut_where_the_target_cuts_it`). A window of the
/// chart is drawn offscreen at its own size, and a frame drawn directly
/// before the renderer began to draw offscreen is drawn again.
#[test]
fn an_offscreen_radial_frame_is_cut_where_the_target_cuts_it() {
    let mut r = cache(None);
    let c = chart();
    let device = r.gpu.device().clone();
    let blit =
        crate::renderer::OffscreenBlit::new(&device, None, wgpu::TextureFormat::Rgba8Unorm, 1);
    let clip = Rect {
        x: 30,
        y: 20,
        width: 200,
        height: 150,
    };
    for scale in [1.0, 2.0] {
        let (w, h) = (
            (SIZE.0 as f32 * scale) as u32,
            (SIZE.1 as f32 * scale) as u32,
        );
        let placements = [
            crate::PaintTarget::new((w, h)),
            crate::PaintTarget::new((w, h)).with_offset([-40, -26]),
            crate::PaintTarget::new((w, h)).with_offset([60, 30]),
            crate::PaintTarget::new((w - 100, h - 60)).with_offset([-16, 10]),
            crate::PaintTarget::new((w, h))
                .with_offset([-16, 10])
                .with_clip(clip),
        ];
        r.offscreen = None;
        let frame = r.prepare(&c, SIZE, scale).unwrap();
        let layer = r.prepare_annotations(&c, SIZE, scale).unwrap();
        assert!(!frame.drawn_offscreen() && !layer.drawn_offscreen());
        let direct: Vec<Vec<u8>> = placements
            .iter()
            .map(|&t| drawn_to(&r, &frame, &layer, t))
            .collect();
        r.offscreen = Some(blit.clone());
        let frame = r.prepare(&c, SIZE, scale).unwrap();
        let layer = r.prepare_annotations(&c, SIZE, scale).unwrap();
        assert!(
            frame.drawn_offscreen(),
            "{scale}x: the frame is drawn again"
        );
        assert!(
            layer.drawn_offscreen(),
            "{scale}x: the layer is drawn again"
        );
        for (k, (&target, want)) in placements.iter().zip(&direct).enumerate() {
            let got = drawn_to(&r, &frame, &layer, target);
            let worst = got
                .iter()
                .zip(want)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            assert!(worst <= 1, "{scale}x placement {k}: {worst} levels");
            let ink = want.chunks_exact(4).filter(|p| *p != CLEAR_RGBA8).count();
            assert!(ink > 1000, "{scale}x placement {k}: {ink} pixels of ink");
        }
        // A window is drawn offscreen at its own size, and pasted where
        // the direct draw of the window puts it.
        let window = Rect {
            x: 64,
            y: 32,
            width: 128,
            height: 96,
        };
        r.offscreen = None;
        let want = windowed(&mut r, &c, scale, window);
        r.offscreen = Some(blit.clone());
        let got = windowed(&mut r, &c, scale, window);
        let worst = got
            .iter()
            .zip(&want)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 1, "{scale}x window: {worst} levels");
    }
}

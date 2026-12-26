//! Hidden radial slices and the radial layout query (#832): a hidden slice
//! keeps its place empty and is neither drawn, labelled nor picked, and
//! `RadialChartRef::layout` answers where the frame draws the circle and
//! the labels.
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::radial_renderer as renderer;
use renderer::{
    Color, DecorationId, RadialChart, RadialFrame, RadialKind, RadialLabels, RadialOutline,
    RadialSlice, RadialSplit, RadialStyle, RadialTarget, RasterImage,
};
use std::sync::Arc;

// The tests share the GPU and the font registry with each other.
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

const RED: [u8; 3] = [230, 30, 30];
const GREEN: [u8; 3] = [30, 200, 60];
const BLUE: [u8; 3] = [30, 60, 230];
const SIZE: (u32, u32) = (360, 300);

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

/// A flat pie of three slices, the middle one green, with `labels`.
fn chart(labels: RadialLabels) -> RadialChart {
    let mut c = RadialChart::new()
        .with_labels(labels)
        .with_slices(vec![
            RadialSlice::new("Alpha", 25.0, rgb(RED)),
            RadialSlice::new("Beta", 25.0, rgb(GREEN)),
            RadialSlice::new("Gamma", 50.0, rgb(BLUE)),
        ])
        .with_style(
            RadialStyle::new()
                .with_outline(RadialOutline::default())
                .with_tilt_degrees(0.0),
        );
    c.format_labels();
    c
}

fn export(r: &mut harness::RadialHost, c: &RadialChart, scale: f32) -> RasterImage {
    r.radial_with(c)
        .export_rgba(SIZE, renderer::ExportOptions::document(scale))
        .block_on()
        .unwrap()
}

fn near(p: &[u8], c: [u8; 3]) -> bool {
    (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 6)
}

fn count(img: &RasterImage, c: [u8; 3]) -> usize {
    img.rgba.chunks_exact(4).filter(|p| near(p, c)).count()
}

/// The logical position of the first pixel of colour `c`, at its centre.
fn find(img: &RasterImage, c: [u8; 3], scale: f32) -> [f32; 2] {
    let at = img
        .rgba
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, p)| near(p, c))
        .map(|(i, _)| i)
        .nth(200)
        .expect("the colour is drawn");
    let w = img.width as usize;
    [
        ((at % w) as f32 + 0.5) / scale,
        ((at / w) as f32 + 0.5) / scale,
    ]
}

fn pixel(img: &RasterImage, p: [f32; 2], scale: f32) -> [u8; 4] {
    let (x, y) = ((p[0] * scale) as usize, (p[1] * scale) as usize);
    let i = (y * img.width as usize + x) * 4;
    img.rgba[i..i + 4].try_into().unwrap()
}

fn pick(frame: &Arc<RadialFrame>, p: [f32; 2]) -> Option<RadialTarget> {
    frame.pick(p).unwrap().resolve().block_on().unwrap()
}

/// A hidden slice keeps its angle: the other slices draw exactly where they
/// drew, and its own place shows the background, at 1x and 2x.
#[test]
fn a_hidden_slice_keeps_its_place_empty_at_1x_and_2x() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    for scale in [1.0f32, 2.0] {
        let shown = chart(RadialLabels::None);
        let mut hidden = shown.clone();
        hidden.slices[1].visible = false;
        let before = export(&mut r, &shown, scale);
        let after = export(&mut r, &hidden, scale);
        let green = find(&before, GREEN, scale);
        assert!(count(&before, GREEN) > 1000, "{scale}x");
        assert_eq!(count(&after, GREEN), 0, "{scale}x");
        // Nothing else moves: a pixel that changed is the green slice's or
        // on its antialiased edge, within two pixels of it.
        let (w, h) = (before.width as i64, before.height as i64);
        let was_green = |x: i64, y: i64| {
            x >= 0
                && y >= 0
                && x < w
                && y < h
                && before.rgba[((y * w + x) * 4) as usize..][..3]
                    .iter()
                    .zip(GREEN)
                    .all(|(a, b)| (*a as i32 - b as i32).abs() <= 60)
        };
        for (i, (a, b)) in before
            .rgba
            .chunks_exact(4)
            .zip(after.rgba.chunks_exact(4))
            .enumerate()
        {
            if a != b {
                let (x, y) = (i as i64 % w, i as i64 / w);
                let edge = (-2..=2).any(|dy| (-2..=2).any(|dx| was_green(x + dx, y + dy)));
                assert!(edge, "pixel ({x}, {y}) changed at {scale}x: {a:?} -> {b:?}");
            }
        }
        assert_eq!(
            pixel(&after, green, scale),
            pixel(&after, [2.0, 2.0], scale),
            "the hidden slice's place is the background at {scale}x"
        );
    }
}

/// A hidden slice is not picked and the step passes over it; hiding it
/// in the stored document invalidates the cached frame.
#[test]
fn a_hidden_slice_is_not_picked_and_an_edit_redraws() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let c = chart(RadialLabels::None);
    let image = export(&mut r, &c, 1.0);
    let (green, blue) = (find(&image, GREEN, 1.0), find(&image, BLUE, 1.0));
    let shown = r.radial_with(&c).prepare(SIZE, 1.0).unwrap();
    assert_eq!(pick(&shown, green), Some(RadialTarget::main(1)));
    let mut radial = r.radial();
    radial.edit_chart(|c| c.slices[1].visible = false).unwrap();
    let hidden = radial.prepare(SIZE, 1.0).unwrap();
    assert!(!Arc::ptr_eq(&shown, &hidden));
    assert_eq!(pick(&hidden, green), None);
    assert_eq!(pick(&hidden, blue), Some(RadialTarget::main(2)));
    let mut c = radial.chart().unwrap().clone();
    c.step_selection(false);
    c.step_selection(false);
    assert_eq!(c.interaction.selected, Some(RadialTarget::main(2)));
    // The selection on the next slice draws on a frame without the hidden
    // one.
    radial.set_chart(c).unwrap();
    radial.prepare(SIZE, 2.0).unwrap();
}

/// The layout answers what the frame draws: the labels' bounds are the
/// frame's decoration bounds (a hidden slice has none), a drag moves them,
/// and the circle's centre and radii fall on the drawn edges.
#[test]
fn the_layout_is_the_drawn_layout() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart(RadialLabels::Outside);
    c.kind = RadialKind::Donut { inner_radius: 0.5 };
    c.slices[1].visible = false;
    let frame = r.radial_with(&c).prepare(SIZE, 1.0).unwrap();
    let layout = r.radial_chart_ref(r.id).unwrap().layout(SIZE).unwrap();
    let targets: Vec<_> = layout.labels.iter().map(|(t, _)| *t).collect();
    assert_eq!(targets, [RadialTarget::main(0), RadialTarget::main(2)]);
    for (t, rect) in &layout.labels {
        let hit = frame.decoration(&DecorationId::RadialLabel(*t)).unwrap();
        assert_eq!(frame.decoration_bounds(&c, hit), Some(*rect));
    }
    assert!(
        frame
            .decoration(&DecorationId::RadialLabel(RadialTarget::main(1)))
            .is_none()
    );
    // The circle: inside the ring just within each edge, background just
    // outside, straight up from the centre (the red slice starts there).
    let image = export(&mut r, &c, 1.0);
    let [cx, cy] = layout.center;
    let up = |radius: f32| pixel(&image, [cx, cy - radius], 1.0);
    let background = pixel(&image, [2.0, 2.0], 1.0);
    assert!(layout.outer_radius > 40.0 && layout.inner_radius > 20.0);
    assert!((layout.inner_radius / layout.outer_radius - 0.5).abs() < 1e-4);
    let inside = [up(layout.outer_radius - 3.0), up(layout.inner_radius + 3.0)];
    for p in inside {
        assert!(near(&p, RED) || near(&p, BLUE), "{p:?}");
    }
    assert_eq!(up(layout.outer_radius + 3.0), background);
    assert_eq!(up(layout.inner_radius - 3.0), background);
    // A drag of a label moves its bounds in the layout.
    let (t, rect) = layout.labels[0];
    let hit = frame.decoration(&DecorationId::RadialLabel(t)).unwrap();
    let mut moved = c.clone();
    frame.drag_decoration(&mut moved, hit, 0.0, 12.0).unwrap();
    r.radial_with(&moved);
    let after = r.radial_chart_ref(r.id).unwrap().layout(SIZE).unwrap();
    assert_eq!(after.labels[0].0, t);
    assert!((after.labels[0].1.y - rect.y - 12.0).abs() < 1e-3);
    assert_eq!(after.center, layout.center);
}

/// On a sunburst a hidden node hides its own sector only, and the layout's
/// circle is the whole circle; a split whose parent is hidden draws its
/// detail circle.
#[test]
fn a_hidden_sunburst_node_and_split_parent_draw_the_rest() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut sun = chart(RadialLabels::None);
    sun.slices[1].children = vec![RadialSlice::new("Child", 20.0, rgb(RED))];
    sun.slices[0].color = rgb([200, 200, 40]);
    let shown = export(&mut r, &sun, 1.0);
    let mut hidden = sun.clone();
    hidden.slices[1].visible = false;
    let after = export(&mut r, &hidden, 1.0);
    assert_eq!(count(&after, GREEN), 0);
    assert_eq!(count(&after, RED), count(&shown, RED));
    assert!(count(&after, RED) > 500);
    let layout = r.radial_chart_ref(r.id).unwrap().layout(SIZE).unwrap();
    let [cx, cy] = layout.center;
    // The child ring is the outer band: straight right of the centre, past
    // the green parent's start.
    let ring = |radius: f32, angle: f32| {
        pixel(
            &after,
            [cx + radius * angle.cos(), cy + radius * angle.sin()],
            1.0,
        )
    };
    let background = pixel(&after, [2.0, 2.0], 1.0);
    assert_eq!(ring(layout.outer_radius + 3.0, 0.0), background);
    assert_eq!(layout.inner_radius, 0.0);

    let mut split = chart(RadialLabels::None);
    split.split = Some(RadialSplit::new(
        1,
        vec![
            RadialSlice::new("D", 10.0, rgb(RED)),
            RadialSlice::new("E", 15.0, rgb([120, 30, 160])),
        ],
        RadialKind::Pie,
    ));
    split.slices[1].visible = false;
    split.slices[0].color = rgb([200, 200, 40]);
    let image = export(&mut r, &split, 2.0);
    assert_eq!(count(&image, GREEN), 0);
    assert!(count(&image, RED) > 1000);
}

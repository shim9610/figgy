#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{gpu, radial_renderer as renderer};
use renderer::FiggyError;
use renderer::{
    Color, Material, RadialChart, RadialError, RadialExportBackground, RadialFrame,
    RadialInteraction, RadialKind, RadialLabelFormat, RadialLabels, RadialOutline, RadialSlice,
    RadialSplit, RadialStyle, RadialTarget, RendererDevice,
};
use std::sync::Arc;
// A test may register fonts or poll the shared GPU and execute another test's
// completion callbacks. Serialize these shared resources, not production work.
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// The fixture draws without an outline (the documented outline, off):
/// the tests switch one on where they test it. The host default draws
/// white separators (#357).
fn chart() -> RadialChart {
    RadialChart::new()
        .with_labels(RadialLabels::None)
        .with_slices(vec![
            RadialSlice::new("A", 25.0, Color::new(1.0, 0.0, 0.0, 1.0)),
            RadialSlice::new("B", 75.0, Color::new(0.0, 0.0, 1.0, 1.0)),
        ])
        .with_style(RadialStyle::new().with_outline(RadialOutline::default()))
}
/// The GPU pick at `p`, resolved.
fn pick(frame: &Arc<RadialFrame>, p: [f32; 2]) -> Option<RadialTarget> {
    frame.pick(p).unwrap().resolve().block_on().unwrap()
}
fn drain(r: &mut harness::RadialHost) {
    r.end_gpu_frame();
    gpu()
        .device()
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .unwrap();
}
#[test]
fn radial_proportions_hole_zero_and_full_circle_are_correct() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    let image = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    let red = image
        .rgba
        .chunks_exact(4)
        .filter(|p| p[0] > 250 && p[1] < 5 && p[2] < 5)
        .count();
    let blue = image
        .rgba
        .chunks_exact(4)
        .filter(|p| p[2] > 250 && p[1] < 5 && p[0] < 5)
        .count();
    assert!((red as f64 / (red + blue) as f64 - 0.25).abs() < 0.005);
    c.kind = RadialKind::Donut { inner_radius: 0.5 };
    drain(&mut r);
    let ring = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    assert_eq!(
        &ring.rgba[(160 * 320 + 160) * 4..][..4],
        &[255, 255, 255, 255]
    );
    c.kind = RadialKind::Pie;
    c.start_angle_degrees = f32::MAX;
    c.slices[0].value = 0.0;
    drain(&mut r);
    let full = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    c.slices[0].explode = 0.35;
    drain(&mut r);
    let hidden = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    assert!(
        hidden.rgba == full.rgba,
        "zero-value slice changed the layout"
    );
    for y in 100..220 {
        for x in 100..220 {
            assert_eq!(
                &full.rgba[(y * 320 + x) * 4..][..4],
                &[0, 0, 255, 255],
                "full-circle wedge has a seam at {x},{y}"
            );
        }
    }
}
#[test]
fn radial_snapshot_reuse_and_each_visible_edit_updates_pixels() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.set_title_text("Radial title");
    c.labels = RadialLabels::Outside;
    c.font_size = 12.0;
    c.kind = RadialKind::Donut { inner_radius: 0.4 };
    c.style.material = Material::Ceramic;
    c.style.tilt_degrees = 25.0;
    c.style.depth = 0.18;
    c.style.texture_strength = 0.8;
    c.format_labels();
    let original = r.radial_with(&c).prepare((480, 320), 1.0).unwrap();
    let usage = r.gpu_memory_usage();
    assert!(Arc::ptr_eq(
        &original,
        &r.radial_with(&c).prepare((480, 320), 1.0).unwrap()
    ));
    assert_eq!(r.gpu_memory_usage(), usage);
    let before = r
        .radial_with(&c)
        .export_rgba((480, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap()
        .rgba;
    drain(&mut r);
    renderer::register_font_bytes(include_bytes!("../fonts/DewdropPen-Regular.otf").to_vec())
        .unwrap();
    let fonts_updated = r.radial_with(&c).prepare((480, 320), 1.0).unwrap();
    assert!(
        !Arc::ptr_eq(&original, &fonts_updated),
        "new font registration reused stale labels"
    );
    drop(fonts_updated);
    drain(&mut r);
    let edits: Vec<(&str, Box<dyn Fn(&mut RadialChart)>)> = vec![
        ("value", Box::new(|c| c.slices[0].value = 40.0)),
        (
            "color",
            Box::new(|c| c.slices[0].color = Color::from_rgb8(30, 180, 120)),
        ),
        ("explode", Box::new(|c| c.slices[0].explode = 0.18)),
        ("kind", Box::new(|c| c.kind = RadialKind::Pie)),
        ("angle", Box::new(|c| c.start_angle_degrees += 37.0)),
        ("material", Box::new(|c| c.style.material = Material::Wood)),
        ("tilt", Box::new(|c| c.style.tilt_degrees = 45.0)),
        ("depth", Box::new(|c| c.style.depth = 0.3)),
        ("bevel", Box::new(|c| c.style.bevel = 0.08)),
        ("gap", Box::new(|c| c.style.gap_degrees = 5.0)),
        ("roughness", Box::new(|c| c.style.roughness = 0.9)),
        (
            "texture strength",
            Box::new(|c| c.style.texture_strength = 0.0),
        ),
        ("texture scale", Box::new(|c| c.style.texture_scale = 3.0)),
        ("light", Box::new(|c| c.style.light = [0.8, 0.5, 0.4])),
        ("shadow", Box::new(|c| c.style.shadow = true)),
        ("title", Box::new(|c| c.set_title_text("Updated title"))),
        ("labels", Box::new(|c| c.labels = RadialLabels::None)),
        ("font", Box::new(|c| c.font_family = "Dewdrop Pen".into())),
        ("font size", Box::new(|c| c.font_size = 16.0)),
        (
            "label color",
            Box::new(|c| c.label_color = Color::from_rgb8(120, 20, 180)),
        ),
        (
            "background",
            Box::new(|c| c.background = Color::from_rgb8(236, 240, 247)),
        ),
    ];
    for (name, edit) in edits {
        let mut changed = c.clone();
        edit(&mut changed);
        // The host writes the drawn label strings after each edit.
        changed.format_labels();
        let frame = r.radial_with(&changed).prepare((480, 320), 1.0).unwrap();
        assert!(!Arc::ptr_eq(&original, &frame), "stale {name} snapshot");
        let after = r
            .radial_with(&changed)
            .export_rgba((480, 320), renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap()
            .rgba;
        assert!(before != after, "{name} did not update visible pixels");
        drop(frame);
        drain(&mut r);
    }
    let resized = r.radial_with(&c).prepare((500, 320), 1.0).unwrap();
    assert_eq!(resized.size(), (500, 320));
    let scaled = r.radial_with(&c).prepare((480, 320), 2.0).unwrap();
    assert_eq!(scaled.size(), (960, 640));
    assert!(!Arc::ptr_eq(&original, &scaled));
}
#[test]
fn radial_budget_validation_and_retirement_are_transactional() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    // The renderer's own resources (its column pool), before any radial
    // frame: what is left once every frame is released.
    let empty = r.gpu_memory_usage().total_bytes();
    let c = chart();
    let good = r.radial_with(&c).prepare((320, 320), 1.0).unwrap();
    let before = r.gpu_memory_usage();
    let mut invalid = c.clone();
    invalid.slices[0].value = f64::NAN;
    assert!(r.radial().set_chart(invalid).is_err());
    assert_eq!(r.gpu_memory_usage(), before);
    let _ = r.set_memory_budget(Some(before.total_bytes()));
    let mut edit = c.clone();
    edit.style.material = Material::Paper;
    assert!(matches!(
        r.radial_with(&edit).prepare((320, 320), 1.0),
        Err(FiggyError::Radial(RadialError::Budget { .. }))
    ));
    assert_eq!(r.gpu_memory_usage(), before);
    assert!(Arc::ptr_eq(
        &good,
        &r.radial_with(&c).prepare((320, 320), 1.0).unwrap()
    ));
    r.radial().clear_cache().unwrap();
    drop(good);
    drain(&mut r);
    assert_eq!(r.gpu_memory_usage().total_bytes(), empty);
}
/// Every renderer built from one device bundle charges one ledger and spends
/// one budget: two Cartesian renderers and one with a radial chart report the same
/// usage, both column pools included, and a budget set through one bounds a
/// pool growth in another (#160).
#[test]
fn renderers_on_one_device_bundle_share_the_ledger_and_the_budget() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let gpu = gpu();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let pool_bytes = 64 * 1024;
    let cartesian = renderer::Renderer::try_new(gpu.clone(), format, pool_bytes).unwrap();
    let alone = cartesian.gpu_memory_usage().total_bytes();
    let mut radial = harness::RadialHost::with_format(gpu.clone(), format).unwrap();
    let _frame = radial
        .radial_with(&chart())
        .prepare((320, 320), 1.0)
        .unwrap();
    let mut second = renderer::Renderer::try_new(gpu.clone(), format, pool_bytes).unwrap();

    let usage = cartesian.gpu_memory_usage();
    assert!(
        usage.total_bytes() > alone,
        "the radial frame and the second renderer are on the first one's ledger"
    );
    assert_eq!(radial.gpu_memory_usage(), usage);
    assert_eq!(second.gpu_memory_usage(), usage);
    assert!(
        usage.pool_bytes() >= 2 * pool_bytes,
        "both column pools are charged to the one ledger"
    );

    // One budget: set through the radial chart's renderer, it is the Cartesian
    // renderers' budget too, and it refuses a pool growth in the second.
    let ceiling = usage.total_bytes();
    assert_eq!(radial.set_memory_budget(Some(ceiling)), None);
    assert_eq!(cartesian.memory_budget(), Some(ceiling));
    assert_eq!(second.memory_budget(), Some(ceiling));
    let values = 32 * 1024;
    let big = (0..values).map(f64::from).collect::<Vec<_>>();
    assert!(
        second.add_column("big", &big).is_err(),
        "a growth past the shared budget is refused"
    );
    assert_eq!(second.pool().capacity(), pool_bytes);
    assert_eq!(radial.set_memory_budget(None), None);
}
#[test]
fn radial_export_formats_preserve_straight_alpha_and_png_dimensions() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = chart();
    c.background = Color::new(0.4, 0.6, 0.8, 0.5);
    for format in [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
    ] {
        let mut r = harness::RadialHost::with_format(gpu(), format).unwrap();
        let image = r
            .radial_with(&c)
            .export_rgba((320, 240), renderer::ExportOptions::document(1.5))
            .block_on()
            .unwrap();
        assert_eq!((image.width, image.height), (480, 360));
        for (actual, expected) in image.rgba[..4].iter().zip([102u8, 153, 204, 128]) {
            assert!(
                actual.abs_diff(expected) <= 2,
                "wrong straight alpha for {format:?}: {:?}",
                &image.rgba[..4]
            );
        }
        let bytes = renderer::encode_png(&image).unwrap();
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut decoded = vec![0; decoder.output_buffer_size().unwrap()];
        let info = decoder.next_frame(&mut decoded).unwrap();
        assert_eq!((info.width, info.height), (480, 360));
        assert_eq!(&decoded[..info.buffer_size()], &image.rgba);
        drain(&mut r);
    }
}
#[test]
fn radial_detail_and_all_materials_render_and_change() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = chart();
    c.labels = RadialLabels::Inside;
    c.font_size = 12.0;
    c.split = Some(RadialSplit::new(
        1,
        vec![
            RadialSlice::new("D", 25.0, Color::from_rgb8(0, 200, 150)),
            RadialSlice::new("E", 50.0, Color::from_rgb8(220, 180, 80)),
        ],
        RadialKind::Pie,
    ));
    c.format_labels();
    let mut r = renderer();
    let mut images = Vec::new();
    for material in [
        Material::Flat,
        Material::Matte,
        Material::Ceramic,
        Material::BrushedMetal,
        Material::Paper,
        Material::Wood,
        Material::SatinMetal,
        Material::Toon,
        Material::Enamel,
        Material::Hatch,
        Material::Pearl,
    ] {
        c.style.material = material;
        c.style.texture_strength = 0.8;
        c.style.tilt_degrees = 30.0;
        c.style.depth = 0.18;
        let img = r
            .radial_with(&c)
            .export_rgba((640, 400), renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap();
        assert!(
            img.rgba
                .chunks_exact(4)
                .filter(|p| p[1] > 100 && p[0] < 80 && p[2] > 30)
                .count()
                > 500,
            "detail chart disappeared"
        );
        assert!(
            images.iter().all(|old| old != &img.rgba),
            "material {material:?} not applied"
        );
        images.push(img.rgba);
        drain(&mut r);
    }
    c.split.as_mut().unwrap().children[0].value = 100.0;
    assert!(r.radial().set_chart(c).is_err());
}

#[test]
fn radial_editing_options_invalidate_pixels_but_hover_reuses_labels() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    // The renderer's own resources (its column pool), which the bound
    // below does not count.
    let empty = r.gpu_memory_usage().total_bytes();
    let mut c = chart();
    c.kind = RadialKind::Donut { inner_radius: 0.5 };
    c.labels = RadialLabels::Outside;
    c.style.material = Material::Ceramic;
    c.style.tilt_degrees = 32.0;
    c.style.depth = 0.18;
    c.style.bevel = 0.025;
    c.style.gap_degrees = 2.0;
    c.format_labels();
    let baseline = r
        .radial_with(&c)
        .export_rgba((480, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap()
        .rgba;
    drain(&mut r);
    let edits: Vec<(&str, Box<dyn Fn(&mut RadialChart)>)> = vec![
        ("outer corner", Box::new(|c| c.style.outer_corner = 0.15)),
        ("inner corner", Box::new(|c| c.style.inner_corner = 0.15)),
        (
            "rim",
            Box::new(|c| {
                c.style.outline.rim = true;
                c.style.outline.width = 3.0;
            }),
        ),
        (
            "separators",
            Box::new(|c| {
                c.style.outline.separators = true;
                c.style.outline.width = 3.0;
            }),
        ),
        ("gloss", Box::new(|c| c.style.gloss = 0.0)),
        (
            "selected",
            Box::new(|c| c.interaction.selected = Some(RadialTarget::main(0))),
        ),
        (
            "individual style",
            Box::new(|c| c.slices[0].style = Some(c.style.clone().with_material(Material::Toon))),
        ),
        (
            "individual label format",
            Box::new(|c| c.slices[0].label_format = Some(RadialLabelFormat::Value)),
        ),
        (
            "individual label placement",
            Box::new(|c| c.slices[0].labels = Some(RadialLabels::None)),
        ),
        (
            "individual label color",
            Box::new(|c| c.slices[0].label_color = Some(Color::from_rgb8(0, 150, 70))),
        ),
        (
            "label format",
            Box::new(|c| c.label_format = RadialLabelFormat::Name),
        ),
        (
            "value suffix",
            Box::new(|c| {
                c.label_format = RadialLabelFormat::NameValue;
                c.value_suffix = " kg".into();
            }),
        ),
    ];
    for (name, edit) in edits {
        let mut changed = c.clone();
        edit(&mut changed);
        changed.format_labels();
        let frame = r.radial_with(&changed).prepare((480, 320), 1.0).unwrap();
        let again = r.radial_with(&changed).prepare((480, 320), 1.0).unwrap();
        assert!(
            Arc::ptr_eq(&frame, &again),
            "identical {name} did not reuse"
        );
        assert_ne!(
            r.radial_with(&changed)
                .export_rgba((480, 320), renderer::ExportOptions::document(1.0))
                .block_on()
                .unwrap()
                .rgba,
            baseline,
            "{name}"
        );
        drop(frame);
        drop(again);
        drain(&mut r);
    }
    let rest = r.radial_with(&c).prepare((480, 320), 1.0).unwrap();
    let mut maximum = 0;
    for step in 0..40 {
        c.interaction.hovered = Some(RadialTarget::main(0));
        c.interaction.hover_progress = (step % 10) as f32 / 9.0;
        let frame = r.radial_with(&c).prepare((480, 320), 1.0).unwrap();
        assert!(rest.shares_annotations_with(&frame), "hover rebuilt labels");
        drop(frame);
        drain(&mut r);
        maximum = maximum.max(r.gpu_memory_usage().total_bytes() - empty);
    }
    assert!(
        maximum < 480 * 320 * 4 + 16_384,
        "hover leaked resources: {maximum}"
    );
    c.interaction = RadialInteraction::default();
    assert_eq!(
        r.radial_with(&c)
            .export_rgba((480, 320), renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap()
            .rgba,
        baseline
    );
}

#[test]
fn radial_picking_matches_visible_rounded_lifted_surfaces() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.kind = RadialKind::Donut { inner_radius: 0.5 };
    c.style.inner_corner = 0.12;
    c.style.outer_corner = 0.12;
    c.style.tilt_degrees = 38.0;
    c.style.depth = 0.2;
    c.style.bevel = 0.02;
    c.style.gap_degrees = 5.0;
    c.style.hover_brightness = 0.0;
    c.interaction.selected = Some(RadialTarget::main(0));
    let frame = r.radial_with(&c).prepare((320, 320), 1.0).unwrap();
    let img = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    let mut hits = [0; 2];
    for y in (10..310).step_by(3) {
        for x in (10..310).step_by(3) {
            let p = &img.rgba[(y * 320 + x) * 4..][..3];
            let expected = if p == [255, 0, 0] {
                Some(0)
            } else if p == [0, 0, 255] {
                Some(1)
            } else {
                None
            };
            if let Some(index) = expected {
                assert_eq!(
                    pick(&frame, [x as f32 + 0.5, y as f32 + 0.5]),
                    Some(RadialTarget::main(index)),
                    "wrong pick at {x},{y}"
                );
                hits[index] += 1;
            }
        }
    }
    assert!(hits.into_iter().all(|n| n > 100));
    assert_eq!(pick(&frame, [160.0, 160.0]), None, "hole must not pick");
    assert_eq!(pick(&frame, [f32::NAN, 0.0]), None);
    assert_eq!(pick(&frame, [-1.0, 0.0]), None);
    assert_eq!(pick(&frame, [320.0, 10.0]), None, "outside the canvas");
    // Color edits target the original index, including zero-value entries.
    c.slices
        .insert(0, RadialSlice::new("hidden", 0.0, Color::WHITE));
    c.interaction.selected = Some(RadialTarget::main(1));
    drain(&mut r);
    let shifted = r.radial_with(&c).prepare((320, 320), 1.0).unwrap();
    let mut found = false;
    for y in (20..300).step_by(10) {
        for x in (20..300).step_by(10) {
            if pick(&frame, [x as f32, y as f32]) == Some(RadialTarget::main(0)) {
                assert_eq!(
                    pick(&shifted, [x as f32, y as f32]),
                    Some(RadialTarget::main(1))
                );
                found = true;
            }
        }
    }
    assert!(found);
}

/// A lifted slice picks where it is drawn, and at rest where it was: the
/// hover hysteresis a host keeps the hover with.
#[test]
fn radial_pick_at_rest_finds_the_unlifted_footprint() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.style.tilt_degrees = 50.0;
    c.style.depth = 0.15;
    c.style.hover_lift = 0.25;
    c.interaction.hovered = Some(RadialTarget::main(0));
    c.interaction.hover_progress = 1.0;
    let frame = r.radial_with(&c).prepare((320, 320), 1.0).unwrap();
    let (mut lifted_only, mut rest_only) = (0, 0);
    for y in (10..310).step_by(4) {
        for x in (10..310).step_by(4) {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let (drawn, rest) = (
                pick(&frame, p),
                frame.pick_at_rest(p).unwrap().resolve().block_on().unwrap(),
            );
            let a = RadialTarget::main(0);
            lifted_only += usize::from(drawn == Some(a) && rest != Some(a));
            rest_only += usize::from(rest == Some(a) && drawn != Some(a));
        }
    }
    assert!(
        lifted_only > 10,
        "the lifted slice picks above its footprint"
    );
    assert!(
        rest_only > 10,
        "the footprint the lift uncovered picks at rest"
    );
}

/// The GPU pick and the CPU twin of its ray-march (test support) pick the
/// same slice wherever neither is on an edge between two answers: over
/// tilt, depth, bevel, gaps, rounded corners, explode, the donut hole, the
/// detail circle and the hover lift, lifted and at rest.
#[cfg(feature = "test-internals")]
#[test]
fn radial_gpu_pick_agrees_with_the_cpu_twin() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut charts = Vec::new();
    let mut flat = chart();
    flat.slices
        .push(RadialSlice::new("C", 40.0, Color::from_rgb8(30, 160, 60)));
    charts.push(flat.clone());
    let mut solid = flat.clone();
    solid.kind = RadialKind::Donut { inner_radius: 0.45 };
    solid.style = RadialStyle::three_dimensional();
    solid.style.gap_degrees = 6.0;
    solid.style.inner_corner = 0.1;
    solid.style.outer_corner = 0.1;
    solid.slices[1].explode = 0.2;
    solid.interaction.hovered = Some(RadialTarget::main(2));
    solid.interaction.hover_progress = 0.7;
    charts.push(solid.clone());
    let mut split = solid.clone();
    split.interaction = Default::default();
    split.style.tilt_degrees = 30.0;
    split.split = Some(RadialSplit::new(
        1,
        vec![
            RadialSlice::new("D", 50.0, Color::from_rgb8(200, 120, 20)),
            RadialSlice::new("E", 25.0, Color::from_rgb8(120, 20, 200)),
        ],
        RadialKind::Pie,
    ));
    split.interaction.selected = Some(RadialTarget::detail(0));
    charts.push(split);
    let (mut compared, mut edges) = (0usize, 0usize);
    for c in &charts {
        for scale in [1.0, 2.0] {
            let frame = r.radial_with(c).prepare((400, 300), scale).unwrap();
            for rest in [false, true] {
                let twin = |p: [f32; 2]| frame.cpu_twin_pick(p, rest);
                for y in (4..300).step_by(7) {
                    for x in (4..400).step_by(7) {
                        let p = [x as f32 + 0.5, y as f32 + 0.5];
                        let gpu = if rest {
                            frame.pick_at_rest(p).unwrap().resolve().block_on().unwrap()
                        } else {
                            pick(&frame, p)
                        };
                        compared += 1;
                        if gpu == twin(p) {
                            continue;
                        }
                        // f32 trigonometry differs in the last bits between the
                        // GPU and the CPU: a disagreement is allowed only where
                        // the twin's own answer changes within a pixel.
                        let edge = [[-1.0, 0.0], [1.0, 0.0], [0.0, -1.0], [0.0, 1.0]]
                            .iter()
                            .any(|d| twin([p[0] + d[0], p[1] + d[1]]) != twin(p));
                        assert!(
                            edge,
                            "GPU {gpu:?} and twin {:?} disagree off an edge at {p:?}, scale {scale}, rest {rest}",
                            twin(p)
                        );
                        edges += 1;
                    }
                }
            }
            drop(frame);
            drain(&mut r);
        }
    }
    assert!(
        edges * 200 <= compared,
        "{edges} of {compared} samples disagree on edges"
    );
}

/// `step_selection` walks every slice with a value (the main circle's, then
/// the detail circle's children) and wraps, and the picked highlight of each
/// stepped slice is drawn on that slice alone. Against the export without a
/// selection, every
/// changed pixel lies on the selected slice where it rests or where it is
/// lifted (the CPU twin of the pick, within a pixel of antialiasing), and
/// the GPU pick of the selected frame finds the slice there, at 1x and 2x.
#[cfg(feature = "test-internals")]
#[test]
fn radial_step_selection_moves_the_highlight_to_each_slice() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.kind = RadialKind::Donut { inner_radius: 0.45 };
    c.style = RadialStyle::three_dimensional();
    c.style.tilt_degrees = 40.0;
    c.style.hover_lift = 0.2;
    // A lifted slice's floor shadow falls beside its footprint.
    c.style.shadow = false;
    c.slices = vec![
        RadialSlice::new("A", 25.0, Color::from_rgb8(220, 60, 40)),
        RadialSlice::new("Z", 0.0, Color::WHITE),
        RadialSlice::new("B", 40.0, Color::from_rgb8(40, 80, 220)),
        RadialSlice::new("C", 35.0, Color::from_rgb8(40, 170, 70)),
    ];
    c.split = Some(RadialSplit::new(
        2,
        vec![
            RadialSlice::new("D", 30.0, Color::from_rgb8(200, 140, 20)),
            RadialSlice::new("E", 10.0, Color::from_rgb8(130, 30, 190)),
        ],
        RadialKind::Pie,
    ));
    let targets = [
        RadialTarget::main(0),
        RadialTarget::main(2),
        RadialTarget::main(3),
        RadialTarget::detail(0),
        RadialTarget::detail(1),
    ];
    let size = (400, 300);
    for scale in [1.0f32, 2.0] {
        c.interaction = Default::default();
        let rest = r
            .radial_with(&c)
            .export_rgba(size, renderer::ExportOptions::document(scale))
            .block_on()
            .unwrap();
        drain(&mut r);
        // Step from no selection through every target and wrap to the first.
        for expected in targets.iter().chain(&targets[..1]) {
            c.step_selection(false);
            let target = c.interaction.selected.unwrap();
            assert_eq!(target, *expected, "step order at {scale}x");
            let frame = r.radial_with(&c).prepare(size, scale).unwrap();
            let image = r
                .radial_with(&c)
                .export_rgba(size, renderer::ExportOptions::document(scale))
                .block_on()
                .unwrap();
            assert_eq!((image.width, image.height), (rest.width, rest.height));
            let on = |p: [f32; 2]| {
                frame.cpu_twin_pick(p, false) == Some(target)
                    || frame.cpu_twin_pick(p, true) == Some(target)
            };
            let step = 1.0 / scale;
            let (mut changed, mut off, mut gpu_checked) = (0usize, Vec::new(), 0usize);
            for (i, (a, b)) in rest
                .rgba
                .chunks_exact(4)
                .zip(image.rgba.chunks_exact(4))
                .enumerate()
            {
                if a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 8) {
                    continue;
                }
                changed += 1;
                let (x, y) = (i as u32 % image.width, i as u32 / image.width);
                let p = [(x as f32 + 0.5) * step, (y as f32 + 0.5) * step];
                let near = [-step, 0.0, step].iter().any(|dx| {
                    [-step, 0.0, step]
                        .iter()
                        .any(|dy| on([p[0] + dx, p[1] + dy]))
                });
                if !near {
                    off.push((x, y));
                } else if gpu_checked < 8
                    && i % 97 == 0
                    && frame.cpu_twin_pick(p, false) == Some(target)
                {
                    assert_eq!(pick(&frame, p), Some(target), "GPU pick at {p:?}");
                    gpu_checked += 1;
                }
            }
            assert!(
                changed > (200.0 * scale * scale) as usize,
                "{target:?} at {scale}x: the highlight changed only {changed} pixels"
            );
            assert!(
                off.is_empty(),
                "{target:?} at {scale}x: {} of {changed} changed pixels lie off the slice, first {:?}",
                off.len(),
                &off[..off.len().min(8)]
            );
            assert!(
                gpu_checked > 0,
                "{target:?} at {scale}x: no GPU pick sampled"
            );
            drop(frame);
            drain(&mut r);
        }
    }
}

#[test]
fn radial_rounding_changes_geometry_and_outline_is_resolution_independent() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.kind = RadialKind::Donut { inner_radius: 0.5 };
    c.style.gap_degrees = 4.0;
    let sharp = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    drain(&mut r);
    c.style.inner_corner = 0.15;
    c.style.outer_corner = 0.15;
    let rounded = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    drain(&mut r);
    let colored =
        |im: &renderer::RasterImage| im.rgba.chunks_exact(4).filter(|p| p[1] < 50).count();
    assert!(
        colored(&sharp) > colored(&rounded) + 50,
        "rounding must cut real corners"
    );
    c.style.outline = RadialOutline::new()
        .with_rim(true)
        .with_separators(true)
        .with_width(2.0);
    let one = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    drain(&mut r);
    let two = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(2.0))
        .block_on()
        .unwrap();
    drain(&mut r);
    c.style.outline.rim = false;
    c.style.outline.separators = false;
    let plain2 = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(2.0))
        .block_on()
        .unwrap();
    // Integrate coverage rather than thresholding partially antialiased pixels.
    let ink = |plain: &renderer::RasterImage, outlined: &renderer::RasterImage| -> f64 {
        plain
            .rgba
            .chunks_exact(4)
            .zip(outlined.rgba.chunks_exact(4))
            .map(|(a, b)| {
                (a[..3].iter().map(|v| f64::from(*v)).sum::<f64>()
                    - b[..3].iter().map(|v| f64::from(*v)).sum::<f64>())
                .max(0.0)
            })
            .sum()
    };
    let ratio = ink(&plain2, &two) / ink(&rounded, &one);
    assert!(
        (3.3..4.8).contains(&ratio),
        "outline scales as a physical hairline: {ratio}"
    );
}

#[test]
fn radial_secondary_controls_and_detail_edits_are_not_stale() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.labels = RadialLabels::Outside;
    c.label_format = RadialLabelFormat::NameValuePercent;
    c.slices[0].value = 25.1234;
    c.kind = RadialKind::Donut { inner_radius: 0.4 };
    c.style.material = Material::Ceramic;
    c.style.depth = 0.2;
    c.style.tilt_degrees = 35.0;
    c.style.inner_corner = 0.05;
    c.style.outer_corner = 0.05;
    c.style.outline = RadialOutline::new()
        .with_rim(true)
        .with_separators(true)
        .with_emphasis(true)
        .with_width(1.5);
    c.interaction.hovered = Some(RadialTarget::main(0));
    c.interaction.hover_progress = 0.5;
    c.format_labels();
    let before = r
        .radial_with(&c)
        .export_rgba((500, 360), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap()
        .rgba;
    drain(&mut r);
    let edits: Vec<(&str, Box<dyn Fn(&mut RadialChart)>)> = vec![
        ("decimals", Box::new(|c| c.label_decimals = 3)),
        (
            "hover progress",
            Box::new(|c| c.interaction.hover_progress = 1.0),
        ),
        ("hover lift", Box::new(|c| c.style.hover_lift = 0.2)),
        (
            "hover brightness",
            Box::new(|c| c.style.hover_brightness = 0.4),
        ),
        ("outline width", Box::new(|c| c.style.outline.width = 4.0)),
        (
            "outline color",
            Box::new(|c| c.style.outline.color = Color::from_rgb8(200, 80, 10)),
        ),
        (
            "outline opacity",
            Box::new(|c| c.style.outline.color.a = 0.1),
        ),
        (
            "per slice light",
            Box::new(|c| c.slices[0].style = Some(c.style.clone().with_light([1.0, 1.0, 0.2]))),
        ),
        (
            "per slice shadow",
            Box::new(|c| c.slices[0].style = Some(c.style.clone().with_shadow(true))),
        ),
    ];
    for (name, edit) in edits {
        let mut changed = c.clone();
        edit(&mut changed);
        changed.format_labels();
        assert_ne!(
            r.radial_with(&changed)
                .export_rgba((500, 360), renderer::ExportOptions::document(1.0))
                .block_on()
                .unwrap()
                .rgba,
            before,
            "{name}"
        );
        drain(&mut r);
    }
    c.style.material = Material::Paper;
    c.style.texture_strength = 0.8;
    let paper = r
        .radial_with(&c)
        .export_rgba((500, 360), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap()
        .rgba;
    drain(&mut r);
    c.style.texture_angle_degrees = 90.0;
    assert_ne!(
        r.radial_with(&c)
            .export_rgba((500, 360), renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap()
            .rgba,
        paper
    );
    drain(&mut r);
    c.interaction = RadialInteraction::default();
    c.labels = RadialLabels::None;
    c.split = Some(RadialSplit::new(
        1,
        vec![
            RadialSlice::new("D", 25.0, Color::from_rgb8(30, 180, 90)),
            RadialSlice::new("E", 50.0, Color::from_rgb8(240, 180, 30)),
        ],
        RadialKind::Donut { inner_radius: 0.4 },
    ));
    let original = r
        .radial_with(&c)
        .export_rgba((640, 360), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    drain(&mut r);
    c.slice_mut(RadialTarget::detail(0)).unwrap().color = Color::from_rgb8(200, 40, 200);
    let edited = r
        .radial_with(&c)
        .export_rgba((640, 360), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    for y in 0..360 {
        assert_eq!(
            &original.rgba[y * 640 * 4..(y * 640 + 300) * 4],
            &edited.rgba[y * 640 * 4..(y * 640 + 300) * 4],
            "detail color changed main chart"
        );
    }
    assert_ne!(original.rgba, edited.rgba);
}

/// A title wider than the canvas is drawn clipped by it, not refused: its
/// hit region is what the canvas shows, and it can still be dragged.
#[test]
fn radial_title_wider_than_the_canvas_is_clipped() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.set_title_text("A title that is far wider than the canvas it is drawn on");
    c.font_size = 24.0;
    let frame = r
        .radial_with(&c)
        .prepare((320, 320), 1.0)
        .expect("a wide title is clipped");
    let id = frame
        .decoration(&renderer::DecorationId::ChartTitle)
        .expect("the title is in the hit map");
    let bounds = frame
        .decoration_selection_box(&c, id)
        .unwrap()
        .rect()
        .expanded(-renderer::select::SELECTION_PADDING);
    assert!(
        bounds.x >= 0.0 && bounds.x + bounds.width <= 320.0 && bounds.width > 300.0,
        "{bounds:?}"
    );
    assert_eq!(frame.decoration_at(&c, [2.0, bounds.y + 4.0]), Some(id));
    assert_eq!(frame.decoration_at(&c, [-1.0, bounds.y + 4.0]), None);
    let image = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    let ink = |columns: std::ops::Range<usize>| {
        (0..60).any(|y| {
            columns.clone().any(|x| {
                image.rgba[(y * 320 + x) * 4..][..3]
                    .iter()
                    .any(|&v| v < 128)
            })
        })
    };
    assert!(ink(0..8) && ink(312..320), "the title runs off both edges");
    let mut moved = c.clone();
    assert_eq!(
        frame.drag_decoration(&mut moved, id, 0.0, 6.0),
        Some(renderer::layout::NudgeResult::Moved)
    );
    assert_eq!(
        frame.drag_decoration(&mut moved, id, 6.0, 0.0),
        Some(renderer::layout::NudgeResult::Rejected(
            renderer::layout::NudgeReject::OutOfBounds
        )),
        "the clipped title already fills the canvas width"
    );
    assert!(r.radial_with(&moved).prepare((320, 320), 1.0).is_ok());
}

/// The renderer draws `RadialSlice::text` and formats nothing: a slice whose
/// text is another slice's formatted string draws exactly what that slice
/// draws, and a shown label without text is refused.
#[test]
fn radial_labels_draw_the_slice_text() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut named = chart();
    named.labels = RadialLabels::Outside;
    named.label_format = RadialLabelFormat::Name;
    named.slices[0].label = "Zed".into();
    named.format_labels();
    assert_eq!(named.slices[0].text.as_deref(), Some("Zed"));
    let expected = r
        .radial_with(&named)
        .export_rgba((480, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap()
        .rgba;
    drain(&mut r);
    let mut custom = named.clone();
    custom.slices[0].label = "A".into();
    custom.label_format = RadialLabelFormat::NameValuePercent;
    // The name and format no longer produce "Zed"; the stored text does.
    assert_eq!(custom.slices[0].text.as_deref(), Some("Zed"));
    assert_eq!(
        r.radial_with(&custom)
            .export_rgba((480, 320), renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap()
            .rgba,
        expected
    );
    drain(&mut r);
    custom.slices[0].text = Some("Custom\ntwo lines".into());
    assert_ne!(
        r.radial_with(&custom)
            .export_rgba((480, 320), renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap()
            .rgba,
        expected
    );
    drain(&mut r);
    custom.slices[1].text = None;
    let refused = r.radial_with(&custom).prepare((480, 320), 1.0).err();
    assert!(
        refused.is_some_and(|e| e.to_string().contains("format_labels")),
        "a shown label without text must be refused"
    );
    custom.slices[1].labels = Some(RadialLabels::None);
    assert!(r.radial_with(&custom).prepare((480, 320), 1.0).is_ok());
}

// Exhaustive destructuring makes future SSOT additions require an explicit review
// of the editing/reuse/pixel contract above (no `..` silently accepting fields).
#[test]
fn radial_ssot_fields_are_explicit() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let model::internal::fields::RadialChartFields {
        decorations: _,
        chart_title: _,
        // Layer foundation: `active_layer` only routes interaction and never
        // changes pixels; `annotations` is the container the annotation layer
        // fills later. `frame_key` strips both before the frame and label
        // raster cache comparisons, so editing either reuses the cached frame
        // (covered by the empty-layer cases of `family_contract!` and
        // `family_routing!` in annotation_layer).
        active_layer: _,
        annotations: _,
        slices: _,
        kind: _,
        start_angle_degrees: _,
        split: _,
        style: _,
        labels: _,
        label_format: _,
        label_decimals: _,
        value_suffix: _,
        interaction: _,
        font_family: _,
        font_size: _,
        label_color: _,
        background: _,
        // Moves inner-ring labels too small to read outside (#357); part of
        // the frame key, so an edit redraws the frame.
        inner_label_fallback: _,
        legend: _,
    } = model::internal::fields::radial_chart(&RadialChart::default());
    // Independent title fields are covered by the three CPU layout/pixel tests.
    // `ChartTitleOptions` is sealed (#551): a new field fails to compile in
    // `ssot_invalidation_tests`, whose `internal::fields` view of it is
    // exhaustive, and the review belongs there. The rich text stays exhaustive
    // through its own view.
    // The offsets and `top_margin` must be 0 on a radial chart (its
    // position is in `decorations`); validation enforces it.
    let title =
        renderer::config::ChartTitleOptions::from_legacy_plain("Title", "", 16., Color::BLACK);
    let renderer::config::ChartTitleOptions {
        visible: _,
        offset_x: _,
        offset_y: _,
        top_margin: _,
        text,
        ..
    } = &title;
    let model::internal::fields::RichTextFields {
        segments: _,
        color: _,
        font_size: _,
        font: _,
        align: _,
        line_height_em: _,
    } = model::internal::fields::rich_text(text);
    let model::internal::fields::RadialStyleFields {
        material: _,
        tilt_degrees: _,
        depth: _,
        bevel: _,
        gap_degrees: _,
        roughness: _,
        texture_strength: _,
        texture_scale: _,
        light: _,
        shadow: _,
        inner_corner: _,
        outer_corner: _,
        outline: _,
        hover_lift: _,
        hover_brightness: _,
        gloss: _,
        texture_angle_degrees: _,
        // GPU appearance (#790): the sector record, rebuilt on every
        // prepare; not on the label raster (`label_raster_key`).
        pattern: _,
    } = model::internal::fields::radial_style(&RadialStyle::default());
    let model::internal::fields::RadialSliceFields {
        label: _,
        value: _,
        color: _,
        explode: _,
        style: _,
        labels: _,
        label_format: _,
        label_color: _,
        text: _,
        text_generated: _,
        children: _,
        visible: _,
    } = model::internal::fields::radial_slice(&RadialSlice::new("A", 1.0, Color::WHITE));
    let model::internal::fields::RadialOutlineFields {
        rim: _,
        separators: _,
        emphasis: _,
        width: _,
        color: _,
    } = model::internal::fields::radial_outline(&RadialOutline::default());
    let model::internal::fields::RadialInteractionFields {
        hovered: _,
        selected: _,
        hover_progress: _,
    } = model::internal::fields::radial_interaction(&RadialInteraction::default());
}

#[test]
fn radial_inside_labels_follow_lift_without_raster_reallocation() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = RadialChart::new()
        .with_background(Color::new(0.0, 0.0, 0.0, 1.0))
        .with_labels(RadialLabels::Inside)
        .with_label_format(RadialLabelFormat::Name)
        .with_slices(vec![RadialSlice::new(
            "AAA",
            100.0,
            Color::from_rgb8(10, 30, 100),
        )]);
    c.style.tilt_degrees = 40.0;
    c.style.depth = 0.1;
    c.style.hover_lift = 0.15;
    c.style.hover_brightness = 0.0;
    c.format_labels();
    let rest = r.radial_with(&c).prepare((320, 320), 1.0).unwrap();
    let a = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    drain(&mut r);
    c.interaction.selected = Some(RadialTarget::main(0));
    let lifted = r.radial_with(&c).prepare((320, 320), 1.0).unwrap();
    assert!(rest.shares_annotations_with(&lifted));
    let b = r
        .radial_with(&c)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    let centroid = |im: &renderer::RasterImage| {
        let mut count = 0.0;
        let mut y = 0.0;
        for (i, p) in im.rgba.chunks_exact(4).enumerate() {
            let ink = f64::from(p[0].saturating_sub(15));
            count += ink;
            y += ink * (i / im.width as usize) as f64;
        }
        (y / count, count)
    };
    let (ay, ac) = centroid(&a);
    let (by, bc) = centroid(&b);
    assert!(
        ay - by > 8.0,
        "inside text did not move with slice: {ay} -> {by}"
    );
    assert!(
        (bc / ac - 1.0).abs() < 0.06,
        "glyphs duplicated or lost: {ac} -> {bc}"
    );
}

#[test]
fn radial_paper_wall_grain_varies_with_height_instead_of_extruding_stripes() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = RadialChart::new()
        .with_labels(RadialLabels::None)
        .with_kind(RadialKind::Donut { inner_radius: 0.45 })
        .with_slices(vec![RadialSlice::new(
            "Paper",
            100.0,
            Color::from_rgb8(180, 180, 180),
        )]);
    c.style = RadialStyle::new()
        .with_material(Material::Paper)
        .with_depth(0.4)
        .with_tilt_degrees(55.0)
        .with_bevel(0.0)
        .with_texture_strength(1.0)
        .with_shadow(false)
        .with_hover_lift(0.0);
    let plain = {
        let mut plain = c.clone();
        plain.style.texture_strength = 0.0;
        r.radial_with(&plain)
            .export_rgba((512, 512), renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap()
    };
    drain(&mut r);
    let grain = r
        .radial_with(&c)
        .export_rgba((512, 512), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    // Locate the front cylindrical wall from the silhouette, then measure ONLY
    // the texture residual against an otherwise identical untextured render.
    // At fixed x the cylinder's x/y and normal are constant; height is different.
    let x = 256usize;
    let bottom = (0..512)
        .rev()
        .find(|&y| plain.rgba[(y * 512 + x) * 4] < 230)
        .unwrap();
    let mut horizontal = 0.0;
    let mut vertical = 0.0;
    let mut n = 0;
    let residual = |x: usize, y: usize| -> f64 {
        let i = (y * 512 + x) * 4;
        f64::from(grain.rgba[i]) - f64::from(plain.rgba[i])
    };
    for y in bottom - 36..bottom - 10 {
        for x in 246..266 {
            let p = residual(x, y);
            horizontal += (p - residual(x + 1, y)).powi(2);
            vertical += (p - residual(x, y + 1)).powi(2);
            n += 1;
        }
    }
    assert!(
        horizontal > 1.0,
        "paper grain was removed instead of corrected"
    );
    assert!(
        vertical > horizontal * 0.12,
        "height-invariant paper stripes: horizontal={horizontal}, vertical={vertical}"
    );
    assert!(
        vertical / (n as f64) > 0.05,
        "no visible grain along wall height"
    );
}

fn save_surface_probe(name: &str, image: &renderer::RasterImage) {
    if let Ok(dir) = std::env::var("FIGGY_INTERACTION_ARTIFACTS") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            format!("{dir}/{name}.png"),
            renderer::encode_png(image).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn radial_raised_rims_include_visible_top_wall_creases() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    for (hole, bevel, tilt, scale) in [(0.0, 0.0, 35.0, 1.0), (0.45, 0.04, 55.0, 2.0)] {
        let mut c = RadialChart::new()
            .with_labels(RadialLabels::None)
            .with_kind(if hole == 0.0 {
                RadialKind::Pie
            } else {
                RadialKind::Donut { inner_radius: hole }
            })
            .with_slices(vec![RadialSlice::new(
                "Surface",
                1.0,
                Color::from_rgb8(180, 180, 180),
            )])
            .with_style(
                RadialStyle::new()
                    .with_depth(0.3)
                    .with_tilt_degrees(tilt)
                    .with_bevel(bevel)
                    .with_hover_lift(0.0)
                    .with_outline(
                        RadialOutline::new()
                            .with_width(2.0)
                            .with_color(Color::BLACK),
                    ),
            );
        let plain = r
            .radial_with(&c)
            .export_rgba((384, 320), renderer::ExportOptions::document(scale))
            .block_on()
            .unwrap();
        drain(&mut r);
        c.style.outline.rim = true;
        let outlined = r
            .radial_with(&c)
            .export_rgba((384, 320), renderer::ExportOptions::document(scale))
            .block_on()
            .unwrap();
        save_surface_probe(
            if hole == 0.0 {
                "raised-pie-rim"
            } else {
                "raised-donut-rim"
            },
            &outlined,
        );
        drain(&mut r);
        // Derive the cylinder's extent from untextured pixels, independently of
        // the shader's outline implementation. Its silhouette is symmetric
        // about the projection of the solid's mid-height.
        let (mut x0, mut x1, mut y0, mut y1) = (plain.width, 0, plain.height, 0);
        for y in 0..plain.height {
            for x in 0..plain.width {
                if plain.rgba[((y * plain.width + x) * 4) as usize] < 220 {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
        }
        let radius = (x1 - x0 + 1) as f32 * 0.5;
        let cx = (x0 + x1 + 1) as f32 * 0.5;
        let cy = (y0 + y1 + 1) as f32 * 0.5;
        let angle = tilt.to_radians();
        let inset = bevel * (1.0 - std::f32::consts::FRAC_1_SQRT_2);
        let mut probes = vec![
            (1.0 - inset, 45.0_f32),
            (1.0 - inset, 90.0),
            (1.0 - inset, 135.0),
        ];
        if hole > 0.0 {
            probes.extend([
                (hole + inset, 225.0),
                (hole + inset, 270.0),
                (hole + inset, 315.0),
            ]);
        }
        for (radial, theta) in probes {
            let theta = theta.to_radians();
            let x = cx + radius * radial * theta.cos();
            let y = cy
                + radius
                    * (radial * theta.sin() * angle.cos()
                        - (c.style.depth * 0.5 - inset) * angle.sin());
            let pad = (3.0 * scale).ceil() as i32;
            let mut strongest_ink = 0;
            for dy in -pad..=pad {
                for dx in -pad..=pad {
                    let i = (((y as i32 + dy) as u32 * plain.width + (x as i32 + dx) as u32) * 4)
                        as usize;
                    strongest_ink =
                        strongest_ink.max(plain.rgba[i].saturating_sub(outlined.rgba[i]));
                }
            }
            assert!(
                strongest_ink > 100,
                "missing visible top/wall crease: hole={hole}, bevel={bevel}, tilt={tilt}, scale={scale}, theta={theta}, ink={strongest_ink}"
            );
        }
        // A full circle has no slice separator; that switch must not turn rims on.
        c.style.outline.rim = false;
        c.style.outline.separators = true;
        assert_eq!(
            r.radial_with(&c)
                .export_rgba((384, 320), renderer::ExportOptions::document(scale))
                .block_on()
                .unwrap()
                .rgba,
            plain.rgba
        );
        drain(&mut r);
        c.style.outline.rim = true;
        c.style.outline.width = 0.0;
        assert_eq!(
            r.radial_with(&c)
                .export_rgba((384, 320), renderer::ExportOptions::document(scale))
                .block_on()
                .unwrap()
                .rgba,
            plain.rgba
        );
        drain(&mut r);
    }
}

#[test]
fn radial_wood_is_matte_irregular_surface_grain_not_bands_or_wall_stripes() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = RadialChart::new()
        .with_labels(RadialLabels::None)
        .with_slices(vec![RadialSlice::new(
            "Plywood",
            1.0,
            Color::from_rgb8(180, 180, 180),
        )])
        .with_style(
            RadialStyle::new()
                .with_material(Material::Wood)
                .with_depth(0.4)
                .with_tilt_degrees(55.0)
                .with_bevel(0.0)
                .with_texture_strength(0.0)
                .with_shadow(false)
                .with_hover_lift(0.0),
        );
    let plain = r
        .radial_with(&c)
        .export_rgba((512, 512), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    drain(&mut r);
    c.style.texture_strength = 1.0;
    let grain = r
        .radial_with(&c)
        .export_rgba((512, 512), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    save_surface_probe("plywood-surface", &grain);
    let residual = |x: usize, y: usize| -> f64 {
        let i = (y * 512 + x) * 4;
        f64::from(grain.rgba[i]) - f64::from(plain.rgba[i])
    };
    let bottom = (0..512)
        .rev()
        .find(|&y| plain.rgba[(y * 512 + 256) * 4] < 230)
        .unwrap();
    let (mut horizontal, mut vertical) = (0.0, 0.0);
    for y in bottom - 36..bottom - 10 {
        for x in 236..276 {
            horizontal += (residual(x, y) - residual(x + 1, y)).powi(2);
            vertical += (residual(x, y) - residual(x, y + 1)).powi(2);
        }
    }
    assert!(horizontal > 10.0, "wood texture disappeared");
    assert!(
        vertical > horizontal * 0.2,
        "wood repeats top-plane stripes down the wall: horizontal={horizontal}, vertical={vertical}"
    );
    // Wide, high-contrast annual-ring bands are not an unpatterned plywood
    // surface. Bound texture contrast on a face whose untextured color is flat.
    let mut energy = 0.0;
    for y in 188..228 {
        for x in 188..324 {
            energy += residual(x, y).powi(2);
        }
    }
    let rms = (energy / (40.0 * 136.0)).sqrt();
    assert!(
        (0.5..12.0).contains(&rms),
        "surface grain absent or dominated by bands: rms={rms}"
    );
    drain(&mut r);
}

#[path = "support/radial_export.rs"]
mod radial_export;
#[test]
fn radial_png_preserves_hover_progress_and_persistent_selection() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    test_gpu::block_on(radial_export::check(gpu()));
}
/// RADIAL_CHART_VALIDATED (#152): the layout reads a validated chart only.
/// A split naming a slice at or past the chart's slices is refused as
/// invalid when it would enter the renderer's document (#512): by the
/// registration, `set_chart` and `edit_chart`, before anything is laid out.
/// The stored document stays the valid one, which `prepare` and every
/// export (PNG at 1x and 2x, SVG, PDF) still draw.
#[test]
fn a_split_past_the_slices_is_refused_by_prepare_and_every_export() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let size = (400, 300);
    let valid = chart();
    r.radial().set_chart(valid.clone()).unwrap();
    let invalid = |e: &FiggyError| matches!(e, FiggyError::Radial(RadialError::Invalid(_)));
    for slice_index in [chart().slices.len(), usize::MAX] {
        let mut c = chart();
        c.labels = RadialLabels::Outside;
        c.split = Some(RadialSplit::new(
            slice_index,
            vec![RadialSlice::new("D", 25.0, Color::from_rgb8(0, 200, 150))],
            RadialKind::Pie,
        ));
        c.format_labels();
        let context = format!("split.slice_index {slice_index}");
        assert!(
            invalid(&r.register_radial_chart(c.clone()).unwrap_err()),
            "{context}"
        );
        assert!(
            invalid(&r.radial().set_chart(c.clone()).unwrap_err()),
            "{context}"
        );
        let split = c.split.clone();
        assert!(
            invalid(
                &r.radial()
                    .edit_chart(|chart| chart.split = split)
                    .unwrap_err()
            ),
            "{context}"
        );
        assert_eq!(r.radial_chart_ref(r.id).unwrap().chart(), &valid);
        for scale in [1.0, 2.0] {
            r.radial().prepare(size, scale).unwrap();
            r.radial()
                .export_rgba(size, renderer::ExportOptions::document(scale))
                .block_on()
                .unwrap();
        }
        r.radial()
            .export_svg(size, renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap();
        r.radial()
            .export_pdf(size, renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap();
    }
    drain(&mut r);
}

/// The Flat fast path (#41): a level, unlit Flat chart shades a pixel once,
/// its ink included, with analytic coverage at an edge. An outline with a
/// fully transparent colour changes no pixel, on that path as on the sampled
/// one, so both exports must match byte for byte: pies and donuts, many
/// slices, gaps, rounded corners, explode, hover lift, moving inside labels
/// and a detail chart, at 1x and 2x. The comparison of the fast path with the
/// 2 x 2 samples it replaces at edges is the unit test
/// `analytic_flat_edges_stay_within_the_pinned_difference` (`radial.rs`),
/// over these same cases.
#[test]
fn a_flat_chart_draws_the_same_pixels_as_its_sampled_path() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let palette = [
        Color::from_rgb8(217, 76, 64),
        Color::from_rgb8(64, 128, 217),
        Color::from_rgb8(76, 178, 89),
        Color::from_rgb8(242, 204, 51),
    ];
    let slices = |n: usize| -> Vec<RadialSlice> {
        (0..n)
            .map(|i| RadialSlice::new(format!("S{i}"), 1.0 + (i * 7 % 5) as f64, palette[i % 4]))
            .collect()
    };
    let donut = RadialKind::Donut { inner_radius: 0.55 };
    let mut cases = Vec::new();
    for (n, kind) in [
        (1, RadialKind::Pie),
        (3, RadialKind::Pie),
        (12, donut),
        (40, donut),
    ] {
        let mut c = chart();
        c.kind = kind;
        c.slices = slices(n);
        cases.push(c);
    }
    let mut c = chart();
    c.kind = donut;
    c.slices = slices(5);
    c.style.gap_degrees = 3.0;
    c.style.inner_corner = 0.05;
    c.style.outer_corner = 0.08;
    cases.push(c);
    let mut c = chart();
    c.slices = slices(6);
    c.slices[1].explode = 0.2;
    c.slices[4].explode = 0.35;
    c.interaction.hovered = Some(RadialTarget::main(2));
    c.interaction.hover_progress = 0.6;
    cases.push(c);
    let mut c = chart();
    c.kind = donut;
    c.slices = slices(6);
    c.labels = RadialLabels::Inside;
    c.font_size = 12.0;
    c.interaction.hovered = Some(RadialTarget::main(1));
    c.interaction.hover_progress = 1.0;
    c.background = Color::new(0.1, 0.2, 0.3, 0.5);
    c.format_labels();
    cases.push(c);
    let mut c = chart();
    c.kind = donut;
    c.split = Some(RadialSplit::new(
        1,
        vec![
            RadialSlice::new("D", 25.0, Color::from_rgb8(0, 200, 150)),
            RadialSlice::new("E", 50.0, Color::from_rgb8(220, 180, 80)),
        ],
        RadialKind::Pie,
    ));
    cases.push(c);
    let mut r = renderer();
    for (index, flat) in cases.iter().enumerate() {
        let mut sampled = flat.clone();
        sampled.style.outline.rim = true;
        sampled.style.outline.separators = true;
        sampled.style.outline.color = Color::new(0.0, 0.0, 0.0, 0.0);
        for (size, scale) in [((480, 300), 1.0), ((333, 257), 2.0)] {
            let export = |r: &mut harness::RadialHost, c: &RadialChart| {
                r.radial_with(c)
                    .export_rgba(size, renderer::ExportOptions::document(scale))
                    .block_on()
                    .unwrap()
                    .rgba
            };
            let fast = export(&mut r, flat);
            let slow = export(&mut r, &sampled);
            let colored = fast
                .chunks_exact(4)
                .filter(|p| p[0] != p[1] || p[1] != p[2])
                .count();
            assert!(colored > 1000, "case {index} at {scale}x drew no slices");
            let differing = fast
                .chunks_exact(4)
                .zip(slow.chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(
                differing, 0,
                "case {index} at {scale}x: {differing} pixels differ"
            );
            drain(&mut r);
        }
    }
}

/// An export's background override (#313) changes the exported pixels
/// only: transparent and colour overrides at 1x and 2x, while the chart, its
/// cached frame and a later document export stay as they were.
#[test]
fn an_export_background_override_leaves_the_chart_and_its_frame_unchanged() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.background = Color::new(0.4, 0.6, 0.8, 1.0);
    c.interaction.selected = Some(RadialTarget::main(1));
    let before = c.clone();
    let size = (320, 240);
    let corner = |image: &renderer::RasterImage| image.rgba[..4].to_vec();
    let centre = |image: &renderer::RasterImage| {
        let (w, h) = (image.width as usize, image.height as usize);
        image.rgba[((h / 2) * w + w / 2) * 4..][..4].to_vec()
    };
    for scale in [1.0, 2.0] {
        let options = renderer::ExportOptions::document(scale);
        let screen = r.radial_with(&c).prepare(size, scale).unwrap();
        let document = r
            .radial_with(&c)
            .export_rgba_with_background_blocking(size, options, RadialExportBackground::Document)
            .unwrap();
        assert_eq!(
            document.rgba,
            r.radial_with(&c)
                .export_rgba_blocking(size, options)
                .unwrap()
                .rgba,
            "Document is the plain export"
        );
        assert_eq!(corner(&document), [102, 153, 204, 255]);
        let transparent = r
            .radial_with(&c)
            .export_rgba_with_background_blocking(
                size,
                options.with_clear(Color::WHITE),
                RadialExportBackground::Transparent,
            )
            .unwrap();
        assert_eq!(
            (transparent.width, transparent.height),
            (document.width, document.height)
        );
        assert_eq!(corner(&transparent)[3], 0, "no background at {scale}x");
        assert_eq!(
            centre(&transparent),
            centre(&document),
            "the slices draw as before at {scale}x"
        );
        let green = r
            .radial_with(&c)
            .export_rgba_with_background_blocking(
                size,
                options,
                RadialExportBackground::Color(Color::new(0.0, 1.0, 0.0, 1.0)),
            )
            .unwrap();
        assert_eq!(corner(&green), [0, 255, 0, 255]);
        assert_eq!(centre(&green), centre(&document));
        // The PNG form encodes the same override.
        let png = r
            .radial_with(&c)
            .export_png_with_background(size, options, RadialExportBackground::Transparent)
            .block_on()
            .unwrap();
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut decoded = vec![0; decoder.output_buffer_size().unwrap()];
        let info = decoder.next_frame(&mut decoded).unwrap();
        assert_eq!(&decoded[..info.buffer_size()], &transparent.rgba[..]);
        // The chart, the frame on screen and a document export afterwards
        // are unchanged.
        assert_eq!(c, before);
        assert!(Arc::ptr_eq(
            &screen,
            &r.radial_with(&c).prepare(size, scale).unwrap()
        ));
        let after = r
            .radial_with(&c)
            .export_rgba_blocking(size, options)
            .unwrap();
        assert_eq!(after.rgba, document.rgba, "the screen's image at {scale}x");
        drain(&mut r);
    }
    // A colour outside 0..=1 is refused before anything is drawn.
    for bad in [f32::NAN, -0.1, 1.5] {
        let result = r.radial_with(&c).export_rgba_with_background_blocking(
            size,
            renderer::ExportOptions::document(1.0),
            RadialExportBackground::Color(Color::new(bad, 0.0, 0.0, 1.0)),
        );
        assert!(
            matches!(result, Err(FiggyError::Radial(RadialError::Invalid(_)))),
            "{bad}: {:?}",
            result.err()
        );
    }
    assert_eq!(c, before);
}

/// A renderer with a radial chart built on a Cartesian renderer's device bundle (#313)
/// shares its device, ledger and budget; dropping it leaves the Cartesian
/// renderer working; a lost device fails both.
#[test]
fn a_radial_renderer_on_a_cartesian_renderers_device_shares_it() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let (device, queue) = test_gpu::device();
    let cartesian = renderer::Renderer::try_new(
        RendererDevice::new(device.clone(), queue).expect("figgy poll thread"),
        format,
        64 * 1024,
    )
    .unwrap();
    // Switch between the charts a few times: each radial chart's renderer charges
    // the Cartesian renderer's ledger and its budget is the Cartesian one.
    let alone = cartesian.gpu_memory_usage().total_bytes();
    for round in 0..3 {
        let shared = cartesian.renderer_device();
        assert!(shared.device() == cartesian.device(), "one device");
        let mut radial = harness::RadialHost::with_format(shared, format).unwrap();
        let image = radial
            .radial_with(&chart())
            .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
            .block_on()
            .unwrap();
        assert_eq!((image.width, image.height), (320, 320));
        let frame = radial
            .radial_with(&chart())
            .prepare((320, 320), 1.0)
            .unwrap();
        assert_eq!(radial.gpu_memory_usage(), cartesian.gpu_memory_usage());
        assert!(
            cartesian.gpu_memory_usage().total_bytes() > alone,
            "{round}"
        );
        let ceiling = cartesian.gpu_memory_usage().total_bytes() + 1;
        assert_eq!(radial.set_memory_budget(Some(ceiling)), None);
        assert_eq!(cartesian.memory_budget(), Some(ceiling));
        assert!(
            matches!(
                radial.radial_with(&chart()).prepare((640, 640), 1.0),
                Err(FiggyError::Radial(RadialError::Budget { .. }))
            ),
            "the shared budget refuses the radial frame"
        );
        assert_eq!(radial.set_memory_budget(None), None);
        radial.end_gpu_frame();
        drop(frame);
        drop(radial);
        // Disposing the radial child leaves the parent's device working.
        cartesian.wait_idle().unwrap();
        assert_eq!(cartesian.memory_budget(), None);
    }
    // A lost device is reported by both: the loss the Cartesian
    // renderer's wait observes is the radial chart's renderer's too.
    let mut radial = harness::RadialHost::with_format(cartesian.renderer_device(), format).unwrap();
    device.destroy();
    assert!(matches!(
        cartesian.wait_idle(),
        Err(renderer::FiggyError::DeviceLost { .. })
    ));
    let result = radial
        .radial()
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on();
    assert!(
        matches!(&result, Err(FiggyError::DeviceLost { .. })),
        "a radial export on a lost device returned {:?}",
        result.err()
    );
}

/// The reproduction of #469 item 4: the SVG and PDF exports on a lost
/// device return `FiggyError::DeviceLost`, as `prepare` and the PNG export
/// do, instead of panicking inside wgpu's `create_buffer_init`. Registering
/// a radial chart on a lost device is refused the same way.
#[test]
fn a_radial_vector_export_on_a_lost_device_is_an_error_not_a_panic() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let format = wgpu::TextureFormat::Rgba8Unorm;
    for pdf in [false, true] {
        let gpu = harness::fresh_gpu();
        let device = gpu.device().clone();
        let mut r = harness::RadialHost::with_format(gpu.clone(), format).unwrap();
        let mut c = chart();
        c.labels = RadialLabels::Outside;
        c.set_title_text("Title");
        c.format_labels();
        r.radial().set_chart(c.clone()).unwrap();
        device.destroy();
        // The loss is recorded when wgpu runs the device-lost callback, on
        // the next poll, as every lost-device test observes it.
        let _ = device.poll(wgpu::PollType::Poll);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let options = renderer::ExportOptions::document(1.0);
            if pdf {
                r.radial()
                    .export_pdf_blocking((320, 320), options)
                    .map(|_| ())
            } else {
                r.radial()
                    .export_svg_blocking((320, 320), options)
                    .map(|_| ())
            }
        }));
        assert!(
            matches!(&result, Ok(Err(FiggyError::DeviceLost { .. }))),
            "pdf={pdf}: the vector export on a lost device returned {:?}",
            result.as_ref().map(|r| r.as_ref().err())
        );
        // A radial chart registered on the lost device is refused too.
        let registered = r.register_radial_chart(chart());
        assert!(
            matches!(&registered, Err(FiggyError::DeviceLost { .. })),
            "a radial chart was registered on a lost device"
        );
        drop(gpu);
    }
}

/// The reproduction of #469 item 11: a raster export at another scale or
/// size builds its frame for itself. The frame `prepare` cached for the
/// screen, its label texture and its annotation layer stay cached, and the
/// export draws what a prepared frame at the export's scale draws.
#[test]
fn a_radial_raster_export_at_another_scale_keeps_the_screen_frame_cached() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.labels = RadialLabels::Outside;
    c.set_title_text("Title");
    c.format_labels();
    let screen = r.radial_with(&c).prepare((320, 320), 1.0).unwrap();
    let annotations = r
        .radial_with(&c)
        .prepare_annotations((320, 320), 1.0)
        .unwrap();
    let mut exported = Vec::new();
    for (size, scale) in [((320, 320), 2.0f32), ((480, 400), 1.0)] {
        let options = renderer::ExportOptions::document(scale);
        let transparent = r
            .radial_with(&c)
            .export_rgba_with_background_blocking(
                size,
                options,
                RadialExportBackground::Transparent,
            )
            .unwrap();
        let image = r
            .radial_with(&c)
            .export_rgba(size, options)
            .block_on()
            .unwrap();
        assert_ne!(transparent.rgba, image.rgba);
        let again = r.radial_with(&c).prepare((320, 320), 1.0).unwrap();
        assert!(Arc::ptr_eq(&screen, &again), "{size:?} at {scale}x");
        assert!(
            screen.shares_annotations_with(&again),
            "{size:?} at {scale}x"
        );
        let layer = r
            .radial_with(&c)
            .prepare_annotations((320, 320), 1.0)
            .unwrap();
        assert!(Arc::ptr_eq(&annotations, &layer), "{size:?} at {scale}x");
        exported.push((size, options, image));
    }
    // The uncached frame draws what the cached one at that scale draws.
    for (size, options, image) in exported {
        r.radial_with(&c).prepare(size, options.scale).unwrap();
        let cached = r
            .radial_with(&c)
            .export_rgba_blocking(size, options)
            .unwrap();
        assert_eq!(cached.rgba, image.rgba, "{size:?} at {}x", options.scale);
    }
    drain(&mut r);
}

/// #512: the radial chart is a chart kind of `Renderer`, and the renderer
/// owns its document. Several radial charts on one renderer keep their own
/// documents and caches: each one's frame is reused across the other's
/// prepares and exports. A Cartesian chart drawn by the same renderer
/// between them leaves both caches as they are. A removed chart's id is
/// refused. Changing the renderer's target format rebuilds the radial
/// pipelines and the charts' caches for the new format, and the chart
/// draws the same image there.
#[test]
fn radial_charts_on_one_renderer_keep_their_own_caches() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let pie = chart();
    let mut donut = chart();
    donut.kind = RadialKind::Donut { inner_radius: 0.5 };
    let first = r.id;
    r.radial().set_chart(pie.clone()).unwrap();
    let second = r.register_radial_chart(donut.clone()).unwrap();
    assert_ne!(first, second);
    assert_eq!(r.radial_chart_ref(first).unwrap().chart(), &pie);
    assert_eq!(r.radial_chart_ref(second).unwrap().chart(), &donut);
    let a = r
        .radial_chart(first)
        .unwrap()
        .prepare((320, 320), 1.0)
        .unwrap();
    let b = r
        .radial_chart(second)
        .unwrap()
        .prepare((320, 320), 1.0)
        .unwrap();
    assert!(!Arc::ptr_eq(&a, &b));
    let exported = r
        .radial_chart(second)
        .unwrap()
        .export_png_blocking((320, 320), renderer::ExportOptions::document(2.0))
        .unwrap();
    assert!(exported.starts_with(b"\x89PNG"));
    assert!(Arc::ptr_eq(
        &a,
        &r.radial_chart(first)
            .unwrap()
            .prepare((320, 320), 1.0)
            .unwrap()
    ));
    assert!(Arc::ptr_eq(
        &b,
        &r.radial_chart(second)
            .unwrap()
            .prepare((320, 320), 1.0)
            .unwrap()
    ));
    assert!(Arc::ptr_eq(
        &a,
        &r.radial_chart_ref(first).unwrap().cached_frame().unwrap()
    ));

    // A Cartesian chart on the same renderer, drawn between the radial
    // prepares.
    harness::upload(&mut r, "x", vec![0.0, 1.0, 2.0]);
    harness::upload(&mut r, "y", vec![1.0, 0.0, 1.0]);
    let series = harness::markers("m", "x", "y", harness::RED);
    let mut config = renderer::default::default_config();
    config.legend.visible = false;
    let image = r
        .export_png_blocking(
            renderer::ExportSource::Chart {
                chart: &renderer::Chart::new(config),
                series: &[series],
            },
            renderer::ExportOptions::document(1.0),
        )
        .unwrap();
    assert!(image.starts_with(b"\x89PNG"));
    assert!(Arc::ptr_eq(
        &a,
        &r.radial_chart(first)
            .unwrap()
            .prepare((320, 320), 1.0)
            .unwrap()
    ));

    // A removed chart's id is refused; the other chart keeps drawing.
    r.radial_chart(second).unwrap().remove().unwrap();
    assert!(matches!(
        r.radial_chart(second),
        Err(FiggyError::UnknownChart { .. })
    ));
    assert!(r.radial_chart_ref(second).is_err());
    assert_eq!(r.radial_chart_ids().collect::<Vec<_>>(), vec![first]);

    // Another target format: the radial pipelines and the caches follow it.
    let rgba = r
        .radial_chart(first)
        .unwrap()
        .export_rgba_blocking((320, 320), renderer::ExportOptions::document(1.0))
        .unwrap();
    assert!(
        r.ensure_target_format(wgpu::TextureFormat::Bgra8Unorm)
            .unwrap()
    );
    let rebuilt = r
        .radial_chart(first)
        .unwrap()
        .prepare((320, 320), 1.0)
        .unwrap();
    assert!(
        !Arc::ptr_eq(&a, &rebuilt),
        "the cache was built for the old format"
    );
    let bgra = r
        .radial_chart(first)
        .unwrap()
        .export_rgba_blocking((320, 320), renderer::ExportOptions::document(1.0))
        .unwrap();
    assert_eq!(
        rgba.rgba, bgra.rgba,
        "the export reads back the same pixels"
    );
    drain(&mut r);
}

/// #512: the document belongs to the renderer. Registering it, replacing it
/// and editing it validate first, and a refused document or edit changes
/// nothing. An edit invalidates the chart's cached frame and label raster,
/// and an identical document reuses both. The stored document serializes
/// to the JSON of the document it was given.
#[test]
fn the_renderer_owns_the_radial_document_and_validates_its_edits() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let mut c = chart();
    c.labels = RadialLabels::Outside;
    c.set_title_text("Owned");
    c.format_labels();
    let mut invalid = c.clone();
    invalid.slices[0].value = f64::NAN;
    assert!(matches!(
        r.register_radial_chart(invalid.clone()),
        Err(FiggyError::Radial(RadialError::Invalid(_)))
    ));
    r.radial().set_chart(c.clone()).unwrap();
    let shown = r.radial().prepare((480, 320), 1.0).unwrap();
    assert!(Arc::ptr_eq(
        &shown,
        &r.radial().prepare((480, 320), 1.0).unwrap()
    ));

    // A refused replacement and a refused edit leave the document and the
    // cache as they were.
    assert!(matches!(
        r.radial().set_chart(invalid),
        Err(FiggyError::Radial(RadialError::Invalid(_)))
    ));
    let refused = r.radial().edit_chart(|chart| chart.slices[1].value = -1.0);
    assert!(matches!(
        refused,
        Err(FiggyError::Radial(RadialError::Invalid(_)))
    ));
    assert_eq!(r.radial_chart_ref(r.id).unwrap().chart(), &c);
    assert!(Arc::ptr_eq(
        &shown,
        &r.radial().prepare((480, 320), 1.0).unwrap()
    ));

    // An edit through the handle invalidates the frame and its labels.
    let hit = shown
        .decoration(&renderer::DecorationId::ChartTitle)
        .unwrap();
    let moved = r
        .radial()
        .edit_chart(|chart| shown.drag_decoration(chart, hit, 9.0, 4.0))
        .unwrap();
    assert_eq!(moved, Some(renderer::layout::NudgeResult::Moved));
    let edited = r.radial().prepare((480, 320), 1.0).unwrap();
    assert!(!Arc::ptr_eq(&shown, &edited));
    assert!(!shown.shares_annotations_with(&edited));
    let stored = r.radial_chart_ref(r.id).unwrap().chart().clone();
    assert_ne!(stored, c);
    assert_eq!(
        edited.decoration_bounds(&stored, hit),
        shown
            .decoration_bounds(&c, hit)
            .map(|b| b.translated(9.0, 4.0))
    );

    // A hover edit keeps the label raster.
    r.radial()
        .edit_chart(|chart| chart.interaction.hovered = Some(RadialTarget::main(0)))
        .unwrap();
    let hovered = r.radial().prepare((480, 320), 1.0).unwrap();
    assert!(edited.shares_annotations_with(&hovered));

    // The stored document is the one the host saves.
    #[cfg(feature = "serde")]
    {
        let stored = r.radial_chart_ref(r.id).unwrap().chart().clone();
        let json = serde_json::to_string(&stored).unwrap();
        let back: RadialChart = serde_json::from_str(&json).unwrap();
        r.radial().set_chart(back).unwrap();
        assert_eq!(
            serde_json::to_string(r.radial_chart_ref(r.id).unwrap().chart()).unwrap(),
            json
        );
    }
    drain(&mut r);
}

/// #512: a radial chart on a target format it cannot draw into is refused
/// at registration, with the rule, and the renderer stays usable.
#[test]
fn a_radial_chart_on_an_unsupported_target_format_is_refused() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r =
        renderer::Renderer::try_new(gpu(), wgpu::TextureFormat::Rgba16Float, 64 * 1024).unwrap();
    assert!(matches!(
        r.register_radial_chart(chart()),
        Err(FiggyError::Radial(RadialError::Invalid(
            renderer::RuleKind::RadialTargetFormat
        )))
    ));
    assert_eq!(r.radial_chart_ids().count(), 0);
}

/// A radial chart's fill pattern (#790): a coloured pattern draws its
/// colour over the slices at 1x and 2x, covering about four times the
/// pixels at 2x (spacing and size are in logical pixels), and a chart
/// without one draws none.
#[test]
fn radial_fill_patterns_draw_in_logical_pixels() {
    use renderer::{FillPattern, FillPatternKind};
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = harness::RadialHost::with_format(gpu(), wgpu::TextureFormat::Rgba8Unorm).unwrap();
    // The dots' coverage: the slices have no green, so a pixel's green over
    // the pattern's (204) is how much of it a dot covers.
    let green = |img: &renderer::RasterImage| {
        img.rgba
            .chunks_exact(4)
            // Inside a slice: one channel is (nearly) zero, unlike the
            // white ground and its antialiased edge.
            .filter(|p| p[..3].iter().min().is_some_and(|&c| c < 30))
            .map(|p| f64::from(p[1]) / 204.0)
            .sum::<f64>()
            .round() as usize
    };
    let plain = chart();
    let img = r
        .radial_with(&plain)
        .export_rgba((320, 320), renderer::ExportOptions::document(1.0))
        .block_on()
        .unwrap();
    assert!(green(&img) < 20, "no pattern, no green: {}", green(&img));
    let pattern = FillPattern::new(FillPatternKind::Dots)
        .with_spacing(8.0)
        .with_line_width(3.0)
        .with_color(Some(Color::new(0.0, 0.8, 0.0, 1.0)));
    let style = plain.style.clone().with_pattern(Some(pattern));
    let patterned = chart().with_style(style);
    let mut counts = Vec::new();
    for scale in [1.0f32, 2.0] {
        let img = r
            .radial_with(&patterned)
            .export_rgba((320, 320), renderer::ExportOptions::document(scale))
            .block_on()
            .unwrap();
        harness::save_png(&format!("radial_fill_pattern_{scale}x"), &img);
        counts.push(green(&img));
    }
    assert!(counts[0] > 200, "dots at 1x: {counts:?}");
    let ratio = counts[1] as f32 / counts[0] as f32;
    assert!((3.0..5.0).contains(&ratio), "dots at 1x and 2x: {counts:?}");
    // The pattern changes no coverage: every pick over a grid names what
    // it names without the pattern.
    let plain_frame = r.radial_with(&plain).prepare((320, 320), 1.0).unwrap();
    let frame = r.radial_with(&patterned).prepare((320, 320), 1.0).unwrap();
    let mut hits = 0;
    for y in (8..312).step_by(5) {
        for x in (8..312).step_by(5) {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let want = pick(&plain_frame, p);
            hits += usize::from(want.is_some());
            assert_eq!(pick(&frame, p), want, "pick at {x},{y}");
        }
    }
    assert!(hits > 100, "the grid crosses the slices: {hits}");
}

/// #904: a pie smaller than 160 x 160 is laid out with the layout's fixed
/// reserves in proportion to its size: it draws its slices in proportion,
/// picks them, exports PNG, SVG and PDF at 1x and 2x, and round-trips.
/// Labels that have no room fail with `RadialLabelsNoRoom` instead of
/// being cut; the same document at 320 x 320 draws its labels. A canvas
/// of zero is refused.
#[test]
fn a_pie_below_160_draws_picks_and_exports() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = renderer();
    let c = chart();
    for size in [(96, 96), (40, 64), (159, 220)] {
        r.radial_with(&c);
        let layout = r.radial_chart_ref(r.id).unwrap().layout(size).unwrap();
        let share = (size.0.min(size.1) as f32 / 160.0).min(1.0);
        let [x, y] = layout.center;
        let radius = layout.outer_radius;
        assert!(radius >= 32.0 * share - 1e-3, "{size:?}: radius {radius}");
        assert!(
            x - radius >= 0.0
                && y - radius >= 0.0
                && x + radius <= size.0 as f32
                && y + radius <= size.1 as f32,
            "{size:?}: the circle at {x}, {y} r {radius} leaves the canvas"
        );
        for scale in [1.0, 2.0] {
            let context = format!("{size:?} at {scale}x");
            let physical = (
                (size.0 as f32 * scale).round() as u32,
                (size.1 as f32 * scale).round() as u32,
            );
            let options = renderer::ExportOptions::document(scale);
            let image = r
                .radial_with(&c)
                .export_rgba(size, options)
                .block_on()
                .unwrap();
            assert_eq!((image.width, image.height), physical, "{context}");
            let count = |want: [u8; 3]| {
                image
                    .rgba
                    .chunks_exact(4)
                    .filter(|p| {
                        p[3] > 250
                            && (0..3).all(|i| (i32::from(p[i]) - i32::from(want[i])).abs() < 6)
                    })
                    .count() as f32
            };
            let (red, blue) = (count([255, 0, 0]), count([0, 0, 255]));
            assert!(red > 0.0 && blue > 0.0, "{context}: both slices drawn");
            let share_b = blue / (red + blue);
            assert!(
                (share_b - 0.75).abs() < 0.05,
                "{context}: B covers {share_b} of the pie"
            );
            let png = r
                .radial_with(&c)
                .export_png(size, options)
                .block_on()
                .unwrap();
            assert!(png.starts_with(b"\x89PNG"), "{context}");
            let svg = r
                .radial_with(&c)
                .export_svg(size, options)
                .block_on()
                .unwrap();
            assert!(
                svg.contains(&format!("viewBox=\"0 0 {} {}\"", physical.0, physical.1)),
                "{context}: viewBox"
            );
            let pdf = r
                .radial_with(&c)
                .export_pdf(size, options)
                .block_on()
                .unwrap();
            assert!(pdf.ends_with(b"%%EOF\n"), "{context}");
            // Each slice picks somewhere on a ring at half the radius.
            let frame = r.radial_with(&c).prepare(size, scale).unwrap();
            let mut picked = Vec::new();
            for k in 0..16 {
                let a = k as f32 * std::f32::consts::TAU / 16.0;
                let p = [x + 0.5 * radius * a.cos(), y + 0.5 * radius * a.sin()];
                if let Some(target) = pick(&frame, p) {
                    picked.push(target);
                }
            }
            for index in 0..2 {
                assert!(
                    picked.contains(&RadialTarget::main(index)),
                    "{context}: slice {index} picks ({picked:?})"
                );
            }
            drop(frame);
            drain(&mut r);
        }
    }
    #[cfg(feature = "serde")]
    {
        let json = serde_json::to_string(&c).unwrap();
        let restored: RadialChart = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, c);
    }

    // Outside labels with no room: refused, never cut.
    let mut labelled = chart();
    labelled.labels = RadialLabels::Outside;
    labelled.format_labels();
    let refused = r
        .radial_with(&labelled)
        .export_rgba((96, 96), renderer::ExportOptions::document(1.0))
        .block_on();
    assert!(
        matches!(
            refused,
            Err(FiggyError::Radial(RadialError::Invalid(
                renderer::RuleKind::RadialLabelsNoRoom
            )))
        ),
        "{:?}",
        refused.err()
    );
    r.radial_with(&labelled);
    let labels = r
        .radial_chart_ref(r.id)
        .unwrap()
        .layout((320, 320))
        .unwrap()
        .labels;
    assert_eq!(labels.len(), 2, "the labels draw at 320 x 320");
    // Inside labels stay inside on a small pie, as on every canvas.
    let mut inside = chart();
    inside.labels = RadialLabels::Inside;
    inside.format_labels();
    let drawn = r
        .radial_with(&inside)
        .export_rgba((96, 96), renderer::ExportOptions::document(2.0))
        .block_on();
    assert!(drawn.is_ok(), "{:?}", drawn.err());
    let zero = r
        .radial_with(&c)
        .export_rgba((0, 96), renderer::ExportOptions::document(1.0))
        .block_on();
    assert!(
        matches!(
            zero,
            Err(FiggyError::Radial(RadialError::Invalid(
                renderer::RuleKind::RadialCanvasSize
            )))
        ),
        "{:?}",
        zero.err()
    );
    drain(&mut r);
}

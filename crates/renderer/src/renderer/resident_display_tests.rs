//! The resident series-body cache: each panel's fills and bodies are drawn
//! into their own texture and drawn again only when the data layer changes.
//! Chrome, annotation, selection and pick edits, and edits of another layer,
//! never draw them again. The pixel oracle is the same prepared frame painted
//! with the cache stripped, i.e. the direct draw.
use super::super::*;
use super::{declaration, read_draw_target};
use crate::annotation::{Anchor, Annotation, AnnotationKind};
use crate::config::{DataSelectionsConfig, PickedDataRef, SketchOptions};
use crate::layout::ChartArea;
use crate::text::RichText;
use crate::{LayerRef, OverlayLayer};

const PANEL: Rect = Rect {
    x: 0,
    y: 0,
    width: 320,
    height: 240,
};
const POINTS: usize = 200;

fn column(data: Vec<f32>) -> Vec<f32> {
    data
}

fn wave(phase: f32, scale: f32) -> Vec<f32> {
    column(
        (0..POINTS)
            .map(|i| scale * (0.5 + 0.4 * (i as f32 * 0.07 + phase).sin()))
            .collect(),
    )
}

fn renderer(format: wgpu::TextureFormat, samples: u32) -> Renderer {
    let (device, queue) = data_render::shared_device().unwrap();
    let mut r = Renderer::try_new_with_sample_count(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        format,
        1 << 20,
        samples,
    )
    .unwrap();
    let x = column(
        (0..POINTS)
            .map(|i| i as f32 / (POINTS - 1) as f32)
            .collect(),
    );
    r.add_column("x", &x).unwrap();
    r.add_column("a", &wave(0.0, 1.0)).unwrap();
    r.add_column("b", &wave(1.3, 60.0)).unwrap();
    r.add_column("c", &wave(2.1, 1.0)).unwrap();
    r
}

fn text(s: &str) -> RichText {
    RichText::plain(s, Color::BLACK, 11.0, "")
}

fn base_config() -> Config {
    let mut c = crate::default::default_config();
    c.chart_area = ChartArea(PANEL);
    c.chart_title.visible = true;
    c.chart_title.text = text("Bodies");
    c.chart_title.top_margin = 20.0;
    c.legend.visible = true;
    c.legend.content = text("wave");
    for a in [&mut c.bottom_x, &mut c.left_y, &mut c.top_x, &mut c.right_y] {
        a.min = 0.0;
        a.max = 1.0;
        a.major_spacing = 0.25;
        a.minor_count = 1;
        a.out_margin = 30.0;
        a.label_style.font_size = 10.0;
    }
    c
}

/// A line with markers: both body kinds and a pickable point.
fn series(id: &str, y: &str) -> SeriesConfig {
    let mut s = declaration(id, "x", y);
    let DataRenderType::Xy(crate::data_config::XySeries {
        scatter: None,
        line: Some(line),
        errors: None,
        ..
    }) = s.render_type.clone()
    else {
        unreachable!("the declaration is a line")
    };
    s.render_type = DataRenderType::Xy(crate::data_config::XySeries::new(
        Some(
            crate::data_config::DataScatterStyleConfig::new()
                .with_point_color(Color::new(0.1, 0.3, 0.9, 0.8))
                .with_point_shape(crate::ScatterShape::Circle)
                .with_point_size(6.0)
                .with_point_style_table(None)
                .with_point_style_index_column(None)
                .with_point_style_overrides(None)
                .with_point_color_map(None)
                .with_point_size_map(None),
        ),
        Some(line),
    ));
    s
}

fn overlay(min: f64, max: f64, series: &str) -> OverlayLayer {
    let mut overlay = OverlayLayer::default();
    overlay.y_axis.min = min;
    overlay.y_axis.max = max;
    overlay.y_axis.major_spacing = (max - min) / 4.0;
    overlay.y_axis.minor_count = 1;
    overlay.y_axis.out_margin = 40.0;
    overlay.y_axis.label_style.font_size = 10.0;
    overlay.series = vec![series.into()];
    overlay
}

fn target(r: &Renderer, samples: u32, size: (u32, u32)) -> wgpu::Texture {
    r.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("resident display test target"),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format: r.surface_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// Paint `frame` into a fresh white target of `size`.
fn try_paint(
    r: &Renderer,
    frame: &PreparedFrame,
    samples: u32,
    size: impl Into<crate::PaintTarget>,
) -> Result<Vec<u8>> {
    try_paint_over(r, frame, samples, size, wgpu::Color::WHITE)
}

/// [`try_paint`] over a target cleared to `clear`.
fn try_paint_over(
    r: &Renderer,
    frame: &PreparedFrame,
    samples: u32,
    size: impl Into<crate::PaintTarget>,
    clear: wgpu::Color,
) -> Result<Vec<u8>> {
    // The target's size, with the host's clip when the test gives one.
    let size = size.into();
    let target = target(r, samples, size.size());
    let view = target.create_view(&Default::default());
    let mut encoder = r.device.create_command_encoder(&Default::default());
    let painted = {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        r.paint_prepared_to(&mut pass, size, frame)
    };
    r.queue.submit([encoder.finish()]);
    painted.map(|()| read_draw_target(r, &target))
}

fn prepare(r: &mut Renderer, id: ChartId, view: &mut ChartView) -> PreparedFrame {
    r.prepare_registered(&mut [RegisteredChartDrawItem { chart_id: id, view }])
        .unwrap()
}

/// Paint `frame` with its cached bodies, then again with them stripped (the
/// direct draw), and require the two to agree up to UNORM rounding: at most
/// four levels anywhere (six in an sRGB target), and more than one level in
/// at most 0.5% of the channels. Returns the cached pixels.
fn painted_like_direct(r: &Renderer, mut frame: PreparedFrame, samples: u32) -> Vec<u8> {
    assert!(
        frame
            .items
            .iter()
            .all(|item| item.resident_display.is_some()),
        "every Precise panel carries cached bodies"
    );
    let size = (PANEL.width, PANEL.height);
    let cached = try_paint(r, &frame, samples, size).unwrap();
    for item in &mut frame.items {
        item.resident_display = None;
    }
    let direct = try_paint(r, &frame, samples, size).unwrap();
    let max_error = cached
        .iter()
        .zip(&direct)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    let off_by_more_than_one = cached
        .iter()
        .zip(&direct)
        .filter(|(a, b)| a.abs_diff(**b) > 1)
        .count();
    // The bodies are stored premultiplied in UNORM and composited once more,
    // so a pixel under several translucent primitives is rounded twice per
    // layer: a few levels at a few pixels, never a shape.
    // An sRGB target stores the premultiplied composite encoded, which
    // spreads the same linear rounding over a few more levels in dark
    // channels.
    let limit = if r.surface_format.is_srgb() { 6 } else { 4 };
    assert!(
        max_error <= limit,
        "cached bodies differ from the direct draw by {max_error}"
    );
    assert!(
        off_by_more_than_one * 200 <= cached.len(),
        "{off_by_more_than_one} of {} channels differ by more than one level",
        cached.len()
    );
    cached
}

/// Refresh every panel of `id` with the element `selected` names selected
/// (`None` clears the selection).
fn refresh(r: &mut Renderer, id: ChartId, view: &mut ChartView, selected: Option<&str>) {
    let config = r.chart_config(id).unwrap().clone();
    r.refresh_axis(
        view,
        &Chart::new(config),
        PANEL,
        crate::AxisRefresh::new().with_selected(selected),
    )
    .unwrap();
}

fn edit(r: &mut Renderer, id: ChartId, view: &mut ChartView, apply: impl FnOnce(&mut Config)) {
    let mut config = r.chart_config(id).unwrap().clone();
    apply(&mut config);
    r.set_chart_config(id, config).unwrap();
    refresh(r, id, view, None);
}

fn font_lock() -> std::sync::MutexGuard<'static, ()> {
    crate::text_render::FONT_REGISTRATION_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

// A repaint with nothing changed blits the bodies drawn by the first frame:
// no draw on any later frame, at 1x and 4x, in a UNORM and an sRGB target, and
// the blit matches the direct draw.
#[test]
fn an_unchanged_repaint_never_draws_the_bodies_again() {
    let _fonts = font_lock();
    for format in [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
    ] {
        for samples in [1, 4] {
            let mut r = renderer(format, samples);
            // The direct draw has no coverage pass (#1028).
            r.pipelines.line_shapes_off = true;
            let id = r
                .register_chart(base_config(), vec![series("s0", "a")])
                .unwrap();
            let mut view = r
                .create_chart_view(&Chart::new(base_config()), PANEL, crate::ViewOptions::new())
                .unwrap();
            let frame = prepare(&mut r, id, &mut view);
            let drawn = r.resident_display_serial(&view);
            assert!(drawn.is_some(), "{format:?} {samples}x: first frame draws");
            let first = painted_like_direct(&r, frame, samples);
            for repaint in 0..3 {
                let frame = prepare(&mut r, id, &mut view);
                assert_eq!(
                    r.resident_display_serial(&view),
                    drawn,
                    "{format:?} {samples}x: repaint {repaint} drew the bodies again"
                );
                assert_eq!(r.resident_display_serial, drawn.unwrap());
                assert_eq!(painted_like_direct(&r, frame, samples), first);
            }
        }
    }
}

// Every edit outside the data layer keeps the cached bodies: titles, legend,
// axis chrome, grid, an element's selection box, annotations and their
// visibility, and point picks (drawn live above the bodies). Each edit is
// visible, so the check is not vacuous, and each frame matches the direct
// draw of the edited state.
#[test]
fn chrome_annotation_selection_and_pick_edits_never_draw_the_bodies_again() {
    let _fonts = font_lock();
    let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, 1);
    let id = r
        .register_chart(base_config(), vec![series("s0", "a")])
        .unwrap();
    let mut view = r
        .create_chart_view(&Chart::new(base_config()), PANEL, crate::ViewOptions::new())
        .unwrap();
    let frame = prepare(&mut r, id, &mut view);
    let drawn = r.resident_display_serial(&view).unwrap();
    let mut previous = painted_like_direct(&r, frame, 1);

    let picked = |index: usize, ring: Color| {
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "s0".into(),
                point_index: index,
            }])
            .with_highlight_color(ring)
    };
    let cases: Vec<(&str, Box<dyn Fn(&mut Config)>)> = vec![
        (
            "title text",
            Box::new(|c| c.chart_title.text = text("Edited")),
        ),
        ("legend moved", Box::new(|c| c.legend.offset_x -= 40.0)),
        ("legend hidden", Box::new(|c| c.legend.visible = false)),
        (
            "axis line colour",
            Box::new(|c| c.bottom_x.line_color = Color::new(0.9, 0.1, 0.1, 1.0)),
        ),
        ("major grid off", Box::new(|c| c.grid.show_major_x = false)),
        (
            "annotation added",
            Box::new(|c| {
                c.annotations
                    .items
                    .push(Annotation::new(AnnotationKind::Text {
                        anchor: Anchor::Ratio { x: 0.2, y: 0.2 },
                        text: text("note"),
                        box_style: None,
                        align: Default::default(),
                        angle_degrees: None,
                    }))
            }),
        ),
        (
            "annotations hidden",
            Box::new(|c| c.annotations.visible = false),
        ),
        (
            "point picked",
            Box::new(move |c| c.picked_data = Some(picked(100, Color::new(1.0, 0.5, 0.0, 1.0)))),
        ),
        (
            "pick moved",
            Box::new(move |c| c.picked_data = Some(picked(40, Color::new(1.0, 0.5, 0.0, 1.0)))),
        ),
        (
            "pick ring colour",
            Box::new(move |c| c.picked_data = Some(picked(40, Color::new(0.0, 0.8, 0.2, 1.0)))),
        ),
    ];
    for (name, apply) in cases {
        edit(&mut r, id, &mut view, |c| apply(c));
        let frame = prepare(&mut r, id, &mut view);
        assert_eq!(
            r.resident_display_serial(&view),
            Some(drawn),
            "{name}: the bodies were drawn again"
        );
        let pixels = painted_like_direct(&r, frame, 1);
        assert_ne!(pixels, previous, "{name}: the edit is not visible");
        previous = pixels;
    }

    // An element's selection box lives in the decoration layer.
    let config = r.chart_config(id).unwrap().clone();
    assert!(
        r.selection_box(&Chart::new(config), "data_area").is_some(),
        "the data area has a selection box"
    );
    // The selection is the chart's: prepare draws it.
    let hit = crate::select::HitMap::for_active_layer(r.chart_config(id).unwrap())
        .find("data_area")
        .unwrap();
    r.set_chart_selection(id, Some(hit)).unwrap();
    let frame = prepare(&mut r, id, &mut view);
    assert_eq!(
        r.resident_display_serial(&view),
        Some(drawn),
        "selection box: the bodies were drawn again"
    );
    assert_ne!(painted_like_direct(&r, frame, 1), previous);
}

// Every edit of the data layer draws the bodies exactly once, matches the
// direct draw, and the next repaint draws nothing.
#[test]
fn data_edits_draw_the_bodies_exactly_once() {
    let _fonts = font_lock();
    let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, 1);
    let id = r
        .register_chart(base_config(), vec![series("s0", "a")])
        .unwrap();
    let mut view = r
        .create_chart_view(&Chart::new(base_config()), PANEL, crate::ViewOptions::new())
        .unwrap();
    let frame = prepare(&mut r, id, &mut view);
    let mut previous = painted_like_direct(&r, frame, 1);

    enum Edit {
        Config(fn(&mut Config)),
        Series(fn(&mut SeriesConfig)),
        Column,
    }
    let cases = [
        (
            "x range panned",
            Edit::Config(|c| {
                let mut chart = Chart::new(c.clone());
                chart.set_x_range(0.1, 1.1);
                *c = chart.config().clone();
            }),
        ),
        (
            "y range zoomed",
            Edit::Config(|c| {
                let mut chart = Chart::new(c.clone());
                chart.set_y_range(0.2, 0.8);
                *c = chart.config().clone();
            }),
        ),
        (
            "data area resized",
            Edit::Config(|c| c.left_y.out_margin = 60.0),
        ),
        (
            "line width",
            Edit::Series(|s| {
                if let DataRenderType::Xy(crate::data_config::XySeries {
                    scatter: Some(_),
                    line: Some(line),
                    errors: None,
                    ..
                }) = &mut s.render_type
                {
                    line.line_width = 5.0;
                }
            }),
        ),
        ("column replaced", Edit::Column),
    ];
    for (name, change) in cases {
        let before = r.resident_display_serial;
        match change {
            Edit::Config(apply) => edit(&mut r, id, &mut view, apply),
            Edit::Series(apply) => {
                let mut list = r.chart_series(id).unwrap().to_vec();
                apply(&mut list[0]);
                r.set_chart_series(id, list).unwrap();
                refresh(&mut r, id, &mut view, None);
            }
            Edit::Column => {
                r.upsert_column("a", &wave(0.9, 1.0)).unwrap();
            }
        }
        let frame = prepare(&mut r, id, &mut view);
        assert_eq!(
            r.resident_display_serial,
            before + 1,
            "{name}: expected exactly one draw"
        );
        assert_eq!(r.resident_display_serial(&view), Some(before + 1));
        let pixels = painted_like_direct(&r, frame, 1);
        assert_ne!(pixels, previous, "{name}: the edit is not visible");
        previous = pixels;
        let frame = prepare(&mut r, id, &mut view);
        assert_eq!(
            r.resident_display_serial,
            before + 1,
            "{name}: the repaint after it drew again"
        );
        assert_eq!(painted_like_direct(&r, frame, 1), previous);
    }
}

// Each panel of a layered document caches its own bodies: an edit of one
// overlay's axis or series draws that overlay's bodies only, a chrome edit
// draws none, and the shared X range draws every layer.
#[test]
fn each_layer_keeps_its_own_bodies() {
    let _fonts = font_lock();
    let mut config = base_config();
    config.overlays.push(overlay(0.0, 60.0, "s1"));
    let mut second = overlay(-1.5, 1.5, "s2");
    second.y_axis.line_offset = 44.0;
    config.overlays.push(second);
    let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, 1);
    let id = r
        .register_chart(
            config.clone(),
            vec![series("s0", "a"), series("s1", "b"), series("s2", "c")],
        )
        .unwrap();
    let mut view = r
        .create_chart_view(
            &Chart::new(config.clone()),
            PANEL,
            crate::ViewOptions::new(),
        )
        .unwrap();
    let frame = prepare(&mut r, id, &mut view);
    assert_eq!(r.resident_display_count(), 3, "one entry per panel");
    painted_like_direct(&r, frame, 1);
    let serials = |r: &Renderer, view: &ChartView| {
        [
            r.resident_display_serial(view).unwrap(),
            r.resident_display_serial(&view.overlay_views[0]).unwrap(),
            r.resident_display_serial(&view.overlay_views[1]).unwrap(),
        ]
    };
    let mut held = serials(&r, &view);

    enum Edit {
        Config(fn(&mut Config)),
        Series(usize),
    }
    let cases = [
        (
            "overlay 0 range",
            Edit::Config(|c| {
                c.overlays[0].y_axis.min = -10.0;
                c.overlays[0].y_axis.max = 70.0;
            }),
            [false, true, false],
        ),
        ("overlay 1 series", Edit::Series(2), [false, false, true]),
        ("base series", Edit::Series(0), [true, false, false]),
        (
            "base title",
            Edit::Config(|c| c.chart_title.text = text("Layers")),
            [false, false, false],
        ),
        (
            "active layer",
            Edit::Config(|c| {
                c.set_active_layer(LayerRef::Overlay(1));
            }),
            [false, false, false],
        ),
        (
            "shared x range",
            Edit::Config(|c| {
                let mut chart = Chart::new(c.clone());
                chart.set_x_range(0.2, 0.9);
                *c = chart.config().clone();
            }),
            [true, true, true],
        ),
    ];
    for (name, change, expected) in cases {
        match change {
            Edit::Config(apply) => edit(&mut r, id, &mut view, apply),
            Edit::Series(index) => {
                let mut list = r.chart_series(id).unwrap().to_vec();
                if let DataRenderType::Xy(crate::data_config::XySeries {
                    scatter: Some(_),
                    line: Some(line),
                    errors: None,
                    ..
                }) = &mut list[index].render_type
                {
                    line.line_width += 2.0;
                }
                r.set_chart_series(id, list).unwrap();
                refresh(&mut r, id, &mut view, None);
            }
        }
        let frame = prepare(&mut r, id, &mut view);
        let now = serials(&r, &view);
        let drawn = [now[0] != held[0], now[1] != held[1], now[2] != held[2]];
        assert_eq!(drawn, expected, "{name}: panels drawn again");
        painted_like_direct(&r, frame, 1);
        held = now;
    }
}

// The cache follows the panel, not the target: a target that clips the panel
// blits the same bodies, cut, pixel for pixel; a styled panel has no cache;
// a token painted after its bodies were drawn again is stale; dropping the
// view retires its entry.
#[test]
fn clipped_styled_stale_and_dropped_panels() {
    let _fonts = font_lock();
    let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, 1);
    let id = r
        .register_chart(base_config(), vec![series("s0", "a")])
        .unwrap();
    let mut view = r
        .create_chart_view(&Chart::new(base_config()), PANEL, crate::ViewOptions::new())
        .unwrap();

    // Clipped by a smaller target: the panel blits its cached bodies as the
    // uncut panel does (#581), so the visible part is the uncut paint's,
    // exactly.
    {
        let frame = prepare(&mut r, id, &mut view);
        let clipped = try_paint(&r, &frame, 1, (200, 150)).unwrap();
        let whole = try_paint(&r, &frame, 1, (PANEL.width, PANEL.height)).unwrap();
        for (y, row) in clipped.chunks_exact(200 * 4).enumerate() {
            let start = y * PANEL.width as usize * 4;
            assert!(
                row == &whole[start..start + 200 * 4],
                "row {y} of the clipped panel is the uncut panel's"
            );
        }
    }

    // A frame prepared before the bodies were drawn again cannot paint.
    {
        let stale = prepare(&mut r, id, &mut view);
        let mut moved = r.chart_config(id).unwrap().clone();
        moved.bottom_x.min = 0.3;
        r.set_chart_config(id, moved).unwrap();
        let fresh = prepare(&mut r, id, &mut view);
        assert!(matches!(
            try_paint(&r, &stale, 1, (PANEL.width, PANEL.height)),
            Err(FiggyError::StalePreparedFrame { .. })
        ));
        painted_like_direct(&r, fresh, 1);
    }

    // The view goes away with its entry once no token holds it: the frame
    // boundary retires the texture without waiting for another prepare.
    let charged = r
        .gpu_memory_usage()
        .live_bytes_of(crate::gpu_memory::GpuResourceKind::PanelTexture);
    drop(view);
    r.end_gpu_frame();
    assert_eq!(r.resident_display_count(), 0);
    assert!(
        r.gpu_memory_usage()
            .live_bytes_of(crate::gpu_memory::GpuResourceKind::PanelTexture)
            < charged,
        "the bodies' texture is no longer charged as live"
    );
    let mut other = r
        .create_chart_view(&Chart::new(base_config()), PANEL, crate::ViewOptions::new())
        .unwrap();
    prepare(&mut r, id, &mut other);
    assert_eq!(r.resident_display_count(), 1);

    // A styled panel draws directly and holds no entry.
    let mut sketch = r.chart_config(id).unwrap().clone();
    sketch.draw_style = crate::config::DrawStyle::Sketch(SketchOptions::default());
    let styled = r
        .register_chart(sketch.clone(), vec![series("s9", "a")])
        .unwrap();
    let mut styled_view = r
        .create_chart_view(&Chart::new(sketch), PANEL, crate::ViewOptions::new())
        .unwrap();
    let frame = prepare(&mut r, styled, &mut styled_view);
    assert!(
        frame
            .items
            .iter()
            .all(|item| item.resident_display.is_none())
    );
    assert_eq!(r.resident_display_serial(&styled_view), None);
}

/// Deterministic xorshift for the randomized sequences.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// A value in `[lo, hi)` on a 1/64 grid, so ranges stay readable.
    fn step(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.below(64) as f64 / 64.0
    }
}

/// Everything a chart is drawn from, kept by the test so a fresh renderer can
/// draw the same state from nothing.
struct Scene {
    columns: Vec<(&'static str, Vec<f32>)>,
    config: Config,
    series: Vec<SeriesConfig>,
    /// The element id selected on the document's active layer.
    selection: Option<&'static str>,
}

impl Scene {
    fn new() -> Self {
        let x = (0..POINTS)
            .map(|i| i as f32 / (POINTS - 1) as f32)
            .collect();
        let mut config = base_config();
        config.overlays.push(overlay(0.0, 60.0, "s1"));
        Self {
            columns: vec![
                ("x", x),
                ("a", wave(0.0, 1.0)),
                ("b", wave(1.3, 60.0)),
                ("z", wave(2.1, 1.0)),
            ],
            config,
            series: vec![series("s0", "a"), series("s1", "b")],
            selection: None,
        }
    }

    fn upload(&self, r: &mut Renderer) {
        for (id, data) in &self.columns {
            r.upsert_column(*id, &column_of(data)).unwrap();
        }
    }
}

fn column_of(data: &[f32]) -> Vec<f32> {
    column(data.to_vec())
}

/// A renderer that has seen nothing but `scene`: the oracle.
fn fresh_pixels(scene: &Scene, format: wgpu::TextureFormat, samples: u32) -> Vec<u8> {
    let mut r = renderer(format, samples);
    scene.upload(&mut r);
    let id = r
        .register_chart(scene.config.clone(), scene.series.clone())
        .unwrap();
    let mut view = r
        .create_chart_view(
            &Chart::new(scene.config.clone()),
            PANEL,
            crate::ViewOptions::new(),
        )
        .unwrap();
    r.refresh_axis(
        &mut view,
        &Chart::new(scene.config.clone()),
        PANEL,
        crate::AxisRefresh::new().with_selected(scene.selection),
    )
    .unwrap();
    let frame = prepare(&mut r, id, &mut view);
    try_paint(&r, &frame, samples, (PANEL.width, PANEL.height)).unwrap()
}

/// One random edit of `scene`. Returns its name, which panels (base,
/// overlay) must draw their bodies again (every other panel must not), and
/// the column it replaced, if any.
fn random_edit(rng: &mut Rng, scene: &mut Scene) -> (&'static str, [bool; 2], Option<usize>) {
    let (name, expected) = random_scene_edit(rng, scene);
    let column = match name {
        "base column" => Some(1),
        "overlay column" => Some(2),
        "unread column" => Some(3),
        _ => None,
    };
    (name, expected, column)
}

fn random_scene_edit(rng: &mut Rng, scene: &mut Scene) -> (&'static str, [bool; 2]) {
    let c = &mut scene.config;
    let ring = |rng: &mut Rng| Color::new(rng.step(0.0, 1.0) as f32, 0.4, 0.2, 1.0);
    match rng.below(18) {
        0 => {
            c.chart_title.text = text(&format!("Title {}", rng.next() % 1000));
            ("title", [false, false])
        }
        1 => {
            c.legend.offset_x = -(rng.step(10.0, 120.0) as f32);
            ("legend offset", [false, false])
        }
        2 => {
            c.bottom_x.line_color = ring(rng);
            ("axis colour", [false, false])
        }
        3 => {
            c.grid.show_major_y = !c.grid.show_major_y;
            ("grid", [false, false])
        }
        4 => {
            if c.annotations.items.is_empty() || rng.below(2) == 0 {
                c.annotations
                    .items
                    .push(Annotation::new(AnnotationKind::Text {
                        anchor: Anchor::Ratio {
                            x: rng.step(0.1, 0.8) as f32,
                            y: rng.step(0.1, 0.8) as f32,
                        },
                        text: text("note"),
                        box_style: None,
                        align: Default::default(),
                        angle_degrees: None,
                    }));
            } else {
                c.annotations.items.pop();
            }
            ("annotation", [false, false])
        }
        5 => {
            c.annotations.visible = !c.annotations.visible;
            ("annotation visibility", [false, false])
        }
        6 => {
            c.picked_data = (rng.below(3) != 0).then(|| {
                DataSelectionsConfig::new()
                    .with_visible(true)
                    .with_refs(vec![PickedDataRef::Point {
                        source_id: None,
                        series_id: if rng.below(2) == 0 { "s0" } else { "s1" }.into(),
                        point_index: rng.below(POINTS as u64) as usize,
                    }])
                    .with_highlight_color(ring(rng))
            });
            ("pick", [false, false])
        }
        7 => {
            // An element every active layer registers, resolved on the
            // active layer the scene has at the refresh.
            const SELECTABLE: [&str; 5] = [
                "data_area",
                "legend",
                "chart_title",
                "axis_bottom",
                "tick_labels_bottom",
            ];
            scene.selection = match scene.selection {
                None => Some(SELECTABLE[rng.below(SELECTABLE.len() as u64) as usize]),
                Some(_) => None,
            };
            ("selection box", [false, false])
        }
        8 => {
            c.set_active_layer(match c.active_layer() {
                LayerRef::Base => LayerRef::Overlay(0),
                _ => LayerRef::Base,
            });
            ("active layer", [false, false])
        }
        9 => {
            let min = c.bottom_x.min + rng.step(0.02, 0.2);
            let mut chart = Chart::new(c.clone());
            chart.set_x_range(min, min + 1.0);
            *c = chart.config().clone();
            ("x range (shared)", [true, true])
        }
        10 => {
            let min = c.left_y.min + rng.step(0.02, 0.2);
            let mut chart = Chart::new(c.clone());
            chart.set_y_range(min, min + 1.0);
            *c = chart.config().clone();
            ("base y range", [true, false])
        }
        11 => {
            let axis = &mut c.overlays[0].y_axis;
            axis.min += rng.step(1.0, 10.0);
            axis.max = axis.min + 60.0;
            ("overlay y range", [false, true])
        }
        12 => {
            if let DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(_),
                line: Some(line),
                errors: None,
                ..
            }) = &mut scene.series[0].render_type
            {
                line.line_width = if line.line_width > 3.0 { 1.5 } else { 4.0 };
            }
            ("base series", [true, false])
        }
        13 => {
            if let DataRenderType::Xy(crate::data_config::XySeries {
                scatter: Some(scatter),
                line: Some(_),
                errors: None,
                ..
            }) = &mut scene.series[1].render_type
            {
                scatter.point_size = if scatter.point_size > 7.0 { 5.0 } else { 9.0 };
            }
            ("overlay series", [false, true])
        }
        14 => {
            scene.columns[1].1 = wave(rng.step(0.0, 6.0) as f32, 1.0);
            ("base column", [true, false])
        }
        15 => {
            scene.columns[2].1 = wave(rng.step(0.0, 6.0) as f32, 60.0);
            ("overlay column", [false, true])
        }
        16 => {
            scene.columns[3].1 = wave(rng.step(0.0, 6.0) as f32, 1.0);
            ("unread column", [false, false])
        }
        _ => {
            c.left_y.out_margin = if c.left_y.out_margin > 40.0 {
                30.0
            } else {
                56.0
            };
            ("plot area (shared)", [true, true])
        }
    }
}

// Random edit sequences over a document with an overlay layer. After every
// edit each panel draws its bodies again exactly when the edit reaches its
// data layer, and the frame is bit-identical to a renderer that draws the
// final state from nothing. An unchanged repaint follows every few edits.
#[test]
fn random_edit_sequences_match_a_render_from_nothing_bit_for_bit() {
    let _fonts = font_lock();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    for (seed, samples, steps) in [
        (0x9E37_79B9_7F4A_7C15u64, 1, 40),
        (0xD1B5_4A32, 1, 40),
        (0x5EED, 4, 24),
    ] {
        let mut rng = Rng(seed);
        let mut scene = Scene::new();
        let mut r = renderer(format, samples);
        scene.upload(&mut r);
        let id = r
            .register_chart(scene.config.clone(), scene.series.clone())
            .unwrap();
        let mut view = r
            .create_chart_view(
                &Chart::new(scene.config.clone()),
                PANEL,
                crate::ViewOptions::new(),
            )
            .unwrap();
        prepare(&mut r, id, &mut view);
        let serials = |r: &Renderer, view: &ChartView| {
            [
                r.resident_display_serial(view).unwrap(),
                r.resident_display_serial(&view.overlay_views[0]).unwrap(),
            ]
        };
        let mut held = serials(&r, &view);
        for step in 0..steps {
            let (name, expected, column) = random_edit(&mut rng, &mut scene);
            let context = format!("seed {seed:#x} {samples}x step {step} ({name})");
            if let Some(index) = column {
                let (id, data) = &scene.columns[index];
                r.upsert_column(*id, &column_of(data)).unwrap();
            }
            r.set_chart_series(id, scene.series.clone()).unwrap();
            r.set_chart_config(id, scene.config.clone()).unwrap();
            r.refresh_axis(
                &mut view,
                &Chart::new(scene.config.clone()),
                PANEL,
                crate::AxisRefresh::new().with_selected(scene.selection),
            )
            .unwrap();
            let frame = prepare(&mut r, id, &mut view);
            let now = serials(&r, &view);
            let drawn = [now[0] != held[0], now[1] != held[1]];
            assert_eq!(drawn, expected, "{context}: panels drawn again");
            held = now;
            let pixels = try_paint(&r, &frame, samples, (PANEL.width, PANEL.height)).unwrap();
            drop(frame);
            assert!(
                pixels == fresh_pixels(&scene, format, samples),
                "{context}: differs from a render from nothing"
            );
            if step % 5 == 4 {
                let frame = prepare(&mut r, id, &mut view);
                assert_eq!(serials(&r, &view), held, "{context}: repaint drew again");
                assert!(
                    try_paint(&r, &frame, samples, (PANEL.width, PANEL.height)).unwrap() == pixels,
                    "{context}: repaint changed the frame"
                );
            }
        }
    }
}

#[cfg(feature = "serde")]
#[path = "resident_display_mutation_tests.rs"]
mod mutation;

/// A chart drawn through `draw_registered` with a display set paints the same
/// pixels as the direct draw of its placed config with styles at the display
/// scale through a view at that scale, which is what the browser product drew
/// before (#160). Checked at a
/// shrinking, an equal and a growing surface.
#[test]
fn a_registered_display_paints_the_placed_document_at_its_scale() {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    for surface in [(160, 120), (320, 240), (640, 480)] {
        let mut r = renderer(format, 1);
        let config = base_config();
        let declarations = vec![series("a", "a"), series("b", "b")];
        let id = r
            .register_chart(config.clone(), declarations.clone())
            .unwrap();
        r.set_chart_display(id, Some(surface)).unwrap();

        let (placed, panel_rect, scale) = crate::display_config_for_surface(&config, surface);
        let (display, display_rect, display_scale) = r.chart_display_config(id).unwrap();
        assert_eq!(*display, placed);
        assert_eq!((display_rect, display_scale), (panel_rect, scale));

        let chart = Chart::new(placed.clone());
        let mut view = r
            .create_chart_view(&chart, panel_rect, crate::ViewOptions::new())
            .unwrap();
        let registered = prepare(&mut r, id, &mut view);
        let registered = try_paint(&r, &registered, 1, surface).unwrap();

        let styles: Vec<ChartStyle> = declarations
            .iter()
            .map(|s| {
                r.create_style_for_series(s, crate::StyleOptions::new().with_display_scale(scale))
                    .unwrap()
            })
            .collect();
        let direct_series: Vec<Series<'_>> = declarations
            .iter()
            .zip(&styles)
            .map(|(config, style)| Series { config, style })
            .collect();
        // The placed config's pixels carry the display scale, so the direct
        // draw passes it to its view, as a host showing a placed document
        // does: the rasters snap at that scale and text is hinted only at
        // 1x (#357).
        let mut direct_view = r
            .create_chart_view(
                &chart,
                panel_rect,
                crate::ViewOptions::new().with_display_scale(scale),
            )
            .unwrap();
        let direct = r
            .prepare(&mut [ChartDrawItem {
                view: &mut direct_view,
                chart: &Chart::new(placed.clone()),
                series: &direct_series,
            }])
            .unwrap();
        let direct = try_paint(&r, &direct, 1, surface).unwrap();
        assert_eq!(registered, direct, "surface {surface:?}");
    }
}

/// Setting a display changes how the chart is drawn, not the chart: a fit
/// token stays current, and the render stamp moves. The placed config follows
/// a config edit.
#[test]
fn a_registered_display_follows_the_config_and_keeps_fit_tokens() {
    let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, 1);
    let id = r
        .register_chart(base_config(), vec![series("a", "a")])
        .unwrap();
    let token = r.begin_fit_commit(id).unwrap();
    let stamp = r.chart_render_stamp(id).unwrap();
    r.set_chart_display(id, Some((640, 480))).unwrap();
    assert_eq!(r.begin_fit_commit(id).unwrap(), token);
    assert_ne!(r.chart_render_stamp(id).unwrap(), stamp);

    let mut edited = base_config();
    edited.bottom_x.max = 2.0;
    r.set_chart_config(id, edited.clone()).unwrap();
    let (display, _, _) = r.chart_display_config(id).unwrap();
    assert_eq!(
        *display,
        crate::display_config_for_surface(&edited, (640, 480)).0
    );

    // Clearing the display draws the stored document again.
    r.set_chart_display(id, None).unwrap();
    let (display, rect, scale) = r.chart_display_config(id).unwrap();
    assert_eq!(*display, edited);
    assert_eq!((rect, scale), (PANEL, 1.0));
}

/// A series whose source is not resident is skipped by the registered draw,
/// and the rest of the chart still prepares (#160).
#[test]
fn a_registered_draw_skips_a_series_without_a_resident_source() {
    let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, 1);
    r.register_streamed_columns(vec![crate::StreamColumn {
        id: "s".into(),
        len: 100,
        encoding: crate::StreamEncoding::HiLoF32,
        replay: crate::StreamReplay::Sequential,
        revision: 1,
        statistics: crate::StreamStatistics::Unknown,
    }])
    .unwrap();
    let id = r
        .register_chart(
            base_config(),
            vec![series("a", "a"), declaration("streamed", "s", "s")],
        )
        .unwrap();
    r.set_chart_display(id, Some((320, 240))).unwrap();
    let chart = Chart::new(r.chart_config(id).unwrap().clone());
    let mut view = r
        .create_chart_view(&chart, PANEL, crate::ViewOptions::new())
        .unwrap();
    let frame = prepare(&mut r, id, &mut view);
    assert_eq!(frame.items.len(), 1);
    assert_eq!(
        frame.items[0].series.len(),
        1,
        "only the resident series is drawn"
    );
}

/// A chart (#573) at `panel` drawing one series of `kind`: on a 3D chart a
/// surface, a 3D line or 3D markers, whose box takes the colour bar's range
/// as its z range; `flat` is the rectangular chart's line with markers, and
/// `noted` is `flat` with an annotation; `lit` is the surface with the
/// panel's outline and ambient occlusion on (#564). `with_series` false
/// registers the same chart without it.
fn edge_chart(
    r: &mut Renderer,
    panel: Rect,
    kind: &str,
    with_series: bool,
) -> (ChartId, ChartView) {
    use crate::data_config::{
        DataScatterStyleConfig, FieldFillConfig, FieldSeries, FillMode, MatrixOrientation,
        MatrixRef, Shading, XySeries,
    };
    const GRID: usize = 9;
    let grid: Vec<f32> = (0..GRID).map(|i| i as f32 / (GRID - 1) as f32).collect();
    let mut matrix = Vec::with_capacity(GRID);
    for (i, x) in grid.iter().enumerate() {
        let id = format!("g{i}");
        let column: Vec<f32> = grid
            .iter()
            .map(|y| (-((x - 0.5).powi(2) + (y - 0.5).powi(2)) * 6.0).exp())
            .collect();
        r.upsert_column(&id, &column).unwrap();
        matrix.push(id);
    }
    r.upsert_column("g", &grid).unwrap();
    let rising: Vec<f32> = grid.iter().map(|t| 0.2 + 0.6 * t).collect();
    r.upsert_column("gz", &rising).unwrap();
    let falling: Vec<f32> = grid.iter().map(|t| 0.9 - 0.8 * t).collect();
    r.upsert_column("gw", &falling).unwrap();
    let mut config = base_config();
    config.chart_area = ChartArea(panel);
    let mut colorbar = crate::default::default_colorbar_options();
    colorbar.axis.min = 0.0;
    colorbar.axis.max = 1.0;
    config.colorbar = Some(colorbar);
    if kind != "flat" && kind != "noted" {
        config.set_view_3d(Some(crate::View3d::default()));
    }
    if kind == "lit" {
        let view = config.view_3d_mut().unwrap();
        view.outline = Some(crate::view3d::Outline3d::new().with_width(3.0));
        view.ambient_occlusion = Some(
            crate::view3d::AmbientOcclusion::new()
                .with_radius(30.0)
                .with_strength(1.0),
        );
    }
    if kind == "noted" {
        config.annotations.visible = true;
        config
            .annotations
            .items
            .push(Annotation::new(AnnotationKind::Text {
                anchor: Anchor::Ratio { x: 0.45, y: 0.4 },
                text: text("a note across the clip"),
                box_style: None,
                align: Default::default(),
                angle_degrees: None,
            }));
    }
    let line = DataLineStyleConfig::new()
        .with_line_style(LineStylePreset::Solid)
        .with_line_color(Color::new(0.1, 0.2, 0.6, 1.0))
        .with_line_width(4.0)
        .with_fill(None)
        .with_fill_color(None)
        .with_interpolation(crate::data_config::LineInterpolation::Linear);
    let markers = DataScatterStyleConfig::new()
        .with_point_color(Color::new(0.8, 0.2, 0.1, 1.0))
        .with_point_shape(crate::ScatterShape::CircleFilled)
        .with_point_size(12.0)
        .with_point_style_table(None)
        .with_point_style_index_column(None)
        .with_point_style_overrides(None)
        .with_point_color_map(None)
        .with_point_size_map(None);
    let series = match kind {
        "surface" | "lit" => SeriesConfig::new(
            kind,
            "g",
            "g",
            DataRenderType::Field(
                FieldSeries::new(MatrixRef::new(
                    matrix.into_iter().map(Into::into).collect(),
                    MatrixOrientation::ColumnsAreX,
                ))
                .with_fill(Some(
                    FieldFillConfig::new()
                        .with_mode(FillMode::Continuous)
                        .with_shading(Shading::Interpolated)
                        .with_opacity(1.0),
                )),
            ),
        ),
        "line" => SeriesConfig::new(kind, "g", "gw", DataRenderType::Xy(XySeries::line(line)))
            .with_z_column(Some("gz".into())),
        "points" => SeriesConfig::new(
            kind,
            "g",
            "gw",
            DataRenderType::Xy(XySeries::new(Some(markers), None)),
        )
        .with_z_column(Some("gz".into())),
        "flat" | "noted" => series(kind, "a"),
        _ => unreachable!("a series kind of the test"),
    };
    let series = if with_series {
        vec![series]
    } else {
        Vec::new()
    };
    let id = r.register_chart(config.clone(), series).unwrap();
    let view = r
        .create_chart_view(&Chart::new(config), panel, crate::ViewOptions::new())
        .unwrap();
    (id, view)
}

// A 3D panel that reaches past the target's right or bottom edge, or both,
// draws its data clipped to the target (#573): surfaces, 3D lines and 3D
// markers alike, at 1x and 4x. Every pixel it covers, chrome and data, is
// the pixel of the same frame painted into a target that holds the whole
// panel, byte for byte, at an even and an odd offset, and a pick on the
// visible part finds the series. A rectangular panel blits its cached
// bodies the same way (#581), so it is the uncut draw byte for byte too.
#[test]
fn a_3d_panel_past_the_target_edge_draws_its_data_clipped() {
    let _fonts = font_lock();
    for samples in [1, 4] {
        let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, samples);
        r.enable_gpu_picking_now().unwrap();
        for (x, y) in [(40, 30), (41, 33)] {
            let panel = Rect {
                x,
                y,
                width: PANEL.width,
                height: PANEL.height,
            };
            let whole = (x + PANEL.width + 20, y + PANEL.height + 20);
            let cut = (x + PANEL.width - 70, y + PANEL.height - 60);
            for kind in ["surface", "line", "points", "flat"] {
                let (id, mut view) = edge_chart(&mut r, panel, kind, true);
                let (bare, mut bare_view) = edge_chart(&mut r, panel, kind, false);
                let frame = prepare(&mut r, id, &mut view);
                assert!(
                    frame
                        .items
                        .iter()
                        .all(|item| item.resident_display.is_some()),
                    "{kind}: the panel has its composite"
                );
                let bare_frame = prepare(&mut r, bare, &mut bare_view);
                let full = try_paint(&r, &frame, samples, whole).unwrap();
                for size in [(cut.0, whole.1), (whole.0, cut.1), cut] {
                    let context = format!("{kind} at ({x}, {y}) {samples}x in {size:?}");
                    let clipped = try_paint(&r, &frame, samples, size).unwrap();
                    let without = try_paint(&r, &bare_frame, samples, size).unwrap();
                    let row = |image: &[u8], width: u32, at: u32| {
                        let start = (at * width * 4) as usize;
                        image[start..start + (size.0 * 4) as usize].to_vec()
                    };
                    for at in 0..size.1 {
                        assert!(
                            row(&clipped, size.0, at) == row(&full, whole.0, at),
                            "{context}: row {at} differs from the panel drawn whole"
                        );
                    }
                    // The data is drawn: a pixel the series inks, with its
                    // four neighbours, lies in the visible part.
                    let inked = |px: u32, py: u32| {
                        let i = ((py * size.0 + px) * 4) as usize;
                        clipped[i..i + 4] != without[i..i + 4]
                    };
                    let (px, py) = (x + 1..size.0 - 1)
                        .flat_map(|px| (y + 1..size.1 - 1).map(move |py| (px, py)))
                        .find(|&(px, py)| {
                            inked(px, py)
                                && inked(px - 1, py)
                                && inked(px + 1, py)
                                && inked(px, py - 1)
                                && inked(px, py + 1)
                        })
                        .unwrap_or_else(|| panic!("{context}: no data drawn"));
                    let picked = r
                        .pick_chart(
                            id,
                            GpuPickRequest::new(
                                [px as f32 + 0.5, py as f32 + 0.5],
                                panel,
                                1.0,
                                2.0,
                            ),
                        )
                        .unwrap()
                        .resolve_full_blocking()
                        .unwrap();
                    assert_eq!(
                        picked.owner.map(|owner| owner.series_id).as_deref(),
                        Some(kind),
                        "{context}: the pick at ({px}, {py}) finds the series"
                    );
                }
                drop((frame, bare_frame));
                r.remove_chart(id).unwrap();
                r.remove_chart(bare).unwrap();
            }
        }
    }
}

// A 3D panel with its lighting pass on (#564: outline and ambient
// occlusion) that reaches past the target's edge draws clipped with the
// effects (#573): the pass runs in the panel's composite, which the clipped
// panel blits. Every pixel it covers is the pixel of the same frame painted
// into a target that holds the whole panel, byte for byte, at an even and
// an odd offset, 1x and 4x, and the effects change pixels in the visible
// part.
#[test]
fn a_lit_3d_panel_past_the_target_edge_draws_clipped_with_its_effects() {
    let _fonts = font_lock();
    for samples in [1, 4] {
        let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, samples);
        for (x, y) in [(40, 30), (41, 33)] {
            let panel = Rect {
                x,
                y,
                width: PANEL.width,
                height: PANEL.height,
            };
            let whole = (x + PANEL.width + 20, y + PANEL.height + 20);
            let cut = (x + PANEL.width - 70, y + PANEL.height - 60);
            let (lit, mut lit_view) = edge_chart(&mut r, panel, "lit", true);
            let (plain, mut plain_view) = edge_chart(&mut r, panel, "surface", true);
            let frame = prepare(&mut r, lit, &mut lit_view);
            let plain_frame = prepare(&mut r, plain, &mut plain_view);
            let full = try_paint(&r, &frame, samples, whole).unwrap();
            for size in [(cut.0, whole.1), (whole.0, cut.1), cut] {
                let context = format!("lit at ({x}, {y}) {samples}x in {size:?}");
                let clipped = try_paint(&r, &frame, samples, size).unwrap();
                let unlit = try_paint(&r, &plain_frame, samples, size).unwrap();
                for at in 0..size.1 {
                    let row = |image: &[u8], width: u32| {
                        let start = (at * width * 4) as usize;
                        image[start..start + (size.0 * 4) as usize].to_vec()
                    };
                    assert!(
                        row(&clipped, size.0) == row(&full, whole.0),
                        "{context}: row {at} differs from the panel drawn whole"
                    );
                }
                let changed = clipped
                    .chunks_exact(4)
                    .zip(unlit.chunks_exact(4))
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(
                    changed > 200,
                    "{context}: the effects draw in the visible part ({changed} pixels)"
                );
            }
            drop((frame, plain_frame));
            r.remove_chart(lit).unwrap();
            r.remove_chart(plain).unwrap();
        }
    }
}

// A host clip (#581) cuts a paint, and changes nothing else: with a clip
// inside the panel, across its data area, every pixel inside the clip is
// the pixel of the unclipped paint, byte for byte, and every pixel outside
// it keeps the target's clear colour. The grid, the series (cached and
// drawn directly), the decoration, the annotation overlay and a 3D panel's
// composite are all cut, at 1x and 4x, at an even and an odd offset. A clip
// that misses the panel, and one that misses the target, record nothing.
// At 4x on llvmpipe, which applies the scissor per sample, the one-pixel
// ring on the clip's edge is not compared; every other adapter compares it.
#[test]
fn a_host_clip_cuts_the_paint_and_leaves_the_rest_untouched() {
    let _fonts = font_lock();
    for samples in [1, 4] {
        let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, samples);
        let edge_ring = samples > 1 && r.device.adapter_info().name.contains("llvmpipe");
        for (x, y) in [(40, 30), (41, 33)] {
            let panel = Rect {
                x,
                y,
                width: PANEL.width,
                height: PANEL.height,
            };
            let size = (x + PANEL.width + 20, y + PANEL.height + 20);
            let clip = Rect {
                x: x + PANEL.width / 3 + 1,
                y: y + PANEL.height / 4,
                width: PANEL.width / 2,
                height: PANEL.height / 2 + 1,
            };
            let blank = vec![255u8; (size.0 * size.1 * 4) as usize];
            for (kind, direct) in [
                ("flat", false),
                ("flat", true),
                ("noted", false),
                ("surface", false),
                ("lit", false),
            ] {
                let context = format!("{kind} (direct {direct}) at ({x}, {y}) {samples}x");
                let (id, mut view) = edge_chart(&mut r, panel, kind, true);
                let mut frame = prepare(&mut r, id, &mut view);
                if direct {
                    for item in &mut frame.items {
                        item.resident_display = None;
                    }
                }
                let whole = try_paint(&r, &frame, samples, size).unwrap();
                let clipped = try_paint(
                    &r,
                    &frame,
                    samples,
                    crate::PaintTarget::new(size).with_clip(clip),
                )
                .unwrap();
                let mut inked = 0usize;
                for py in 0..size.1 {
                    for px in 0..size.0 {
                        let i = ((py * size.0 + px) * 4) as usize;
                        let inside = px >= clip.x
                            && px < clip.x + clip.width
                            && py >= clip.y
                            && py < clip.y + clip.height;
                        // llvmpipe applies a multisampled pass's scissor
                        // per sample when it is smaller than the viewport,
                        // so there, and only there, the ring of pixels on
                        // the clip's edge is left out of the 4x comparison.
                        let near = |v: u32, lo: u32, hi: u32| {
                            v + 1 == lo || v == lo || v + 1 == hi || v == hi
                        };
                        if edge_ring
                            && px + 1 >= clip.x
                            && px <= clip.x + clip.width
                            && py + 1 >= clip.y
                            && py <= clip.y + clip.height
                            && (near(px, clip.x, clip.x + clip.width)
                                || near(py, clip.y, clip.y + clip.height))
                        {
                            continue;
                        }
                        let want = if inside {
                            &whole[i..i + 4]
                        } else {
                            &blank[i..i + 4]
                        };
                        assert!(
                            &clipped[i..i + 4] == want,
                            "{context}: pixel ({px}, {py}), inside the clip: {inside}: {:?} for {want:?}, clip {clip:?}",
                            &clipped[i..i + 4]
                        );
                        inked += usize::from(inside && whole[i..i + 4] != blank[i..i + 4]);
                    }
                }
                assert!(inked > 1000, "{context}: the clip holds ink ({inked} px)");
                // The paint above the clip: the whole panel still differs
                // from the clipped one, so the clip did cut something.
                assert!(whole != clipped, "{context}: the clip cut the panel");
                for (name, miss) in [
                    (
                        "beside the panel",
                        Rect {
                            x: 0,
                            y: 0,
                            width: x,
                            height: size.1,
                        },
                    ),
                    (
                        "outside the target",
                        Rect {
                            x: size.0 + 5,
                            y: 0,
                            width: 50,
                            height: 50,
                        },
                    ),
                ] {
                    let nothing = try_paint(
                        &r,
                        &frame,
                        samples,
                        crate::PaintTarget::new(size).with_clip(miss),
                    )
                    .unwrap();
                    assert!(nothing == blank, "{context}: a clip {name} records nothing");
                }
                drop(frame);
                r.remove_chart(id).unwrap();
            }
        }
    }
}

// A chart placed partly left of or above the target (#581) keeps its place
// and size and is cut by the target, as it is on the right and bottom
// (#573): painted with a negative offset, every pixel left on the target is
// the pixel of the same frame painted without one, moved by the offset, and
// the rest of the target keeps its clear colour. Out through the top, the
// left and both, at an even and an odd offset, 1x and 4x, for a rectangular
// chart, an annotated one and 3D panels (a surface, 3D markers), byte for
// byte: every cut panel blits its cached bodies. A pick at the prepared
// position of a visible data pixel finds the series.
#[test]
fn a_chart_left_of_or_above_the_target_keeps_its_place_and_is_cut() {
    let _fonts = font_lock();
    for samples in [1, 4] {
        let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, samples);
        r.enable_gpu_picking_now().unwrap();
        let panel = Rect {
            x: 40,
            y: 30,
            width: PANEL.width,
            height: PANEL.height,
        };
        let size = (panel.x + PANEL.width + 20, panel.y + PANEL.height + 20);
        for kind in ["flat", "noted", "surface", "points", "lit"] {
            let series = if kind == "noted" { "noted" } else { kind };
            let (id, mut view) = edge_chart(&mut r, panel, kind, true);
            let (bare, mut bare_view) = edge_chart(&mut r, panel, kind, false);
            let frame = prepare(&mut r, id, &mut view);
            let bare_frame = prepare(&mut r, bare, &mut bare_view);
            let whole = try_paint(&r, &frame, samples, size).unwrap();
            for (dx, dy) in [
                (0, 110),
                (130, 0),
                (130, 110),
                (131, 113),
                (0, 113),
                (131, 0),
            ] {
                let context = format!("{kind} moved by (-{dx}, -{dy}) {samples}x");
                let to = crate::PaintTarget::new(size).with_offset([-(dx as i32), -(dy as i32)]);
                let moved = try_paint(&r, &frame, samples, to).unwrap();
                let without = try_paint(&r, &bare_frame, samples, to).unwrap();
                for py in 0..size.1 {
                    for px in 0..size.0 {
                        let i = ((py * size.0 + px) * 4) as usize;
                        let got = &moved[i..i + 4];
                        if px + dx < size.0 && py + dy < size.1 {
                            let j = (((py + dy) * size.0 + px + dx) * 4) as usize;
                            let want = &whole[j..j + 4];
                            assert!(
                                got == want,
                                "{context}: pixel ({px}, {py}) is the unmoved frame's: \
                                 {got:?} for {want:?}"
                            );
                        } else {
                            assert!(
                                got == [255u8; 4],
                                "{context}: pixel ({px}, {py}) beyond the moved target is clear"
                            );
                        }
                    }
                }
                // A data pixel on the visible part, picked at its prepared
                // position.
                let inked = |px: u32, py: u32| {
                    let i = ((py * size.0 + px) * 4) as usize;
                    moved[i..i + 4] != without[i..i + 4]
                };
                let (px, py) = (1..size.0 - dx - 1)
                    .flat_map(|px| (1..size.1 - dy - 1).map(move |py| (px, py)))
                    .find(|&(px, py)| {
                        inked(px, py)
                            && inked(px - 1, py)
                            && inked(px + 1, py)
                            && inked(px, py - 1)
                            && inked(px, py + 1)
                    })
                    .unwrap_or_else(|| panic!("{context}: no data drawn"));
                let picked = r
                    .pick_chart(
                        id,
                        GpuPickRequest::new(
                            [(px + dx) as f32 + 0.5, (py + dy) as f32 + 0.5],
                            panel,
                            1.0,
                            2.0,
                        ),
                    )
                    .unwrap()
                    .resolve_full_blocking()
                    .unwrap();
                assert_eq!(
                    picked.owner.map(|owner| owner.series_id).as_deref(),
                    Some(series),
                    "{context}: the pick at ({px}, {py}) finds the series"
                );
            }
            drop((frame, bare_frame));
            r.remove_chart(id).unwrap();
            r.remove_chart(bare).unwrap();
        }
    }
}

// `PaintTarget::place` (#581) never changes a chart's size, wherever its
// corner lies: the squeeze of a chart partly off the target came from
// clamping its far edge instead of moving it. The prepared rectangle moved
// by the offset is the chart at its corner, and the scissor is that
// rectangle cut by the target. `with_clip_at` keeps the part of a signed
// clip on the target.
#[test]
fn paint_target_place_keeps_the_size_and_the_corner() {
    let target = crate::PaintTarget::new((800, 600));
    let size = (400u32, 300u32);
    for corner in [
        [10, 20],
        [0, 0],
        [-25, 40],
        [40, -25],
        [-399, -299],
        [-1000, -1000],
        [790, 590],
        [5000, 5000],
        [i32::MIN, i32::MAX],
    ] {
        let (area, placed) = target.place(corner, size);
        assert_eq!((area.width, area.height), size, "{corner:?}: the size");
        assert_eq!(
            placed.origin(area),
            [i64::from(corner[0]), i64::from(corner[1])],
            "{corner:?}: the corner"
        );
        assert_eq!(placed.size(), (800, 600));
        // The scissor is the chart's rectangle cut by the target.
        let x0 = i64::from(corner[0]).clamp(0, 800);
        let y0 = i64::from(corner[1]).clamp(0, 600);
        let x1 = (i64::from(corner[0]) + 400).clamp(0, 800);
        let y1 = (i64::from(corner[1]) + 300).clamp(0, 600);
        let want = (x1 > x0 && y1 > y0).then(|| Rect {
            x: x0 as u32,
            y: y0 as u32,
            width: (x1 - x0) as u32,
            height: (y1 - y0) as u32,
        });
        assert_eq!(placed.clamp(area), want, "{corner:?}: the scissor");
    }
    let clip = |corner, size| target.with_clip_at(corner, size).clip().unwrap();
    assert_eq!(
        clip([-40, 100], (300, 200)),
        Rect {
            x: 0,
            y: 100,
            width: 260,
            height: 200
        }
    );
    assert_eq!(
        clip([50, 60], (70, 80)),
        Rect {
            x: 50,
            y: 60,
            width: 70,
            height: 80
        }
    );
    // A clip wholly left of the target is empty there: nothing is drawn.
    let gone = target.with_clip_at([-500, 0], (100, 100));
    assert_eq!(gone.clip().unwrap().width, 0);
    assert_eq!(
        gone.clamp(Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600
        }),
        None
    );
}

/// The split scene (#978): an area under a line with markers, a dashed line
/// with markers and a plain wide line, so a split pass cuts strokes inside
/// a series, between series, and around a fill and markers. A broken x
/// axis draws the data in two pieces, and a picked point and a text
/// annotation lie over the strokes, so a draw that moves to another window
/// of a split export changes the image. With `glass`, a translucent line
/// drawn as one shape (#1028) lies between the dashed and the plain one,
/// so the split also cuts inside and around its coverage pass, and the
/// export draws the panel through its composite as the screen does.
fn split_scene(r: &mut Renderer, glass: bool) -> ChartId {
    let mut filled = series("filled", "a");
    let mut dashed = series("dashed", "c");
    let mut glass_line = declaration("glass", "x", "c");
    let mut plain = declaration("plain", "x", "b");
    fn line(s: &mut SeriesConfig) -> &mut crate::data_config::DataLineStyleConfig {
        match &mut s.render_type {
            DataRenderType::Xy(xy) => xy.line.as_mut().unwrap(),
            _ => unreachable!("the scene is all lines"),
        }
    }
    let area = line(&mut filled);
    area.fill = Some(crate::data_config::LineFill::ToBaseline(0.0));
    area.fill_color = Some(Color::new(0.2, 0.8, 0.4, 0.5));
    line(&mut dashed).line_style = LineStylePreset::Dash;
    line(&mut plain).line_width = 5.0;
    line(&mut glass_line).line_width = 6.0;
    line(&mut glass_line).line_color = Color::new(0.8, 0.1, 0.5, 0.5);
    let mut config = base_config();
    config.left_y.max = 60.0;
    config.bottom_x.breaks = Some(
        crate::config::AxisBreaks::new()
            .with_ranges(vec![crate::config::AxisBreak::new(0.45, 0.55)]),
    );
    config.picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "filled".into(),
                point_index: 3,
            }])
            .with_highlight_color(Color::new(1.0, 0.5, 0.0, 1.0)),
    );
    config.annotations.items = vec![Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Ratio { x: 0.3, y: 0.4 },
        text: RichText::plain("over the lines", Color::BLACK, 12.0, ""),
        box_style: Some(Default::default()),
        align: Default::default(),
        angle_degrees: None,
    })];
    let config_series = if glass {
        // More translucent lines than one coverage pass holds (four), so
        // the scene crosses a group boundary, with strokes drawn as pieces
        // between them.
        let more = (0..4).map(|k| {
            let mut extra = declaration(&format!("glass{k}"), "x", ["a", "c"][k % 2]);
            line(&mut extra).line_width = 3.0 + k as f32;
            line(&mut extra).line_color = Color::new(0.2 * k as f32, 0.6, 0.3, 0.4);
            extra
        });
        let mut all = vec![filled, glass_line, dashed];
        all.extend(more);
        all.push(plain);
        all
    } else {
        vec![filled, dashed, plain]
    };
    r.register_chart(config, config_series).unwrap()
}

/// What one renderer draws of the split scene: the resident display painted
/// into the target, the exports at 1x and 2x, and the owner a pick finds on
/// a grid over the plot (the ink mask).
fn split_outputs(
    samples: u32,
    budget: Option<u64>,
    glass: bool,
) -> (Vec<u8>, Vec<Vec<u8>>, Vec<String>) {
    let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, samples);
    r.caps.stroke_split = budget.map(|budget| (budget, budget));
    let id = split_scene(&mut r, glass);
    let mut view = r
        .create_chart_view(
            &Chart::new(r.chart_config(id).unwrap().clone()),
            PANEL,
            crate::ViewOptions::new(),
        )
        .unwrap();
    let frame = prepare(&mut r, id, &mut view);
    let painted = try_paint(&r, &frame, samples, (PANEL.width, PANEL.height)).unwrap();
    drop(frame);
    let exports = [1.0, 2.0]
        .map(|scale| {
            r.export_rgba_blocking(
                crate::ExportSource::Registered(id),
                crate::ExportOptions::document(scale),
            )
            .unwrap()
            .rgba
        })
        .to_vec();
    let mut picks = Vec::new();
    for py in (40..PANEL.height - 30).step_by(12) {
        for px in (30..PANEL.width - 30).step_by(12) {
            let picked = r
                .pick_chart(
                    id,
                    GpuPickRequest::new([px as f32 + 0.5, py as f32 + 0.5], PANEL, 1.0, 2.0),
                )
                .unwrap()
                .resolve_full_blocking()
                .unwrap();
            picks.push(format!("{:?}", picked.owner));
        }
    }
    (painted, exports, picks)
}

// #978: an Apple GPU splits a panel's bodies pass past a budget of line
// stroke segments. Forced here on any GPU, every budget draws the image of
// one pass bit for bit, at 1x and 4x: the resident display, the ink mask
// a pick reads, and the PNG export at 1x and 2x, whose single pass splits
// the same way (every draw of the export in its place in the sequence).
// With a line drawn as one shape (#1028) the panel's passes are cut at its
// coverage pass too, which splits at the budget as well.
#[test]
fn a_split_stroke_pass_draws_the_unsplit_image_bit_for_bit() {
    let _fonts = font_lock();
    for (samples, glass) in [(1, false), (4, false), (1, true), (4, true)] {
        let (painted, exports, picks) = split_outputs(samples, None, glass);
        assert!(
            picks.iter().filter(|owner| owner.contains("Some")).count() >= 3,
            "{samples}x: the picks hit the data"
        );
        for budget in [1, 7, 250, 100_000] {
            let passes =
                || super::export::EXPORT_SPLIT_PASSES.load(std::sync::atomic::Ordering::Relaxed);
            let before = passes();
            let split = split_outputs(samples, Some(budget), glass);
            // A panel with a shape draws through its composite, not the
            // export's own pass.
            if budget < 250 && !glass {
                assert!(
                    passes() > before + 2,
                    "{samples}x budget {budget}: the export did not split"
                );
            }
            assert!(
                split.0 == painted,
                "{samples}x budget {budget}: the resident display differs"
            );
            for (scale, (a, b)) in [1, 2].iter().zip(split.1.iter().zip(&exports)) {
                assert!(
                    a == b,
                    "{samples}x budget {budget}: the {scale}x export differs"
                );
            }
            assert_eq!(
                split.2, picks,
                "{samples}x budget {budget}: the picks differ"
            );
        }
    }
}

/// The noisy whole-view line of [`stroke_split_timing`]: `points` values
/// that zigzag over most of the plot height, as a dense recording does.
fn noisy_line(points: usize) -> (Vec<f32>, Vec<f32>) {
    let x = (0..points).map(|i| i as f32 / points as f32).collect();
    let mut state = 0x2545_f491_u32;
    let y = (0..points)
        .map(|i| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let noise = (state >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
            0.5 + (i as f32 * 1e-4).sin() * 0.25 + noise * 0.4
        })
        .collect();
    (x, y)
}

// A measurement, not a check (#978): the resident display of one noisy
// whole-view line, 1200x700 at 4x MSAA, drawn afresh for a few frames at
// each segment count, with each frame's time printed. Counts come from
// FIGGY_TEST_STROKE_SPLIT_COUNTS (comma separated, default 300000,1000000,
// 2000000) and the frame count from FIGGY_TEST_STROKE_SPLIT_FRAMES
// (default 4). FIGGY_TEST_STROKE_SPLIT=off or =<segments> overrides the
// device's split, FIGGY_TEST_STROKE_SPLIT_TRACE=1 prints each split submit.
// The device is opened with the adapter's limits, as a host opens it with
// `request_device_blocking`, so the column pool can hold tens of millions
// of points. Run with --release --ignored --nocapture.
#[test]
#[ignore = "a timing measurement, run by hand"]
fn stroke_split_timing() {
    const SIZE: (u32, u32) = (1200, 700);
    const SAMPLES: u32 = 4;
    let counts: Vec<usize> = std::env::var("FIGGY_TEST_STROKE_SPLIT_COUNTS")
        .unwrap_or_else(|_| "300000,1000000,2000000".into())
        .split(',')
        .map(|n| n.trim().parse().expect("a segment count"))
        .collect();
    let frames_per_count: usize = std::env::var("FIGGY_TEST_STROKE_SPLIT_FRAMES")
        .map(|n| n.trim().parse().expect("a frame count"))
        .unwrap_or(4);
    let _fonts = font_lock();
    for segments in counts {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = crate::gpu_readback::ready_now(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            },
        ))
        .expect("a native adapter request completes at once")
        .expect("a GPU adapter");
        let (device, queue) = data_render::request_device_blocking(&adapter).unwrap();
        let mut r = Renderer::try_new_with_sample_count(
            RendererDevice::new(device, queue).expect("figgy poll thread"),
            wgpu::TextureFormat::Rgba8Unorm,
            ((segments as u64 + 1) * 8).max(1 << 20) + (16 << 20),
            SAMPLES,
        )
        .unwrap();
        let (x, y) = noisy_line(segments + 1);
        r.add_column("x", &x).unwrap();
        r.add_column("y", &y).unwrap();
        drop((x, y));
        let area = Rect {
            x: 0,
            y: 0,
            width: SIZE.0,
            height: SIZE.1,
        };
        let mut config = base_config();
        config.chart_area = ChartArea(area);
        config.legend.visible = false;
        let id = r
            .register_chart(config.clone(), vec![declaration("l", "x", "y")])
            .unwrap();
        let mut frames = Vec::new();
        for _ in 0..frames_per_count {
            let started = std::time::Instant::now();
            // A fresh view draws its bodies again.
            let mut view = r
                .create_chart_view(&Chart::new(config.clone()), area, crate::ViewOptions::new())
                .unwrap();
            let frame = prepare(&mut r, id, &mut view);
            try_paint(&r, &frame, SAMPLES, SIZE).unwrap();
            frames.push(format!("{:.1}", started.elapsed().as_secs_f64() * 1e3));
        }
        println!(
            "{segments:>10} segments, split {:?} | frames ms: {}",
            r.caps.stroke_split,
            frames.join(", ")
        );
    }
}

// ── Four 1-sample passes (#978) ─────────────────────────────────────────

/// A renderer on the one device the library's tests draw four passes on
/// (`device::FOUR_PASS_TEST_DEVICE`), at `samples`; the shared device's
/// renderers draw as the GPU does.
fn four_pass_renderer(samples: u32) -> Renderer {
    let (device, queue) = super::device::four_pass_test_device();
    Renderer::try_new_with_sample_count(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        64 << 20,
        samples,
    )
    .unwrap()
}

/// A renderer on the shared device, as [`four_pass_renderer`] is otherwise.
fn plain_renderer(samples: u32) -> Renderer {
    let (device, queue) = data_render::shared_device().unwrap();
    Renderer::try_new_with_sample_count(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        64 << 20,
        samples,
    )
    .unwrap()
}

/// One scene of the four-pass comparison: its chart and series, over the
/// columns [`four_pass_columns`] adds.
struct FourPassScene {
    name: &'static str,
    chart: Chart,
    series: Vec<SeriesConfig>,
}

const FOUR_PASS_SIZE: (u32, u32) = (360, 260);
const FOUR_PASS_POINTS: usize = 240;

fn four_pass_columns(r: &mut Renderer) {
    let n = FOUR_PASS_POINTS;
    let x: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64 * 10.0).collect();
    r.add_column("x", &x).unwrap();
    // The same samples as angles, for the polar scene.
    let degrees: Vec<f64> = x.iter().map(|t| t * 36.0).collect();
    r.add_column("deg", &degrees).unwrap();
    for k in 0..12 {
        let y: Vec<f64> = x
            .iter()
            .map(|t| k as f64 * 0.8 + 0.35 * (t * 0.9 + k as f64).sin())
            .collect();
        r.add_column(format!("y{k}"), &y).unwrap();
    }
    // Every other sample up: a zigzag, the profile's worst case.
    let zig: Vec<f64> = (0..n).map(|i| if i % 2 == 0 { 2.0 } else { 6.0 }).collect();
    r.add_column("zig", &zig).unwrap();
    let err: Vec<f64> = (0..n).map(|i| 0.2 + 0.1 * (i as f64 * 0.3).sin()).collect();
    r.add_column("err", &err).unwrap();
    // Twenty bins.
    let edges: Vec<f64> = (0..=20).map(|i| i as f64 * 0.5).collect();
    let counts: Vec<f64> = (0..20)
        .map(|i| 1.0 + 4.0 * (i as f64 * 0.4).sin().abs())
        .collect();
    r.add_column("edges", &edges).unwrap();
    r.add_column("counts", &counts).unwrap();
    // A 24 x 18 grid of cell centres.
    let gx: Vec<f64> = (0..24).map(|i| f64::from(i) * 10.0 / 23.0).collect();
    let gy: Vec<f64> = (0..18).map(|j| f64::from(j) * 10.0 / 17.0).collect();
    r.add_column("gx", &gx).unwrap();
    r.add_column("gy", &gy).unwrap();
    for i in 0..24 {
        let column: Vec<f64> = (0..18)
            .map(|j| (f64::from(i) * 0.3).sin() * (f64::from(j) * 0.4).cos())
            .collect();
        r.add_column(format!("g{i}"), &column).unwrap();
    }
}

fn four_pass_chart(name: &str, y: (f64, f64)) -> Chart {
    let mut chart = Chart::sized(FOUR_PASS_SIZE.0, FOUR_PASS_SIZE.1);
    chart.config_mut().chart_title.visible = true;
    chart.config_mut().chart_title.text = text(name);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(y.0, y.1);
    chart.fit_layout();
    chart
}

/// The scenes the four passes are held to the 4x resolve on: every dash
/// preset, thin and dense strokes, markers, fills, error bars, stems,
/// histogram outlines, a heat map under a line, and a polar
/// chart.
fn four_pass_scenes() -> Vec<FourPassScene> {
    use crate::line::LineStylePreset as Dash;
    let presets = [
        Dash::Solid,
        Dash::Dash,
        Dash::Dot,
        Dash::DashDot,
        Dash::DashDotDot,
        Dash::ShortDash,
        Dash::ShortDot,
        Dash::ShortDashDot,
        Dash::LongDash,
        Dash::LongDashDot,
        Dash::LongDashDotDot,
    ];
    let dashes = presets
        .iter()
        .enumerate()
        .map(|(k, preset)| {
            SeriesConfig::line(format!("d{k}"), "x", format!("y{k}"))
                .width(1.5)
                .dash(*preset)
                .color(Color::from_rgb8(30, 60 + 15 * k as u8, 160))
        })
        .collect();
    let thin = [0.5f32, 1.0, 2.0, 3.0]
        .iter()
        .enumerate()
        .map(|(k, width)| {
            SeriesConfig::line(format!("t{k}"), "x", format!("y{}", 2 * k))
                .width(*width)
                .color(Color::from_rgb8(200, 40, 40))
        })
        .chain(std::iter::once(
            SeriesConfig::line("zig", "x", "zig")
                .width(1.0)
                .color(Color::new(0.1, 0.4, 0.9, 0.35)),
        ))
        .collect();
    let markers = [
        crate::ScatterShape::Circle,
        crate::ScatterShape::SquareFilled,
        crate::ScatterShape::Triangle,
        crate::ScatterShape::Star,
    ]
    .iter()
    .enumerate()
    .map(|(k, shape)| {
        SeriesConfig::scatter(format!("m{k}"), "x", format!("y{}", 3 * k))
            .marker(shape.clone(), 5.0 + 2.0 * k as f32)
            .color(Color::new(0.1, 0.3 + 0.1 * k as f32, 0.8, 0.6))
    })
    .collect();
    let fills = vec![
        SeriesConfig::line("area", "x", "y4")
            .fill_to(0.0)
            .color(Color::new(0.2, 0.6, 0.3, 0.8)),
        SeriesConfig::line("step", "x", "y9")
            .fill_to(3.0)
            .width(2.0)
            .color(Color::from_rgb8(120, 40, 160)),
    ];
    let errors = vec![
        SeriesConfig::scatter("e", "x", "y2")
            .marker(crate::ScatterShape::CircleFilled, 3.0)
            .y_errors("err")
            .error_bars(1.0, 4.0),
        SeriesConfig::stem("stem", "x", "y7").color(Color::from_rgb8(40, 40, 40)),
    ];
    let bars = vec![
        SeriesConfig::histogram("h", "edges", "counts").bar_border(Color::BLACK, 1.0),
        SeriesConfig::line("on bars", "x", "y3")
            .width(1.0)
            .color(Color::new(0.9, 0.5, 0.1, 0.7)),
    ];
    let heat = vec![
        SeriesConfig::heatmap(
            "heat",
            "gx",
            "gy",
            crate::data_config::MatrixRef::new(
                (0..24).map(|i| format!("g{i}").into()).collect(),
                crate::data_config::MatrixOrientation::ColumnsAreX,
            ),
        ),
        SeriesConfig::line("over", "x", "y6")
            .width(1.5)
            .color(Color::WHITE),
    ];
    let polar_series = (0..3)
        .map(|k| {
            SeriesConfig::line(format!("p{k}"), "deg", format!("y{}", 4 * k))
                .width(1.5)
                .dash(presets[k])
                .color(Color::from_rgb8(40 + 60 * k as u8, 80, 160))
        })
        .collect();
    let mut polar =
        Chart::sized(FOUR_PASS_SIZE.0, FOUR_PASS_SIZE.1).with_polar(crate::PolarOptions::new());
    polar.set_x_range(0.0, 360.0);
    polar.set_y_range(-1.0, 10.0);
    polar.fit_layout();
    vec![
        FourPassScene {
            name: "dashes",
            chart: four_pass_chart("dashes", (-1.0, 10.0)),
            series: dashes,
        },
        FourPassScene {
            name: "thin",
            chart: four_pass_chart("thin", (-1.0, 10.0)),
            series: thin,
        },
        FourPassScene {
            name: "markers",
            chart: four_pass_chart("markers", (-1.0, 10.0)),
            series: markers,
        },
        FourPassScene {
            name: "fills",
            chart: four_pass_chart("fills", (-1.0, 10.0)),
            series: fills,
        },
        FourPassScene {
            name: "errors",
            chart: four_pass_chart("errors", (-1.0, 10.0)),
            series: errors,
        },
        FourPassScene {
            name: "bars",
            chart: four_pass_chart("bars", (0.0, 6.0)),
            series: bars,
        },
        FourPassScene {
            name: "heat",
            chart: {
                let mut chart = four_pass_chart("heat", (0.0, 10.0));
                chart.config_mut().colorbar = Some(crate::default::default_colorbar_options());
                chart.fit_layout();
                chart
            },
            series: heat,
        },
        FourPassScene {
            name: "polar",
            chart: polar,
            series: polar_series,
        },
    ]
}

/// `scene` registered on `r` and prepared at `scale`, with the view.
fn four_pass_frame(
    r: &mut Renderer,
    scene: &FourPassScene,
    scale: u32,
) -> (PreparedFrame, ChartView, (u32, u32)) {
    let (frame, view, size, _) = four_pass_chart_frame(r, scene, scale);
    (frame, view, size)
}

/// [`four_pass_frame`] with the chart's id.
fn four_pass_chart_frame(
    r: &mut Renderer,
    scene: &FourPassScene,
    scale: u32,
) -> (PreparedFrame, ChartView, (u32, u32), ChartId) {
    let id = r
        .register_chart(scene.chart.config().clone(), scene.series.clone())
        .unwrap();
    let size = (FOUR_PASS_SIZE.0 * scale, FOUR_PASS_SIZE.1 * scale);
    r.chart_mut(id).unwrap().set_display(Some(size)).unwrap();
    let (config, rect, display_scale) = r.chart(id).unwrap().display_config();
    let chart = Chart::new(config.into_owned());
    let mut view = r
        .create_chart_view(
            &chart,
            rect,
            crate::ViewOptions::new().with_display_scale(display_scale),
        )
        .unwrap();
    let frame = prepare(r, id, &mut view);
    (frame, view, size, id)
}

/// The per-pixel largest channel difference of two RGBA images: the mean,
/// the 99.9th percentile, the largest, and the pixels above one level.
fn pixel_differences(a: &[u8], b: &[u8]) -> (f64, u8, u8, usize) {
    let mut diffs: Vec<u8> = a
        .chunks_exact(4)
        .zip(b.chunks_exact(4))
        .map(|(a, b)| {
            a.iter()
                .zip(b)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mean = diffs.iter().map(|&d| f64::from(d)).sum::<f64>() / diffs.len().max(1) as f64;
    let above = diffs.iter().filter(|&&d| d > 1).count();
    diffs.sort_unstable();
    let p999 = diffs[(diffs.len() * 999 / 1000).min(diffs.len() - 1)];
    (mean, p999, *diffs.last().unwrap_or(&0), above)
}

/// The cached display of each scene against the direct draw of the same
/// frame, which draws the bodies in the host's 4x pass and resolves: the
/// real 4x resolve. On the four-pass device the display is the four passes'
/// average; on the shared device it is a 4x composite, which measures the
/// rounding every cached display already has. `(name, scale, stats)`.
fn four_pass_comparison(r: &mut Renderer) -> Vec<(&'static str, u32, (f64, u8, u8, usize))> {
    four_pass_columns(r);
    let leaks = crate::test_driver_quirks::msaa_scissor_leaks(&r.device, &r.queue);
    let mut out = Vec::new();
    for scene in four_pass_scenes() {
        for scale in [1, 2] {
            let (mut frame, _view, size) = four_pass_frame(r, &scene, scale);
            assert!(
                frame
                    .items
                    .iter()
                    .all(|item| item.resident_display.is_some()),
                "{}: every panel has a display",
                scene.name
            );
            let cached = try_paint(r, &frame, 4, size).unwrap();
            if let Some(dir) = std::env::var_os("FIGGY_FOUR_PASS_IMAGES") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                let tag = if r.caps.four_pass { "four" } else { "msaa" };
                let image = crate::RasterImage {
                    width: size.0,
                    height: size.1,
                    rgba: cached.clone(),
                };
                std::fs::write(
                    dir.join(format!("{}-{scale}x-{tag}.png", scene.name)),
                    crate::encode_png(&image).unwrap(),
                )
                .unwrap();
            }
            for item in &mut frame.items {
                item.resident_display = None;
            }
            let mut direct = try_paint(r, &frame, 4, size).unwrap();
            // On a driver whose 4x draws leak one pixel past a scissor's
            // top and left edges, the direct draw tints the pixels just
            // outside each plot piece, which no correct 4x draw touches:
            // they are not compared.
            if leaks {
                for item in &frame.items {
                    for &piece in item.data_pieces.rects() {
                        for (x, y) in crate::test_driver_quirks::msaa_scissor_leak_pixels(piece) {
                            if x < size.0 && y < size.1 {
                                let at = ((y * size.0 + x) * 4) as usize;
                                direct[at..at + 4].copy_from_slice(&cached[at..at + 4]);
                            }
                        }
                    }
                }
            }
            out.push((scene.name, scale, pixel_differences(&cached, &direct)));
        }
    }
    out
}

// On a device that draws four 1-sample passes (any GPU here, an Apple GPU
// in a host), every flat panel's display is their average, and it stands
// in for the 4x resolve: against the direct 4x draw of the same frame it
// differs by no more than the 4x display itself does (premultiplied UNORM
// rounding, measured on the shared device) plus one level, at the 99.9th
// percentile and in the mean, at 1x and 2x. A pass drawn without the pixel
// centre correction, or not moved, differs by tens of levels along every
// edge.
#[test]
fn four_passes_stand_in_for_the_4x_resolve() {
    let _fonts = font_lock();
    let mut four = four_pass_renderer(4);
    assert!(four.caps.four_pass, "the test device draws four passes");
    let mut plain = plain_renderer(4);
    let measured = four_pass_comparison(&mut four);
    assert!(
        !four.resident_displays.is_empty()
            && four
                .resident_displays
                .iter()
                .all(|display| display.four_pass),
        "every display was drawn in four passes ({} displays)",
        four.resident_displays.len()
    );
    let baseline = four_pass_comparison(&mut plain);
    for ((name, scale, four), (_, _, plain)) in measured.iter().zip(&baseline) {
        eprintln!(
            "{name} {scale}x: four passes mean {:.4} p99.9 {} max {} >1: {}; 4x display mean {:.4} p99.9 {} max {} >1: {}",
            four.0, four.1, four.2, four.3, plain.0, plain.1, plain.2, plain.3
        );
        assert!(
            four.1 <= plain.1 + 1,
            "{name} {scale}x: 99.9th percentile {} against {}",
            four.1,
            plain.1
        );
        assert!(
            four.0 <= plain.0 + 0.05,
            "{name} {scale}x: mean {:.4} against {:.4}",
            four.0,
            plain.0
        );
    }
}

/// The texels of a one-sample texture of 4-byte texels with `COPY_SRC`.
fn read_texels(r: &Renderer, texture: &wgpu::Texture) -> Vec<u8> {
    let (w, h) = (texture.width(), texture.height());
    let pitch = (w * 4).div_ceil(256) * 256;
    let buffer = r.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(pitch) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = r.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pitch),
                rows_per_image: Some(h),
            },
        },
        texture.size(),
    );
    r.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    (0..h)
        .flat_map(|y| mapped[(y * pitch) as usize..][..(w * 4) as usize].to_vec())
        .collect()
}

/// Each scene's ink masks on `r`, at 1x and 2x: one slot per texel.
fn four_pass_masks(r: &mut Renderer) -> Vec<Vec<u32>> {
    four_pass_columns(r);
    let mut out = Vec::new();
    for scene in four_pass_scenes() {
        for scale in [1, 2] {
            let (_frame, _view, _, id) = four_pass_chart_frame(r, &scene, scale);
            r.refresh_ink_masks(id, None).unwrap();
            let mask = r
                .ink_masks
                .iter()
                .find(|mask| mask.chart == id && mask.panel == 0)
                .expect("the chart's panel has a mask");
            let texels = read_texels(r, &mask.texture);
            out.push(
                texels
                    .chunks_exact(4)
                    .map(|texel| u32::from_le_bytes([texel[0], texel[1], texel[2], texel[3]]))
                    .collect(),
            );
        }
    }
    out
}

// A pick reads the ink mask, which a four-pass device draws as its display
// is drawn: each series' four passes, averaged, then the owner test. Its
// owners agree with the 4x masks every other GPU draws, texel for texel,
// except where a series' average lies at the ink threshold (1/255) on one
// side and the 4x resolve on the other: a fringe texel at most, never a
// series' body.
#[test]
fn four_pass_ink_masks_agree_with_the_4x_masks() {
    let _fonts = font_lock();
    let mut four = four_pass_renderer(4);
    let mut plain = plain_renderer(4);
    let four_masks = four_pass_masks(&mut four);
    let plain_masks = four_pass_masks(&mut plain);
    let scenes = four_pass_scenes();
    for (k, (a, b)) in four_masks.iter().zip(&plain_masks).enumerate() {
        let name = scenes[k / 2].name;
        let inked = b.iter().filter(|&&slot| slot != 0).count();
        let differing = a.iter().zip(b).filter(|(a, b)| a != b).count();
        eprintln!(
            "{name} {}x: {differing} of {inked} inked texels differ",
            1 + k % 2
        );
        assert!(inked > 0, "{name}: the scene inks its mask");
        assert!(
            differing * 100 <= inked,
            "{name} {}x: {differing} of {inked} inked texels differ",
            1 + k % 2
        );
    }
}

// The four-pass display keeps the resident display's invalidation (#978):
// an unchanged repaint draws nothing again, and a data edit (the SSOT)
// draws the passes again, matching the direct 4x draw of the edited state.
#[test]
fn a_four_pass_display_is_drawn_again_exactly_when_its_data_changes() {
    let _fonts = font_lock();
    let mut r = four_pass_renderer(4);
    // The direct draw has no coverage pass (#1028).
    r.pipelines.line_shapes_off = true;
    four_pass_columns(&mut r);
    let scene = four_pass_scenes().into_iter().next().unwrap();
    let (_frame, mut view, size, id) = four_pass_chart_frame(&mut r, &scene, 1);
    let drawn = r.resident_display_serial(&view);
    assert!(drawn.is_some());
    for _ in 0..2 {
        let _ = prepare(&mut r, id, &mut view);
        assert_eq!(
            r.resident_display_serial(&view),
            drawn,
            "a repaint drew again"
        );
    }
    let mut series = r.chart(id).unwrap().series().to_vec();
    series[0] = series[0]
        .clone()
        .color(Color::from_rgb8(200, 30, 30))
        .width(3.0);
    r.chart_mut(id).unwrap().set_series(series).unwrap();
    let mut frame = prepare(&mut r, id, &mut view);
    assert_ne!(
        r.resident_display_serial(&view),
        drawn,
        "an edit drew again"
    );
    assert!(r.resident_displays.iter().all(|display| display.four_pass));
    let cached = try_paint(&r, &frame, 4, size).unwrap();
    for item in &mut frame.items {
        item.resident_display = None;
    }
    let direct = try_paint(&r, &frame, 4, size).unwrap();
    let (mean, p999, max, _) = pixel_differences(&cached, &direct);
    assert!(p999 <= 2 && max <= 4 && mean < 0.1, "{mean} {p999} {max}");
}

// A measurement, not a check (#978): what the four passes cost to compile
// and draw. `FIGGY_FOUR_PASS_MEASURE=four` draws every scene above at 1x
// on the four-pass device, `plain` on the shared one (the 4x path every
// other GPU keeps), from a fresh renderer, and prints one line: shader
// modules and render pipelines created with their compile time, the first
// frame of each scene summed (prepare to the GPU's completion), a later
// frame after a data edit, the first pick's ink draw, and the process's
// peak resident memory. Run each path in its own process, three times,
// with --ignored --nocapture.
#[test]
#[ignore = "a measurement, run by hand"]
fn four_pass_compile_cost() {
    // `one`: a 1-sample host on the shared device (#986), whose charts are
    // drawn offscreen at the preferred count and blitted.
    let (mode, four, samples) = match std::env::var("FIGGY_FOUR_PASS_MEASURE").as_deref() {
        Ok("four") => ("four", true, 4),
        Ok("plain") => ("plain", false, 4),
        Ok("one") => ("one", false, 1),
        _ => return,
    };
    let _fonts = font_lock();
    let session = crate::gpu_compile::capture::Session::begin();
    let started = std::time::Instant::now();
    let mut r = if four {
        four_pass_renderer(samples)
    } else {
        plain_renderer(samples)
    };
    four_pass_columns(&mut r);
    let created = started.elapsed();
    let wait = |r: &Renderer| {
        r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let mut first = std::time::Duration::ZERO;
    let mut last = None;
    for scene in four_pass_scenes() {
        let started = std::time::Instant::now();
        let (frame, view, size, id) = four_pass_chart_frame(&mut r, &scene, 1);
        let _ = try_paint(&r, &frame, samples, size).unwrap();
        wait(&r);
        first += started.elapsed();
        last = Some((view, size, id));
    }
    let (mut view, size, id) = last.unwrap();
    let mut series = r.chart(id).unwrap().series().to_vec();
    series[0] = series[0].clone().width(2.5);
    r.chart_mut(id).unwrap().set_series(series).unwrap();
    let started = std::time::Instant::now();
    let frame = prepare(&mut r, id, &mut view);
    let _ = try_paint(&r, &frame, samples, size).unwrap();
    wait(&r);
    let later = started.elapsed();
    // The first pick's own draw: the ink mask of the edited chart.
    let started = std::time::Instant::now();
    r.refresh_ink_masks(id, None).unwrap();
    wait(&r);
    let pick = started.elapsed();
    let capture = session.finish();
    let sum = |kind: &str| {
        capture
            .timings
            .iter()
            .filter(|t| t["kind"] == kind)
            .map(|t| t["ms"].as_f64().unwrap_or(0.0))
            .fold((0usize, 0.0f64), |(n, ms), t| (n + 1, ms + t))
    };
    let (modules, module_ms) = sum("module");
    let (pipelines, pipeline_ms) = sum("render");
    let peak = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("VmHWM:"))
                .map(|line| line.split_whitespace().nth(1).unwrap_or("0").to_owned())
        })
        .unwrap_or_default();
    let source_bytes: usize = capture
        .sources
        .iter()
        .map(|s| s["code"].as_str().map_or(0, str::len))
        .sum();
    println!(
        "FOUR_PASS_MEASURE {} renderer {:.1} ms; modules {modules} ({source_bytes} B WGSL) {module_ms:.1} ms; render pipelines {pipelines} {pipeline_ms:.1} ms; first frames {:.1} ms; later frame {:.1} ms; first pick draw {:.1} ms; peak RSS {peak} kB",
        mode,
        created.as_secs_f64() * 1e3,
        first.as_secs_f64() * 1e3,
        later.as_secs_f64() * 1e3,
        pick.as_secs_f64() * 1e3,
    );
}

// A measurement, not a check (#987): what drawing every chart offscreen
// costs, as a browser that refuses viewports past the attachment does.
// `FIGGY_OFFSCREEN_MEASURE=on` draws the scenes of `four_pass_compile_cost`
// offscreen and blits them partly off the target, `off` paints them there
// directly (the path every other device keeps), on a 4x target, from a
// fresh renderer, and prints the same line as that measurement. Run each
// path in its own process, three times, with --ignored --nocapture.
#[test]
#[ignore = "a measurement, run by hand"]
fn offscreen_paint_cost() {
    let offscreen = match std::env::var("FIGGY_OFFSCREEN_MEASURE").as_deref() {
        Ok("on") => true,
        Ok("off") => false,
        _ => return,
    };
    // A chart partly left of and above the target, as a host scrolls it.
    let cut = |size: (u32, u32)| crate::PaintTarget::new(size).with_offset([-40, -26]);
    let _fonts = font_lock();
    let session = crate::gpu_compile::capture::Session::begin();
    let started = std::time::Instant::now();
    let mut r = plain_renderer(4);
    r.caps.offscreen_paint = offscreen;
    four_pass_columns(&mut r);
    let created = started.elapsed();
    let wait = |r: &Renderer| {
        r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let mut first = std::time::Duration::ZERO;
    let mut last = None;
    for scene in four_pass_scenes() {
        let started = std::time::Instant::now();
        let (frame, view, size, id) = four_pass_chart_frame(&mut r, &scene, 1);
        let _ = try_paint(&r, &frame, 4, cut(size)).unwrap();
        wait(&r);
        first += started.elapsed();
        last = Some((view, size, id));
    }
    let (mut view, size, id) = last.unwrap();
    let mut series = r.chart(id).unwrap().series().to_vec();
    series[0] = series[0].clone().width(2.5);
    r.chart_mut(id).unwrap().set_series(series).unwrap();
    let started = std::time::Instant::now();
    let frame = prepare(&mut r, id, &mut view);
    let _ = try_paint(&r, &frame, 4, cut(size)).unwrap();
    wait(&r);
    let later = started.elapsed();
    // The first pick's own draw: the ink mask of the edited chart.
    let started = std::time::Instant::now();
    r.refresh_ink_masks(id, None).unwrap();
    wait(&r);
    let pick = started.elapsed();
    let capture = session.finish();
    let sum = |kind: &str| {
        capture
            .timings
            .iter()
            .filter(|t| t["kind"] == kind)
            .map(|t| t["ms"].as_f64().unwrap_or(0.0))
            .fold((0usize, 0.0f64), |(n, ms), t| (n + 1, ms + t))
    };
    let (modules, module_ms) = sum("module");
    let (pipelines, pipeline_ms) = sum("render");
    let peak = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("VmHWM:"))
                .map(|line| line.split_whitespace().nth(1).unwrap_or("0").to_owned())
        })
        .unwrap_or_default();
    let source_bytes: usize = capture
        .sources
        .iter()
        .map(|s| s["code"].as_str().map_or(0, str::len))
        .sum();
    println!(
        "OFFSCREEN_MEASURE {} renderer {:.1} ms; modules {modules} ({source_bytes} B WGSL) {module_ms:.1} ms; render pipelines {pipelines} {pipeline_ms:.1} ms; first frames {:.1} ms; later frame {:.1} ms; first pick draw {:.1} ms; peak RSS {peak} kB",
        if offscreen { "on" } else { "off" },
        created.as_secs_f64() * 1e3,
        first.as_secs_f64() * 1e3,
        later.as_secs_f64() * 1e3,
        pick.as_secs_f64() * 1e3,
    );
}

// #987: on a browser that refuses viewports past the attachment (Safari
// 27), every prepared chart is drawn whole offscreen and the paint blits
// the part on the target. Forced here on any GPU, a chart painted whole,
// partly left of and above the target, partly past its right and bottom
// edges, and inside a host clip lands at the place and size of the chart
// painted uncut into a larger target, cut by the target's edges, its
// colours within the rounding of the one 8-bit store of the offscreen
// texture. The offscreen draw happens before the paint's offset is known,
// at an even one: where the offset is odd, the 2x2 derivative quads of
// the direct paint fall the other way, which already moves a few dash-end
// pixels by tens of levels when a chart is painted one pixel over (the
// reference at an odd shift differs from one at an even shift in the same
// pixels). There only the coverage and the share of such pixels are held.
#[test]
fn an_offscreen_chart_is_cut_where_the_target_cuts_it() {
    let _fonts = font_lock();
    let size = (PANEL.width, PANEL.height);
    const MARGIN: u32 = 100;
    let big = (size.0 + 2 * MARGIN, size.1 + 2 * MARGIN);
    let clip = Rect {
        x: 30,
        y: 20,
        width: 200,
        height: 150,
    };
    let placements: [([i32; 2], Option<Rect>); 5] = [
        ([0, 0], None),
        ([-40, -26], None),
        ([60, 30], None),
        ([-16, 10], Some(clip)),
        ([-15, 7], None),
    ];
    // The pixels of the target's window of a paint into the larger target,
    // where nothing of the chart is cut; white outside the clip.
    let window = |image: &[u8], clip: Option<Rect>| -> Vec<u8> {
        let mut out = Vec::with_capacity((size.0 * size.1 * 4) as usize);
        for y in 0..size.1 {
            for x in 0..size.0 {
                let inside = clip.is_none_or(|c| {
                    x >= c.x && x < c.x + c.width && y >= c.y && y < c.y + c.height
                });
                let at = (((y + MARGIN) * big.0 + x + MARGIN) * 4) as usize;
                if inside {
                    out.extend_from_slice(&image[at..at + 4]);
                } else {
                    out.extend_from_slice(&[255; 4]);
                }
            }
        }
        out
    };
    for (samples, glass) in [(1, false), (4, false), (1, true), (4, true)] {
        let mut r = renderer(wgpu::TextureFormat::Rgba8Unorm, samples);
        let id = split_scene(&mut r, glass);
        let mut view = r
            .create_chart_view(
                &Chart::new(r.chart_config(id).unwrap().clone()),
                PANEL,
                crate::ViewOptions::new(),
            )
            .unwrap();
        let reference: Vec<Vec<u8>> = {
            let frame = prepare(&mut r, id, &mut view);
            // A 1-sample host's charts are always drawn offscreen at the
            // preferred count (#986): its reference is the blit into a
            // target that cuts nothing.
            assert_eq!(
                frame.offscreen.is_some(),
                samples == 1,
                "{samples}x: drawn offscreen unasked, or a 1-sample host painted directly"
            );
            placements
                .iter()
                .map(|&(offset, clip)| {
                    let shifted = [offset[0] + MARGIN as i32, offset[1] + MARGIN as i32];
                    let whole = try_paint(
                        &r,
                        &frame,
                        samples,
                        crate::PaintTarget::new(big).with_offset(shifted),
                    )
                    .unwrap();
                    window(&whole, clip)
                })
                .collect()
        };
        r.caps.offscreen_paint = true;
        let frame = prepare(&mut r, id, &mut view);
        assert!(frame.offscreen.is_some(), "{samples}x: not drawn offscreen");
        for (k, &(offset, clip)) in placements.iter().enumerate() {
            let mut target = crate::PaintTarget::new(size).with_offset(offset);
            if let Some(clip) = clip {
                target = target.with_clip(clip);
            }
            let blitted = try_paint(&r, &frame, samples, target).unwrap();
            let inked = |image: &[u8]| -> Vec<bool> {
                image
                    .chunks_exact(4)
                    .map(|p| p != [255, 255, 255, 255])
                    .collect()
            };
            let (a, b) = (inked(&reference[k]), inked(&blitted));
            let ink = a.iter().filter(|p| **p).count();
            let moved = a.iter().zip(&b).filter(|(x, y)| x != y).count();
            let diff: Vec<u8> = reference[k]
                .iter()
                .zip(&blitted)
                .map(|(x, y)| x.abs_diff(*y))
                .collect();
            let max = diff.iter().copied().max().unwrap_or(0);
            let over_one = diff.iter().filter(|d| **d > 1).count();
            eprintln!(
                "{samples}x placement {k}: inked {ink}, coverage moved {moved}, max {max}, >1 {over_one}"
            );
            assert!(ink > 1000, "{samples}x placement {k}: the chart drew");
            assert!(
                moved * 1000 <= ink,
                "{samples}x placement {k}: {moved} of {ink} inked pixels moved"
            );
            let even = offset.iter().all(|v| v % 2 == 0);
            assert!(
                !even || max <= 2,
                "{samples}x placement {k}: a channel differs by {max}"
            );
            assert!(
                over_one * 200 <= diff.len(),
                "{samples}x placement {k}: {over_one} channels differ by more than one level"
            );
        }
        // A frame the paint no longer needs gives its texture to the next
        // once the host has ended its GPU frame: before that, a command
        // buffer recorded from it may still be waiting to be submitted.
        let first = Arc::as_ptr(&frame.offscreen.as_ref().unwrap().texture);
        drop(frame);
        r.end_gpu_frame();
        let again = prepare(&mut r, id, &mut view);
        assert_eq!(
            Arc::as_ptr(&again.offscreen.as_ref().unwrap().texture),
            first,
            "{samples}x: the offscreen texture was allocated again"
        );
    }
}

/// Each scene of [`four_pass_scenes`] on `r`, at 1x and 2x, painted into a
/// target at `r`'s own sample count: what a host that draws at that count
/// shows.
fn host_images(r: &mut Renderer) -> Vec<(&'static str, u32, Vec<u8>)> {
    four_pass_columns(r);
    let samples = r.host_sample_count;
    let mut out = Vec::new();
    for scene in four_pass_scenes() {
        for scale in [1, 2] {
            let (frame, _view, size) = four_pass_frame(r, &scene, scale);
            assert!(
                frame
                    .items
                    .iter()
                    .all(|item| item.resident_display.is_some()),
                "{}: every panel has a display",
                scene.name
            );
            out.push((
                scene.name,
                scale,
                try_paint(r, &frame, samples, size).unwrap(),
            ));
        }
    }
    out
}

/// Hold the images of a 1-sample host (`one`) to a 4x host's (`four`) of
/// the same scenes: the data is composited at the same count, so they
/// differ only by the premultiplied rounding of the blit, the picked
/// highlights and value labels the host's pass draws (none in these
/// scenes), and nowhere along an edge.
fn assert_hosts_agree(one: &[(&'static str, u32, Vec<u8>)], four: &[(&'static str, u32, Vec<u8>)]) {
    assert_eq!(one.len(), four.len());
    for ((name, scale, a), (_, _, b)) in one.iter().zip(four) {
        let (mean, p999, max, above) = pixel_differences(a, b);
        eprintln!("{name} {scale}x: mean {mean:.4} p99.9 {p999} max {max} >1: {above}");
        assert!(
            p999 <= 2 && mean <= 0.05,
            "{name} {scale}x: a 1-sample host differs from a 4x host (mean {mean:.4}, p99.9 {p999}, max {max})"
        );
    }
}

// A host that draws into a 1-sample pass (`Renderer::try_new`, egui_figure)
// gets its panels' data composited at the device's preferred count, as a
// window does (#986): its image matches a 4x host's at 1x and 2x. Before
// the fix the composite followed the target's single sample and every
// steep edge was stair-stepped, tens of levels from the 4x image.
#[test]
fn a_one_sample_host_composites_its_data_at_the_preferred_count() {
    let _fonts = font_lock();
    let mut one = plain_renderer(1);
    let preferred = super::device::preferred_msaa_sample_count(one.caps, one.surface_format);
    assert!(preferred > 1, "the test device multisamples this format");
    let one_images = host_images(&mut one);
    assert_eq!(one.target_sample_count(), 1, "the host's pass count");
    assert_eq!(one.target_sample_count, preferred, "the pipelines' count");
    assert!(one.paints_offscreen());
    assert!(
        !one.resident_displays.is_empty()
            && one
                .resident_displays
                .iter()
                .all(|display| display.sample_count == preferred && display.msaa.is_some()),
        "every display was composited at {preferred} samples"
    );
    let mut four = plain_renderer(4);
    assert!(!four.paints_offscreen(), "a 4x host paints directly");
    let four_images = host_images(&mut four);
    assert_hosts_agree(&one_images, &four_images);
}

// On a device that draws four 1-sample passes (an Apple GPU), a 1-sample
// host's flat panels take the four passes too (#986), with the frame's own
// one-sample layers, and stand in for a 4x host's image.
#[test]
fn a_one_sample_host_takes_the_four_passes() {
    let _fonts = font_lock();
    let mut one = four_pass_renderer(1);
    assert!(one.caps.four_pass, "the test device draws four passes");
    let one_images = host_images(&mut one);
    assert!(
        !one.resident_displays.is_empty()
            && one
                .resident_displays
                .iter()
                .all(|display| display.four_pass),
        "every display was drawn in four passes"
    );
    let mut four = four_pass_renderer(4);
    let four_images = host_images(&mut four);
    assert_hosts_agree(&one_images, &four_images);
}

// A pick on a 1-sample host reads masks drawn as its composite is (#986):
// the same owners as a 4x host's masks, texel for texel but for the
// threshold fringe the four-pass masks already allow.
#[test]
fn a_one_sample_host_inks_its_masks_as_a_4x_host() {
    let _fonts = font_lock();
    for (label, mut one, mut four) in [
        ("plain", plain_renderer(1), plain_renderer(4)),
        ("four pass", four_pass_renderer(1), four_pass_renderer(4)),
    ] {
        let one_masks = four_pass_masks(&mut one);
        let four_masks = four_pass_masks(&mut four);
        let scenes = four_pass_scenes();
        for (k, (a, b)) in one_masks.iter().zip(&four_masks).enumerate() {
            let name = scenes[k / 2].name;
            let inked = b.iter().filter(|&&slot| slot != 0).count();
            let differing = a.iter().zip(b).filter(|(a, b)| a != b).count();
            eprintln!(
                "{label} {name} {}x: {differing} of {inked} inked texels differ",
                1 + k % 2
            );
            assert!(inked > 0, "{name}: the scene inks its mask");
            assert!(
                differing * 100 <= inked,
                "{label} {name} {}x: {differing} of {inked} inked texels differ",
                1 + k % 2
            );
        }
    }
}

// A 1-sample host's display keeps the resident display's invalidation
// (#986): an unchanged repaint draws nothing again, a data edit draws it
// again, and the edited image still matches a 4x host's.
#[test]
fn a_one_sample_display_is_drawn_again_exactly_when_its_data_changes() {
    let _fonts = font_lock();
    let edited = |r: &mut Renderer| {
        four_pass_columns(r);
        let scene = four_pass_scenes().into_iter().next().unwrap();
        let (_frame, mut view, size, id) = four_pass_chart_frame(r, &scene, 1);
        let drawn = r.resident_display_serial(&view);
        assert!(drawn.is_some());
        for _ in 0..2 {
            let _ = prepare(r, id, &mut view);
            assert_eq!(
                r.resident_display_serial(&view),
                drawn,
                "a repaint drew again"
            );
        }
        let mut series = r.chart(id).unwrap().series().to_vec();
        series[0] = series[0]
            .clone()
            .color(Color::from_rgb8(200, 30, 30))
            .width(3.0);
        r.chart_mut(id).unwrap().set_series(series).unwrap();
        let frame = prepare(r, id, &mut view);
        assert_ne!(
            r.resident_display_serial(&view),
            drawn,
            "an edit drew again"
        );
        let samples = r.host_sample_count;
        try_paint(r, &frame, samples, size).unwrap()
    };
    let one = edited(&mut plain_renderer(1));
    let four = edited(&mut plain_renderer(4));
    let (mean, p999, max, _) = pixel_differences(&one, &four);
    assert!(p999 <= 2 && mean <= 0.05, "{mean} {p999} {max}");
}

// Translucent ink over the host's own background (#986): a chart with no
// background of its own, its translucent fills and lines drawn over a
// coloured host clear, blitted premultiplied from the offscreen, matches a
// 4x host's direct paint within one level.
#[test]
fn translucent_ink_over_the_host_background_matches_a_4x_host() {
    let _fonts = font_lock();
    let clear = wgpu::Color {
        r: 0.18,
        g: 0.32,
        b: 0.55,
        a: 1.0,
    };
    let images = |r: &mut Renderer| {
        four_pass_columns(r);
        let samples = r.host_sample_count;
        let mut out = Vec::new();
        for scene in four_pass_scenes()
            .into_iter()
            .filter(|scene| matches!(scene.name, "fills" | "bars" | "markers"))
        {
            assert!(scene.chart.config().background.is_none());
            for scale in [1, 2] {
                let (frame, _view, size) = four_pass_frame(r, &scene, scale);
                out.push((
                    scene.name,
                    scale,
                    try_paint_over(r, &frame, samples, size, clear).unwrap(),
                ));
            }
        }
        out
    };
    let one = images(&mut plain_renderer(1));
    let four = images(&mut plain_renderer(4));
    for ((name, scale, a), (_, _, b)) in one.iter().zip(&four) {
        let (mean, p999, max, above) = pixel_differences(a, b);
        eprintln!(
            "{name} {scale}x over the host colour: mean {mean:.4} p99.9 {p999} max {max} >1: {above}"
        );
        assert!(max <= 1, "{name} {scale}x: a channel differs by {max}");
    }
}

// A measurement, not a check (#986): what a 1-sample host pays per frame
// and in GPU memory. `FIGGY_HOST_REPAINT_MEASURE=one` draws an 800x500
// line chart on a 1-sample host (offscreen at the preferred count and
// blitted), `four` on a 4x host (direct). After the first frame it
// prepares and paints the unchanged chart 200 times, as a host that
// prepares every frame does (egui_figure), and prints the median and 90th
// percentile frame (prepare to the GPU's completion) and the renderer's
// live panel and multisampled target bytes. A 4x host's own 4x target is
// outside the renderer's ledger and is printed beside it.
#[test]
#[ignore = "a measurement, run by hand"]
fn one_sample_host_repaint_cost() {
    let samples = match std::env::var("FIGGY_HOST_REPAINT_MEASURE").as_deref() {
        Ok("one") => 1,
        Ok("four") => 4,
        _ => return,
    };
    let _fonts = font_lock();
    let size = (800u32, 500u32);
    let mut r = plain_renderer(samples);
    four_pass_columns(&mut r);
    let mut chart = Chart::sized(size.0, size.1);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(-1.0, 10.0);
    chart.fit_layout();
    let series: Vec<SeriesConfig> = (0..12)
        .map(|k| SeriesConfig::line(format!("l{k}"), "x", format!("y{k}")).width(1.5))
        .collect();
    let id = r.register_chart(chart.config().clone(), series).unwrap();
    let mut view = r
        .create_chart_view(
            &chart,
            chart.config().chart_area.0,
            crate::ViewOptions::new(),
        )
        .unwrap();
    let wait = |r: &Renderer| {
        r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let frame = prepare(&mut r, id, &mut view);
    let _ = try_paint(&r, &frame, samples, size).unwrap();
    drop(frame);
    wait(&r);
    let mut times = Vec::with_capacity(200);
    for _ in 0..200 {
        let started = std::time::Instant::now();
        let frame = prepare(&mut r, id, &mut view);
        let _ = try_paint(&r, &frame, samples, size).unwrap();
        drop(frame);
        r.end_gpu_frame();
        wait(&r);
        times.push(started.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    let usage = r.gpu_memory_usage();
    let msaa = usage.live_bytes_of(GpuResourceKind::MsaaTarget);
    let panel = usage.live_bytes_of(GpuResourceKind::PanelTexture);
    let host = if samples > 1 {
        u64::from(size.0) * u64::from(size.1) * 4 * u64::from(samples)
    } else {
        0
    };
    println!(
        "HOST_REPAINT_MEASURE {samples}x host: frame median {:.2} ms p90 {:.2} ms; renderer MSAA {:.1} MB, panel {:.1} MB; host's own MSAA {:.1} MB",
        times[times.len() / 2],
        times[times.len() * 9 / 10],
        msaa as f64 / 1e6,
        panel as f64 / 1e6,
        host as f64 / 1e6,
    );
}

// A measurement, not a check (#986): the GPU memory of `FIGGY_HOST_CHARTS`
// 800x500 line charts on a 1-sample host (`FIGGY_HOST_SAMPLES=1`) or a 4x
// host (`4`), every chart's frame held at once, as a host that paints
// several charts in one frame holds them. Prints the renderer's live
// multisampled and panel bytes.
#[test]
#[ignore = "a measurement, run by hand"]
fn host_chart_memory() {
    let (Ok(charts), Ok(samples)) = (
        std::env::var("FIGGY_HOST_CHARTS").map(|v| v.parse::<usize>().unwrap()),
        std::env::var("FIGGY_HOST_SAMPLES").map(|v| v.parse::<u32>().unwrap()),
    ) else {
        return;
    };
    let _fonts = font_lock();
    let mut r = plain_renderer(samples);
    four_pass_columns(&mut r);
    let mut held = Vec::new();
    for _ in 0..charts {
        let mut chart = Chart::sized(800, 500);
        chart.set_x_range(0.0, 10.0);
        chart.set_y_range(-1.0, 10.0);
        chart.fit_layout();
        let series: Vec<SeriesConfig> = (0..12)
            .map(|k| SeriesConfig::line(format!("l{k}"), "x", format!("y{k}")).width(1.5))
            .collect();
        let id = r.register_chart(chart.config().clone(), series).unwrap();
        let mut view = r
            .create_chart_view(
                &chart,
                chart.config().chart_area.0,
                crate::ViewOptions::new(),
            )
            .unwrap();
        let frame = prepare(&mut r, id, &mut view);
        held.push((frame, view));
    }
    let usage = r.gpu_memory_usage();
    println!(
        "HOST_CHART_MEMORY {charts} charts, {samples}x host: MSAA {:.1} MB, panel {:.1} MB",
        usage.live_bytes_of(GpuResourceKind::MsaaTarget) as f64 / 1e6,
        usage.live_bytes_of(GpuResourceKind::PanelTexture) as f64 / 1e6,
    );
}

// A measurement, not a check (#999): a monotonic line's cost from a fresh
// renderer. `FIGGY_MONO_MEASURE=plain|four|one` (a 4x host, the forced
// Apple four-pass device, a 1-sample host); `FIGGY_MONO_WIDTH` the stroke
// width (1.5). One 800 x 500 chart of 1,000,000 samples (two sines and
// noise): the first frame (the full call, prepare and paint to the GPU's
// completion), then 24 pan and zoom frames (a full call each, dense and
// sparse windows), their median and largest, the shader modules and render
// pipelines created with their compile time, and the peak resident memory.
// Run each path in its own process, three times, with --ignored --nocapture.
#[cfg(feature = "monotonic")]
#[test]
#[ignore = "a measurement, run by hand"]
fn monotonic_stroke_cost() {
    let (mode, four, samples) = match std::env::var("FIGGY_MONO_MEASURE").as_deref() {
        Ok("four") => ("four", true, 4),
        Ok("plain") => ("plain", false, 4),
        Ok("one") => ("one", false, 1),
        _ => return,
    };
    let width: f32 = std::env::var("FIGGY_MONO_WIDTH")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(1.5);
    let _fonts = font_lock();
    let n = 1_000_000usize;
    let values: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 / n as f64;
            (t * 6.0 * std::f64::consts::TAU).sin()
                + 0.3 * (t * 97.0 * std::f64::consts::TAU).sin()
                + 0.05 * ((i.wrapping_mul(2_654_435_761)) % 1000) as f64 / 1000.0
        })
        .collect();
    let session = crate::gpu_compile::capture::Session::begin();
    let mut r = if four {
        four_pass_renderer(samples)
    } else {
        plain_renderer(samples)
    };
    let mut config = crate::default::default_config();
    config.chart_area = ChartArea(crate::layout::Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 500,
    });
    config.legend.visible = false;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = (n - 1) as f64;
    config.left_y.min = -1.5;
    config.left_y.max = 1.5;
    let wait = |r: &Renderer| {
        r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let started = std::time::Instant::now();
    let id = r
        .register_monotonic_chart(
            config.clone(),
            vec![
                crate::SeriesConfig::monotonic_line("m", "g", 0)
                    .color(crate::Color::BLACK)
                    .width(width),
            ],
        )
        .unwrap();
    let channels = [values.as_slice()];
    let source = crate::MonotonicSlices::new(0.0, 1.0, &channels);
    let frame_at = |r: &mut Renderer, min: f64, max: f64| {
        r.monotonic_chart(id)
            .unwrap()
            .set_monotonic("g", &source, crate::MonotonicRange::X { min, max })
            .unwrap();
        let mut view = r
            .create_chart_view(
                &Chart::new(config.clone()),
                config.chart_area.0,
                crate::ViewOptions::new(),
            )
            .unwrap();
        let frame = r
            .prepare_monotonic(&mut [crate::MonotonicChartDrawItem {
                chart: id,
                view: &mut view,
            }])
            .unwrap();
        let _ = try_paint(r, &frame, samples, (800, 500)).unwrap();
        wait(r);
    };
    frame_at(&mut r, 0.0, (n - 1) as f64);
    let first = started.elapsed();
    let mut later = Vec::new();
    for k in 0..24 {
        // Zoom from the whole signal into 2,000 samples and back, panning.
        let span = ((n - 1) as f64 / 2f64.powi(k % 10)).max(2_000.0);
        let min = ((k as f64) * 13_331.0) % (n as f64 - span).max(1.0);
        let started = std::time::Instant::now();
        frame_at(&mut r, min, min + span);
        later.push(started.elapsed().as_secs_f64() * 1e3);
    }
    later.sort_by(f64::total_cmp);
    let capture = session.finish();
    let sum = |kind: &str| {
        capture
            .timings
            .iter()
            .filter(|t| t["kind"] == kind)
            .map(|t| t["ms"].as_f64().unwrap_or(0.0))
            .fold((0usize, 0.0f64), |(n, ms), t| (n + 1, ms + t))
    };
    let (modules, module_ms) = sum("module");
    let (pipelines, pipeline_ms) = sum("render");
    let peak = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("VmHWM:"))
                .map(|line| line.split_whitespace().nth(1).unwrap_or("0").to_owned())
        })
        .unwrap_or_default();
    let source_bytes: usize = capture
        .sources
        .iter()
        .map(|s| s["code"].as_str().map_or(0, str::len))
        .sum();
    println!(
        "MONO_MEASURE {mode} w{width}: modules {modules} ({source_bytes} B WGSL) {module_ms:.1} ms; render pipelines {pipelines} {pipeline_ms:.1} ms; first frame {:.1} ms; pan/zoom median {:.1} ms max {:.1} ms; peak RSS {peak} kB",
        first.as_secs_f64() * 1e3,
        later[later.len() / 2],
        later[later.len() - 1],
    );
}

// A measurement, not a check (#1028): an ordinary line's cost from a fresh
// renderer. `FIGGY_DENSE_MEASURE=plain|four|one` (a 4x host, the forced
// Apple four-pass device, a 1-sample host); `FIGGY_DENSE_POINTS` the
// points (1,000,000), `FIGGY_DENSE_OPACITY` the colour's alpha (1),
// `FIGGY_DENSE_SERIES` how many such lines the chart draws (1), each 1.5
// px. One 800 x 500 chart: the first frame (prepare and paint to the GPU's
// completion), then 24 pan and zoom frames (an x range edit each), their
// median and largest, the shader modules and render pipelines created
// with their compile time, and the peak resident memory. Run each path in
// its own process, three times, with --ignored --nocapture.
#[test]
#[ignore = "a measurement, run by hand"]
fn dense_line_cost() {
    let (mode, four, samples) = match std::env::var("FIGGY_DENSE_MEASURE").as_deref() {
        Ok("four") => ("four", true, 4),
        Ok("plain") => ("plain", false, 4),
        Ok("one") => ("one", false, 1),
        _ => return,
    };
    let env = |name: &str, default: f64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(default)
    };
    let n = env("FIGGY_DENSE_POINTS", 1e6) as usize;
    let opacity = env("FIGGY_DENSE_OPACITY", 1.0) as f32;
    let lines = env("FIGGY_DENSE_SERIES", 1.0) as usize;
    let _fonts = font_lock();
    let session = crate::gpu_compile::capture::Session::begin();
    let mut r = if four {
        four_pass_renderer(samples)
    } else {
        plain_renderer(samples)
    };
    let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
    r.upsert_column("dx", &xs).unwrap();
    let mut series = Vec::new();
    for k in 0..lines {
        let ys: Vec<f64> = (0..n)
            .map(|i| {
                let t = i as f64 / n as f64;
                (t * 6.0 * std::f64::consts::TAU + k as f64).sin()
                    + 0.3 * (t * 97.0 * std::f64::consts::TAU).sin()
                    + 0.05 * ((i.wrapping_mul(2_654_435_761)) % 1000) as f64 / 1000.0
            })
            .collect();
        let name = format!("dy{k}");
        r.upsert_column(&name, &ys).unwrap();
        series.push(
            crate::SeriesConfig::line(format!("s{k}"), "dx", name)
                .color(crate::Color::new(0.0, 0.0, 0.0, opacity))
                .width(1.5),
        );
    }
    let mut config = crate::default::default_config();
    config.chart_area = ChartArea(crate::layout::Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 500,
    });
    config.legend.visible = false;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = (n - 1) as f64;
    config.left_y.min = -1.5;
    config.left_y.max = 1.5;
    let wait = |r: &Renderer| {
        r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let started = std::time::Instant::now();
    let id = r.register_chart(config.clone(), series).unwrap();
    let frame_at = |r: &mut Renderer, min: f64, max: f64| {
        let mut config = config.clone();
        config.bottom_x.min = min;
        config.bottom_x.max = max;
        r.chart_mut(id).unwrap().set_config(config.clone()).unwrap();
        let mut view = r
            .create_chart_view(
                &Chart::new(config.clone()),
                config.chart_area.0,
                crate::ViewOptions::new(),
            )
            .unwrap();
        let frame = prepare(r, id, &mut view);
        let _ = try_paint(r, &frame, samples, (800, 500)).unwrap();
        wait(r);
    };
    frame_at(&mut r, 0.0, (n - 1) as f64);
    let first = started.elapsed();
    let mut later = Vec::new();
    for k in 0..24 {
        // Zoom from the whole line into 1/512 of it and back, panning.
        let span = ((n - 1) as f64 / 2f64.powi(k % 10)).max(2.0);
        let min = ((k as f64) * 13_331.0) % (n as f64 - span).max(1.0);
        let started = std::time::Instant::now();
        frame_at(&mut r, min, min + span);
        later.push(started.elapsed().as_secs_f64() * 1e3);
    }
    later.sort_by(f64::total_cmp);
    let capture = session.finish();
    let sum = |kind: &str| {
        capture
            .timings
            .iter()
            .filter(|t| t["kind"] == kind)
            .map(|t| t["ms"].as_f64().unwrap_or(0.0))
            .fold((0usize, 0.0f64), |(n, ms), t| (n + 1, ms + t))
    };
    let (modules, module_ms) = sum("module");
    let (pipelines, pipeline_ms) = sum("render");
    let peak = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("VmHWM:"))
                .map(|line| line.split_whitespace().nth(1).unwrap_or("0").to_owned())
        })
        .unwrap_or_default();
    let source_bytes: usize = capture
        .sources
        .iter()
        .map(|s| s["code"].as_str().map_or(0, str::len))
        .sum();
    println!(
        "DENSE_MEASURE {mode} n{n} o{opacity} x{lines}: modules {modules} ({source_bytes} B WGSL) {module_ms:.1} ms; render pipelines {pipelines} {pipeline_ms:.1} ms; first frame {:.1} ms; pan/zoom median {:.1} ms max {:.1} ms; peak RSS {peak} kB",
        first.as_secs_f64() * 1e3,
        later[later.len() / 2],
        later[later.len() - 1],
    );
}

// A chart draws a line as one shape through as many coverage strokes as a
// panel can fill (#1028): one translucent line creates the first channel's
// stroke only, two the first two, and a chart with five all four. A chart
// draws the same bytes whichever strokes the renderer already holds.
#[test]
fn coverage_strokes_are_created_for_the_channels_a_panel_fills() {
    use crate::renderer::device::PrecisePipeline as K;
    let _fonts = font_lock();
    let mut r = plain_renderer(4);
    let n = 400;
    let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
    r.upsert_column("cx", &xs).unwrap();
    let chart = |r: &mut Renderer, lines: usize| {
        let mut series = Vec::new();
        for k in 0..lines {
            let ys: Vec<f64> = (0..n).map(|i| (i as f64 * 0.05 + k as f64).sin()).collect();
            let name = format!("cy{lines}_{k}");
            r.upsert_column(&name, &ys).unwrap();
            series.push(
                crate::SeriesConfig::line(format!("s{k}"), "cx", name)
                    .color(crate::Color::new(0.1 * k as f32, 0.3, 0.8, 0.5))
                    .width(2.0 + k as f32 * 0.5),
            );
        }
        let mut config = crate::default::default_config();
        config.chart_area = ChartArea(crate::layout::Rect {
            x: 0,
            y: 0,
            width: 320,
            height: 200,
        });
        config.bottom_x.min = 0.0;
        config.bottom_x.max = (n - 1) as f64;
        config.left_y.min = -1.2;
        config.left_y.max = 1.2;
        let id = r.register_chart(config.clone(), series).unwrap();
        let mut view = r
            .create_chart_view(
                &Chart::new(config.clone()),
                config.chart_area.0,
                crate::ViewOptions::new(),
            )
            .unwrap();
        let frame = prepare(r, id, &mut view);
        try_paint(r, &frame, 4, (320, 200)).unwrap()
    };
    let created = |r: &Renderer| {
        [
            K::LineCoverage,
            K::LineCoverageG,
            K::LineCoverageB,
            K::LineCoverageA,
        ]
        .map(|kind| r.pipelines.precise(kind).is_some())
    };
    let one = chart(&mut r, 1);
    assert_eq!(created(&r), [true, false, false, false]);
    assert!(r.pipelines.precise(K::LineCoverageComposite).is_some());
    let two = chart(&mut r, 2);
    assert_eq!(created(&r), [true, true, false, false]);
    let _ = chart(&mut r, 5);
    assert_eq!(created(&r), [true, true, true, true]);
    // The same charts drawn by a renderer that already holds every
    // channel's stroke draw the same bytes.
    let mut all = plain_renderer(4);
    all.upsert_column("cx", &xs).unwrap();
    let _ = chart(&mut all, 5);
    assert_eq!(chart(&mut all, 1), one);
    assert_eq!(chart(&mut all, 2), two);
}

/// A vector export that writes its data as marks never draws its lines, so
/// it creates no coverage pipeline (#1028): a chart of one translucent line,
/// prepared for and exported as SVG and PDF with marks on a fresh renderer, leaves the export
/// set without the coverage stroke and composite, and writes the same files
/// as a renderer that draws its lines as pieces. A PNG export then creates
/// them.
#[test]
fn a_marks_export_creates_no_coverage_pipeline() {
    use crate::renderer::device::PrecisePipeline as K;
    use crate::{ExportOptions, ExportSource, VectorData};
    let _fonts = font_lock();
    let n = 400;
    let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let ys: Vec<f64> = (0..n).map(|i| (i as f64 * 0.05).sin()).collect();
    let mut config = crate::default::default_config();
    config.chart_area = ChartArea(crate::layout::Rect {
        x: 0,
        y: 0,
        width: 320,
        height: 200,
    });
    let marks = ExportOptions::document(1.0).with_vector_data(VectorData::Marks);
    let export = |pieces: bool| {
        let mut r = plain_renderer(4);
        r.draw_lines_as_pieces_for_test(pieces);
        r.upsert_column("cx", &xs).unwrap();
        r.upsert_column("cy", &ys).unwrap();
        let id = r
            .register_chart(
                config.clone(),
                vec![
                    crate::SeriesConfig::line("s", "cx", "cy")
                        .color(crate::Color::new(0.1, 0.3, 0.8, 0.5))
                        .width(2.0),
                ],
            )
            .unwrap();
        // Preparing a marks export compiles no coverage either.
        assert!(
            r.begin_prepare_export(ExportSource::Registered(id), marks)
                .unwrap()
                .is_none()
        );
        let svg = r
            .export_svg_blocking(ExportSource::Registered(id), marks)
            .unwrap();
        let pdf = r
            .export_pdf_blocking(ExportSource::Registered(id), marks)
            .unwrap();
        (r, id, svg, pdf)
    };
    let (mut r, id, svg, pdf) = export(false);
    let coverage = |r: &Renderer| {
        r.export_pipelines.as_ref().is_some_and(|set| {
            set.precise(K::LineCoverage).is_some()
                || set.precise(K::LineCoverageComposite).is_some()
        })
    };
    assert!(r.export_pipelines.is_some(), "the exports keep their set");
    assert!(!coverage(&r), "a marks export created a coverage pipeline");
    let (_, _, svg_pieces, pdf_pieces) = export(true);
    assert!(svg == svg_pieces, "the SVG differs");
    assert!(pdf == pdf_pieces, "the PDF differs");
    r.export_rgba_blocking(ExportSource::Registered(id), ExportOptions::document(1.0))
        .unwrap();
    assert!(coverage(&r), "the PNG export draws the line as one shape");
}

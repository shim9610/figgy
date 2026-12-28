//! End-to-end verification of the shape annotations (`AnnotationKind::Rect`,
//! `Ellipse` and `Polygon`, #138) through the public renderer API: the
//! fills at 1x and 2x, the plot clip, the underlay against the data, the
//! hit test inside a concave shape, whole-shape drags, box-handle resizes
//! and vertex drags through the chart view's annotation map, the vector
//! export's closed paths, and the polar chart's data-anchor rule.
//!
//! Every shape is filled with an opaque primary colour and drawn without a
//! border, so a colour predicate attributes a pixel to one shape; the
//! expected positions come from the chart's own data area and ratio
//! anchors.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/svg_parts.rs"]
mod svg_parts;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{BLUE, GREEN, RED, is_blue_rgba as is_blue, is_red_rgba as is_red, save};
use renderer::layout::{ChartArea, Rect, RectF};
use renderer::resize::ResizeHandle;
use renderer::{
    Anchor, Annotation, AnnotationKind, AnnotationLineStyle, AnnotationSkip, Chart, Color,
    DataLineStyleConfig, DataRenderType, DrawnPart, LayerRef, RasterImage, RenderWarning, Renderer,
    RendererDevice, SeriesConfig, ShapeArea, ShapeStyle, layout::NudgeResult,
};
use test_gpu::shared_device;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;
/// A renderer holding one horizontal line's columns, `y = 5` over `x` 0..10.
fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_column("x", &vec![0.0, 10.0]).unwrap();
    r.add_column("y", &vec![5.0, 5.0]).unwrap();
    r
}

/// A black line across the plot at `y = 5`, four pixels wide.
fn line() -> SeriesConfig {
    SeriesConfig::new(
        "line",
        "x",
        "y",
        DataRenderType::Xy(renderer::data_config::XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(Color::BLACK)
                .with_line_width(4.0),
        )),
    )
}

/// Grid, legend and title off, linear axes 0..10 both ways; the annotation
/// layer active with `items`.
fn chart(items: Vec<Annotation>) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 10.0;
    config.left_y.min = 0.0;
    config.left_y.max = 10.0;
    config.annotations.items = items;
    config.set_active_layer(LayerRef::Annotations);
    Chart::new(config)
}

fn filled(color: Color) -> ShapeStyle {
    ShapeStyle::new()
        .with_fill(Some(color))
        .with_border(AnnotationLineStyle::new().with_width(0.0))
        .with_below(false)
}

fn rect(from: (f32, f32), to: (f32, f32), style: ShapeStyle) -> Annotation {
    Annotation::new(AnnotationKind::Rect {
        from: Anchor::Ratio {
            x: from.0,
            y: from.1,
        },
        to: Anchor::Ratio { x: to.0, y: to.1 },
        style,
    })
}

fn ellipse(from: (f32, f32), to: (f32, f32), style: ShapeStyle) -> Annotation {
    Annotation::new(AnnotationKind::Ellipse {
        from: Anchor::Ratio {
            x: from.0,
            y: from.1,
        },
        to: Anchor::Ratio { x: to.0, y: to.1 },
        style,
    })
}

/// A concave L: the top arm 0.1..0.5 × 0.5..0.6, the left arm 0.1..0.2 ×
/// 0.5..0.9, the notch 0.2..0.5 × 0.6..0.9 empty.
fn l_shape(style: ShapeStyle) -> Annotation {
    let v = |x: f32, y: f32| Anchor::Ratio { x, y };
    Annotation::new(AnnotationKind::Polygon {
        vertices: vec![
            v(0.1, 0.5),
            v(0.5, 0.5),
            v(0.5, 0.6),
            v(0.2, 0.6),
            v(0.2, 0.9),
            v(0.1, 0.9),
        ],
        style,
    })
}

/// The three test shapes: a red rectangle, a green ellipse, a blue L.
fn shapes() -> Vec<Annotation> {
    vec![
        rect((0.1, 0.1), (0.3, 0.3), filled(RED)),
        ellipse((0.5, 0.1), (0.9, 0.5), filled(GREEN)),
        l_shape(filled(BLUE)),
    ]
}

/// The plot rectangle of `chart` in export pixels at `scale`.
fn plot(chart: &Chart, scale: f32) -> RectF {
    let da = chart.config().data_area().expect("data area");
    RectF {
        x: da.x as f32 * scale,
        y: da.y as f32 * scale,
        width: da.width as f32 * scale,
        height: da.height as f32 * scale,
    }
}

/// The export pixel of ratio anchor `(rx, ry)` at `scale`.
fn at(chart: &Chart, scale: f32, rx: f32, ry: f32) -> (f32, f32) {
    let p = plot(chart, scale);
    (p.x + rx * p.width, p.y + ry * p.height)
}

fn pixel(img: &RasterImage, (x, y): (f32, f32)) -> [u8; 4] {
    let x = (x.floor() as i64).clamp(0, img.width as i64 - 1) as u32;
    let y = (y.floor() as i64).clamp(0, img.height as i64 - 1) as u32;
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.rgba[i],
        img.rgba[i + 1],
        img.rgba[i + 2],
        img.rgba[i + 3],
    ]
}

fn is_green(p: [u8; 4]) -> bool {
    p[3] > 200 && p[1] > 200 && p[0] < 60 && p[2] < 60
}
fn is_black(p: [u8; 4]) -> bool {
    p[3] > 200 && p[0] < 40 && p[1] < 40 && p[2] < 40
}

fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::document(scale),
    )
    .block_on()
    .unwrap()
}

/// A rectangle fills its box and nothing past it, an ellipse its centre
/// and 0.95 of both semi-axes but not 1.05, a concave polygon both arms
/// and not its notch, at 1x and 2x.
#[test]
fn shapes_fill_inside_and_nothing_outside_at_1x_and_2x() {
    let mut r = renderer();
    let chart = chart(shapes());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[], scale);
        save(&format!("shapes-{scale}x"), &img);
        let p = |rx: f32, ry: f32| pixel(&img, at(&chart, scale, rx, ry));
        let slack = 3.0 * scale / plot(&chart, scale).width;
        // The rectangle: inside, and just past each edge not.
        assert!(is_red(p(0.2, 0.2)), "{scale}x: the rectangle's centre");
        assert!(is_red(p(0.1 + slack, 0.1 + slack)), "{scale}x: its corner");
        assert!(
            !is_red(p(0.3 + slack, 0.2)),
            "{scale}x: past its right edge"
        );
        assert!(
            !is_red(p(0.2, 0.3 + slack * 1.4)),
            "{scale}x: past its bottom"
        );
        // The ellipse: the centre and 0.95 of the semi-axes, not 1.05.
        let (cx, cy, ax, ay) = (0.7, 0.3, 0.2, 0.2);
        assert!(is_green(p(cx, cy)), "{scale}x: the ellipse's centre");
        for (dx, dy) in [(0.95, 0.0), (-0.95, 0.0), (0.0, 0.95), (0.0, -0.95)] {
            assert!(
                is_green(p(cx + ax * dx, cy + ay * dy)),
                "{scale}x: inside the ellipse at {dx} {dy}"
            );
        }
        for (dx, dy) in [(1.05, 0.0), (-1.05, 0.0), (0.0, 1.05), (0.0, -1.05)] {
            assert!(
                !is_green(p(cx + ax * dx, cy + ay * dy)),
                "{scale}x: outside the ellipse at {dx} {dy}"
            );
        }
        assert!(
            !is_green(p(cx + ax * 0.9, cy + ay * 0.9)),
            "{scale}x: the box corner"
        );
        // The L: both arms, not the notch.
        assert!(is_blue(p(0.3, 0.55)), "{scale}x: the top arm");
        assert!(is_blue(p(0.15, 0.8)), "{scale}x: the left arm");
        assert!(!is_blue(p(0.35, 0.75)), "{scale}x: the notch");
    }
}

/// A shape straddling the plot's edge is clipped at it; one entirely
/// outside the plot is skipped and reported.
#[test]
fn a_shape_is_clipped_to_the_plot() {
    let mut r = renderer();
    let chart = chart(vec![
        rect((0.8, 0.2), (1.3, 0.4), filled(RED)),
        ellipse((1.1, 0.5), (1.4, 0.8), filled(GREEN)),
    ]);
    let img = export(&mut r, &chart, &[], 1.0);
    save("shapes-clipped", &img);
    let p = plot(&chart, 1.0);
    assert!(is_red(pixel(&img, at(&chart, 1.0, 0.95, 0.3))));
    assert!(!is_red(pixel(
        &img,
        (p.x + p.width + 3.0, at(&chart, 1.0, 0.0, 0.3).1)
    )));
    let view = r
        .create_chart_view(
            &chart,
            chart.config().chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    let map = view.annotation_map();
    assert!(map.find(0).is_some(), "the straddling rectangle is drawn");
    assert_eq!(map.find(1), None, "the outside ellipse is not");
    assert!(
        map.warnings().iter().any(|w| matches!(
            w,
            RenderWarning::AnnotationSkipped {
                index: 1,
                reason: AnnotationSkip::OutOfRange
            }
        )),
        "{:?}",
        map.warnings()
    );
}

/// #799: a shape with `ShapeArea::Panel` reaches into the margin, at 1x
/// and 2x, above and below the data; the same shape with the default
/// `Plot` is cut at the plot's edge. The margin part is hit and dragged
/// through the chart view's annotation map, and the vector export writes it.
#[test]
fn a_panel_shape_reaches_into_the_margin() {
    let mut r = renderer();
    // From inside the plot to past its right edge, and a frame below the
    // plot over the bottom axis' labels.
    let items = |area: ShapeArea, below: bool| {
        vec![
            rect(
                (0.8, 0.2),
                (1.3, 0.4),
                filled(RED).with_area(area).with_below(below),
            ),
            rect(
                (0.3, 1.04),
                (0.6, 1.12),
                filled(BLUE).with_area(area).with_below(below),
            ),
        ]
    };
    for below in [false, true] {
        let plotted = chart(items(ShapeArea::Plot, below));
        let paneled = chart(items(ShapeArea::Panel, below));
        for scale in [1.0f32, 2.0] {
            let p = plot(&paneled, scale);
            let margin_right = (p.x + p.width + 6.0 * scale, at(&paneled, scale, 0.0, 0.3).1);
            let under = at(&paneled, scale, 0.45, 1.08);
            let img = export(&mut r, &paneled, &[], scale);
            save(&format!("shapes-panel-{below}-{scale}x"), &img);
            assert!(
                is_red(pixel(&img, at(&paneled, scale, 0.95, 0.3))),
                "{scale}x inside"
            );
            assert!(
                is_red(pixel(&img, margin_right)),
                "{scale}x below={below}: right margin"
            );
            assert!(
                is_blue(pixel(&img, under)),
                "{scale}x below={below}: under the plot"
            );
            let img = export(&mut r, &plotted, &[], scale);
            assert!(
                is_red(pixel(&img, at(&plotted, scale, 0.95, 0.3))),
                "{scale}x plot inside"
            );
            assert!(
                !is_red(pixel(&img, margin_right)),
                "{scale}x plot: cut at the edge"
            );
            assert!(
                !is_blue(pixel(&img, under)),
                "{scale}x plot: nothing under the plot"
            );
        }
    }
    // Hit and drag in the margin.
    let paneled = chart(items(ShapeArea::Panel, false));
    let area = paneled.config().chart_area.0;
    let view = r
        .create_chart_view(&paneled, area, renderer::ViewOptions::new())
        .unwrap();
    let map = view.annotation_map();
    assert!(map.warnings().is_empty(), "{:?}", map.warnings());
    let (ux, uy) = at(&paneled, 1.0, 0.45, 1.08);
    let hit = map
        .hit_test([ux, uy])
        .and_then(|id| map.element(id))
        .map(|e| e.index);
    assert_eq!(hit, Some(1), "the frame under the plot is hit");
    let frame = map.find(1).unwrap();
    let mut layer = paneled.config().annotations.clone();
    assert_eq!(
        map.drag_by(&mut layer, frame, 6.0, 4.0),
        Some(NudgeResult::Moved)
    );
    let svg = r
        .export_svg(
            renderer::ExportSource::chart(&paneled, &[]),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    // The frame under the plot is a filled rectangle below the plot's
    // bottom edge in the vector export too.
    let bottom = plot(&paneled, 1.0);
    let bottom = bottom.y + bottom.height;
    let file = svg_parts::read(&svg);
    assert!(
        file.parts.iter().any(|p| matches!(
            p,
            svg_parts::ReadPart::Part(DrawnPart::Rect(rect), None) if rect.y > bottom
        )),
        "the frame under the plot is in the SVG"
    );
}

/// #799: the 6..160 px limit of an annotation text is on paper. A 9 px
/// text shown at a display scale of 0.3 and exported at 0.3x is drawn
/// without an error or a warning.
#[test]
fn a_small_text_draws_at_a_small_display_scale() {
    let mut r = renderer();
    let chart = chart(vec![Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Ratio { x: 0.4, y: 0.4 },
        text: renderer::text::RichText::plain("note", Color::BLACK, 9.0, ""),
        box_style: None,
        align: Default::default(),
        angle_degrees: None,
    })]);
    let bare = chart_without_items(&chart);
    for scale in [0.3f32, 0.5] {
        let with = export(&mut r, &chart, &[], scale);
        let without = export(&mut r, &bare, &[], scale);
        let inked = with
            .rgba
            .chunks_exact(4)
            .zip(without.rgba.chunks_exact(4))
            .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 24))
            .count();
        assert!(inked > 0, "{scale}x: the text draws");
    }
    let id = r
        .register_chart(chart.config().clone(), Vec::new())
        .unwrap();
    r.chart_mut(id)
        .unwrap()
        .set_display(Some((
            (WIDTH as f32 * 0.3) as u32,
            (HEIGHT as f32 * 0.3) as u32,
        )))
        .unwrap();
    let (config, rect, scale) = r.chart(id).unwrap().display_config();
    assert!(scale < 0.31, "{scale}");
    let shown = Chart::new(config.into_owned());
    let view = r
        .create_chart_view(
            &shown,
            rect,
            renderer::ViewOptions::new().with_display_scale(scale),
        )
        .unwrap();
    assert!(
        view.annotation_map().find(0).is_some(),
        "the text is placed"
    );
    assert!(
        view.annotation_map().warnings().is_empty(),
        "{:?}",
        view.annotation_map().warnings()
    );
}

fn chart_without_items(chart: &Chart) -> Chart {
    let mut config = chart.config().clone();
    config.annotations.items.clear();
    Chart::new(config)
}

/// A shape with `below` sits under the data, one without over it.
#[test]
fn a_below_shape_sits_under_the_data_and_an_above_one_over_it() {
    let mut r = renderer();
    let series = [line()];
    for below in [true, false] {
        let chart = chart(vec![rect(
            (0.2, 0.2),
            (0.8, 0.8),
            filled(RED).with_below(below),
        )]);
        let img = export(&mut r, &chart, &series, 1.0);
        save(&format!("shapes-below-{below}"), &img);
        // The line at y = 5 is the plot's middle row.
        let on_line = pixel(&img, at(&chart, 1.0, 0.5, 0.5));
        if below {
            assert!(is_black(on_line), "below: the line shows over the fill");
        } else {
            assert!(is_red(on_line), "above: the fill covers the line");
        }
        assert!(is_red(pixel(&img, at(&chart, 1.0, 0.5, 0.3))));
    }
}

/// The hit map answers a shape anywhere inside it and not in a concave
/// notch; a drag moves the whole shape, a box handle one side, a vertex
/// handle one vertex, and a drag off the plot is refused.
#[test]
fn shapes_hit_drag_resize_and_move_their_vertices() {
    let r = renderer();
    let chart = chart(shapes());
    let area = chart.config().chart_area.0;
    let view = r
        .create_chart_view(&chart, area, renderer::ViewOptions::new())
        .unwrap();
    let map = view.annotation_map();
    let at1 = |rx: f32, ry: f32| {
        let (x, y) = at(&chart, 1.0, rx, ry);
        [x, y]
    };
    let index_at = |pos: [f32; 2]| {
        map.hit_test(pos)
            .and_then(|id| map.element(id))
            .map(|e| e.index)
    };
    assert_eq!(index_at(at1(0.2, 0.2)), Some(0), "the rectangle");
    assert_eq!(index_at(at1(0.7, 0.3)), Some(1), "the ellipse");
    assert_eq!(index_at(at1(0.3, 0.55)), Some(2), "the L's top arm");
    assert_eq!(index_at(at1(0.15, 0.8)), Some(2), "the L's left arm");
    assert_eq!(index_at(at1(0.35, 0.75)), None, "the L's notch");
    assert_eq!(index_at(at1(0.52, 0.12)), None, "the ellipse's box corner");

    // A whole-shape drag by (7, 5) moves the bounds by (7, 5).
    let l = map.find(2).unwrap();
    let before = map.bounds(l).unwrap();
    let mut layer = chart.config().annotations.clone();
    assert_eq!(
        map.drag_by(&mut layer, l, 7.0, 5.0),
        Some(NudgeResult::Moved)
    );
    let mut moved = chart.config().clone();
    moved.annotations = layer;
    let view2 = r
        .create_chart_view(&Chart::new(moved), area, renderer::ViewOptions::new())
        .unwrap();
    let after = view2
        .annotation_map()
        .bounds(view2.annotation_map().find(2).unwrap())
        .unwrap();
    assert!(
        (after.x - before.x - 7.0).abs() < 0.5
            && (after.y - before.y - 5.0).abs() < 0.5
            && (after.width - before.width).abs() < 0.5,
        "{before:?} -> {after:?}"
    );

    // The rectangle's east handle widens it by the drag.
    let rect_id = map.find(0).unwrap();
    let rect_before = map.bounds(rect_id).unwrap();
    let east = [
        rect_before.x + rect_before.width + 2.0,
        rect_before.y + rect_before.height * 0.5,
    ];
    assert_eq!(map.hit_resize_handle(rect_id, east), Some(ResizeHandle::E));
    let mut layer = chart.config().annotations.clone();
    assert_eq!(
        map.resize_by(&mut layer, rect_id, ResizeHandle::E, 20.0, 9.0),
        Some(NudgeResult::Moved)
    );
    let mut resized = chart.config().clone();
    resized.annotations = layer;
    let view3 = r
        .create_chart_view(&Chart::new(resized), area, renderer::ViewOptions::new())
        .unwrap();
    let rect_after = view3
        .annotation_map()
        .bounds(view3.annotation_map().find(0).unwrap())
        .unwrap();
    assert!(
        (rect_after.x - rect_before.x).abs() < 0.5
            && (rect_after.width - rect_before.width - 20.0).abs() < 0.5
            && (rect_after.height - rect_before.height).abs() < 0.5,
        "{rect_before:?} -> {rect_after:?}"
    );

    // The L's vertex 2 (the inner corner at 0.5, 0.6) is a vertex handle
    // and not a compass one; dragging it moves that vertex only.
    let corner = at1(0.5, 0.6);
    assert_eq!(map.hit_vertex(l, corner), Some(2));
    assert_eq!(map.hit_resize_handle(l, corner), None);
    let mut layer = chart.config().annotations.clone();
    assert_eq!(
        map.drag_vertex(&mut layer, l, 2, 0.0, 15.0),
        Some(NudgeResult::Moved)
    );
    let AnnotationKind::Polygon { vertices, .. } = &layer.items[2].kind else {
        unreachable!()
    };
    let Anchor::Ratio { x, y } = vertices[2] else {
        unreachable!()
    };
    let p = plot(&chart, 1.0);
    assert!(
        (x - 0.5).abs() < 1e-5 && (y - (0.6 + 15.0 / p.height)).abs() < 1e-4,
        "{x} {y}"
    );
    assert_eq!(vertices[1], Anchor::Ratio { x: 0.5, y: 0.5 });

    // Off the plot: refused and unchanged.
    let mut layer = chart.config().annotations.clone();
    let unchanged = layer.clone();
    assert!(matches!(
        map.drag_by(&mut layer, rect_id, 10_000.0, 0.0),
        Some(NudgeResult::Rejected(_))
    ));
    assert_eq!(layer, unchanged);
}

/// The vector export writes each shape as one closed path: the ellipse's
/// sixty-four chords read back as a polygon, the rectangle as a rectangle.
#[test]
fn the_vector_export_writes_closed_paths_for_shapes() {
    let mut r = renderer();
    let chart = chart(shapes());
    let svg = r
        .export_svg(
            renderer::ExportSource::chart(&chart, &[]),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    let file = svg_parts::read(&svg);
    let polygons: Vec<usize> = file
        .parts
        .iter()
        .filter_map(|p| match p {
            svg_parts::ReadPart::Part(DrawnPart::Polygon { points, .. }, None) => {
                Some(points.len())
            }
            _ => None,
        })
        .collect();
    assert!(
        polygons.contains(&64) && polygons.contains(&6),
        "the ellipse and the L as filled polygons: {polygons:?}"
    );
    assert!(
        file.parts
            .iter()
            .any(|p| matches!(p, svg_parts::ReadPart::Part(DrawnPart::Rect(_), None))),
        "the rectangle as a filled rectangle"
    );
}

/// On a polar chart a data-anchored shape is skipped with the
/// `NoValueAxis` warning while a ratio-anchored one draws.
#[test]
fn data_anchored_shapes_are_skipped_on_a_polar_chart() {
    let mut r = renderer();
    let mut chart = chart(vec![
        Annotation::new(AnnotationKind::Rect {
            from: Anchor::Data { x: 1.0, y: 1.0 },
            to: Anchor::Data { x: 3.0, y: 3.0 },
            style: filled(RED),
        }),
        ellipse((0.4, 0.4), (0.6, 0.6), filled(GREEN)),
    ]);
    chart.config_mut().set_polar(Some(Default::default()));
    let img = export(&mut r, &chart, &[], 1.0);
    save("shapes-polar", &img);
    assert!(is_green(pixel(&img, at(&chart, 1.0, 0.5, 0.5))));
    let view = r
        .create_chart_view(
            &chart,
            chart.config().chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    let map = view.annotation_map();
    assert_eq!(map.find(0), None);
    assert!(map.find(1).is_some());
    assert!(map.warnings().iter().any(|w| matches!(
        w,
        RenderWarning::AnnotationSkipped {
            index: 0,
            reason: AnnotationSkip::NoValueAxis
        }
    )));
}

/// The shapes round-trip through the config document with their default
/// style omitted.
#[test]
fn shapes_round_trip_through_the_config() {
    let chart = chart(shapes());
    let json = serde_json::to_string(chart.config()).unwrap();
    assert!(json.contains("\"Ellipse\"") && json.contains("\"Polygon\""));
    let back: renderer::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back.annotations, chart.config().annotations);
}

/// How much border ink lies in the square of half side `half` around
/// `(cx, y)`: the summed darkness of black ink over the export's
/// background, in pixels.
fn corner_ink(img: &RasterImage, (cx, cy): (f32, f32), half: f32) -> f32 {
    let x0 = (cx - half).floor().max(0.0) as u32;
    let y0 = (cy - half).floor().max(0.0) as u32;
    let x1 = ((cx + half).ceil() as u32).min(img.width);
    let y1 = ((cy + half).ceil() as u32).min(img.height);
    let mut sum = 0.0;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * img.width + x) * 4) as usize;
            let a = img.rgba[i + 3] as f32 / 255.0;
            let luma = (img.rgba[i] as f32 + img.rgba[i + 1] as f32 + img.rgba[i + 2] as f32)
                / (3.0 * 255.0);
            // A transparent background reads as white.
            sum += a * (1.0 - luma);
        }
    }
    sum
}

/// Every corner of a closed outline is joined, the first one too (#923):
/// a rectangle's border and a four-vertex polygon's, opaque and
/// translucent, at borders of 1, 2, 5 and 12 px and scales 1, 2 and 4,
/// hold the same ink at all four corners. The corners sit on whole
/// pixels so the four squares sample the same coverage.
#[test]
fn closed_outlines_join_every_corner() {
    let mut r = renderer();
    let probe = chart(Vec::new());
    let da = probe.config().data_area().expect("data area");
    let (left, top, side) = (40.0f32, 40.0f32, 160.0f32);
    let ratio = |px: f32, py: f32| (px / da.width as f32, py / da.height as f32);
    let (rx0, ry0) = ratio(left, top);
    let (rx1, ry1) = ratio(left + side, top + side);
    for alpha in [1.0f32, 0.5] {
        for width in [1.0f32, 2.0, 5.0, 12.0] {
            let border = AnnotationLineStyle::new()
                .with_color(Color::new(0.0, 0.0, 0.0, alpha))
                .with_width(width);
            let style = ShapeStyle::new()
                .with_fill(None)
                .with_border(border)
                .with_area(ShapeArea::Panel);
            let v = |x: f32, y: f32| Anchor::Ratio { x, y };
            let shapes = [
                ("rect", rect((rx0, ry0), (rx1, ry1), style.clone())),
                (
                    "polygon",
                    Annotation::new(AnnotationKind::Polygon {
                        vertices: vec![v(rx0, ry0), v(rx1, ry0), v(rx1, ry1), v(rx0, ry1)],
                        style: style.clone(),
                    }),
                ),
            ];
            for (name, shape) in shapes {
                let c = chart(vec![shape]);
                for scale in [1.0f32, 2.0, 4.0] {
                    let img = export(&mut r, &c, &[], scale);
                    let x0 = (da.x as f32 + left) * scale;
                    let y0 = (da.y as f32 + top) * scale;
                    let x1 = x0 + side * scale;
                    let y1 = y0 + side * scale;
                    let half = width * scale * 0.5 + 2.0;
                    let ink: Vec<f32> = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                        .into_iter()
                        .map(|p| corner_ink(&img, p, half))
                        .collect();
                    let (lo, hi) = ink
                        .iter()
                        .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
                    if hi - lo > 0.1 {
                        save(
                            &format!("closed-outline-{name}-{width}-{alpha}-{scale}x"),
                            &img,
                        );
                    }
                    assert!(
                        hi - lo <= 0.1,
                        "{name} border {width} px, alpha {alpha}, {scale}x: corner ink {ink:?}"
                    );
                }
            }
        }
    }
}

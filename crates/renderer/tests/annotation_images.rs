//! The picture annotation (`AnnotationKind::Image`, #830) through the
//! public renderer API: the picture stretched between its anchors at 1x
//! and 2x and cut to the plot area, a minified picture drawn from its
//! reduced levels without aliasing, the hit test, drag and resize of a
//! rectangle annotation, the SVG and PDF exports, the JSON round trip with
//! the bytes as base64 and shared rather than copied, and the refusal of
//! bytes that are not a PNG file; a picture in the panel's margin and one
//! under the data (#925).
//!
//! The test picture has four opaque primary quadrants, so a colour
//! predicate attributes a pixel to one of them; the expected places come
//! from the chart's data area and ratio anchors.

use std::sync::Arc;

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::save;
use renderer::layout::{ChartArea, NudgeResult, Rect, RectF};
use renderer::resize::ResizeHandle;
use renderer::{
    Anchor, Annotation, AnnotationKind, Chart, Color, DataLineStyleConfig, DataRenderType,
    LayerRef, RasterImage, Renderer, RendererDevice, SeriesConfig, ShapeArea,
};
use test_gpu::shared_device;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init")
}

/// A `side` × `side` PNG: red top left, green top right, blue bottom left,
/// yellow bottom right.
fn quadrants(side: u32) -> Arc<[u8]> {
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (right, bottom) = (x >= side / 2, y >= side / 2);
            rgba.extend_from_slice(match (right, bottom) {
                (false, false) => &[255, 0, 0, 255],
                (true, false) => &[0, 255, 0, 255],
                (false, true) => &[0, 0, 255, 255],
                (true, true) => &[255, 255, 0, 255],
            });
        }
    }
    let image = RasterImage {
        width: side,
        height: side,
        rgba,
    };
    Arc::from(renderer::encode_png(&image).unwrap())
}

/// A `side` × `side` PNG of one-pixel black and white checks.
fn checks(side: u32) -> Arc<[u8]> {
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let v = if (x + y) % 2 == 0 { 0 } else { 255 };
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let image = RasterImage {
        width: side,
        height: side,
        rgba,
    };
    Arc::from(renderer::encode_png(&image).unwrap())
}

fn image(from: (f32, f32), to: (f32, f32), png: &Arc<[u8]>) -> Annotation {
    Annotation::new(AnnotationKind::Image {
        from: Anchor::Ratio {
            x: from.0,
            y: from.1,
        },
        to: Anchor::Ratio { x: to.0, y: to.1 },
        image: png.clone(),
        area: ShapeArea::Plot,
        below: false,
    })
}

/// [`image`] with `area` and `below` set (#925).
fn placed(
    from: (f32, f32),
    to: (f32, f32),
    png: &Arc<[u8]>,
    area: ShapeArea,
    below: bool,
) -> Annotation {
    let mut item = image(from, to, png);
    if let AnnotationKind::Image {
        area: a, below: b, ..
    } = &mut item.kind
    {
        *a = area;
        *b = below;
    }
    item
}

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
    config.annotations.items = items;
    config.set_active_layer(LayerRef::Annotations);
    Chart::new(config)
}

fn plot(chart: &Chart, scale: f32) -> RectF {
    let da = chart.config().data_area().expect("data area");
    RectF {
        x: da.x as f32 * scale,
        y: da.y as f32 * scale,
        width: da.width as f32 * scale,
        height: da.height as f32 * scale,
    }
}

fn export(r: &mut Renderer, chart: &Chart, scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, &[]),
        renderer::ExportOptions::document(scale),
    )
    .block_on()
    .unwrap()
}

/// The pixel at ratio `(rx, ry)` of the plot.
fn at(img: &RasterImage, p: RectF, rx: f32, ry: f32) -> [u8; 4] {
    let x = ((p.x + rx * p.width).floor() as u32).min(img.width - 1);
    let y = ((p.y + ry * p.height).floor() as u32).min(img.height - 1);
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.rgba[i],
        img.rgba[i + 1],
        img.rgba[i + 2],
        img.rgba[i + 3],
    ]
}

/// `p` is `c`; white also matches the export's transparent background.
fn near(p: [u8; 4], c: [u8; 3]) -> bool {
    (c == WHITE && p[3] == 0)
        || (p[3] > 240 && (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 12))
}

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const YELLOW: [u8; 3] = [255, 255, 0];
const WHITE: [u8; 3] = [255, 255, 255];

/// The picture fills the rectangle between its anchors, each quadrant in
/// its place, and nothing past it, at 1x and 2x; a picture reaching past
/// the plot is cut at its edge.
#[test]
fn a_picture_fills_its_rectangle_and_is_cut_to_the_plot() {
    let mut r = renderer();
    let png = quadrants(64);
    let chart = chart(vec![
        image((0.1, 0.1), (0.5, 0.5), &png),
        image((0.8, 0.6), (1.2, 1.2), &png),
    ]);
    for s in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, s);
        save(&format!("annotation-image-{s}x"), &img);
        let p = plot(&chart, s);
        for (rx, ry, c) in [
            (0.2, 0.2, RED),
            (0.4, 0.2, GREEN),
            (0.2, 0.4, BLUE),
            (0.4, 0.4, YELLOW),
            (0.55, 0.3, WHITE),
            (0.3, 0.55, WHITE),
            (0.05, 0.3, WHITE),
            // The second picture: its red quadrant inside the plot.
            (0.9, 0.8, RED),
        ] {
            let got = at(&img, p, rx, ry);
            assert!(near(got, c), "{s}x at {rx} {ry}: {got:?}, {c:?}");
        }
        // Nothing of the second picture past the plot's right edge.
        let x = (p.x + p.width + 3.0 * s) as u32;
        for y in (p.y + 0.65 * p.height) as u32..(p.y + p.height) as u32 {
            let i = ((y * img.width + x) * 4) as usize;
            let px = [
                img.rgba[i],
                img.rgba[i + 1],
                img.rgba[i + 2],
                img.rgba[i + 3],
            ];
            assert!(near(px, WHITE), "{s}x: right of the plot at {y}: {px:?}");
        }
    }
}

/// A picture of one-pixel checks shown far smaller than its pixels reads
/// as an even grey, drawn from a reduced level, not as aliased checks.
#[test]
fn a_minified_picture_does_not_alias() {
    let mut r = renderer();
    let png = checks(512);
    let chart = chart(vec![image((0.1, 0.1), (0.4, 0.5), &png)]);
    let img = export(&mut r, &chart, 1.0);
    save("annotation-image-minified", &img);
    let p = plot(&chart, 1.0);
    for (rx, ry) in [(0.15, 0.15), (0.25, 0.3), (0.35, 0.45), (0.2, 0.4)] {
        let px = at(&img, p, rx, ry);
        assert!((100..=155).contains(&px[0]), "a grey at {rx} {ry}: {px:?}");
    }
}

/// The picture is hit inside its rectangle, dragged as a whole, and
/// resized by its compass handles, as a rectangle annotation is.
#[test]
fn a_picture_is_hit_dragged_and_resized() {
    let r = renderer();
    let png = quadrants(16);
    let chart = chart(vec![image((0.2, 0.2), (0.4, 0.4), &png)]);
    let area = chart.config().chart_area.0;
    let view = r
        .create_chart_view(&chart, area, renderer::ViewOptions::new())
        .unwrap();
    let map = view.annotation_map();
    let p = plot(&chart, 1.0);
    let px = |rx: f32, ry: f32| [p.x + rx * p.width, p.y + ry * p.height];
    let id = map.hit_test(px(0.3, 0.3)).expect("hit inside");
    assert_eq!(map.element(id).map(|e| e.index), Some(0));
    assert_eq!(map.hit_test(px(0.5, 0.5)), None, "nothing outside");
    let before = map.bounds(id).unwrap();

    // A whole drag moves both anchors and keeps the picture shared.
    let mut layer = chart.config().annotations.clone();
    assert_eq!(
        map.drag_by(&mut layer, id, 30.0, 10.0),
        Some(NudgeResult::Moved)
    );
    let AnnotationKind::Image { from, image, .. } = &layer.items[0].kind else {
        unreachable!()
    };
    assert!(Arc::ptr_eq(image, &png), "the bytes are shared, not copied");
    let Anchor::Ratio { x, y } = *from else {
        unreachable!()
    };
    assert!((x - (0.2 + 30.0 / p.width)).abs() < 1e-4, "{x}");
    assert!((y - (0.2 + 10.0 / p.height)).abs() < 1e-4, "{y}");

    // The east handle widens it.
    let east = [
        before.x + before.width + 2.0,
        before.y + before.height * 0.5,
    ];
    assert_eq!(map.hit_resize_handle(id, east), Some(ResizeHandle::E));
    let mut layer = chart.config().annotations.clone();
    assert_eq!(
        map.resize_by(&mut layer, id, ResizeHandle::E, 24.0, 7.0),
        Some(NudgeResult::Moved)
    );
    let mut resized = chart.config().clone();
    resized.annotations = layer;
    let view2 = r
        .create_chart_view(&Chart::new(resized), area, renderer::ViewOptions::new())
        .unwrap();
    let map2 = view2.annotation_map();
    let after = map2.bounds(map2.find(0).unwrap()).unwrap();
    assert!(
        (after.width - before.width - 24.0).abs() < 0.5
            && (after.height - before.height).abs() < 0.5
            && (after.x - before.x).abs() < 0.5,
        "{before:?} -> {after:?}"
    );
    // The selected picture has a selection box.
    assert!(map.selection_box(id).is_some());
}

/// The SVG and PDF exports write the picture as an image at the export's
/// resolution.
#[test]
fn the_vector_exports_write_the_picture() {
    let mut r = renderer();
    let chart = chart(vec![image((0.1, 0.1), (0.5, 0.5), &quadrants(64))]);
    let svg = r
        .export_svg(
            renderer::ExportSource::chart(&chart, &[]),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    assert!(svg.contains("<image "), "the SVG holds the picture");
    let pdf = r
        .export_pdf(
            renderer::ExportSource::chart(&chart, &[]),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.contains("/Subtype /Image"),
        "the PDF holds the picture"
    );
}

/// The picture round-trips through the config as base64; bytes that are
/// not a PNG file are refused, and so is a string that is not base64.
#[test]
fn pictures_round_trip_and_other_bytes_are_refused() {
    let png = quadrants(8);
    let chart = chart(vec![image((0.1, 0.1), (0.5, 0.5), &png)]);
    let json = serde_json::to_string(chart.config()).unwrap();
    assert!(json.contains("\"image\":\"iVBORw0KGgo"), "base64 PNG");
    let back: renderer::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back.annotations, chart.config().annotations);
    assert!(chart.config().annotations.validate().is_ok());

    let text = image((0.1, 0.1), (0.5, 0.5), &Arc::from(&b"GIF89a"[..]));
    let err = text.validate().unwrap_err();
    assert!(format!("{err:?}").contains("AnnotationImage"), "{err:?}");
    let broken = json.replace("\"image\":\"iVBOR", "\"image\":\"!VBOR");
    assert!(serde_json::from_str::<renderer::Config>(&broken).is_err());
}

/// The pixel at `(x, y)` of `img`.
fn pixel(img: &RasterImage, x: f32, y: f32) -> [u8; 4] {
    let x = (x.floor() as u32).min(img.width - 1);
    let y = (y.floor() as u32).min(img.height - 1);
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.rgba[i],
        img.rgba[i + 1],
        img.rgba[i + 2],
        img.rgba[i + 3],
    ]
}

/// A picture with `ShapeArea::Panel` reaches into the margin past the
/// plot's right edge, drawn whole at 1x and 2x, and is hit and dragged
/// there; with the default `Plot` it is cut at the edge (#925).
#[test]
fn a_panel_picture_reaches_into_the_margin() {
    let mut r = renderer();
    let png = quadrants(64);
    for (area, inked) in [(ShapeArea::Panel, true), (ShapeArea::Plot, false)] {
        let chart = chart(vec![placed((0.8, 0.2), (1.15, 0.6), &png, area, false)]);
        for s in [1.0f32, 2.0] {
            let img = export(&mut r, &chart, s);
            save(&format!("annotation-image-{area:?}-{s}x"), &img);
            let p = plot(&chart, s);
            // The green quadrant's part right of the plot, in the margin.
            let margin = (p.x + p.width + 6.0 * s, p.y + 0.3 * p.height);
            let got = pixel(&img, margin.0, margin.1);
            assert_eq!(near(got, GREEN), inked, "{area:?} {s}x margin: {got:?}");
            assert!(near(at(&img, p, 0.85, 0.3), RED), "{area:?} {s}x inside");
        }
        let view = r
            .create_chart_view(
                &chart,
                chart.config().chart_area.0,
                renderer::ViewOptions::new(),
            )
            .unwrap();
        let map = view.annotation_map();
        let p = plot(&chart, 1.0);
        let margin = [p.x + p.width + 6.0, p.y + 0.3 * p.height];
        let hit = map.hit_test(margin);
        assert_eq!(hit.is_some(), inked, "{area:?}: hit in the margin");
        if let Some(id) = hit {
            let bounds = map.bounds(id).unwrap();
            assert!(bounds.x + bounds.width > p.x + p.width + 10.0, "{bounds:?}");
            let mut layer = chart.config().annotations.clone();
            assert_eq!(
                map.drag_by(&mut layer, id, -12.0, 5.0),
                Some(NudgeResult::Moved)
            );
        }
    }
}

/// A picture with `below` is drawn under the data, an above one over it,
/// in the PNG at 1x and 2x and in the SVG and PDF exports (#925).
#[test]
fn a_below_picture_sits_under_the_data() {
    let mut r = renderer();
    r.add_column("x", &vec![0.0, 1.0]).unwrap();
    r.add_column("y", &vec![0.5, 0.5]).unwrap();
    let line = SeriesConfig::new(
        "line",
        "x",
        "y",
        DataRenderType::Xy(renderer::data_config::XySeries::line(
            DataLineStyleConfig::new()
                .with_line_color(Color::BLACK)
                .with_line_width(6.0),
        )),
    );
    let png = quadrants(64);
    for below in [true, false] {
        let mut c = chart(vec![placed(
            (0.2, 0.2),
            (0.8, 0.8),
            &png,
            ShapeArea::Plot,
            below,
        )]);
        let mut config = c.config().clone();
        config.bottom_x.min = 0.0;
        config.bottom_x.max = 1.0;
        config.left_y.min = 0.0;
        config.left_y.max = 1.0;
        c = Chart::new(config);
        for s in [1.0f32, 2.0] {
            let img = r
                .export_rgba(
                    renderer::ExportSource::chart(&c, std::slice::from_ref(&line)),
                    renderer::ExportOptions::document(s),
                )
                .block_on()
                .unwrap();
            save(&format!("annotation-image-below-{below}-{s}x"), &img);
            let p = plot(&c, s);
            let got = at(&img, p, 0.3, 0.5);
            let black = got[3] > 240 && got[0] < 40 && got[1] < 40 && got[2] < 40;
            assert_eq!(black, below, "below={below} {s}x on the line: {got:?}");
            assert!(
                near(at(&img, p, 0.3, 0.3), RED),
                "below={below} {s}x picture"
            );
        }
        let svg = r
            .export_svg(
                renderer::ExportSource::chart(&c, std::slice::from_ref(&line)),
                renderer::ExportOptions::document(1.0),
            )
            .block_on()
            .unwrap();
        // The data is written as an image of the plot; the picture as one
        // of its own rectangle, right of the plot's left edge. A below
        // picture comes first.
        let xs: Vec<f32> = svg
            .split("<image x=\"")
            .skip(1)
            .map(|rest| rest[..rest.find('"').unwrap()].parse().unwrap())
            .collect();
        assert_eq!(
            xs.len(),
            2,
            "below={below}: the picture and the data {xs:?}"
        );
        assert_eq!(xs[0] > xs[1], below, "below={below}: SVG order {xs:?}");
        let pdf = r
            .export_pdf(
                renderer::ExportSource::chart(&c, std::slice::from_ref(&line)),
                renderer::ExportOptions::document(1.0),
            )
            .block_on()
            .unwrap();
        assert!(
            String::from_utf8_lossy(&pdf).contains("/Subtype /Image"),
            "below={below}: the PDF holds the picture"
        );
    }
}

/// `area` and `below` are omitted from JSON while default and round-trip
/// when set; a document of today reads them as `Plot` and `false` (#925).
#[test]
fn picture_area_and_order_round_trip() {
    let png = quadrants(8);
    let plain = chart(vec![image((0.1, 0.1), (0.5, 0.5), &png)]);
    let json = serde_json::to_string(plain.config()).unwrap();
    assert!(
        !json.contains("\"area\"") && !json.contains("\"below\""),
        "{json}"
    );
    let set = chart(vec![placed(
        (0.1, 0.1),
        (0.5, 0.5),
        &png,
        ShapeArea::Panel,
        true,
    )]);
    let json = serde_json::to_string(set.config()).unwrap();
    assert!(json.contains("\"area\":\"Panel\"") && json.contains("\"below\":true"));
    let back: renderer::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back.annotations, set.config().annotations);
    assert!(back.annotations.items[0].is_underlay());
}

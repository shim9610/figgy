//! Interactions on Web Mercator axes (#699, CLAUDE.md rule 6), through the
//! public renderer API and the headless `export_rgba`: the picked highlight,
//! `step_selection`, the annotation layer and its pointer round trip, the
//! same placement at 1x and 2x, a moved and resized plot area, an overlay
//! layer on a Web Mercator axis over a linear base, and a subplot linked to
//! a Web Mercator parent.
//!
//! The draw and pick agreement at every zoom is in `pick_draw_agreement.rs`
//! (`web_mercator_axis_places_points_at_every_zoom`); the edits of the scale
//! are in the SSOT invalidation matrix.
//!
//! Grid, legend, title and axis lines are off, and every mark has its own
//! pure colour, so a colour predicate attributes every pixel to one mark.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, RED, centroid, is, markers, pick_at, picked, pixel_rgba as pixel,
    renderer_rgba as renderer, upload,
};

use renderer::config::AxisScale;
use renderer::layout::{ChartArea, Rect};
use renderer::{Chart, Color, RasterImage, Renderer, SeriesConfig};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
/// The default picked-highlight colour.
const GOLD: Color = Color::from_rgb8(255, 215, 0);

/// The windows every test runs on: most of the world, and a city block at
/// about zoom 17 (a 512 px tile per `2^17` of the world's height) around
/// 37.5° N, where an f32 latitude alone could not place a pixel.
fn windows() -> [(f64, f64); 2] {
    [(-80.0, 80.0), city()]
}

fn city() -> (f64, f64) {
    let merc = |lat: f64| AxisScale::WebMercator.forward(lat).unwrap();
    let unmerc = |m: f64| AxisScale::WebMercator.inverse(m).unwrap();
    let span = std::f64::consts::TAU * f64::from(HEIGHT) / (512.0 * 2f64.powi(17));
    let middle = merc(37.5);
    (unmerc(middle - span / 2.0), unmerc(middle + span / 2.0))
}

/// Three points at a quarter, the middle and three quarters of the window's
/// Mercator height.
fn points((low, high): (f64, f64)) -> [(f64, f64); 3] {
    let merc = |lat: f64| AxisScale::WebMercator.forward(lat).unwrap();
    let unmerc = |m: f64| AxisScale::WebMercator.inverse(m).unwrap();
    let at = |f: f64| unmerc(merc(low) + f * (merc(high) - merc(low)));
    [(2.0, at(0.25)), (5.0, at(0.5)), (8.0, at(0.75))]
}

/// A bare chart: x over 0..10, y a Web Mercator axis over `y_min..y_max`.
fn config(y_min: f64, y_max: f64) -> renderer::Config {
    chart_with_y(AxisScale::WebMercator, y_min, y_max)
}

/// A bare chart: x over 0..10, y on `scale` over `y_min..y_max`, set through
/// the range helpers as a host does.
fn chart_with_y(scale: AxisScale, y_min: f64, y_max: f64) -> renderer::Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.chart_title.visible = false;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.line_visible = false;
    }
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 10.0);
    chart.with_axis_range_change(|c| {
        for axis in [&mut c.left_y, &mut c.right_y] {
            axis.scale = scale.clone();
        }
    });
    chart.set_y_range(y_min, y_max);
    chart.config().clone()
}

fn export(
    r: &mut Renderer,
    config: &renderer::Config,
    series: &[SeriesConfig],
    scale: f32,
) -> RasterImage {
    let chart = Chart::new(config.clone());
    r.export_rgba(
        renderer::ExportSource::chart(&chart, series),
        // The whole document: overlay layers and subplots draw too.
        renderer::ExportOptions::document(scale),
    )
    .block_on()
    .unwrap()
}

/// The data area of `config` at `scale`, in image pixels.
fn data_area(config: &renderer::Config, scale: f32) -> (f32, f32, f32, f32) {
    let da = config.scaled(scale).data_area().unwrap().0;
    (da.x as f32, da.y as f32, da.width as f32, da.height as f32)
}

/// Where the chrome of `config` places `(x, y)` at `scale`, against its own
/// `left_y` (or `y_axis` when given).
fn chrome_at(
    config: &renderer::Config,
    y_axis: Option<&renderer::config::AxisOptions>,
    x: f64,
    y: f64,
    scale: f32,
) -> (f32, f32) {
    let (ax, ay, aw, ah) = data_area(config, scale);
    let scaled = config.scaled(scale);
    let fx = renderer::layout::axis_fraction(x, &scaled.bottom_x, aw);
    let fy = renderer::layout::axis_fraction(y, y_axis.unwrap_or(&scaled.left_y), ah);
    (ax + aw * fx, ay + ah * (1.0 - fy))
}

fn fixture(r: &mut Renderer, window: (f64, f64)) -> [SeriesConfig; 1] {
    let points = points(window);
    upload(r, "tx", points.iter().map(|p| p.0).collect());
    upload(r, "ty", points.iter().map(|p| p.1).collect());
    [markers("m", "tx", "ty", RED)]
}

/// The picked highlight rings the mark where the axis puts it, on the world
/// and the city window, at 1x and 2x.
#[test]
fn the_picked_highlight_rings_a_point() {
    for window in windows() {
        let mut r = renderer();
        let series = fixture(&mut r, window);
        let plain = config(window.0, window.1);
        for index in [0, 2] {
            let (x, y) = points(window)[index];
            let config = picked(plain.clone(), "m", index);
            for scale in [1.0f32, 2.0] {
                let img = export(&mut r, &config, &series, scale);
                let at = chrome_at(&config, None, x, y, scale);
                let ring = centroid(&img, at, 14.0 * scale, is(GOLD)).unwrap_or_else(|| {
                    panic!("{window:?} {scale}x point {index}: no highlight at {at:?}")
                });
                assert!(
                    (ring.0 - at.0).abs() < 1.5 && (ring.1 - at.1).abs() < 1.5,
                    "{window:?} {scale}x point {index}: ring at {ring:?}, mark at {at:?}"
                );
            }
        }
    }
}

/// `step_selection` walks the indices of a series on a Web Mercator axis,
/// and the highlight follows to the next point.
#[test]
fn a_step_moves_the_selection_to_the_next_point() {
    let window = city();
    let mut r = renderer();
    let series = fixture(&mut r, window);
    let mut config = picked(config(window.0, window.1), "m", 0);
    let stepped = config
        .step_selection(&series, 1, 0, |_| Some(3))
        .expect("a point selection steps");
    assert!(stepped);
    assert_eq!(
        config.picked_data.as_ref().unwrap().refs[0],
        renderer::PickedDataRef::Point {
            source_id: None,
            series_id: "m".into(),
            point_index: 1,
        }
    );
    let img = export(&mut r, &config, &series, 1.0);
    let (x, y) = points(window)[1];
    let at = chrome_at(&config, None, x, y, 1.0);
    let ring = centroid(&img, at, 14.0, is(GOLD)).expect("the highlight moved to point 1");
    assert!((ring.0 - at.0).abs() < 1.5 && (ring.1 - at.1).abs() < 1.5);
}

/// Every point sits at the same place at 1x and 2x: the 2x centroid is the
/// 1x centroid doubled, within the pixel snapping of each.
#[test]
fn one_x_and_two_x_place_every_point_alike() {
    for window in windows() {
        let mut r = renderer();
        let series = fixture(&mut r, window);
        let config = config(window.0, window.1);
        let one = export(&mut r, &config, &series, 1.0);
        let two = export(&mut r, &config, &series, 2.0);
        for (x, y) in points(window) {
            let at1 = chrome_at(&config, None, x, y, 1.0);
            let at2 = chrome_at(&config, None, x, y, 2.0);
            let c1 = centroid(&one, at1, 8.0, is(RED)).expect("1x mark");
            let c2 = centroid(&two, at2, 16.0, is(RED)).expect("2x mark");
            assert!(
                (c1.0 - at1.0).abs() < 1.0 && (c1.1 - at1.1).abs() < 1.0,
                "{window:?} lat {y}: 1x {c1:?}, chrome {at1:?}"
            );
            assert!(
                (c2.0 - 2.0 * c1.0).abs() <= 1.5 && (c2.1 - 2.0 * c1.1).abs() <= 1.5,
                "{window:?} lat {y}: 1x {c1:?}, 2x {c2:?}"
            );
        }
    }
}

/// The annotation layer reads the Web Mercator axis: a span between two
/// latitudes and a reference line are drawn where the chrome puts them, a
/// data anchor round trips through the pointer conversion, and the
/// conversion agrees with the chrome.
#[test]
fn annotations_place_and_round_trip_on_a_web_mercator_axis() {
    use renderer::AnnotationSpace;
    use renderer::pixel_space_for_config;
    use renderer::{Anchor, AnchorKind, Annotation, AnnotationAxis, AnnotationKind};
    for window in windows() {
        let mut r = renderer();
        let series = fixture(&mut r, window);
        let mut config = config(window.0, window.1);
        let lat = |f: f64| {
            let merc = |v: f64| AxisScale::WebMercator.forward(v).unwrap();
            AxisScale::WebMercator
                .inverse(merc(window.0) + f * (merc(window.1) - merc(window.0)))
                .unwrap()
        };
        let (from, to, line) = (lat(0.1), lat(0.3), lat(0.8));
        config.annotations.items = vec![
            Annotation::new(AnnotationKind::Span {
                axis: AnnotationAxis::Y,
                from,
                to,
                fill: GREEN,
            }),
            Annotation::new(AnnotationKind::ReferenceLine {
                axis: AnnotationAxis::Y,
                value: line,
                style: renderer::AnnotationLineStyle::new()
                    .with_color(BLUE)
                    .with_width(3.0),
                label: None,
                below: false,
            }),
        ];
        for scale in [1.0f32, 2.0] {
            let img = export(&mut r, &config, &series, scale);
            let column = data_area(&config, scale).0 + 10.0 * scale;
            let line_row = chrome_at(&config, None, 0.0, line, scale).1;
            let found = centroid(&img, (column, line_row), 6.0 * scale, is(BLUE))
                .unwrap_or_else(|| panic!("{window:?} {scale}x: no reference line"));
            assert!(
                (found.1 - line_row).abs() < 1.0,
                "{window:?} {scale}x: the line at row {}, the chrome at {line_row}",
                found.1
            );
            let top = chrome_at(&config, None, 0.0, to, scale).1;
            let bottom = chrome_at(&config, None, 0.0, from, scale).1;
            for (row, inside) in [
                (top + 2.0, true),
                (bottom - 2.0, true),
                (top - 3.0, false),
                (bottom + 3.0, false),
            ] {
                let p = pixel(&img, column as u32, row as u32);
                assert_eq!(
                    is(GREEN)(p),
                    inside,
                    "{window:?} {scale}x: span at row {row} (top {top}, bottom {bottom})"
                );
            }
        }
        let space = pixel_space_for_config(&config);
        let height = f64::from(data_area(&config, 1.0).3);
        for f in [0.0, 0.1, 0.5, 0.77, 1.0] {
            let value = lat(f);
            let px = space
                .value_to_px(AnnotationAxis::Y, value)
                .expect("inside the axis");
            let row = chrome_at(&config, None, 0.0, value, 1.0).1;
            assert!(
                (px - row).abs() < 0.01,
                "{window:?} lat {value}: the space at {px}, the chrome at {row}"
            );
            // The pixel is an f32: the round trip holds to a small part of
            // a pixel's latitude.
            let back = space.px_to_value(AnnotationAxis::Y, px).unwrap();
            let per_px = (window.1 - window.0) / height;
            assert!(
                (back - value).abs() <= 1e-3 * per_px.max(1e-9) + 1e-12,
                "{window:?} lat {value}: back {back}"
            );
        }
        let (x, y) = points(window)[2];
        let anchor = Anchor::Data { x, y };
        let px = space.anchor_to_px(&anchor).expect("a data anchor places");
        match space.px_to_anchor(px, AnchorKind::Data) {
            Some(Anchor::Data { x: bx, y: by }) => {
                assert!((bx - x).abs() < 1e-4, "{window:?}: x {bx}");
                let per_px = (window.1 - window.0) / height;
                assert!((by - y).abs() < 1e-3 * per_px, "{window:?}: y {by}");
            }
            other => panic!("{window:?}: {other:?}"),
        }
    }
}

/// A plot area moved and resized through the drag API is drawn and picked
/// where its rebuilt transform puts each point.
#[test]
fn a_moved_and_resized_plot_area_picks_where_it_draws() {
    use renderer::layout::{Element, NudgeResult, Side};
    let measure =
        renderer::CpuTextMeasure::for_style(&renderer::default::default_config().draw_style);
    for window in windows() {
        let mut r = renderer();
        r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
            .unwrap();
        let series = fixture(&mut r, window);
        let mut config = config(window.0, window.1);
        assert_eq!(
            config.nudge(Element::DataArea, &measure, 12.0, -8.0),
            NudgeResult::Moved
        );
        assert_eq!(
            config.nudge(Element::DataAreaEdge(Side::Right), &measure, -40.0, 0.0),
            NudgeResult::Moved
        );
        assert_eq!(
            config.nudge(Element::DataAreaEdge(Side::Top), &measure, 0.0, 30.0),
            NudgeResult::Moved
        );
        for scale in [1.0f32, 2.0] {
            let img = export(&mut r, &config, &series, scale);
            for (index, (x, y)) in points(window).into_iter().enumerate() {
                let at = chrome_at(&config, None, x, y, scale);
                let mark = centroid(&img, at, 8.0 * scale, is(RED))
                    .unwrap_or_else(|| panic!("{window:?} {scale}x: no mark {index}"));
                assert!(
                    (mark.0 - at.0).abs() < 1.0 && (mark.1 - at.1).abs() < 1.0,
                    "{window:?} {scale}x point {index}: drawn at {mark:?}, chrome {at:?}"
                );
                assert_eq!(
                    pick_at(&mut r, &config, &series, at, scale),
                    Some(("m".into(), index)),
                    "{window:?} {scale}x point {index}"
                );
            }
        }
    }
}

/// An overlay layer whose y axis is Web Mercator places its series by that
/// axis, over a linear base axis, and picks it there: the shape a map
/// overlay's own layer takes.
#[test]
fn an_overlay_on_a_web_mercator_axis_draws_and_picks_by_its_axis() {
    let mut r = renderer();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    upload(&mut r, "bx", vec![1.0, 9.0]);
    upload(&mut r, "by", vec![10.0, 90.0]);
    let window = city();
    let points = points(window);
    upload(&mut r, "ox", points.iter().map(|p| p.0).collect());
    upload(&mut r, "oy", points.iter().map(|p| p.1).collect());
    let series = [
        markers("base", "bx", "by", BLUE),
        markers("over", "ox", "oy", RED),
    ];
    let mut config = chart_with_y(AxisScale::Linear, 0.0, 100.0);
    let mut overlay = renderer::OverlayLayer::new().with_series(vec!["over".into()]);
    overlay.y_axis.scale = AxisScale::WebMercator;
    overlay.y_axis.min = window.0;
    overlay.y_axis.max = window.1;
    overlay.y_axis.out_margin = 60.0;
    config.overlays.push(overlay);
    config
        .validate_chart()
        .expect("a Web Mercator overlay axis validates");
    let overlay_axis = config.overlays[0].y_axis.clone();
    let mut active = config.clone();
    active.set_active_layer(renderer::LayerRef::Overlay(0));
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &config, &series, scale);
        for (index, &(x, y)) in points.iter().enumerate() {
            let at = chrome_at(&config, Some(&overlay_axis), x, y, scale);
            let mark = centroid(&img, at, 8.0 * scale, is(RED))
                .unwrap_or_else(|| panic!("{scale}x: no overlay mark {index} at {at:?}"));
            assert!(
                (mark.0 - at.0).abs() < 1.0 && (mark.1 - at.1).abs() < 1.0,
                "{scale}x overlay point {index}: drawn at {mark:?}, chrome {at:?}"
            );
            assert_eq!(
                pick_at(&mut r, &active, &series, at, scale),
                Some(("over".into(), index)),
                "{scale}x overlay point {index}"
            );
        }
    }
    // An overlay's x axis cannot take the scale.
    let mut refused = config.clone();
    refused.overlays[0].x_axis = refused.overlays[0].y_axis.clone();
    refused.overlays[0].x_axis.scale = AxisScale::WebMercator;
    assert!(refused.validate_chart().is_err());
}

/// A subplot linked on y to a Web Mercator parent takes the parent's scale
/// and range, and its series lands where its own chrome puts it.
#[test]
fn a_subplot_linked_to_a_web_mercator_axis_takes_its_scale() {
    let mut r = renderer();
    let window = (-70.0, 75.0);
    upload(&mut r, "sx", vec![2.0, 7.0]);
    upload(&mut r, "sy", vec![-40.0, 60.0]);
    let series = [markers("sub", "sx", "sy", RED)];
    let mut config = config(window.0, window.1);
    config.chart_area.0.width = WIDTH / 2;
    let mut sub_config = config.clone();
    sub_config.chart_area.0.x = WIDTH / 2;
    sub_config.left_y.scale = AxisScale::Linear;
    sub_config.left_y.min = 0.0;
    sub_config.left_y.max = 100.0;
    config.subplots = vec![
        renderer::Subplot::new(sub_config, &["sub"])
            .with_link_y(renderer::CellRef::Parent)
            .with_text_scale(Default::default()),
    ];
    let linked = config.subplot_config(0).expect("the subplot resolves");
    assert_eq!(linked.left_y.scale, AxisScale::WebMercator);
    assert_eq!((linked.left_y.min, linked.left_y.max), window);
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &config, &series, scale);
        for (x, y) in [(2.0, -40.0), (7.0, 60.0)] {
            let at = chrome_at(&linked, None, x, y, scale);
            let mark = centroid(&img, at, 8.0 * scale, is(RED))
                .unwrap_or_else(|| panic!("{scale}x: no subplot mark at {at:?}"));
            assert!(
                (mark.0 - at.0).abs() < 1.0 && (mark.1 - at.1).abs() < 1.0,
                "{scale}x subplot lat {y}: drawn at {mark:?}, chrome {at:?}"
            );
        }
    }
}

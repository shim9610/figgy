//! Turned text (#819): tick labels turned at their ticks, axis titles
//! turned about their centres and text notes turned about their anchors,
//! through the public renderer API. The fitted layout keeps the turned
//! labels and titles in their margins, the drawn ink stays inside each
//! element's hit region, a press on the ink hits it, a drag moves it, and
//! the vector exports write the turn. Angles outside -90..=90 and angles on
//! charts that place their labels by their own geometry are refused.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use test_gpu::shared_device;

use renderer::config::Category;
use renderer::layout::{ChartArea, NudgeResult, Rect, RectF, Side};
use renderer::sink::{Border, PlacedText, Sink, Slot, StrokeStyle};
use renderer::{
    Anchor, Annotation, AnnotationKind, AxisLabelElement, AxisTitleElement, BoxStyle, Chart, Color,
    Config, CpuTextMeasure, Draggable, HitMap, LayerRef, NoteAlign, RasterImage, Renderer,
    RendererDevice, RuleKind, Selectable, SelectionGeometry,
};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 420;

/// Gene names long enough that level labels would collide.
const NAMES: [&str; 6] = [
    "Glyceraldehyde-3P",
    "Phosphoglycerate",
    "Enolase-1",
    "Pyruvate kinase",
    "Hexokinase-2",
    "Aldolase A",
];

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init")
}

fn text(s: &str, size: f32) -> renderer::text::RichText {
    renderer::text::RichText::plain(s, Color::BLACK, size, "")
}

/// A categorical x axis of [`NAMES`] turned -45 degrees, y labels turned
/// 30 degrees, the y title level and the x title turned 10 degrees; the
/// legend, the chart title and the grid off, the layout fitted.
fn turned_chart() -> Config {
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
    config.bottom_x.categories = Some(
        NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| Category::new(format!("g{i}"), name.to_string()))
            .collect(),
    );
    config.bottom_x.label_style.angle_degrees = Some(-45.0);
    config.bottom_x.title_option.text = text("Enzyme", 20.0);
    config.bottom_x.title_option.angle_degrees = Some(10.0);
    config.left_y.min = 0.0;
    config.left_y.max = 1000.0;
    config.left_y.major_spacing = 250.0;
    config.left_y.label_style.angle_degrees = Some(30.0);
    config.left_y.title_option.text = text("Activity", 20.0);
    config.left_y.title_option.angle_degrees = Some(0.0);
    config.validate_chart().expect("valid");
    let mut chart = Chart::new(config);
    chart.fit_layout();
    chart.config().clone()
}

fn measure(config: &Config) -> CpuTextMeasure {
    CpuTextMeasure::for_style(&config.draw_style)
}

fn export(r: &mut Renderer, config: &Config, at: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(&Chart::new(config.clone()), &[]),
        renderer::ExportOptions::document(at).with_clear(Color::WHITE),
    )
    .block_on()
    .expect("export")
}

/// The bounding box of the dark pixels of `image` inside `within`.
fn ink(image: &RasterImage, within: RectF) -> Option<RectF> {
    let x0 = within.x.floor().max(0.0) as u32;
    let y0 = within.y.floor().max(0.0) as u32;
    let x1 = ((within.x + within.width).ceil().max(0.0) as u32).min(image.width);
    let y1 = ((within.y + within.height).ceil().max(0.0) as u32).min(image.height);
    let mut found: Option<(u32, u32, u32, u32)> = None;
    for y in y0..y1 {
        for x in x0..x1 {
            let at = ((y * image.width + x) * 4) as usize;
            let pixel = &image.rgba[at..at + 4];
            if pixel[..3].iter().map(|c| u32::from(*c)).sum::<u32>() < 3 * 128 {
                let (l, t, r, b) = found.unwrap_or((x, y, x, y));
                found = Some((l.min(x), t.min(y), r.max(x), b.max(y)));
            }
        }
    }
    found.map(|(l, t, r, b)| RectF {
        x: l as f32,
        y: t as f32,
        width: (r - l + 1) as f32,
        height: (b - t + 1) as f32,
    })
}

fn inside(inner: RectF, outer: RectF, slack: f32) -> bool {
    inner.x >= outer.x - slack
        && inner.y >= outer.y - slack
        && inner.x + inner.width <= outer.x + outer.width + slack
        && inner.y + inner.height <= outer.y + outer.height + slack
}

fn apart(a: RectF, b: RectF) -> bool {
    a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y
}

/// Every text block an element places, with its turn.
#[derive(Default)]
struct Texts(Vec<(RectF, Option<(f32, (f32, f32))>)>);

impl Sink for Texts {
    fn text(&mut self, _: Slot, text: &PlacedText<'_>) {
        self.0.push((text.rect(), text.rotation));
    }
    fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], _: &StrokeStyle<'_>) {}
    fn rect(&mut self, _: Slot, _: RectF, _: Option<Color>, _: Option<Border<'_>>) {}
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
    fn path(&mut self, _: Slot, _: &[renderer::sink::PathSegment], _: &StrokeStyle<'_>) {}
    fn polygon(&mut self, _: Slot, _: &[[f32; 2]], _: Option<Color>, _: Option<&StrokeStyle<'_>>) {}
    fn ramp(&mut self, _: Slot, _: RectF, _: &renderer::ColorBarOptions) {}
}

fn texts(config: &Config, element: &dyn Selectable) -> Vec<(RectF, Option<(f32, (f32, f32))>)> {
    let mut sink = Texts::default();
    assert!(element.emit(config, &measure(config), &mut sink));
    sink.0
}

/// Each turned x label turns about a point on its category's centre line
/// below the tick, its top no closer to the axis than a level label's; the
/// fitted margins hold the turned labels and keep the titles clear of them;
/// the ink at 1x and 2x stays inside the hit regions, and a press on it hits
/// the labels.
#[test]
fn turned_labels_and_titles_sit_in_their_margins_at_1x_and_2x() {
    let mut r = renderer();
    let config = turned_chart();
    let da = RectF::from_rect(&config.data_area().unwrap().0);
    let labels = texts(&config, &AxisLabelElement { side: Side::Bottom });
    assert_eq!(labels.len(), NAMES.len());
    // One row (#892): the level boxes would be staggered, the turned
    // labels do not touch, so every label turns at the same depth (within
    // its own ink height: a name without ascenders or descenders turns a
    // few pixels off; a second row would be an em and more away).
    let first_turn = labels[0].1.expect("turned").1.1;
    for (i, (_, rotation)) in labels.iter().enumerate() {
        let depth = rotation.expect("turned").1.1;
        assert!(
            (depth - first_turn).abs() < 6.0,
            "label {i} turns at depth {depth}, label 0 at {first_turn}: staggered"
        );
    }
    for (i, (rect, rotation)) in labels.iter().enumerate() {
        let (angle, (cx, cy)) = rotation.expect("turned");
        assert_eq!(angle, -45.0);
        let centre = da.x + da.width * (i as f32 + 0.5) / NAMES.len() as f32;
        assert!(
            (cx - centre).abs() < 0.5,
            "label {i}: turns at {cx}, tick {centre}"
        );
        assert!(cy > da.y + da.height, "label {i} turns below the axis");
        assert!(
            rect.y >= da.y + da.height,
            "label {i} reaches over the axis"
        );
        // Turned up toward its tick, it ends there: its block lies left of
        // the turn point and below it.
        assert!(
            rect.x + rect.width <= cx + rect.height,
            "label {i} runs left"
        );
        assert!(rect.height > 40.0, "label {i} is not turned: {rect:?}");
    }
    for at in [1.0f32, 2.0] {
        let shown = config.scaled(at);
        let m = measure(&shown);
        let chart = RectF::from_rect(&shown.chart_area.0);
        let bottom = AxisLabelElement { side: Side::Bottom }
            .bounds(&shown, &m)
            .unwrap();
        let left = AxisLabelElement { side: Side::Left }
            .bounds(&shown, &m)
            .unwrap();
        let x_title = AxisTitleElement { side: Side::Bottom }
            .bounds(&shown, &m)
            .unwrap();
        let y_title = AxisTitleElement { side: Side::Left }
            .bounds(&shown, &m)
            .unwrap();
        for (name, b) in [
            ("x labels", bottom),
            ("y labels", left),
            ("x title", x_title),
            ("y title", y_title),
        ] {
            assert!(
                inside(b, chart, 0.5),
                "at {at}x: {name} {b:?} past {chart:?}"
            );
        }
        assert!(apart(bottom, x_title), "at {at}x: x title on its labels");
        assert!(apart(left, y_title), "at {at}x: y title on its labels");
        // The level y title is wider than tall.
        assert!(
            y_title.width > 2.0 * y_title.height,
            "at {at}x: {y_title:?}"
        );

        let image = export(&mut r, &config, at);
        harness::save(&format!("text_rotation-{at}x"), &image);
        // Below the ticks, above the title.
        let sda = RectF::from_rect(&shown.data_area().unwrap().0);
        let below_ticks = sda.y + sda.height + shown.bottom_x.major_tick_length + 1.0 * at;
        let band = RectF {
            x: chart.x,
            y: below_ticks,
            width: chart.width,
            height: x_title.y - below_ticks - 1.0 * at,
        };
        let drawn = ink(&image, band).expect("the labels' ink");
        assert!(
            inside(drawn, bottom, 1.5 * at),
            "at {at}x: ink {drawn:?} outside the labels' region {bottom:?}"
        );
        assert!(drawn.height > 0.6 * bottom.height, "at {at}x: {drawn:?}");
        let title_ink = ink(&image, x_title.expanded(1.0)).expect("the title's ink");
        assert!(
            inside(title_ink, x_title, 1.5 * at),
            "at {at}x: {title_ink:?}"
        );
        let map = HitMap::for_active_layer(&shown);
        for (rect, id) in [(bottom, "tick_labels_bottom"), (y_title, "axis_title_left")] {
            let (x, y) = rect.center();
            let hit = map
                .hit_test(&shown, &m, x, y)
                .and_then(|h| map.get(h))
                .map(|e| e.element_id());
            assert_eq!(hit.as_deref(), Some(id), "at {at}x");
        }
    }
}

/// A drag moves the turned labels and the turned title by exactly the
/// pointer's travel, on both sides.
#[test]
fn turned_labels_and_titles_drag_with_the_pointer() {
    let config = turned_chart();
    let m = measure(&config);
    for side in [Side::Bottom, Side::Left] {
        let elements: [&dyn Draggable; 2] = [
            &AxisLabelElement { side: side.clone() },
            &AxisTitleElement { side: side.clone() },
        ];
        for element in elements {
            let before = element.bounds(&config, &m).unwrap();
            let mut moved = config.clone();
            assert_eq!(
                element.drag_by(&mut moved, &m, 6.0, -4.0),
                NudgeResult::Moved
            );
            let after = element.bounds(&moved, &m).unwrap();
            assert!(
                (after.x - before.x - 6.0).abs() < 1e-3 && (after.y - before.y + 4.0).abs() < 1e-3,
                "{side:?}: {before:?} -> {after:?}"
            );
        }
    }
}

/// A y label turned up keeps its end at the tick, and its turned block's
/// right edge stays where a level label's was.
#[test]
fn turned_y_labels_end_at_their_ticks() {
    let mut level = turned_chart();
    level.left_y.label_style.angle_degrees = None;
    let turned = turned_chart();
    let flat = texts(&level, &AxisLabelElement { side: Side::Left });
    let up = texts(&turned, &AxisLabelElement { side: Side::Left });
    assert_eq!(flat.len(), up.len());
    for ((a, _), (b, rotation)) in flat.iter().zip(&up) {
        let (angle, (cx, cy)) = rotation.expect("turned");
        assert_eq!(angle, 30.0);
        assert!((a.center().1 - cy).abs() < 1.0, "{a:?} {cy}");
        assert!(cx <= a.x + a.width + 1e-3);
        assert!(
            (b.x + b.width - (a.x + a.width)).abs() < 0.75,
            "{a:?} {b:?}"
        );
    }
}

/// A text note turned -30 degrees about its top-left anchor fills its
/// turned box at 1x and 2x and not the level box's far corner; a press on
/// the turned box hits the note and a drag moves its anchor.
#[test]
fn a_turned_text_note_turns_its_box_about_the_anchor() {
    let mut r = renderer();
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    let mut boxed = BoxStyle::default();
    boxed.fill = Color::new(1.0, 0.0, 0.0, 1.0);
    boxed.border_width = 0.0;
    boxed.padding = 6.0;
    config.annotations.items = vec![Annotation::new(AnnotationKind::Text {
        anchor: Anchor::Ratio { x: 0.3, y: 0.6 },
        text: text("turned note text", 22.0),
        box_style: Some(boxed),
        align: NoteAlign::TopLeft,
        angle_degrees: Some(-30.0),
    })];
    config.set_active_layer(LayerRef::Annotations);
    config.validate_chart().expect("valid");
    let red = |p: &[u8]| p[3] > 200 && p[0] > 200 && p[1] < 80 && p[2] < 80;
    let da = RectF::from_rect(&config.data_area().unwrap().0);
    let anchor = (da.x + 0.3 * da.width, da.y + 0.6 * da.height);
    let chart = Chart::new(config.clone());
    let view = r
        .create_chart_view(&chart, config.chart_area.0, renderer::ViewOptions::new())
        .unwrap();
    let map = view.annotation_map();
    let id = map.find(0).expect("the note");
    let bounds = map.bounds(id).unwrap();
    for at in [1.0f32, 2.0] {
        let image = export(&mut r, &config, at);
        harness::save(&format!("text_rotation-note-{at}x"), &image);
        let px = |x: f32, y: f32| harness::pixel(&image, (x * at) as u32, (y * at) as u32).to_vec();
        let (sin, cos) = (-30.0f32).to_radians().sin_cos();
        // Along the turned top edge, inside the padding above the glyphs.
        let along = |s: f32, t: f32| (anchor.0 + cos * s - sin * t, anchor.1 + sin * s + cos * t);
        let (x, y) = along(40.0, 3.0);
        assert!(red(&px(x, y)), "at {at}x: the turned box at ({x}, {y})");
        let (x, y) = along(120.0, 3.0);
        assert!(red(&px(x, y)), "at {at}x: further along the turned box");
        // Where the level box would reach, below the turned one: empty.
        let (x, y) = (anchor.0 + 150.0, anchor.1 + 20.0);
        assert!(!red(&px(x, y)), "at {at}x: the level box's corner");
    }
    // The turned block reaches above its anchor.
    assert!(bounds.y < anchor.1 - 30.0, "{bounds:?}");
    let (sin, cos) = (-30.0f32).to_radians().sin_cos();
    let (x, y) = (
        anchor.0 + cos * 60.0 - sin * 12.0,
        anchor.1 + sin * 60.0 + cos * 12.0,
    );
    assert_eq!(map.hit_test([x, y]), Some(id), "a press on the turned box");
    let mut moved = config.annotations.clone();
    assert_eq!(
        map.drag_by(&mut moved, id, 10.0, 5.0),
        Some(NudgeResult::Moved)
    );
    let AnnotationKind::Text {
        anchor: Anchor::Ratio { x, y },
        angle_degrees,
        ..
    } = moved.items[0].kind
    else {
        panic!("a text note");
    };
    assert!((x - (0.3 + 10.0 / da.width)).abs() < 1e-4);
    assert!((y - (0.6 + 5.0 / da.height)).abs() < 1e-4);
    assert_eq!(angle_degrees, Some(-30.0));
}

/// The SVG export writes each turned label and title with a rotate
/// transform at the angle asked for.
#[test]
fn the_svg_export_writes_the_turns() {
    let mut r = renderer();
    let config = turned_chart();
    let svg = r
        .export_svg(
            renderer::ExportSource::chart(&Chart::new(config), &[]),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    assert_eq!(svg.matches("rotate(-45").count(), NAMES.len(), "x labels");
    assert!(svg.contains("rotate(30"), "y labels");
    assert!(svg.contains("rotate(10"), "x title");
}

/// Angles past a quarter turn, or not finite, are refused on every field
/// that takes one; a polar chart refuses label and title angles, and the
/// colourbar refuses a title angle; the JSON omits an unset angle and
/// reads a set one back.
#[test]
fn angles_are_checked_and_round_trip() {
    let base = turned_chart();
    let refused = |edit: fn(&mut Config), rule: RuleKind| {
        let mut config = base.clone();
        edit(&mut config);
        let error = config.validate_chart().expect_err("refused");
        assert_eq!(error.kind, rule);
    };
    refused(
        |c| c.bottom_x.label_style.angle_degrees = Some(91.0),
        RuleKind::TextAngle,
    );
    refused(
        |c| c.left_y.title_option.angle_degrees = Some(f32::NAN),
        RuleKind::TextAngle,
    );
    refused(
        |c| {
            c.annotations.items = vec![Annotation::new(AnnotationKind::Text {
                anchor: Anchor::Ratio { x: 0.5, y: 0.5 },
                text: text("x", 12.0),
                box_style: None,
                align: NoteAlign::TopLeft,
                angle_degrees: Some(-120.0),
            })]
        },
        RuleKind::TextAngle,
    );
    refused(
        |c| {
            c.bottom_x.categories = None;
            c.set_coordinates(renderer::coordinates::Coordinates::Polar(Default::default()));
        },
        RuleKind::TextAngleChart,
    );
    refused(
        |c| {
            let mut bar = renderer::ColorBarOptions::default();
            bar.axis.title_option.angle_degrees = Some(0.0);
            c.colorbar = Some(bar);
        },
        RuleKind::TextAngleChart,
    );
    let mut level = base.clone();
    level.bottom_x.label_style.angle_degrees = None;
    level.bottom_x.title_option.angle_degrees = None;
    let json = serde_json::to_string(&level.bottom_x).unwrap();
    assert!(!json.contains("angle_degrees"), "{json}");
    let json = serde_json::to_string(&base).unwrap();
    let back: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back.bottom_x.label_style.angle_degrees, Some(-45.0));
    assert_eq!(back.left_y.title_option.angle_degrees, Some(0.0));
    assert_eq!(back, base);
}

/// A y label turned a quarter turn runs along its axis and stands centred
/// on its tick (#893), on the left and the right, at both quarter turns;
/// its far edge stays where a level label's was, so the band is as wide as
/// the label's height.
#[test]
fn quarter_turned_y_labels_centre_on_their_ticks() {
    for side in [Side::Left, Side::Right] {
        for angle in [-90.0f32, 90.0] {
            let mut level = turned_chart();
            level.left_y.label_style.angle_degrees = None;
            level.right_y = level.left_y.clone();
            level.right_y.title_option.text = text("", 20.0);
            let mut turned = level.clone();
            turned.left_y.label_style.angle_degrees = Some(angle);
            turned.right_y.label_style.angle_degrees = Some(angle);
            let flat = texts(&level, &AxisLabelElement { side: side.clone() });
            let up = texts(&turned, &AxisLabelElement { side: side.clone() });
            assert!(!flat.is_empty());
            assert_eq!(flat.len(), up.len(), "{side:?} {angle}: same labels kept");
            for ((a, _), (b, rotation)) in flat.iter().zip(&up) {
                let (degrees, _) = rotation.expect("turned");
                assert_eq!(degrees, angle);
                let tick = a.center().1;
                assert!(
                    (b.center().1 - tick).abs() < 0.5,
                    "{side:?} {angle}: {b:?} not centred on the tick at {tick}"
                );
                // Upright: as tall as the label is long.
                assert!(
                    (b.height - a.width).abs() < 0.5,
                    "{side:?} {angle}: {a:?} {b:?}"
                );
                let (near, far) = match side {
                    Side::Left => (b.x + b.width, a.x + a.width),
                    _ => (b.x, a.x),
                };
                assert!((near - far).abs() < 0.5, "{side:?} {angle}: {a:?} {b:?}");
            }
        }
    }
}

/// Turned labels on the other sides keep one row too (#892): an x axis on
/// top and both turn directions under the bottom axis.
#[test]
fn turned_category_labels_keep_one_row_on_every_x_side() {
    for side in [Side::Bottom, Side::Top] {
        for angle in [-45.0f32, 45.0, -90.0, 60.0] {
            let mut config = turned_chart();
            config.bottom_x.label_style.angle_degrees = Some(angle);
            if side == Side::Top {
                config.top_x = config.bottom_x.clone();
                config.top_x.title_option.text = text("", 20.0);
            }
            let labels = texts(&config, &AxisLabelElement { side: side.clone() });
            assert_eq!(labels.len(), NAMES.len(), "{side:?} {angle}");
            let depth = |k: usize| labels[k].1.expect("turned").1.1;
            for k in 1..labels.len() {
                assert!(
                    (depth(k) - depth(0)).abs() < 6.0,
                    "{side:?} {angle}: label {k} at {} against {}",
                    depth(k),
                    depth(0)
                );
            }
        }
    }
}

/// Turned labels that do crowd each other still stagger (#892), and a
/// second row steps past the turned block's depth, so the rows' turned
/// boxes do not overlap across the axis.
#[test]
fn crowded_turned_category_labels_step_by_their_turned_depth() {
    let mut config = turned_chart();
    let names: Vec<String> = (0..24)
        .map(|i| format!("{} {i}", NAMES[i % NAMES.len()]))
        .collect();
    config.bottom_x.categories = Some(
        names
            .iter()
            .enumerate()
            .map(|(i, name)| Category::new(format!("c{i}"), name.clone()))
            .collect(),
    );
    config.bottom_x.label_style.angle_degrees = Some(-15.0);
    let labels = texts(&config, &AxisLabelElement { side: Side::Bottom });
    assert_eq!(labels.len(), names.len());
    let depth = |k: usize| labels[k].1.expect("turned").1.1;
    let near = depth(0);
    let second = (1..labels.len())
        .find(|&k| (depth(k) - near).abs() > 6.0)
        .expect("crowded turned labels stagger");
    let tallest = labels[..second]
        .iter()
        .map(|(rect, _)| rect.height)
        .fold(0.0f32, f32::max);
    assert!(
        depth(second) - near >= tallest,
        "row step {} under the turned depth {tallest}",
        depth(second) - near
    );
}

/// A turned text note whose level box would leave the panel but whose
/// turned box lies on it is drawn (#896): upright text beside the plot,
/// anchored at its first letter or at its last.
#[test]
fn a_turned_note_beside_the_plot_is_drawn_whatever_its_anchor() {
    for (y, align) in [(0.15, NoteAlign::TopLeft), (0.85, NoteAlign::TopRight)] {
        let mut chart = Chart::sized(400, 300).with_x_title("X").with_y_title("Y");
        chart.fit_layout();
        let mut config = chart.config().clone();
        config.annotations.items = vec![Annotation::new(AnnotationKind::Text {
            anchor: Anchor::Ratio { x: 1.05, y },
            text: text("Name beside the plot", 14.0),
            box_style: None,
            align,
            angle_degrees: Some(90.0),
        })];
        config.validate_chart().expect("valid");
        let mut r = renderer();
        let chart = Chart::new(config.clone());
        let view = r
            .create_chart_view(&chart, config.chart_area.0, renderer::ViewOptions::new())
            .unwrap();
        let map = view.annotation_map();
        let id = map
            .find(0)
            .unwrap_or_else(|| panic!("{align:?}: the note is drawn"));
        let bounds = map.bounds(id).unwrap();
        // Upright: taller than wide, inside the chart.
        assert!(bounds.height > bounds.width, "{align:?}: {bounds:?}");
        assert!(
            bounds.x + bounds.width <= 400.5
                && bounds.y >= -0.5
                && bounds.y + bounds.height <= 300.5
        );
        let image = export(&mut r, &config, 1.0);
        assert!(
            ink(&image, bounds).is_some(),
            "{align:?}: ink in {bounds:?}"
        );
    }
}

/// Staggered category labels start again after an empty category (#898):
/// the same names of two groups stand on the same rows, level or turned.
#[test]
fn staggered_groups_put_the_same_names_on_the_same_rows() {
    let names = [
        "Vehicle",
        "Low dose",
        "High dose",
        "",
        "",
        "Vehicle",
        "Low dose",
        "High dose",
    ];
    for angle in [None, Some(-10.0f32)] {
        let mut chart = Chart::sized(520, 320)
            .with_x_title("Treatment")
            .with_y_title("Response");
        chart.with_decoration_change(|c| {
            c.bottom_x.categories = Some(
                names
                    .iter()
                    .enumerate()
                    .map(|(i, name)| Category::new(i.to_string(), name.to_string()))
                    .collect(),
            );
            c.bottom_x.label_style.angle_degrees = angle;
        });
        chart.fit_layout();
        let labels = texts(chart.config(), &AxisLabelElement { side: Side::Bottom });
        assert_eq!(labels.len(), 6, "{angle:?}: the named labels");
        let depth = |k: usize| match labels[k].1 {
            Some((_, at)) => at.1,
            None => labels[k].0.y,
        };
        assert!(
            (0..3).any(|k| (depth(k) - depth(0)).abs() > 6.0),
            "{angle:?}: the labels stagger"
        );
        for k in 0..3 {
            assert!(
                (depth(k) - depth(k + 3)).abs() < 6.0,
                "{angle:?}: {:?} at {} and {}",
                names[k],
                depth(k),
                depth(k + 3)
            );
        }
    }
}

/// Long names with every second one empty (#937), as a host writes only
/// every nth name: each run between blanks holds one name, so starting the
/// rows again at every blank (#898) puts them all on the first row. They
/// are dealt over the named labels instead, and no two boxes overlap.
#[test]
fn every_second_name_empty_still_staggers_apart() {
    let mut chart = Chart::sized(480, 320)
        .with_x_title("Treatment")
        .with_y_title("Response");
    chart.with_decoration_change(|c| {
        c.bottom_x.categories = Some(
            (0..12)
                .map(|i| {
                    let name = if i % 2 == 0 {
                        format!("A rather long treatment name {}", i + 1)
                    } else {
                        String::new()
                    };
                    Category::new(i.to_string(), name)
                })
                .collect(),
        );
    });
    chart.fit_layout();
    let labels = texts(chart.config(), &AxisLabelElement { side: Side::Bottom });
    assert_eq!(labels.len(), 6, "the named labels");
    let rows = labels
        .iter()
        .map(|(rect, _)| rect.y)
        .fold(Vec::<f32>::new(), |mut seen, y| {
            if !seen.iter().any(|s| (s - y).abs() < 6.0) {
                seen.push(y);
            }
            seen
        });
    assert!(rows.len() > 1, "staggered over rows: {rows:?}");
    for i in 0..labels.len() {
        for j in i + 1..labels.len() {
            let (a, b) = (labels[i].0, labels[j].0);
            let apart = a.x + a.width <= b.x
                || b.x + b.width <= a.x
                || a.y + a.height <= b.y
                || b.y + b.height <= a.y;
            assert!(apart, "labels {i} and {j} overlap: {a:?} {b:?}");
        }
    }
}

//! The fill patterns of shape annotations (`ShapeStyle::pattern`, #830)
//! through the public renderer API: the lines and dots stay inside the
//! shape, a concave notch included, at 1x and 2x; a pattern without a
//! colour takes the bars' automatic contrast of the fill; a dragged shape
//! keeps its pattern inside; the vector export writes the pattern as
//! filled polygons; the style round-trips through JSON; and an invalid
//! pattern is refused.
//!
//! The shapes are white with red patterns over a white chart, so a colour
//! predicate attributes a pixel to a pattern; the expected places come from
//! the chart's data area and ratio anchors.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{RED, is_red_rgba as is_red, save};
use renderer::layout::{ChartArea, Rect, RectF};
use renderer::{
    Anchor, Annotation, AnnotationKind, AnnotationLineStyle, Chart, Color, FillPattern,
    FillPatternKind, LayerRef, RasterImage, Renderer, RendererDevice, RuleKind, ShapeStyle,
    layout::NudgeResult,
};
use test_gpu::shared_device;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;
const SPACING: f32 = 8.0;
const LINE: f32 = 2.0;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init")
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

fn red_pattern(kind: FillPatternKind) -> FillPattern {
    FillPattern::new(kind)
        .with_spacing(SPACING)
        .with_line_width(LINE)
        .with_color(Some(RED))
}

/// A white shape without a border, with `pattern`.
fn style(fill: Option<Color>, pattern: FillPattern) -> ShapeStyle {
    ShapeStyle::new()
        .with_fill(fill)
        .with_border(AnnotationLineStyle::new().with_width(0.0))
        .with_below(false)
        .with_pattern(Some(pattern))
}

fn ratio(x: f32, y: f32) -> Anchor {
    Anchor::Ratio { x, y }
}

fn rect(from: (f32, f32), to: (f32, f32), style: ShapeStyle) -> Annotation {
    Annotation::new(AnnotationKind::Rect {
        from: ratio(from.0, from.1),
        to: ratio(to.0, to.1),
        style,
    })
}

/// A concave L: the top arm 0.55..0.9 × 0.5..0.6, the left arm 0.55..0.65
/// × 0.5..0.9, the notch 0.65..0.9 × 0.6..0.9 empty.
fn l_shape(style: ShapeStyle) -> Annotation {
    Annotation::new(AnnotationKind::Polygon {
        vertices: vec![
            ratio(0.55, 0.5),
            ratio(0.9, 0.5),
            ratio(0.9, 0.6),
            ratio(0.65, 0.6),
            ratio(0.65, 0.9),
            ratio(0.55, 0.9),
        ],
        style,
    })
}

/// A rectangle with vertical lines, an ellipse with dots and an L with
/// crossing diagonals, all in red over white.
fn shapes() -> Vec<Annotation> {
    let white = Some(Color::WHITE);
    vec![
        rect(
            (0.1, 0.1),
            (0.4, 0.4),
            style(white, red_pattern(FillPatternKind::Vertical)),
        ),
        Annotation::new(AnnotationKind::Ellipse {
            from: ratio(0.55, 0.1),
            to: ratio(0.9, 0.4),
            style: style(
                white,
                red_pattern(FillPatternKind::Dots).with_line_width(4.0),
            ),
        }),
        l_shape(style(white, red_pattern(FillPatternKind::DiagonalCross))),
    ]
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

fn pixel(img: &RasterImage, x: f32, y: f32) -> [u8; 4] {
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

/// The red pixels of ratio box `(x0, y0)..(x1, y1)` of the plot, the box
/// grown by `grow` export pixels on every side (negative shrinks it).
fn red_in(img: &RasterImage, p: RectF, (x0, y0): (f32, f32), (x1, y1): (f32, f32)) -> usize {
    let (ax, bx) = (p.x + x0 * p.width, p.x + x1 * p.width);
    let (ay, by) = (p.y + y0 * p.height, p.y + y1 * p.height);
    let mut n = 0;
    for y in (ay.max(0.0) as u32)..(by.min(img.height as f32) as u32) {
        for x in (ax.max(0.0) as u32)..(bx.min(img.width as f32) as u32) {
            n += usize::from(is_red(pixel(img, x as f32 + 0.5, y as f32 + 0.5)));
        }
    }
    n
}

/// The red runs along the row at ratio `y` between ratios `x0` and `x1`.
fn runs(img: &RasterImage, p: RectF, y: f32, x0: f32, x1: f32) -> usize {
    let yy = p.y + y * p.height;
    let (a, b) = (
        (p.x + x0 * p.width) as u32,
        (p.x + x1 * p.width).ceil() as u32,
    );
    let mut n = 0;
    let mut inside = false;
    for x in a..b {
        let red = is_red(pixel(img, x as f32 + 0.5, yy));
        n += usize::from(red && !inside);
        inside = red;
    }
    n
}

/// The ratio box of `(x0, y0)..(x1, y1)` grown by `d` export pixels.
fn grown(p: RectF, d: f32, (x0, y0): (f32, f32), (x1, y1): (f32, f32)) -> [(f32, f32); 2] {
    let (dx, dy) = (d / p.width, d / p.height);
    [(x0 - dx, y0 - dy), (x1 + dx, y1 + dy)]
}

/// Each pattern draws inside its shape and nothing outside: the vertical
/// lines repeat at the spacing across the rectangle, the dots fill the
/// ellipse but not its box corners, the diagonals cover both arms of the L
/// and leave its notch empty, at 1x and 2x.
#[test]
fn patterns_draw_inside_their_shapes_at_1x_and_2x() {
    let mut r = renderer();
    let chart = chart(shapes());
    for s in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, s);
        save(&format!("shape-patterns-{s}x"), &img);
        let p = plot(&chart, s);
        // Vertical lines: one per spacing across the rectangle's width.
        let lines = runs(&img, p, 0.25, 0.1, 0.4);
        let expected = 0.3 * p.width / (SPACING * s);
        assert!(
            (lines as f32 - expected).abs() <= 1.5,
            "{s}x: {lines} lines across, {expected} expected"
        );
        // Nothing red outside every shape's box, two pixels of edge aside.
        let total = red_in(&img, p, (0.0, 0.0), (1.0, 1.0));
        let inside = [
            grown(p, 2.0, (0.1, 0.1), (0.4, 0.4)),
            grown(p, 2.0, (0.55, 0.1), (0.9, 0.4)),
            grown(p, 2.0, (0.55, 0.5), (0.9, 0.9)),
        ]
        .iter()
        .map(|[a, b]| red_in(&img, p, *a, *b))
        .sum::<usize>();
        assert_eq!(total, inside, "{s}x: red outside the shapes");
        assert!(total > 0, "{s}x: no pattern drawn");
        // Dots inside the ellipse, none in its box's corners.
        assert!(red_in(&img, p, (0.65, 0.2), (0.8, 0.3)) > 0, "{s}x: dots");
        let corner = grown(p, -2.0, (0.55, 0.1), (0.58, 0.13));
        assert_eq!(red_in(&img, p, corner[0], corner[1]), 0, "{s}x: corner");
        // The L: both arms crossed, the notch empty.
        assert!(red_in(&img, p, (0.7, 0.51), (0.88, 0.59)) > 0, "{s}x: top");
        assert!(red_in(&img, p, (0.56, 0.7), (0.64, 0.88)) > 0, "{s}x: left");
        let notch = grown(p, -2.0, (0.65, 0.6), (0.9, 0.9));
        assert_eq!(red_in(&img, p, notch[0], notch[1]), 0, "{s}x: notch");
    }
}

/// A pattern without a colour draws in the fill darkened by 45 %, the
/// contrast a bar's pattern takes.
#[test]
fn a_pattern_without_a_colour_takes_the_fill_contrast() {
    let mut r = renderer();
    let blue = Color::from_rgb8(60, 120, 220);
    let chart = chart(vec![rect(
        (0.1, 0.1),
        (0.9, 0.9),
        style(
            Some(blue),
            FillPattern::new(FillPatternKind::Horizontal)
                .with_spacing(16.0)
                .with_line_width(6.0),
        ),
    )]);
    let img = export(&mut r, &chart, 1.0);
    save("shape-pattern-auto", &img);
    let p = plot(&chart, 1.0);
    let ink = FillPattern::auto_ink(blue);
    let want = [ink.r, ink.g, ink.b].map(|c| (c * 255.0).round() as i32);
    let fill = [60, 120, 220];
    let (mut found_ink, mut found_fill) = (false, false);
    let x = p.x + 0.5 * p.width;
    for y in (p.y + 0.15 * p.height) as u32..(p.y + 0.85 * p.height) as u32 {
        let q = pixel(&img, x, y as f32 + 0.5);
        let near = |c: [i32; 3]| (0..3).all(|i| (q[i] as i32 - c[i]).abs() <= 3);
        found_ink |= near(want);
        found_fill |= near(fill);
    }
    assert!(found_ink && found_fill, "the ink {want:?} over the fill");
}

/// A shape dragged across the chart keeps its pattern inside it: the old
/// place is clear and the new one patterned.
#[test]
fn a_dragged_shape_keeps_its_pattern_inside() {
    let mut r = renderer();
    let item = rect(
        (0.1, 0.1),
        (0.4, 0.4),
        style(Some(Color::WHITE), red_pattern(FillPatternKind::Diagonal)),
    );
    let chart = chart(vec![item]);
    let view = r
        .create_chart_view(
            &chart,
            chart.config().chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    let map = view.annotation_map();
    let id = map.find(0).unwrap();
    let p = plot(&chart, 1.0);
    let mut layer = chart.config().annotations.clone();
    assert_eq!(
        map.drag_by(&mut layer, id, 0.4 * p.width, 0.4 * p.height),
        Some(NudgeResult::Moved)
    );
    let mut moved = chart.config().clone();
    moved.annotations = layer;
    let chart = Chart::new(moved);
    let img = export(&mut r, &chart, 1.0);
    save("shape-pattern-dragged", &img);
    let old = grown(p, -2.0, (0.1, 0.1), (0.4, 0.4));
    assert_eq!(red_in(&img, p, old[0], old[1]), 0, "the old place");
    assert!(
        red_in(&img, p, (0.55, 0.55), (0.75, 0.75)) > 0,
        "the new one"
    );
    let new = grown(p, 2.0, (0.5, 0.5), (0.8, 0.8));
    assert_eq!(
        red_in(&img, p, (0.0, 0.0), (1.0, 1.0)),
        red_in(&img, p, new[0], new[1]),
        "nothing outside the moved shape"
    );
}

/// The vector export writes each band and dot as a red filled polygon.
#[test]
fn the_vector_export_writes_the_patterns() {
    let mut r = renderer();
    let svg = r
        .export_svg(
            renderer::ExportSource::chart(&chart(shapes()), &[]),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    let red = svg.matches("<path fill=\"#ff0000\"").count()
        + svg
            .lines()
            .filter(|l| l.contains("fill=\"#ff0000\""))
            .map(|l| l.matches('M').count())
            .sum::<usize>();
    assert!(red > 30, "red pattern polygons: {red}");
}

/// The pattern round-trips through the config and is omitted when unset;
/// an invalid one is refused.
#[test]
fn patterns_round_trip_and_invalid_ones_are_refused() {
    let chart = chart(shapes());
    let json = serde_json::to_string(chart.config()).unwrap();
    assert!(json.contains("\"DiagonalCross\"") && json.contains("\"pattern\""));
    let back: renderer::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back.annotations, chart.config().annotations);
    let plain = serde_json::to_string(&ShapeStyle::new()).unwrap();
    assert!(!plain.contains("pattern"), "{plain}");
    let bad = rect(
        (0.1, 0.1),
        (0.4, 0.4),
        style(None, red_pattern(FillPatternKind::Cross).with_spacing(1.0)),
    );
    let err = bad.validate().unwrap_err();
    assert!(format!("{err:?}").contains("AnnotationPattern"), "{err:?}");
    assert!(chart.config().annotations.validate().is_ok());
    let _ = RuleKind::AnnotationPattern;
}

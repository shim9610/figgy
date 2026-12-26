//! The ends of arrow annotations (`ArrowStyle::head` and `tail`, #830)
//! through the public renderer API: each kind draws past the shaft at its
//! end and `None` draws nothing there, at 1x and 2x; a tail draws at
//! `from`; the hit bounds hold a round end's disc; the vector export writes
//! the ends; and the style round-trips through JSON, omitting the defaults.
//!
//! The arrows are pure red over white, so a colour predicate attributes a
//! pixel to them; the expected places come from the chart's data area.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{RED, save};
use renderer::layout::{ChartArea, Rect, RectF};
use renderer::{
    Anchor, Annotation, AnnotationKind, AnnotationLineStyle, ArrowHead, ArrowStyle, Chart,
    RasterImage, Renderer, RendererDevice,
};
use test_gpu::shared_device;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 420;
/// The ends' depth and width, and the shaft's width, logical pixels.
const LENGTH: f32 = 14.0;
const SPREAD: f32 = 12.0;
const SHAFT: f32 = 2.0;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init")
}

/// The ratio height of row `k` of six.
fn row(k: usize) -> f32 {
    0.08 + 0.168 * k as f32
}

/// A red arrow along row `k` from 0.2 to 0.8 of the plot's width.
fn arrow(k: usize, head: ArrowHead, tail: ArrowHead) -> Annotation {
    Annotation::new(AnnotationKind::Arrow {
        from: Anchor::Ratio { x: 0.2, y: row(k) },
        to: Anchor::Ratio { x: 0.8, y: row(k) },
        style: ArrowStyle::new()
            .with_line(AnnotationLineStyle::new().with_color(RED).with_width(SHAFT))
            .with_head_length(LENGTH)
            .with_head_width(SPREAD)
            .with_head(head)
            .with_tail(tail),
        text: None,
    })
}

/// One arrow per head kind, row `k` with `ArrowHead::ALL[k]` at both ends.
fn chart() -> Chart {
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
    config.annotations.visible = true;
    config.annotations.items = ArrowHead::ALL
        .iter()
        .enumerate()
        .map(|(k, &head)| arrow(k, head, head))
        .collect();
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

/// The red pixels in `[x0, x1) × [y0, y1)`.
fn red_in(img: &RasterImage, x0: f32, x1: f32, y0: f32, y1: f32) -> usize {
    let mut n = 0;
    for y in (y0.max(0.0) as u32)..(y1.min(img.height as f32) as u32) {
        for x in (x0.max(0.0) as u32)..(x1.min(img.width as f32) as u32) {
            let i = ((y * img.width + x) * 4) as usize;
            let p = &img.rgba[i..i + 4];
            n += usize::from(p[0] > 150 && p[1] < 110 && p[2] < 110);
        }
    }
    n
}

/// The red pixels past the shaft's width beside the end at `x` of row `y`,
/// within the end's depth inward (`inward` is +1 for a head at the right
/// end, -1 for a tail at the left end) and half its width outward.
fn beside_end(img: &RasterImage, x: f32, y: f32, inward: f32, s: f32) -> usize {
    let (a, b) = (x - inward * LENGTH * s, x + inward * 0.5 * SPREAD * s);
    let (x0, x1) = (a.min(b), a.max(b));
    let clear = (SHAFT * 0.5 + 1.5) * s;
    let reach = 0.5 * SPREAD * s + 1.0;
    red_in(img, x0, x1, y - reach, y - clear) + red_in(img, x0, x1, y + clear, y + reach)
}

/// Every kind but `None` draws past the shaft at both ends, at 1x and 2x;
/// `None` draws the shaft alone; a round end reaches past its end point and
/// a flat one stands across it.
#[test]
fn every_end_kind_draws_at_both_ends() {
    let mut r = renderer();
    let chart = chart();
    for s in [1.0, 2.0] {
        let img = export(&mut r, &chart, s);
        save(&format!("arrow-ends-{s}x"), &img);
        let p = plot(&chart, s);
        let (left, right) = (p.x + 0.2 * p.width, p.x + 0.8 * p.width);
        for (k, head) in ArrowHead::ALL.iter().enumerate() {
            let y = p.y + row(k) * p.height;
            let at_head = beside_end(&img, right, y, 1.0, s);
            let at_tail = beside_end(&img, left, y, -1.0, s);
            if *head == ArrowHead::None {
                assert_eq!((at_head, at_tail), (0, 0), "{head:?} at {s}x");
                assert!(red_in(&img, right - 3.0 * s, right, y - 1.0, y + 1.0) > 0);
            } else {
                assert!(
                    at_head > 0 && at_tail > 0,
                    "{head:?} at {s}x: {at_head} {at_tail}"
                );
            }
            // Only a round end reaches past its end point.
            let past = red_in(
                &img,
                right + 2.0 * s,
                right + 8.0 * s,
                y - 2.0 * s,
                y + 2.0 * s,
            );
            assert_eq!(past > 0, *head == ArrowHead::Round, "{head:?} at {s}x");
        }
    }
}

/// The hit bounds hold every part: a round head's disc past the end, a flat
/// tail's bar across the start.
#[test]
fn the_hit_bounds_hold_the_ends() {
    let r = renderer();
    let chart = chart();
    let view = r
        .create_chart_view(
            &chart,
            chart.config().chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    let map = view.annotation_map();
    let p = plot(&chart, 1.0);
    let right = p.x + 0.8 * p.width;
    let round = map.bounds(map.find(3).unwrap()).unwrap();
    assert!(
        round.x + round.width >= right + 0.5 * SPREAD - 1.0,
        "{round:?}"
    );
    let flat = map.bounds(map.find(4).unwrap()).unwrap();
    assert!(flat.height >= SPREAD - 1.0, "{flat:?}");
    let none = map.bounds(map.find(5).unwrap()).unwrap();
    assert!(none.height < SPREAD - 2.0, "{none:?}");
}

/// The vector export draws each end: a filled path per filled, barbed and
/// round end, and a stroke per open wing and flat bar.
#[test]
fn the_vector_export_writes_the_ends() {
    let mut r = renderer();
    let svg = r
        .export_svg(
            renderer::ExportSource::chart(&chart(), &[]),
            renderer::ExportOptions::document(1.0),
        )
        .block_on()
        .unwrap();
    // Filled ends are red fill paths: two triangles, two barbs, two discs.
    let fills = svg.matches("<path fill=\"#ff0000\"").count();
    assert_eq!(fills, 6, "filled ends");
    // Strokes of one style share a path, one subpath each: six shafts,
    // four open strokes and two flat bars.
    let strokes: usize = svg
        .lines()
        .filter(|l| l.contains("stroke=\"#ff0000\""))
        .map(|l| l.matches('M').count())
        .sum();
    assert_eq!(strokes, 6 + 4 + 2, "shafts and stroked ends");
}

/// The ends round-trip through the config; the defaults (`Filled` head,
/// no tail) are omitted, and an arrow written before #830 reads with them.
#[test]
fn the_ends_round_trip_and_default() {
    let chart = chart();
    let json = serde_json::to_string(chart.config()).unwrap();
    assert!(json.contains("\"tail\":\"Barbed\"") && json.contains("\"head\":\"Round\""));
    let back: renderer::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back.annotations, chart.config().annotations);
    let plain = serde_json::to_string(&ArrowStyle::new()).unwrap();
    assert!(
        !plain.contains("head\"") && !plain.contains("tail"),
        "{plain}"
    );
    let old: ArrowStyle = serde_json::from_str(r#"{"head_length": 9.0}"#).unwrap();
    assert_eq!((old.head, old.tail), (ArrowHead::Filled, ArrowHead::None));
}

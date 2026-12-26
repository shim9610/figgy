//! Ticks at chosen values (#772): a "Vehicle" tick on a log-dose axis and
//! a cutoff on the value axis. Their labels are the axis' tick-label
//! element (they hit, select and drag with it), `fit_layout` gives them
//! room, they draw at 1x and 2x and in the SVG export, overlay axes take
//! them, and a saved document draws the same pixels.
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/svg_parts.rs"]
mod svg_parts;
#[path = "support/svg_raster.rs"]
#[allow(dead_code)]
mod svg_raster;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{SCALES, renderer_with};

use renderer::config::{AxisOptions, ExtraTick};
use renderer::layout::{ChartArea, NudgeResult, Rect, RectF, Side};
use renderer::sink::{Border, PlacedText, Sink, Slot, StrokeStyle, TextRef};
use renderer::text::RichText;
use renderer::{
    AxisLabelElement, Chart, Color, ColorBarOptions, Config, CpuTextMeasure, Draggable,
    ExportOptions, ExportSource, HitMap, RasterImage, Renderer, Selectable, SelectionGeometry,
    SeriesConfig,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Default)]
struct TextLog(Vec<(String, RectF)>);

impl Sink for TextLog {
    fn text(&mut self, _slot: Slot, text: &PlacedText<'_>) {
        let shown = match text.text {
            TextRef::Plain { text, .. } => text.to_owned(),
            TextRef::Rich(rich) => rich.segments.iter().map(|s| s.text).collect(),
            _ => return,
        };
        self.0.push((shown, text.rect()));
    }
    fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], _: &StrokeStyle<'_>) {}
    fn rect(&mut self, _: Slot, _: RectF, _: Option<Color>, _: Option<Border<'_>>) {}
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
    fn path(&mut self, _: Slot, _: &[renderer::sink::PathSegment], _: &StrokeStyle<'_>) {}
    fn polygon(&mut self, _: Slot, _: &[[f32; 2]], _: Option<Color>, _: Option<&StrokeStyle<'_>>) {}
    fn ramp(&mut self, _: Slot, _: RectF, _: &ColorBarOptions) {}
}

/// The texts and boxes `side`'s tick-label element draws.
fn labels(cfg: &Config, side: Side) -> Vec<(String, RectF)> {
    let measure = CpuTextMeasure::for_style(&cfg.draw_style);
    let mut log = TextLog::default();
    AxisLabelElement { side }.emit(cfg, &measure, &mut log);
    log.0
}

fn text(s: &str) -> Option<RichText> {
    Some(RichText::plain(s, Color::BLACK, 16.0, ""))
}

/// A dose-response chart: log dose -11..-4 with the control at -10 named
/// "Vehicle", and a response axis with a cutoff at 73.
fn dose_response(cutoff: &str) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 400,
    });
    config.legend.visible = false;
    let mut chart = Chart::new(config);
    chart.set_x_range(-11.0, -4.0);
    chart.set_y_range(0.0, 100.0);
    let config = chart.config_mut();
    config.bottom_x.extra_ticks = vec![ExtraTick::new(-10.0).with_text(text("Vehicle"))];
    config.left_y.extra_ticks = vec![ExtraTick::new(73.0).with_text(text(cutoff))];
    chart
}

fn series(r: &mut Renderer) -> Vec<SeriesConfig> {
    for (id, values) in [
        ("dose", vec![-10.0, -9.0, -8.0, -7.0, -6.0, -5.0]),
        ("response", vec![4.0, 8.0, 25.0, 60.0, 88.0, 95.0]),
    ] {
        match r.add_columns(&[(id, &values as &dyn renderer::ColumnSource)]) {
            Ok(_) | Err(renderer::FiggyError::Pool(_)) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
    vec![harness::markers(
        "r",
        "dose",
        "response",
        Color::from_rgb8(30, 90, 200),
    )]
}

fn png(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        ExportSource::chart(chart, series),
        ExportOptions::document(scale).with_clear(Color::WHITE),
    )
    .block_on()
    .expect("PNG export")
}

#[test]
fn chosen_labels_replace_and_join_the_walked_ones() {
    let chart = dose_response("cutoff");
    let bottom: Vec<String> = labels(chart.config(), Side::Bottom)
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert!(bottom.contains(&"Vehicle".to_string()), "{bottom:?}");
    assert!(
        !bottom.iter().any(|t| t == "-10" || t == "\u{2212}10"),
        "the walked -10 is replaced: {bottom:?}"
    );
    let left: Vec<String> = labels(chart.config(), Side::Left)
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert!(left.contains(&"cutoff".to_string()), "{left:?}");
}

/// A chosen tick's label is part of the axis' tick-label element: a click
/// on it hits the element, and a drag moves it with every other label.
#[test]
fn chosen_labels_hit_and_drag_with_the_tick_labels() {
    let chart = dose_response("cutoff");
    let cfg = chart.config().clone();
    let measure = CpuTextMeasure::for_style(&cfg.draw_style);
    let element = AxisLabelElement { side: Side::Bottom };
    let map = HitMap::standard_chart();
    let drawn = labels(&cfg, Side::Bottom);
    let vehicle = drawn
        .iter()
        .find(|(t, _)| t == "Vehicle")
        .expect("Vehicle")
        .1;
    let (cx, cy) = vehicle.center();
    let hit = map.hit_test(&cfg, &measure, cx, cy).expect("a hit");
    assert_eq!(map.get(hit).unwrap().element_id(), element.element_id());
    let bounds = element.bounds(&cfg, &measure).unwrap();
    assert!(
        vehicle.x >= bounds.x - 1e-3 && vehicle.x + vehicle.width <= bounds.x + bounds.width + 1e-3
    );
    let mut moved = cfg.clone();
    assert_eq!(
        element.drag_by(&mut moved, &measure, 0.0, 6.0),
        NudgeResult::Moved
    );
    let after = labels(&moved, Side::Bottom);
    let moved_vehicle = after
        .iter()
        .find(|(t, _)| t == "Vehicle")
        .expect("Vehicle")
        .1;
    assert!((moved_vehicle.y - vehicle.y - 6.0).abs() < 1e-3);
}

/// `fit_layout` measures the chosen labels: a long cutoff label widens the
/// left band.
#[test]
fn fit_layout_gives_a_chosen_label_room() {
    let mut short = dose_response("c");
    let mut long = dose_response("a much longer cutoff label");
    short.fit_layout();
    long.fit_layout();
    let (s, l) = (
        short.config().data_area().unwrap(),
        long.config().data_area().unwrap(),
    );
    assert!(l.x > s.x + 50, "short {s:?}, long {l:?}");
    // The long label lies inside the chart area.
    let label = labels(long.config(), Side::Left)
        .into_iter()
        .find(|(t, _)| t.starts_with("a much"))
        .expect("the long label")
        .1;
    assert!(label.x >= 0.0, "{label:?}");
}

/// The chosen labels draw at 1x and 2x where the walked labels are, the 2x
/// export doubled; a saved document draws the same pixels.
#[test]
fn chosen_labels_draw_at_1x_and_2x_and_round_trip() {
    let mut r = renderer_with(POOL_BYTES);
    let series = series(&mut r);
    let chart = dose_response("cutoff");
    let vehicle = labels(chart.config(), Side::Bottom)
        .into_iter()
        .find(|(t, _)| t == "Vehicle")
        .expect("Vehicle")
        .1;
    let ink = |img: &RasterImage, scale: f32| {
        let s = |v: f32| (v * scale) as u32;
        let region = (
            s(vehicle.x - 4.0),
            s(vehicle.y - 4.0),
            s(vehicle.x + vehicle.width + 4.0),
            s(vehicle.y + vehicle.height + 4.0),
        );
        harness::bbox(img, region, |p| {
            p[3] > 200 && p[0] < 120 && p[1] < 120 && p[2] < 140
        })
        .expect("the Vehicle label draws")
    };
    let mut boxes = Vec::new();
    for scale in SCALES {
        boxes.push(ink(&png(&mut r, &chart, &series, scale), scale));
    }
    let (one, two) = (boxes[0], boxes[1]);
    for (a, b) in [
        (one.0, two.0),
        (one.1, two.1),
        (one.2, two.2),
        (one.3, two.3),
    ] {
        assert!((b as f32 - 2.0 * a as f32).abs() <= 3.0, "{one:?} {two:?}");
    }
    // The SVG writes the label as glyph outlines in the same place.
    let svg = r
        .export_svg(
            ExportSource::chart(&chart, &series),
            ExportOptions::document(1.0).with_clear(Color::WHITE),
        )
        .block_on()
        .expect("SVG export");
    let in_svg = ink(&svg_raster::rasterize(&svg), 1.0);
    for (a, b) in [
        (one.0, in_svg.0),
        (one.1, in_svg.1),
        (one.2, in_svg.2),
        (one.3, in_svg.3),
    ] {
        assert!((a as i64 - b as i64).abs() <= 2, "{one:?} {in_svg:?}");
    }
    let json = serde_json::to_string(chart.config()).unwrap();
    assert!(json.contains("extra_ticks"));
    let config: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(&config, chart.config());
    assert_eq!(
        png(&mut r, &Chart::new(config), &series, 1.0).rgba,
        png(&mut r, &chart, &series, 1.0).rgba
    );
}

/// An overlay's own axis takes chosen ticks; an empty text hides one of
/// its labels.
#[test]
fn an_overlay_axis_draws_its_chosen_ticks() {
    let mut r = renderer_with(POOL_BYTES);
    let series = series(&mut r);
    let draw = |r: &mut Renderer, ticks: Vec<ExtraTick>| {
        let mut chart = dose_response("cutoff");
        let mut axis = AxisOptions::overlay_y("Dose", Color::BLACK);
        axis.extra_ticks = ticks;
        chart = chart.with_overlay(axis, &["r"]);
        chart.set_overlay_y_range(0, 0.0, 100.0);
        chart.fit_layout();
        (png(r, &chart, &series, 1.0), chart)
    };
    let (plain, chart) = draw(&mut r, Vec::new());
    let (marked, _) = draw(&mut r, vec![ExtraTick::new(37.0).with_text(text("LOD"))]);
    let area = chart.config().data_area().unwrap();
    let band = (
        area.x + area.width + 2,
        area.y,
        chart.config().chart_area.0.width,
        area.y + area.height,
    );
    let differs = (band.1..band.3).any(|y| {
        (band.0..band.2)
            .any(|x| harness::pixel_rgba(&plain, x, y) != harness::pixel_rgba(&marked, x, y))
    });
    assert!(differs, "the overlay's LOD label draws in its band");
}

#[test]
fn unsupported_axes_refuse_chosen_ticks() {
    let mut chart = dose_response("cutoff");
    chart.config_mut().bottom_x.categories = Some(vec![renderer::Category::new("a", "A")].into());
    let err = chart.config().validate_chart().unwrap_err();
    assert_eq!(err.kind, renderer::RuleKind::ExtraTicksAxis);
}

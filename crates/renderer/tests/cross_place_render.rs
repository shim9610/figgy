//! Ticks, tick labels and titles on the line `cross_at` moved (#797): a
//! textbook plot through the origin. The labels draw under the moved x line
//! and left of the moved y line at 1x and 2x and in the SVG export, they hit
//! and drag where they are drawn, the title at the line's end hits and
//! drags, the data area stays where the margins put it, and a saved
//! document draws the same pixels.
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/svg_raster.rs"]
#[allow(dead_code)]
mod svg_raster;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{SCALES, renderer_with};

use renderer::config::{AxisPlace, AxisTitlePlace};
use renderer::layout::{ChartArea, NudgeResult, Rect, RectF, Side};
use renderer::sink::{Border, PlacedText, Sink, Slot, StrokeStyle, TextRef};
use renderer::text::RichText;
use renderer::{
    AxisLabelElement, AxisTitleElement, Chart, Color, ColorBarOptions, Config, CpuTextMeasure,
    Draggable, ExportOptions, ExportSource, HitMap, RasterImage, Renderer, Selectable,
    SelectionGeometry, SeriesConfig,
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

/// The labels `side`'s tick-label element draws, with the value each reads.
fn labels(cfg: &Config, side: Side) -> Vec<(f64, RectF)> {
    let measure = CpuTextMeasure::for_style(&cfg.draw_style);
    let mut log = TextLog::default();
    AxisLabelElement { side }.emit(cfg, &measure, &mut log);
    log.0
        .into_iter()
        .filter_map(|(t, r)| Some((t.replace('\u{2212}', "-").parse::<f64>().ok()?, r)))
        .collect()
}

fn label_at(cfg: &Config, side: Side, value: f64) -> Option<RectF> {
    labels(cfg, side)
        .into_iter()
        .find(|(v, _)| *v == value)
        .map(|(_, r)| r)
}

/// y = x³/25 on both axes from -5 to 5, lines crossing at the origin,
/// with titles; `place` moves the ticks, labels and titles to the lines.
fn origin(place: bool) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 480,
        height: 360,
    });
    config.legend.visible = false;
    let mut chart = Chart::new(config);
    chart.set_x_range(-5.0, 5.0);
    chart.set_y_range(-5.0, 5.0);
    let config = chart.config_mut();
    for (axis, title) in [(&mut config.bottom_x, "x"), (&mut config.left_y, "y")] {
        axis.major_spacing = 1.0;
        axis.cross_at = Some(0.0);
        axis.title_option.visible = true;
        axis.title_option.text = RichText::plain(title, Color::BLACK, 14.0, "");
        if place {
            axis.tick_place = AxisPlace::Line;
            axis.label_place = AxisPlace::Line;
            axis.title_place = AxisTitlePlace::End;
        }
    }
    chart
}

fn series(r: &mut Renderer) -> Vec<SeriesConfig> {
    let xs: Vec<f64> = (0..=40).map(|i| -5.0 + i as f64 * 0.25).collect();
    let ys: Vec<f64> = xs.iter().map(|x| x * x * x / 25.0).collect();
    for (id, values) in [("x", xs), ("y", ys)] {
        match r.add_columns(&[(id, &values as &dyn renderer::ColumnSource)]) {
            Ok(_) | Err(renderer::FiggyError::Pool(_)) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
    vec![harness::markers(
        "cubic",
        "x",
        "y",
        Color::from_rgb8(200, 60, 40),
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

/// Dark, opaque ink: label glyphs, not the red markers or the grid.
fn dark(p: &[u8]) -> bool {
    p[3] > 200 && p[0] < 120 && p[1] < 120 && p[2] < 120
}

#[test]
fn labels_stand_on_the_moved_lines_and_the_data_area_stays() {
    let edge = origin(false);
    let line = origin(true);
    assert_eq!(
        edge.config().data_area().unwrap(),
        line.config().data_area().unwrap(),
        "the margins do not move"
    );
    let plot = edge.config().data_area().unwrap();
    let (mid_x, mid_y) = (
        plot.x as f32 + plot.width as f32 * 0.5,
        plot.y as f32 + plot.height as f32 * 0.5,
    );
    let x_two = label_at(line.config(), Side::Bottom, 2.0).expect("x label 2");
    assert!(x_two.y > mid_y && x_two.y < mid_y + 16.0, "{x_two:?}");
    let y_two = label_at(line.config(), Side::Left, 2.0).expect("y label 2");
    let right = y_two.x + y_two.width;
    assert!(right < mid_x && right > mid_x - 16.0, "{y_two:?}");
    // The origin's labels are left out on both axes.
    assert!(label_at(line.config(), Side::Bottom, 0.0).is_none());
    assert!(label_at(line.config(), Side::Left, 0.0).is_none());
    // At the edge every label stays, the origin's included.
    assert!(label_at(edge.config(), Side::Bottom, 0.0).is_some());
}

/// The labels draw where the model places them at 1x and 2x, the 2x box
/// doubled, the band under the plot is empty of them, the SVG draws them
/// in the same place, and a saved document draws the same pixels.
#[test]
fn moved_labels_draw_at_1x_and_2x_and_round_trip() {
    let mut r = renderer_with(POOL_BYTES);
    let series = series(&mut r);
    let chart = origin(true);
    let two = label_at(chart.config(), Side::Bottom, 2.0).expect("x label 2");
    let ink = |img: &RasterImage, scale: f32| {
        let s = |v: f32| (v * scale) as u32;
        let region = (
            s(two.x - 3.0),
            s(two.y - 1.0),
            s(two.x + two.width + 3.0),
            s(two.y + two.height + 3.0),
        );
        harness::bbox(img, region, dark).expect("the label 2 draws")
    };
    let mut boxes = Vec::new();
    for scale in SCALES {
        let img = png(&mut r, &chart, &series, scale);
        img.save_png(&format!("/tmp/cross_place_{scale}x.png")).ok();
        boxes.push(ink(&img, scale));
    }
    let (one, two_x) = (boxes[0], boxes[1]);
    for (a, b) in [
        (one.0, two_x.0),
        (one.1, two_x.1),
        (one.2, two_x.2),
        (one.3, two_x.3),
    ] {
        assert!(
            (b as f32 - 2.0 * a as f32).abs() <= 3.0,
            "{one:?} {two_x:?}"
        );
    }
    // Under the plot, where the edge labels and the x title stood, nothing
    // dark is drawn: past the half of the y axis' last label that reaches
    // below the plot, the band is empty.
    let plot = chart.config().data_area().unwrap();
    let img = png(&mut r, &chart, &series, 1.0);
    let below = (
        plot.x as u32 + 8,
        (plot.y + plot.height) as u32 + 12,
        (plot.x + plot.width) as u32 - 8,
        chart.config().chart_area.0.height as u32,
    );
    assert_eq!(
        harness::bbox(&img, below, dark),
        None,
        "the edge band is empty"
    );
    let edge = png(&mut r, &origin(false), &series, 1.0);
    assert!(
        harness::bbox(&edge, below, dark).is_some(),
        "the edge labels draw there"
    );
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
    assert!(json.contains("\"label_place\":\"Line\""), "{json}");
    let config: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(&config, chart.config());
    assert_eq!(
        png(&mut r, &Chart::new(config), &series, 1.0).rgba,
        img.rgba
    );
}

/// A click on a label on the moved line hits the tick-label element and a
/// drag moves it; the title at the line's end hits and drags too.
#[test]
fn moved_labels_and_title_hit_and_drag_where_they_are_drawn() {
    let chart = origin(true);
    let cfg = chart.config().clone();
    let measure = CpuTextMeasure::for_style(&cfg.draw_style);
    let map = HitMap::standard_chart();

    let label = AxisLabelElement { side: Side::Bottom };
    let two = label_at(&cfg, Side::Bottom, 2.0).expect("x label 2");
    let (cx, cy) = two.center();
    let hit = map.hit_test(&cfg, &measure, cx, cy).expect("a hit");
    assert_eq!(map.get(hit).unwrap().element_id(), label.element_id());
    let mut moved = cfg.clone();
    assert_eq!(
        label.drag_by(&mut moved, &measure, 0.0, 5.0),
        NudgeResult::Moved
    );
    let after = label_at(&moved, Side::Bottom, 2.0).expect("x label 2");
    assert!((after.y - two.y - 5.0).abs() < 1e-3, "{two:?} {after:?}");

    for side in [Side::Bottom, Side::Left] {
        let title = AxisTitleElement { side: side.clone() };
        let at = title.bounds(&cfg, &measure).expect("the title box");
        let plot = cfg.data_area().unwrap();
        // At the line's far end, inside the plot.
        assert!(
            at.x >= plot.x as f32 && at.x + at.width <= (plot.x + plot.width) as f32 + 1.0,
            "{side:?} {at:?}"
        );
        let (cx, cy) = at.center();
        let hit = map.hit_test(&cfg, &measure, cx, cy).expect("a hit");
        assert_eq!(
            map.get(hit).unwrap().element_id(),
            title.element_id(),
            "{side:?}"
        );
        let mut moved = cfg.clone();
        assert_eq!(
            title.drag_by(&mut moved, &measure, -6.0, 4.0),
            NudgeResult::Moved
        );
        let after = title.bounds(&moved, &measure).unwrap();
        assert!((after.x - at.x + 6.0).abs() < 1e-3, "{side:?}");
        assert!((after.y - at.y - 4.0).abs() < 1e-3, "{side:?}");
    }
}

/// `fit_layout` measures the bands with the ticks, labels and titles at
/// the edge, so the places do not move the data area, and the fit keeps
/// the places it was given.
#[test]
fn fit_layout_keeps_the_edge_bands_and_the_places() {
    let mut edge = origin(false);
    let mut line = origin(true);
    edge.fit_layout();
    line.fit_layout();
    assert_eq!(
        edge.config().data_area().unwrap(),
        line.config().data_area().unwrap()
    );
    assert_eq!(line.config().bottom_x.label_place, AxisPlace::Line);
    assert_eq!(line.config().left_y.title_place, AxisTitlePlace::End);
}

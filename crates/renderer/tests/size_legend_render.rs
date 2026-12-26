//! The size legend (#798): sample markers drawn with the radius the named
//! series' `point_size_map` gives their values, read from the series at
//! every draw. A legend marker has the size the series draws the same
//! value at 1x and 2x and in the SVG export; the legend and its title hit
//! and drag on a registered chart; a series edit redraws it; a saved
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

use renderer::data_config::{
    DataRenderType, DataScatterStyleConfig, PointSizeMap, ScatterShape, SizeScale, XySeries,
};
use renderer::layout::{ChartArea, NudgeResult, Rect, RectF};
use renderer::sink::{Border, PlacedText, Sink, Slot, StrokeStyle, TextRef};
use renderer::size_legend::{SizeLegend, SizeLegendDirection, SizeLegendPart};
use renderer::text::RichText;
use renderer::{
    Chart, Color, Config, CpuTextMeasure, ExportOptions, ExportSource, GpuPickRequest, HitMap,
    LayerHit, RasterImage, Renderer, SeriesConfig,
};

/// The texts a sink is given, in order.
#[derive(Default)]
struct TextLog(Vec<String>);

impl Sink for TextLog {
    fn text(&mut self, _slot: Slot, text: &PlacedText<'_>) {
        self.0.push(match text.text {
            TextRef::Plain { text, .. } => text.to_owned(),
            TextRef::Rich(rich) => rich.segments.iter().map(|s| s.text).collect(),
            _ => return,
        });
    }
    fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], _: &StrokeStyle<'_>) {}
    fn rect(&mut self, _: Slot, _: RectF, _: Option<Color>, _: Option<Border<'_>>) {}
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
    fn path(&mut self, _: Slot, _: &[renderer::sink::PathSegment], _: &StrokeStyle<'_>) {}
    fn polygon(&mut self, _: Slot, _: &[[f32; 2]], _: Option<Color>, _: Option<&StrokeStyle<'_>>) {}
    fn ramp(&mut self, _: Slot, _: RectF, _: &renderer::ColorBarOptions) {}
}

const POOL_BYTES: u64 = 64 * 1024 * 1024;
const SERIES: &str = "bubbles";
/// The data colour; the legend draws its markers in its own colour, so the
/// two can be told apart in one image.
const DATA: Color = Color::from_rgb8(200, 40, 40);
const LEGEND: Color = Color::from_rgb8(40, 40, 200);

fn size_map(scale: SizeScale) -> PointSizeMap {
    PointSizeMap::new("s", 0.0, 100.0, 3.0, 22.0).with_scale(scale)
}

fn bubbles(shape: ScatterShape, scale: SizeScale) -> SeriesConfig {
    SeriesConfig::new(
        SERIES,
        "x",
        "y",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(DATA)
                .with_point_shape(shape)
                .with_point_size(8.0)
                .with_point_style_table(None)
                .with_point_style_index_column(None)
                .with_point_style_overrides(None)
                .with_point_color_map(None)
                .with_point_size_map(Some(size_map(scale))),
        )),
    )
}

/// One bubble of size value 100 at (2, 5), the plot's left part: the
/// legend stands in the bottom-right corner.
fn upload(r: &mut Renderer) {
    for (id, values) in [("x", vec![2.0]), ("y", vec![5.0]), ("s", vec![100.0])] {
        match r.add_columns(&[(id, &values as &dyn renderer::ColumnSource)]) {
            Ok(_) | Err(renderer::FiggyError::Pool(_)) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
}

fn legend() -> SizeLegend {
    SizeLegend::new(SERIES)
        .with_title(RichText::plain("size", Color::BLACK, 14.0, ""))
        .with_color(Some(LEGEND))
}

fn chart(legend: Option<SizeLegend>) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 520,
        height: 380,
    });
    config.legend.visible = false;
    config.size_legend = legend;
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 10.0);
    chart
}

fn png(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        ExportSource::chart(chart, series),
        ExportOptions::document(scale).with_clear(Color::WHITE),
    )
    .block_on()
    .expect("PNG export")
}

fn near(p: &[u8], c: Color) -> bool {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8);
    p[3] > 200
        && (p[0] as i32 - r as i32).abs() < 40
        && (p[1] as i32 - g as i32).abs() < 40
        && (p[2] as i32 - b as i32).abs() < 40
}

fn full(img: &RasterImage) -> (u32, u32, u32, u32) {
    (0, 0, img.width, img.height)
}

/// The widest run of `c`'s ink on any row of `img` inside `region`: a
/// marker's drawn diameter, whatever else of that colour lies elsewhere.
fn widest_run(img: &RasterImage, region: (u32, u32, u32, u32), c: Color) -> u32 {
    let mut best = 0;
    for y in region.1..region.3.min(img.height) {
        let mut run = 0;
        for x in region.0..region.2.min(img.width) {
            let i = ((y * img.width + x) * 4) as usize;
            if near(&img.rgba[i..i + 4], c) {
                run += 1;
                best = best.max(run);
            } else {
                run = 0;
            }
        }
    }
    best
}

/// The legend's box as the model places it at `scale`.
fn legend_box(config: &Config, series: &[SeriesConfig], scale: f32) -> RectF {
    renderer::size_legend::size_legend_bounds(
        config,
        series,
        SizeLegendPart::Box,
        &CpuTextMeasure::for_style(&config.draw_style),
        scale,
    )
    .expect("the legend draws")
}

/// The largest legend marker has the size the series draws the same value
/// at, at 1x and 2x, for each size scale and for a filled and an open
/// shape; the 2x legend is the 1x legend doubled.
#[test]
fn legend_markers_match_the_series_markers_at_1x_and_2x() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r);
    for shape in [ScatterShape::CircleFilled, ScatterShape::SquareFilled] {
        for size_scale in [SizeScale::Area, SizeScale::Radius] {
            let series = vec![bubbles(shape.clone(), size_scale.clone())];
            let chart = chart(Some(legend()));
            let mut boxes = Vec::new();
            for scale in SCALES {
                let img = png(&mut r, &chart, &series, scale);
                img.save_png(&format!(
                    "/tmp/size_legend_{shape:?}_{size_scale:?}_{scale}x.png"
                ))
                .ok();
                let data = widest_run(&img, full(&img), DATA);
                let legend = widest_run(&img, full(&img), LEGEND);
                assert!(
                    data > 0,
                    "{shape:?} {size_scale:?} {scale}x: the bubble draws"
                );
                assert!(
                    (data as i64 - legend as i64).abs() <= 1,
                    "{shape:?} {size_scale:?} {scale}x: bubble {data} px, legend {legend} px"
                );
                // The map's largest radius, both ways.
                let expected = 2.0 * 22.0 * scale;
                let expected = match shape {
                    // The square is area-matched to the circle.
                    ScatterShape::SquareFilled => expected * 0.886_226_95,
                    _ => expected,
                };
                assert!(
                    (legend as f32 - expected).abs() <= 2.0,
                    "{shape:?} {size_scale:?} {scale}x: {legend} px, {expected} expected"
                );
                boxes.push(legend_box(chart.config(), &series, 1.0));
            }
            assert_eq!(boxes[0], boxes[1], "the stored box is one box");
        }
    }
}

/// The SVG export writes the legend's markers the size the PNG draws them.
#[test]
fn the_svg_draws_the_legend_as_the_png_does() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r);
    let series = vec![bubbles(ScatterShape::CircleFilled, SizeScale::Area)];
    let chart = chart(Some(legend()));
    let img = png(&mut r, &chart, &series, 1.0);
    let svg = r
        .export_svg(
            ExportSource::chart(&chart, &series),
            ExportOptions::document(1.0).with_clear(Color::WHITE),
        )
        .block_on()
        .expect("SVG export");
    let in_svg = svg_raster::rasterize(&svg);
    let b = legend_box(chart.config(), &series, 1.0);
    let region = (
        b.x as u32,
        b.y as u32,
        (b.x + b.width) as u32 + 1,
        (b.y + b.height) as u32 + 1,
    );
    let png_run = widest_run(&img, region, LEGEND);
    let svg_run = widest_run(&in_svg, region, LEGEND);
    assert!(png_run > 0);
    assert!(
        (png_run as i64 - svg_run as i64).abs() <= 1,
        "PNG {png_run} px, SVG {svg_run} px"
    );
}

/// Without a size map on its series, or with its series missing, the
/// legend draws nothing; turned off, nothing either.
#[test]
fn a_legend_without_a_sized_series_draws_nothing() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r);
    let sized = vec![bubbles(ScatterShape::CircleFilled, SizeScale::Area)];
    let plain = png(&mut r, &chart(None), &sized, 1.0);
    let mut plain_series = sized.clone();
    if let DataRenderType::Xy(xy) = &mut plain_series[0].render_type {
        xy.scatter.as_mut().unwrap().point_size_map = None;
    }
    let without_map = png(&mut r, &chart(Some(legend())), &plain_series, 1.0);
    assert_eq!(widest_run(&without_map, full(&without_map), LEGEND), 0);
    let missing = png(
        &mut r,
        &chart(Some(SizeLegend::new("nobody").with_color(Some(LEGEND)))),
        &sized,
        1.0,
    );
    assert_eq!(missing.rgba, plain.rgba);
    let hidden = png(
        &mut r,
        &chart(Some(legend().with_visible(false))),
        &sized,
        1.0,
    );
    assert_eq!(hidden.rgba, plain.rgba);
}

/// A registered chart draws the legend; a pointer on it hits it through
/// the view's route, the title before the box; a drag moves the part by
/// the delta; the selection draws its box; a series edit that changes the
/// size map redraws the legend.
#[test]
fn a_registered_legend_hits_drags_selects_and_follows_its_series() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r);
    let series = vec![bubbles(ScatterShape::CircleFilled, SizeScale::Area)];
    let chart = chart(Some(legend()));
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .expect("register");
    let document = chart.config().document_area();
    let request = GpuPickRequest::new([0.0, 0.0], document, 1.0, 4.0);
    let before = harness::screen_rgba(&mut r, id, &request);
    let drawn = widest_run(&before, full(&before), LEGEND);
    assert!(drawn > 0, "the registered chart draws the legend");

    let config = r.chart(id).unwrap().config().clone();
    let measure = CpuTextMeasure::for_style(&config.draw_style);
    let view = r
        .create_chart_view(
            &Chart::new(config.clone()),
            config.chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    let map = HitMap::for_active_layer(&config);
    let b = legend_box(&config, &series, 1.0);
    let title = renderer::size_legend::size_legend_bounds(
        &config,
        &series,
        SizeLegendPart::Title,
        &measure,
        1.0,
    )
    .expect("the title");
    let at = |r: RectF| [r.x + r.width * 0.5, r.y + r.height * 0.5];
    assert_eq!(
        view.hit_test_active_layer(&config, &series, &map, at(title)),
        Some(LayerHit::SizeLegend(SizeLegendPart::Title))
    );
    let marker_row = [b.x + b.width - 6.0, b.y + b.height - 6.0];
    assert_eq!(
        view.hit_test_active_layer(&config, &series, &map, marker_row),
        Some(LayerHit::SizeLegend(SizeLegendPart::Box))
    );
    // Without its series the legend is not there to hit.
    assert_ne!(
        view.hit_test_active_layer(&config, &[], &map, marker_row),
        Some(LayerHit::SizeLegend(SizeLegendPart::Box))
    );

    // The drag moves the box, then the title alone.
    let mut moved = config.clone();
    assert_eq!(
        moved.nudge_size_legend(SizeLegendPart::Box, &series, &measure, -30.0, -20.0),
        NudgeResult::Moved
    );
    let after = legend_box(&moved, &series, 1.0);
    assert!((after.x - b.x + 30.0).abs() < 1e-3 && (after.y - b.y + 20.0).abs() < 1e-3);
    assert_eq!(
        moved.nudge_size_legend(SizeLegendPart::Title, &series, &measure, 0.0, -8.0),
        NudgeResult::Moved
    );
    let title_after = renderer::size_legend::size_legend_bounds(
        &moved,
        &series,
        SizeLegendPart::Title,
        &measure,
        1.0,
    )
    .unwrap();
    // The title follows the box and moves on by its own offset.
    assert!(
        (title_after.x - title.x + 30.0).abs() < 1e-3
            && (title_after.y - title.y + 28.0).abs() < 1e-3,
        "{title:?} {title_after:?}"
    );
    assert_eq!(legend_box(&moved, &series, 1.0), after, "the box stays");
    // Out of the chart: refused, nothing moves.
    let mut out = config.clone();
    assert!(matches!(
        out.nudge_size_legend(SizeLegendPart::Box, &series, &measure, 4000.0, 0.0),
        NudgeResult::Rejected(_)
    ));
    assert_eq!(out, config);

    // Selecting the box draws its selection box; selecting an element
    // clears it.
    r.chart_mut(id)
        .unwrap()
        .set_size_legend_selection(Some(SizeLegendPart::Box))
        .unwrap();
    assert_eq!(
        r.chart(id).unwrap().size_legend_selection(),
        Some(SizeLegendPart::Box)
    );
    let selected = harness::screen_rgba(&mut r, id, &request);
    assert_ne!(selected.rgba, before.rgba, "the selection box draws");
    r.chart_mut(id)
        .unwrap()
        .set_selection(map.find("chart_title"))
        .unwrap();
    assert_eq!(r.chart(id).unwrap().size_legend_selection(), None);
    r.chart_mut(id).unwrap().set_selection(None).unwrap();

    // A series edit that grows the map redraws the legend at the new size.
    let mut grown = series.clone();
    if let DataRenderType::Xy(xy) = &mut grown[0].render_type {
        xy.scatter.as_mut().unwrap().point_size_map =
            Some(size_map(SizeScale::Area).with_max_px(30.0));
    }
    r.chart_mut(id).unwrap().set_series(grown).unwrap();
    let after_edit = harness::screen_rgba(&mut r, id, &request);
    let redrawn = widest_run(&after_edit, full(&after_edit), LEGEND);
    assert!(
        (redrawn as f32 - 60.0).abs() <= 2.0,
        "{drawn} px before, {redrawn} px after"
    );
}

/// The values the legend draws: chosen round values over the map's
/// domain, or the host's; each label reads its value.
#[test]
fn legend_values_are_chosen_or_given() {
    let series = vec![bubbles(ScatterShape::CircleFilled, SizeScale::Area)];
    let labels = |legend: SizeLegend| {
        let chart = chart(Some(legend));
        let config = chart.config();
        let mut log = TextLog::default();
        renderer::size_legend::emit_size_legend(
            config,
            &series,
            None,
            &CpuTextMeasure::for_style(&config.draw_style),
            &mut log,
            1.0,
        );
        log.0
    };
    assert_eq!(labels(legend()), ["0", "50", "100", "size"]);
    assert_eq!(
        labels(legend().with_count(5)),
        ["0", "25", "50", "75", "100", "size"]
    );
    assert_eq!(
        labels(legend().with_values(Some(vec![10.0, 90.0]))),
        ["10", "90", "size"]
    );
    assert_eq!(
        labels(legend().with_direction(SizeLegendDirection::Horizontal)),
        ["0", "50", "100", "size"]
    );
}

/// A saved document keeps the legend and draws the same pixels; a
/// document without one writes no `size_legend`.
#[test]
fn a_saved_legend_round_trips() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r);
    let series = vec![bubbles(ScatterShape::Triangle, SizeScale::Radius)];
    let saved = chart(Some(
        SizeLegend::new(SERIES).with_direction(SizeLegendDirection::Horizontal),
    ));
    let json = serde_json::to_string(saved.config()).unwrap();
    assert!(json.contains(r#""direction":"Horizontal""#), "{json}");
    let config: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(&config, saved.config());
    assert_eq!(
        png(&mut r, &Chart::new(config), &series, 1.0).rgba,
        png(&mut r, &saved, &series, 1.0).rgba
    );
    assert!(
        !serde_json::to_string(chart(None).config())
            .unwrap()
            .contains("size_legend")
    );
}

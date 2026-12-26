//! The size legend (#798): the values it chooses, where it stands, what it
//! draws, that it reads its series and that a display scale doubles it.

use super::*;
use crate::Color;
use crate::data_config::{
    DataRenderType, DataScatterStyleConfig, PointSizeMap, ScatterShape, SeriesConfig, SizeScale,
    XySeries,
};
use crate::layout::NudgeResult;
use crate::legend::LegendCorner;
use crate::sink::{Border, PathSegment};
use crate::size_legend::{SizeLegend, SizeLegendDirection, SizeLegendPart, SizeLegendRef};
use crate::text::{RichText, TextExtents};

/// 8 px per character, 10 px tall.
struct Fixed;
impl MeasureText for Fixed {
    fn measure_rich(&self, text: &RichText) -> TextExtents {
        TextExtents {
            width: 8.0 * text.segments.len() as f32,
            ascent: 8.0,
            descent: 2.0,
        }
    }
}

/// The texts and the marker polygons' widths the legend emits.
#[derive(Default)]
struct Drawn {
    texts: Vec<String>,
    markers: Vec<(f32, Option<Color>)>,
    boxes: Vec<RectF>,
}

impl Sink for Drawn {
    fn text(&mut self, _: Slot, text: &PlacedText<'_>) {
        self.texts.push(match text.text {
            TextRef::Plain { text, .. } => text.to_string(),
            TextRef::Rich(rt) | TextRef::ScaledRich { text: rt, .. } => {
                rt.segments.iter().map(|s| s.text).collect()
            }
        });
    }
    fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], _: &StrokeStyle<'_>) {}
    fn rect(&mut self, _: Slot, rect: RectF, _: Option<Color>, _: Option<Border<'_>>) {
        self.boxes.push(rect);
    }
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
    fn path(&mut self, _: Slot, _: &[PathSegment], _: &StrokeStyle<'_>) {}
    fn polygon(
        &mut self,
        _: Slot,
        points: &[[f32; 2]],
        fill: Option<Color>,
        _: Option<&StrokeStyle<'_>>,
    ) {
        let (lo, hi) = points
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[0]), hi.max(p[0]))
            });
        self.markers.push((hi - lo, fill));
    }
    fn ramp(&mut self, _: Slot, _: RectF, _: &crate::config::ColorBarOptions) {}
}

fn sized(shape: ScatterShape, map: PointSizeMap) -> SeriesConfig {
    SeriesConfig::new(
        "s",
        "x",
        "y",
        DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_shape(shape)
                .with_point_color(Color::from_rgb8(10, 20, 30))
                .with_point_size_map(Some(map)),
        )),
    )
}

fn map() -> PointSizeMap {
    PointSizeMap::new("v", 0.0, 100.0, 2.0, 20.0)
}

fn config(legend: SizeLegend) -> Config {
    let mut cfg = crate::defaults::config();
    cfg.legend.visible = false;
    cfg.size_legend = Some(legend);
    cfg
}

fn values(min: f64, max: f64, count: u8) -> Vec<f64> {
    super::size_legend::chosen(min, max, count)
}

#[test]
fn chosen_values_are_round_and_spread_over_the_domain() {
    assert_eq!(values(0.0, 100.0, 3), [0.0, 50.0, 100.0]);
    assert_eq!(values(0.0, 100.0, 5), [0.0, 25.0, 50.0, 75.0, 100.0]);
    assert_eq!(values(0.0, 1.0, 4), [0.0, 0.5, 1.0]);
    assert_eq!(values(-5.0, 5.0, 3), [-5.0, 0.0, 5.0]);
    assert_eq!(values(3.0, 97.0, 3), [25.0, 50.0, 75.0]);
    assert_eq!(values(0.0, 3.0, 2), [0.0, 2.0]);
    // A domain with no two round values inside: its two ends.
    assert_eq!(values(1.01, 1.02, 2), [1.01, 1.02]);
    assert!(values(0.0, 1e9, 5).iter().all(|v| v.fract() == 0.0));
}

#[test]
fn markers_have_the_radius_the_series_map_gives_each_value() {
    for scale in [SizeScale::Area, SizeScale::Radius] {
        let map = map().with_scale(scale.clone());
        let series = [sized(ScatterShape::CircleFilled, map.clone())];
        let cfg = config(SizeLegend::new("s"));
        let mut drawn = Drawn::default();
        assert!(emit_size_legend(
            &cfg, &series, None, &Fixed, &mut drawn, 1.0
        ));
        assert_eq!(drawn.texts, ["0", "50", "100"]);
        assert_eq!(drawn.markers.len(), 3);
        for ((width, fill), value) in drawn.markers.iter().zip([0.0, 50.0, 100.0]) {
            let r = map.radius_px(value).unwrap();
            assert!((width - 2.0 * r).abs() < 0.01, "{scale:?} {value}: {width}");
            assert_eq!(
                *fill,
                Some(Color::from_rgb8(10, 20, 30)),
                "the series colour"
            );
        }
        // At a display scale of 2 each radius doubles.
        let mut doubled = Drawn::default();
        emit_size_legend(&cfg, &series, None, &Fixed, &mut doubled, 2.0);
        for (a, b) in drawn.markers.iter().zip(&doubled.markers) {
            assert!((b.0 - 2.0 * a.0).abs() < 0.01);
        }
    }
    // A square is area-matched to the circle, as the shader draws it.
    let series = [sized(ScatterShape::SquareFilled, map())];
    let mut drawn = Drawn::default();
    emit_size_legend(
        &config(SizeLegend::new("s")),
        &series,
        None,
        &Fixed,
        &mut drawn,
        1.0,
    );
    assert!((drawn.markers[2].0 - 2.0 * 20.0 * 0.886_226_95).abs() < 0.01);
    // An open circle is outlined.
    let series = [sized(ScatterShape::Circle, map())];
    let mut drawn = Drawn::default();
    emit_size_legend(
        &config(SizeLegend::new("s")),
        &series,
        None,
        &Fixed,
        &mut drawn,
        1.0,
    );
    assert!(drawn.markers.iter().all(|(_, fill)| fill.is_none()));
}

#[test]
fn without_a_sized_series_the_legend_draws_nothing() {
    let cfg = config(SizeLegend::new("s"));
    let mut plain = sized(ScatterShape::CircleFilled, map());
    if let DataRenderType::Xy(xy) = &mut plain.render_type {
        xy.scatter.as_mut().unwrap().point_size_map = None;
    }
    for series in [&[][..], &[plain][..]] {
        let mut drawn = Drawn::default();
        assert!(!emit_size_legend(
            &cfg, series, None, &Fixed, &mut drawn, 1.0
        ));
        assert!(drawn.texts.is_empty() && drawn.boxes.is_empty());
        assert_eq!(
            size_legend_bounds(
                &cfg,
                series,
                SizeLegendRef::chart(SizeLegendPart::Box),
                &Fixed,
                1.0
            ),
            None
        );
    }
    let hidden = config(SizeLegend::new("s").with_visible(false));
    let series = [sized(ScatterShape::CircleFilled, map())];
    assert!(!emit_size_legend(
        &hidden,
        &series,
        None,
        &Fixed,
        &mut Drawn::default(),
        1.0
    ));
}

#[test]
fn the_legend_stands_in_its_corner_and_beside_the_ordinary_legend() {
    let series = [sized(ScatterShape::CircleFilled, map())];
    let mut cfg = config(SizeLegend::new("s"));
    let da = cfg.data_area().unwrap();
    let b = size_legend_bounds(
        &cfg,
        &series,
        SizeLegendRef::chart(SizeLegendPart::Box),
        &Fixed,
        1.0,
    )
    .unwrap();
    // Bottom-right, inside the plot.
    assert!(b.x + b.width <= (da.x + da.width) as f32);
    assert!(b.y + b.height <= (da.y + da.height) as f32);
    assert!(b.x > (da.x + da.width / 2) as f32);
    // The ordinary legend in the same corner: the size legend stands above
    // it without overlapping.
    cfg.legend.visible = true;
    cfg.legend.corner = LegendCorner::BottomRight;
    cfg.legend.content = RichText::plain("a\nb", Color::BLACK, 14.0, "");
    let beside = size_legend_bounds(
        &cfg,
        &series,
        SizeLegendRef::chart(SizeLegendPart::Box),
        &Fixed,
        1.0,
    )
    .unwrap();
    let ordinary = crate::layout::legend_rect(
        &da,
        cfg.legend.corner,
        cfg.legend.padding,
        (cfg.legend.offset_x, cfg.legend.offset_y),
        Fixed.measure_rich(&cfg.legend.content),
    );
    assert!(
        beside.y + beside.height <= ordinary.y,
        "{beside:?} {ordinary:?}"
    );
    // Horizontal: the markers stand in a row, so the box is wider than tall.
    let row = config(SizeLegend::new("s").with_direction(SizeLegendDirection::Horizontal));
    let r = size_legend_bounds(
        &row,
        &series,
        SizeLegendRef::chart(SizeLegendPart::Box),
        &Fixed,
        1.0,
    )
    .unwrap();
    assert!(r.width > r.height, "{r:?}");
}

#[test]
fn the_title_and_box_hit_and_drag_and_a_drag_out_is_refused() {
    let series = [sized(ScatterShape::CircleFilled, map())];
    let mut cfg =
        config(SizeLegend::new("s").with_title(RichText::plain("Mass", Color::BLACK, 14.0, "")));
    let title = size_legend_bounds(
        &cfg,
        &series,
        SizeLegendRef::chart(SizeLegendPart::Title),
        &Fixed,
        1.0,
    )
    .unwrap();
    let b = size_legend_bounds(
        &cfg,
        &series,
        SizeLegendRef::chart(SizeLegendPart::Box),
        &Fixed,
        1.0,
    )
    .unwrap();
    let (tx, ty) = title.center();
    assert_eq!(
        size_legend_hit(&cfg, &series, &Fixed, 1.0, tx, ty),
        Some(SizeLegendRef::chart(SizeLegendPart::Title))
    );
    assert_eq!(
        size_legend_hit(
            &cfg,
            &series,
            &Fixed,
            1.0,
            b.x + b.width - 3.0,
            b.y + b.height - 3.0
        ),
        Some(SizeLegendRef::chart(SizeLegendPart::Box))
    );
    assert_eq!(size_legend_hit(&cfg, &series, &Fixed, 1.0, 1.0, 1.0), None);
    assert_eq!(
        cfg.nudge_size_legend(
            SizeLegendRef::chart(SizeLegendPart::Box),
            &series,
            &Fixed,
            -10.0,
            -5.0
        ),
        NudgeResult::Moved
    );
    assert_eq!(cfg.layout_state, crate::config::LayoutState::Fixed);
    let moved = size_legend_bounds(
        &cfg,
        &series,
        SizeLegendRef::chart(SizeLegendPart::Box),
        &Fixed,
        1.0,
    )
    .unwrap();
    assert_eq!((moved.x, moved.y), (b.x - 10.0, b.y - 5.0));
    let before = cfg.clone();
    assert!(matches!(
        cfg.nudge_size_legend(
            SizeLegendRef::chart(SizeLegendPart::Title),
            &series,
            &Fixed,
            0.0,
            -5000.0
        ),
        NudgeResult::Rejected(_)
    ));
    assert_eq!(cfg, before);
    // Without its series there is nothing to drag.
    assert!(matches!(
        cfg.nudge_size_legend(
            SizeLegendRef::chart(SizeLegendPart::Box),
            &[],
            &Fixed,
            1.0,
            0.0
        ),
        NudgeResult::Rejected(_)
    ));
}

#[test]
fn a_scaled_config_places_the_legend_doubled() {
    let series = [sized(ScatterShape::CircleFilled, map())];
    let cfg =
        config(SizeLegend::new("s").with_title(RichText::plain("Mass", Color::BLACK, 14.0, "")));
    let mut scaled = cfg.clone();
    scaled.scale_in_place(2.0);
    for part in [SizeLegendPart::Box, SizeLegendPart::Title] {
        let one =
            size_legend_bounds(&cfg, &series, SizeLegendRef::chart(part), &Fixed, 1.0).unwrap();
        let two =
            size_legend_bounds(&scaled, &series, SizeLegendRef::chart(part), &Fixed, 2.0).unwrap();
        // The fixed-width measure does not scale with the font, so only
        // the corner the box is anchored to is compared.
        let right = |r: RectF| r.x + r.width;
        let bottom = |r: RectF| r.y + r.height;
        if part == SizeLegendPart::Box {
            assert!(
                (right(two) - 2.0 * right(one)).abs() < 1.0,
                "{one:?} {two:?}"
            );
            assert!(
                (bottom(two) - 2.0 * bottom(one)).abs() < 1.0,
                "{one:?} {two:?}"
            );
        }
    }
}

#[test]
fn the_legend_validates() {
    let bad = |legend: SizeLegend| {
        let mut cfg = crate::defaults::config();
        cfg.size_legend = Some(legend);
        cfg.validate_chart().map_err(|e| e.kind)
    };
    assert_eq!(bad(SizeLegend::new("s")), Ok(()));
    assert_eq!(
        bad(SizeLegend::new("s").with_count(1)),
        Err(crate::RuleKind::SizeLegendCount)
    );
    assert_eq!(
        bad(SizeLegend::new("s").with_count(6)),
        Err(crate::RuleKind::SizeLegendCount)
    );
    assert_eq!(
        bad(SizeLegend::new("s").with_values(Some(vec![1.0, f64::NAN]))),
        Err(crate::RuleKind::SizeLegendValues)
    );
    assert_eq!(
        bad(SizeLegend::new("s").with_values(Some(Vec::new()))),
        Err(crate::RuleKind::SizeLegendValues)
    );
    let mut negative = SizeLegend::new("s");
    negative.padding = -1.0;
    assert_eq!(bad(negative), Err(crate::RuleKind::SizeLegendGeometry));
    // A subplot's own size legend validates like the chart's.
    let mut parent = crate::defaults::config();
    let mut inset = crate::defaults::config();
    inset.size_legend = Some(SizeLegend::new("s"));
    parent
        .subplots
        .push(crate::defaults::subplot().with_config(inset));
    assert_eq!(parent.validate_chart().map_err(|e| e.kind), Ok(()));
}

/// A parent 800 x 600 with a subplot below it, 800 x 400, each with a size
/// legend for its own series.
fn with_subplot() -> (Config, [SeriesConfig; 2]) {
    let mut parent = config(SizeLegend::new("s"));
    parent.chart_area = crate::layout::ChartArea(crate::layout::Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    });
    let mut chart = config(SizeLegend::new("t"));
    chart.chart_area = crate::layout::ChartArea(crate::layout::Rect {
        x: 0,
        y: 600,
        width: 800,
        height: 400,
    });
    let mut subplot = crate::defaults::subplot().with_config(chart);
    subplot.series = vec!["t".into()];
    parent.subplots.push(subplot);
    let mut t = sized(ScatterShape::SquareFilled, map());
    t.series_id = "t".into();
    (parent, [sized(ScatterShape::CircleFilled, map()), t])
}

#[test]
fn a_subplot_draws_hits_and_drags_its_own_legend() {
    let (mut cfg, series) = with_subplot();
    assert_eq!(cfg.validate_chart().map_err(|e| e.kind), Ok(()));
    let own = SizeLegendRef::subplot(0, SizeLegendPart::Box);
    assert_eq!(own.element_id(), "subplot_0:size_legend");
    assert_eq!(
        SizeLegendRef::from_element_id("subplot_0:size_legend"),
        Some(own)
    );
    assert_eq!(
        SizeLegendRef::from_element_id("subplot_3:size_legend_title"),
        Some(SizeLegendRef::subplot(3, SizeLegendPart::Title))
    );
    assert_eq!(
        SizeLegendRef::from_element_id("size_legend"),
        Some(SizeLegendRef::chart(SizeLegendPart::Box))
    );
    assert_eq!(
        SizeLegendRef::from_element_id("subplot_x:size_legend"),
        None
    );
    // The subplot's legend stands in the subplot's corner, drawn by the
    // subplot's chart for its own series.
    let b = size_legend_bounds(&cfg, &series, own, &Fixed, 1.0).unwrap();
    assert!(b.y >= 600.0, "{b:?}");
    let chart = cfg.subplot_config(0).unwrap();
    let mut drawn = Drawn::default();
    assert!(emit_size_legend(
        &chart, &series, None, &Fixed, &mut drawn, 1.0
    ));
    assert_eq!(drawn.boxes[0], b);
    let parent = size_legend_bounds(
        &cfg,
        &series,
        SizeLegendRef::chart(SizeLegendPart::Box),
        &Fixed,
        1.0,
    )
    .unwrap();
    assert!(parent.y + parent.height <= 600.0, "{parent:?}");
    // On the base layer the subplot under the pointer answers, then the
    // chart; on the subplot's layer only the subplot's legend.
    let (cx, cy) = b.center();
    assert_eq!(
        size_legend_hit(&cfg, &series, &Fixed, 1.0, cx, cy),
        Some(own)
    );
    let (px, py) = parent.center();
    assert_eq!(
        size_legend_hit(&cfg, &series, &Fixed, 1.0, px, py),
        Some(SizeLegendRef::chart(SizeLegendPart::Box))
    );
    cfg.set_active_layer(crate::layer::LayerRef::Subplot(0));
    assert_eq!(size_legend_hit(&cfg, &series, &Fixed, 1.0, px, py), None);
    assert_eq!(
        size_legend_hit(&cfg, &series, &Fixed, 1.0, cx, cy),
        Some(own)
    );
    // A drag moves the stored subplot's legend and nothing of the parent's.
    let before = cfg.size_legend.clone();
    assert_eq!(
        cfg.nudge_size_legend(own, &series, &Fixed, -10.0, -5.0),
        NudgeResult::Moved
    );
    let legend = cfg.subplots[0].config.size_legend.as_ref().unwrap();
    assert_eq!((legend.offset_x, legend.offset_y), (-10.0, -5.0));
    assert_eq!(cfg.size_legend, before);
    let moved = size_legend_bounds(&cfg, &series, own, &Fixed, 1.0).unwrap();
    assert_eq!((moved.x, moved.y), (b.x - 10.0, b.y - 5.0));
    // Out of the subplot's own area: refused.
    assert_eq!(
        cfg.nudge_size_legend(own, &series, &Fixed, 0.0, -2000.0),
        NudgeResult::Rejected(crate::layout::NudgeReject::OutOfBounds)
    );
    assert_eq!(
        size_legend_bounds(&cfg, &series, own, &Fixed, 1.0),
        Some(moved)
    );
    // A missing subplot draws and hits nothing.
    assert_eq!(
        size_legend_bounds(
            &cfg,
            &series,
            SizeLegendRef::subplot(4, SizeLegendPart::Box),
            &Fixed,
            1.0
        ),
        None
    );
}

#[cfg(feature = "serde")]
#[test]
fn the_legend_round_trips() {
    let cfg = config(SizeLegend::new("s").with_values(Some(vec![1.0, 10.0])));
    let json = serde_json::to_string(&cfg).unwrap();
    let back: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back, cfg);
    // The least document: the series alone, every other field defaulted.
    let least: SizeLegend = serde_json::from_str(r#"{"series_id":"s"}"#).unwrap();
    assert_eq!(least, SizeLegend::new("s"));
    let none = serde_json::to_string(&crate::defaults::config()).unwrap();
    assert!(!none.contains("size_legend"));
}

/// The legend's sample markers keep the marker shaders' star inner ratio,
/// filled-arm width and outline half width (`marker.wgsl`: `STAR_INNER_RATIO
/// = 0.5`, `STROKE_HALF_PX = 0.75`), which figgy-renderer's
/// `size_legend_markers_use_the_marker_shader_sizing` pins on the shader
/// side. Read from this crate's own source so the check also runs from the
/// packaged crate.
#[test]
fn the_legend_markers_keep_the_marker_shader_sizing() {
    let legend = include_str!("size_legend.rs");
    assert!(legend.contains("const MARKER_STROKE_HALF_PX: f32 = 0.75;"));
    assert!(legend.contains("rv * 0.5"), "the star's inner ratio");
    assert!(
        legend.contains("(rv * 0.32).max(MARKER_STROKE_HALF_PX)"),
        "the filled arms"
    );
}

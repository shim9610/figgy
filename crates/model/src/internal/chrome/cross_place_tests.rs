//! Ticks, tick labels and titles on the line `cross_at` moved (#797): where
//! each stands, what the label at the crossing does, and that a crossing
//! clamped to the edge draws what the edge draws.

use super::*;
use crate::Color;
use crate::config::{AxisPlace, AxisTitlePlace, CrossingLabel};
use crate::drag::Draggable;
use crate::select::{AxisTitleElement, SelectionGeometry};
use crate::sink::{Border, PathSegment};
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

/// What the chrome emits: tagged strokes and placed texts.
#[derive(Default, Debug, PartialEq)]
struct Drawn {
    strokes: Vec<(String, [f32; 2], [f32; 2])>,
    texts: Vec<(String, RectF)>,
}

impl Sink for Drawn {
    fn text(&mut self, _: Slot, text: &PlacedText<'_>) {
        let shown = match text.text {
            TextRef::Plain { text, .. } => text.to_string(),
            TextRef::Rich(rt) | TextRef::ScaledRich { text: rt, .. } => {
                rt.segments.iter().map(|s| s.text).collect()
            }
        };
        self.texts.push((shown, text.rect()));
    }
    fn stroke(&mut self, _: Slot, a: [f32; 2], b: [f32; 2], style: &StrokeStyle<'_>) {
        self.strokes.push((style.tag.to_string(), a, b));
    }
    fn rect(&mut self, _: Slot, _: RectF, _: Option<Color>, _: Option<Border<'_>>) {}
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
    fn path(&mut self, _: Slot, _: &[PathSegment], _: &StrokeStyle<'_>) {}
    fn polygon(&mut self, _: Slot, _: &[[f32; 2]], _: Option<Color>, _: Option<&StrokeStyle<'_>>) {}
    fn ramp(&mut self, _: Slot, _: RectF, _: &crate::config::ColorBarOptions) {}
}

/// Both axes from -5 to 5 by 1, each line crossing the other at 0.
fn crossed() -> Config {
    let mut config = crate::defaults::config();
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.min = -5.0;
        axis.max = 5.0;
        axis.major_spacing = 1.0;
        axis.minor_count = 0;
        axis.line_visible = true;
        axis.label_style.visible = true;
        axis.label_style.label_visible = true;
        axis.tick = TickVisibility::Outside;
        axis.cross_at = Some(0.0);
    }
    config
}

fn plot(config: &Config) -> RectF {
    data_area_rect(&config.data_area().unwrap())
}

fn drawn(config: &Config) -> Drawn {
    let mut sink = Drawn::default();
    emit_chart_chrome(config, &[], &Fixed, &mut sink, 1.0);
    sink
}

/// The moved lines: the bottom axis' y and the left axis' x.
fn lines(d: &Drawn) -> (f32, f32) {
    let line = |tag: &str| {
        d.strokes
            .iter()
            .find(|(t, ..)| t == tag)
            .map(|(_, a, _)| *a)
            .unwrap()
    };
    (line("axis_bottom")[1], line("axis_left")[0])
}

/// Each tick of `side` as its two ends.
fn tick_ends(d: &Drawn, side: &str) -> Vec<([f32; 2], [f32; 2])> {
    let prefix = format!("tick_{side}_");
    d.strokes
        .iter()
        .filter(|(t, ..)| t.starts_with(&prefix))
        .map(|(_, a, b)| (*a, *b))
        .collect()
}

/// The label `text` of the x axis (`x_label`) or the y axis, told apart by
/// the side of the other moved line it stands on.
fn label(d: &Drawn, text: &str, x_label: bool, line: (f32, f32)) -> Option<RectF> {
    d.texts
        .iter()
        .filter(|(t, _)| t == text)
        .map(|(_, r)| *r)
        .find(|r| {
            if x_label {
                r.y >= line.0 - 0.5
            } else {
                r.x + r.width <= line.1 + 0.5
            }
        })
}

#[test]
fn by_default_ticks_labels_and_title_stay_at_the_edge() {
    let config = crossed();
    let plot = plot(&config);
    let d = drawn(&config);
    let (x_line, y_line) = lines(&d);
    assert!(
        (x_line - (plot.y + plot.height * 0.5)).abs() < 1.0,
        "{x_line}"
    );
    assert!(
        (y_line - (plot.x + plot.width * 0.5)).abs() < 1.0,
        "{y_line}"
    );
    let bottom = plot.y + plot.height;
    let ends = tick_ends(&d, "bottom");
    assert!(!ends.is_empty());
    for (a, b) in &ends {
        assert!(a[1].min(b[1]) >= bottom - 1.0, "{a:?} {b:?} at the edge");
    }
    // Every x label, the crossing one included, stands below the plot.
    let zero = d
        .texts
        .iter()
        .filter(|(t, r)| t == "0" && r.y >= bottom)
        .count();
    assert_eq!(zero, 1, "{:?}", d.texts);
}

#[test]
fn ticks_follow_the_moved_line() {
    let mut config = crossed();
    config.bottom_x.tick_place = AxisPlace::Line;
    config.left_y.tick_place = AxisPlace::Line;
    let d = drawn(&config);
    let (x_line, y_line) = lines(&d);
    let ends = tick_ends(&d, "bottom");
    assert_eq!(ends.len(), 11);
    for (a, b) in &ends {
        // Outside: from the line down by the tick length.
        assert!((a[1].min(b[1]) - x_line).abs() < 1.0, "{a:?} {b:?}");
        assert!(a[1].max(b[1]) > x_line + 1.0, "{a:?} {b:?}");
    }
    let ends = tick_ends(&d, "left");
    assert_eq!(ends.len(), 11);
    for (a, b) in &ends {
        assert!((a[0].max(b[0]) - y_line).abs() < 1.0, "{a:?} {b:?}");
        assert!(a[0].min(b[0]) < y_line - 1.0, "{a:?} {b:?}");
    }
    // The labels stay at the edge.
    let edge = drawn(&crossed());
    assert_eq!(d.texts, edge.texts);
}

#[test]
fn labels_follow_the_moved_line_and_leave_the_crossing_out() {
    let mut config = crossed();
    config.bottom_x.label_place = AxisPlace::Line;
    config.left_y.label_place = AxisPlace::Line;
    let d = drawn(&config);
    let line = lines(&d);
    let x_two = label(&d, "2.00", true, line).expect("the x label 2");
    // Under the moved line, not at the plot's bottom edge.
    assert!(x_two.y > line.0 && x_two.y < line.0 + 20.0, "{x_two:?}");
    let y_two = label(&d, "2.00", false, line).expect("the y label 2");
    assert!(
        y_two.x + y_two.width < line.1 && y_two.x + y_two.width > line.1 - 20.0,
        "{y_two:?}"
    );
    // The labels at 0, which the other line runs through, are left out.
    assert!(!d.texts.iter().any(|(t, _)| t == "0"), "{:?}", d.texts);
    // No kept label touches the other axis' line.
    for (t, r) in &d.texts {
        let across_y_line = r.x < line.1 && line.1 < r.x + r.width;
        let across_x_line = r.y < line.0 && line.0 < r.y + r.height;
        assert!(!across_y_line && !across_x_line, "{t} {r:?} on a line");
    }
}

#[test]
fn a_kept_crossing_label_moves_past_the_other_line() {
    let mut config = crossed();
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.label_place = AxisPlace::Line;
        axis.crossing_label = CrossingLabel::Keep;
    }
    let d = drawn(&config);
    let (x_line, y_line) = lines(&d);
    let zeros: Vec<RectF> = d
        .texts
        .iter()
        .filter(|(t, _)| t == "0")
        .map(|(_, r)| *r)
        .collect();
    // Both axes keep theirs: the x label stands for both, left of the y
    // line and under the x line, clear of both.
    assert_eq!(zeros.len(), 1, "{:?}", d.texts);
    let r = zeros[0];
    assert!(r.x + r.width < y_line, "{r:?}");
    assert!(r.y > x_line, "{r:?}");
    // With only the y axis keeping it, its label moves below the x line.
    config.bottom_x.crossing_label = CrossingLabel::Omit;
    let d = drawn(&config);
    let zeros: Vec<RectF> = d
        .texts
        .iter()
        .filter(|(t, _)| t == "0")
        .map(|(_, r)| *r)
        .collect();
    assert_eq!(zeros.len(), 1, "{:?}", d.texts);
    let r = zeros[0];
    assert!(r.x + r.width < y_line && r.y > x_line, "{r:?}");
    assert!(r.y < x_line + 10.0, "{r:?} at the crossing");
}

#[test]
fn a_crossing_clamped_to_the_edge_draws_what_the_edge_draws() {
    let mut edge = crossed();
    edge.bottom_x.cross_at = Some(-100.0);
    edge.left_y.cross_at = Some(-100.0);
    let mut line = edge.clone();
    for axis in [&mut line.bottom_x, &mut line.left_y] {
        axis.tick_place = AxisPlace::Line;
        axis.label_place = AxisPlace::Line;
    }
    let (a, b) = (drawn(&edge), drawn(&line));
    assert_eq!(a.strokes, b.strokes);
    // At the corner both lines meet the other axis' first label: on the
    // edge the labels draw as they always did.
    assert_eq!(a.texts, b.texts);
    // And with no crossing at all, Line is the edge too.
    let mut free = crossed();
    free.bottom_x.cross_at = None;
    free.left_y.cross_at = None;
    let mut free_line = free.clone();
    free_line.bottom_x.tick_place = AxisPlace::Line;
    free_line.bottom_x.label_place = AxisPlace::Line;
    assert_eq!(drawn(&free), drawn(&free_line));
}

fn titled(place: AxisTitlePlace) -> Config {
    let mut config = crossed();
    for (axis, text) in [(&mut config.bottom_x, "X"), (&mut config.left_y, "Y")] {
        axis.title_option.visible = true;
        axis.title_option.text = RichText::plain(text, Color::BLACK, 12.0, "");
        axis.title_place = place;
    }
    config
}

fn title_box(config: &Config, side: Side) -> RectF {
    AxisTitleElement { side }.bounds(config, &Fixed).unwrap()
}

#[test]
fn a_title_at_the_line_end_stands_by_the_far_end_and_drags() {
    let edge = titled(AxisTitlePlace::Edge);
    let mut config = titled(AxisTitlePlace::End);
    let plot = plot(&config);
    let (x_line, y_line) = lines(&drawn(&config));
    let x = title_box(&config, Side::Bottom);
    // Right-aligned above the right end of the x line, unrotated.
    assert!((x.x + x.width - (plot.x + plot.width)).abs() < 1.0, "{x:?}");
    assert!(
        x.y + x.height < x_line && x.y + x.height > x_line - 10.0,
        "{x:?}"
    );
    assert_eq!((x.width, x.height), (8.0, 10.0));
    let y = title_box(&config, Side::Left);
    // Right of the y line's top end, unrotated.
    assert!(y.x > y_line && y.x < y_line + 10.0, "{y:?}");
    assert!((y.y - plot.y).abs() < 1.0, "{y:?}");
    assert_eq!((y.width, y.height), (8.0, 10.0));
    // The edge titles stand elsewhere.
    assert_ne!(title_box(&edge, Side::Bottom), x);
    assert_ne!(title_box(&edge, Side::Left), y);
    // A drag moves the box by the pointer's move on either axis.
    for side in [Side::Bottom, Side::Left] {
        let before = title_box(&config, side.clone());
        let _ = AxisTitleElement { side: side.clone() }.drag_by(&mut config, &Fixed, -7.0, 5.0);
        let after = title_box(&config, side.clone());
        assert!((after.x - before.x + 7.0).abs() < 1e-3, "{side:?}");
        assert!((after.y - before.y - 5.0).abs() < 1e-3, "{side:?}");
    }
}

#[cfg(feature = "serde")]
#[test]
fn the_places_round_trip_and_the_defaults_stay_out_of_json() {
    let axis = crate::defaults::axis_options_x();
    let json = serde_json::to_string(&axis).unwrap();
    for key in ["tick_place", "label_place", "title_place", "crossing_label"] {
        assert!(!json.contains(key), "{key} in {json}");
    }
    let mut moved = axis.clone();
    moved.tick_place = AxisPlace::Line;
    moved.label_place = AxisPlace::Line;
    moved.title_place = AxisTitlePlace::End;
    moved.crossing_label = CrossingLabel::Keep;
    let json = serde_json::to_string(&moved).unwrap();
    let back: AxisOptions = serde_json::from_str(&json).unwrap();
    assert_eq!(back, moved);
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
}

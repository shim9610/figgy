//! Ticks at chosen values (#772): which values an axis draws, which marks,
//! grid lines and labels they bring, and how the walked labels make way.

use super::*;
use crate::config::{AxisBreak, AxisBreaks, AxisScale, ExtraTick};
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

const PLOT: RectF = RectF {
    x: 50.0,
    y: 20.0,
    width: 400.0,
    height: 200.0,
};

fn x_axis(min: f64, max: f64, spacing: f64) -> AxisOptions {
    let mut axis = crate::defaults::axis_options_x();
    axis.min = min;
    axis.max = max;
    axis.major_spacing = spacing;
    axis.minor_count = 1;
    axis.line_visible = true;
    axis.label_style.visible = true;
    axis.label_style.label_visible = true;
    axis.tick = TickVisibility::Outside;
    axis
}

fn text(s: &str) -> Option<RichText> {
    Some(RichText::plain(s, crate::color::Color::BLACK, 12.0, ""))
}

fn majors(axis: &AxisOptions) -> Vec<f64> {
    major_tick_values_for_axis(axis, Side::Bottom, &PLOT, &Fixed)
}

fn labels(axis: &AxisOptions) -> Vec<(f64, String)> {
    let majors = majors(axis);
    visible_numeric_labels(axis, Side::Bottom, &Fixed, &majors, |v| {
        value_to_screen(v, axis, Side::Bottom, &PLOT)
    })
    .into_iter()
    .map(|label| {
        let shown = match &label.text {
            NumericTickText::Plain(s) => s.clone(),
            NumericTickText::Power(rt) => rt.segments.iter().map(|s| s.text).collect(),
        };
        (label.value, shown)
    })
    .collect()
}

#[test]
fn extra_ticks_join_the_walk_and_replace_a_walked_tick() {
    let mut axis = x_axis(0.0, 10.0, 2.0);
    assert_eq!(majors(&axis), vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
    axis.extra_ticks = vec![
        ExtraTick::new(7.3).with_text(text("cutoff")),
        // The walked 4 within 1e-9 of the spacing: replaced, not doubled.
        ExtraTick::new(4.0 + 1e-12),
        // Outside the range: not drawn.
        ExtraTick::new(11.0),
    ];
    assert_eq!(
        majors(&axis),
        vec![0.0, 2.0, 4.0 + 1e-12, 6.0, 7.3, 8.0, 10.0]
    );
    let shown = labels(&axis);
    assert!(shown.contains(&(7.3, "cutoff".into())), "{shown:?}");
    // Printed in the axis' format, as the walked 2 is.
    let two = &shown.iter().find(|(v, _)| *v == 2.0).expect("2").1;
    let four = &shown.iter().find(|(v, _)| *v == 4.0 + 1e-12).expect("4").1;
    assert_eq!(four.replace('4', "2"), *two, "{shown:?}");
    assert!(!shown.iter().any(|(v, _)| *v == 4.0), "{shown:?}");
}

#[test]
fn an_empty_text_hides_one_label_and_keeps_its_mark() {
    let mut axis = x_axis(0.0, 10.0, 2.0);
    axis.extra_ticks = vec![ExtraTick::new(6.0).with_text(Some(RichText::plain(
        "",
        crate::color::Color::BLACK,
        12.0,
        "",
    )))];
    let shown: Vec<f64> = labels(&axis).into_iter().map(|(v, _)| v).collect();
    assert_eq!(shown, vec![0.0, 2.0, 4.0, 8.0, 10.0]);
    let mut ticks = 0;
    let majors = majors(&axis);
    each_axis_stroke(
        &axis,
        Side::Bottom,
        &PLOT,
        None,
        None,
        None,
        &majors,
        1.0,
        |s, a, _| {
            if let AxisStroke::Tick(i) = s
                && i < majors.len()
                && (a.0 - value_to_screen(6.0, &axis, Side::Bottom, &PLOT).0).abs() < 1e-3
            {
                ticks += 1;
            }
        },
    );
    assert_eq!(ticks, 1, "the hidden label's tick keeps its mark");
}

#[test]
fn marks_and_grid_lines_follow_their_switches() {
    let mut axis = x_axis(0.0, 10.0, 2.0);
    axis.minor_count = 0;
    axis.extra_ticks = vec![ExtraTick::new(5.0).with_mark(false).with_grid(false)];
    let majors = majors(&axis);
    let x5 = value_to_screen(5.0, &axis, Side::Bottom, &PLOT).0;
    let mut at_five = 0;
    each_axis_stroke(
        &axis,
        Side::Bottom,
        &PLOT,
        None,
        None,
        None,
        &majors,
        1.0,
        |s, a, _| {
            if matches!(s, AxisStroke::Tick(_)) && (a.0 - x5).abs() < 1e-3 {
                at_five += 1;
            }
        },
    );
    assert_eq!(at_five, 0, "no mark");
    let mut config = crate::defaults::config();
    config.bottom_x = axis.clone();
    config.grid.show_major_x = true;
    let mut lines: Vec<[f32; 2]> = Vec::new();
    crate::chrome::grid::emit_grid(
        &config,
        &PLOT,
        [None, None],
        &mut crate::sink::Parts(&mut |part| {
            if let crate::sink::DrawnPart::Segment { a, b, .. } = part
                && a[0] == b[0]
            {
                lines.push(a);
            }
        }),
        1.0,
    );
    assert!(!lines.is_empty());
    assert!(
        lines.iter().all(|a| (a[0] - x5).abs() > 1e-3),
        "no grid line at 5"
    );
    // The label stays.
    assert!(labels(&axis).iter().any(|(v, _)| *v == 5.0));
}

#[test]
fn a_crowded_walked_label_makes_way_for_a_chosen_one() {
    let mut axis = x_axis(0.0, 10.0, 1.0);
    axis.extra_ticks = vec![ExtraTick::new(5.1).with_text(text("EC50"))];
    let shown = labels(&axis);
    assert!(shown.contains(&(5.1, "EC50".into())), "{shown:?}");
    assert!(
        !shown.iter().any(|(v, _)| *v == 5.0),
        "5 crowds EC50: {shown:?}"
    );
    assert!(shown.iter().any(|(v, _)| *v == 3.0), "{shown:?}");
}

#[test]
fn cuts_ranges_and_log_axes_drop_what_they_cannot_show() {
    let mut axis = x_axis(0.0, 100.0, 10.0);
    axis.breaks = Some(AxisBreaks {
        ranges: vec![AxisBreak::new(15.0, 85.0)],
        ..crate::defaults::axis_breaks()
    });
    axis.extra_ticks = vec![ExtraTick::new(50.0), ExtraTick::new(12.5)];
    let values = majors(&axis);
    assert!(
        values.contains(&12.5) && !values.contains(&50.0),
        "{values:?}"
    );

    let mut log = x_axis(1e-3, 1e3, 1.0);
    log.scale = AxisScale::Logarithmic;
    log.extra_ticks = vec![
        ExtraTick::new(0.05).with_text(text("LOD")),
        ExtraTick::new(-1.0),
    ];
    let values = majors(&log);
    assert!(
        values.contains(&0.05) && !values.contains(&-1.0),
        "{values:?}"
    );
    assert!(labels(&log).contains(&(0.05, "LOD".into())));
}

#[test]
fn only_linear_and_log_value_axes_take_extra_ticks() {
    let mut axis = x_axis(0.0, 1.0, 0.2);
    axis.extra_ticks = vec![ExtraTick::new(0.5)];
    assert!(axis.validate_extra_ticks().is_ok());
    axis.extra_ticks = vec![ExtraTick::new(f64::NAN)];
    assert_eq!(
        axis.validate_extra_ticks().unwrap_err().kind,
        crate::RuleKind::ExtraTickValue
    );
    axis.extra_ticks = vec![ExtraTick::new(0.5)];
    let mut probability = axis.clone();
    probability.min = 0.1;
    probability.max = 0.9;
    probability.scale = AxisScale::Probability(crate::probability::ProbabilityScale::Normal);
    assert_eq!(
        probability.validate_extra_ticks().unwrap_err().kind,
        crate::RuleKind::ExtraTicksAxis
    );
    // A genomic axis labels its segments, not values (#645).
    let mut genomic = axis.clone();
    genomic.genomic = Some(crate::genomic::GenomicAxis::new(vec![
        crate::genomic::GenomicSegment::new("chr1", 100.0),
    ]));
    assert_eq!(
        genomic.validate_extra_ticks().unwrap_err().kind,
        crate::RuleKind::ExtraTicksAxis
    );
    let mut config = crate::defaults::config();
    config.bottom_x.extra_ticks = vec![ExtraTick::new(0.5)];
    assert!(config.validate_chart().is_ok());
    config.bottom_x.categories = Some(vec![crate::config::Category::new("a", "A")].into());
    assert_eq!(
        config.validate_chart().unwrap_err().kind,
        crate::RuleKind::ExtraTicksAxis
    );
}

#[cfg(feature = "serde")]
#[test]
fn extra_ticks_round_trip_and_stay_out_of_json_when_empty() {
    let axis = x_axis(0.0, 1.0, 0.2);
    let json = serde_json::to_value(&axis).unwrap();
    assert!(json.get("extra_ticks").is_none());
    let mut with = axis.clone();
    with.extra_ticks = vec![
        ExtraTick::new(0.5),
        ExtraTick::new(0.7).with_text(text("LOD")).with_grid(false),
    ];
    let json = serde_json::to_value(&with).unwrap();
    assert_eq!(json["extra_ticks"][0], serde_json::json!({ "value": 0.5 }));
    assert_eq!(json["extra_ticks"][1]["grid"], false);
    assert!(json["extra_ticks"][1].get("mark").is_none());
    let back: AxisOptions = serde_json::from_value(json).unwrap();
    assert_eq!(back, with);
}

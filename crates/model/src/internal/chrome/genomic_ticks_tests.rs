//! Ticks of a genomic axis (#645, #665): segment boundaries and names over
//! several segments, positions in base pairs inside one.

use super::*;
use crate::genomic::{GenomicAxis, GenomicSegment};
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
    width: 800.0,
    height: 200.0,
};

/// chr1 of 200 Mb, chr2 of 100 Mb, no gap, over `min..max`.
fn axis(min: f64, max: f64) -> AxisOptions {
    let mut axis = crate::defaults::axis_options_x();
    axis.genomic = Some(GenomicAxis::new(vec![
        GenomicSegment::new("chr1", 200.0e6),
        GenomicSegment::new("chr2", 100.0e6),
    ]));
    axis.min = min;
    axis.max = max;
    axis.label_style.visible = true;
    axis.label_style.label_visible = true;
    axis
}

fn majors(axis: &AxisOptions) -> Vec<f64> {
    major_tick_values_for_axis(axis, Side::Bottom, &PLOT, &Fixed)
}

/// The labels drawn, as (screen x, text).
fn labels(axis: &AxisOptions) -> Vec<(f32, String)> {
    let majors = majors(axis);
    let mut out = Vec::new();
    each_placed_axis_tick_label(
        axis,
        Side::Bottom,
        &PLOT,
        &Fixed,
        &majors,
        None,
        |text, at, _| {
            let text = match text {
                TickText::Plain(s) => s.to_string(),
                TickText::Power(rt) => rt.segments.iter().map(|s| s.text).collect(),
            };
            out.push((at.0, text));
        },
    );
    out
}

#[test]
fn several_segments_tick_boundaries_and_name_each() {
    let axis = axis(0.0, 300.0e6);
    assert_eq!(majors(&axis), [0.0, 200.0e6, 300.0e6]);
    let names: Vec<String> = labels(&axis).into_iter().map(|l| l.1).collect();
    assert_eq!(names, ["chr1", "chr2"]);
    // A view across the boundary keeps naming the segments.
    assert_eq!(majors(&self::axis(150.0e6, 250.0e6)), [200.0e6]);
}

#[test]
fn a_view_inside_one_segment_ticks_positions_in_it() {
    // chr2 from 50.0 to 50.4 Mb: 400 kb in view.
    let start = 200.0e6;
    let axis = axis(start + 50.0e6, start + 50.4e6);
    let majors = majors(&axis);
    assert!(majors.len() >= 3, "{majors:?}");
    let steps: Vec<f64> = majors.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(
        steps.iter().all(|s| (s - steps[0]).abs() < 1e-3),
        "{steps:?}"
    );
    assert!((majors[0] - (start + 50.0e6)).abs() < 1e-3, "{majors:?}");
    let labels = labels(&axis);
    assert!(!labels.is_empty());
    // The first tick names the segment, the rest print the position alone.
    assert_eq!(labels[0].1, "chr2:50.00 Mb");
    for (_, text) in &labels[1..] {
        assert!(text.ends_with(" Mb") && !text.contains(':'), "{text}");
    }
    if labels.len() > 1 {
        let second = 50.0 + steps[0] / 1e6;
        assert_eq!(labels[1].1, format!("{second:.2} Mb"));
    }
    // A label sits on its tick.
    let at = value_to_screen(majors[0], &axis, Side::Bottom, &PLOT).0;
    assert_eq!(labels[0].0, at);
}

#[test]
fn a_close_view_prints_base_pairs() {
    let axis = axis(1_000_000.0, 1_000_080.0);
    let labels = labels(&axis);
    assert_eq!(labels[0].1, "chr1:1,000,000 bp");
    assert!(
        labels[1..].iter().all(|(_, t)| t.ends_with(" bp")),
        "{labels:?}"
    );
}

/// The first label keeps the segment's name on a segment that starts past
/// 3 Gbp, where the drawn coordinate rounds away more than a millionth of
/// a sub-base-pair step.
#[test]
fn the_first_label_keeps_its_name_far_along_the_genome() {
    let mut axis = crate::defaults::axis_options_x();
    axis.genomic = Some(GenomicAxis::new(vec![
        GenomicSegment::new("chr1", 3.1e9),
        GenomicSegment::new("chr2", 1.0e6),
    ]));
    let start = 3.1e9;
    axis.min = start + 123_456.70;
    axis.max = start + 123_456.78;
    axis.label_style.visible = true;
    axis.label_style.label_visible = true;
    let labels = labels(&axis);
    assert!(labels.len() >= 2, "{labels:?}");
    assert!(labels[0].1.starts_with("chr2:123,456.7"), "{labels:?}");
    assert!(
        labels[1..].iter().all(|(_, t)| !t.contains(':')),
        "{labels:?}"
    );
}

/// Inside one segment a genomic axis labels positions, so its labels yield
/// at a corner as a numeric axis' do; over several segments it names them
/// and keeps every name, as a categorical axis does.
#[test]
fn position_labels_yield_at_corners_and_segment_names_do_not() {
    let numeric = crate::defaults::axis_options_x();
    let zoomed = axis(50.0e6, 60.0e6);
    let whole = axis(0.0, 300.0e6);
    // A y axis of positions yields to the x axis.
    assert!(super::line::yields_corner(&zoomed, &Side::Left, &numeric));
    assert!(!super::line::yields_corner(&whole, &Side::Left, &numeric));
    // An x axis of positions yields to a y axis that names segments.
    assert!(super::line::yields_corner(&zoomed, &Side::Bottom, &whole));
    assert!(!super::line::yields_corner(
        &zoomed,
        &Side::Bottom,
        &numeric
    ));
    assert!(!super::line::yields_corner(&whole, &Side::Bottom, &zoomed));
}

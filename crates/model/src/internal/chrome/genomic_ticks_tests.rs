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

/// What the chrome emits: placed texts with their rectangles.
#[derive(Default)]
struct Texts(Vec<(String, RectF)>);

impl crate::sink::Sink for Texts {
    fn text(&mut self, _: Slot, text: &PlacedText<'_>) {
        let shown = match text.text {
            TextRef::Plain { text, .. } => text.to_string(),
            TextRef::Rich(rt) | TextRef::ScaledRich { text: rt, .. } => {
                rt.segments.iter().map(|s| s.text).collect()
            }
        };
        self.0.push((shown, text.rect()));
    }
    fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], _: &StrokeStyle<'_>) {}
    fn rect(
        &mut self,
        _: Slot,
        _: RectF,
        _: Option<crate::Color>,
        _: Option<crate::sink::Border<'_>>,
    ) {
    }
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: crate::Color) {}
    fn path(&mut self, _: Slot, _: &[crate::sink::PathSegment], _: &StrokeStyle<'_>) {}
    fn polygon(
        &mut self,
        _: Slot,
        _: &[[f32; 2]],
        _: Option<crate::Color>,
        _: Option<&StrokeStyle<'_>>,
    ) {
    }
    fn ramp(&mut self, _: Slot, _: RectF, _: &crate::config::ColorBarOptions) {}
}

/// #668: a stacked axis draws each row's segment names on the row's own
/// line, and the left axis names the rows at their values.
#[test]
fn stacked_rows_name_their_segments_on_their_lines() {
    use crate::genomic::GenomicRow;
    let mut config = crate::defaults::config();
    let rows = vec![
        GenomicRow::new("genome B", vec![2, 3]),
        GenomicRow::new("genome A", vec![0, 1]),
    ];
    config.bottom_x.genomic = Some(
        GenomicAxis::new(vec![
            GenomicSegment::new("A1", 200.0),
            GenomicSegment::new("A2", 100.0),
            GenomicSegment::new("B1", 250.0),
            GenomicSegment::new("B2", 50.0),
        ])
        .with_rows(Some(rows.into())),
    );
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 300.0;
    config.left_y.min = -0.5;
    config.left_y.max = 1.5;
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.label_style.visible = true;
        axis.label_style.label_visible = true;
    }
    let plot = data_area_rect(&config.data_area().unwrap());
    let row_y = |r: f64| plot.y + plot.height * (1.5 - r as f32) / 2.0;
    let mut bottom = Texts::default();
    assert!(emit_part_of(
        &config,
        &Element::AxisLabel(Side::Bottom),
        &Fixed,
        &mut bottom,
        1.0
    ));
    let names: Vec<&str> = bottom.0.iter().map(|t| t.0.as_str()).collect();
    assert_eq!(names, ["B1", "B2", "A1", "A2"]);
    for (name, rect) in &bottom.0 {
        // Below its own row's line, in the plot.
        let line = if name.starts_with('B') {
            row_y(0.0)
        } else {
            row_y(1.0)
        };
        assert!(rect.y >= line && rect.y < line + 20.0, "{name}: {rect:?}");
    }
    // B1 is placed in its own row from 0: its middle at 125.
    let b1 = &bottom.0[0].1;
    let mid = plot.x + plot.width * 125.0 / 300.0;
    assert!((b1.x + b1.width / 2.0 - mid).abs() < 1.0, "{b1:?}");
    let mut left = Texts::default();
    emit_part_of(
        &config,
        &Element::AxisLabel(Side::Left),
        &Fixed,
        &mut left,
        1.0,
    );
    let rows: Vec<(&str, f32)> = left
        .0
        .iter()
        .map(|(t, r)| (t.as_str(), r.y + r.height / 2.0))
        .collect();
    assert_eq!(rows.len(), 2, "{rows:?}");
    for (name, y) in rows {
        let at = if name == "genome B" {
            row_y(0.0)
        } else {
            row_y(1.0)
        };
        assert!((y - at).abs() < 1.5, "{name} at {y}, row at {at}");
    }
}

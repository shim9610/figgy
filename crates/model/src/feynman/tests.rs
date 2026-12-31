use super::*;
use crate::annotation::{AxisMap, AxisSpace, PixelSpace};
use crate::config::{Config, PickedDataRef};
use crate::data_config::DataRenderType;
use crate::layout::BreakMap;
use crate::sink::{DrawnPart, Parts};
use crate::text::TextExtents;

struct Fixed;
impl MeasureText for Fixed {
    fn measure_rich(&self, rt: &RichText) -> TextExtents {
        TextExtents {
            width: rt.segments.len() as f32 * 8.0,
            ascent: 10.0,
            descent: 3.0,
        }
    }
}

/// x and y over 0..1 on a 200 × 100 px plot at (0, 0), y up.
fn space() -> PixelSpace {
    let axis = AxisSpace {
        map: AxisMap::Linear { min: 0.0, max: 1.0 },
        inverted: false,
        breaks: BreakMap::IDENTITY,
    };
    let rect = RectF {
        x: 0.0,
        y: 0.0,
        width: 200.0,
        height: 100.0,
    };
    PixelSpace {
        panel: rect,
        plot: rect,
        x: axis,
        y: axis,
    }
}

fn vertex(id: &str, role: VertexRole) -> FeynmanVertex {
    FeynmanVertex::new(id, role)
}

fn line(id: &str, from: &str, to: &str, particle: ParticleLine) -> Propagator {
    Propagator::new(id, from, to, particle)
}

/// Bhabha's s channel: e⁻ e⁺ → γ* → μ⁻ μ⁺.
fn s_channel() -> FeynmanSeries {
    FeynmanSeries {
        vertices: vec![
            vertex("e-", VertexRole::Incoming),
            vertex("e+", VertexRole::Incoming),
            vertex("v1", VertexRole::Internal),
            vertex("v2", VertexRole::Internal),
            vertex("mu-", VertexRole::Outgoing),
            vertex("mu+", VertexRole::Outgoing),
        ],
        propagators: vec![
            line("p1", "e-", "v1", ParticleLine::Fermion),
            line("p2", "v1", "e+", ParticleLine::Fermion),
            line("g", "v1", "v2", ParticleLine::Photon),
            line("p3", "v2", "mu-", ParticleLine::Fermion),
            line("p4", "mu+", "v2", ParticleLine::Fermion),
        ],
        ..crate::defaults::feynman_series()
    }
}

/// The span of a whole path.
fn whole() -> Spans {
    let mut spans = Spans::NONE;
    spans.push(0.0, 1.0);
    spans
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

#[test]
fn the_s_channel_places_its_legs_on_the_edges_and_its_vertices_at_quarters() {
    let positions = s_channel().positions().unwrap();
    assert!(near(positions[0], [0.0, 2.0 / 3.0]), "{:?}", positions[0]);
    assert!(near(positions[1], [0.0, 1.0 / 3.0]), "{:?}", positions[1]);
    assert!(near(positions[2], [0.25, 0.5]), "{:?}", positions[2]);
    assert!(near(positions[3], [0.75, 0.5]), "{:?}", positions[3]);
    assert!(near(positions[4], [1.0, 2.0 / 3.0]), "{:?}", positions[4]);
    assert!(near(positions[5], [1.0, 1.0 / 3.0]), "{:?}", positions[5]);
}

#[test]
fn the_layout_is_deterministic_and_a_commit_writes_only_the_unplaced() {
    let mut diagram = s_channel();
    diagram.vertices[2].at = Some([0.3, 0.9]);
    let first = diagram.positions().unwrap();
    assert_eq!(first, diagram.positions().unwrap(), "bit-identical");
    assert_eq!(first[2], [0.3, 0.9], "a pinned vertex stays");
    assert!(diagram.place_vertices().unwrap());
    for (vertex, p) in diagram.vertices.iter().zip(&first) {
        assert_eq!(vertex.at, Some(*p));
    }
    assert_eq!(
        diagram.positions().unwrap(),
        first,
        "the committed layout draws the same"
    );
    assert!(!diagram.place_vertices().unwrap(), "nothing left to place");
}

#[test]
fn bottom_to_top_puts_the_legs_at_the_bottom_and_the_top() {
    let mut diagram = s_channel();
    diagram.layout.direction = TimeDirection::BottomToTop;
    let positions = diagram.positions().unwrap();
    assert_eq!(positions[0][1], 0.0);
    assert_eq!(positions[4][1], 1.0);
    assert!(near(positions[2], [0.5, 0.25]), "{:?}", positions[2]);
}

/// Whether the open segments `a`–`b` and `c`–`d` cross.
fn cross(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let (d1, d2) = (side(a, b, c), side(a, b, d));
    let (d3, d4) = (side(c, d, a), side(c, d, b));
    d1 * d2 < -1e-12 && d3 * d4 < -1e-12
}

#[test]
fn a_planar_box_diagram_is_drawn_without_crossings() {
    let diagram = FeynmanSeries {
        vertices: vec![
            vertex("in1", VertexRole::Incoming),
            vertex("in2", VertexRole::Incoming),
            vertex("v1", VertexRole::Internal),
            vertex("v2", VertexRole::Internal),
            vertex("v3", VertexRole::Internal),
            vertex("v4", VertexRole::Internal),
            vertex("out1", VertexRole::Outgoing),
            vertex("out2", VertexRole::Outgoing),
        ],
        propagators: vec![
            line("a", "in1", "v1", ParticleLine::Fermion),
            line("b", "in2", "v2", ParticleLine::Fermion),
            line("c", "v1", "v3", ParticleLine::Fermion),
            line("d", "v2", "v4", ParticleLine::Fermion),
            line("e", "v1", "v2", ParticleLine::Photon),
            line("f", "v3", "v4", ParticleLine::Photon),
            line("g", "v3", "out1", ParticleLine::Fermion),
            line("h", "v4", "out2", ParticleLine::Fermion),
        ],
        ..crate::defaults::feynman_series()
    };
    let p = diagram.positions().unwrap();
    let row = |id: &str| diagram.vertex_row(id).unwrap();
    let segments: Vec<([f64; 2], [f64; 2])> = diagram
        .propagators
        .iter()
        .map(|l| (p[row(&l.from)], p[row(&l.to)]))
        .collect();
    for (i, s) in segments.iter().enumerate() {
        for t in &segments[i + 1..] {
            assert!(!cross(s.0, s.1, t.0, t.1), "{s:?} crosses {t:?}");
        }
    }
}

#[test]
fn a_vacuum_bubble_is_placed_on_a_circle() {
    let diagram = FeynmanSeries {
        vertices: vec![
            vertex("a", VertexRole::Internal),
            vertex("b", VertexRole::Internal),
        ],
        propagators: vec![
            line("x", "a", "b", ParticleLine::Fermion),
            line("y", "b", "a", ParticleLine::Fermion),
        ],
        ..crate::defaults::feynman_series()
    };
    let p = diagram.positions().unwrap();
    let distance = ((p[0][0] - p[1][0]).powi(2) + (p[0][1] - p[1][1]).powi(2)).sqrt();
    assert!((distance - 0.5).abs() < 1e-9, "{p:?}");
}

#[test]
fn vertices_that_land_on_one_point_are_spread() {
    let diagram = FeynmanSeries {
        vertices: vec![
            vertex("in", VertexRole::Incoming),
            vertex("a", VertexRole::Internal),
            vertex("b", VertexRole::Internal),
            vertex("out", VertexRole::Outgoing),
        ],
        propagators: vec![
            line("1", "in", "a", ParticleLine::Plain),
            line("2", "a", "out", ParticleLine::Plain),
            line("3", "in", "b", ParticleLine::Plain),
            line("4", "b", "out", ParticleLine::Plain),
        ],
        ..crate::defaults::feynman_series()
    };
    let p = diagram.positions().unwrap();
    assert_eq!(p[1], [0.5, 0.5]);
    assert!(near(p[2], [0.5, 0.6]), "{:?}", p[2]);
}

#[test]
fn validation_refuses_broken_diagrams() {
    assert_eq!(s_channel().validate_rule(), Ok(()));
    let mut duplicate = s_channel();
    duplicate.vertices[1].id = "e-".into();
    assert!(duplicate.validate_rule().is_err());
    let mut dangling = s_channel();
    dangling.propagators[0].to = "nowhere".into();
    assert!(dangling.validate_rule().is_err());
    let mut infinite = s_channel();
    infinite.vertices[0].at = Some([f64::NAN, 0.0]);
    assert!(infinite.validate_rule().is_err());
    let mut bent = s_channel();
    bent.propagators[2].bend = Some(175.0);
    assert!(bent.validate_rule().is_err());
    let mut style = s_channel();
    style.style.wave.wavelength = 0.5;
    assert!(style.validate_rule().is_err());

    let series = SeriesConfig {
        series_id: "d".into(),
        source_id: None,
        label: None,
        x_column: String::new(),
        y_column: String::new(),
        z_column: None,
        x_segment_column: None,
        y_segment_column: None,
        highlight_rows: None,
        draw_order: None,
        pixel_offset: [0.0, 0.0],
        render_type: DataRenderType::Feynman(s_channel()),
    };
    let config = crate::defaults::config();
    assert_eq!(
        config.validate_feynman(std::slice::from_ref(&series)),
        Ok(())
    );
    let mut columns = series.clone();
    columns.x_column = "x".into();
    assert!(config.validate_feynman(&[columns]).is_err());
    let mut categorical = config.clone();
    categorical.bottom_x.categories = Some(vec![crate::config::Category::new("a", "A")].into());
    assert!(
        categorical
            .validate_feynman(std::slice::from_ref(&series))
            .is_err()
    );

    // The owning panel's X axis decides, not the root's (#720): a numeric
    // subplot under a categorical root holds a diagram, and a categorical
    // subplot under a numeric root refuses one.
    let in_subplot = |root: &Config, child: &Config| {
        let mut root = root.clone();
        root.subplots = vec![
            crate::defaults::subplot()
                .with_config(child.clone())
                .with_series(vec!["d".into()]),
        ];
        root
    };
    assert_eq!(
        in_subplot(&categorical, &config).validate_feynman(std::slice::from_ref(&series)),
        Ok(())
    );
    assert_eq!(
        in_subplot(&config, &categorical).validate_feynman(std::slice::from_ref(&series)),
        Err(crate::RuleKind::FeynmanNumericX)
    );
    let mut polar = config.clone();
    polar.set_polar(Some(crate::polar::PolarOptions::new()));
    assert_eq!(
        in_subplot(&polar, &config).validate_feynman(std::slice::from_ref(&series)),
        Ok(())
    );
    assert_eq!(
        in_subplot(&config, &polar).validate_feynman(&[series]),
        Err(crate::RuleKind::FeynmanChart)
    );
}

#[test]
fn the_emit_draws_every_particle_and_marker() {
    let mut diagram = s_channel();
    diagram
        .propagators
        .push(line("glue", "v1", "v2", ParticleLine::Gluon));
    diagram
        .propagators
        .push(line("loop", "v2", "v2", ParticleLine::Scalar));
    diagram.vertices[2].marker = Some(VertexMarker::CircledCross);
    let mut parts = Vec::new();
    diagram
        .emit(
            &space(),
            None,
            &Fixed,
            &mut Parts(&mut |part| parts.push(part)),
        )
        .unwrap();
    let count = |f: fn(&DrawnPart) -> bool| parts.iter().filter(|p| f(p)).count();
    // Four fermions (straight segments) with an arrowhead each, the
    // photon, the gluon, the loop and the circled cross's ring as paths.
    assert_eq!(count(|p| matches!(p, DrawnPart::Triangle(_))), 4);
    assert_eq!(count(|p| matches!(p, DrawnPart::Path { .. })), 4);
    // The cross's two strokes, the four fermion lines; the dot at v2.
    assert_eq!(count(|p| matches!(p, DrawnPart::Segment { .. })), 6);
    assert_eq!(count(|p| matches!(p, DrawnPart::Polygon { .. })), 1);
}

#[test]
fn a_wave_spans_whole_half_periods_from_end_to_end() {
    let base = Base::Line {
        a: [0.0, 50.0],
        b: [100.0, 50.0],
    };
    let mut path = Vec::new();
    wave_path(
        &base,
        Wiggle {
            amplitude: 4.0,
            wavelength: 12.0,
        },
        0.0,
        &whole(),
        false,
        &mut path,
    )
    .unwrap();
    // 100 px / 6 px half periods: 17 half periods, sampled six times each.
    assert_eq!(path.len(), 1 + 17 * WAVE_SAMPLES);
    assert_eq!(path[0], PathSegment::Move((0.0, 50.0)));
    let PathSegment::Cubic(_, _, end) = path[path.len() - 1] else {
        panic!("a cubic");
    };
    assert!(
        (end.0 - 100.0).abs() < 1e-3 && (end.1 - 50.0).abs() < 1e-3,
        "{end:?}"
    );
}

#[test]
fn parallel_lines_fan_and_an_explicit_bend_arcs() {
    let mut diagram = FeynmanSeries {
        vertices: vec![
            vertex("a", VertexRole::Internal),
            vertex("b", VertexRole::Internal),
        ],
        propagators: vec![
            line("x", "a", "b", ParticleLine::Fermion),
            line("y", "b", "a", ParticleLine::Fermion),
        ],
        ..crate::defaults::feynman_series()
    };
    diagram.vertices[0].at = Some([0.25, 0.5]);
    diagram.vertices[1].at = Some([0.75, 0.5]);
    let space = space();
    let placement = diagram.placed(&space, None).unwrap();
    let middle = |index: usize| placement.geometry(index).unwrap().base.point(0.5);
    // The two lines bulge to opposite sides of the chord at y 50 px.
    let (m0, m1) = (middle(0), middle(1));
    assert!((m0[1] - 50.0) * (m1[1] - 50.0) < 0.0, "{m0:?} {m1:?}");
    // A 90-degree bend from left to right bulges up by half the chord.
    drop(placement);
    diagram.propagators.truncate(1);
    diagram.propagators[0].bend = Some(90.0);
    let m = diagram
        .placed(&space, None)
        .unwrap()
        .geometry(0)
        .unwrap()
        .base
        .point(0.5);
    assert!(
        (m[0] - 100.0).abs() < 1e-3 && (m[1] - 0.0).abs() < 1e-3,
        "{m:?}"
    );
}

#[test]
fn any_number_of_parallel_lines_fan_apart_within_the_widest_bend() {
    for count in [2usize, 5, 6, 12, 40] {
        let mut diagram = FeynmanSeries {
            vertices: vec![
                vertex("a", VertexRole::Internal),
                vertex("b", VertexRole::Internal),
            ],
            propagators: (0..count)
                .map(|k| line(&format!("p{k}"), "a", "b", ParticleLine::Photon))
                .collect(),
            ..crate::defaults::feynman_series()
        };
        diagram.vertices[0].at = Some([0.25, 0.5]);
        diagram.vertices[1].at = Some([0.75, 0.5]);
        let space = space();
        let placement = diagram.placed(&space, None).unwrap();
        let mut bulges: Vec<f32> = (0..count)
            .map(|index| {
                let bend = placement.bend(index);
                assert!(bend.abs() <= MAX_BEND, "{count} lines: bend {bend}");
                placement.geometry(index).unwrap().base.point(0.5)[1]
            })
            .collect();
        bulges.sort_by(f32::total_cmp);
        assert!(
            bulges.windows(2).all(|w| w[1] - w[0] > 1e-3),
            "{count} lines overlap: {bulges:?}"
        );
        // Every line draws one bounded path.
        let mut paths = 0usize;
        drop(placement);
        diagram
            .emit(
                &space,
                None,
                &Fixed,
                &mut Parts(&mut |part| {
                    if let DrawnPart::Path { points, .. } = part {
                        // At 170 degrees an arc is about 17 chords long
                        // (100 px here): 6 cubics per 6 px half period.
                        assert!(points.len() < 3 * 17 * 100 + 64, "{} points", points.len());
                        paths += 1;
                    }
                }),
            )
            .unwrap();
        assert_eq!(paths, count);
    }
}

#[test]
fn a_pick_answers_the_part_under_the_cursor() {
    let mut diagram = s_channel();
    diagram.propagators[2].label = Some(RichText::plain("γ", Color::BLACK, 12.0, ""));
    let space = space();
    let placement = diagram.placed(&space, None).unwrap();
    let pick = |at: [f32; 2], reach: f32| diagram.pick(&space, &Fixed, at, reach).unwrap();
    let v1 = placement.px(2).unwrap();
    assert_eq!(pick(v1, 4.0), Some((FeynmanHit::Vertex(2), 0.0)));
    let g = placement.geometry(2).unwrap().base.point(0.3);
    assert_eq!(
        pick(g, 4.0).map(|(hit, _)| hit),
        Some(FeynmanHit::Propagator(2))
    );
    let label = placement
        .label(FeynmanLabelPart::Propagator, 2, &Fixed)
        .unwrap()
        .rect();
    let centre = [label.x + label.width / 2.0, label.y + label.height / 2.0];
    assert_eq!(
        pick(centre, 4.0).map(|(hit, _)| hit),
        Some(FeynmanHit::Label(FeynmanLabelPart::Propagator, 2))
    );
    assert_eq!(pick([199.0, 1.0], 2.0), None);
    // A leg end has no marker: within the pick distance it wins over its
    // own line, on the line and up to that far along it.
    let leg = placement.px(0).unwrap();
    let along = placement.geometry(0).unwrap().base.tangent(0.0);
    for step in [0.0, 2.0, 4.0] {
        let at = add(leg, scale(along, step));
        assert_eq!(
            pick(at, 4.0).map(|(hit, _)| hit),
            Some(FeynmanHit::Vertex(0)),
            "{step} px along"
        );
    }
    // Past the pick distance the line answers.
    let at = add(leg, scale(along, 12.0));
    assert_eq!(
        pick(at, 4.0).map(|(hit, _)| hit),
        Some(FeynmanHit::Propagator(0))
    );
}

#[test]
fn the_first_vertex_drag_commits_the_layout_then_moves_the_vertex() {
    let mut diagram = s_channel();
    let before = diagram.positions().unwrap();
    let space = space();
    assert_eq!(
        diagram.drag_vertex(2, 20.0, -10.0, &space).unwrap(),
        NudgeResult::Moved
    );
    for (i, vertex) in diagram.vertices.iter().enumerate() {
        let at = vertex.at.expect("committed");
        if i == 2 {
            // Through f32 pixels: within a millionth of the axis.
            let want = [before[2][0] + 0.1, before[2][1] + 0.1];
            assert!(
                (at[0] - want[0]).abs() < 1e-6 && (at[1] - want[1]).abs() < 1e-6,
                "{at:?}"
            );
        } else {
            assert_eq!(at, before[i], "vertex {i} stays");
        }
    }
    let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
    assert_eq!(diagram.drag_vertex(9, 1.0, 1.0, &space).unwrap(), reject);
    assert_eq!(
        diagram.drag_vertex(0, f32::NAN, 1.0, &space).unwrap(),
        reject
    );
}

#[test]
fn a_bend_drag_sets_the_arc_through_the_moved_middle() {
    let mut diagram = s_channel();
    diagram.place_vertices().unwrap();
    let space = space();
    // v1 (50, 50) to v2 (150, 50): drag the middle up 50 px, a half circle.
    assert_eq!(
        diagram.drag_bend(2, 0.0, -50.0, &space).unwrap(),
        NudgeResult::Moved
    );
    let bend = diagram.propagators[2].bend.unwrap();
    assert!((bend - 90.0).abs() < 1e-3, "{bend}");
    let mut looped = s_channel();
    looped
        .propagators
        .push(line("l", "v1", "v1", ParticleLine::Photon));
    assert_eq!(
        looped.drag_bend(5, 0.0, -5.0, &space).unwrap(),
        NudgeResult::Rejected(NudgeReject::OutOfBounds)
    );
}

#[test]
fn labels_drag_per_part() {
    let mut diagram = s_channel();
    diagram.propagators[0].momentum = Some(MomentumArrow {
        label: RichText::plain("p", Color::BLACK, 12.0, ""),
        side: MomentumSide::Right,
        reversed: false,
        label_offset: [0.0; 2],
    });
    assert_eq!(
        diagram.drag_label(FeynmanLabelPart::Vertex, 2, 3.0, 4.0),
        NudgeResult::Moved
    );
    assert_eq!(diagram.vertices[2].label_offset, [3.0, 4.0]);
    assert_eq!(
        diagram.drag_label(FeynmanLabelPart::Momentum, 0, 1.0, 1.0),
        NudgeResult::Moved
    );
    assert_eq!(
        diagram.label_offset(FeynmanLabelPart::Momentum, 0),
        Some([1.0, 1.0])
    );
    let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
    assert_eq!(
        diagram.drag_label(FeynmanLabelPart::Momentum, 1, 1.0, 1.0),
        reject
    );
    assert_eq!(
        diagram.drag_label(FeynmanLabelPart::Vertex, 0, 5000.0, 0.0),
        reject
    );
}

fn series(id: &str, diagram: FeynmanSeries) -> SeriesConfig {
    SeriesConfig {
        series_id: id.into(),
        source_id: None,
        label: None,
        x_column: String::new(),
        y_column: String::new(),
        z_column: None,
        x_segment_column: None,
        y_segment_column: None,
        highlight_rows: None,
        draw_order: None,
        pixel_offset: [0.0, 0.0],
        render_type: DataRenderType::Feynman(diagram),
    }
}

#[test]
fn step_selection_walks_the_rows_and_the_series() {
    let list = [series("a", s_channel()), series("b", s_channel())];
    let mut config: Config = crate::defaults::config();
    config.picked_data = Some(crate::config::DataSelectionsConfig {
        refs: vec![PickedDataRef::FeynmanVertex {
            source_id: None,
            series_id: "a".into(),
            vertex_index: 1,
        }],
        ..crate::defaults::data_selections_config()
    });
    let none = |_: &str| None;
    assert_eq!(config.step_selection(&list, 2, 0, none), Ok(true));
    let selected = |c: &Config| c.picked_data.as_ref().unwrap().refs[0].clone();
    assert_eq!(
        selected(&config),
        PickedDataRef::FeynmanVertex {
            source_id: None,
            series_id: "a".into(),
            vertex_index: 3,
        }
    );
    assert_eq!(config.step_selection(&list, 99, 1, none), Ok(true));
    assert_eq!(
        selected(&config),
        PickedDataRef::FeynmanVertex {
            source_id: None,
            series_id: "b".into(),
            vertex_index: 5,
        }
    );
    config.picked_data.as_mut().unwrap().refs[0] = PickedDataRef::FeynmanPropagator {
        source_id: None,
        series_id: "b".into(),
        propagator_index: 4,
    };
    assert_eq!(config.step_selection(&list, -1, -1, none), Ok(true));
    assert_eq!(
        selected(&config),
        PickedDataRef::FeynmanPropagator {
            source_id: None,
            series_id: "a".into(),
            propagator_index: 3,
        }
    );
    config.picked_data.as_mut().unwrap().refs[0] = PickedDataRef::FeynmanLabel {
        source_id: None,
        series_id: "a".into(),
        part: FeynmanLabelPart::Vertex,
        index: 0,
    };
    assert_eq!(config.step_selection(&list, 1, 0, none), Ok(false));
}

#[cfg(feature = "serde")]
#[test]
fn a_document_round_trips_with_its_defaults_omitted() {
    let mut diagram = s_channel();
    diagram.vertices[2].at = Some([0.25, 0.5]);
    diagram.propagators[2].bend = Some(20.0);
    let json = serde_json::to_string(&series("d", diagram.clone())).unwrap();
    assert!(!json.contains("\"style\""), "{json}");
    assert!(!json.contains("\"layout\""), "{json}");
    assert!(!json.contains("\"Internal\""), "{json}");
    assert!(json.contains("\"at\":[0.25,0.5]"), "{json}");
    let back: SeriesConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(back.render_type.feynman(), Some(&diagram));
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
    let selection = PickedDataRef::FeynmanLabel {
        source_id: None,
        series_id: "d".into(),
        part: FeynmanLabelPart::Momentum,
        index: 2,
    };
    let json = serde_json::to_string(&selection).unwrap();
    assert_eq!(
        json,
        r#"{"kind":"feynman_label","series_id":"d","part":"momentum","index":2}"#
    );
    assert_eq!(
        serde_json::from_str::<PickedDataRef>(&json).unwrap(),
        selection
    );
}

#[cfg(feature = "serde")]
#[test]
fn the_label_scale_round_trips_and_defaults_when_omitted() {
    assert_eq!(crate::defaults::feynman_style().label_scale, 1.5);
    // A style other than the default writes the scale only when it differs.
    let mut diagram = s_channel();
    diagram.style.width = 3.0;
    let json = serde_json::to_string(&diagram).unwrap();
    assert!(json.contains("\"style\""), "{json}");
    assert!(!json.contains("label_scale"), "{json}");
    let back: FeynmanSeries = serde_json::from_str(&json).unwrap();
    assert_eq!(back, diagram);
    diagram.style.label_scale = 2.0;
    let json = serde_json::to_string(&diagram).unwrap();
    assert!(json.contains("\"label_scale\":2.0"), "{json}");
    let back: FeynmanSeries = serde_json::from_str(&json).unwrap();
    assert_eq!(back, diagram);
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
    // A style written before the field existed reads the default scale,
    // and a document without a style reads the whole default style.
    let older = r#"{"vertices":[],"propagators":[],"style":{"color":{"r":0.0,"g":0.0,"b":0.0,"a":1.0},"width":1.5,"wave":{"amplitude":4.0,"wavelength":12.0},"coil":{"amplitude":5.0,"wavelength":9.0},"head_length":9.0,"head_width":7.0,"dot_radius":3.0,"loop_radius":18.0,"fan_step":90.0,"picked":{"color":{"r":0.0,"g":0.0,"b":0.0,"a":1.0},"width_extra_px":2.0}}}"#;
    let older: FeynmanSeries = serde_json::from_str(older).unwrap();
    assert_eq!(older.style.label_scale, 1.5);
    assert_eq!(older.style.width, 1.5);
    let bare: FeynmanSeries = serde_json::from_str(r#"{"vertices":[],"propagators":[]}"#).unwrap();
    assert_eq!(bare.style, crate::defaults::feynman_style());
}

#[test]
fn the_label_scale_is_validated() {
    for scale in [0.25, 1.0, 4.0] {
        let mut diagram = s_channel();
        diagram.style.label_scale = scale;
        assert_eq!(diagram.validate_rule(), Ok(()), "{scale}");
    }
    for scale in [0.2, 4.5, f32::NAN, f32::INFINITY] {
        let mut diagram = s_channel();
        diagram.style.label_scale = scale;
        assert_eq!(
            diagram.validate_rule(),
            Err(crate::RuleKind::FeynmanSizes),
            "{scale}"
        );
    }
}

/// Every text a sink receives: its rect, its rich text's stored size and
/// the factor it is drawn at.
#[derive(Default)]
struct Texts(Vec<(RectF, f32, f32)>);
impl Sink for Texts {
    fn text(&mut self, _: Slot, text: &PlacedText<'_>) {
        let (rich, scale) = text.text.rich().expect("a Feynman label is rich text");
        self.0.push((text.rect(), rich.font_size, scale));
    }
    fn stroke(&mut self, _: Slot, _: [f32; 2], _: [f32; 2], _: &StrokeStyle<'_>) {}
    fn rect(&mut self, _: Slot, _: RectF, _: Option<Color>, _: Option<crate::sink::Border<'_>>) {}
    fn triangle(&mut self, _: Slot, _: [[f32; 2]; 3], _: Color) {}
    fn path(&mut self, _: Slot, _: &[PathSegment], _: &StrokeStyle<'_>) {}
    fn polygon(&mut self, _: Slot, _: &[[f32; 2]], _: Option<Color>, _: Option<&StrokeStyle<'_>>) {}
    fn ramp(&mut self, _: Slot, _: RectF, _: &crate::config::ColorBarOptions) {}
}

#[test]
fn labels_are_measured_drawn_and_picked_at_the_label_scale() {
    let mut diagram = s_channel();
    diagram.propagators[2].label = Some(RichText::plain("γ", Color::BLACK, 12.0, ""));
    diagram.vertices[0].label = Some(RichText::plain("e", Color::BLACK, 12.0, ""));
    let space = space();
    let drawn = |diagram: &FeynmanSeries| {
        let mut texts = Texts::default();
        diagram.emit(&space, None, &Fixed, &mut texts).unwrap();
        texts.0
    };
    diagram.style.label_scale = 1.0;
    let plain = drawn(&diagram);
    diagram.style.label_scale = 2.0;
    let scaled = drawn(&diagram);
    assert_eq!(plain.len(), 2);
    assert_eq!(scaled.len(), 2);
    for ((one, size_one, factor_one), (two, size_two, factor_two)) in plain.iter().zip(&scaled) {
        // The stored text keeps its size; the sink is told the factor and
        // the placed extents are the scaled ones.
        assert_eq!((*size_one, *factor_one), (12.0, 1.0));
        assert_eq!((*size_two, *factor_two), (12.0, 2.0));
        assert_eq!(two.width, 2.0 * one.width);
        assert_eq!(two.height, 2.0 * one.height);
    }
    // The label's rect is the one the pick, the bounds and the picked box
    // use: a point inside the scaled block but outside the unscaled one
    // picks the label.
    let placement = diagram.placed(&space, None).unwrap();
    let label = placement
        .label(FeynmanLabelPart::Propagator, 2, &Fixed)
        .unwrap();
    let rect = label.rect();
    assert_eq!(rect, scaled[0].0);
    assert!(matches!(label.text, TextRef::ScaledRich { scale: 2.0, .. }));
    // The far corner from the line: the unscaled block, placed the same
    // way, ends half the scaled block's size short of it.
    let corner = [rect.x + rect.width - 1.0, rect.y + 1.0];
    assert_eq!(
        diagram
            .pick(&space, &Fixed, corner, 0.0)
            .unwrap()
            .map(|(hit, _)| hit),
        Some(FeynmanHit::Label(FeynmanLabelPart::Propagator, 2))
    );
    diagram.style.label_scale = 1.0;
    assert!(
        diagram
            .pick(&space, &Fixed, corner, 0.0)
            .unwrap()
            .is_none_or(|(hit, _)| hit != FeynmanHit::Label(FeynmanLabelPart::Propagator, 2)),
        "the unscaled label does not reach the corner"
    );
    // A picked label is boxed around its scaled block.
    diagram.style.label_scale = 2.0;
    let hit = FeynmanHit::Label(FeynmanLabelPart::Propagator, 2);
    let mut boxes = Vec::new();
    diagram
        .emit(
            &space,
            Some(hit),
            &Fixed,
            &mut Parts(&mut |part| {
                if let DrawnPart::Polygon { points, .. } = part {
                    boxes.push(points);
                }
            }),
        )
        .unwrap();
    let outline = boxes.last().expect("the picked label is boxed");
    assert_eq!(outline[0], [rect.x - LABEL_BOX_GAP, rect.y - LABEL_BOX_GAP]);
    assert_eq!(
        outline[2],
        [
            rect.x + rect.width + LABEL_BOX_GAP,
            rect.y + rect.height + LABEL_BOX_GAP
        ]
    );
}

/// x and y over `min..min + span` on a 200 × 100 px plot at (0, 0).
fn zoomed(min: [f64; 2], span: f64) -> PixelSpace {
    let axis = |min: f64| AxisSpace {
        map: AxisMap::Linear {
            min,
            max: min + span,
        },
        inverted: false,
        breaks: BreakMap::IDENTITY,
    };
    let rect = RectF {
        x: 0.0,
        y: 0.0,
        width: 200.0,
        height: 100.0,
    };
    PixelSpace {
        panel: rect,
        plot: rect,
        x: axis(min[0]),
        y: axis(min[1]),
    }
}

/// One line of each kind, each between its own two vertices from `x0` to
/// `x1`, `dy` apart in y from `y`; the gluon and the scalar slightly bent,
/// so they still cross the middle of a zoomed view.
fn every_particle_between(x0: f64, x1: f64, y: f64, dy: f64) -> FeynmanSeries {
    let particles = [
        ParticleLine::Photon,
        ParticleLine::Gluon,
        ParticleLine::Scalar,
        ParticleLine::Graviton,
        ParticleLine::DoubleLine,
        ParticleLine::Fermion,
    ];
    let mut diagram = crate::defaults::feynman_series();
    for (k, particle) in particles.into_iter().enumerate() {
        let (a, b) = (format!("a{k}"), format!("b{k}"));
        let y = y + dy * k as f64;
        diagram.vertices.push(FeynmanVertex {
            at: Some([x0, y]),
            ..vertex(&a, VertexRole::Internal)
        });
        diagram.vertices.push(FeynmanVertex {
            at: Some([x1, y]),
            ..vertex(&b, VertexRole::Internal)
        });
        diagram
            .propagators
            .push(line(&format!("p{k}"), &a, &b, particle));
    }
    diagram.propagators[1].bend = Some(1e-5);
    diagram.propagators[2].bend = Some(-1e-5);
    diagram
}

/// The path segments and parts an emit writes.
fn emitted(diagram: &FeynmanSeries, space: &PixelSpace) -> (usize, usize) {
    let (mut segments, mut parts) = (0usize, 0usize);
    diagram
        .emit(
            space,
            None,
            &Fixed,
            &mut Parts(&mut |part| {
                parts += 1;
                if let DrawnPart::Path { points, .. } = part {
                    segments += points.len();
                }
            }),
        )
        .unwrap();
    (segments, parts)
}

// The class "work that grows with a line's length on screen": a wave, a
// coil, a dashed line and an arc sampled or measured along their whole
// length. Each is now clipped to the plot first, so zooming in a million
// times draws and picks with the work of an ordinary view.
#[test]
fn zooming_in_a_million_times_draws_and_picks_with_bounded_work() {
    let (ordinary, _) = emitted(&every_particle_between(0.2, 0.8, 0.2, 0.1), &space());
    // A millionth of the axis about the middle: the lines run about 1.2e8
    // px across a 200 px plot, 10 px apart.
    let mut diagram = every_particle_between(0.2, 0.8, 0.5 - 2.5e-7, 1e-7);
    // A coil of 4 px reaches 9.3 px from its line, short of the photon 10 px
    // below it, so each line picks on its own path.
    diagram.style.coil.amplitude = 4.0;
    let space = zoomed([0.5 - 5e-7, 0.5 - 5e-7], 1e-6);
    let (segments, parts) = emitted(&diagram, &space);
    assert!(parts > 0, "something is drawn");
    assert!(
        segments <= 4 * ordinary.max(1000),
        "{segments} path points zoomed in, {ordinary} in the ordinary view"
    );
    let started = std::time::Instant::now();
    // Each line picks where it crosses the plot: the photon 25 px below the
    // middle, the fermion 25 px above it (y up, 10 px apart).
    for (k, y) in [(0usize, 75.0f32), (5, 25.0)] {
        let hit = diagram.pick(&space, &Fixed, [100.0, y], 4.0).unwrap();
        assert_eq!(
            hit.map(|(hit, _)| hit),
            Some(FeynmanHit::Propagator(k)),
            "line {k}"
        );
    }
    assert!(
        started.elapsed().as_secs_f64() < 1.0,
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_line_of_no_finite_length_draws_nothing_and_does_not_panic() {
    // The far end lies past f32's range on screen: its length is infinite.
    let diagram = every_particle_between(0.5, 1e37, 0.5, 0.1);
    let (segments, _) = emitted(&diagram, &space());
    assert!(segments < 100_000, "{segments}");
    assert!(diagram.pick(&space(), &Fixed, [100.0, 50.0], 4.0).is_ok());
}

#[test]
fn thousands_of_parallel_lines_each_take_their_own_arc() {
    // An even count puts the two middle lines at the smallest bends: they
    // must still part, however small.
    for count in [2_970usize, 5_000] {
        let mut diagram = FeynmanSeries {
            vertices: vec![
                vertex("a", VertexRole::Internal),
                vertex("b", VertexRole::Internal),
            ],
            propagators: (0..count)
                .map(|k| line(&format!("p{k}"), "a", "b", ParticleLine::Plain))
                .collect(),
            ..crate::defaults::feynman_series()
        };
        diagram.vertices[0].at = Some([0.25, 0.5]);
        diagram.vertices[1].at = Some([0.75, 0.5]);
        let space = space();
        let placed = diagram.placed(&space, None).unwrap();
        let mut bulges: Vec<f64> = (0..count)
            .map(|index| {
                let geometry = placed.geometry(index).unwrap();
                assert!(
                    matches!(geometry.base, Base::Bow { .. }),
                    "{count}: {index} bends"
                );
                // The bulge in the chord frame, in f64: y is down on screen.
                let Base::Bow { a, b, half } = geometry.base else {
                    unreachable!()
                };
                let c = f64::from(len(sub(b, a)));
                let (_, y) = Base::bow_xy(f64::from(half), 0.5);
                c * y
            })
            .collect();
        bulges.sort_by(f64::total_cmp);
        assert!(
            bulges.windows(2).all(|w| w[1] > w[0]),
            "{count} lines: two share an arc"
        );
    }
}

// The class "a vertex's pick reach beating lines": the reach is the
// request's pick distance, and it beats only the vertex's own lines.
#[test]
fn a_short_line_and_a_line_near_another_vertex_still_pick() {
    let mut diagram = FeynmanSeries {
        vertices: vec![
            vertex("a", VertexRole::Internal),
            vertex("b", VertexRole::Internal),
            vertex("c", VertexRole::Internal),
            vertex("d", VertexRole::Internal),
        ],
        propagators: vec![
            // 12 px between dots of radius 3.
            line("short", "a", "b", ParticleLine::Plain),
            // Passes 5 px under the unrelated vertex c, 2 px past its dot.
            line("long", "d", "c", ParticleLine::Plain),
        ],
        ..crate::defaults::feynman_series()
    };
    diagram.vertices[0].at = Some([0.5, 0.8]);
    diagram.vertices[1].at = Some([0.56, 0.8]);
    diagram.vertices[2].at = Some([0.5, 0.35]);
    diagram.vertices[3].at = Some([0.1, 0.3]);
    diagram.propagators[1].to = "c".into();
    // Re-aim the long line past c: from d to a point beyond c, 3 px low.
    diagram.vertices.push(vertex("e", VertexRole::Internal));
    diagram.vertices[4].at = Some([0.9, 0.3]);
    diagram.propagators[1].to = "e".into();
    let space = space();
    let placed = diagram.placed(&space, None).unwrap();
    let pick = |at: [f32; 2]| {
        diagram
            .pick(&space, &Fixed, at, 4.0)
            .unwrap()
            .map(|(hit, _)| hit)
    };
    let middle = placed.geometry(0).unwrap().base.point(0.5);
    assert_eq!(
        pick(middle),
        Some(FeynmanHit::Propagator(0)),
        "the short line's middle"
    );
    let under_c = add(placed.px(2).unwrap(), [0.0, 5.0]);
    assert_eq!(
        pick(under_c),
        Some(FeynmanHit::Propagator(1)),
        "the line under c"
    );
    assert_eq!(
        pick(placed.px(2).unwrap()),
        Some(FeynmanHit::Vertex(2)),
        "c itself"
    );
}

// The class "a numerical setting that depends on the data's magnitude":
// the solver works in frame units.
#[test]
fn the_layout_solves_at_any_magnitude_and_on_long_ladders() {
    for magnitude in [1e-200, 1e-6, 1.0, 1e6, 1e200] {
        let mut diagram = s_channel();
        diagram.vertices[0].at = Some([0.0, magnitude]);
        diagram.vertices[4].at = Some([4.0 * magnitude, magnitude]);
        let p = diagram.positions().unwrap();
        assert!(
            p.iter().all(|q| q[0].is_finite() && q[1].is_finite()),
            "{magnitude}: {p:?}"
        );
        // v1 sits at the mean of its neighbours e-, e+ and v2.
        let mean = [
            (p[0][0] + p[1][0] + p[3][0]) / 3.0,
            (p[0][1] + p[1][1] + p[3][1]) / 3.0,
        ];
        let scale = magnitude * 4.0;
        assert!(
            ((p[2][0] - mean[0]) / scale).abs() < 1e-9
                && ((p[2][1] - mean[1]) / scale).abs() < 1e-9,
            "{magnitude}: {:?} vs {mean:?}",
            p[2]
        );
    }
    // Long ladders: the stall rule does not stop a valid solve.
    for rungs in [10usize, 100, 1_000, 3_000] {
        let mut diagram = crate::defaults::feynman_series();
        for (id, role) in [
            ("ia", VertexRole::Incoming),
            ("ib", VertexRole::Incoming),
            ("oa", VertexRole::Outgoing),
            ("ob", VertexRole::Outgoing),
        ] {
            diagram.vertices.push(vertex(id, role));
        }
        for k in 0..rungs {
            diagram
                .vertices
                .push(vertex(&format!("a{k}"), VertexRole::Internal));
            diagram
                .vertices
                .push(vertex(&format!("b{k}"), VertexRole::Internal));
            diagram.propagators.push(line(
                &format!("r{k}"),
                &format!("a{k}"),
                &format!("b{k}"),
                ParticleLine::Plain,
            ));
            if k > 0 {
                for rail in ["a", "b"] {
                    diagram.propagators.push(line(
                        &format!("{rail}{k}-"),
                        &format!("{rail}{}", k - 1),
                        &format!("{rail}{k}"),
                        ParticleLine::Plain,
                    ));
                }
            }
        }
        let last = rungs - 1;
        for (id, from, to) in [
            ("la", "ia".to_string(), "a0".to_string()),
            ("lb", "ib".to_string(), "b0".to_string()),
            ("ra", format!("a{last}"), "oa".to_string()),
            ("rb", format!("b{last}"), "ob".to_string()),
        ] {
            diagram
                .propagators
                .push(line(id, &from, &to, ParticleLine::Plain));
        }
        assert!(diagram.positions().is_ok(), "{rungs} rungs");
    }
}

#[test]
fn a_feynman_label_moves_by_part_and_row_not_by_a_value_label_index() {
    // D7: a label is named by its list and its row, so adding a vertex
    // never renames a propagator's label. The value-label drag, which
    // takes one index, refuses the series; the native drag is drag_label.
    let mut s = series("d", s_channel());
    let reject = NudgeResult::Rejected(NudgeReject::OutOfBounds);
    assert_eq!(s.drag_value_label(0, 6, 1.0, 1.0), reject);
    let diagram = s.render_type.feynman_mut().unwrap();
    assert_eq!(
        diagram.drag_label(FeynmanLabelPart::Propagator, 2, 3.0, 4.0),
        NudgeResult::Moved
    );
    diagram.vertices.push(vertex("extra", VertexRole::Internal));
    assert_eq!(
        diagram.label_offset(FeynmanLabelPart::Propagator, 2),
        Some([3.0, 4.0]),
        "a new vertex leaves the propagator label's identity"
    );
}

// SPAN_SLOTS (#234, item 13): straight lines and arcs of every bend,
// crossing, grazing, entering, leaving and missing a plot, at every
// direction and every scale from a pixel to a billion pixels long. Each
// path's spans fit the slots without the widening fallback
// (`Spans::overflowed`), and no path has more than the five visible pieces
// a circle can make in a rectangle.
#[test]
fn spans_never_overflow_for_lines_and_arcs_crossing_a_plot() {
    let plot = RectF {
        x: 0.0,
        y: 0.0,
        width: 200.0,
        height: 100.0,
    };
    let mut paths = 0usize;
    let mut most = 0usize;
    let centres = [
        [100.0f32, 50.0],
        [0.0, 0.0],
        [200.0, 100.0],
        [-30.0, 50.0],
        [100.0, 140.0],
    ];
    for centre in centres {
        for scale in [1.0f32, 30.0, 300.0, 3e4, 3e6, 1e9] {
            for k in 0..24 {
                let angle = k as f32 * std::f32::consts::TAU / 24.0;
                let d = [scale * angle.cos(), scale * angle.sin()];
                let (a, b) = (sub(centre, d), add(centre, scale_v(d, 0.7)));
                for half in [0.0f32, 1e-9, 1e-4, 0.05, 0.4, 1.0, 1.6, 2.3, 2.96] {
                    for sign in [1.0f32, -1.0] {
                        let base = if half == 0.0 {
                            Base::Line { a, b }
                        } else {
                            Base::Bow {
                                a,
                                b,
                                half: sign * half,
                            }
                        };
                        let spans = base.spans_within(plot);
                        assert!(!spans.overflowed, "{base:?}");
                        most = most.max(spans.iter().count());
                        paths += 1;
                    }
                }
            }
        }
    }
    // Loops of every size about every place.
    for centre in centres {
        for radius in [0.5f32, 18.0, 90.0, 500.0] {
            let spans = Base::Ring {
                centre,
                radius,
                start: 0.3,
            }
            .spans_within(plot);
            assert!(!spans.overflowed);
            most = most.max(spans.iter().count());
            paths += 1;
        }
    }
    assert!(most <= 5, "{most} spans in one path");
    assert!(paths > 10_000, "{paths} paths");
}

fn scale_v(a: [f32; 2], s: f32) -> [f32; 2] {
    [a[0] * s, a[1] * s]
}

/// A measure whose extents grow with the text's size, as a face's do.
struct Sized;
impl MeasureText for Sized {
    fn measure_rich(&self, rt: &RichText) -> TextExtents {
        TextExtents {
            width: rt.segments.len() as f32 * 0.6 * rt.font_size,
            ascent: 0.8 * rt.font_size,
            descent: 0.3 * rt.font_size,
        }
    }
}

/// x and y over 0..1 on a 400 × 400 px plot at (0, 0), y up.
fn square() -> PixelSpace {
    let axis = AxisSpace {
        map: AxisMap::Linear { min: 0.0, max: 1.0 },
        inverted: false,
        breaks: BreakMap::IDENTITY,
    };
    let rect = RectF {
        x: 0.0,
        y: 0.0,
        width: 400.0,
        height: 400.0,
    };
    PixelSpace {
        panel: rect,
        plot: rect,
        x: axis,
        y: axis,
    }
}

/// #411: an external vertex's label box clears its leg's ink and marker
/// by the label gap, for every label size and leg slope and for a straight
/// and a wavy leg; it moves out only as far as that takes; it picks where
/// it is drawn; and a host's offset still moves it from there.
#[test]
fn external_labels_clear_their_legs_at_any_size_and_slope() {
    let space = square();
    for particle in [ParticleLine::Fermion, ParticleLine::Photon] {
        for degrees in (0..360).step_by(15) {
            for size in [8.0f32, 12.0, 25.0, 40.0] {
                let angle = (degrees as f64).to_radians();
                let mut diagram = FeynmanSeries {
                    vertices: vec![
                        FeynmanVertex {
                            at: Some([0.5, 0.5]),
                            ..vertex("v", VertexRole::Internal)
                        },
                        FeynmanVertex {
                            at: Some([0.5 + 0.3 * angle.cos(), 0.5 + 0.3 * angle.sin()]),
                            label: Some(RichText::plain("μ⁺", Color::BLACK, size, "")),
                            ..vertex("x", VertexRole::Outgoing)
                        },
                    ],
                    propagators: vec![line("p", "v", "x", particle)],
                    ..crate::defaults::feynman_series()
                };
                let case = format!("{particle:?} {degrees}° {size} px");
                let placed = diagram.placed(&space, None).unwrap();
                let label = placed
                    .label(FeynmanLabelPart::Vertex, 1, &Sized)
                    .expect("drawn");
                let rect = label.rect();
                let centre = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
                let half = [rect.width / 2.0, rect.height / 2.0];
                let (v, x) = (placed.px(0).unwrap(), placed.px(1).unwrap());
                let need = placed.envelope(0).max(placed.marker_radius(1)) + LABEL_GAP;
                let gap = box_segment_distance(centre, half, v, x);
                assert!(gap >= need - 0.01, "{case}: {gap} < {need}");
                // Moved no further than it takes: the box is at its
                // default place (half its size beyond the marker and the
                // gap, along the outward direction), or the gap is met to
                // a fraction of a pixel.
                let out = placed.outward(1);
                let reach = placed.marker_radius(1) + LABEL_GAP;
                let default = [
                    x[0] + out[0] * (reach + half[0]),
                    x[1] + out[1] * (reach + half[1]),
                ];
                let at_default =
                    (centre[0] - default[0]).abs() < 1e-3 && (centre[1] - default[1]).abs() < 1e-3;
                assert!(
                    at_default || gap < need + 0.1,
                    "{case}: pushed further than it takes ({gap} for {need})"
                );
                drop(placed);
                // The pick hits the label where it is drawn.
                assert_eq!(
                    diagram
                        .pick(&space, &Sized, centre, 0.0)
                        .unwrap()
                        .map(|(hit, _)| hit),
                    Some(FeynmanHit::Label(FeynmanLabelPart::Vertex, 1)),
                    "{case}"
                );
                // A drag adds to the cleared place.
                diagram.drag_label(FeynmanLabelPart::Vertex, 1, 7.0, -5.0);
                let placed = diagram.placed(&space, None).unwrap();
                let moved = placed
                    .label(FeynmanLabelPart::Vertex, 1, &Sized)
                    .unwrap()
                    .rect();
                assert!((moved.x - rect.x - 7.0).abs() < 1e-3, "{case}");
                assert!((moved.y - rect.y + 5.0).abs() < 1e-3, "{case}");
            }
        }
    }
}

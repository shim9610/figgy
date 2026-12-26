//! Docked tracks (#647): frames derived from the parent's plot, stacking,
//! the parent's decorations moved past them, and the dock rules.

use crate::config::{Category, Config};
use crate::layer::{CellRef, DockSide, Subplot, TrackDock};
use crate::layout::ChartArea;
use crate::layout::{Rect, Side};

fn categories(n: usize) -> Option<std::sync::Arc<[Category]>> {
    Some(
        (0..n)
            .map(|i| Category::new(format!("g{i}"), format!("Gene {i}")))
            .collect(),
    )
}

/// An 800x600 heatmap-like parent with categorical axes.
fn parent() -> Config {
    let mut cfg = crate::defaults::config();
    cfg.chart_area = ChartArea(Rect {
        x: 200,
        y: 150,
        width: 800,
        height: 600,
    });
    cfg.bottom_x.categories = categories(12);
    cfg.left_y.categories = categories(30);
    cfg
}

fn track(side: DockSide, thickness: f32) -> Subplot {
    let mut chart = crate::defaults::config();
    // A strip: no axes or labels of its own on the shared side.
    for axis in [
        &mut chart.top_x,
        &mut chart.bottom_x,
        &mut chart.left_y,
        &mut chart.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.major_tick_length = 0.0;
    }
    chart.chart_title.top_margin = 0.0;
    Subplot::docked(chart, CellRef::Parent, side, thickness)
}

fn plot_of(cfg: &Config, index: usize) -> Rect {
    cfg.subplot_config(index)
        .expect("subplot")
        .data_area()
        .expect("track plot")
        .0
}

#[test]
fn tracks_on_every_side_span_the_parent_plot_and_stack_outward() {
    let mut cfg = parent();
    cfg.subplots.push(track(DockSide::Right, 12.0));
    cfg.subplots
        .push(track(DockSide::Right, 20.0).with_dock(Some(
            TrackDock::new(CellRef::Parent, DockSide::Right, 20.0).with_gap(3.0),
        )));
    cfg.subplots.push(track(DockSide::Left, 16.0));
    cfg.subplots.push(track(DockSide::Top, 10.0));
    cfg.subplots.push(track(DockSide::Bottom, 14.0));
    assert_eq!(cfg.validate_subplots(), Ok(()));
    cfg.place_docked_tracks();
    let p = cfg.data_area().unwrap().0;
    let right = p.x + p.width;
    let bottom = p.y + p.height;
    assert_eq!(
        plot_of(&cfg, 0),
        Rect {
            x: right,
            y: p.y,
            width: 12,
            height: p.height
        }
    );
    assert_eq!(
        plot_of(&cfg, 1),
        Rect {
            x: right + 12 + 3,
            y: p.y,
            width: 20,
            height: p.height
        }
    );
    assert_eq!(
        plot_of(&cfg, 2),
        Rect {
            x: p.x - 16,
            y: p.y,
            width: 16,
            height: p.height
        }
    );
    assert_eq!(
        plot_of(&cfg, 3),
        Rect {
            x: p.x,
            y: p.y - 10,
            width: p.width,
            height: 10
        }
    );
    assert_eq!(
        plot_of(&cfg, 4),
        Rect {
            x: p.x,
            y: bottom,
            width: p.width,
            height: 14
        }
    );
    // Placing again changes nothing.
    let placed = cfg.clone();
    cfg.place_docked_tracks();
    assert_eq!(cfg, placed);
    assert_eq!(cfg.docked_extent(CellRef::Parent, DockSide::Right), 35.0);
}

#[test]
fn a_track_with_margins_of_its_own_keeps_its_plot_on_the_parent_edge() {
    let mut cfg = parent();
    let mut strip = track(DockSide::Top, 18.0);
    // A track label on its left (its own categorical y axis) and fractional
    // margins.
    strip.config.left_y.out_margin = 47.5;
    strip.config.left_y.major_tick_length = 4.25;
    strip.config.right_y.out_margin = 3.3;
    strip.config.chart_title.top_margin = 2.6;
    cfg.subplots.push(strip);
    cfg.place_docked_tracks();
    let p = cfg.data_area().unwrap().0;
    assert_eq!(
        plot_of(&cfg, 0),
        Rect {
            x: p.x,
            y: p.y - 18,
            width: p.width,
            height: 18
        }
    );
}

#[test]
fn tracks_follow_the_parent_plot_when_it_moves() {
    let mut cfg = parent();
    cfg.subplots.push(track(DockSide::Left, 16.0));
    cfg.subplots.push(track(DockSide::Top, 10.0));
    cfg.place_docked_tracks();
    let before = cfg.clone();
    cfg.chart_area.0.x += 37;
    cfg.chart_area.0.height -= 50;
    cfg.left_y.out_margin += 9.0;
    cfg.follow_parent_areas(&before, None);
    let p = cfg.data_area().unwrap().0;
    assert_eq!(plot_of(&cfg, 0).x + 16, p.x);
    assert_eq!(plot_of(&cfg, 0).height, p.height);
    assert_eq!(plot_of(&cfg, 1).width, p.width);
    assert_eq!(plot_of(&cfg, 1).y + 10, p.y);
    // A link sync places them too: a host that only wrote the dock sees
    // the track placed by the next call that takes the document.
    cfg.subplots[0].dock = Some(TrackDock::new(CellRef::Parent, DockSide::Left, 40.0));
    cfg.sync_subplot_links(None);
    assert_eq!(plot_of(&cfg, 0).x + 40, p.x);
}

/// A track that would start past the document's top or left edge shifts
/// every chart area by the overshoot, as a dragged frame does: the layout
/// keeps its shape in non-negative coordinates, and the track is placed.
#[test]
fn a_track_past_the_top_left_edge_shifts_the_document() {
    let mut cfg = parent();
    cfg.chart_area.0.x = 0;
    cfg.chart_area.0.y = 0;
    cfg.left_y.out_margin = 18.0;
    cfg.top_x.out_margin = 10.0;
    cfg.chart_title.top_margin = 0.0;
    cfg.chart_title.visible = false;
    cfg.subplots.push(track(DockSide::Left, 40.0));
    cfg.subplots.push(track(DockSide::Top, 30.0).with_dock(Some(
        TrackDock::new(CellRef::Parent, DockSide::Top, 30.0).with_gap(4.0),
    )));
    let plot_before = cfg.data_area().unwrap().0;
    cfg.place_docked_tracks();
    let p = cfg.data_area().unwrap().0;
    // Both tracks reach past the edge, with their own margins, so the
    // document moves right and down until their frames start at 0.
    assert!(p.x > plot_before.x && p.y > plot_before.y);
    assert_eq!(cfg.subplots[0].config.chart_area.0.x, 0);
    assert_eq!(cfg.subplots[1].config.chart_area.0.y, 0);
    assert_eq!(plot_of(&cfg, 0).x + 40, p.x);
    assert_eq!(plot_of(&cfg, 1).y + 34, p.y);
    assert_eq!(
        cfg.subplot_frame(0),
        Some(cfg.subplots[0].config.chart_area.0)
    );
    // Placing again changes nothing.
    let placed = cfg.clone();
    cfg.place_docked_tracks();
    assert_eq!(cfg, placed);
}

#[test]
fn a_track_docks_to_a_subplot_and_its_decorations_move_past_the_tracks() {
    let mut cfg = parent();
    let mut heatmap = crate::defaults::subplot();
    heatmap.config.chart_area = ChartArea(Rect {
        x: 1100,
        y: 150,
        width: 500,
        height: 400,
    });
    heatmap.config.left_y.categories = categories(8);
    cfg.subplots.push(heatmap);
    let mut strip = track(DockSide::Right, 25.0);
    strip.dock = Some(TrackDock::new(CellRef::Subplot(0), DockSide::Right, 25.0).with_gap(5.0));
    strip.link_y = Some(CellRef::Subplot(0));
    cfg.subplots.push(strip);
    assert_eq!(cfg.validate_subplots(), Ok(()));
    cfg.place_docked_tracks();
    let host = cfg.subplot_config(0).unwrap();
    let p = host.data_area().unwrap().0;
    assert_eq!(plot_of(&cfg, 1).x, p.x + p.width + 5);
    // The subplot's right decorations are drawn past its track; the
    // parent's are not moved.
    assert_eq!(host.docked_band(&Side::Right), 30.0);
    assert_eq!(cfg.docked_band(&Side::Right), 0.0);
    let right = crate::chrome::drawn_axis(&host, &Side::Right);
    assert_eq!(right.line_offset, host.right_y.line_offset + 30.0);
    // The stored subplot keeps no band.
    assert_eq!(
        cfg.subplots[0].config.docked_bands,
        crate::layout::DockedBands::default()
    );
}

#[test]
fn the_parent_axis_on_a_docked_side_is_drawn_past_the_tracks() {
    let mut cfg = parent();
    cfg.left_y.line_offset = -2.0;
    cfg.subplots.push(track(DockSide::Left, 16.0));
    cfg.subplots.push(track(DockSide::Left, 9.0).with_dock(Some(
        TrackDock::new(CellRef::Parent, DockSide::Left, 9.0).with_gap(4.0),
    )));
    cfg.subplots.push(track(DockSide::Top, 10.0));
    let left = crate::chrome::drawn_axis(&cfg, &Side::Left);
    assert_eq!(left.line_offset, -2.0 - 29.0);
    let top = crate::chrome::drawn_axis(&cfg, &Side::Top);
    assert_eq!(top.line_offset, cfg.top_x.line_offset - 10.0);
    assert_eq!(
        crate::chrome::drawn_axis(&cfg, &Side::Right).line_offset,
        cfg.right_y.line_offset
    );
    // The expanded base panel carries the bands, so the renderer draws the
    // same as the hit map measures.
    let expansion = cfg.expand().expect("expands");
    let base = &expansion.panels[0].config;
    assert_eq!(base.docked_band(&Side::Left), 29.0);
    assert_eq!(
        crate::chrome::drawn_axis(base, &Side::Left).line_offset,
        -2.0 - 29.0
    );
    // An axis crossing the plot stays where it crosses.
    cfg.left_y.cross_at = Some(3.0);
    assert_eq!(
        crate::chrome::drawn_axis(&cfg, &Side::Left).line_offset,
        -2.0
    );
}

#[test]
fn dock_rules() {
    let mut cfg = parent();
    cfg.subplots.push(track(DockSide::Left, 16.0));
    let check = |edit: &dyn Fn(&mut Config)| {
        let mut broken = cfg.clone();
        edit(&mut broken);
        broken.validate_subplots()
    };
    assert_eq!(check(&|_| {}), Ok(()));
    assert_eq!(
        check(&|c| c.subplots[0].dock.as_mut().unwrap().parent = CellRef::Subplot(0)),
        Err(crate::RuleKind::SubplotDockParent)
    );
    assert_eq!(
        check(&|c| c.subplots[0].link_y = None),
        Err(crate::RuleKind::SubplotDockLink)
    );
    assert_eq!(
        check(&|c| {
            // A top track shares the x axis: its y link is not enough.
            c.subplots[0].dock.as_mut().unwrap().side = DockSide::Top;
        }),
        Err(crate::RuleKind::SubplotDockLink)
    );
    assert_eq!(
        check(&|c| {
            c.subplots[0].anchor = Some(crate::layer::InsetAnchor::new(
                CellRef::Parent,
                [[0.1, 0.2], [0.1, 0.2]],
            ))
        }),
        Err(crate::RuleKind::SubplotDockAnchor)
    );
    for (gap, thickness) in [
        (-1.0, 10.0),
        (f32::NAN, 10.0),
        (0.0, 2.0),
        (0.0, f32::INFINITY),
    ] {
        assert_eq!(
            check(&|c| {
                let dock = c.subplots[0].dock.as_mut().unwrap();
                dock.gap = gap;
                dock.thickness = thickness;
            }),
            Err(crate::RuleKind::SubplotDockSize),
            "{gap} {thickness}"
        );
    }
    assert_eq!(
        check(&|c| c.coordinates =
            crate::coordinates::Coordinates::Polar(crate::defaults::polar_options())),
        Err(crate::RuleKind::SubplotDockChart)
    );
    // Many tracks on one side: no limit (rule 10).
    let mut many = parent();
    many.chart_area.0.x = 20_000;
    for _ in 0..200 {
        many.subplots.push(track(DockSide::Left, 9.0));
    }
    assert_eq!(many.validate_subplots(), Ok(()));
    many.place_docked_tracks();
    let p = many.data_area().unwrap().0;
    assert_eq!(plot_of(&many, 199).x, p.x - 200 * 9);
}

#[test]
fn docked_tracks_keep_their_text_size() {
    let mut cfg = parent();
    cfg.subplots.push(track(DockSide::Top, 10.0));
    cfg.place_docked_tracks();
    assert_eq!(cfg.subplot_text_factor(0), 1.0);
}

#[test]
fn scaling_scales_the_dock() {
    let mut cfg = parent();
    cfg.subplots.push(track(DockSide::Top, 10.0).with_dock(Some(
        TrackDock::new(CellRef::Parent, DockSide::Top, 10.0).with_gap(2.5),
    )));
    let scaled = cfg.scaled(2.0);
    let dock = scaled.subplots[0].dock.unwrap();
    assert_eq!((dock.gap, dock.thickness), (5.0, 20.0));
}

#[cfg(feature = "serde")]
#[test]
fn a_dock_round_trips_and_a_missing_one_is_omitted() {
    let mut cfg = parent();
    cfg.subplots
        .push(track(DockSide::Bottom, 14.0).with_dock(Some(
            TrackDock::new(CellRef::Parent, DockSide::Bottom, 14.0).with_gap(2.0),
        )));
    let json = serde_json::to_value(&cfg.subplots[0]).unwrap();
    assert_eq!(
        json["dock"],
        serde_json::json!({"parent": "Parent", "side": "Bottom", "gap": 2.0, "thickness": 14.0})
    );
    let back: Subplot = serde_json::from_value(json).unwrap();
    assert_eq!(back, cfg.subplots[0]);
    // No gap is omitted.
    let mut plain = cfg.subplots[0].clone();
    plain.dock.as_mut().unwrap().gap = 0.0;
    let json = serde_json::to_value(&plain).unwrap();
    assert!(json["dock"].get("gap").is_none(), "{json}");
    // The bands of a resolved chart are never written.
    let resolved = cfg.subplot_config(0).unwrap();
    let json = serde_json::to_string(&resolved).unwrap();
    assert!(!json.contains("docked_bands"), "{json}");
}

/// Every glyph half its text's size wide, 0.8 up and 0.2 down.
struct EmMeasure;
impl crate::text::MeasureText for EmMeasure {
    fn measure_rich(&self, rt: &crate::text::RichText) -> crate::text::TextExtents {
        crate::text::TextExtents {
            width: rt.segments.len() as f32 * rt.font_size * 0.5,
            ascent: rt.font_size * 0.8,
            descent: rt.font_size * 0.2,
        }
    }
}

#[test]
fn auto_layout_makes_room_for_the_tracks_and_the_labels_past_them() {
    let lone = crate::layout::auto_layout(&parent(), &EmMeasure);
    let mut cfg = parent();
    cfg.subplots.push(track(DockSide::Left, 40.0));
    cfg.subplots.push(track(DockSide::Top, 24.0));
    cfg.place_docked_tracks();
    let fitted = crate::layout::auto_layout(&cfg, &EmMeasure);
    let (a, b) = (lone.margins(), fitted.margins());
    assert!(
        (b.left - a.left - 40.0).abs() <= 1.0,
        "left {} -> {}",
        a.left,
        b.left
    );
    // The top side has no labels: its band holds the track, past the chart
    // title's band and inside the chart area.
    assert!(
        b.top >= 24.0 + fitted.chart_title.top_margin,
        "top {} -> {}",
        a.top,
        b.top
    );
    // The tracks sit on the fitted plot.
    let p = fitted.data_area().unwrap().0;
    assert_eq!(plot_of(&fitted, 0).x + 40, p.x);
    assert_eq!(plot_of(&fitted, 1).y + 24, p.y);
    // The fit is a fixed point.
    assert_eq!(crate::layout::auto_layout(&fitted, &EmMeasure), fitted);
}

/// An unsynced document hits and classifies its tracks where they are
/// drawn (#647): `subplot_at` and `insets` read the derived frame, not the
/// stored one.
#[test]
fn hits_and_insets_read_the_drawn_track_frame() {
    let mut cfg = parent();
    cfg.subplots.push(track(DockSide::Left, 40.0));
    // The stored frame sits inside the parent's plot, where an inset would.
    let p = cfg.data_area().unwrap().0;
    cfg.subplots[0].config.chart_area.0 = Rect {
        x: p.x + 100,
        y: p.y + 100,
        width: 120,
        height: 120,
    };
    let drawn = plot_of(&cfg, 0);
    assert_eq!(drawn.x + 40, p.x);
    let (x, y) = (drawn.x as f32 + 20.0, drawn.y as f32 + 50.0);
    assert_eq!(cfg.subplot_at(x, y), Some(0));
    assert_eq!(cfg.subplot_at(p.x as f32 + 150.0, p.y as f32 + 150.0), None);
    assert_eq!(cfg.insets().count(), 0);
}

/// An inset anchored in a track follows the track's placed plot when the
/// parent's plot moves (#647).
#[test]
fn an_inset_in_a_track_follows_the_placed_track() {
    let mut cfg = parent();
    cfg.subplots.push(track(DockSide::Bottom, 200.0));
    let mut inset = crate::defaults::config();
    inset.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 160,
        height: 120,
    });
    cfg.subplots.push(
        crate::defaults::subplot()
            .with_config(inset)
            .with_anchor(Some(crate::layer::InsetAnchor {
                parent: CellRef::Subplot(0),
                frame: [[0.1, 0.5], [0.1, 0.9]],
            })),
    );
    cfg.sync_subplot_links(None);
    // Place the inset from its anchor once.
    let start = cfg.clone();
    cfg.follow_parent_areas(&start, None);
    let before = cfg.clone();
    cfg.chart_area.0.x += 50;
    cfg.chart_area.0.y += 30;
    cfg.follow_parent_areas(&before, None);
    let track = plot_of(&cfg, 0);
    let frame = cfg.subplots[1].config.chart_area.0;
    let moved = (
        frame.x - before.subplots[1].config.chart_area.0.x,
        frame.y - before.subplots[1].config.chart_area.0.y,
    );
    assert_eq!(moved, (50, 30));
    assert!(frame.x >= track.x && frame.y >= track.y);
    // Following again changes nothing.
    let placed = cfg.clone();
    cfg.follow_parent_areas(&placed, None);
    assert_eq!(cfg, placed);
}

/// A polar parent 800x800 at the origin: angle labels on, no hole.
pub(crate) fn polar_parent() -> Config {
    let mut cfg = crate::defaults::config();
    cfg.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 800,
    });
    cfg.set_polar(Some(
        crate::polar::PolarOptions::default().with_inner_radius_fraction(0.5),
    ));
    cfg.bottom_x.min = 0.0;
    cfg.bottom_x.max = 360.0;
    cfg
}

/// A polar ring with no labels of its own.
pub(crate) fn ring(side: DockSide, thickness: f32, gap: f32) -> Subplot {
    let mut chart = crate::defaults::config();
    chart.set_polar(Some(crate::polar::PolarOptions::default()));
    chart.bottom_x.min = 0.0;
    chart.bottom_x.max = 360.0;
    for axis in [&mut chart.bottom_x, &mut chart.left_y] {
        axis.label_style.visible = false;
        axis.major_tick_length = 0.0;
    }
    Subplot::docked(chart, CellRef::Parent, side, thickness).with_dock(Some(
        TrackDock::new(CellRef::Parent, side, thickness).with_gap(gap),
    ))
}

/// Rings dock round a polar parent's ring and inside its hole (#666): each
/// ring's drawn annulus is `gap` past the one before, `thickness` thick,
/// round the parent's centre; the parent's ring shrinks by the outer
/// stack, and its angle labels stand past it.
#[test]
fn rings_stack_round_a_polar_parent_and_inside_its_hole() {
    let mut cfg = polar_parent();
    let alone = cfg.polar_geometry().unwrap();
    cfg.subplots.push(ring(DockSide::Outer, 30.0, 4.0));
    cfg.subplots.push(ring(DockSide::Outer, 20.0, 6.0));
    cfg.subplots.push(ring(DockSide::Inner, 40.0, 5.0));
    cfg.place_docked_tracks();
    let parent = cfg.polar_geometry().unwrap();
    assert_eq!(parent.radius, alone.radius - 60.0, "the outer stack");
    assert_eq!(parent.center, alone.center);
    let label_ring = crate::internal::chrome::polar_angle_label_ring(&cfg).unwrap();
    let alone_labels = {
        let mut bare = polar_parent();
        bare.subplots.clear();
        crate::internal::chrome::polar_angle_label_ring(&bare).unwrap()
    };
    assert_eq!(label_ring.1, alone_labels.1, "labels stay where they were");
    let annulus = |index: usize| {
        let panel = cfg.subplot_config(index).unwrap();
        let g = panel.polar_geometry().unwrap();
        assert!(
            (g.center[0] - parent.center[0]).abs() <= 0.5
                && (g.center[1] - parent.center[1]).abs() <= 0.5,
            "ring {index} centre {:?} vs {:?}",
            g.center,
            parent.center
        );
        (g.inner_radius, g.radius)
    };
    let close = |a: f32, b: f32| (a - b).abs() <= 1.0;
    let (i0, o0) = annulus(0);
    assert!(
        close(i0, parent.radius + 4.0) && close(o0, parent.radius + 34.0),
        "{i0} {o0}"
    );
    let (i1, o1) = annulus(1);
    assert!(
        close(i1, parent.radius + 40.0) && close(o1, parent.radius + 60.0),
        "{i1} {o1}"
    );
    let (i2, o2) = annulus(2);
    assert!(
        close(o2, parent.inner_radius - 5.0) && close(i2, parent.inner_radius - 45.0),
        "{i2} {o2}"
    );
    // A thin outer ring keeps its annulus past `inner_radius_fraction`'s
    // 0.9: the dock owns it, and the stored chart validates.
    assert!(i1 / o1 > 0.9);
    assert_eq!(cfg.validate_subplots(), Ok(()));
}

/// A pointer belongs to a ring only inside its annulus (#666): the
/// parent's ring, the gaps and the hole past the last ring stay the
/// parent's, though the rings' square frames hold them.
#[test]
fn a_pointer_belongs_to_a_ring_inside_its_annulus() {
    let mut cfg = polar_parent();
    cfg.subplots.push(ring(DockSide::Outer, 30.0, 4.0));
    cfg.subplots.push(ring(DockSide::Inner, 40.0, 5.0));
    cfg.place_docked_tracks();
    let parent = cfg.polar_geometry().unwrap();
    let at = |r: f32| (parent.center[0] + r * 0.6, parent.center[1] - r * 0.8);
    let owner = |r: f32| {
        let (x, y) = at(r);
        cfg.subplot_at(x, y)
    };
    let mid = 0.5 * (parent.inner_radius + parent.radius);
    assert_eq!(owner(mid), None, "the parent's ring");
    assert_eq!(owner(parent.radius + 2.0), None, "the gap");
    assert_eq!(owner(parent.radius + 19.0), Some(0), "the outer ring");
    assert_eq!(owner(parent.inner_radius - 25.0), Some(1), "the inner ring");
    assert_eq!(owner(parent.inner_radius - 60.0), None, "the hole");
}

/// Rings dock only polar to polar, tracks only rectangular to rectangular
/// (#666), and a ring needs `link_x`.
#[test]
fn ring_dock_rules() {
    let mut cfg = polar_parent();
    cfg.subplots.push(ring(DockSide::Left, 30.0, 0.0));
    assert_eq!(
        cfg.validate_subplots(),
        Err(crate::RuleKind::SubplotDockChart)
    );
    let mut cfg = parent();
    cfg.subplots.push(ring(DockSide::Outer, 30.0, 0.0));
    assert_eq!(
        cfg.validate_subplots(),
        Err(crate::RuleKind::SubplotDockChart)
    );
    let mut cfg = polar_parent();
    let mut unlinked = ring(DockSide::Outer, 30.0, 0.0);
    unlinked.link_x = None;
    cfg.subplots.push(unlinked);
    assert_eq!(
        cfg.validate_subplots(),
        Err(crate::RuleKind::SubplotDockLink)
    );
}

#[cfg(feature = "serde")]
#[test]
fn a_ring_dock_round_trips() {
    let mut cfg = polar_parent();
    cfg.subplots.push(ring(DockSide::Inner, 30.0, 2.0));
    let json = serde_json::to_string(&cfg).unwrap();
    assert!(json.contains("\"side\":\"Inner\""), "{json}");
    let back: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back, cfg);
}

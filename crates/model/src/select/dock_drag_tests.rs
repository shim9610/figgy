//! Dragging and resizing docked tracks (#647): the dock is edited across
//! its side, never along it, and the tracks follow a moved parent plot.

use super::subplot_elements::SubplotElement;
use super::tests::LaysOut;
use super::*;
use crate::layer::{CellRef, DockSide, Subplot, TrackDock};
use crate::layout::{ChartArea, Rect};
use crate::resize::{Resizable, ResizeHandle};

fn doc(side: DockSide) -> Config {
    let mut cfg = crate::defaults::config();
    cfg.chart_area = ChartArea(Rect {
        x: 200,
        y: 150,
        width: 800,
        height: 600,
    });
    let mut chart = crate::defaults::config();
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
    cfg.subplots.push(
        Subplot::docked(chart, CellRef::Parent, side, 20.0).with_dock(Some(
            TrackDock::new(CellRef::Parent, side, 20.0).with_gap(4.0),
        )),
    );
    cfg.place_docked_tracks();
    cfg
}

fn dock(cfg: &Config) -> TrackDock {
    cfg.subplots[0].dock.unwrap()
}

fn plot(cfg: &Config) -> Rect {
    cfg.subplot_config(0).unwrap().data_area().unwrap().0
}

#[test]
fn a_frame_drag_moves_the_track_across_its_side_only() {
    let mut cfg = doc(DockSide::Right);
    // Outward is +x on the right: the gap grows; the drag along is dropped.
    let r = cfg.nudge(Element::SubplotFrame(0), &LaysOut, 6.0, 30.0);
    assert_eq!(r, NudgeResult::Moved);
    assert_eq!((dock(&cfg).gap, dock(&cfg).thickness), (10.0, 20.0));
    let p = cfg.data_area().unwrap().0;
    assert_eq!(plot(&cfg).x, p.x + p.width + 10);
    assert_eq!(plot(&cfg).y, p.y);
    // Towards the plot, the gap stops at 0.
    assert_eq!(
        cfg.nudge(Element::SubplotFrame(0), &LaysOut, -50.0, 0.0),
        NudgeResult::Moved
    );
    assert_eq!(dock(&cfg).gap, 0.0);
    // A pure move along is rejected and changes nothing.
    let before = cfg.clone();
    assert!(matches!(
        cfg.nudge(Element::SubplotFrame(0), &LaysOut, 0.0, 25.0),
        NudgeResult::Rejected(_)
    ));
    assert_eq!(cfg, before);
    // The dock stays the placement: no anchor is written.
    assert_eq!(cfg.subplots[0].anchor, None);
    assert_eq!(cfg.validate_subplots(), Ok(()));
}

#[test]
fn frame_edges_resize_the_thickness_and_keep_the_outer_edge() {
    let mut cfg = doc(DockSide::Top);
    let outer = plot(&cfg).y;
    // The top track's outer edge is its top: up is outward.
    let r = cfg.nudge(Element::SubplotFrameEdge(0, Side::Top), &LaysOut, 0.0, -8.0);
    assert_eq!(r, NudgeResult::Moved);
    assert_eq!(dock(&cfg).thickness, 28.0);
    assert_eq!(plot(&cfg).y, outer - 8);
    // The inner (bottom) edge: the gap and the thickness change together.
    let outer = plot(&cfg).y;
    let r = cfg.nudge(
        Element::SubplotFrameEdge(0, Side::Bottom),
        &LaysOut,
        0.0,
        -3.0,
    );
    assert_eq!(r, NudgeResult::Moved);
    assert_eq!((dock(&cfg).gap, dock(&cfg).thickness), (7.0, 25.0));
    assert_eq!(plot(&cfg).y, outer);
    // The edges across the side are locked.
    assert!(matches!(
        cfg.nudge(Element::SubplotFrameEdge(0, Side::Left), &LaysOut, 5.0, 0.0),
        NudgeResult::Rejected(_)
    ));
    // Not thinner than the least thickness.
    let before = cfg.clone();
    assert!(matches!(
        cfg.nudge(Element::SubplotFrameEdge(0, Side::Top), &LaysOut, 0.0, 40.0),
        NudgeResult::Rejected(_)
    ));
    assert_eq!(cfg, before);
}

#[test]
fn the_track_plot_area_drags_and_resizes_like_its_frame() {
    let mut cfg = doc(DockSide::Left);
    let element = SubplotElement {
        subplot: 0,
        inner: Box::new(DataAreaElement),
        routed: true,
    };
    // Left is outward on the left: the gap grows by 5.
    let r = element.drag_from(&mut cfg, &LaysOut, [100.0, 300.0], -5.0, 12.0);
    assert_eq!(r, NudgeResult::Moved);
    assert_eq!((dock(&cfg).gap, dock(&cfg).thickness), (9.0, 20.0));
    // The west handle is the outer edge: thicker by 6.
    let r = element.resize_from(
        &mut cfg,
        &LaysOut,
        ResizeHandle::W,
        [100.0, 300.0],
        -6.0,
        9.0,
    );
    assert_eq!(r, NudgeResult::Moved);
    assert_eq!((dock(&cfg).gap, dock(&cfg).thickness), (9.0, 26.0));
    // The track's own margins did not move.
    assert_eq!(cfg.subplots[0].config.left_y.out_margin, 0.0);
    let p = cfg.data_area().unwrap().0;
    assert_eq!(plot(&cfg).x + 26 + 9, p.x);
    assert_eq!(plot(&cfg).height, p.height);
}

#[test]
fn tracks_follow_a_parent_plot_drag_and_resize() {
    let mut cfg = doc(DockSide::Bottom);
    assert_eq!(
        cfg.nudge(Element::DataArea, &LaysOut, 15.0, -10.0),
        NudgeResult::Moved
    );
    let p = cfg.data_area().unwrap().0;
    assert_eq!(plot(&cfg).x, p.x);
    assert_eq!(plot(&cfg).width, p.width);
    assert_eq!(plot(&cfg).y, p.y + p.height + 4);
    assert_eq!(
        cfg.nudge(Element::DataAreaEdge(Side::Right), &LaysOut, -40.0, 0.0),
        NudgeResult::Moved
    );
    let p = cfg.data_area().unwrap().0;
    assert_eq!(plot(&cfg).width, p.width);
}

/// A ring drags radially (#666): moving it changes its gap, an edge its
/// thickness; an inner ring moves the other way.
#[test]
fn a_ring_drags_radially() {
    let mut cfg = crate::layout::dock_tests::polar_parent();
    cfg.subplots
        .push(crate::layout::dock_tests::ring(DockSide::Outer, 30.0, 4.0));
    cfg.subplots
        .push(crate::layout::dock_tests::ring(DockSide::Inner, 30.0, 4.0));
    cfg.place_docked_tracks();
    let c = cfg.polar_geometry().unwrap().center;
    let at = [c[0] + 300.0, c[1]];
    let moved = cfg.nudge_from(Element::SubplotFrame(0), &LaysOut, Some(at), 10.0, 0.0);
    assert_eq!(moved, NudgeResult::Moved);
    assert_eq!(cfg.subplots[0].dock.unwrap().gap, 14.0);
    let g = cfg.subplot_config(0).unwrap().polar_geometry().unwrap();
    let parent = cfg.polar_geometry().unwrap();
    assert!(
        (g.inner_radius - parent.radius - 14.0).abs() <= 1.0,
        "{g:?} {parent:?}"
    );
    cfg.nudge_from(
        Element::SubplotFrameEdge(0, Side::Top),
        &LaysOut,
        Some(at),
        -5.0,
        0.0,
    );
    assert_eq!(cfg.subplots[0].dock.unwrap().thickness, 25.0);
    // Outward on an inner ring moves it towards the parent: less gap.
    let at = [c[0] + 100.0, c[1]];
    cfg.nudge_from(Element::SubplotFrame(1), &LaysOut, Some(at), 3.0, 0.0);
    assert_eq!(cfg.subplots[1].dock.unwrap().gap, 1.0);
}

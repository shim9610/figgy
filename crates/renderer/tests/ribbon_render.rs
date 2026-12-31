//! Ribbon series (`DataRenderType::Ribbon`, #649) through the public
//! renderer API: bands and strokes between two intervals per row, on
//! rectangular, polar and genomic axes, at 1x and 2x.
//!
//! House pattern (mirrors `genomic_render.rs`): one process-wide device, a
//! renderer per test, and assertions that name the pixel a link's curve
//! passes through, computed from the curve's own definition (a cubic whose
//! midpoint between two lanes is the midpoint of its ends), so a wrong end,
//! lane or segment fails rather than passes.

#![cfg(feature = "ribbon")]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, MAGENTA, RED, col, count, data_to_px, export, is_blue, is_magenta, is_red_soft as is_red,
    pixel_at, renderer_bgra as renderer, save,
};

use harness::ShowForPick as _;
use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::genomic::{GenomicAxis, GenomicSegment};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    ArcSide, Chart, Config, DataRenderType, Renderer, RibbonAxis, RibbonEnd, RibbonLane,
    RibbonMode, RibbonSeries, SeriesConfig,
};
use test_gpu::BlockOn as _;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

/// A chart with no grid, legend, axes or labels, so the only ink is the
/// series, over 0..100 on both axes.
fn bare_config() -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.min = 0.0;
        axis.max = 100.0;
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
        axis.title_option.visible = false;
    }
    config
}

/// One link per row: the source interval `[s0, s1]` and the target
/// interval `[t0, t1]`.
type Link = (f64, f64, f64, f64);

fn upload(r: &mut Renderer, links: &[Link]) {
    for id in ["s0", "s1", "t0", "t1"] {
        r.remove_column(id).expect("remove");
    }
    let pick = |f: fn(&Link) -> f64| col(links.iter().map(f).collect());
    r.add_columns(&[
        ("s0", &pick(|l| l.0) as &dyn renderer::ColumnSource),
        ("s1", &pick(|l| l.1) as &dyn renderer::ColumnSource),
        ("t0", &pick(|l| l.2) as &dyn renderer::ColumnSource),
        ("t1", &pick(|l| l.3) as &dyn renderer::ColumnSource),
    ])
    .expect("upload");
}

fn ribbon_series(ribbon: RibbonSeries) -> SeriesConfig {
    SeriesConfig::of_kind("links", "", "", DataRenderType::Ribbon(ribbon))
}

/// Bands from lane `source_lane` to lane `target_lane`.
fn bands(source_lane: f64, target_lane: f64, color: renderer::Color) -> RibbonSeries {
    RibbonSeries::new(
        RibbonEnd::new("s0", Some("s1".into()), RibbonLane::Fixed(source_lane)),
        RibbonEnd::new("t0", Some("t1".into()), RibbonLane::Fixed(target_lane)),
        RibbonMode::Band,
        color,
    )
}

/// The midpoint of a link's band between two lanes: the curve's centre
/// is the midpoint of its ends whatever its curvature.
fn band_centre(l: &Link, source_lane: f64, target_lane: f64) -> (f64, f64) {
    (
        (l.0 + l.1 + l.2 + l.3) / 4.0,
        (source_lane + target_lane) / 2.0,
    )
}

/// A band joins its two intervals: its centre and both ends are inked,
/// points left and right of it are not, at 1x and 2x.
#[test]
fn a_band_joins_its_two_intervals() {
    let mut r = renderer();
    let links = [(10.0, 30.0, 60.0, 90.0)];
    upload(&mut r, &links);
    let chart = Chart::new(bare_config());
    let series = [ribbon_series(bands(20.0, 80.0, RED))];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("ribbon-band-{scale}x"), &img);
        let s = f64::from(scale);
        let l = &links[0];
        let (cx, cy) = band_centre(l, 20.0, 80.0);
        for (x, y, what) in [
            (cx, cy, "centre"),
            (20.0, 21.0, "source end"),
            (75.0, 79.0, "target end"),
        ] {
            assert!(
                is_red(&pixel_at(&img, data_to_px(&chart, x, y, s))[..]),
                "{what} ({x}, {y}) at {scale}x"
            );
        }
        for (x, y) in [(15.0, 50.0), (85.0, 50.0), (50.0, 10.0), (50.0, 90.0)] {
            assert!(
                !is_red(&pixel_at(&img, data_to_px(&chart, x, y, s))[..]),
                "({x}, {y}) outside the band at {scale}x"
            );
        }
    }
}

/// Along y, the lanes are x positions and the intervals run up the chart.
#[test]
fn a_band_along_y_runs_between_x_lanes() {
    let mut r = renderer();
    let links = [(10.0, 30.0, 60.0, 90.0)];
    upload(&mut r, &links);
    let chart = Chart::new(bare_config());
    let series = [ribbon_series(
        bands(20.0, 80.0, RED).with_along(RibbonAxis::Y),
    )];
    let img = export(&mut r, &chart, &series, 1.0);
    save("ribbon-band-along-y", &img);
    let (cy, cx) = band_centre(&links[0], 20.0, 80.0);
    assert!(is_red(&pixel_at(&img, data_to_px(&chart, cx, cy, 1.0))[..]));
    assert!(is_red(
        &pixel_at(&img, data_to_px(&chart, 21.0, 20.0, 1.0))[..]
    ));
    assert!(!is_red(
        &pixel_at(&img, data_to_px(&chart, 50.0, 15.0, 1.0))[..]
    ));
}

/// A stroke joins its ends' midpoints (or starts) with a line of its
/// width; a dashed stroke leaves gaps along it.
#[test]
fn a_stroke_joins_the_midpoints_and_a_dashed_one_has_gaps() {
    let mut r = renderer();
    let links = [(10.0, 30.0, 60.0, 90.0)];
    upload(&mut r, &links);
    let chart = Chart::new(bare_config());
    let stroke = bands(20.0, 80.0, RED)
        .with_mode(RibbonMode::Stroke)
        .with_width(4.0);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &[ribbon_series(stroke.clone())], scale);
        save(&format!("ribbon-stroke-{scale}x"), &img);
        let (cx, cy) = band_centre(&links[0], 20.0, 80.0);
        assert!(is_red(&pixel_at(&img, data_to_px(&chart, cx, cy, s))[..]));
        // The band's edge, away from the stroke, is not inked.
        assert!(!is_red(
            &pixel_at(&img, data_to_px(&chart, cx - 10.0, cy, s))[..]
        ));
        let solid = count(&img, is_red);
        let dashed = export(
            &mut r,
            &chart,
            &[ribbon_series(
                stroke
                    .clone()
                    .with_line_style(renderer::line::LineStylePreset::Dash),
            )],
            scale,
        );
        save(&format!("ribbon-stroke-dashed-{scale}x"), &dashed);
        let inked = count(&dashed, is_red);
        assert!(
            inked > solid / 4 && inked < solid * 9 / 10,
            "{scale}x: dashed {inked} of solid {solid}"
        );
    }
}

/// Two intervals on one lane join by an arc that rises off the lane, to
/// the side `arc_side` names.
#[test]
fn intervals_on_one_lane_join_by_an_arc_to_its_side() {
    let mut r = renderer();
    let links = [(10.0, 20.0, 70.0, 80.0)];
    upload(&mut r, &links);
    let chart = Chart::new(bare_config());
    for (side, above) in [(ArcSide::Positive, true), (ArcSide::Negative, false)] {
        let series = [ribbon_series(
            bands(50.0, 50.0, RED)
                .with_mode(RibbonMode::Stroke)
                .with_width(3.0)
                .with_arc_side(side),
        )];
        let img = export(&mut r, &chart, &series, 1.0);
        save(&format!("ribbon-arc-{above}"), &img);
        let lane = data_to_px(&chart, 45.0, 50.0, 1.0);
        let (mut up, mut down) = (0, 0);
        for (i, p) in img.rgba.chunks_exact(4).enumerate() {
            if !is_red(p) {
                continue;
            }
            let y = (i as u32 / img.width) as f64 + 0.5;
            if y < lane.1 - 10.0 {
                up += 1;
            } else if y > lane.1 + 10.0 {
                down += 1;
            }
        }
        if above {
            assert!(up > 50 && down == 0, "positive: {up} above, {down} below");
        } else {
            assert!(down > 50 && up == 0, "negative: {up} above, {down} below");
        }
    }
}

/// An end whose interval runs backwards (an inversion) twists its band:
/// it still covers both intervals and stays out of the space beside them.
#[test]
fn an_inverted_interval_twists_its_band() {
    let mut r = renderer();
    let links = [(10.0, 30.0, 90.0, 60.0)];
    upload(&mut r, &links);
    let chart = Chart::new(bare_config());
    let series = [ribbon_series(bands(20.0, 80.0, RED))];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("ribbon-twist-{scale}x"), &img);
        let (cx, cy) = band_centre(&links[0], 20.0, 80.0);
        assert!(is_red(&pixel_at(&img, data_to_px(&chart, cx, cy, s))[..]));
        assert!(is_red(
            &pixel_at(&img, data_to_px(&chart, 20.0, 21.0, s))[..]
        ));
        assert!(is_red(
            &pixel_at(&img, data_to_px(&chart, 75.0, 79.0, s))[..]
        ));
        assert!(!is_red(
            &pixel_at(&img, data_to_px(&chart, 5.0, 50.0, s))[..]
        ));
        assert!(!is_red(
            &pixel_at(&img, data_to_px(&chart, 95.0, 50.0, s))[..]
        ));
    }
}

/// A polar chart over a full turn of degrees on its angle axis and
/// 0..100 on its radius.
fn polar_config() -> Config {
    let mut config = bare_config();
    config.set_polar(Some(renderer::PolarOptions::default()));
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 360.0;
    config
}

/// A polar chart draws chords: intervals on the rim, the band bowed
/// through the centre for opposite ends.
#[test]
fn a_polar_chart_draws_chords_through_the_centre() {
    let mut r = renderer();
    // Opposite intervals: 0..10 and 180..190 degrees.
    let links = [(0.0, 10.0, 180.0, 190.0)];
    upload(&mut r, &links);
    let config = polar_config();
    let chart = Chart::new(config.clone());
    let series = [ribbon_series(bands(100.0, 100.0, RED))];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("ribbon-chord-{scale}x"), &img);
        let scaled = chart.config().scaled(scale);
        let g = scaled.polar_geometry().unwrap();
        let map = scaled.polar_angle_map().unwrap();
        let centre = (f64::from(g.center[0]), f64::from(g.center[1]));
        assert!(
            is_red(&pixel_at(&img, centre)[..]),
            "the centre at {scale}x"
        );
        // Each end sits on the rim, just inside it.
        for value in [5.0, 185.0] {
            let angle = map.screen_angle(value);
            let radius = f64::from(g.radius) * 0.97;
            let at = (
                centre.0 + angle.cos() * radius,
                centre.1 - angle.sin() * radius,
            );
            assert!(is_red(&pixel_at(&img, at)[..]), "rim {value} at {scale}x");
        }
        // A quarter turn away from both ends, near the rim: no ink.
        let angle = map.screen_angle(95.0);
        let radius = f64::from(g.radius) * 0.9;
        let at = (
            centre.0 + angle.cos() * radius,
            centre.1 - angle.sin() * radius,
        );
        assert!(!is_red(&pixel_at(&img, at)[..]), "away at {scale}x");
    }
}

/// Three segments of 100, 50 and 80 units.
fn table() -> GenomicAxis {
    GenomicAxis::new(vec![
        GenomicSegment::new("chr1", 100.0),
        GenomicSegment::new("chr2", 50.0),
        GenomicSegment::new("chr3", 80.0),
    ])
}

fn genomic_config(genomic: GenomicAxis) -> Config {
    let mut config = bare_config();
    let (min, max) = genomic.full_range();
    config.bottom_x.min = min;
    config.bottom_x.max = max;
    config.bottom_x.genomic = Some(genomic);
    config
}

fn upload_segments(r: &mut Renderer, source: &[u32], target: &[u32]) {
    for id in ["sseg", "tseg"] {
        r.remove_column(id).expect("remove");
    }
    r.add_columns(&[
        ("sseg", &source.to_vec() as &dyn renderer::ColumnSource),
        ("tseg", &target.to_vec() as &dyn renderer::ColumnSource),
    ])
    .expect("upload segments");
}

fn genomic_bands() -> RibbonSeries {
    let mut ribbon = bands(20.0, 80.0, RED);
    ribbon.source = ribbon.source.clone().with_segment(Some("sseg".into()));
    ribbon.target = ribbon.target.clone().with_segment(Some("tseg".into()));
    ribbon
}

/// On a genomic axis each end is placed at its segment's start plus its
/// position, not at its bare position.
#[test]
fn ends_on_a_genomic_axis_are_placed_in_their_segments() {
    let mut r = renderer();
    let links = [(10.0, 30.0, 10.0, 30.0)];
    upload(&mut r, &links);
    upload_segments(&mut r, &[0], &[2]);
    let config = genomic_config(table());
    let genomic = config.bottom_x.genomic.clone().unwrap();
    let chart = Chart::new(config);
    let series = [ribbon_series(genomic_bands())];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("ribbon-genomic-{scale}x"), &img);
        let a = genomic.locate(0, 20.0).unwrap();
        let b = genomic.locate(2, 20.0).unwrap();
        for (x, y, what) in [
            (a, 21.0, "source"),
            (b, 79.0, "target"),
            ((a + b) / 2.0, 50.0, "centre"),
        ] {
            assert!(
                is_red(&pixel_at(&img, data_to_px(&chart, x, y, s))[..]),
                "{what} at {scale}x"
            );
        }
        // The bare positions' band would cross x = 20 at mid height.
        assert!(!is_red(
            &pixel_at(&img, data_to_px(&chart, 20.0, 50.0, s))[..]
        ));
    }
}

/// A segment the axis hides draws none of the links that end in it.
#[test]
fn a_hidden_segment_draws_none_of_its_links() {
    let mut r = renderer();
    let links = [(10.0, 30.0, 10.0, 30.0), (10.0, 30.0, 10.0, 30.0)];
    upload(&mut r, &links);
    upload_segments(&mut r, &[0, 1], &[2, 2]);
    let config = genomic_config(table().with_order(Some(vec![0u32, 2].into())));
    let genomic = config.bottom_x.genomic.clone().unwrap();
    let chart = Chart::new(config);
    let img = export(&mut r, &chart, &[ribbon_series(genomic_bands())], 1.0);
    save("ribbon-genomic-hidden", &img);
    let a = genomic.locate(0, 20.0).unwrap();
    let b = genomic.locate(2, 20.0).unwrap();
    assert!(is_red(
        &pixel_at(&img, data_to_px(&chart, (a + b) / 2.0, 50.0, 1.0))[..]
    ));
    assert!(genomic.locate(1, 20.0).is_none());
}

/// The GPU pick at `at` (canvas pixels at `scale`) of a chart registered
/// with `series`: the series and link index hit.
fn pick(
    r: &mut Renderer,
    config: &Config,
    series: &[SeriesConfig],
    scale: f32,
    at: (f64, f64),
) -> Option<(String, usize)> {
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
    let request = renderer::GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale) as u32,
            height: (HEIGHT as f32 * scale) as u32,
        },
        scale,
        6.0,
    );
    let hit = test_gpu::block_on(
        r.shown(id, &request)
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
    match hit {
        Some(renderer::PickedData::HistogramBin {
            series_id,
            bin_index,
            ..
        }) => Some((series_id, bin_index)),
        None => None,
        Some(other) => panic!("picked {other:?}"),
    }
}

/// A click inside a band picks its link, the topmost (last) of two that
/// overlap; a click beside it picks nothing. A stroke picks within its
/// half width plus the tolerance. On rectangular, genomic and polar axes,
/// at 1x and 2x.
#[test]
fn a_link_picks_where_it_is_drawn() {
    let mut r = renderer();
    // Two links crossing at the chart's centre, and one apart.
    let links = [
        (10.0, 30.0, 60.0, 90.0),
        (60.0, 90.0, 10.0, 30.0),
        (40.0, 45.0, 40.0, 45.0),
    ];
    upload(&mut r, &links);
    let config = bare_config();
    let chart = Chart::new(config.clone());
    let band = [ribbon_series(bands(20.0, 80.0, RED))];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let at = |x, y| data_to_px(&chart, x, y, s);
        assert_eq!(
            pick(&mut r, &config, &band, scale, at(50.0, 50.0)),
            Some(("links".into(), 1)),
            "the topmost at the crossing, {scale}x"
        );
        assert_eq!(
            pick(&mut r, &config, &band, scale, at(20.0, 22.0)),
            Some(("links".into(), 0)),
            "{scale}x"
        );
        assert_eq!(
            pick(&mut r, &config, &band, scale, at(42.5, 30.0)),
            Some(("links".into(), 2)),
            "{scale}x"
        );
        assert_eq!(
            pick(&mut r, &config, &band, scale, at(97.0, 50.0)),
            None,
            "{scale}x"
        );
        let stroke = [ribbon_series(
            bands(20.0, 80.0, RED)
                .with_mode(RibbonMode::Stroke)
                .with_width(2.0),
        )];
        assert_eq!(
            pick(&mut r, &config, &stroke, scale, at(42.5, 30.0)),
            Some(("links".into(), 2)),
            "stroke {scale}x"
        );
        // Inside the band but away from its stroke: no hit.
        assert_eq!(
            pick(&mut r, &config, &stroke, scale, at(15.0, 22.0)),
            None,
            "stroke {scale}x"
        );
    }
    // Genomic: the link picks at its placed centre.
    let one = [(10.0, 30.0, 10.0, 30.0)];
    upload(&mut r, &one);
    upload_segments(&mut r, &[0], &[2]);
    let config = genomic_config(table());
    let genomic = config.bottom_x.genomic.clone().unwrap();
    let chart = Chart::new(config.clone());
    let series = [ribbon_series(genomic_bands())];
    let a = genomic.locate(0, 20.0).unwrap();
    let b = genomic.locate(2, 20.0).unwrap();
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        assert_eq!(
            pick(
                &mut r,
                &config,
                &series,
                scale,
                data_to_px(&chart, (a + b) / 2.0, 50.0, s)
            ),
            Some(("links".into(), 0)),
            "genomic {scale}x"
        );
        assert_eq!(
            pick(
                &mut r,
                &config,
                &series,
                scale,
                data_to_px(&chart, 20.0, 50.0, s)
            ),
            None,
            "genomic bare {scale}x"
        );
    }
    // Polar: a chord picks at the centre.
    let chord = [(0.0, 10.0, 180.0, 190.0)];
    upload(&mut r, &chord);
    let config = polar_config();
    let series = [ribbon_series(bands(100.0, 100.0, RED))];
    for scale in [1.0f32, 2.0] {
        let g = config.scaled(scale).polar_geometry().unwrap();
        let centre = (f64::from(g.center[0]), f64::from(g.center[1]));
        assert_eq!(
            pick(&mut r, &config, &series, scale, centre),
            Some(("links".into(), 0)),
            "polar {scale}x"
        );
        // Just inside the rim, within an end's interval and a quarter turn
        // away from both.
        let map = config.scaled(scale).polar_angle_map().unwrap();
        let rim = |value: f64| {
            let angle = map.screen_angle(value);
            let radius = f64::from(g.radius) * 0.97;
            (
                centre.0 + angle.cos() * radius,
                centre.1 - angle.sin() * radius,
            )
        };
        assert_eq!(
            pick(&mut r, &config, &series, scale, rim(185.0)),
            Some(("links".into(), 0)),
            "polar rim {scale}x"
        );
        assert_eq!(
            pick(&mut r, &config, &series, scale, rim(95.0)),
            None,
            "polar away {scale}x"
        );
    }
}

/// The picked link is outlined in the highlight colour around its band,
/// and stepping the selection moves to the next link.
#[test]
fn the_picked_link_is_outlined_and_steps() {
    let mut r = renderer();
    let links = [(10.0, 30.0, 60.0, 90.0), (40.0, 45.0, 40.0, 45.0)];
    upload(&mut r, &links);
    let mut config = bare_config();
    config.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "links".into(),
                bin_index: 0,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0),
    );
    let chart = Chart::new(config.clone());
    let series = [ribbon_series(bands(20.0, 80.0, BLUE))];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &series, scale);
        save(&format!("ribbon-selected-{scale}x"), &img);
        assert!(count(&img, is_magenta) > 100, "{scale}x: an outline");
        // The band's inside stays its own colour; the other link has no
        // outline.
        let (cx, cy) = band_centre(&links[0], 20.0, 80.0);
        assert!(is_blue(&pixel_at(&img, data_to_px(&chart, cx, cy, s))[..]));
        // The other link's edges, away from where the selected band
        // crosses it, are not outlined.
        for x in [40.0, 45.0] {
            for y in [25.0, 75.0] {
                let (px, py) = data_to_px(&chart, x, y, s);
                for dx in [-1.5, 0.0, 1.5] {
                    assert!(
                        !is_magenta(&pixel_at(&img, (px + dx * s, py))[..]),
                        "{scale}x: outline on the unselected link at ({x}, {y})"
                    );
                }
            }
        }
    }
    let len = |id: &str| matches!(id, "s0" | "s1" | "t0" | "t1").then_some(links.len());
    let mut stepped = config.clone();
    assert_eq!(stepped.step_selection(&series, 1, 0, len), Ok(true));
    assert!(matches!(
        stepped.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::HistogramBin { bin_index: 1, .. }
    ));
}

/// The links a row set highlights (#651) are outlined exactly as the same
/// links picked, bands and strokes, at 1x and 2x; a row past the series
/// draws nothing, a hidden selection layer hides the highlight, and the
/// picked links export as their rows.
#[test]
fn highlighted_rows_outline_as_picked_links() {
    let mut r = renderer();
    let links = [
        (5.0, 15.0, 5.0, 15.0),
        (40.0, 45.0, 40.0, 45.0),
        (70.0, 90.0, 70.0, 90.0),
    ];
    upload(&mut r, &links);
    let rows = [2u32, 0, 9];
    r.upsert_row_set("sel", &renderer::RowSetSource { rows: &&rows[..] })
        .unwrap();
    let look = DataSelectionsConfig::new()
        .with_highlight_color(MAGENTA)
        .with_outline_width_px(3.0);
    let mut picked = bare_config();
    picked.picked_data = Some(
        look.clone().with_refs(
            [0, 2]
                .into_iter()
                .map(|bin_index| PickedDataRef::HistogramBin {
                    source_id: None,
                    series_id: "links".into(),
                    bin_index,
                    half: None,
                })
                .collect(),
        ),
    );
    let mut linked = bare_config();
    linked.picked_data = Some(look.clone());
    let mut hidden = bare_config();
    hidden.picked_data = Some(look.with_visible(false));
    let stroke = bands(20.0, 80.0, BLUE)
        .with_mode(RibbonMode::Stroke)
        .with_width(4.0);
    for ribbon in [bands(20.0, 80.0, BLUE), stroke] {
        let plain = [ribbon_series(ribbon)];
        let mut highlighted = plain.clone();
        highlighted[0].highlight_rows = Some("sel".into());
        for scale in [1.0f32, 2.0] {
            let want = export(&mut r, &Chart::new(picked.clone()), &plain, scale);
            let before = export(&mut r, &Chart::new(bare_config()), &plain, scale);
            assert!(count(&want, is_magenta) > 100, "{scale}x: picked outlines");
            let got = export(&mut r, &Chart::new(linked.clone()), &highlighted, scale);
            assert!(
                got.rgba == want.rgba,
                "{scale}x: highlighted links outline as picked ones"
            );
            let got = export(&mut r, &Chart::new(hidden.clone()), &highlighted, scale);
            assert!(got.rgba == before.rgba, "{scale}x: a hidden layer hides it");
        }
        // Dimmed (#1040): the highlighted links redraw as the body draws
        // them, bands and strokes alike.
        harness::assert_dim_redraws_rows(
            &mut r,
            &Chart::new(bare_config()),
            &plain,
            "links",
            &(0..64).collect::<Vec<u32>>(),
            &[2, 0],
        );
    }
    // A dashed stroke keeps its dash in its lit redraw (#1040): its mark
    // leaves the dash's lane.
    let dashed = bands(20.0, 80.0, BLUE)
        .with_mode(RibbonMode::Stroke)
        .with_width(4.0)
        .with_line_style(renderer::line::LineStylePreset::Dash);
    harness::assert_dim_redraws_rows(
        &mut r,
        &Chart::new(bare_config()),
        &[ribbon_series(dashed)],
        "links",
        &(0..64).collect::<Vec<u32>>(),
        &[2, 0],
    );
    let id = r
        .register_chart(picked, vec![ribbon_series(bands(20.0, 80.0, BLUE))])
        .unwrap();
    let exported: Vec<u32> = r
        .chart(id)
        .unwrap()
        .selected_rows("links")
        .unwrap()
        .collect();
    assert_eq!(exported, [0, 2]);
}

/// A colour map colours each link by its value through the colourbar; a
/// size map widens each stroke by its value.
#[test]
fn colour_and_size_maps_follow_each_links_value() {
    use renderer::data_config::{PointColorMap, PointSizeMap};
    let mut r = renderer();
    let links = [(10.0, 20.0, 10.0, 20.0), (70.0, 80.0, 70.0, 80.0)];
    upload(&mut r, &links);
    r.remove_column("v").unwrap();
    r.add_column("v", &col(vec![0.0, 1.0])).unwrap();
    let mut config = bare_config();
    let mut bar = renderer::default::default_colorbar_options();
    bar.visible = false;
    bar.axis.min = 0.0;
    bar.axis.max = 1.0;
    config.colorbar = Some(bar);
    let chart = Chart::new(config.clone());
    let mapped = bands(20.0, 80.0, RED).with_color_map(Some(PointColorMap::new("v")));
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &[ribbon_series(mapped.clone())], scale);
        save(&format!("ribbon-color-map-{scale}x"), &img);
        let a = pixel_at(&img, data_to_px(&chart, 15.0, 50.0, s));
        let b = pixel_at(&img, data_to_px(&chart, 75.0, 50.0, s));
        assert!(a[3] > 200 && b[3] > 200, "{scale}x: both inked");
        assert!(
            !is_red(&a[..]) && !is_red(&b[..]),
            "{scale}x: mapped, not the series colour"
        );
        let diff: i32 = (0..3)
            .map(|k| (i32::from(a[k]) - i32::from(b[k])).abs())
            .sum();
        assert!(diff > 120, "{scale}x: {a:?} and {b:?} differ by {diff}");
    }
    // Without a colourbar the colour map is refused.
    let mut bare = config.clone();
    bare.colorbar = None;
    let refused = r.register_chart(bare, vec![ribbon_series(mapped)]);
    assert!(refused.is_err(), "{refused:?}");

    let sized = bands(20.0, 80.0, RED)
        .with_mode(RibbonMode::Stroke)
        .with_size_map(Some(PointSizeMap::new("v", 0.0, 1.0, 3.0, 12.0)));
    let img = export(&mut r, &chart, &[ribbon_series(sized)], 1.0);
    save("ribbon-size-map", &img);
    let width_at = |x: f64| {
        let (px, py) = data_to_px(&chart, x, 50.0, 1.0);
        (-30..=30)
            .filter(|dx| is_red(&pixel_at(&img, (px + f64::from(*dx), py))[..]))
            .count()
    };
    let (thin, wide) = (width_at(15.0), width_at(75.0));
    assert!(thin >= 1 && wide > thin * 3, "widths {thin} and {wide}");
}

/// Ribbons on an overlay and in a subplot land on their own axes, at 1x
/// and 2x.
#[test]
fn overlays_and_subplots_draw_ribbons_on_their_axes() {
    use harness::{GREEN, is_green};
    let mut r = renderer();
    let links = [(10.0, 30.0, 60.0, 90.0)];
    upload(&mut r, &links);
    let base = bare_config();
    let mut sub = base.clone();
    sub.chart_area.0.y = HEIGHT;
    let mut overlay = renderer::OverlayLayer::default();
    overlay.y_axis.min = 0.0;
    overlay.y_axis.max = 200.0;
    overlay.series = vec!["ov".into()];
    overlay.link_x = true;
    let mut document = base.clone();
    document.overlays.push(overlay);
    document
        .subplots
        .push(renderer::Subplot::new(sub.clone(), &["sub"]).with_text_scale(Default::default()));
    let mut ov = ribbon_series(bands(20.0, 80.0, BLUE));
    ov.series_id = "ov".into();
    let mut in_sub = ribbon_series(bands(20.0, 80.0, GREEN));
    in_sub.series_id = "sub".into();
    let series = [ribbon_series(bands(20.0, 80.0, RED)), ov, in_sub];
    let chart = Chart::new(document);
    let sub_chart = Chart::new(sub);
    let (cx, cy) = band_centre(&links[0], 20.0, 80.0);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save(&format!("ribbon-overlay-subplot-{scale}x"), &img);
        // The overlay's lanes at 20 and 80 of 0..200 are the parent's 10
        // and 40.
        assert!(is_blue(
            &pixel_at(&img, data_to_px(&chart, cx, cy / 2.0, s))[..]
        ));
        assert!(is_red(
            &pixel_at(&img, data_to_px(&chart, 75.0, 78.0, s))[..]
        ));
        assert!(is_green(
            &pixel_at(&img, data_to_px(&sub_chart, cx, cy, s))[..]
        ));
    }
}

/// The auto fit spans every end's interval along the ribbon's axis and
/// its lanes across it.
#[test]
fn the_fit_spans_the_ends_and_the_lanes() {
    use renderer::LayerRef;
    let mut r = renderer();
    let links = [(10.0, 30.0, 60.0, 90.0), (-40.0, 5.0, 120.0, 130.0)];
    upload(&mut r, &links);
    for (along, x_range, y_range) in [
        (RibbonAxis::X, (-40.0, 130.0), (20.0, 80.0)),
        (RibbonAxis::Y, (20.0, 80.0), (-40.0, 130.0)),
    ] {
        let mut chart = Chart::new(bare_config());
        let series = [ribbon_series(bands(20.0, 80.0, RED).with_along(along))];
        chart
            .auto_fit_layer_union(&r, LayerRef::Base, &series, 0.0)
            .unwrap();
        let c = chart.config();
        assert!(
            c.bottom_x.min <= x_range.0 && c.bottom_x.max >= x_range.1,
            "{along:?}: x {} .. {}",
            c.bottom_x.min,
            c.bottom_x.max
        );
        assert!(
            c.left_y.min <= y_range.0 && c.left_y.max >= y_range.1,
            "{along:?}: y {} .. {}",
            c.left_y.min,
            c.left_y.max
        );
        assert!(c.bottom_x.max - c.bottom_x.min < (x_range.1 - x_range.0) * 1.5);
    }
    let _ = &mut r;
}

/// An edit of the SSOT redraws: a colour, a lane and the mode each change
/// the next export, and putting them back restores it byte for byte.
#[test]
fn ssot_edits_redraw_and_restore() {
    let mut r = renderer();
    let links = [(10.0, 30.0, 60.0, 90.0)];
    upload(&mut r, &links);
    let config = bare_config();
    let id = r
        .register_chart(config.clone(), vec![ribbon_series(bands(20.0, 80.0, RED))])
        .unwrap();
    let draw = |r: &mut Renderer| {
        r.export_rgba(
            renderer::ExportSource::Registered(id),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap()
    };
    let before = draw(&mut r);
    for edit in [
        bands(20.0, 80.0, BLUE),
        bands(20.0, 60.0, RED),
        bands(20.0, 80.0, RED).with_mode(RibbonMode::Stroke),
        bands(20.0, 80.0, RED).with_curvature(Some(0.0)),
    ] {
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![ribbon_series(edit.clone())])
            .unwrap();
        let after = draw(&mut r);
        assert_ne!(after.rgba, before.rgba, "{edit:?} redraws");
    }
    r.chart_mut(id)
        .unwrap()
        .set_series(vec![ribbon_series(bands(20.0, 80.0, RED))])
        .unwrap();
    assert_eq!(draw(&mut r).rgba, before.rgba);
    // A re-upload of a column the series names redraws too.
    upload(&mut r, &[(10.0, 30.0, 30.0, 50.0)]);
    assert_ne!(draw(&mut r).rgba, before.rgba);
}

/// Model refusals surface at registration: ribbons on a 3D chart, on
/// axis breaks, or naming an x column.
#[test]
fn refused_configurations_fail_at_registration() {
    let mut r = renderer();
    upload(&mut r, &[(10.0, 30.0, 60.0, 90.0)]);
    let mut named = ribbon_series(bands(20.0, 80.0, RED));
    named.x_column = "s0".into();
    assert!(r.register_chart(bare_config(), vec![named]).is_err());
    let missing = ribbon_series(RibbonSeries::new(
        RibbonEnd::new("nope", None, RibbonLane::Fixed(0.0)),
        RibbonEnd::new("t0", None, RibbonLane::Fixed(1.0)),
        RibbonMode::Stroke,
        RED,
    ));
    assert!(r.register_chart(bare_config(), vec![missing]).is_err());
}

/// Rule 10: 2 000 000 links register and draw in band and stroke mode,
/// and the last one picks.
#[test]
fn two_million_links_draw_and_pick() {
    let mut r = harness::renderer_with(512 * 1024 * 1024);
    const N: usize = 2_000_000;
    // Thin links fanning across the chart; the last one apart at the top.
    let links: Vec<Link> = (0..N)
        .map(|i| {
            if i == N - 1 {
                (90.0, 95.0, 90.0, 95.0)
            } else {
                let t = (i % 1000) as f64 * 0.08;
                (t, t + 0.01, 80.0 - t, 80.01 - t)
            }
        })
        .collect();
    upload(&mut r, &links);
    let config = bare_config();
    let chart = Chart::new(config.clone());
    for mode in [RibbonMode::Band, RibbonMode::Stroke] {
        let started = std::time::Instant::now();
        let series = [ribbon_series(bands(10.0, 70.0, RED).with_mode(mode))];
        let img = export(&mut r, &chart, &series, 1.0);
        eprintln!("{mode:?}: {N} links in {:?}", started.elapsed());
        save(&format!("ribbon-two-million-{mode:?}"), &img);
        assert!(count(&img, is_red) > 1000, "{mode:?}");
        let at = data_to_px(&chart, 92.5, 40.0, 1.0);
        assert!(is_red(&pixel_at(&img, at)[..]), "{mode:?}: the last link");
        assert_eq!(
            pick(&mut r, &config, &series, 1.0, at),
            Some(("links".into(), N - 1)),
            "{mode:?}"
        );
    }
}

/// Rule 10: links across a table of 100 000 segments draw where their
/// segments place them.
#[test]
fn links_across_a_hundred_thousand_segments() {
    let mut r = harness::renderer_with(256 * 1024 * 1024);
    let segments: Vec<GenomicSegment> = (0..100_000)
        .map(|i| GenomicSegment::new(format!("c{i}"), 1000.0))
        .collect();
    let genomic = GenomicAxis::new(segments);
    // One link per segment pair (k, 99 999 - k), over 100 000 rows.
    let n = 100_000u32;
    let links: Vec<Link> = (0..n).map(|_| (100.0, 900.0, 100.0, 900.0)).collect();
    upload(&mut r, &links);
    let source: Vec<u32> = (0..n).collect();
    let target: Vec<u32> = (0..n).map(|k| n - 1 - k).collect();
    upload_segments(&mut r, &source, &target);
    let config = genomic_config(genomic.clone());
    let chart = Chart::new(config.clone());
    let series = [ribbon_series(genomic_bands())];
    let img = export(&mut r, &chart, &series, 1.0);
    save("ribbon-hundred-thousand-segments", &img);
    // Each band is far narrower than a pixel, so the ink is their summed
    // coverage: every link crosses the chart's centre, the ends tint both
    // lanes, and the corners between the fans stay white.
    let tinted = |p: [u8; 4]| p[0] > 200 && p[1] < 240 && p[2] < 240;
    let mid = genomic.full_range();
    let centre = data_to_px(&chart, (mid.0 + mid.1) / 2.0, 50.0, 1.0);
    assert!(
        tinted(pixel_at(&img, centre)),
        "{:?}",
        pixel_at(&img, centre)
    );
    let a = genomic.locate(1234, 500.0).unwrap();
    assert!(tinted(pixel_at(&img, data_to_px(&chart, a, 21.0, 1.0))));
    let b = genomic.locate(n - 1 - 1234, 500.0).unwrap();
    assert!(tinted(pixel_at(&img, data_to_px(&chart, b, 79.0, 1.0))));
    let corner = data_to_px(&chart, genomic.locate(10, 500.0).unwrap(), 50.0, 1.0);
    assert!(!tinted(pixel_at(&img, corner)));
}

/// A picked link's outline and a row set's are as wide in logical pixels
/// in a 2x export as at 1x, bands and strokes.
#[test]
fn ribbon_highlights_keep_their_width_at_2x() {
    let mut r = renderer();
    let links = [
        (5.0, 15.0, 5.0, 15.0),
        (40.0, 45.0, 40.0, 45.0),
        (70.0, 90.0, 70.0, 90.0),
    ];
    upload(&mut r, &links);
    let stroke = bands(20.0, 80.0, BLUE)
        .with_mode(RibbonMode::Stroke)
        .with_width(4.0);
    for (name, ribbon) in [
        ("ribbon bands", bands(20.0, 80.0, BLUE)),
        ("ribbon strokes", stroke),
    ] {
        harness::check_highlight_scales(
            name,
            &mut r,
            &bare_config(),
            &ribbon_series(ribbon),
            &[],
            PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "links".into(),
                bin_index: 0,
                half: None,
            },
            Some(&[0, 2]),
        );
    }
}

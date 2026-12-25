//! Genomic coordinate axes (`AxisOptions::genomic`, #645) through the
//! public renderer API: a point is drawn at its segment's start plus its
//! position, on the x or the y axis, at 1x and 2x.
//!
//! House pattern (mirrors `ternary_render.rs`): one process-wide device, a
//! renderer per test, and assertions that name the pixel a sample lands on
//! through the segment table's own layout (`GenomicAxis::locate`), so a
//! wrong start, order or gap fails rather than passes.

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    MAGENTA, RED, col, count, data_to_px, export, is_magenta, is_red_soft as is_red, markers,
    pixel_at, renderer_bgra as renderer, save,
};

use harness::ShowForPick as _;
use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::genomic::{GenomicAxis, GenomicSegment};
use renderer::layout::{ChartArea, Rect};
use renderer::{Chart, Config, Renderer, SeriesConfig};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

/// Three segments of 100, 50 and 80 units.
fn table() -> GenomicAxis {
    GenomicAxis::new(vec![
        GenomicSegment::new("chr1", 100.0),
        GenomicSegment::new("chr2", 50.0),
        GenomicSegment::new("chr3", 80.0),
    ])
}

/// A chart with no grid, legend, axes or labels, so the only red ink is
/// the series, whose `bottom_x` is `genomic` over its full range.
fn bare_config(genomic: GenomicAxis) -> Config {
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
    let (min, max) = genomic.full_range();
    config.bottom_x.min = min;
    config.bottom_x.max = max;
    config.bottom_x.genomic = Some(genomic);
    config
}

fn upload(r: &mut Renderer, rows: &[(u32, f64, f64)]) {
    for id in ["seg", "pos", "val"] {
        r.remove_column(id).expect("remove");
    }
    let seg: Vec<u32> = rows.iter().map(|r| r.0).collect();
    r.add_columns(&[
        ("seg", &seg as &dyn renderer::ColumnSource),
        (
            "pos",
            &col(rows.iter().map(|r| r.1).collect()) as &dyn renderer::ColumnSource,
        ),
        (
            "val",
            &col(rows.iter().map(|r| r.2).collect()) as &dyn renderer::ColumnSource,
        ),
    ])
    .expect("upload");
}

fn series() -> SeriesConfig {
    markers("points", "pos", "val", RED).with_x_segment_column(Some("seg".into()))
}

/// Each point lands at its segment's start plus its position, at 1x and
/// 2x, and not at its bare position.
#[test]
fn points_land_at_their_segment_start_plus_position() {
    let mut r = renderer();
    let rows = [(0, 50.0, 50.0), (1, 25.0, 30.0), (2, 10.0, 70.0)];
    upload(&mut r, &rows);
    let config = bare_config(table());
    let chart = Chart::new(config.clone());
    let genomic = config.bottom_x.genomic.clone().unwrap();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[series()], scale);
        save(&format!("genomic-points-{scale}x"), &img);
        for &(seg, pos, val) in &rows {
            let g = genomic.locate(seg, pos).expect("drawn");
            let at = data_to_px(&chart, g, val, f64::from(scale));
            assert!(
                is_red(&pixel_at(&img, at)[..]),
                "segment {seg} position {pos} at {at:?} ({scale}x)"
            );
        }
        // The second and third points are not at their bare positions.
        for &(_, pos, val) in &rows[1..] {
            let at = data_to_px(&chart, pos, val, f64::from(scale));
            assert!(!is_red(&pixel_at(&img, at)[..]), "bare {pos} at {scale}x");
        }
        assert!(count(&img, is_red) > 0);
    }
}

/// The GPU pick at `at` (canvas pixels at `scale`) of a chart registered
/// with `series`: the series and index of the point hit.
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
        Some(renderer::PickedData::Point {
            series_id,
            point_index,
            ..
        }) => Some((series_id, point_index)),
        None => None,
        Some(other) => panic!("picked {other:?}"),
    }
}

/// A click on a point picks it where it is drawn, at its segment's start
/// plus its position, at 1x and 2x; its bare position picks nothing.
#[test]
fn a_point_picks_where_it_is_drawn() {
    let mut r = renderer();
    let rows = [(0, 50.0, 50.0), (1, 25.0, 30.0), (2, 10.0, 70.0)];
    upload(&mut r, &rows);
    let config = bare_config(table());
    let chart = Chart::new(config.clone());
    let genomic = config.bottom_x.genomic.clone().unwrap();
    for scale in [1.0f32, 2.0] {
        for (index, &(seg, pos, val)) in rows.iter().enumerate() {
            let g = genomic.locate(seg, pos).unwrap();
            let at = data_to_px(&chart, g, val, f64::from(scale));
            assert_eq!(
                pick(&mut r, &config, &[series()], scale, at),
                Some(("points".into(), index)),
                "row {index} at {scale}x"
            );
        }
        let bare = data_to_px(&chart, 10.0, 70.0, f64::from(scale));
        assert_eq!(pick(&mut r, &config, &[series()], scale, bare), None);
    }
}

/// The picked point's ring is drawn around its marker where the marker
/// paints, at 1x and 2x, and stepping the selection moves to the next row.
#[test]
fn the_picked_point_ring_is_on_its_marker_and_steps() {
    let mut r = renderer();
    let rows = [(0, 50.0, 50.0), (1, 25.0, 30.0), (2, 10.0, 70.0)];
    upload(&mut r, &rows);
    let mut config = bare_config(table());
    config.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "points".into(),
                point_index: 1,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0)
            .with_point_radius_extra_px(3.0),
    );
    let chart = Chart::new(config.clone());
    let genomic = config.bottom_x.genomic.clone().unwrap();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[series()], scale);
        save(&format!("genomic-ring-{scale}x"), &img);
        let (seg, pos, val) = rows[1];
        let (cx, cy) = data_to_px(
            &chart,
            genomic.locate(seg, pos).unwrap(),
            val,
            f64::from(scale),
        );
        let mut found = 0;
        let mut far = 0;
        for (i, p) in img.rgba.chunks_exact(4).enumerate() {
            if !is_magenta(p) {
                continue;
            }
            let (x, y) = (
                (i as u32 % img.width) as f64 + 0.5,
                (i as u32 / img.width) as f64 + 0.5,
            );
            if (x - cx).hypot(y - cy) < 24.0 * f64::from(scale) {
                found += 1;
            } else {
                far += 1;
            }
        }
        assert!(found > 20, "{scale}x: {found} ring pixels at the marker");
        assert_eq!(far, 0, "{scale}x: ring pixels away from the marker");
    }
    let len = |id: &str| matches!(id, "seg" | "pos" | "val").then_some(rows.len());
    let mut stepped = config.clone();
    assert_eq!(stepped.step_selection(&[series()], 1, 0, len), Ok(true));
    assert!(matches!(
        stepped.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { point_index: 2, .. }
    ));
}

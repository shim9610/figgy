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
    RED, col, count, data_to_px, export, is_red_soft as is_red, markers, pixel_at,
    renderer_bgra as renderer, save,
};

use renderer::config::TickVisibility;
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

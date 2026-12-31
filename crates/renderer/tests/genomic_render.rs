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
use test_gpu::BlockOn as _;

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
        })
        | Some(renderer::PickedData::HistogramBin {
            series_id,
            bin_index: point_index,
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

/// The rows a genomic series highlights (#651) are ringed as picked rows
/// are, on their segments, for markers and a line's anchors, at 1x and 2x.
#[test]
fn highlighted_rows_ring_as_picked_rows() {
    let mut r = renderer();
    let rows = [(0, 50.0, 50.0), (1, 25.0, 30.0), (2, 10.0, 70.0)];
    upload(&mut r, &rows);
    let set = vec![2u32, 1];
    r.upsert_row_set("sel", &renderer::RowSetSource { rows: &set })
        .unwrap();
    for series in [series(), genomic_line(None, false)] {
        let look = || {
            DataSelectionsConfig::new()
                .with_highlight_color(MAGENTA)
                .with_outline_width_px(3.0)
                .with_point_radius_extra_px(3.0)
        };
        let mut picked = bare_config(table());
        picked.picked_data = Some(
            look().with_refs(
                set.iter()
                    .map(|&row| PickedDataRef::Point {
                        source_id: None,
                        series_id: series.series_id.clone(),
                        point_index: row as usize,
                    })
                    .collect(),
            ),
        );
        let mut linked = bare_config(table());
        linked.picked_data = Some(look());
        let highlighted = series.clone().with_highlight_rows(Some("sel".into()));
        for scale in [1.0f32, 2.0] {
            let want = export(
                &mut r,
                &Chart::new(picked.clone()),
                &[series.clone()],
                scale,
            );
            let plain = export(
                &mut r,
                &Chart::new(bare_config(table())),
                &[series.clone()],
                scale,
            );
            assert!(want.rgba != plain.rgba, "{scale}x: the picked rings draw");
            let got = export(
                &mut r,
                &Chart::new(linked.clone()),
                &[highlighted.clone()],
                scale,
            );
            assert!(
                want.rgba == got.rgba,
                "{scale}x: highlighted rows ring as picked rows"
            );
        }
    }
}

/// The axis names each drawn segment at its midpoint and ticks the
/// boundaries between them, at 1x and 2x; the tick labels are hit-tested
/// decorations like any other axis' labels.
#[test]
fn the_axis_names_its_segments_and_ticks_their_boundaries() {
    let mut r = renderer();
    let rows = [(0, 50.0, 50.0), (1, 25.0, 30.0), (2, 10.0, 70.0)];
    upload(&mut r, &rows);
    let mut config = bare_config(table().with_gap_fraction(0.06));
    config.bottom_x.label_style.visible = true;
    config.bottom_x.line_visible = true;
    config.bottom_x.tick = TickVisibility::Outside;
    let chart = Chart::new(config.clone());
    let genomic = config.bottom_x.genomic.clone().unwrap();
    assert_eq!(
        renderer::chrome::major_tick_values(&config.bottom_x),
        genomic.boundaries().collect::<Vec<_>>()
    );
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[series()], scale);
        save(&format!("genomic-axis-{scale}x"), &img);
    }
    // A click on each segment's name selects the axis' tick labels, which
    // the host drags as any axis' labels.
    let map = renderer::HitMap::standard_chart();
    let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
    let selection = renderer::AxisLabelElement {
        side: renderer::layout::Side::Bottom,
    };
    use renderer::{Selectable as _, SelectionGeometry as _};
    let box_ = selection.selection_box(&config, &measure).unwrap().rect();
    let below = box_.y + box_.height * 0.5;
    for (name, middle) in genomic.labels() {
        let (x, _) = data_to_px(&chart, middle, 0.0, 1.0);
        let id = map
            .hit_test(&config, &measure, x as f32, below)
            .unwrap_or_else(|| panic!("{name}'s label at {x}"));
        assert_eq!(map.get(id).unwrap().element_id(), selection.element_id());
    }
}

/// The auto-fit of a genomic axis spans its drawn segments with half a gap
/// at each end, whatever positions the rows hold; the y axis fits its data
/// as before.
#[test]
fn the_fit_spans_the_drawn_segments() {
    let genomic = table().with_gap_fraction(0.1);
    let mut config = bare_config(genomic.clone());
    config.bottom_x.min = 3.0;
    config.bottom_x.max = 4.0;
    let mut chart = Chart::new(config);
    chart.auto_fit_x_extent(&renderer::FitExtent::point(25.0), 0.05);
    let (min, max) = genomic.full_range();
    assert_eq!(
        (chart.config().bottom_x.min, chart.config().bottom_x.max),
        (min, max)
    );
    // Hiding a segment fits to the ones still drawn.
    let shown = genomic.with_order(Some(vec![2, 0].into()));
    let mut config = chart.config().clone();
    config.bottom_x.genomic = Some(shown.clone());
    let mut chart = Chart::new(config);
    chart.auto_fit_x_extent(&renderer::FitExtent::point(25.0), 0.05);
    assert_eq!(chart.config().bottom_x.max, shown.full_range().1);
}

/// On a polar chart the angle axis winds the genome once round the
/// circle: each point lands at its angle, and the segment names ring it.
#[test]
fn a_polar_chart_winds_the_genome_round_the_circle() {
    let mut r = renderer();
    let rows = [(0, 50.0, 50.0), (1, 25.0, 80.0), (2, 10.0, 70.0)];
    upload(&mut r, &rows);
    let genomic = table().with_gap_fraction(0.06);
    let mut config = bare_config(genomic.clone());
    config.set_polar(Some(renderer::PolarOptions::default()));
    config.bottom_x.label_style.visible = true;
    config.left_y.min = 0.0;
    config.left_y.max = 100.0;
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[series()], scale);
        save(&format!("genomic-polar-{scale}x"), &img);
        let scaled = chart.config().scaled(scale);
        let g = scaled.polar_geometry().unwrap();
        let map = scaled.polar_angle_map().unwrap();
        for &(seg, pos, val) in &rows {
            let angle = map.screen_angle(genomic.locate(seg, pos).unwrap());
            let radius = f64::from(g.radius) * val / 100.0;
            let at = [
                f64::from(g.center[0]) + angle.cos() * radius,
                f64::from(g.center[1]) - angle.sin() * radius,
            ];
            assert!(
                is_red(&pixel_at(&img, (at[0], at[1]))[..]),
                "segment {seg} at {at:?} ({scale}x)"
            );
        }
    }
}

/// A segment the order leaves out draws none of its rows, and the ones
/// after it close up; a reorder moves each row with its segment. The
/// columns stay as uploaded.
#[test]
fn a_hidden_segment_draws_none_of_its_rows_and_a_reorder_moves_them() {
    let mut r = renderer();
    let rows = [(0, 50.0, 50.0), (1, 25.0, 30.0), (2, 10.0, 70.0)];
    upload(&mut r, &rows);
    for order in [vec![0u32, 2], vec![2, 1, 0]] {
        let genomic = table().with_order(Some(order.clone().into()));
        let config = bare_config(genomic.clone());
        let chart = Chart::new(config);
        for scale in [1.0f32, 2.0] {
            let img = export(&mut r, &chart, &[series()], scale);
            save(&format!("genomic-order-{order:?}-{scale}x"), &img);
            for &(seg, pos, val) in &rows {
                match genomic.locate(seg, pos) {
                    Some(g) => {
                        let at = data_to_px(&chart, g, val, f64::from(scale));
                        assert!(
                            is_red(&pixel_at(&img, at)[..]),
                            "{order:?}: segment {seg} at {at:?} ({scale}x)"
                        );
                    }
                    None => {
                        // Where it would land in table order.
                        let g = table().locate(seg, pos).unwrap();
                        let at = data_to_px(&chart, g, val, f64::from(scale));
                        assert!(
                            !is_red(&pixel_at(&img, at)[..]),
                            "{order:?}: hidden segment {seg} drawn ({scale}x)"
                        );
                    }
                }
            }
            let drawn = rows
                .iter()
                .filter(|row| genomic.locate(row.0, row.1).is_some())
                .count();
            assert_eq!(drawn, if order.len() == 2 { 2 } else { 3 });
        }
    }
}

/// Positions one base pair apart near 3.1 billion land one base pair
/// apart: the start and the position are added as an exact pair, so a
/// 40 bp window over the end of a human-sized genome resolves each base
/// at 1x and 2x (one f32 would round them 256 bp at a time).
#[test]
fn one_base_pair_resolves_near_three_billion() {
    let mut r = renderer();
    // 24 segments, 3.1e9 in all; the last one 60 Mbp.
    let mut segments: Vec<GenomicSegment> = (0..23)
        .map(|i| GenomicSegment::new(format!("chr{}", i + 1), (3.1e9 - 6.0e7) / 23.0))
        .collect();
    segments.push(GenomicSegment::new("chrY", 6.0e7));
    let genomic = GenomicAxis::new(segments);
    let base = 5.9e7 + 3.0;
    let rows: Vec<(u32, f64, f64)> = (0..4)
        .map(|i| (23, base + 10.0 + f64::from(i), 50.0))
        .collect();
    upload(&mut r, &rows);
    let mut config = bare_config(genomic.clone());
    let start = genomic.locate(23, base).unwrap();
    assert!(start > 3.0e9);
    config.bottom_x.min = start;
    config.bottom_x.max = start + 40.0;
    let chart = Chart::new(config);
    use renderer::data_config::{DataScatterStyleConfig, ScatterShape, XySeries};
    let tiny = SeriesConfig::new(
        "points",
        "pos",
        "val",
        renderer::DataRenderType::Xy(XySeries::scatter(
            DataScatterStyleConfig::new()
                .with_point_color(RED)
                .with_point_shape(ScatterShape::SquareFilled)
                .with_point_size(3.0),
        )),
    )
    .with_x_segment_column(Some("seg".into()));
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&tiny), scale);
        save(&format!("genomic-1bp-{scale}x"), &img);
        for &(seg, pos, val) in &rows {
            let g = genomic.locate(seg, pos).unwrap();
            let at = data_to_px(&chart, g, val, f64::from(scale));
            assert!(
                is_red(&pixel_at(&img, at)[..]),
                "{pos} at {at:?} ({scale}x)"
            );
            let between = data_to_px(&chart, g + 0.5, val, f64::from(scale));
            assert!(
                !is_red(&pixel_at(&img, between)[..]),
                "{pos} + 0.5 bp at {between:?} is ink ({scale}x)"
            );
        }
    }
}

/// A table of 100 000 segments and 1 000 000 rows draws every row and
/// picks one (rule 10: no count limit on segments or rows).
#[test]
fn a_hundred_thousand_segments_and_a_million_rows_draw_and_pick() {
    let mut r = harness::renderer_with(256 * 1024 * 1024);
    let segments: Vec<GenomicSegment> = (0..100_000)
        .map(|i| GenomicSegment::new(format!("c{i}"), 1000.0))
        .collect();
    let genomic = GenomicAxis::new(segments);
    // Ten rows per segment, all at value 50 except row 500 005 at 80.
    let rows: Vec<(u32, f64, f64)> = (0..1_000_000u32)
        .map(|i| {
            (
                i / 10,
                f64::from(i % 10) * 100.0 + 50.0,
                if i == 500_005 { 80.0 } else { 50.0 },
            )
        })
        .collect();
    upload(&mut r, &rows);
    let config = bare_config(genomic.clone());
    let chart = Chart::new(config.clone());
    let img = export(&mut r, &chart, &[series()], 1.0);
    save("genomic-million-1x", &img);
    // The rows cover the plot width along y = 50.
    let (left, y) = data_to_px(&chart, genomic.locate(0, 50.0).unwrap(), 50.0, 1.0);
    let (right, _) = data_to_px(&chart, genomic.locate(99_999, 850.0).unwrap(), 50.0, 1.0);
    // The last column sits on the data area's right edge, where the clip
    // cuts the marker.
    for k in 0..10 {
        let x = left + (right - left) * f64::from(k) / 10.0;
        assert!(is_red(&pixel_at(&img, (x, y))[..]), "row ink at x {x}");
    }
    let (seg, pos, val) = rows[500_005];
    let at = data_to_px(&chart, genomic.locate(seg, pos).unwrap(), val, 1.0);
    assert!(is_red(&pixel_at(&img, at)[..]), "row 500 005");
    assert_eq!(
        pick(&mut r, &config, &[series()], 1.0, at),
        Some(("points".into(), 500_005))
    );
}

/// A series on an overlay that links x and one in a subplot whose own
/// `bottom_x` is genomic (sharing the table's allocation) land at their
/// genome coordinates, at 1x and 2x.
#[test]
fn overlays_and_subplots_place_rows_on_their_genomic_axis() {
    use harness::{BLUE, GREEN, is_blue, is_green};
    let mut r = renderer();
    let rows = [(0, 50.0, 50.0), (1, 25.0, 30.0), (2, 10.0, 70.0)];
    upload(&mut r, &rows);
    r.add_column("oy", &col(vec![140.0, 20.0, 100.0])).unwrap();
    let base = bare_config(table());
    let genomic = base.bottom_x.genomic.clone().unwrap();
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
    let series = [
        series(),
        markers("ov", "pos", "oy", BLUE).with_x_segment_column(Some("seg".into())),
        markers("sub", "pos", "val", GREEN).with_x_segment_column(Some("seg".into())),
    ];
    let chart = Chart::new(document.clone());
    let sub_chart = Chart::new(sub);
    let oy = [140.0, 20.0, 100.0];
    for scale in [1.0f32, 2.0] {
        // The whole document: the base panel, its overlay and the subplot.
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save(&format!("genomic-overlay-subplot-{scale}x"), &img);
        for (i, &(seg, pos, val)) in rows.iter().enumerate() {
            let g = genomic.locate(seg, pos).unwrap();
            let at = data_to_px(&chart, g, val, f64::from(scale));
            assert!(is_red(&pixel_at(&img, at)[..]), "base row {i} ({scale}x)");
            // The overlay's own y over 0..200 is the parent's 0..100 halved.
            let at = data_to_px(&chart, g, oy[i] / 2.0, f64::from(scale));
            assert!(
                is_blue(&pixel_at(&img, at)[..]),
                "overlay row {i} ({scale}x)"
            );
            let at = data_to_px(&sub_chart, g, val, f64::from(scale));
            assert!(
                is_green(&pixel_at(&img, at)[..]),
                "subplot row {i} ({scale}x)"
            );
        }
    }
}

/// A stroke on the genomic axis, `fill` beneath it, `dashed` or solid.
fn genomic_line(fill: Option<renderer::data_config::LineFill>, dashed: bool) -> SeriesConfig {
    use renderer::data_config::{DataLineStyleConfig, DataRenderType, LineInterpolation, XySeries};
    use renderer::line::LineStylePreset;
    SeriesConfig::new(
        "coverage",
        "pos",
        "val",
        DataRenderType::Xy(XySeries::line(
            DataLineStyleConfig::new()
                .with_line_style(if dashed {
                    LineStylePreset::Dash
                } else {
                    LineStylePreset::Solid
                })
                .with_line_color(RED)
                .with_line_width(3.0)
                .with_fill_color(fill.as_ref().map(|_| MAGENTA))
                .with_fill(fill)
                .with_interpolation(LineInterpolation::Linear),
        )),
    )
    .with_x_segment_column(Some("seg".into()))
}

/// A line on the genomic x is stroked between its rows' drawn genome
/// coordinates, and its fill reaches down to the baseline under it, at 1x
/// and 2x; nothing is drawn at the rows' bare positions.
#[test]
fn a_line_and_its_fill_follow_the_genomic_axis() {
    use renderer::data_config::LineFill;
    let mut r = renderer();
    // Three rows on chr2 and two on chr3, rising then flat.
    let rows = [
        (1, 5.0, 40.0),
        (1, 25.0, 60.0),
        (1, 45.0, 60.0),
        (2, 10.0, 60.0),
        (2, 70.0, 60.0),
    ];
    upload(&mut r, &rows);
    let config = bare_config(table());
    let chart = Chart::new(config.clone());
    let genomic = config.bottom_x.genomic.clone().unwrap();
    for scale in [1.0f32, 2.0] {
        let line = [genomic_line(None, false)];
        let img = export(&mut r, &chart, &line, scale);
        save(&format!("genomic-line-{scale}x"), &img);
        let at = |seg, pos, val| {
            data_to_px(
                &chart,
                genomic.locate(seg, pos).unwrap(),
                val,
                f64::from(scale),
            )
        };
        // Midway along the flat run on chr2 and on chr3, and on the chord
        // that crosses the gap between them.
        for (seg, pos, val) in [(1, 35.0, 60.0), (2, 40.0, 60.0), (1, 15.0, 50.0)] {
            assert!(
                is_red(&pixel_at(&img, at(seg, pos, val))[..]),
                "stroke at segment {seg} position {pos} ({scale}x)"
            );
        }
        // The bare positions lie on chr1, where nothing is drawn.
        for (pos, val) in [(35.0, 60.0), (15.0, 50.0)] {
            let bare = data_to_px(&chart, pos, val, f64::from(scale));
            assert!(!is_red(&pixel_at(&img, bare)[..]), "bare {pos} ({scale}x)");
        }

        let filled = [genomic_line(Some(LineFill::ToBaseline(0.0)), false)];
        let img = export(&mut r, &chart, &filled, scale);
        save(&format!("genomic-fill-{scale}x"), &img);
        for (seg, pos) in [(1, 35.0), (2, 40.0)] {
            assert!(
                is_magenta(&pixel_at(&img, at(seg, pos, 20.0))[..]),
                "fill under segment {seg} position {pos} ({scale}x)"
            );
        }
        let bare = data_to_px(&chart, 35.0, 20.0, f64::from(scale));
        assert!(
            !is_magenta(&pixel_at(&img, bare)[..]),
            "bare fill ({scale}x)"
        );
    }
}

/// A line on a genomic y is stroked between its rows' drawn genome
/// coordinates on y.
#[test]
fn a_line_on_a_genomic_y_follows_it() {
    let mut r = renderer();
    let rows = [(0, 40.0, 20.0), (0, 40.0, 80.0), (2, 40.0, 80.0)];
    upload(&mut r, &rows);
    let mut config = bare_config(table());
    let genomic = config.bottom_x.genomic.take().unwrap();
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 100.0;
    let (min, max) = genomic.full_range();
    config.left_y.min = min;
    config.left_y.max = max;
    config.left_y.genomic = Some(genomic.clone());
    let chart = Chart::new(config.clone());
    // x = the row's value, y = its position on the genomic y.
    let mut line = genomic_line(None, false)
        .with_x_segment_column(None)
        .with_y_segment_column(Some("seg".into()));
    line.x_column = "val".into();
    line.y_column = "pos".into();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&line), scale);
        save(&format!("genomic-line-y-{scale}x"), &img);
        let at = |seg, pos, val: f64| {
            data_to_px(
                &chart,
                val,
                genomic.locate(seg, pos).unwrap(),
                f64::from(scale),
            )
        };
        assert!(
            is_red(&pixel_at(&img, at(0, 40.0, 50.0))[..]),
            "chr1 run ({scale}x)"
        );
        assert!(
            is_red(&pixel_at(&img, at(2, 40.0, 80.0))[..]),
            "chr3 end ({scale}x)"
        );
    }
}

/// A dashed line on the genomic axis breaks along its drawn length: the
/// arc scan places its ends on the axis before it measures, so a long run
/// on chr3 has gaps, and the dash pattern is the same at 2x as at 1x.
#[test]
fn a_dashed_line_is_measured_on_the_genomic_axis() {
    let mut r = renderer();
    let rows = [(0, 5.0, 50.0), (2, 75.0, 50.0)];
    upload(&mut r, &rows);
    let config = bare_config(table());
    let chart = Chart::new(config.clone());
    let genomic = config.bottom_x.genomic.clone().unwrap();
    let dashed = [genomic_line(None, true)];
    let solid = [genomic_line(None, false)];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &dashed, scale);
        save(&format!("genomic-dash-{scale}x"), &img);
        let full = export(&mut r, &chart, &solid, scale);
        // Walk the stroke from the first row to the last and count ink
        // runs: a solid stroke is one run, a dashed one several.
        let a = data_to_px(
            &chart,
            genomic.locate(0, 5.0).unwrap(),
            50.0,
            f64::from(scale),
        );
        let b = data_to_px(
            &chart,
            genomic.locate(2, 75.0).unwrap(),
            50.0,
            f64::from(scale),
        );
        let runs = |img: &renderer::RasterImage| {
            let mut runs = 0;
            let mut inked = false;
            let steps = (b.0 - a.0).round() as i64;
            for k in 4..steps - 4 {
                let now = is_red(&pixel_at(img, (a.0 + k as f64, a.1))[..]);
                if now && !inked {
                    runs += 1;
                }
                inked = now;
            }
            runs
        };
        assert_eq!(runs(&full), 1, "solid ({scale}x)");
        assert!(runs(&img) > 3, "dashed: {} runs ({scale}x)", runs(&img));

        // The same line on a plain axis, its x the rows' genome coordinates
        // computed on the host: the dashes fall on the same pixels.
        let mut plain_config = config.clone();
        plain_config.bottom_x.genomic = None;
        let plain_chart = Chart::new(plain_config);
        let gx: Vec<f64> = rows
            .iter()
            .map(|&(seg, pos, _)| genomic.locate(seg, pos).unwrap())
            .collect();
        renderer::Renderer::remove_column(&mut r, "gx").unwrap();
        r.add_columns(&[("gx", &col(gx) as &dyn renderer::ColumnSource)])
            .unwrap();
        let mut plain = genomic_line(None, true).with_x_segment_column(None);
        plain.x_column = "gx".into();
        let reference = export(&mut r, &plain_chart, &[plain], scale);
        let steps = (b.0 - a.0).round() as i64;
        for k in 4..steps - 4 {
            let at = (a.0 + k as f64, a.1);
            assert_eq!(
                is_red(&pixel_at(&img, at)[..]),
                is_red(&pixel_at(&reference, at)[..]),
                "dash at {at:?} ({scale}x)"
            );
        }
    }
}

/// A click on a genomic line's stroke picks the row nearest the cursor
/// where the stroke is drawn, at 1x and 2x, and the picked row's ring sits
/// on the stroke at its drawn genome coordinate; nothing is picked at the
/// bare positions.
#[test]
fn a_genomic_line_picks_and_rings_where_it_is_drawn() {
    let mut r = renderer();
    let rows = [
        (1, 5.0, 40.0),
        (1, 25.0, 60.0),
        (1, 45.0, 60.0),
        (2, 70.0, 60.0),
    ];
    upload(&mut r, &rows);
    let config = bare_config(table());
    let chart = Chart::new(config.clone());
    let genomic = config.bottom_x.genomic.clone().unwrap();
    let line = [genomic_line(None, false)];
    for scale in [1.0f32, 2.0] {
        let at = |seg, pos, val| {
            data_to_px(
                &chart,
                genomic.locate(seg, pos).unwrap(),
                val,
                f64::from(scale),
            )
        };
        // On the stroke just past row 1 and just before row 3.
        assert_eq!(
            pick(&mut r, &config, &line, scale, at(1, 27.0, 60.0)),
            Some(("coverage".into(), 1)),
            "row 1 ({scale}x)"
        );
        assert_eq!(
            pick(&mut r, &config, &line, scale, at(2, 68.0, 60.0)),
            Some(("coverage".into(), 3)),
            "row 3 ({scale}x)"
        );
        let bare = data_to_px(&chart, 27.0, 60.0, f64::from(scale));
        assert_eq!(
            pick(&mut r, &config, &line, scale, bare),
            None,
            "bare ({scale}x)"
        );
    }

    let mut ringed = config.clone();
    ringed.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "coverage".into(),
                point_index: 2,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0)
            .with_point_radius_extra_px(3.0),
    );
    let chart = Chart::new(ringed.clone());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &line, scale);
        save(&format!("genomic-line-ring-{scale}x"), &img);
        let (cx, cy) = data_to_px(
            &chart,
            genomic.locate(1, 45.0).unwrap(),
            60.0,
            f64::from(scale),
        );
        let mut near = 0;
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
                near += 1;
            } else {
                far += 1;
            }
        }
        assert!(near > 10, "{scale}x: {near} ring pixels at row 2");
        assert_eq!(far, 0, "{scale}x: ring pixels away from row 2");
    }
    let len = |id: &str| matches!(id, "seg" | "pos" | "val").then_some(rows.len());
    let mut stepped = ringed;
    assert_eq!(stepped.step_selection(&line, 1, 0, len), Ok(true));
    assert!(matches!(
        stepped.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { point_index: 3, .. }
    ));
}

/// Gene models as horizontal range bars on a genomic x (#645): rows on
/// tracks 1 and 2, each from its start to its end in its row's segment,
/// with a whisker from its low to its high value.
fn genes_chart() -> (Chart, GenomicAxis) {
    use renderer::data_config::{BarGroups, CategoryBarDirection};
    let mut config = bare_config(table());
    config.left_y.min = 0.0;
    config.left_y.max = 3.0;
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.6)
            .with_bar_gap(0.0),
    ));
    let genomic = config.bottom_x.genomic.clone().unwrap();
    (Chart::new(config), genomic)
}

/// (track, segment, start, end, low, high)
const GENES: [(f64, u32, f64, f64, f64, f64); 2] = [
    (1.0, 1, 10.0, 40.0, 5.0, 45.0),
    (2.0, 2, 5.0, 60.0, 2.0, 70.0),
];

fn upload_genes(r: &mut Renderer, rows: &[(f64, u32, f64, f64, f64, f64)]) {
    for id in ["trk", "gseg", "start", "end", "low", "high"] {
        r.remove_column(id).expect("remove");
    }
    let seg: Vec<u32> = rows.iter().map(|r| r.1).collect();
    let column = |f: fn(&(f64, u32, f64, f64, f64, f64)) -> f64| col(rows.iter().map(f).collect());
    let (trk, start, end, low, high) = (
        column(|r| r.0),
        column(|r| r.2),
        column(|r| r.3),
        column(|r| r.4),
        column(|r| r.5),
    );
    r.add_columns(&[
        ("trk", &trk as &dyn renderer::ColumnSource),
        ("gseg", &seg as &dyn renderer::ColumnSource),
        ("start", &start as &dyn renderer::ColumnSource),
        ("end", &end as &dyn renderer::ColumnSource),
        ("low", &low as &dyn renderer::ColumnSource),
        ("high", &high as &dyn renderer::ColumnSource),
    ])
    .expect("upload");
}

fn genes() -> SeriesConfig {
    use renderer::data_config::{DataRenderType, RangeBarSeries, RangeWhiskers};
    SeriesConfig::new(
        "genes",
        "trk",
        "end",
        DataRenderType::RangeBars(
            RangeBarSeries::new(RED, "start")
                .with_slot_width(Some(1.0))
                .with_whiskers(Some(RangeWhiskers::new("low", "high", 2.0))),
        ),
    )
    .with_x_segment_column(Some("gseg".into()))
}

/// Each bar runs from its start to its end at its segment's start, its
/// whisker from its low to its high value, at 1x and 2x; nothing is drawn
/// at the bare positions, and a click on a bar picks its row there.
#[test]
fn range_bars_run_along_the_genomic_axis_and_pick_there() {
    let mut r = renderer();
    upload_genes(&mut r, &GENES);
    let (chart, genomic) = genes_chart();
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &[genes()], scale);
        save(&format!("genomic-range-bars-{scale}x"), &img);
        for &(track, seg, start, end, low, high) in &GENES {
            let at = |pos: f64| data_to_px(&chart, genomic.locate(seg, pos).unwrap(), track, s);
            for pos in [start + 2.0, (start + end) * 0.5, end - 2.0] {
                assert!(
                    is_red(&pixel_at(&img, at(pos))[..]),
                    "bar {seg}:{pos} ({scale}x)"
                );
            }
            // Past the bar's ends only the whisker is drawn, at the bar's
            // middle; the whisker ends at its low and high.
            for pos in [(low + start) * 0.5, (end + high) * 0.5] {
                assert!(
                    is_red(&pixel_at(&img, at(pos))[..]),
                    "whisker {seg}:{pos} ({scale}x)"
                );
                let (x, y) = at(pos);
                let off = (x, y - 8.0 * s);
                assert!(
                    !is_red(&pixel_at(&img, off)[..]),
                    "bar body past {seg}:{pos} ({scale}x)"
                );
            }
            for pos in [low - 3.0, high + 3.0] {
                assert!(
                    !is_red(&pixel_at(&img, at(pos))[..]),
                    "past whisker {seg}:{pos} ({scale}x)"
                );
            }
            let bare = data_to_px(&chart, (start + end) * 0.5, track, s);
            assert!(!is_red(&pixel_at(&img, bare)[..]), "bare {seg} ({scale}x)");
        }
        let config = chart.config().clone();
        for (row, &(track, seg, start, end, ..)) in GENES.iter().enumerate() {
            let at = data_to_px(
                &chart,
                genomic.locate(seg, (start + end) * 0.5).unwrap(),
                track,
                s,
            );
            assert_eq!(
                pick(&mut r, &config, &[genes()], scale, at),
                Some(("genes".into(), row)),
                "row {row} ({scale}x)"
            );
        }
        let (track, _, start, end, ..) = GENES[0];
        let bare = data_to_px(&chart, (start + end) * 0.5, track, s);
        assert_eq!(
            pick(&mut r, &config, &[genes()], scale, bare),
            None,
            "bare ({scale}x)"
        );
    }
}

/// The picked bar's ring is drawn around its bar where the bar is drawn,
/// at 1x and 2x, and stepping the selection moves to the next row.
#[test]
fn the_picked_genomic_range_bar_rings_where_it_is_drawn() {
    let mut r = renderer();
    upload_genes(&mut r, &GENES);
    let (mut chart, genomic) = genes_chart();
    chart.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "genes".into(),
                bin_index: 1,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0),
    );
    let (track, seg, start, end, ..) = GENES[1];
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &[genes()], scale);
        save(&format!("genomic-range-ring-{scale}x"), &img);
        let (x0, y) = data_to_px(&chart, genomic.locate(seg, start).unwrap(), track, s);
        let (x1, _) = data_to_px(&chart, genomic.locate(seg, end).unwrap(), track, s);
        let mut near = 0;
        let mut far = 0;
        for (i, p) in img.rgba.chunks_exact(4).enumerate() {
            if !is_magenta(p) {
                continue;
            }
            let (x, py) = (
                (i as u32 % img.width) as f64 + 0.5,
                (i as u32 / img.width) as f64 + 0.5,
            );
            if x > x0 - 4.0 * s && x < x1 + 4.0 * s && (py - y).abs() < 40.0 * s {
                near += 1;
            } else {
                far += 1;
            }
        }
        assert!(near > 40, "{scale}x: {near} ring pixels on the bar");
        assert_eq!(far, 0, "{scale}x: ring pixels away from the bar");
    }
    let len = |id: &str| {
        matches!(id, "trk" | "gseg" | "start" | "end" | "low" | "high").then_some(GENES.len())
    };
    let mut config = chart.config().clone();
    config.picked_data.as_mut().unwrap().refs[0] = PickedDataRef::HistogramBin {
        source_id: None,
        series_id: "genes".into(),
        bin_index: 0,
        half: None,
    };
    // Horizontal bars step along y.
    assert_eq!(config.step_selection(&[genes()], 0, 1, len), Ok(true));
    assert!(matches!(
        config.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::HistogramBin { bin_index: 1, .. }
    ));
}

/// A line with its fill and range bars over 100 000 segments and
/// 1 000 000 rows draw every row and pick one (rule 10: no count limit on
/// segments, rows or bars).
#[test]
fn a_million_row_line_fill_and_range_bars_draw_and_pick() {
    use renderer::data_config::LineFill;
    let mut r = harness::renderer_with(512 * 1024 * 1024);
    let segments: Vec<GenomicSegment> = (0..100_000)
        .map(|i| GenomicSegment::new(format!("c{i}"), 1000.0))
        .collect();
    let genomic = GenomicAxis::new(segments);
    // Ten rows per segment at value 50, row 500 005 at 80.
    let rows: Vec<(u32, f64, f64)> = (0..1_000_000u32)
        .map(|i| {
            (
                i / 10,
                f64::from(i % 10) * 100.0 + 50.0,
                if i == 500_005 { 80.0 } else { 50.0 },
            )
        })
        .collect();
    upload(&mut r, &rows);
    let config = bare_config(genomic.clone());
    let chart = Chart::new(config.clone());
    let line = [genomic_line(Some(LineFill::ToBaseline(0.0)), false)];
    let img = export(&mut r, &chart, &line, 1.0);
    save("genomic-million-line-1x", &img);
    let (left, y) = data_to_px(&chart, genomic.locate(0, 50.0).unwrap(), 50.0, 1.0);
    let (right, _) = data_to_px(&chart, genomic.locate(99_999, 950.0).unwrap(), 50.0, 1.0);
    for k in 1..10 {
        let x = left + (right - left) * f64::from(k) / 10.0;
        assert!(is_red(&pixel_at(&img, (x, y))[..]), "stroke at x {x}");
        assert!(
            is_magenta(&pixel_at(&img, (x, y + 30.0))[..]),
            "fill at x {x}"
        );
    }
    // The spike of row 500 005 reaches up to 80.
    let (sx, sy) = data_to_px(&chart, genomic.locate(50_000, 550.0).unwrap(), 80.0, 1.0);
    assert!(is_red(&pixel_at(&img, (sx, sy + 3.0))[..]), "spike");
    assert_eq!(
        pick(&mut r, &config, &line, 1.0, (sx, sy + 2.0)),
        Some(("coverage".into(), 500_005))
    );

    // The same rows as range bars on tracks 1 and 2: each row a bar from
    // its position to 40 past it in its segment.
    use renderer::data_config::{BarGroups, CategoryBarDirection, DataRenderType, RangeBarSeries};
    for id in ["trk", "start"] {
        r.remove_column(id).expect("remove");
    }
    let trk: Vec<f64> = (0..1_000_000u32).map(|i| f64::from(1 + i % 2)).collect();
    let start: Vec<f64> = rows.iter().map(|r| r.1 - 40.0).collect();
    r.add_columns(&[
        ("trk", &col(trk) as &dyn renderer::ColumnSource),
        ("start", &col(start) as &dyn renderer::ColumnSource),
    ])
    .unwrap();
    let mut config = config;
    config.left_y.min = 0.0;
    config.left_y.max = 3.0;
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.6)
            .with_bar_gap(0.0),
    ));
    let chart = Chart::new(config.clone());
    let bars = [SeriesConfig::new(
        "bands",
        "trk",
        "pos",
        DataRenderType::RangeBars(RangeBarSeries::new(RED, "start").with_slot_width(Some(1.0))),
    )
    .with_x_segment_column(Some("seg".into()))];
    let img = export(&mut r, &chart, &bars, 1.0);
    save("genomic-million-bars-1x", &img);
    // Each bar is far narrower than a pixel. The same bars on a plain axis,
    // their ends the genome coordinates computed on the host, cover the
    // same pixels: every one of the million rows is placed.
    let mut plain_config = config.clone();
    plain_config.bottom_x.genomic = None;
    let plain_chart = Chart::new(plain_config.clone());
    let mut start_of = vec![f64::NAN; 100_000];
    for drawn in genomic.starts() {
        start_of[drawn.index as usize] = drawn.start;
    }
    let place = |f: fn(&(u32, f64, f64)) -> f64| -> Vec<f64> {
        rows.iter().map(|r| start_of[r.0 as usize] + f(r)).collect()
    };
    r.add_columns(&[
        ("gend", &col(place(|r| r.1)) as &dyn renderer::ColumnSource),
        (
            "gstart",
            &col(place(|r| r.1 - 40.0)) as &dyn renderer::ColumnSource,
        ),
    ])
    .unwrap();
    let plain = [SeriesConfig::new(
        "bands",
        "trk",
        "gend",
        DataRenderType::RangeBars(RangeBarSeries::new(RED, "gstart").with_slot_width(Some(1.0))),
    )];
    let reference = export(&mut r, &plain_chart, &plain, 1.0);
    save("genomic-million-bars-plain-1x", &reference);
    let ink = |img: &renderer::RasterImage| -> Vec<bool> {
        img.rgba.chunks_exact(4).map(|p| is_red(p)).collect()
    };
    let (drawn, expected) = (ink(&img), ink(&reference));
    let inked = |v: &[bool]| v.iter().filter(|&&b| b).count();
    assert!(
        inked(&expected) > 500,
        "reference ink {} (drawn {})",
        inked(&expected),
        inked(&drawn)
    );
    let differ = drawn.iter().zip(&expected).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "pixels that differ from the host-placed bars");
    // A click on an inked pixel of track 2 picks the same row as on the
    // plain axis.
    let (_, ty) = data_to_px(&chart, 0.0, 2.0, 1.0);
    let row = ty as u32;
    let x = (0..img.width)
        .find(|&x| expected[(row * img.width + x) as usize])
        .expect("an inked pixel on track 2");
    let at = (f64::from(x) + 0.5, f64::from(row) + 0.5);
    let hit = pick(&mut r, &config, &bars, 1.0, at).expect("a bar");
    assert_eq!(
        Some(hit.clone()),
        pick(&mut r, &plain_config, &plain, 1.0, at)
    );
    assert_eq!(hit.1 % 2, 1, "a track 2 row: {}", hit.1);
}

/// A genomic line on an overlay that links x, and genomic range bars in a
/// subplot whose own `bottom_x` is genomic, are drawn at their genome
/// coordinates in the whole document, at 1x and 2x.
#[test]
fn overlay_lines_and_subplot_range_bars_follow_their_genomic_axis() {
    use harness::{BLUE, GREEN, is_blue, is_green};
    use renderer::data_config::{BarGroups, CategoryBarDirection, DataRenderType, RangeBarSeries};
    let mut r = renderer();
    let rows = [(1, 5.0, 40.0), (1, 45.0, 40.0), (2, 70.0, 40.0)];
    upload(&mut r, &rows);
    upload_genes(&mut r, &GENES);
    r.add_column("oy", &col(vec![60.0, 60.0, 60.0])).unwrap();
    let base = bare_config(table());
    let genomic = base.bottom_x.genomic.clone().unwrap();
    let mut sub = base.clone();
    sub.chart_area.0.y = HEIGHT;
    sub.left_y.min = 0.0;
    sub.left_y.max = 3.0;
    sub.set_bar_groups(Some(
        BarGroups::new()
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.6)
            .with_bar_gap(0.0),
    ));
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
    let mut ov = genomic_line(None, false);
    ov.series_id = "ov".into();
    ov.y_column = "oy".into();
    if let DataRenderType::Xy(xy) = &mut ov.render_type
        && let Some(line) = &mut xy.line
    {
        line.line_color = BLUE;
    }
    let sub_bars = SeriesConfig::new(
        "sub",
        "trk",
        "end",
        DataRenderType::RangeBars(RangeBarSeries::new(GREEN, "start").with_slot_width(Some(1.0))),
    )
    .with_x_segment_column(Some("gseg".into()));
    let series = [genomic_line(None, false), ov, sub_bars];
    let chart = Chart::new(document.clone());
    let sub_chart = Chart::new(sub);
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        save(&format!("genomic-overlay-line-subplot-bars-{scale}x"), &img);
        // The base line at 40 and the overlay's at 60 of 0..200 (30 of the
        // parent's 0..100), mid-way between rows 0 and 1 of chr2.
        let g = genomic.locate(1, 25.0).unwrap();
        assert!(
            is_red(&pixel_at(&img, data_to_px(&chart, g, 40.0, s))[..]),
            "base ({scale}x)"
        );
        assert!(
            is_blue(&pixel_at(&img, data_to_px(&chart, g, 30.0, s))[..]),
            "overlay ({scale}x)"
        );
        // Nothing at the bare position.
        assert!(
            !is_blue(&pixel_at(&img, data_to_px(&chart, 25.0, 30.0, s))[..]),
            "bare overlay ({scale}x)"
        );
        for &(track, seg, start, end, ..) in &GENES {
            let at = data_to_px(
                &sub_chart,
                genomic.locate(seg, (start + end) * 0.5).unwrap(),
                track,
                s,
            );
            assert!(
                is_green(&pixel_at(&img, at)[..]),
                "subplot bar {seg} ({scale}x)"
            );
            let bare = data_to_px(&sub_chart, (start + end) * 0.5, track, s);
            assert!(
                !is_green(&pixel_at(&img, bare)[..]),
                "bare subplot bar {seg} ({scale}x)"
            );
        }
    }
}

/// The rows a genomic range bar series highlights (#651) are outlined as
/// picked bars are, on their segments, at 1x and 2x.
#[test]
fn highlighted_genomic_range_bars_outline_as_picked_bars() {
    let mut r = renderer();
    upload_genes(&mut r, &GENES);
    let (chart, _) = genes_chart();
    harness::assert_highlight_draws_as_picked(
        &mut r,
        &chart,
        &[genes()],
        "genes",
        &[2, 0],
        harness::RowRefs::Bins,
    );
    // Dimmed (#1040): the highlighted rows redraw as the body draws them.
    harness::assert_dim_redraws_rows(
        &mut r,
        &chart,
        &[genes()],
        "genes",
        &(0..64).collect::<Vec<u32>>(),
        &[2, 0],
    );
}

/// A lasso and a box over a Manhattan-like cloud on a genomic x axis
/// (#684) select the rows drawn inside them, each at its segment's start
/// plus its position, at 1x and 2x: past any count a fixed size could
/// hold (rule 10), over many segments.
#[cfg(feature = "region_select")]
#[test]
fn a_lasso_selects_the_rows_drawn_inside_on_a_genomic_axis() {
    use renderer::{RegionSelectRequest, SelectionRegion};

    let genome = GenomicAxis::new(
        (0..23)
            .map(|k| GenomicSegment::new(format!("chr{}", k + 1), 250.0 - 8.0 * f64::from(k)))
            .collect::<Vec<_>>(),
    );
    // A scrambled cloud: neighbours in data order are far apart on screen.
    let rows: Vec<(u32, f64, f64)> = (0..120_007u32)
        .map(|i| {
            let f = f64::from(i);
            let seg = (i * 7) % 23;
            let length = 250.0 - 8.0 * f64::from(seg);
            (
                seg,
                (f * 0.618_033_988_75).fract() * length,
                (f * 0.414_213_562_37).fract() * 100.0,
            )
        })
        .collect();
    let mut r = renderer();
    upload(&mut r, &rows);
    let config = bare_config(genome.clone());
    let chart = Chart::new(config.clone());
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), vec![series()]).unwrap();
    let inside = |polygon: &[[f32; 2]], p: [f32; 2]| {
        let mut inside = false;
        let mut previous = polygon[polygon.len() - 1];
        for &current in polygon {
            if (current[1] > p[1]) != (previous[1] > p[1]) {
                let t = (p[1] - current[1]) / (previous[1] - current[1]);
                if p[0] < current[0] + t * (previous[0] - current[0]) {
                    inside = !inside;
                }
            }
            previous = current;
        }
        inside
    };
    let edge = |polygon: &[[f32; 2]], p: [f32; 2]| {
        let mut best = f32::INFINITY;
        let mut previous = polygon[polygon.len() - 1];
        for &current in polygon {
            let (ex, ey) = (current[0] - previous[0], current[1] - previous[1]);
            let (px, py) = (p[0] - previous[0], p[1] - previous[1]);
            let t = ((px * ex + py * ey) / (ex * ex + ey * ey).max(1e-12)).clamp(0.0, 1.0);
            best = best.min(((px - t * ex).powi(2) + (py - t * ey).powi(2)).sqrt());
            previous = current;
        }
        best
    };
    for scale in [1.0f32, 2.0] {
        let panel = Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale) as u32,
            height: (HEIGHT as f32 * scale) as u32,
        };
        let s = f64::from(scale);
        let at = |x: f64, y: f64| {
            let (px, py) = data_to_px(&chart, x, y, s);
            [px as f32, py as f32]
        };
        let (lo, hi) = genome.full_range();
        let full = hi - lo;
        let lasso: Vec<[f32; 2]> = (0..48)
            .map(|k| {
                let t = f64::from(k) / 48.0 * std::f64::consts::TAU;
                // A lobed loop across segment boundaries.
                let radius = 0.3 + 0.08 * (3.0 * t).cos();
                at(
                    lo + full * (0.5 + radius * t.cos()),
                    50.0 + 100.0 * radius * t.sin(),
                )
            })
            .collect();
        let [x0, y0] = at(lo + full * 0.1, 80.0);
        let [x1, y1] = at(lo + full * 0.35, 15.0);
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        for (what, region, polygon) in [
            ("lasso", SelectionRegion::Lasso(&lasso), &lasso[..]),
            ("box", SelectionRegion::Box([x0, y0, x1, y1]), &corners[..]),
        ] {
            let request = renderer::GpuPickRequest::new(polygon[0], panel, scale, 0.0);
            let selection = r
                .shown(id, &request)
                .chart_mut(id)
                .unwrap()
                .select_region(RegionSelectRequest::new("points", region, panel, scale))
                .unwrap()
                .resolve_blocking()
                .unwrap();
            assert_eq!(selection.series_len(), rows.len() as u32);
            let (mut wanted, mut checked) = (0, 0);
            for (i, &(seg, pos, val)) in rows.iter().enumerate() {
                let p = at(genome.locate(seg, pos).expect("drawn"), val);
                if edge(polygon, p) < 1.5 * scale {
                    continue;
                }
                checked += 1;
                let expect = inside(polygon, p);
                wanted += usize::from(expect);
                assert_eq!(
                    selection.contains(i as u32),
                    expect,
                    "{what} {scale}x: row {i} (segment {seg}, {pos}) at {p:?}"
                );
            }
            assert!(wanted > 5_000, "{what} {scale}x: {wanted} rows inside");
            assert!(checked > rows.len() / 2, "{what} {scale}x: {checked}");
        }
    }
}

/// The measurement for `ci/shader-compilation.md` (run alone, in a fresh
/// process each time, `--ignored --nocapture`): the genomic region
/// module's size in both sets, the first genomic selection of a process
/// (the registry, the pipeline's compile and the dispatch), a later one,
/// and the peak RSS, over 100,000 rows on 23 segments with a 64-vertex
/// lasso.
#[cfg(feature = "region_select")]
#[test]
#[ignore = "measurement"]
fn measure_genomic_region_selection() {
    use renderer::{RegionSelectRequest, SelectionRegion};

    for set in [renderer::ShaderSet::Basic, renderer::ShaderSet::Full] {
        let set = renderer::shader_assembly::AssemblySet::from(set);
        let source =
            renderer::shader_assembly::module_by_set("pick_select_region_genomic", set).unwrap();
        eprintln!("measure: module {set:?} {} bytes", source.len());
    }
    let genome = GenomicAxis::new(
        (0..23)
            .map(|k| GenomicSegment::new(format!("chr{}", k + 1), 200.0))
            .collect::<Vec<_>>(),
    );
    let rows: Vec<(u32, f64, f64)> = (0..100_000u32)
        .map(|i| {
            let f = f64::from(i);
            (
                i % 23,
                (f * 0.618_033_988_75).fract() * 200.0,
                (f * 0.414_213_562_37).fract() * 100.0,
            )
        })
        .collect();
    let mut r = renderer();
    upload(&mut r, &rows);
    let config = bare_config(genome);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config, vec![series()]).unwrap();
    let panel = Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    };
    let lasso: Vec<[f32; 2]> = (0..64)
        .map(|k| {
            let angle = k as f32 / 64.0 * std::f32::consts::TAU;
            [240.0 + 150.0 * angle.cos(), 160.0 + 120.0 * angle.sin()]
        })
        .collect();
    let request = renderer::GpuPickRequest::new(lasso[0], panel, 1.0, 0.0);
    r.shown(id, &request);
    for label in ["first", "later"] {
        let started = std::time::Instant::now();
        let selection = r
            .chart_mut(id)
            .unwrap()
            .select_region(RegionSelectRequest::new(
                "points",
                SelectionRegion::Lasso(&lasso),
                panel,
                1.0,
            ))
            .unwrap()
            .resolve_blocking()
            .unwrap();
        eprintln!(
            "measure: {label} selection {:.3} s ({} rows)",
            started.elapsed().as_secs_f64(),
            selection.len()
        );
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    if let Some(line) = status.lines().find(|line| line.starts_with("VmHWM")) {
        eprintln!("measure: peak {line}");
    }
}

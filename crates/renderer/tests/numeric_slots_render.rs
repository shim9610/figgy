//! Box plots, violins and raw points at numeric positions, and range bars
//! and boxes on a logarithmic position axis (#900), end to end through the
//! public renderer API and the headless `export_rgba`:
//!
//! - boxes at 1, 2 and 14 on a linear axis with a `slot_width` stand at
//!   those positions, a slot wide, in both directions at 1x and 2x; a row
//!   override restyles its box only;
//! - a violin and the raw points beside each box share its slot;
//! - a pick answers the box's row, the picked highlight outlines that box
//!   and `step_selection` steps through the rows;
//! - range bars and boxes at 0.1, 1, 10 and 100 on a logarithmic axis with
//!   a `slot_decades` are equally wide and centred on their positions;
//! - the position axis fits the slots, added on a linear axis and
//!   multiplied on a logarithmic one;
//! - value labels draw one per row.
//!
//! Every part has its own pure colour, all flat with no outline, so a
//! colour predicate attributes every pixel to one part.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, CYAN, GREEN, MAGENTA, ORANGE, RED, Region, bbox, col, is_blue, is_cyan, is_magenta,
    is_orange, is_red,
};
use test_gpu::shared_device;

use renderer::config::AxisScale;
use renderer::data_config::{
    BarGroups, BoxPlotOverride, BoxPlotSeriesLabels, BoxPlotStyle, BoxPlotTarget, BoxPoints,
    BoxPointsStyle, CategoryBarDirection, CategoryBarMode, CategoryBarSeriesLabels, RangeColor,
    Violin, ViolinBody, ViolinHalf, ViolinStyle,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    BOX_PLOT_RECORD, BoxSeries, Chart, Color, ColumnSource, DataRenderType, DataSelectionsConfig,
    Material, PickedDataRef, RaggedSource, RangeBarSeries, RecordSource, Renderer, RendererDevice,
    SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
/// The days a time course measures, unevenly spaced.
const DAYS: [f64; 3] = [1.0, 2.0, 14.0];
/// Doses over four decades.
const DOSES: [f64; 4] = [0.1, 1.0, 10.0, 100.0];

fn upload_record(r: &mut Renderer, id: &str, n: usize) {
    let field = |v: f64| col(vec![v; n]);
    let columns = [
        field(50.0),
        field(40.0),
        field(60.0),
        field(20.0),
        field(80.0),
    ];
    let names = ["median", "q1", "q3", "whisker_low", "whisker_high"];
    let fields: Vec<(&str, &dyn ColumnSource)> = names
        .iter()
        .zip(&columns)
        .map(|(name, column)| (*name, column as &dyn ColumnSource))
        .collect();
    r.upsert_record(
        id,
        &RecordSource {
            schema: BOX_PLOT_RECORD,
            fields: &fields,
        },
    )
    .unwrap();
}

/// A symmetric triangular density curve per box, peaked at 50.
fn upload_curve(r: &mut Renderer, id: &str, n: usize) {
    let mut values = Vec::new();
    let mut density = Vec::new();
    let mut offsets = vec![0.0];
    for _ in 0..n {
        for v in 10..=90 {
            values.push(f64::from(v));
            density.push((1.0 - (f64::from(v) - 50.0).abs() / 40.0).max(0.0));
        }
        offsets.push(values.len() as f64);
    }
    r.upsert_ragged(
        id,
        &RaggedSource {
            values: &col(values),
            offsets: &col(offsets),
        },
    )
    .unwrap();
    r.add_column(&format!("{id}.density"), &col(density))
        .unwrap();
}

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        16 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_column("days", &col(DAYS.to_vec())).unwrap();
    r.add_column("doses", &col(DOSES.to_vec())).unwrap();
    upload_record(&mut r, "box.record", DAYS.len());
    upload_record(&mut r, "dose.record", DOSES.len());
    upload_curve(&mut r, "curve", DAYS.len());
    // Ten raw points per day, at the day's own position.
    r.add_column("pt.day", &col((0..30).map(|i| DAYS[i / 10]).collect()))
        .unwrap();
    r.add_column(
        "pt.value",
        &col((0..30).map(|i| 30.0 + f64::from(i % 10) * 4.0).collect()),
    )
    .unwrap();
    r.add_column("dose.start", &col(vec![20.0; DOSES.len()]))
        .unwrap();
    r.add_column("dose.end", &col(vec![70.0; DOSES.len()]))
        .unwrap();
    r
}

fn flat_style() -> BoxPlotStyle {
    BoxPlotStyle::new()
        .with_material(Material::Flat)
        .with_corner_radius(0.0)
        .with_outline(false)
        .with_median_width(2.0)
        .with_median_color(GREEN)
        .with_whisker_width(2.0)
        .with_whisker_color(GREEN)
        .with_caps(false)
        .with_notched(false)
        .with_show_mean(false)
        .with_show_outliers(false)
}

/// Boxes at `positions` with the record `record`.
fn boxes(positions: &str, record: &str, color: Color) -> SeriesConfig {
    SeriesConfig::new(
        "boxes",
        positions,
        record,
        DataRenderType::BoxPlot(
            BoxSeries::new(color)
                .with_style(flat_style())
                .with_labels(BoxPlotSeriesLabels::default()),
        ),
    )
}

fn box_fields(series: &mut SeriesConfig) -> &mut BoxSeries {
    let DataRenderType::BoxPlot(boxes) = &mut series.render_type else {
        unreachable!()
    };
    boxes
}

/// Grid, legend, title and axis lines off; no categories; the position
/// axis of `direction` over `position`, logarithmic when `log`, and the
/// value axis over 0..100.
fn chart(direction: CategoryBarDirection, position: (f64, f64), log: bool) -> Chart {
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
    config.chart_title.visible = false;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.line_visible = false;
    }
    let scale = if log {
        AxisScale::Logarithmic
    } else {
        AxisScale::Linear
    };
    match direction {
        CategoryBarDirection::Vertical => config.bottom_x.scale = scale,
        CategoryBarDirection::Horizontal => config.left_y.scale = scale,
    }
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Grouped)
            .with_direction(direction)
            .with_group_width(0.8)
            .with_bar_gap(0.0),
    ));
    let mut chart = Chart::new(config);
    match direction {
        CategoryBarDirection::Vertical => {
            chart.set_x_range(position.0, position.1);
            chart.set_y_range(0.0, 100.0);
        }
        CategoryBarDirection::Horizontal => {
            chart.set_y_range(position.0, position.1);
            chart.set_x_range(0.0, 100.0);
        }
    }
    chart
}

/// The export pixel of position `v` along the position axis of `direction`
/// at `scale`, linear or logarithmic as the chart's axis is.
fn position_px(chart: &Chart, direction: CategoryBarDirection, v: f64, scale: f32) -> f32 {
    let cfg = chart.config();
    let da = cfg.data_area().expect("data area");
    let axis = match direction {
        CategoryBarDirection::Vertical => &cfg.bottom_x,
        CategoryBarDirection::Horizontal => &cfg.left_y,
    };
    let t = if axis.scale == AxisScale::Logarithmic {
        (v.log10() - axis.min.log10()) / (axis.max.log10() - axis.min.log10())
    } else {
        (v - axis.min) / (axis.max - axis.min)
    } as f32;
    scale
        * match direction {
            CategoryBarDirection::Vertical => da.x as f32 + t * da.width as f32,
            CategoryBarDirection::Horizontal => (da.y + da.height) as f32 - t * da.height as f32,
        }
}

/// The band of the image across the position axis from `a` to `b` export
/// pixels (either order), the whole value axis.
fn band(direction: CategoryBarDirection, a: f32, b: f32, scale: f32) -> Region {
    let (lo, hi) = (a.min(b).max(0.0) as u32, a.max(b).ceil() as u32);
    match direction {
        CategoryBarDirection::Vertical => (lo, 0, hi, (HEIGHT as f32 * scale) as u32),
        CategoryBarDirection::Horizontal => (0, lo, (WIDTH as f32 * scale) as u32, hi),
    }
}

/// The centre and the width of `b` across the position axis.
fn across(b: Region, direction: CategoryBarDirection) -> (f32, f32) {
    let (lo, hi) = match direction {
        CategoryBarDirection::Vertical => (b.0, b.2),
        CategoryBarDirection::Horizontal => (b.1, b.3),
    };
    ((lo + hi) as f32 * 0.5 + 0.5, (hi - lo + 1) as f32)
}

fn export(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
) -> renderer::RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::panel(scale),
    )
    .block_on()
    .unwrap()
}

/// Boxes at days 1, 2 and 14 with a one-day slot stand at those days, 0.8
/// of a day wide, in both directions at 1x and 2x; an override of row 2
/// colours that box only.
#[test]
fn boxes_stand_at_their_numeric_positions() {
    let mut r = renderer();
    for direction in harness::DIRECTIONS {
        let chart = chart(direction, (0.0, 16.0), false);
        let mut series = boxes("days", "box.record", RED);
        box_fields(&mut series).slot_width = Some(1.0);
        box_fields(&mut series).overrides = Some(vec![
            BoxPlotOverride::new(BoxPlotTarget::new("", "boxes"))
                .with_row(Some(2))
                .with_color(Some(BLUE)),
        ]);
        for scale in [1.0f32, 2.0] {
            let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
            let day = (position_px(&chart, direction, 1.0, scale)
                - position_px(&chart, direction, 0.0, scale))
            .abs();
            for (k, &d) in DAYS.iter().enumerate() {
                let at = position_px(&chart, direction, d, scale);
                let region = band(direction, at - day * 0.5, at + day * 0.5, scale);
                let (pred, other): (fn(&[u8]) -> bool, fn(&[u8]) -> bool) = if k == 2 {
                    (is_blue, is_red)
                } else {
                    (is_red, is_blue)
                };
                let b = bbox(&img, region, pred)
                    .unwrap_or_else(|| panic!("{direction:?} {scale}x box {k}"));
                assert_eq!(
                    bbox(&img, region, other),
                    None,
                    "{direction:?} {scale}x {k}"
                );
                let (centre, width) = across(b, direction);
                assert!(
                    (centre - at).abs() <= 1.0 * scale,
                    "{direction:?} {scale}x box {k}: centre {centre} vs {at}"
                );
                assert!(
                    (width - day * 0.8).abs() <= 1.5 * scale,
                    "{direction:?} {scale}x box {k}: width {width} vs {}",
                    day * 0.8
                );
            }
        }
    }
}

/// A violin behind each box and the raw points beside it share the box's
/// slot: the body is centred on the day and the points stay inside the
/// slot.
#[test]
fn violins_and_points_share_the_numeric_slot() {
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let chart = chart(direction, (0.0, 16.0), false);
    let mut series = boxes("days", "box.record", RED);
    {
        let fields = box_fields(&mut series);
        fields.slot_width = Some(1.0);
        fields.violin = Some(
            Violin::new(ViolinBody::Symmetric(
                ViolinHalf::new("curve", "curve.density", 1.0)
                    .with_style(ViolinStyle::new().with_fill(Some(CYAN)).with_outline(false)),
            ))
            .with_box_width(0.2),
        );
        fields.points = Some(
            BoxPoints::new("pt.day", "pt.value").with_style(
                BoxPointsStyle::new()
                    .with_color(ORANGE)
                    .with_size(4.0)
                    .with_jitter(0.5)
                    .with_offset(0.0),
            ),
        );
    }
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
        harness::save(&format!("numeric_violins_{scale}x"), &img);
        let day =
            position_px(&chart, direction, 1.0, scale) - position_px(&chart, direction, 0.0, scale);
        for (k, &d) in DAYS.iter().enumerate() {
            let at = position_px(&chart, direction, d, scale);
            let region = band(direction, at - day * 0.5, at + day * 0.5, scale);
            let body = bbox(&img, region, is_cyan).unwrap_or_else(|| panic!("{scale}x violin {k}"));
            let (centre, width) = across(body, direction);
            assert!(
                (centre - at).abs() <= 1.0 * scale,
                "{scale}x violin {k}: {centre} vs {at}"
            );
            assert!(
                width <= day * 0.8 + 1.5 * scale,
                "{scale}x violin {k}: {width}"
            );
            let points =
                bbox(&img, region, is_orange).unwrap_or_else(|| panic!("{scale}x points {k}"));
            let (centre, width) = across(points, direction);
            assert!(
                (centre - at).abs() <= 3.0 * scale,
                "{scale}x points {k}: {centre} vs {at}"
            );
            assert!(width <= day * 0.8, "{scale}x points {k}: {width}");
        }
        // Nothing stands between the days 2 and 14 (no category slot).
        let gap = band(
            direction,
            position_px(&chart, direction, 3.0, scale),
            position_px(&chart, direction, 13.0, scale),
            scale,
        );
        assert_eq!(bbox(&img, gap, is_cyan), None);
        assert_eq!(bbox(&img, gap, is_orange), None);
    }
}

/// A pick inside the box at day 14 answers row 2; the picked highlight
/// outlines that box only; `step_selection` steps back to row 1.
#[test]
fn picks_highlights_and_steps_go_by_row() {
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let mut chart = chart(direction, (0.0, 16.0), false);
    let mut series = boxes("days", "box.record", RED);
    box_fields(&mut series).slot_width = Some(1.0);
    let series = vec![series];
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    let x = position_px(&chart, direction, 14.0, 1.0);
    let da = chart.config().data_area().unwrap();
    let y = da.y as f32 + da.height as f32 * 0.5;
    let request = renderer::GpuPickRequest::new(
        [x, y],
        Rect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        },
        1.0,
        0.0,
    );
    harness::show_for_pick(&mut r, id, &request);
    let hit = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    assert!(
        matches!(
            &hit,
            Some(renderer::PickedData::HistogramBin { series_id, bin_index: 2, .. })
                if series_id == "boxes"
        ),
        "{hit:?}"
    );
    let selection = |row: usize| {
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "boxes".into(),
                bin_index: row,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(2.0)
            .with_point_radius_extra_px(0.0)
            .with_contour_width_extra_px(0.0)
    };
    let mut picked = chart.config().clone();
    picked.picked_data = Some(selection(2));
    r.chart_mut(id).unwrap().set_config(picked).unwrap();
    assert!(r.chart_mut(id).unwrap().step_selection(-1, 0).unwrap());
    let stepped = r.chart(id).unwrap().config().picked_data.clone();
    assert_eq!(
        stepped.map(|p| p.refs),
        Some(selection(1).refs),
        "step_selection moves to the previous row"
    );
    r.chart_mut(id).unwrap().remove().unwrap();
    chart.config_mut().picked_data = Some(selection(2));
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        let day =
            position_px(&chart, direction, 1.0, scale) - position_px(&chart, direction, 0.0, scale);
        for (k, &d) in DAYS.iter().enumerate() {
            let at = position_px(&chart, direction, d, scale);
            let region = band(direction, at - day * 0.6, at + day * 0.6, scale);
            assert_eq!(
                bbox(&img, region, is_magenta).is_some(),
                k == 2,
                "{scale}x highlight on box {k}"
            );
        }
    }
}

fn dose_bars() -> SeriesConfig {
    SeriesConfig::new(
        "doses",
        "doses",
        "dose.end",
        DataRenderType::RangeBars(
            RangeBarSeries::new(RED, "dose.start")
                .with_style(harness::flat_style())
                .with_color_by(RangeColor::Single)
                .with_labels(CategoryBarSeriesLabels::default())
                .with_slot_decades(Some(0.5)),
        ),
    )
}

/// Range bars and boxes at 0.1, 1, 10 and 100 on a logarithmic axis with a
/// half-decade slot are equally wide (0.8 of half a decade) and centred on
/// their positions, in both directions at 1x and 2x.
#[test]
fn logarithmic_slots_are_equally_wide() {
    let mut r = renderer();
    let mut dose_boxes = boxes("doses", "dose.record", RED);
    box_fields(&mut dose_boxes).slot_decades = Some(0.5);
    for direction in harness::DIRECTIONS {
        let chart = chart(direction, (0.01, 1000.0), true);
        for series in [dose_bars(), dose_boxes.clone()] {
            for scale in [1.0f32, 2.0] {
                let img = export(&mut r, &chart, std::slice::from_ref(&series), scale);
                harness::save(
                    &format!("log_slots_{direction:?}_{}_{scale}x", series.series_id),
                    &img,
                );
                let decade = (position_px(&chart, direction, 10.0, scale)
                    - position_px(&chart, direction, 1.0, scale))
                .abs();
                for (k, &d) in DOSES.iter().enumerate() {
                    let at = position_px(&chart, direction, d, scale);
                    let region = band(direction, at - decade * 0.3, at + decade * 0.3, scale);
                    let b = bbox(&img, region, is_red).unwrap_or_else(|| {
                        panic!("{direction:?} {} {scale}x {k}", series.series_id)
                    });
                    let (centre, width) = across(b, direction);
                    assert!(
                        (centre - at).abs() <= 1.0 * scale,
                        "{direction:?} {} {scale}x {k}: centre {centre} vs {at}",
                        series.series_id
                    );
                    assert!(
                        (width - decade * 0.5 * 0.8).abs() <= 1.5 * scale,
                        "{direction:?} {} {scale}x {k}: width {width} vs {}",
                        series.series_id,
                        decade * 0.4
                    );
                }
            }
        }
    }
}

/// The position axis fits the slots: grown by half a slot on a linear axis
/// and by half a slot's ratio on a logarithmic one.
#[test]
fn the_position_axis_fits_the_slots() {
    let r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let mut linear = chart(direction, (0.0, 1.0), false);
    let mut series = boxes("days", "box.record", RED);
    box_fields(&mut series).slot_width = Some(1.0);
    linear
        .auto_fit_layer_union(
            &r,
            renderer::LayerRef::Base,
            std::slice::from_ref(&series),
            0.0,
        )
        .unwrap();
    let x = &linear.config().bottom_x;
    assert_eq!((x.min, x.max), (0.5, 14.5));
    let half = 10f64.powf(0.25);
    let mut dose_boxes = boxes("doses", "dose.record", RED);
    box_fields(&mut dose_boxes).slot_decades = Some(0.5);
    for series in [dose_bars(), dose_boxes] {
        let mut log = chart(direction, (1.0, 10.0), true);
        log.auto_fit_layer_union(
            &r,
            renderer::LayerRef::Base,
            std::slice::from_ref(&series),
            0.0,
        )
        .unwrap();
        let x = &log.config().bottom_x;
        assert!(
            (x.min - 0.1 / half).abs() < 1e-9 && (x.max - 100.0 * half).abs() < 1e-6,
            "{}: {}..{}",
            series.series_id,
            x.min,
            x.max
        );
    }
}

/// Value labels draw one per row on a numeric axis: each box's label sits
/// over its own box.
#[test]
fn value_labels_draw_one_per_row() {
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let mut chart = chart(direction, (0.0, 16.0), false);
    chart.config_mut().left_y.label_style.color = MAGENTA;
    let mut series = boxes("days", "box.record", RED);
    {
        let fields = box_fields(&mut series);
        fields.slot_width = Some(1.0);
        fields.labels = BoxPlotSeriesLabels::default()
            .with_placement(renderer::data_config::BoxPlotLabels::Median)
            .with_text(vec!["d1".into(), "d2".into(), "d14".into()]);
    }
    let img = export(&mut r, &chart, std::slice::from_ref(&series), 1.0);
    let day = position_px(&chart, direction, 1.0, 1.0) - position_px(&chart, direction, 0.0, 1.0);
    let ink = |p: &[u8]| p[3] > 0 && !is_red(p) && (p[0] < 200 || p[1] < 200 || p[2] < 200);
    for (k, &d) in DAYS.iter().enumerate() {
        let at = position_px(&chart, direction, d, 1.0);
        // Above the box's whisker top (80): the label's band.
        let top = harness::data_y_to_px(&chart, 80.0);
        let region = (
            (at - day * 1.5).max(0.0) as u32,
            0,
            (at + day * 1.5) as u32,
            top as u32,
        );
        let found = (region.1..region.3)
            .any(|y| (region.0..region.2).any(|x| ink(harness::pixel(&img, x, y))));
        assert!(found, "label of box {k}");
    }
}

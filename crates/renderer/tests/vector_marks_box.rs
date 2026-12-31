//! Vector data marks in the SVG export (#752, phase 4: box plots, violins
//! and raw points).
//!
//! - The file's own picture (`support/svg_raster.rs` paints its elements in
//!   order, independently of the renderer) is the PNG export of the same
//!   document at 1x and 2x: grouped boxes with whiskers, caps, medians,
//!   means, outliers, rounded corners and an outline in both directions,
//!   notched boxes, a symmetric violin with its box, a split violin with
//!   outlined halves, raw points, and a picked box, notched box, violin,
//!   violin half and raw point.
//! - Violin segments and raw points past one chunk of records, and one box
//!   with more outliers than a chunk holds, are written whole (rule 10).
//! - Box bodies in Matte (the default), Ceramic and Enamel are written as
//!   their mean lit colour: the same picture, the colour within a pinned
//!   difference of the PNG's textured body.
//! - A box material whose texture shows on a flat body, and value labels,
//!   are refused, never rasterized or dropped.
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/pdf_raster.rs"]
mod pdf_raster;
#[path = "support/pdf_structure.rs"]
mod pdf_structure;
#[path = "support/svg_parts.rs"]
mod svg_parts;
#[path = "support/svg_raster.rs"]
mod svg_raster;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{SCALES, renderer_with};

use renderer::config::Category;
use renderer::data_config::{
    BarGroups, BoxOutlierShape, BoxPlotLabels, BoxPlotSeriesLabels, BoxPlotStyle, BoxPoints,
    BoxPointsStyle, CategoryBarDirection, CategoryBarMode, Violin, ViolinBody, ViolinHalf,
    ViolinSide, ViolinStyle,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    BOX_PLOT_RECORD, BoxSeries, Chart, Color, ColumnSource, DataRenderType, DataSelectionsConfig,
    ExportOptions, ExportSource, FiggyError, Material, PickedDataRef, RaggedSource, RecordSource,
    Renderer, SeriesConfig, VectorData,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;
const NAN: f64 = f64::NAN;

fn marks(scale: f32) -> ExportOptions {
    ExportOptions::document(scale).with_vector_data(VectorData::Marks)
}

fn svg(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    options: ExportOptions,
) -> Result<String, FiggyError> {
    r.export_svg(ExportSource::Chart { chart, series }, options)
        .block_on()
}

fn png(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
) -> renderer::RasterImage {
    r.export_rgba(
        ExportSource::Chart { chart, series },
        ExportOptions::document(scale),
    )
    .block_on()
    .expect("PNG export")
}

/// How far an independent rasterizer's edges may lie from the PNG's.
fn reach(scale: f32) -> u32 {
    scale.ceil() as u32 + 1
}

/// Check that the marks export of `series` paints the PNG's translucent
/// insides in the same colour and alpha at 1x and 2x, SVG and PDF (#936).
fn assert_translucent_written_as_drawn(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    name: &str,
) {
    for scale in SCALES {
        let text = svg(r, chart, series, marks(scale)).expect("SVG export");
        let drawn = png(r, chart, series, scale);
        svg_raster::assert_same_translucent(
            &drawn,
            &svg_raster::rasterize(&text),
            4,
            &format!("{name} at {scale}x"),
        );
        let size = (drawn.width, drawn.height);
        svg_raster::assert_same_translucent(
            &drawn,
            &pdf_raster::marks_picture(r, chart, series, scale, &text, size),
            4,
            &format!("{name} at {scale}x, PDF"),
        );
    }
}

/// Check that the marks export of `series` writes no image and paints the
/// PNG's picture at 1x and 2x.
fn assert_written_as_drawn(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], name: &str) {
    for scale in SCALES {
        let text = svg(r, chart, series, marks(scale)).expect("SVG export");
        let drawn = png(r, chart, series, scale);
        if let Ok(dir) = std::env::var("FIGGY_PICTURE_DUMP") {
            std::fs::write(format!("{dir}/{name}_{scale}.svg"), &text).unwrap();
            std::fs::write(
                format!("{dir}/{name}_{scale}.png"),
                renderer::encode_png(&drawn).unwrap(),
            )
            .unwrap();
        }
        assert!(
            !text.contains("<image"),
            "{name} at {scale}x: a marks export embeds no data image"
        );
        svg_raster::assert_same_picture(
            &drawn,
            &svg_raster::rasterize(&text),
            reach(scale),
            8,
            &format!("{name} at {scale}x"),
        );
        let size = (drawn.width, drawn.height);
        svg_raster::assert_same_picture(
            &drawn,
            &pdf_raster::marks_picture(r, chart, series, scale, &text, size),
            reach(scale),
            8,
            &format!("{name} at {scale}x, PDF"),
        );
    }
}

/// The rows `sets` picks in `chart`, highlighted through row sets instead
/// (#651): the highlight draws as the picked rows do, and is written as
/// drawn.
fn assert_linked_written_as_drawn(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    sets: &[(&str, &[u32])],
    name: &str,
) {
    let (linked, linked_series) = harness::linked_rows(r, chart, series, sets);
    for scale in SCALES {
        assert!(
            png(r, chart, series, scale).rgba == png(r, &linked, &linked_series, scale).rgba,
            "{name} at {scale}x: the highlighted rows draw as the picked ones"
        );
    }
    assert_written_as_drawn(r, &linked, &linked_series, &format!("{name}_linked"));
}

/// One box: whisker low, q1, median, q3, whisker high, mean, CI low, CI
/// high.
type Stats = [f64; 8];

/// Upload `stats` as the box plot record `id`.
fn upload_record(r: &mut Renderer, id: &str, stats: &[Stats]) {
    let field = |k: usize| stats.iter().map(|s| s[k]).collect::<Vec<f64>>();
    let columns = [
        field(2),
        field(1),
        field(3),
        field(0),
        field(4),
        field(5),
        field(6),
        field(7),
    ];
    let names = [
        "median",
        "q1",
        "q3",
        "whisker_low",
        "whisker_high",
        "mean",
        "ci_low",
        "ci_high",
    ];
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

/// Upload `groups` as the ragged column `id`, one group per category.
fn upload_ragged(r: &mut Renderer, id: &str, groups: &[Vec<f64>]) {
    let values: Vec<f64> = groups.iter().flatten().copied().collect();
    let mut offsets = vec![0.0];
    for g in groups {
        offsets.push(offsets.last().unwrap() + g.len() as f64);
    }
    r.upsert_ragged(
        id,
        &RaggedSource {
            values: &values,
            offsets: &offsets,
        },
    )
    .unwrap();
}

/// A density curve per category over `grid` points from 10 to 90: its
/// ragged values, and the density column `{id}.density`.
fn upload_curve(r: &mut Renderer, id: &str, peaks: &[(f64, f64)], grid: usize) {
    upload_curve_over(r, id, peaks, grid, 0.0);
}

/// [`upload_curve`] with every density at least `floor`.
fn upload_curve_over(r: &mut Renderer, id: &str, peaks: &[(f64, f64)], grid: usize, floor: f64) {
    let mut values = Vec::new();
    let mut density = Vec::new();
    let mut groups = Vec::new();
    for &(peak, spread) in peaks {
        let group: Vec<f64> = (0..grid)
            .map(|k| 10.0 + 80.0 * k as f64 / (grid - 1) as f64)
            .collect();
        for &v in &group {
            density.push((1.0 - ((v - peak) / spread).powi(2)).max(floor));
        }
        values.extend_from_slice(&group);
        groups.push(group);
    }
    upload_ragged(r, id, &groups);
    r.add_columns(&[(
        format!("{id}.density").as_str(),
        &density as &dyn ColumnSource,
    )])
    .unwrap();
    assert_eq!(values.len(), peaks.len() * grid);
}

/// The boxes of the first series over the categories a, b, c, and the
/// second's.
const ONE: [Stats; 3] = [
    [10.0, 20.0, 30.0, 40.0, 50.0, 35.0, 24.0, 36.0],
    [20.0, 30.0, 45.0, 60.0, 70.0, 50.0, 38.0, 52.0],
    [5.0, 15.0, 25.0, 35.0, 45.0, NAN, NAN, NAN],
];
const TWO: [Stats; 3] = [
    [15.0, 25.0, 35.0, 45.0, 55.0, NAN, 30.0, 40.0],
    [25.0, 35.0, 50.0, 65.0, 75.0, 52.0, 44.0, 56.0],
    [10.0, 20.0, 30.0, 40.0, 50.0, NAN, 26.0, 34.0],
];

fn renderer() -> Renderer {
    let mut r = renderer_with(POOL_BYTES);
    let pos = vec![0.0, 1.0, 2.0];
    r.add_columns(&[("pos", &pos as &dyn ColumnSource)])
        .unwrap();
    upload_record(&mut r, "one.record", &ONE);
    upload_record(&mut r, "two.record", &TWO);
    upload_ragged(
        &mut r,
        "one.outliers",
        &[vec![70.0, 85.0], vec![90.0, 8.0], vec![]],
    );
    r
}

fn box_style() -> BoxPlotStyle {
    BoxPlotStyle::new()
        .with_material(Material::Flat)
        .with_corner_radius(6.0)
        .with_outline(true)
        .with_outline_width(2.0)
        .with_outline_color(Color::from_rgb8(30, 30, 40))
        .with_median_width(3.0)
        .with_median_color(Color::from_rgb8(250, 250, 250))
        .with_whisker_width(2.0)
        .with_whisker_color(Color::from_rgb8(90, 90, 20))
        .with_caps(true)
        .with_cap_ratio(0.5)
        .with_notched(false)
        .with_show_mean(true)
        .with_mean_size(9.0)
        .with_mean_color(Color::from_rgb8(20, 200, 220))
        .with_show_outliers(true)
        .with_outlier_size(8.0)
        .with_outlier_color(Color::from_rgb8(240, 140, 20))
        .with_outlier_filled(true)
}

fn boxes(id: &str, color: Color, style: BoxPlotStyle) -> SeriesConfig {
    SeriesConfig::new(
        id,
        "pos",
        format!("{id}.record"),
        DataRenderType::BoxPlot(
            BoxSeries::new(color)
                .with_style(style)
                .with_labels(BoxPlotSeriesLabels::default())
                .with_outliers((id == "one").then(|| "one.outliers".into())),
        ),
    )
}

/// Three categories on the direction's category axis, the value axis over
/// 0..100.
fn chart(direction: CategoryBarDirection) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 480,
        height: 320,
    });
    config.legend.visible = false;
    let categories = Some(
        vec![
            Category::new("a", "A"),
            Category::new("b", "B"),
            Category::new("c", "C"),
        ]
        .into(),
    );
    match direction {
        CategoryBarDirection::Vertical => config.bottom_x.categories = categories,
        CategoryBarDirection::Horizontal => config.left_y.categories = categories,
    }
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Grouped)
            .with_direction(direction)
            .with_group_width(0.8)
            .with_bar_gap(4.0),
    ));
    let mut chart = Chart::new(config);
    match direction {
        CategoryBarDirection::Vertical => chart.set_y_range(0.0, 100.0),
        CategoryBarDirection::Horizontal => chart.set_x_range(0.0, 100.0),
    }
    chart
}

fn picked(refs: Vec<PickedDataRef>) -> DataSelectionsConfig {
    DataSelectionsConfig::new()
        .with_visible(true)
        .with_refs(refs)
        .with_highlight_color(Color::new(1.0, 0.0, 1.0, 1.0))
        .with_outline_width_px(2.5)
}

fn bin(series: &str, bin_index: usize, half: Option<ViolinSide>) -> PickedDataRef {
    PickedDataRef::HistogramBin {
        source_id: None,
        series_id: series.into(),
        bin_index,
        half,
    }
}

#[test]
fn boxes_are_written_as_the_png_draws_them() {
    let mut r = renderer();
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        for notched in [false, true] {
            let style = box_style().with_notched(notched).with_notch_depth(0.25);
            let series = vec![
                boxes("one", Color::from_rgb8(220, 60, 50), style.clone()),
                boxes(
                    "two",
                    Color::from_rgb8(60, 110, 220),
                    style
                        .clone()
                        .with_corner_radius(0.0)
                        .with_outline(false)
                        .with_outlier_shape(BoxOutlierShape::Square),
                ),
            ];
            let mut chart = chart(direction);
            let name = format!(
                "boxes_{direction:?}_{}",
                if notched { "notched" } else { "plain" }
            );
            assert_written_as_drawn(&mut r, &chart, &series, &name);
            // A picked box of each series: the ring follows the corners or
            // the notch, the body brightened inside it.
            chart.config_mut().picked_data =
                Some(picked(vec![bin("one", 1, None), bin("two", 2, None)]));
            assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));
            assert_linked_written_as_drawn(
                &mut r,
                &chart,
                &series,
                &[("one", &[1]), ("two", &[2])],
                &name,
            );
        }
    }
}

/// A box's fill pattern (#790) is written as a tiling pattern over its
/// fill, under its outline and without one, plain and notched, and under
/// a pick: painted as the PNG draws it at 1x and 2x.
#[test]
fn patterned_boxes_are_written_as_the_png_draws_them() {
    use renderer::{FillPattern, FillPatternKind};
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    for notched in [false, true] {
        let style = box_style().with_notched(notched).with_notch_depth(0.25);
        let series = vec![
            boxes(
                "one",
                Color::from_rgb8(220, 60, 50),
                style.clone().with_pattern(Some(
                    FillPattern::new(FillPatternKind::DiagonalCross)
                        .with_spacing(7.0)
                        .with_line_width(2.0),
                )),
            ),
            boxes(
                "two",
                Color::from_rgb8(60, 110, 220),
                style.clone().with_outline(false).with_pattern(Some(
                    FillPattern::new(FillPatternKind::Horizontal)
                        .with_spacing(5.0)
                        .with_color(Some(Color::from_rgb8(250, 250, 250))),
                )),
            ),
        ];
        let mut chart = chart(direction);
        let name = format!(
            "pattern_boxes_{}",
            if notched { "notched" } else { "plain" }
        );
        assert_written_as_drawn(&mut r, &chart, &series, &name);
        chart.config_mut().picked_data = Some(picked(vec![bin("one", 1, None)]));
        assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));
    }
}

fn violin_renderer() -> Renderer {
    let mut r = renderer();
    let peaks = [(50.0, 40.0), (45.0, 30.0), (60.0, 35.0)];
    upload_curve(&mut r, "sym", &peaks, 81);
    upload_curve(&mut r, "lo", &[(35.0, 25.0); 3], 81);
    upload_curve(&mut r, "hi", &[(65.0, 25.0); 3], 81);
    let cat: Vec<f64> = (0..300).map(|i| f64::from(i / 100)).collect();
    let value: Vec<f64> = (0..300).map(|i| 30.0 + f64::from(i % 41)).collect();
    r.add_columns(&[
        ("pt.cat", &cat as &dyn ColumnSource),
        ("pt.value", &value as &dyn ColumnSource),
    ])
    .unwrap();
    r
}

fn half(curve: &str, fill: Color, outline: bool) -> ViolinHalf {
    ViolinHalf::new(curve, format!("{curve}.density"), 1.0).with_style(
        ViolinStyle::new()
            .with_fill(Some(fill))
            .with_outline(outline)
            .with_outline_width(1.5)
            .with_outline_color(Color::from_rgb8(20, 20, 30)),
    )
}

fn violin_series(body: ViolinBody, points: bool) -> SeriesConfig {
    let mut boxes = BoxSeries::new(Color::from_rgb8(240, 240, 240))
        .with_style(
            box_style()
                .with_corner_radius(0.0)
                .with_outline(false)
                .with_show_mean(false)
                .with_show_outliers(false)
                .with_caps(false),
        )
        .with_labels(BoxPlotSeriesLabels::default())
        .with_violin(Some(Violin::new(body).with_box_width(0.25)));
    if points {
        boxes = boxes.with_points(Some(
            BoxPoints::new("pt.cat", "pt.value").with_style(
                BoxPointsStyle::new()
                    .with_color(Color::from_rgb8(230, 120, 20))
                    .with_size(3.0)
                    .with_shape(BoxOutlierShape::Circle)
                    .with_filled(true)
                    .with_jitter(0.6)
                    .with_offset(0.0),
            ),
        ));
    }
    SeriesConfig::new("v", "pos", "one.record", DataRenderType::BoxPlot(boxes))
}

#[test]
fn violins_and_raw_points_are_written_as_the_png_draws_them() {
    let mut r = violin_renderer();
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        let symmetric = ViolinBody::Symmetric(half("sym", Color::from_rgb8(120, 170, 230), true));
        let split = ViolinBody::Split {
            low: Some(half("lo", Color::from_rgb8(230, 150, 150), true)),
            high: Some(half("hi", Color::from_rgb8(150, 210, 150), false)),
        };
        for (body, label) in [(symmetric, "mirrored"), (split, "split")] {
            let series = vec![violin_series(body, true)];
            let mut chart = chart(direction);
            let name = format!("violin_{direction:?}_{label}");
            assert_written_as_drawn(&mut r, &chart, &series, &name);
            // A picked violin with its box, then one half, then a point.
            chart.config_mut().picked_data = Some(picked(vec![bin("v", 1, None)]));
            assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));
            assert_linked_written_as_drawn(&mut r, &chart, &series, &[("v", &[1])], &name);
            if label == "split" {
                chart.config_mut().picked_data =
                    Some(picked(vec![bin("v", 0, Some(ViolinSide::Low))]));
                assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked_half"));
            }
            chart.config_mut().picked_data = Some(picked(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "v".into(),
                point_index: 117,
            }]));
            assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked_point"));
        }
    }
}

/// Boxes with violins and raw points at numeric positions (#900): days
/// 1, 2 and 14 with a one-day slot, and doses 0.1, 1 and 10 on a
/// logarithmic axis with a half-decade slot, written as the PNG draws them
/// at 1x and 2x, plain and with a picked box.
#[test]
fn boxes_at_numeric_positions_are_written_as_the_png_draws_them() {
    let mut r = violin_renderer();
    let days = vec![1.0, 2.0, 14.0];
    let doses = vec![0.1, 1.0, 10.0];
    let day_points: Vec<f64> = (0..300).map(|i| days[i / 100]).collect();
    let dose_points: Vec<f64> = (0..300).map(|i| doses[i / 100]).collect();
    r.add_columns(&[
        ("days", &days as &dyn ColumnSource),
        ("doses", &doses as &dyn ColumnSource),
        ("pt.day", &day_points as &dyn ColumnSource),
        ("pt.dose", &dose_points as &dyn ColumnSource),
    ])
    .unwrap();
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        for log in [false, true] {
            let mut series = violin_series(
                ViolinBody::Symmetric(half("sym", Color::from_rgb8(120, 170, 230), true)),
                true,
            );
            let (positions, points, range) = if log {
                ("doses", "pt.dose", (0.03, 30.0))
            } else {
                ("days", "pt.day", (0.0, 15.0))
            };
            series.x_column = positions.into();
            let DataRenderType::BoxPlot(boxes) = &mut series.render_type else {
                unreachable!()
            };
            if log {
                boxes.slot_decades = Some(0.5);
            } else {
                boxes.slot_width = Some(1.0);
            }
            if let Some(violin) = &mut boxes.violin {
                violin.box_width = 0.6;
            }
            if let Some(p) = &mut boxes.points {
                p.positions = points.into();
            }
            let mut chart = chart(direction);
            {
                let config = chart.config_mut();
                let axis = match direction {
                    CategoryBarDirection::Vertical => &mut config.bottom_x,
                    CategoryBarDirection::Horizontal => &mut config.left_y,
                };
                axis.categories = None;
                if log {
                    axis.scale = renderer::config::AxisScale::Logarithmic;
                }
            }
            match direction {
                CategoryBarDirection::Vertical => chart.set_x_range(range.0, range.1),
                CategoryBarDirection::Horizontal => chart.set_y_range(range.0, range.1),
            }
            let series = vec![series];
            let name = format!(
                "numeric_{direction:?}_{}",
                if log { "log" } else { "linear" }
            );
            assert_written_as_drawn(&mut r, &chart, &series, &name);
            chart.config_mut().picked_data = Some(picked(vec![bin("v", 2, None)]));
            assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));
        }
    }
}

#[test]
fn violins_and_points_past_one_chunk_are_written_whole() {
    let mut r = renderer();
    // Two records a segment and one a point: past one chunk of records
    // each, so the export reads several chunks of both.
    let records = (renderer::VECTOR_MARKS_CHUNK_BYTES / 48) as usize;
    let grid = records / 2 / 3 + 777;
    upload_curve_over(
        &mut r,
        "dense",
        &[(50.0, 40.0), (40.0, 30.0), (60.0, 30.0)],
        grid,
        0.2,
    );
    let n = records + 4321;
    let cat: Vec<f64> = (0..n).map(|i| (i % 3) as f64).collect();
    let value: Vec<f64> = (0..n).map(|i| 20.0 + (i % 61) as f64).collect();
    r.add_columns(&[
        ("dense.cat", &cat as &dyn ColumnSource),
        ("dense.value", &value as &dyn ColumnSource),
    ])
    .unwrap();
    let boxes = BoxSeries::new(Color::from_rgb8(240, 240, 240))
        .with_style(box_style().with_show_outliers(false).with_show_mean(false))
        .with_labels(BoxPlotSeriesLabels::default())
        .with_violin(Some(
            Violin::new(ViolinBody::Symmetric(half(
                "dense",
                Color::from_rgb8(120, 170, 230),
                true,
            )))
            .with_box_width(0.2),
        ))
        .with_points(Some(
            BoxPoints::new("dense.cat", "dense.value").with_style(
                BoxPointsStyle::new()
                    .with_color(Color::from_rgb8(20, 120, 61))
                    .with_size(1.0)
                    .with_shape(BoxOutlierShape::Square)
                    .with_filled(true)
                    .with_jitter(0.8)
                    .with_offset(0.0),
            ),
        ));
    let series = vec![SeriesConfig::new(
        "v",
        "pos",
        "one.record",
        DataRenderType::BoxPlot(boxes),
    )];
    let chart = chart(CategoryBarDirection::Vertical);
    let text = svg(&mut r, &chart, &series, marks(1.0)).expect("SVG export");
    // Every raw point is one marker of its colour.
    let points = text.matches("#14783d").count();
    assert_eq!(points, n, "one marker per point");
    // The violins' fill paths hold one subpath per segment with a width.
    let fill = "fill=\"#78aae6\"";
    let segments: usize = text
        .lines()
        .filter(|l| l.contains(fill))
        .map(|l| l.matches('M').count())
        .sum();
    assert_eq!(segments, 3 * (grid - 1), "one trapezoid per segment");
}

#[test]
fn a_box_with_outliers_past_one_chunk_is_written_whole() {
    let mut r = renderer();
    // One box holds more outliers than a chunk has records, so its records
    // are read in several chunks of that one box (rule 10).
    let records = (renderer::VECTOR_MARKS_CHUNK_BYTES / 48) as usize;
    let n = records + 1234;
    let many: Vec<f64> = (0..n).map(|i| 55.0 + (i % 41) as f64).collect();
    upload_ragged(&mut r, "one.outliers", &[many, vec![90.0], vec![]]);
    let series = vec![boxes(
        "one",
        Color::from_rgb8(220, 60, 50),
        box_style().with_show_mean(false),
    )];
    let chart = chart(CategoryBarDirection::Vertical);
    let text = svg(&mut r, &chart, &series, marks(1.0)).expect("SVG export");
    // Every outlier is one marker of its colour.
    assert_eq!(
        text.matches("#f08c14").count(),
        n + 1,
        "one marker per outlier"
    );
}

/// Box bodies in Matte (the default box material), Ceramic and Enamel are
/// written as their mean lit colour: the same picture as the PNG at 1x and
/// 2x, SVG and PDF, a picked box too, and a violin's box in the default
/// style. The texture the file leaves out moves no edge; the colour
/// difference inside the bodies is pinned (mean and 99.9th percentile).
#[test]
fn lit_boxes_are_written_in_their_mean_colour() {
    assert_eq!(BoxPlotStyle::new().material, Material::Matte);
    let mut r = renderer();
    for material in [Material::Matte, Material::Ceramic, Material::Enamel] {
        for direction in [
            CategoryBarDirection::Vertical,
            CategoryBarDirection::Horizontal,
        ] {
            let style = box_style().with_material(material);
            let series = vec![
                boxes("one", Color::from_rgb8(220, 60, 50), style.clone()),
                boxes(
                    "two",
                    Color::new(0.24, 0.43, 0.86, 0.7),
                    style.with_outline(false),
                ),
            ];
            let mut chart = chart(direction);
            let name = format!("lit_{material:?}_{direction:?}");
            assert_written_as_drawn(&mut r, &chart, &series, &name);
            assert_mean_colour(&mut r, &chart, &series, &name);
            chart.config_mut().picked_data =
                Some(picked(vec![bin("one", 1, None), bin("two", 2, None)]));
            assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));
        }
    }
    // A violin series in the default box style (Matte).
    let mut r = violin_renderer();
    let body = ViolinBody::Symmetric(half("sym", Color::from_rgb8(120, 170, 230), true));
    let mut series = violin_series(body, false);
    if let DataRenderType::BoxPlot(b) = &mut series.render_type {
        b.style = BoxPlotStyle::new()
            .with_show_outliers(false)
            .with_show_mean(false);
    }
    let chart = chart(CategoryBarDirection::Vertical);
    assert_written_as_drawn(&mut r, &chart, &[series.clone()], "lit_violin");
    assert_mean_colour(&mut r, &chart, &[series], "lit_violin");
}

/// The marks export's solid colours lie within the pinned difference of
/// the PNG's: a mean of at most 1.5 and a 99.9th percentile of at most 3
/// steps of 255, SVG and PDF, at 1x and 2x.
fn assert_mean_colour(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], name: &str) {
    for scale in SCALES {
        let text = svg(r, chart, series, marks(scale)).expect("SVG export");
        let drawn = png(r, chart, series, scale);
        let size = (drawn.width, drawn.height);
        for (file, which) in [
            (svg_raster::rasterize(&text), "SVG"),
            (
                pdf_raster::marks_picture(r, chart, series, scale, &text, size),
                "PDF",
            ),
        ] {
            let (mean, p999, max, n) = svg_raster::solid_colour_difference(&drawn, &file);
            eprintln!(
                "{name} at {scale}x, {which}: mean {mean:.3}, p99.9 {p999}, max {max} over {n} px"
            );
            assert!(
                n > 0 && mean <= 1.5 && p999 <= 3,
                "{name} at {scale}x, {which}: mean {mean:.3}, p99.9 {p999}, max {max} over {n} px"
            );
        }
    }
}

#[test]
fn a_box_material_whose_texture_shows_and_value_labels_are_refused() {
    let mut r = renderer();
    let chart = chart(CategoryBarDirection::Vertical);
    for material in [
        Material::Paper,
        Material::Wood,
        Material::BrushedMetal,
        Material::SatinMetal,
        Material::Hatch,
    ] {
        let series = vec![boxes(
            "one",
            Color::from_rgb8(220, 60, 50),
            box_style().with_material(material),
        )];
        let refused = svg(&mut r, &chart, &series, marks(1.0));
        assert!(
            matches!(&refused, Err(FiggyError::VectorDataUnsupported { series_id, .. }) if series_id == "one"),
            "a {material:?} box is not written as marks: {refused:?}"
        );
    }
    let series = vec![boxes(
        "one",
        Color::from_rgb8(220, 60, 50),
        box_style().with_material(Material::Wood),
    )];
    // The image export of the same document still works.
    svg(&mut r, &chart, &series, ExportOptions::document(1.0)).expect("image SVG export");
    let mut labelled = boxes("one", Color::from_rgb8(220, 60, 50), box_style());
    if let DataRenderType::BoxPlot(b) = &mut labelled.render_type {
        b.labels = BoxPlotSeriesLabels::new()
            .with_placement(BoxPlotLabels::Median)
            .with_text(["30", "45", "25"].map(String::from).to_vec());
    }
    let refused = svg(&mut r, &chart, &[labelled], marks(1.0));
    assert!(
        matches!(&refused, Err(FiggyError::VectorDataUnsupported { series_id, reason }) if series_id == "one" && reason.contains("label")),
        "labelled boxes are not written as marks: {refused:?}"
    );
}

/// A picked box narrower than its highlight ring (a violin's box at 0.05
/// of the slot) has no inside to brighten: the export writes a clip that
/// holds nothing, never an empty path, and paints the PNG's picture.
#[test]
fn a_picked_box_narrower_than_its_ring_is_written_as_drawn() {
    let mut r = violin_renderer();
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        let mut series = violin_series(
            ViolinBody::Symmetric(half("sym", Color::from_rgb8(120, 170, 230), true)),
            false,
        );
        if let DataRenderType::BoxPlot(boxes) = &mut series.render_type {
            if let Some(violin) = &mut boxes.violin {
                violin.box_width = 0.05;
            }
        }
        let series = vec![series];
        let mut chart = chart(direction);
        chart.config_mut().picked_data = Some(picked(vec![bin("v", 1, None)]));
        for scale in SCALES {
            let text = svg(&mut r, &chart, &series, marks(scale)).expect("SVG export");
            assert!(
                !text.contains("d=\"\""),
                "{direction:?} {scale}x: an empty path"
            );
        }
        assert_written_as_drawn(
            &mut r,
            &chart,
            &series,
            &format!("narrow_box_{direction:?}"),
        );
    }
}

/// A violin's fill pattern (#901) is written as a tiling pattern over its
/// fill, on a mirrored body and on each half of a split body, with and
/// without an outline and under a pick: painted as the PNG draws it at 1x
/// and 2x.
#[test]
fn patterned_violins_are_written_as_the_png_draws_them() {
    use renderer::{FillPattern, FillPatternKind};
    let mut r = violin_renderer();
    let patterned = |curve: &str, fill: Color, outline: bool, pattern: FillPattern| {
        let mut h = half(curve, fill, outline);
        h.style.pattern = Some(pattern);
        h
    };
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        let symmetric = ViolinBody::Symmetric(patterned(
            "sym",
            Color::from_rgb8(120, 170, 230),
            true,
            FillPattern::new(FillPatternKind::DiagonalCross)
                .with_spacing(7.0)
                .with_line_width(2.0),
        ));
        let split = ViolinBody::Split {
            low: Some(patterned(
                "lo",
                Color::from_rgb8(230, 150, 150),
                true,
                FillPattern::new(FillPatternKind::Horizontal)
                    .with_spacing(5.0)
                    .with_color(Some(Color::from_rgb8(250, 250, 250))),
            )),
            high: Some(half("hi", Color::from_rgb8(150, 210, 150), false)),
        };
        for (body, label) in [(symmetric, "mirrored"), (split, "split")] {
            let series = vec![violin_series(body, false)];
            let mut chart = chart(direction);
            let name = format!("pattern_violin_{direction:?}_{label}");
            assert_written_as_drawn(&mut r, &chart, &series, &name);
            chart.config_mut().picked_data = Some(picked(vec![bin("v", 1, None)]));
            assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));
        }
    }
}

/// A fill pattern over a translucent box or violin fill (#936) has one
/// colour in every output: the PNG lays the ink, at the fill's alpha, over
/// the fill, as the SVG and PDF tiles do. A coloured pattern and the
/// automatic contrast, at 1x and 2x.
#[test]
fn patterns_over_translucent_boxes_and_violins_are_written_as_drawn() {
    use renderer::{FillPattern, FillPatternKind};
    let mut r = violin_renderer();
    let lines = FillPattern::new(FillPatternKind::Horizontal)
        .with_spacing(16.0)
        .with_line_width(5.0);
    let fill = Color::new(0.839, 0.329, 0.078, 0.35);
    let direction = CategoryBarDirection::Vertical;
    for (pattern, label) in [
        (
            lines.with_color(Some(Color::from_rgb8(118, 46, 11))),
            "coloured",
        ),
        (lines, "auto"),
    ] {
        let style = box_style()
            .with_outline(false)
            .with_show_mean(false)
            .with_median_width(0.0)
            .with_pattern(Some(pattern));
        let series = vec![boxes("two", fill, style)];
        let chart = chart(direction);
        assert_translucent_written_as_drawn(&mut r, &chart, &series, &format!("boxes_{label}"));
        let mut h = half("sym", fill, false);
        h.style.pattern = Some(pattern);
        let series = vec![violin_series(ViolinBody::Symmetric(h), false)];
        assert_translucent_written_as_drawn(&mut r, &chart, &series, &format!("violins_{label}"));
    }
}

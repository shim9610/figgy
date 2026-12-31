//! Vector data marks in the SVG export (#752, phase 3: histograms, category
//! bars and range bars).
//!
//! - The file's own picture (`support/svg_raster.rs` paints its elements in
//!   order, independently of the renderer) is the PNG export of the same
//!   document at 1x and 2x: histogram bins with a border and a gap in both
//!   orientations, a histogram whose bins are narrower than a pixel (its
//!   envelope), grouped and stacked category bars with rounded corners and
//!   an outline in both directions, range bars with whiskers, direction
//!   colours, a connector and progress, and a picked bar of each kind (a
//!   range bar's without its progress fade).
//! - Bars past one chunk of records are written whole, every bar a path
//!   (rule 10).
//! - Category and range bars in Matte, Ceramic and Enamel are written as
//!   their mean lit colour: the same picture, the colour within a pinned
//!   difference of the PNG's textured body.
//! - A bar material whose texture shows on a flat body, and value labels,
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
use harness::{SCALES, flat_style, renderer_with};

use renderer::config::Category;
use renderer::data_config::{
    BarGroups, BarOrientation, CategoryBarDirection, CategoryBarLabels, CategoryBarMode,
    CategoryBarSeriesLabels, DataBarStyleConfig, RangeColor, RangeConnector, RangeProgress,
    RangeTotal, RangeWhiskers,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CategoryBarSeries, Chart, Color, DataRenderType, DataSelectionsConfig, ExportOptions,
    ExportSource, FiggyError, HistogramSeries, Material, PickedDataRef, RangeBarSeries, Renderer,
    SeriesConfig, VectorData,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;

fn base_config(width: u32, height: u32) -> renderer::Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width,
        height,
    });
    config.legend.visible = false;
    config
}

fn upload(r: &mut Renderer, name: &str, values: Vec<f64>) {
    r.add_columns(&[(name, &values as &dyn renderer::ColumnSource)])
        .expect("upload");
}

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

/// Check that the marks export of `series` writes no image and paints the
/// PNG's picture at 1x and 2x.
fn assert_written_as_drawn(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], name: &str) {
    for scale in SCALES {
        let text = svg(r, chart, series, marks(scale)).expect("SVG export");
        let drawn = png(r, chart, series, scale);
        if let Ok(dir) = std::env::var("FIGGY_PICTURE_DUMP") {
            std::fs::write(format!("{dir}/{name}_{scale}.svg"), &text).unwrap();
            let pdf = r
                .export_pdf(ExportSource::Chart { chart, series }, marks(scale))
                .block_on()
                .expect("PDF export");
            std::fs::write(format!("{dir}/{name}_{scale}.pdf"), pdf).unwrap();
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
        if let Ok(dir) = std::env::var("FIGGY_PICTURE_DUMP") {
            std::fs::write(format!("{dir}/{name}_{scale}.svg"), &text).unwrap();
        }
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

fn picked(series_id: &str, bins: &[usize]) -> DataSelectionsConfig {
    DataSelectionsConfig::new()
        .with_visible(true)
        .with_refs(
            bins.iter()
                .map(|&bin_index| PickedDataRef::HistogramBin {
                    source_id: None,
                    series_id: series_id.into(),
                    bin_index,
                    half: None,
                })
                .collect(),
        )
        .with_highlight_color(Color::new(1.0, 0.0, 1.0, 1.0))
        .with_outline_width_px(2.5)
}

fn histogram(id: &str, x: &str, y: &str, bar: DataBarStyleConfig) -> SeriesConfig {
    SeriesConfig::new(
        id,
        x,
        y,
        DataRenderType::Histogram(HistogramSeries::new().with_bar(bar)),
    )
}

#[test]
fn histogram_bins_are_written_as_the_png_draws_them() {
    let mut r = renderer_with(POOL_BYTES);
    let n = 12;
    upload(&mut r, "edges", (0..=n).map(|i| i as f64 * 0.5).collect());
    upload(
        &mut r,
        "counts",
        (0..n)
            .map(|i| 1.0 + 2.5 * (i as f64 * 0.6).sin().abs())
            .collect(),
    );
    for orientation in [BarOrientation::Vertical, BarOrientation::Horizontal] {
        let (x, y) = match orientation {
            BarOrientation::Vertical => ("edges", "counts"),
            BarOrientation::Horizontal => ("counts", "edges"),
        };
        let series = vec![histogram(
            "hist",
            x,
            y,
            DataBarStyleConfig::new()
                .with_fill_color(Color::from_rgb8(90, 140, 220))
                .with_border_color(Color::from_rgb8(20, 30, 60))
                .with_border_width(1.5)
                .with_baseline(0.0)
                .with_gap_px(3.0)
                .with_width_ratio(1.0)
                .with_orientation(orientation.clone()),
        )];
        let mut chart = Chart::new(base_config(420, 300));
        match orientation {
            BarOrientation::Vertical => {
                chart.set_x_range(-0.3, 6.3);
                chart.set_y_range(0.0, 4.0);
            }
            BarOrientation::Horizontal => {
                chart.set_x_range(0.0, 4.0);
                chart.set_y_range(-0.3, 6.3);
            }
        }
        let name = format!("histogram_{orientation:?}");
        assert_written_as_drawn(&mut r, &chart, &series, &name);
        // Two picked bins: the ring and the emphasis over the bin.
        chart.config_mut().picked_data = Some(picked("hist", &[2, 7]));
        assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));
        assert_linked_written_as_drawn(&mut r, &chart, &series, &[("hist", &[2, 7])], &name);
    }
}

#[test]
fn a_histogram_narrower_than_a_pixel_is_written_as_its_envelope() {
    let mut r = renderer_with(POOL_BYTES);
    // Far more bins than the plot has pixel columns: the draw paints the
    // envelope, one column each, and the export writes those columns.
    let n = 4000;
    upload(
        &mut r,
        "dense_edges",
        (0..=n).map(|i| i as f64 * 6.0 / n as f64).collect(),
    );
    upload(
        &mut r,
        "dense_counts",
        (0..n)
            .map(|i| 2.0 + 1.5 * (i as f64 * 0.013).sin() + 0.4 * (i as f64 * 0.31).cos())
            .collect(),
    );
    let series = vec![histogram(
        "dense",
        "dense_edges",
        "dense_counts",
        DataBarStyleConfig::new()
            .with_fill_color(Color::from_rgb8(200, 90, 30))
            .with_border_width(0.0)
            .with_baseline(0.0)
            .with_gap_px(0.0)
            .with_width_ratio(1.0)
            .with_orientation(BarOrientation::Vertical),
    )];
    let mut chart = Chart::new(base_config(360, 240));
    chart.set_x_range(0.0, 6.0);
    chart.set_y_range(0.0, 4.5);
    assert_written_as_drawn(&mut r, &chart, &series, "envelope");
}

/// Three categories on the direction's category axis, the value axis over
/// `value`.
fn category_chart(
    mode: CategoryBarMode,
    direction: CategoryBarDirection,
    value: (f64, f64),
) -> Chart {
    let mut config = base_config(420, 300);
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
            .with_mode(mode)
            .with_direction(direction)
            .with_group_width(0.8)
            .with_bar_gap(4.0),
    ));
    let mut chart = Chart::new(config);
    match direction {
        CategoryBarDirection::Vertical => chart.set_y_range(value.0, value.1),
        CategoryBarDirection::Horizontal => chart.set_x_range(value.0, value.1),
    }
    chart
}

fn category_bars(
    id: &str,
    direction: CategoryBarDirection,
    color: Color,
    style: renderer::CategoryBarStyle,
) -> SeriesConfig {
    let (x, y) = match direction {
        CategoryBarDirection::Vertical => ("pos", id),
        CategoryBarDirection::Horizontal => (id, "pos"),
    };
    SeriesConfig::new(
        id,
        x,
        y,
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(color)
                .with_style(style)
                .with_labels(Default::default())
                .with_label_format(Default::default()),
        ),
    )
}

#[test]
fn category_bars_are_written_as_the_png_draws_them() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "pos", vec![0.0, 1.0, 2.0]);
    upload(&mut r, "one", vec![10.0, 20.0, 5.0]);
    upload(&mut r, "two", vec![20.0, -10.0, 15.0]);
    let rounded = flat_style()
        .with_corner_radius(8.0)
        .with_outline(true)
        .with_outline_width(2.0)
        .with_outline_color(Color::new(0.1, 0.1, 0.1, 0.8));
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        for mode in [CategoryBarMode::Grouped, CategoryBarMode::Stacked] {
            let series = vec![
                category_bars(
                    "one",
                    direction,
                    Color::from_rgb8(220, 60, 50),
                    rounded.clone(),
                ),
                category_bars(
                    "two",
                    direction,
                    Color::new(0.15, 0.35, 0.9, 0.6),
                    flat_style().with_corner_radius(4.0),
                ),
            ];
            let mut chart = category_chart(mode, direction, (-15.0, 40.0));
            let name = format!("category_{direction:?}_{mode:?}");
            assert_written_as_drawn(&mut r, &chart, &series, &name);
            // A picked bar of each series: the ring follows its corners.
            let mut selection = picked("one", &[1]);
            selection.refs.push(PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "two".into(),
                bin_index: 2,
                half: None,
            });
            chart.config_mut().picked_data = Some(selection);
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

#[test]
fn range_bars_are_written_as_the_png_draws_them() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "pos", vec![0.0, 1.0, 2.0]);
    upload(&mut r, "start", vec![20.0, 70.0, 30.0]);
    upload(&mut r, "end", vec![60.0, 40.0, 80.0]);
    upload(&mut r, "low", vec![10.0, 30.0, 25.0]);
    upload(&mut r, "high", vec![70.0, 85.0, 90.0]);
    upload(&mut r, "total", vec![0.0, 0.0, 1.0]);
    upload(&mut r, "progress", vec![0.5, f64::NAN, 0.25]);
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        let mut bars = RangeBarSeries::new(Color::from_rgb8(200, 40, 40), "start")
            .with_style(flat_style().with_corner_radius(5.0))
            .with_color_by(RangeColor::Direction {
                up: Color::from_rgb8(30, 160, 70),
                down: Color::from_rgb8(40, 80, 210),
                total: Some(RangeTotal::new("total", Color::from_rgb8(20, 170, 190))),
            })
            .with_labels(CategoryBarSeriesLabels::default());
        bars.whiskers = Some(
            RangeWhiskers::new("low", "high", 2.0).with_color(Some(Color::from_rgb8(160, 130, 0))),
        );
        bars.connector = Some(
            RangeConnector::new()
                .with_color(Color::from_rgb8(230, 120, 20))
                .with_width(2.0),
        );
        bars.progress = Some(RangeProgress::new("progress", 0.3));
        let mut series = vec![SeriesConfig::new(
            "ranges",
            "pos",
            "end",
            DataRenderType::RangeBars(bars),
        )];
        let mut chart = category_chart(CategoryBarMode::Grouped, direction, (0.0, 100.0));
        let name = format!("range_{direction:?}");
        assert_written_as_drawn(&mut r, &chart, &series, &name);
        // Picked bars without the fade: past a progress split the
        // emphasis is written as white at its opacity (`e · (1 − colour)`
        // instead of `e`, documented on the writer), which the colour
        // tolerance here does not cover.
        if let DataRenderType::RangeBars(bars) = &mut series[0].render_type {
            bars.progress = None;
        }
        chart.config_mut().picked_data = Some(picked("ranges", &[0, 2]));
        assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));
        assert_linked_written_as_drawn(&mut r, &chart, &series, &[("ranges", &[0, 2])], &name);
        // With the fade, the backdrop the draw brightens through it is
        // written as white at the emphasis (`open_emphasis`), under the
        // bars written again.
        if let DataRenderType::RangeBars(bars) = &mut series[0].render_type {
            bars.progress = Some(RangeProgress::new("progress", 0.3));
        }
        let text = svg(&mut r, &chart, &series, marks(1.0)).expect("SVG export");
        assert!(
            text.contains("fill=\"#ffffff\" fill-opacity=\"0.08\""),
            "{name}: a picked bar's faded part brightens its backdrop"
        );
    }
}

/// A picked category or range bar narrower than its highlight ring has no
/// inside to brighten: the export writes a clip that holds nothing (a
/// closed point, never an empty path, which a PDF cannot hold and which
/// SVG readers treat unevenly), and paints the PNG's picture at 1x and 2x.
#[test]
fn a_picked_bar_narrower_than_its_ring_is_written_as_drawn() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "pos", vec![0.0, 1.0, 2.0]);
    upload(&mut r, "one", vec![10.0, 20.0, 5.0]);
    upload(&mut r, "start", vec![2.0, 5.0, 1.0]);
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        let bars = category_bars(
            "one",
            direction,
            Color::from_rgb8(220, 60, 50),
            flat_style(),
        );
        let ranges = SeriesConfig::new(
            "ranges",
            "pos",
            "one",
            DataRenderType::RangeBars(
                RangeBarSeries::new(Color::from_rgb8(40, 80, 210), "start")
                    .with_style(flat_style())
                    .with_color_by(RangeColor::Single)
                    .with_labels(CategoryBarSeriesLabels::default()),
            ),
        );
        for series in [bars, ranges] {
            let mut chart = category_chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
            // These slot shares leave a bar about 5 px across (the
            // horizontal chart's slots are shorter), inside the ring's two
            // 2.5 px bands.
            chart.config_mut().bar_groups_mut().group_width = match direction {
                CategoryBarDirection::Vertical => 0.05,
                _ => 0.07,
            };
            let id = series.series_id.clone();
            chart.config_mut().picked_data = Some(picked(&id, &[1]));
            let series = vec![series];
            for scale in [1.0f32, 2.0] {
                let text = svg(&mut r, &chart, &series, marks(scale)).expect("SVG export");
                assert!(
                    !text.contains("d=\"\""),
                    "{id} {direction:?} {scale}x: an empty path"
                );
            }
            assert_written_as_drawn(
                &mut r,
                &chart,
                &series,
                &format!("narrow_{id}_{direction:?}"),
            );
        }
    }
}

/// Fill patterns (#790) are written as tiling patterns over flat fills:
/// every kind on category bars (one coloured, one in the automatic
/// contrast on a dark fill), with outlines, rounded corners, picks and
/// on range bars, painted as the PNG draws them at 1x and 2x.
#[test]
fn fill_patterns_are_written_as_the_png_draws_them() {
    use renderer::{FillPattern, FillPatternKind};
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "pos", vec![0.0, 1.0, 2.0]);
    upload(&mut r, "one", vec![10.0, 20.0, 5.0]);
    upload(&mut r, "two", vec![20.0, -10.0, 15.0]);
    let direction = CategoryBarDirection::Vertical;
    for (k, kind) in FillPatternKind::ALL.iter().enumerate() {
        let pattern = FillPattern::new(*kind)
            .with_spacing(7.0)
            .with_line_width(2.0);
        let series = vec![
            category_bars(
                "one",
                direction,
                Color::from_rgb8(220, 60, 50),
                flat_style()
                    .with_corner_radius(6.0)
                    .with_outline(true)
                    .with_outline_width(2.0)
                    .with_outline_color(Color::new(0.1, 0.1, 0.1, 0.8))
                    .with_pattern(Some(
                        pattern.with_color(Some(Color::from_rgb8(250, 240, 90))),
                    )),
            ),
            category_bars(
                "two",
                direction,
                Color::from_rgb8(20, 30, 60),
                flat_style().with_pattern(Some(pattern)),
            ),
        ];
        let mut chart = category_chart(CategoryBarMode::Grouped, direction, (-15.0, 40.0));
        let name = format!("pattern_{kind:?}");
        let text = svg(&mut r, &chart, &series, marks(1.0)).expect("SVG export");
        assert!(text.contains("<pattern id=\"p2\""), "{name}: two tiles");
        assert_written_as_drawn(&mut r, &chart, &series, &name);
        if k == 0 {
            chart.config_mut().picked_data = Some(picked("one", &[1]));
            assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));
        }
    }
    // A range bar's body.
    upload(&mut r, "start", vec![20.0, 70.0, 30.0]);
    upload(&mut r, "end", vec![60.0, 40.0, 80.0]);
    let bars = RangeBarSeries::new(Color::from_rgb8(40, 120, 200), "start")
        .with_style(flat_style().with_corner_radius(5.0).with_pattern(Some(
            FillPattern::new(FillPatternKind::Cross).with_spacing(6.0),
        )))
        .with_labels(CategoryBarSeriesLabels::default());
    let series = vec![SeriesConfig::new(
        "ranges",
        "pos",
        "end",
        DataRenderType::RangeBars(bars),
    )];
    let chart = category_chart(CategoryBarMode::Grouped, direction, (0.0, 100.0));
    assert_written_as_drawn(&mut r, &chart, &series, "pattern_range");
}

/// A fill pattern over a translucent fill (#936) has one colour in every
/// output: the PNG lays the ink, at the fill's alpha, over the fill, as
/// the SVG and PDF tiles do. Category and range bars, a coloured pattern
/// and the automatic contrast, at 1x and 2x.
#[test]
fn patterns_over_translucent_fills_are_written_as_the_png_draws_them() {
    use renderer::{FillPattern, FillPatternKind};
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "pos", vec![0.0, 1.0, 2.0]);
    upload(&mut r, "one", vec![10.0, 20.0, 5.0]);
    let direction = CategoryBarDirection::Vertical;
    // Wide lines far apart, so their cores and the fill between them are
    // flat.
    let lines = FillPattern::new(FillPatternKind::Vertical)
        .with_spacing(16.0)
        .with_line_width(5.0);
    let fill = Color::new(0.839, 0.329, 0.078, 0.35);
    for (pattern, label) in [
        (
            lines.with_color(Some(Color::from_rgb8(118, 46, 11))),
            "coloured",
        ),
        (lines, "auto"),
    ] {
        let series = vec![category_bars(
            "one",
            direction,
            fill,
            flat_style().with_pattern(Some(pattern)),
        )];
        let chart = category_chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
        assert_translucent_written_as_drawn(&mut r, &chart, &series, &format!("bars_{label}"));
    }
    upload(&mut r, "start", vec![2.0, 5.0, 1.0]);
    let ranges = SeriesConfig::new(
        "ranges",
        "pos",
        "one",
        DataRenderType::RangeBars(
            RangeBarSeries::new(fill, "start")
                .with_style(
                    flat_style()
                        .with_pattern(Some(lines.with_color(Some(Color::from_rgb8(118, 46, 11))))),
                )
                .with_color_by(RangeColor::Single)
                .with_labels(CategoryBarSeriesLabels::default()),
        ),
    );
    let chart = category_chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
    assert_translucent_written_as_drawn(&mut r, &chart, &[ranges], "ranges_coloured");
}

#[test]
fn bars_past_one_chunk_are_written_whole() {
    let mut r = renderer_with(POOL_BYTES);
    // Five quad records a bin: past one chunk of records, so the export
    // reads several chunks. The plot shows the first 400 bins, each wider
    // than a pixel, so every bin is its own bar and none goes to the
    // envelope; the bins past the plot are drawn and written clipped.
    let records = renderer::VECTOR_MARKS_CHUNK_BYTES / 48;
    let n = (records / 5) as usize + 1234;
    upload(&mut r, "wide_edges", (0..=n).map(|i| i as f64).collect());
    upload(
        &mut r,
        "wide_counts",
        (0..n).map(|i| 1.0 + (i % 7) as f64).collect(),
    );
    let series = vec![histogram(
        "wide",
        "wide_edges",
        "wide_counts",
        DataBarStyleConfig::new()
            .with_fill_color(Color::from_rgb8(20, 120, 61))
            .with_border_width(0.0)
            .with_baseline(0.0)
            .with_gap_px(0.0)
            .with_width_ratio(1.0)
            .with_orientation(BarOrientation::Vertical),
    )];
    let mut chart = Chart::new(base_config(720, 160));
    chart.set_x_range(0.0, 400.0);
    chart.set_y_range(0.0, 9.0);
    let text = svg(&mut r, &chart, &series, marks(1.0)).expect("SVG export");
    // The opaque bins are the subpaths of the fill's paths.
    let bins: usize = text
        .lines()
        .filter(|l| l.contains("fill=\"#14783d\""))
        .map(|l| l.matches('M').count())
        .sum();
    assert_eq!(bins, n, "one path per bin");
}

/// Category and range bars in Matte, Ceramic and Enamel are written as
/// their mean lit colour: the same picture as the PNG at 1x and 2x, SVG and
/// PDF, picked bars too. The texture the file leaves out moves no edge; the
/// colour difference inside the bodies is pinned (mean and 99.9th
/// percentile).
#[test]
fn lit_bars_are_written_in_their_mean_colour() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "pos", vec![0.0, 1.0, 2.0]);
    upload(&mut r, "one", vec![10.0, 20.0, 5.0]);
    upload(&mut r, "two", vec![20.0, -10.0, 15.0]);
    upload(&mut r, "start", vec![20.0, 70.0, 30.0]);
    upload(&mut r, "end", vec![60.0, 40.0, 80.0]);
    for material in [Material::Matte, Material::Ceramic, Material::Enamel] {
        for direction in [
            CategoryBarDirection::Vertical,
            CategoryBarDirection::Horizontal,
        ] {
            let style = flat_style().with_material(material);
            let series = vec![
                category_bars(
                    "one",
                    direction,
                    Color::from_rgb8(220, 60, 50),
                    style.clone().with_corner_radius(6.0).with_outline(true),
                ),
                category_bars(
                    "two",
                    direction,
                    Color::new(0.15, 0.35, 0.9, 0.6),
                    style.clone(),
                ),
            ];
            let mut chart = category_chart(CategoryBarMode::Grouped, direction, (-15.0, 40.0));
            let name = format!("lit_category_{material:?}_{direction:?}");
            assert_written_as_drawn(&mut r, &chart, &series, &name);
            assert_mean_colour(&mut r, &chart, &series, &name);
            chart.config_mut().picked_data = Some(picked("one", &[1]));
            assert_written_as_drawn(&mut r, &chart, &series, &format!("{name}_picked"));

            let ranges = vec![SeriesConfig::new(
                "ranges",
                "pos",
                "end",
                DataRenderType::RangeBars(
                    RangeBarSeries::new(Color::from_rgb8(200, 40, 40), "start")
                        .with_style(style.with_corner_radius(5.0))
                        .with_color_by(RangeColor::Direction {
                            up: Color::from_rgb8(30, 160, 70),
                            down: Color::from_rgb8(40, 80, 210),
                            total: None,
                        })
                        .with_labels(CategoryBarSeriesLabels::default()),
                ),
            )];
            let mut chart = category_chart(CategoryBarMode::Grouped, direction, (0.0, 100.0));
            let name = format!("lit_range_{material:?}_{direction:?}");
            assert_written_as_drawn(&mut r, &chart, &ranges, &name);
            assert_mean_colour(&mut r, &chart, &ranges, &name);
            chart.config_mut().picked_data = Some(picked("ranges", &[0, 2]));
            assert_written_as_drawn(&mut r, &chart, &ranges, &format!("{name}_picked"));
        }
    }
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
fn a_bar_material_whose_texture_shows_and_value_labels_are_refused() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "pos", vec![0.0, 1.0, 2.0]);
    upload(&mut r, "one", vec![10.0, 20.0, 5.0]);
    let direction = CategoryBarDirection::Vertical;
    let chart = category_chart(CategoryBarMode::Grouped, direction, (0.0, 30.0));
    for material in [
        Material::Paper,
        Material::Wood,
        Material::BrushedMetal,
        Material::SatinMetal,
        Material::Hatch,
    ] {
        let series = vec![category_bars(
            "one",
            direction,
            Color::from_rgb8(220, 60, 50),
            flat_style().with_material(material),
        )];
        let refused = svg(&mut r, &chart, &series, marks(1.0));
        assert!(
            matches!(&refused, Err(FiggyError::VectorDataUnsupported { series_id, .. }) if series_id == "one"),
            "a {material:?} bar is not written as marks: {refused:?}"
        );
        let ranges = vec![SeriesConfig::new(
            "one",
            "pos",
            "one",
            DataRenderType::RangeBars(
                RangeBarSeries::new(Color::from_rgb8(200, 40, 40), "pos")
                    .with_style(flat_style().with_material(material))
                    .with_labels(CategoryBarSeriesLabels::default()),
            ),
        )];
        let refused = svg(&mut r, &chart, &ranges, marks(1.0));
        assert!(
            matches!(&refused, Err(FiggyError::VectorDataUnsupported { series_id, .. }) if series_id == "one"),
            "a {material:?} range bar is not written as marks: {refused:?}"
        );
    }
    let series = vec![category_bars(
        "one",
        direction,
        Color::from_rgb8(220, 60, 50),
        flat_style().with_material(Material::Wood),
    )];
    // The image export of the same document still works.
    svg(&mut r, &chart, &series, ExportOptions::document(1.0)).expect("image SVG export");
    // Value labels are glyphs the draw paints into the data image: refused,
    // never dropped.
    let labelled = vec![SeriesConfig::new(
        "one",
        "pos",
        "one",
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(Color::from_rgb8(220, 60, 50))
                .with_style(flat_style())
                .with_labels(
                    CategoryBarSeriesLabels::new()
                        .with_placement(CategoryBarLabels::Outside)
                        .with_text(["10", "20", "5"].map(String::from).to_vec()),
                )
                .with_label_format(Default::default()),
        ),
    )];
    let refused = svg(&mut r, &chart, &labelled, marks(1.0));
    assert!(
        matches!(&refused, Err(FiggyError::VectorDataUnsupported { series_id, reason }) if series_id == "one" && reason.contains("label")),
        "labelled bars are not written as marks: {refused:?}"
    );
}

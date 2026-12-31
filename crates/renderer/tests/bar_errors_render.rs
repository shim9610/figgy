//! Error bars on bars (#902): a category bar or range bar series with
//! `errors` draws an error bar at the middle of each bar along its value
//! axis, from its value (a range bar's end), in the error bar style. The
//! bar's place across its slot comes from the bars' own layout, so the
//! error bar follows the group width, the gap or gap fraction, the series'
//! slot and the direction; a bar at its baseline keeps its error bar. A
//! bound that equals the value (an error of 0) has no cap, on bars and on
//! XY error bars alike. The pick names the bar from its error bar too, the
//! whole-chart fit reaches the error ends, and the SVG and PDF exports draw
//! what the PNG export draws.
#![cfg(not(target_arch = "wasm32"))]

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/pdf_raster.rs"]
mod pdf_raster;
#[path = "support/pdf_structure.rs"]
mod pdf_structure;
#[path = "support/svg_parts.rs"]
#[allow(dead_code)]
mod svg_parts;
#[path = "support/svg_raster.rs"]
#[allow(dead_code)]
mod svg_raster;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, DIRECTIONS, GREEN, RED, Region, SCALES, bbox, col, flat_style, is_blue, is_green, is_red,
    pixel, slot, value_px,
};
use test_gpu::shared_device;

use renderer::config::Category;
use renderer::data_config::{
    BarErrors, BarGroups, CategoryBarDirection, CategoryBarMode, CategoryBarSeriesLabels,
    DataErrorBarStyleConfig, ErrorBars, ErrorRef, RangeColor,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CategoryBarSeries, Chart, Color, ColumnSource, DataRenderType, ExportOptions, ExportSource,
    PickedData, RangeBarSeries, RasterImage, Renderer, RendererDevice, RuleKind, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
/// The values of `one` and `two` and the symmetric errors `e` over the
/// categories a, b, c.
const ONE: [f64; 3] = [30.0, 25.0, 20.0];
const E: [f64; 3] = [3.0, 5.0, 25.0];
/// One-sided errors: `lo` is 0 at a, `hi` is 0 at b.
const LO: [f64; 3] = [0.0, 2.0, 4.0];
const HI: [f64; 3] = [4.0, 0.0, 6.0];
/// The error bars' stem width and cap half length, in logical pixels.
const STEM: f32 = 2.0;
const CAP: f32 = 8.0;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        8 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_column("pos", &col(vec![0.0, 1.0, 2.0])).unwrap();
    r.add_columns(&[
        ("one", &col(ONE.to_vec()) as &dyn ColumnSource),
        ("two", &col(vec![20.0, 30.0, 40.0]) as &dyn ColumnSource),
        ("start", &col(vec![10.0, 20.0, 15.0]) as &dyn ColumnSource),
        ("zero", &col(vec![0.0, 0.0, 0.0]) as &dyn ColumnSource),
        ("e", &col(E.to_vec()) as &dyn ColumnSource),
        ("lo", &col(LO.to_vec()) as &dyn ColumnSource),
        ("hi", &col(HI.to_vec()) as &dyn ColumnSource),
    ])
    .unwrap();
    r
}

fn style() -> DataErrorBarStyleConfig {
    DataErrorBarStyleConfig::new()
        .with_error_bar_color(GREEN)
        .with_error_bar_width(STEM)
        .with_error_bar_cap_size(CAP)
        .with_cap_width(STEM)
}

fn symmetric() -> BarErrors {
    BarErrors::new(ErrorRef::Symmetric { column: "e".into() }, style())
}

fn one_sided() -> BarErrors {
    BarErrors::new(
        ErrorRef::Asymmetric {
            lower: "lo".into(),
            upper: "hi".into(),
        },
        style(),
    )
}

fn bars(
    id: &str,
    values: &str,
    color: Color,
    direction: CategoryBarDirection,
    errors: Option<BarErrors>,
) -> SeriesConfig {
    let (x, y) = match direction {
        CategoryBarDirection::Vertical => ("pos", values),
        CategoryBarDirection::Horizontal => (values, "pos"),
    };
    SeriesConfig::new(
        id,
        x,
        y,
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(color)
                .with_style(flat_style())
                .with_labels(Default::default())
                .with_label_format(Default::default())
                .with_errors(errors),
        ),
    )
}

fn ranges(id: &str, color: Color, errors: Option<BarErrors>) -> SeriesConfig {
    SeriesConfig::new(
        id,
        "pos",
        "two",
        DataRenderType::RangeBars(
            RangeBarSeries::new(color, "start")
                .with_style(flat_style())
                .with_color_by(RangeColor::Single)
                .with_labels(CategoryBarSeriesLabels::default())
                .with_errors(errors),
        ),
    )
}

/// Three categories on the direction's category axis, the value axis over
/// `value`; grid, legend, title and axis lines off.
fn chart(
    mode: CategoryBarMode,
    direction: CategoryBarDirection,
    value: (f64, f64),
    gap_fraction: Option<f32>,
) -> Chart {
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
    let categories = Some(
        ["a", "b", "c"]
            .map(|n| Category::new(n, n.to_uppercase()))
            .to_vec()
            .into(),
    );
    let (category_axis, value_axis) = match direction {
        CategoryBarDirection::Vertical => (&mut config.bottom_x, &mut config.left_y),
        CategoryBarDirection::Horizontal => (&mut config.left_y, &mut config.bottom_x),
    };
    category_axis.categories = categories;
    value_axis.min = value.0;
    value_axis.max = value.1;
    value_axis.major_spacing = (value.1 - value.0) / 5.0;
    let mut groups = BarGroups::new()
        .with_mode(mode)
        .with_direction(direction)
        .with_group_width(0.8)
        .with_bar_gap(6.0);
    groups.bar_gap_fraction = gap_fraction;
    config.set_bar_groups(Some(groups));
    Chart::new(config)
}

fn png(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        ExportSource::chart(chart, series),
        ExportOptions::document(scale).with_clear(Color::WHITE),
    )
    .block_on()
    .expect("PNG export")
}

fn svg(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let text = r
        .export_svg(
            ExportSource::chart(chart, series),
            ExportOptions::document(scale).with_clear(Color::WHITE),
        )
        .block_on()
        .expect("SVG export");
    svg_raster::rasterize(&text)
}

fn pdf(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let bytes = r
        .export_pdf(
            ExportSource::chart(chart, series),
            ExportOptions::document(scale).with_clear(Color::WHITE),
        )
        .block_on()
        .expect("PDF export");
    let size = chart.config().scaled(scale).document_area();
    pdf_raster::rasterize(&pdf_structure::read(&bytes), (size.width, size.height))
}

/// The middle of `b` across the category axis, in export pixels.
fn middle(b: Region, direction: CategoryBarDirection) -> f32 {
    match direction {
        CategoryBarDirection::Vertical => (b.0 + b.2 + 1) as f32 * 0.5,
        CategoryBarDirection::Horizontal => (b.1 + b.3 + 1) as f32 * 0.5,
    }
}

/// The span of `b` along the value axis, low pixel first.
fn along(b: Region, direction: CategoryBarDirection) -> (f32, f32) {
    match direction {
        CategoryBarDirection::Vertical => (b.1 as f32, b.3 as f32 + 1.0),
        CategoryBarDirection::Horizontal => (b.0 as f32, b.2 as f32 + 1.0),
    }
}

/// The value-axis pixels of `low..high`, low pixel first.
fn value_span(
    chart: &Chart,
    direction: CategoryBarDirection,
    low: f64,
    high: f64,
    scale: f32,
) -> (f32, f32) {
    let (a, b) = (
        value_px(chart, direction, low, scale),
        value_px(chart, direction, high, scale),
    );
    (a.min(b), a.max(b))
}

/// Asserts that the green error bar of category `k` stands at the middle of
/// the bar `pred` finds there and spans `low..high` (with the cap strokes'
/// half width either side).
#[allow(clippy::too_many_arguments)]
fn assert_error_at_bar(
    img: &RasterImage,
    chart: &Chart,
    direction: CategoryBarDirection,
    k: usize,
    scale: f32,
    bar: fn(&[u8]) -> bool,
    (low, high): (f64, f64),
    case: &str,
) {
    let region = slot(chart, direction, k, scale);
    let body = bbox(img, region, bar).unwrap_or_else(|| panic!("{case} {k}: no bar"));
    let error = bbox(img, region, is_green).unwrap_or_else(|| panic!("{case} {k}: no error bar"));
    let (bar_middle, error_middle) = (middle(body, direction), middle(error, direction));
    assert!(
        (bar_middle - error_middle).abs() <= 1.0,
        "{case} {k}: error bar at {error_middle}, bar middle {bar_middle} ({body:?} {error:?})"
    );
    let (want_low, want_high) = value_span(chart, direction, low, high, scale);
    let (got_low, got_high) = along(error, direction);
    let slack = STEM * 0.5 * scale + 1.5;
    assert!(
        (got_low - want_low).abs() <= slack && (got_high - want_high).abs() <= slack,
        "{case} {k}: error spans {got_low}..{got_high}, expected {want_low}..{want_high}"
    );
    // The caps are the cap length across.
    let width = match direction {
        CategoryBarDirection::Vertical => (error.2 - error.0 + 1) as f32,
        CategoryBarDirection::Horizontal => (error.3 - error.1 + 1) as f32,
    };
    assert!(
        (width - 2.0 * CAP * scale).abs() <= 2.0,
        "{case} {k}: caps {width} px across"
    );
}

/// The issue's first point: error bars stand at the middle of each bar,
/// wherever the group places it (grouped side by side with a pixel gap or a
/// gap fraction, superimposed in one column), in both directions, at 1x
/// and 2x, from the bar's value by its error.
#[test]
fn error_bars_stand_at_the_middle_of_each_bar() {
    let mut r = renderer();
    for direction in DIRECTIONS {
        for (mode, gap_fraction) in [
            (CategoryBarMode::Grouped, None),
            (CategoryBarMode::Grouped, Some(0.3)),
            (CategoryBarMode::Superimposed, None),
        ] {
            let chart = chart(mode, direction, (-10.0, 60.0), gap_fraction);
            // The errored series is the second of the group: its slot is
            // not the category's middle.
            let series = [
                bars("two", "two", BLUE, direction, None),
                bars("one", "one", RED, direction, Some(symmetric())),
            ];
            for scale in SCALES {
                let img = png(&mut r, &chart, &series, scale);
                let case = format!("{direction:?} {mode:?} {gap_fraction:?} {scale}x");
                for k in 0..3 {
                    assert_error_at_bar(
                        &img,
                        &chart,
                        direction,
                        k,
                        scale,
                        is_red,
                        (ONE[k] - E[k], ONE[k] + E[k]),
                        &case,
                    );
                }
            }
        }
    }
}

/// A bar whose value is its baseline draws no body, and still draws its
/// error bar where the body would stand.
#[test]
fn a_bar_at_its_baseline_keeps_its_error_bar() {
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let chart = chart(CategoryBarMode::Grouped, direction, (-30.0, 40.0), None);
    let series = [
        bars("one", "one", RED, direction, None),
        bars("zero", "zero", BLUE, direction, Some(symmetric())),
    ];
    for scale in SCALES {
        let img = png(&mut r, &chart, &series, scale);
        for k in 0..3 {
            let region = slot(&chart, direction, k, scale);
            assert_eq!(bbox(&img, region, is_blue), None, "{scale}x {k}: a body");
            let red = bbox(&img, region, is_red).unwrap();
            let error = bbox(&img, region, is_green).expect("error bar");
            // The second slot of the pair: right of the first bar.
            assert!(error.0 > red.2, "{scale}x {k}: {red:?} {error:?}");
            let (low, high) = along(error, direction);
            let (want_low, want_high) = value_span(&chart, direction, -E[k], E[k], scale);
            let slack = STEM * 0.5 * scale + 1.5;
            assert!(
                (low - want_low).abs() <= slack && (high - want_high).abs() <= slack,
                "{scale}x {k}: {low}..{high} want {want_low}..{want_high}"
            );
        }
    }
}

/// Range bars take their error bars at their end value, in the middle of
/// the bar.
#[test]
fn range_bars_take_error_bars_at_their_end() {
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let chart = chart(CategoryBarMode::Grouped, direction, (0.0, 70.0), None);
    let series = [ranges("ranges", RED, Some(symmetric()))];
    let end = [20.0, 30.0, 40.0];
    for scale in SCALES {
        let img = png(&mut r, &chart, &series, scale);
        for k in 0..3 {
            assert_error_at_bar(
                &img,
                &chart,
                direction,
                k,
                scale,
                is_red,
                (end[k] - E[k], end[k] + E[k]),
                &format!("range {scale}x"),
            );
        }
    }
}

/// Whether row `y` (export pixels) holds green ink further than `reach`
/// pixels from `centre` along x, inside `region`.
fn green_beyond(img: &RasterImage, region: Region, y: u32, centre: f32, reach: f32) -> bool {
    (region.0..region.2).any(|x| {
        let off = (x as f32 + 0.5 - centre).abs();
        off > reach && is_green(pixel(img, x, y))
    })
}

/// The issue's second point: a bound that equals the value has no cap. At
/// `a` the lower error is 0 and only the upper cap is drawn; at `b` the
/// upper error is 0 and only the lower cap is drawn.
#[test]
fn a_bound_at_the_value_has_no_cap_on_bars() {
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let chart = chart(CategoryBarMode::Grouped, direction, (0.0, 40.0), None);
    let series = [bars("one", "one", RED, direction, Some(one_sided()))];
    for scale in SCALES {
        let img = png(&mut r, &chart, &series, scale);
        for k in 0..3 {
            let region = slot(&chart, direction, k, scale);
            let body = bbox(&img, region, is_red).unwrap();
            let centre = middle(body, direction);
            let reach = STEM * scale + 1.0;
            let row = |v: f64| value_px(&chart, direction, v, scale).floor() as u32;
            let low_cap = green_beyond(&img, region, row(ONE[k] - LO[k]), centre, reach);
            let high_cap = green_beyond(&img, region, row(ONE[k] + HI[k]), centre, reach);
            assert_eq!(
                (low_cap, high_cap),
                (LO[k] != 0.0, HI[k] != 0.0),
                "{scale}x {k}: caps (low, high)"
            );
        }
    }
}

/// The same rule on XY error bars: a one-sided error draws no cap through
/// its marker.
#[test]
fn a_bound_at_the_value_has_no_cap_on_xy_error_bars() {
    let mut r = renderer();
    let mut chart = chart(
        CategoryBarMode::Grouped,
        CategoryBarDirection::Vertical,
        (0.0, 40.0),
        None,
    );
    chart.config_mut().bottom_x.categories = None;
    chart.set_x_range(-0.5, 2.5);
    let mut points = harness::markers("points", "pos", "one", RED);
    let DataRenderType::Xy(xy) = &mut points.render_type else {
        unreachable!()
    };
    // A marker smaller than the stem's surroundings the test reads.
    if let Some(scatter) = &mut xy.scatter {
        scatter.point_size = 1.0;
    }
    xy.errors = Some(ErrorBars::new(
        None,
        Some(ErrorRef::Asymmetric {
            lower: "lo".into(),
            upper: "hi".into(),
        }),
        style(),
    ));
    let series = [points];
    for scale in SCALES {
        let img = png(&mut r, &chart, &series, scale);
        let config = chart.config();
        let da = config.data_area().unwrap();
        for k in 0..3 {
            let t = (k as f64 + 0.5) / 3.0;
            let centre = (da.x as f32 + t as f32 * da.width as f32) * scale;
            let region = (
                (centre - 3.0 * CAP * scale) as u32,
                0,
                (centre + 3.0 * CAP * scale) as u32,
                img.height,
            );
            let reach = STEM * scale + 1.0;
            let row =
                |v: f64| value_px(&chart, CategoryBarDirection::Vertical, v, scale).floor() as u32;
            let low_cap = green_beyond(&img, region, row(ONE[k] - LO[k]), centre, reach);
            let high_cap = green_beyond(&img, region, row(ONE[k] + HI[k]), centre, reach);
            assert_eq!(
                (low_cap, high_cap),
                (LO[k] != 0.0, HI[k] != 0.0),
                "{scale}x {k}: caps (low, high)"
            );
        }
    }
}

/// The pick names a bar from its error bar too: a cursor on the upper cap,
/// above the bar, picks the bar's row; a cursor clear of both picks
/// nothing.
#[test]
fn an_error_bar_picks_its_bar() {
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let chart = chart(CategoryBarMode::Grouped, direction, (0.0, 60.0), None);
    let series = [bars("one", "one", RED, direction, Some(symmetric()))];
    let img = png(&mut r, &chart, &series, 1.0);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.to_vec())
        .unwrap();
    let mut pick = |x: f32, y: f32| {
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
        match test_gpu::block_on(
            r.chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve(),
        )
        .unwrap()
        {
            Some(PickedData::HistogramBin {
                series_id,
                bin_index,
                ..
            }) => Some((series_id, bin_index)),
            _ => None,
        }
    };
    for k in 0..3 {
        let region = slot(&chart, direction, k, 1.0);
        let body = bbox(&img, region, is_red).unwrap();
        let centre = middle(body, direction);
        let top = value_px(&chart, direction, ONE[k] + E[k], 1.0);
        // The upper cap's end, above the bar.
        assert_eq!(
            pick(centre + CAP - 1.0, top),
            Some(("one".to_owned(), k)),
            "{k}: the cap"
        );
        // Well above the cap: nothing.
        assert_eq!(pick(centre, top - 40.0), None, "{k}: above");
    }
}

/// The whole-chart fit reaches the error ends: `c` reaches 45 above and
/// -5 below, past the bars' 0..40.
#[test]
fn the_whole_chart_fit_reaches_the_error_ends() {
    let mut r = renderer();
    for direction in DIRECTIONS {
        let chart = chart(CategoryBarMode::Grouped, direction, (0.0, 1.0), None);
        let series = vec![
            bars("one", "one", RED, direction, Some(symmetric())),
            bars("two", "two", BLUE, direction, None),
        ];
        let id = r
            .register_chart_as_given(chart.config().clone(), series)
            .unwrap();
        r.ensure_errorbar_extent_engine_blocking().unwrap();
        let resolved = r
            .chart(id)
            .unwrap()
            .begin_auto_fit_all(0.0)
            .unwrap()
            .resolve_blocking()
            .unwrap();
        r.commit_auto_fit_all(resolved).unwrap();
        let config = r.chart(id).unwrap().config().clone();
        let axis = match direction {
            CategoryBarDirection::Vertical => &config.left_y,
            CategoryBarDirection::Horizontal => &config.bottom_x,
        };
        assert_eq!((axis.min, axis.max), (-5.0, 45.0), "{direction:?}");
        r.chart_mut(id).unwrap().remove().unwrap();
    }
    // A range bar series too: its ends 10..40, its errors to 45 and 7.
    let chart = chart(
        CategoryBarMode::Grouped,
        CategoryBarDirection::Vertical,
        (0.0, 1.0),
        None,
    );
    let id = r
        .register_chart_as_given(
            chart.config().clone(),
            vec![ranges("ranges", RED, Some(symmetric()))],
        )
        .unwrap();
    let resolved = r
        .chart(id)
        .unwrap()
        .begin_auto_fit_all(0.0)
        .unwrap()
        .resolve_blocking()
        .unwrap();
    r.commit_auto_fit_all(resolved).unwrap();
    let config = r.chart(id).unwrap().config().clone();
    assert_eq!((config.left_y.min, config.left_y.max), (10.0, 65.0));
}

/// The SVG and PDF exports draw the error bars where the PNG export does,
/// at 1x and 2x.
#[test]
fn vector_exports_draw_the_error_bars_of_the_png() {
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let chart = chart(CategoryBarMode::Grouped, direction, (0.0, 60.0), None);
    let series = [
        bars("two", "two", BLUE, direction, None),
        bars("one", "one", RED, direction, Some(one_sided())),
    ];
    for scale in SCALES {
        let want = png(&mut r, &chart, &series, scale);
        for (name, img) in [
            ("svg", svg(&mut r, &chart, &series, scale)),
            ("pdf", pdf(&mut r, &chart, &series, scale)),
        ] {
            for k in 0..3 {
                let region = slot(&chart, direction, k, scale);
                let a = bbox(&want, region, is_green).expect("png error bar");
                let b = bbox(&img, region, is_green)
                    .unwrap_or_else(|| panic!("{name} {scale}x {k}: no error bar"));
                let near = [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)]
                    .iter()
                    .all(|(p, q)| p.abs_diff(*q) <= 1);
                assert!(near, "{name} {scale}x {k}: {b:?}, png {a:?}");
                // The one-sided caps hold there too.
                let centre = middle(a, direction);
                let reach = STEM * scale + 1.0;
                let row = |v: f64| value_px(&chart, direction, v, scale).floor() as u32;
                assert_eq!(
                    (
                        green_beyond(&img, region, row(ONE[k] - LO[k]), centre, reach),
                        green_beyond(&img, region, row(ONE[k] + HI[k]), centre, reach),
                    ),
                    (LO[k] != 0.0, HI[k] != 0.0),
                    "{name} {scale}x {k}: caps"
                );
            }
        }
    }
}

/// A stacked group with error bars is refused by name when it is
/// registered, and so is a missing error column.
#[test]
fn stacks_and_unknown_error_columns_are_refused() {
    let mut r = renderer();
    let direction = CategoryBarDirection::Vertical;
    let stacked = chart(CategoryBarMode::Stacked, direction, (0.0, 60.0), None);
    let error = r
        .register_chart(
            stacked.config().clone(),
            vec![bars("one", "one", RED, direction, Some(symmetric()))],
        )
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains(&RuleKind::BarErrorsStacked.to_string()),
        "{error:?}"
    );
    let grouped = chart(CategoryBarMode::Grouped, direction, (0.0, 60.0), None);
    let missing = BarErrors::new(
        ErrorRef::Symmetric {
            column: "missing".into(),
        },
        style(),
    );
    assert!(
        r.register_chart(
            grouped.config().clone(),
            vec![bars("one", "one", RED, direction, Some(missing))],
        )
        .is_err()
    );
}

/// Points at `pos` × `one` with symmetric `e` errors along x and the
/// one-sided `lo`/`hi` errors along y: their ends reach x -23..27 and
/// y 16..34, past the points' 0..2 and 20..30.
fn xy_with_errors() -> SeriesConfig {
    let mut points = harness::markers("points", "pos", "one", RED);
    let DataRenderType::Xy(xy) = &mut points.render_type else {
        unreachable!()
    };
    xy.errors = Some(ErrorBars::new(
        Some(ErrorRef::Symmetric { column: "e".into() }),
        Some(ErrorRef::Asymmetric {
            lower: "lo".into(),
            upper: "hi".into(),
        }),
        style(),
    ));
    points
}

/// A chart for `xy_with_errors`: numeric axes, no categories.
fn xy_chart() -> Chart {
    let mut chart = chart(
        CategoryBarMode::Grouped,
        CategoryBarDirection::Vertical,
        (0.0, 1.0),
        None,
    );
    chart.config_mut().bottom_x.categories = None;
    chart.set_x_range(0.0, 1.0);
    chart
}

/// Every fit, not only the whole-chart one, reaches the error ends (#1039):
/// `fit_config` and `fit_ranges` measure them on native as
/// `begin_auto_fit_all` does, on category bars in both directions, on range
/// bars and on XY error bars along x and y.
#[test]
fn every_fit_reaches_the_error_ends() {
    let mut r = renderer();
    let mut cases = Vec::new();
    for direction in DIRECTIONS {
        cases.push((
            chart(CategoryBarMode::Grouped, direction, (0.0, 1.0), None),
            vec![
                bars("one", "one", RED, direction, Some(symmetric())),
                bars("two", "two", BLUE, direction, None),
            ],
            match direction {
                CategoryBarDirection::Vertical => (None, Some((-5.0, 45.0))),
                CategoryBarDirection::Horizontal => (Some((-5.0, 45.0)), None),
            },
        ));
    }
    cases.push((
        chart(
            CategoryBarMode::Grouped,
            CategoryBarDirection::Vertical,
            (0.0, 1.0),
            None,
        ),
        vec![ranges("ranges", RED, Some(symmetric()))],
        (None, Some((10.0, 65.0))),
    ));
    cases.push((
        xy_chart(),
        vec![xy_with_errors()],
        (Some((-23.0, 27.0)), Some((16.0, 34.0))),
    ));
    for (chart, series, (want_x, want_y)) in cases {
        let case = series[0].series_id.clone();
        // The candidate fit, without padding, lands on the ends.
        let fitted = r.fit_config(chart.config(), &series, 0.0).unwrap();
        if let Some(want) = want_x {
            assert_eq!((fitted.bottom_x.min, fitted.bottom_x.max), want, "{case} x");
        }
        if let Some(want) = want_y {
            assert_eq!((fitted.left_y.min, fitted.left_y.max), want, "{case} y");
        }
        // `fit_ranges` pads past them.
        let mut owned = Chart::new(chart.config().clone());
        let mut fit_series = series.clone();
        r.fit_ranges(&mut owned, &mut fit_series).unwrap();
        let config = owned.config();
        if let Some((lo, hi)) = want_x {
            assert!(
                config.bottom_x.min < lo && config.bottom_x.max > hi,
                "{case} fit_ranges x {:?}",
                (config.bottom_x.min, config.bottom_x.max)
            );
        }
        if let Some((lo, hi)) = want_y {
            assert!(
                config.left_y.min < lo && config.left_y.max > hi,
                "{case} fit_ranges y {:?}",
                (config.left_y.min, config.left_y.max)
            );
        }
        // So does a registered chart's first fit.
        let mut config = chart.config().clone();
        config.layout_state = renderer::LayoutState::Fitted;
        let id = r.register_chart(config, series).unwrap();
        let config = r.chart(id).unwrap().config().clone();
        if let Some((lo, hi)) = want_x {
            assert!(
                config.bottom_x.min < lo && config.bottom_x.max > hi,
                "{case} register x"
            );
        }
        if let Some((lo, hi)) = want_y {
            assert!(
                config.left_y.min < lo && config.left_y.max > hi,
                "{case} register y"
            );
        }
        r.chart_mut(id).unwrap().remove().unwrap();
    }
}

/// A fit without a device (`Chart::auto_fit_layer_union`, and a browser's
/// synchronous fits, which cannot wait for a readback) reaches the
/// statistics bound of the error ends (#1039): the values' span widened by
/// the largest error on each side.
#[test]
fn a_fit_without_a_device_reaches_the_error_bound() {
    let r = renderer();
    let direction = CategoryBarDirection::Vertical;
    // Bars: `one` 20..30 (from the baseline 0) widened by `e` up to 25.
    let mut owned = chart(CategoryBarMode::Grouped, direction, (0.0, 1.0), None);
    let series = [bars("one", "one", RED, direction, Some(symmetric()))];
    owned
        .auto_fit_layer_union(r.pool(), renderer::LayerRef::Base, &series, 0.0)
        .unwrap();
    let y = &owned.config().left_y;
    assert_eq!((y.min, y.max), (-5.0, 55.0));
    // Range bars: ends `two` 20..40 widened by 25, starts from 10.
    let mut owned = chart(CategoryBarMode::Grouped, direction, (0.0, 1.0), None);
    let series = [ranges("ranges", RED, Some(symmetric()))];
    owned
        .auto_fit_layer_union(r.pool(), renderer::LayerRef::Base, &series, 0.0)
        .unwrap();
    let y = &owned.config().left_y;
    assert_eq!((y.min, y.max), (-5.0, 65.0));
    // XY: x 0..2 widened by 25, y 20..30 by `lo` up to 4 and `hi` up to 6.
    let mut owned = xy_chart();
    let series = [xy_with_errors()];
    owned
        .auto_fit_layer_union(r.pool(), renderer::LayerRef::Base, &series, 0.0)
        .unwrap();
    let config = owned.config();
    assert_eq!((config.bottom_x.min, config.bottom_x.max), (-25.0, 27.0));
    assert_eq!((config.left_y.min, config.left_y.max), (16.0, 36.0));
}

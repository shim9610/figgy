//! Box plot, range bar and histogram strokes thinner than one device pixel
//! (#765): drawn at 1 sample into a single-sample target, every whisker, cap, median,
//! candle wick, connector and bar border keeps ink in proportion to its
//! width wherever it falls between pixel centres, as the error bars do
//! (`thin_stroke_coverage.rs`). A quad thinner than a pixel is drawn one
//! pixel wide with its colour weighed by its width, so it always covers one
//! pixel centre across.
//!
//! Each case draws 40 bars whose positions walk across the pixel grid,
//! through the on-screen path at display scales whose stroke widths run
//! from just over one pixel down to under half a pixel, and sums the ink
//! each stroke leaves across its profile. A stroke that vanishes sums to
//! zero.

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{BLUE, GREEN, RED, col, flat_style};

use renderer::config::Category;
use renderer::data_config::{
    BarGroups, BarOrientation, BoxPlotSeriesLabels, BoxPlotStyle, CategoryBarDirection,
    CategoryBarMode, CategoryBarSeriesLabels, DataBarStyleConfig, RangeColor, RangeConnector,
    RangeWhiskers,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    BOX_PLOT_RECORD, BoxSeries, Chart, Color, ColumnSource, DataRenderType, GpuPickRequest,
    HistogramSeries, Material, RangeBarSeries, RasterImage, RecordSource, Renderer, SeriesConfig,
};

/// Not a multiple of 40, so the category slots walk across the pixel grid.
const WIDTH: u32 = 1013;
const HEIGHT: u32 = 500;
const COUNT: usize = 40;
/// The stroke width at 1x; the display scales below take it from 1.08 px
/// down to 0.48 px.
const STROKE: f32 = 1.2;
const SCALES: [f32; 6] = [0.9, 0.8, 0.7, 0.6, 0.5, 0.4];

/// A chart with no grid, legend, title, ticks, labels or axis lines, the
/// value axis over 0..100 and, with `categories`, 40 categories on the
/// bottom axis.
fn bare_chart(categories: bool) -> Chart {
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
    config.chart_title.top_margin = 0.0;
    config.chart_title.visible = false;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.major_tick_length = 0.0;
        axis.minor_tick_length = 0.0;
        axis.line_visible = false;
        axis.label_style.visible = false;
        axis.title_option.visible = false;
    }
    if categories {
        config.bottom_x.categories = Some(
            (0..COUNT)
                .map(|i| Category::new(format!("c{i}"), format!("C{i}")))
                .collect::<Vec<_>>()
                .into(),
        );
        config.set_bar_groups(Some(
            BarGroups::new()
                .with_mode(CategoryBarMode::Grouped)
                .with_direction(CategoryBarDirection::Vertical)
                .with_group_width(0.6)
                .with_bar_gap(0.0),
        ));
    }
    let mut chart = Chart::new(config);
    chart.set_y_range(0.0, 100.0);
    chart
}

/// A renderer that draws into a 1-sample host pass at 1 sample, where the
/// one-pixel floor applies. Since #986 a 1-sample host draws at the
/// device's preferred count and blits, and its image is held to a 4x
/// host's (`resident_display_tests`); 1-sample pipelines remain for
/// devices that cannot multisample and for a streaming runtime.
fn one_sample_renderer() -> Renderer {
    let mut r = harness::renderer_bgra();
    r.draw_at_host_sample_count().expect("1-sample pipelines");
    r
}

/// The on-screen image of `series` on `chart` at display scale `scale`,
/// drawn into a single-sample target (`harness::screen_rgba`).
fn screen(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let id = r
        .register_chart(chart.config().clone(), series.to_vec())
        .expect("register chart");
    let request = GpuPickRequest::new(
        [0.0, 0.0],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale).round() as u32,
            height: (HEIGHT as f32 * scale).round() as u32,
        },
        scale,
        0.0,
    );
    let image = harness::screen_rgba(r, id, &request);
    r.chart_mut(id).unwrap().remove().unwrap();
    image
}

/// The value `v` (0..100 on the value axis) as a screen row at `scale`.
fn value_row(chart: &Chart, v: f64, scale: f32) -> f64 {
    let cfg = chart.config().scaled(scale);
    let da = cfg.data_area().expect("data area");
    (da.y + da.height) as f64 - v / 100.0 * da.height as f64
}

/// The composited colour of a pixel, straight RGB 0..1 over its alpha.
fn rgb(img: &RasterImage, x: i64, y: i64) -> [f64; 3] {
    if x < 0 || y < 0 || x >= i64::from(img.width) || y >= i64::from(img.height) {
        return [0.0; 3];
    }
    let i = ((y as u32 * img.width + x as u32) * 4) as usize;
    let a = f64::from(img.rgba[i + 3]) / 255.0;
    [0, 1, 2].map(|c| f64::from(img.rgba[i + c]) / 255.0 * a)
}

fn premul(c: Color) -> [f64; 3] {
    [c.r, c.g, c.b].map(|v| f64::from(v) * f64::from(c.a))
}

/// The share of `ink` over `base` at a pixel, 0 to 1: the pixel's colour
/// projected on the line from `base` to `ink`.
fn share(img: &RasterImage, x: i64, y: i64, base: [f64; 3], ink: Color) -> f64 {
    let p = rgb(img, x, y);
    let t = premul(ink);
    let d = [0, 1, 2].map(|c| t[c] - base[c]);
    let num: f64 = (0..3).map(|c| (p[c] - base[c]) * d[c]).sum();
    let den: f64 = d.iter().map(|v| v * v).sum();
    (num / den).clamp(0.0, 1.0)
}

/// The ink of `ink` over `base` along a column at `x` within two pixels of
/// row `centre`.
fn column_profile(img: &RasterImage, x: f64, centre: f64, base: [f64; 3], ink: Color) -> f64 {
    let c = centre.floor() as i64;
    (c - 2..=c + 2)
        .map(|y| share(img, x.floor() as i64, y, base, ink))
        .sum()
}

/// The ink of `ink` over `base` along row `y` from `x0` to `x1`.
fn row_profile(img: &RasterImage, y: f64, (x0, x1): (i64, i64), base: [f64; 3], ink: Color) -> f64 {
    (x0..=x1)
        .map(|x| share(img, x, y.floor() as i64, base, ink))
        .sum()
}

/// The runs of row `y` where `color` (opaque, the bar bodies) covers at
/// least half the pixel: one `(first, last)` column per body.
fn runs(img: &RasterImage, y: f64, base: [f64; 3], color: Color) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let mut start = None;
    for x in 0..=i64::from(img.width) {
        let on = x < i64::from(img.width) && share(img, x, y.floor() as i64, base, color) >= 0.5;
        match (on, start) {
            (true, None) => start = Some(x),
            (false, Some(s)) => {
                out.push((s, x - 1));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Every stroke of `profiles` (one ink sum per stroke) keeps its ink. A
/// stroke thinner than a pixel carries the ink of its width, within 15 %,
/// wherever it falls between pixel centres. A wider one draws its bare
/// quad: between its width rounded down and rounded up whole pixels, never
/// none.
fn assert_strokes(what: &str, width_px: f64, profiles: &[f64]) {
    assert_eq!(
        profiles.len(),
        COUNT,
        "{what}: {} strokes found",
        profiles.len()
    );
    let (least, most) = if width_px < 1.0 {
        (0.85 * width_px, 1.15 * width_px)
    } else {
        (width_px.floor() - 0.01, width_px.ceil() + 0.01)
    };
    let thin: Vec<(usize, f64)> = profiles
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, sum)| sum < least)
        .collect();
    assert!(
        thin.is_empty(),
        "{what} at {width_px:.2} px: {} of {} strokes lost their ink (sums {:?})",
        thin.len(),
        profiles.len(),
        thin
    );
    let heavy = profiles.iter().copied().fold(0.0_f64, f64::max);
    assert!(
        heavy <= most,
        "{what} at {width_px:.2} px: a stroke carries {heavy:.2} px of ink"
    );
}

fn background(img: &RasterImage) -> [f64; 3] {
    rgb(img, 0, 0)
}

/// 40 boxes (whiskers from 10 to 90, the box from 30 to 70, the median at
/// 50): every whisker, cap and median keeps its ink at every width.
#[test]
fn thin_box_plot_whiskers_caps_and_medians_keep_their_ink() {
    let mut r = one_sample_renderer();
    let field = |v: f64| col(vec![v; COUNT]);
    let nan = col(vec![f64::NAN; COUNT]);
    let columns = [
        field(50.0),
        field(30.0),
        field(70.0),
        field(10.0),
        field(90.0),
    ];
    let names = ["median", "q1", "q3", "whisker_low", "whisker_high"];
    let mut fields: Vec<(&str, &dyn ColumnSource)> = names
        .iter()
        .zip(&columns)
        .map(|(name, column)| (*name, column as &dyn ColumnSource))
        .collect();
    for name in ["mean", "ci_low", "ci_high"] {
        fields.push((name, &nan as &dyn ColumnSource));
    }
    r.upsert_record(
        "rec",
        &RecordSource {
            schema: BOX_PLOT_RECORD,
            fields: &fields,
        },
    )
    .unwrap();
    r.add_column("pos", &col((0..COUNT).map(|i| i as f64).collect()))
        .unwrap();
    let style = BoxPlotStyle::new()
        .with_material(Material::Flat)
        .with_corner_radius(0.0)
        .with_outline(false)
        .with_median_width(STROKE)
        .with_median_color(GREEN)
        .with_whisker_width(STROKE)
        .with_whisker_color(RED)
        .with_caps(true)
        .with_cap_ratio(0.6)
        .with_notched(false)
        .with_show_mean(false)
        .with_show_outliers(false);
    let series = [SeriesConfig::new(
        "boxes",
        "pos",
        "rec",
        DataRenderType::BoxPlot(
            BoxSeries::new(BLUE)
                .with_style(style)
                .with_labels(BoxPlotSeriesLabels::default()),
        ),
    )];
    let chart = bare_chart(true);
    for scale in SCALES {
        let width_px = f64::from(STROKE * scale);
        let img = screen(&mut r, &chart, &series, scale);
        if let Ok(dir) = std::env::var("FIGGY_INTERACTION_ARTIFACTS") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                format!("{dir}/box_{scale}.png"),
                renderer::encode_png(&img).unwrap(),
            )
            .unwrap();
        }
        let bg = background(&img);
        let bodies = runs(&img, value_row(&chart, 40.0, scale), bg, BLUE);
        let centre = |&(x0, x1): &(i64, i64)| (x0 + x1) as f64 * 0.5 + 0.5;
        let quarter = |&(x0, x1): &(i64, i64)| (x1 - x0) as f64 * 0.2;
        let whiskers: Vec<f64> = bodies
            .iter()
            .map(|&b| row_profile(&img, value_row(&chart, 80.0, scale), b, bg, RED))
            .collect();
        assert_strokes("box whiskers", width_px, &whiskers);
        for cap in [10.0, 90.0] {
            let caps: Vec<f64> = bodies
                .iter()
                .map(|b| {
                    column_profile(
                        &img,
                        centre(b) + quarter(b),
                        value_row(&chart, cap, scale),
                        bg,
                        RED,
                    )
                })
                .collect();
            assert_strokes(&format!("box caps at {cap}"), width_px, &caps);
        }
        let medians: Vec<f64> = bodies
            .iter()
            .map(|b| {
                column_profile(
                    &img,
                    centre(b) + quarter(b),
                    value_row(&chart, 50.0, scale),
                    premul(BLUE),
                    GREEN,
                )
            })
            .collect();
        assert_strokes("box medians", width_px, &medians);
    }
}

/// 40 candles (bodies from 40 to 60, wicks from 10 to 90) with connectors
/// at their ends: every wick and connector keeps its ink at every width.
#[test]
fn thin_range_bar_wicks_and_connectors_keep_their_ink() {
    let mut r = one_sample_renderer();
    r.add_column("pos", &col((0..COUNT).map(|i| i as f64).collect()))
        .unwrap();
    r.add_column("start", &col(vec![40.0; COUNT])).unwrap();
    r.add_column("end", &col(vec![60.0; COUNT])).unwrap();
    r.add_column("low", &col(vec![10.0; COUNT])).unwrap();
    r.add_column("high", &col(vec![90.0; COUNT])).unwrap();
    let mut series = RangeBarSeries::new(BLUE, "start")
        .with_style(flat_style())
        .with_color_by(RangeColor::Single)
        .with_labels(CategoryBarSeriesLabels::default());
    series.whiskers = Some(RangeWhiskers::new("low", "high", STROKE).with_color(Some(RED)));
    series.connector = Some(RangeConnector::new().with_color(GREEN).with_width(STROKE));
    let series = [SeriesConfig::new(
        "ranges",
        "pos",
        "end",
        DataRenderType::RangeBars(series),
    )];
    let chart = bare_chart(true);
    for scale in SCALES {
        let width_px = f64::from(STROKE * scale);
        let img = screen(&mut r, &chart, &series, scale);
        let bg = background(&img);
        let bodies = runs(&img, value_row(&chart, 50.0, scale), bg, BLUE);
        let wicks: Vec<f64> = bodies
            .iter()
            .map(|&b| row_profile(&img, value_row(&chart, 80.0, scale), b, bg, RED))
            .collect();
        assert_strokes("candle wicks", width_px, &wicks);
        // The connector of each bar runs at its end value (60) to the next
        // bar: the last bar has none.
        let connectors: Vec<f64> = bodies
            .windows(2)
            .map(|pair| {
                let gap = (pair[0].1 + pair[1].0) as f64 * 0.5 + 0.5;
                column_profile(&img, gap, value_row(&chart, 60.0, scale), bg, GREEN)
            })
            .collect();
        assert_eq!(connectors.len(), COUNT - 1);
        let mut padded = connectors.clone();
        padded.push(connectors[0]);
        assert_strokes("range connectors", width_px, &padded);
    }
}

/// 40 histogram bins with a gap between them, each to 50, with borders:
/// every left, right and top border keeps its ink at every width, and
/// bodies narrowed below a pixel by the width ratio keep theirs.
#[test]
fn thin_histogram_borders_and_bodies_keep_their_ink() {
    let mut r = one_sample_renderer();
    r.add_column(
        "edges",
        &col((0..=COUNT).map(|i| i as f64 * 1.013).collect()),
    )
    .unwrap();
    r.add_column("counts", &col(vec![50.0; COUNT])).unwrap();
    let hist = |border: f32, gap: f32, ratio: f32| {
        SeriesConfig::new(
            "hist",
            "edges",
            "counts",
            DataRenderType::Histogram(
                HistogramSeries::new().with_bar(
                    DataBarStyleConfig::new()
                        .with_fill_color(BLUE)
                        .with_border_color(RED)
                        .with_border_width(border)
                        .with_baseline(0.0)
                        .with_gap_px(gap)
                        .with_width_ratio(ratio)
                        .with_orientation(BarOrientation::Vertical)
                        .with_bar_style_overrides(None),
                ),
            ),
        )
    };
    let mut chart = bare_chart(false);
    chart.set_x_range(0.0, COUNT as f64 * 1.013);
    for scale in SCALES {
        let width_px = f64::from(STROKE * scale);
        let img = screen(&mut r, &chart, &[hist(STROKE, 6.0, 1.0)], scale);
        let bg = background(&img);
        let bodies = runs(&img, value_row(&chart, 25.0, scale), bg, BLUE);
        assert_eq!(bodies.len(), COUNT, "{scale}: {} bins found", bodies.len());
        let row = value_row(&chart, 25.0, scale);
        let left: Vec<f64> = bodies
            .iter()
            .map(|&(x0, _)| {
                row_profile(&img, row, (x0 - 1, x0 - 1), bg, RED)
                    + share(&img, x0, row.floor() as i64, premul(BLUE), RED)
            })
            .collect();
        assert_strokes("histogram left borders", width_px, &left);
        let right: Vec<f64> = bodies
            .iter()
            .map(|&(_, x1)| {
                row_profile(&img, row, (x1 + 1, x1 + 1), bg, RED)
                    + share(&img, x1, row.floor() as i64, premul(BLUE), RED)
            })
            .collect();
        assert_strokes("histogram right borders", width_px, &right);
        let top: Vec<f64> = bodies
            .iter()
            .map(|&(x0, x1)| {
                let x = (x0 + x1) as f64 * 0.5 + 0.5;
                let y = value_row(&chart, 50.0, scale);
                column_profile(&img, x, y, bg, RED)
            })
            .collect();
        assert_strokes("histogram top borders", width_px, &top);

        // Bodies narrowed by the width ratio to the stroke width, with no
        // gap or border: each bin's body keeps the ink of its width.
        let span_px = {
            let cfg = chart.config().scaled(scale);
            let da = cfg.data_area().expect("data area");
            da.width as f64 / COUNT as f64
        };
        let ratio = (width_px / span_px) as f32;
        let img = screen(&mut r, &chart, &[hist(0.0, 0.0, ratio)], scale);
        let cfg = chart.config().scaled(scale);
        let da = cfg.data_area().expect("data area");
        let narrow: Vec<f64> = (0..COUNT)
            .map(|i| {
                let x0 = da.x as f64 + i as f64 * span_px;
                row_profile(
                    &img,
                    row,
                    (x0.floor() as i64, (x0 + span_px).floor() as i64 - 1),
                    bg,
                    BLUE,
                )
            })
            .collect();
        assert_strokes("narrow histogram bodies", width_px, &narrow);
    }
}

/// Only a stroke's width takes the one-pixel floor, not its length: 40
/// wicks three pixels wide whose low and high lie half a pixel apart draw
/// in their full colour where they draw, never weighed down by their
/// length, as before #765.
#[test]
fn short_range_bar_wicks_keep_their_colour() {
    let mut r = one_sample_renderer();
    r.add_column("pos", &col((0..COUNT).map(|i| i as f64).collect()))
        .unwrap();
    // The bodies sit well away from the wicks, which span 0.1 of the value
    // axis's 100: half a pixel at 500 px.
    r.add_column("start", &col(vec![10.0; COUNT])).unwrap();
    r.add_column("end", &col(vec![20.0; COUNT])).unwrap();
    r.add_column("low", &col(vec![70.0; COUNT])).unwrap();
    r.add_column("high", &col(vec![70.1; COUNT])).unwrap();
    let mut series = RangeBarSeries::new(BLUE, "start")
        .with_style(flat_style())
        .with_color_by(RangeColor::Single)
        .with_labels(CategoryBarSeriesLabels::default());
    series.whiskers = Some(RangeWhiskers::new("low", "high", 3.0).with_color(Some(RED)));
    let series = [SeriesConfig::new(
        "ranges",
        "pos",
        "end",
        DataRenderType::RangeBars(series),
    )];
    let chart = bare_chart(true);
    let img = screen(&mut r, &chart, &series, 1.0);
    let bg = background(&img);
    let (y0, y1) = (
        value_row(&chart, 75.0, 1.0) as i64,
        value_row(&chart, 65.0, 1.0) as i64,
    );
    let mut drawn = 0;
    for y in y0..=y1 {
        for x in 0..i64::from(img.width) {
            let s = share(&img, x, y, bg, RED);
            assert!(
                !(0.02..0.98).contains(&s),
                "a wick pixel at ({x}, {y}) is weighed down to {s:.2}"
            );
            drawn += usize::from(s >= 0.98);
        }
    }
    assert!(drawn > 0, "no wick drew");
}

/// Since #986 a 1-sample host draws these strokes as a multisampled window
/// does: the same charts at every display scale give the window's image,
/// within one level. (The tests above hold the 1-sample floor of #765,
/// which devices that cannot multisample still take.)
#[test]
fn an_embedded_host_draws_thin_strokes_as_a_window_does() {
    let setup = |r: &mut Renderer| {
        r.add_column("pos", &col((0..COUNT).map(|i| i as f64).collect()))
            .unwrap();
        r.add_column("start", &col(vec![10.0; COUNT])).unwrap();
        r.add_column("end", &col(vec![20.0; COUNT])).unwrap();
        r.add_column("low", &col(vec![70.0; COUNT])).unwrap();
        r.add_column("high", &col(vec![70.1; COUNT])).unwrap();
    };
    let mut ranges = RangeBarSeries::new(BLUE, "start")
        .with_style(flat_style())
        .with_color_by(RangeColor::Single)
        .with_labels(CategoryBarSeriesLabels::default());
    ranges.whiskers = Some(RangeWhiskers::new("low", "high", STROKE).with_color(Some(RED)));
    let series = [SeriesConfig::new(
        "ranges",
        "pos",
        "end",
        DataRenderType::RangeBars(ranges),
    )];
    let chart = bare_chart(true);
    let mut embedded = harness::renderer_bgra();
    let mut window = harness::renderer_bgra();
    window.use_host_sample_count(4).unwrap();
    setup(&mut embedded);
    setup(&mut window);
    for scale in [1.0, 0.9, 0.7, 0.5] {
        let a = screen(&mut embedded, &chart, &series, scale);
        let b = screen(&mut window, &chart, &series, scale);
        let max = a
            .rgba
            .iter()
            .zip(&b.rgba)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0);
        assert!(
            max <= 1,
            "{scale}: the embedded host differs from the window by {max}"
        );
    }
}

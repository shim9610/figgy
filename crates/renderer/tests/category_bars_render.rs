//! End-to-end pixel verification of category bar series
//! (`DataRenderType::CategoryBars`) through the public renderer API and the
//! headless `export_rgba`: grouped, stacked and percent bars in both
//! directions at 1x and 2x, per-bar overrides and materials, the selected
//! bar's outline, and the value-axis fit from the per-column statistics.
//!
//! The first series is pure red, the second pure blue, both flat with no
//! outline and square corners unless a test says otherwise, so a colour
//! predicate attributes every pixel to one series. Expected bar extents come
//! from the same data area and axis ranges the renderer draws with.
use test_gpu::BlockOn as _;

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, DIRECTIONS, GREEN, MAGENTA, RED, col, flat_style, is_blue, is_green, is_magenta, is_red,
    pixel, value_px,
};
use test_gpu::shared_device;

use renderer::config::Category;
use renderer::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarMode, CategoryBarOverride, CategoryBarTarget,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CategoryBarSeries, Chart, Color, ColumnSource, DataRenderType, DataSelectionsConfig, LayerRef,
    Material, PickedDataRef, RasterImage, Renderer, RendererDevice, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
/// Values of the two series over the categories a, b, c.
const ONE: [f64; 3] = [10.0, 20.0, 5.0];
const TWO: [f64; 3] = [20.0, 10.0, 15.0];

/// A renderer holding the position column and the two value columns, the
/// values uploaded as one batch.
fn renderer(one: &[f64], two: &[f64]) -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_column("pos", &col((0..one.len()).map(|i| i as f64).collect()))
        .unwrap();
    r.add_columns(&[
        ("one", &col(one.to_vec()) as &dyn ColumnSource),
        ("two", &col(two.to_vec()) as &dyn ColumnSource),
    ])
    .unwrap();
    r
}

fn bars(id: &str, color: Color, direction: CategoryBarDirection) -> SeriesConfig {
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
                .with_style(flat_style())
                .with_labels(Default::default())
                .with_label_format(Default::default()),
        ),
    )
}

/// Grid, legend and title off; three categories on the direction's
/// category axis; the value axis over `value`.
fn chart(mode: CategoryBarMode, direction: CategoryBarDirection, value: (f64, f64)) -> Chart {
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

/// Bounding box `(x0, y0, x1, y1)` (inclusive) of the pixels `pred` accepts
/// within `region` (export pixels, end exclusive).
fn bbox(
    img: &RasterImage,
    region: (u32, u32, u32, u32),
    pred: fn(&[u8]) -> bool,
) -> Option<(u32, u32, u32, u32)> {
    let mut found: Option<(u32, u32, u32, u32)> = None;
    for y in region.1..region.3.min(img.height) {
        for x in region.0..region.2.min(img.width) {
            if pred(pixel(img, x, y)) {
                let b = found.get_or_insert((x, y, x, y));
                *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
            }
        }
    }
    found
}

/// Export-pixel region of category `k`'s slot (the whole value extent).
fn slot(
    chart: &Chart,
    direction: CategoryBarDirection,
    k: usize,
    scale: f32,
) -> (u32, u32, u32, u32) {
    let da = chart.config().data_area().expect("data area");
    let s = |v: f32| (v * scale).round() as u32;
    match direction {
        CategoryBarDirection::Vertical => {
            let w = da.width as f32 / 3.0;
            let x0 = da.x as f32 + w * k as f32;
            (
                s(x0),
                s(da.y as f32),
                s(x0 + w),
                s((da.y + da.height) as f32),
            )
        }
        // Category 0 at the bottom: the axis is not inverted.
        CategoryBarDirection::Horizontal => {
            let h = da.height as f32 / 3.0;
            let y1 = (da.y + da.height) as f32 - h * k as f32;
            (
                s(da.x as f32),
                s(y1 - h),
                s((da.x + da.width) as f32),
                s(y1),
            )
        }
    }
}

/// The value-axis span `(start, end)` in export pixels of a bar's box.
fn value_span(b: (u32, u32, u32, u32), direction: CategoryBarDirection) -> (f32, f32) {
    match direction {
        // y grows downward: the start (bottom) is the larger coordinate.
        CategoryBarDirection::Vertical => (b.3 as f32 + 1.0, b.1 as f32),
        CategoryBarDirection::Horizontal => (b.0 as f32, b.2 as f32 + 1.0),
    }
}

/// The category-axis span `(low, high)` of a bar's box.
fn across_span(b: (u32, u32, u32, u32), direction: CategoryBarDirection) -> (u32, u32) {
    match direction {
        CategoryBarDirection::Vertical => (b.0, b.2),
        CategoryBarDirection::Horizontal => (b.1, b.3),
    }
}

/// Each bar spans the values it stands for, in its own category's slot, in
/// every mode and direction at 1x and 2x: grouped bars from zero side by
/// side, stacked bars on the earlier series, percent bars as shares of the
/// category total.
#[test]
fn bars_span_their_values_in_every_mode_direction_and_scale() {
    let mut r = renderer(&ONE, &TWO);
    for mode in [
        CategoryBarMode::Grouped,
        CategoryBarMode::Stacked,
        CategoryBarMode::PercentStacked,
    ] {
        for direction in [
            CategoryBarDirection::Vertical,
            CategoryBarDirection::Horizontal,
        ] {
            let range = match mode {
                CategoryBarMode::Grouped => (0.0, 25.0),
                CategoryBarMode::Stacked => (0.0, 40.0),
                CategoryBarMode::PercentStacked => (0.0, 100.0),
                _ => unreachable!("a variant this test does not cover (#551)"),
            };
            let chart = chart(mode, direction, range);
            let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
            for scale in [1.0f32, 2.0] {
                let img = r
                    .export_rgba(
                        renderer::ExportSource::chart(&chart, &series),
                        renderer::ExportOptions::panel(scale),
                    )
                    .block_on()
                    .unwrap();
                assert_eq!(
                    (img.width, img.height),
                    (
                        (WIDTH as f32 * scale) as u32,
                        (HEIGHT as f32 * scale) as u32
                    )
                );
                for k in 0..3 {
                    let case = format!("{mode:?} {direction:?} {scale}x category {k}");
                    let region = slot(&chart, direction, k, scale);
                    let red =
                        bbox(&img, region, is_red).unwrap_or_else(|| panic!("{case}: no red"));
                    let blue =
                        bbox(&img, region, is_blue).unwrap_or_else(|| panic!("{case}: no blue"));
                    let (one, two) = (ONE[k], TWO[k]);
                    let (red_span, blue_span) = match mode {
                        CategoryBarMode::Grouped => ((0.0, one), (0.0, two)),
                        CategoryBarMode::Stacked => ((0.0, one), (one, one + two)),
                        CategoryBarMode::PercentStacked => {
                            let share = one / (one + two) * 100.0;
                            ((0.0, share), (share, 100.0))
                        }
                        _ => unreachable!("a variant this test does not cover (#551)"),
                    };
                    let slack = 2.0 * scale;
                    for (name, b, (from, to)) in [("one", red, red_span), ("two", blue, blue_span)]
                    {
                        let (start, end) = value_span(b, direction);
                        let (want_start, want_end) = (
                            value_px(&chart, direction, from, scale),
                            value_px(&chart, direction, to, scale),
                        );
                        assert!(
                            (start - want_start).abs() <= slack && (end - want_end).abs() <= slack,
                            "{case} {name}: spans {start}..{end}, expected {want_start}..{want_end}"
                        );
                    }
                    let (red_across, blue_across) =
                        (across_span(red, direction), across_span(blue, direction));
                    match mode {
                        // Side by side in series order, the gap between them.
                        // (Series order runs left to right, or top-down.)
                        CategoryBarMode::Grouped => {
                            let (first, second) = (red_across, blue_across);
                            assert!(
                                second.0 > first.1 + (2.0 * scale) as u32,
                                "{case}: grouped bars overlap or touch: {first:?} {second:?}"
                            );
                            let w0 = first.1 - first.0;
                            let w1 = second.1 - second.0;
                            assert!(w0.abs_diff(w1) <= 1, "{case}: widths {w0} and {w1}");
                        }
                        // One column per category.
                        _ => assert!(
                            red_across.0.abs_diff(blue_across.0) <= 1
                                && red_across.1.abs_diff(blue_across.1) <= 1,
                            "{case}: stacked bars not aligned: {red_across:?} {blue_across:?}"
                        ),
                    }
                }
            }
        }
    }
}

/// Stacked negative values stack downward from zero on their own, and a
/// missing (NaN) value draws no bar and leaves its stack position to the
/// next series.
#[test]
fn signed_stacks_and_missing_values_follow_the_stack_rules() {
    let one = [10.0, f64::NAN, -10.0];
    let two = [-5.0, 10.0, -5.0];
    let mut r = renderer(&one, &two);
    let direction = CategoryBarDirection::Vertical;
    let chart = chart(CategoryBarMode::Stacked, direction, (-20.0, 20.0));
    let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
    let img = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let span = |k: usize, pred: fn(&[u8]) -> bool| {
        bbox(&img, slot(&chart, direction, k, 1.0), pred).map(|b| value_span(b, direction))
    };
    let px = |v| value_px(&chart, direction, v, 1.0);
    // The box's span along the value axis, whichever way the bar grows.
    let near = |(a, b): (f32, f32), (c, d): (f32, f32)| {
        (a.min(b) - c.min(d)).abs() <= 2.0 && (a.max(b) - c.max(d)).abs() <= 2.0
    };
    // a: +10 up from zero, -5 down from zero.
    assert!(near(span(0, is_red).unwrap(), (px(0.0), px(10.0))));
    assert!(near(span(0, is_blue).unwrap(), (px(0.0), px(-5.0))));
    // b: one is missing, two starts at zero.
    assert_eq!(span(1, is_red), None);
    assert!(near(span(1, is_blue).unwrap(), (px(0.0), px(10.0))));
    // c: both negative, two below one.
    assert!(near(span(2, is_red).unwrap(), (px(0.0), px(-10.0))));
    assert!(near(span(2, is_blue).unwrap(), (px(-10.0), px(-15.0))));
}

fn with_overrides(mut s: SeriesConfig, overrides: Vec<CategoryBarOverride>) -> SeriesConfig {
    let DataRenderType::CategoryBars(CategoryBarSeries { overrides: o, .. }) = &mut s.render_type
    else {
        unreachable!()
    };
    *o = Some(overrides);
    s
}

/// A per-bar override recolours and restyles its own bar only, and a
/// series material changes the shading inside the bars but not their
/// extents.
#[test]
fn overrides_and_materials_restyle_only_their_bars() {
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Vertical;
    let chart = chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
    let plain = [bars("one", RED, direction), bars("two", BLUE, direction)];
    let mut overridden = plain.clone();
    overridden[0] = with_overrides(
        plain[0].clone(),
        vec![CategoryBarOverride::new(CategoryBarTarget::new("b", "one")).with_color(Some(GREEN))],
    );
    for scale in [1.0f32, 2.0] {
        let before = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &plain),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        let after = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &overridden),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        let green = bbox(&after, slot(&chart, direction, 1, scale), is_green).expect("green bar");
        let red_before = bbox(&before, slot(&chart, direction, 1, scale), is_red).unwrap();
        assert_eq!(
            green, red_before,
            "{scale}x: the override keeps the bar's geometry"
        );
        assert_eq!(
            bbox(&after, slot(&chart, direction, 1, scale), is_red),
            None
        );
        for k in [0, 2] {
            let region = slot(&chart, direction, k, scale);
            assert_eq!(
                bbox(&after, region, is_green),
                None,
                "{scale}x category {k}"
            );
            assert_eq!(
                bbox(&after, region, is_red),
                bbox(&before, region, is_red),
                "{scale}x category {k}"
            );
        }
        let changed = before
            .rgba
            .chunks(4)
            .zip(after.rgba.chunks(4))
            .filter(|(a, b)| a != b)
            .count();
        let bar = (green.2 - green.0 + 1) * (green.3 - green.1 + 1);
        assert!(
            changed as u32 <= bar + 4 * (green.2 - green.0 + green.3 - green.1 + 2),
            "{scale}x: {changed} pixels changed for one bar of {bar}"
        );
    }

    // A grained material shades the bar's inside; the extents stay.
    let mut matte = plain.clone();
    for s in &mut matte {
        let DataRenderType::CategoryBars(CategoryBarSeries { style, .. }) = &mut s.render_type
        else {
            unreachable!()
        };
        style.material = Material::Matte;
        style.texture_strength = 1.0;
    }
    let flat = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &plain),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let grained = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &matte),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    assert_ne!(flat.rgba, grained.rgba, "the material changes the shading");
    let near_red = |p: &[u8]| p[3] > 200 && p[0] > 150 && p[1] < 110 && p[2] < 110;
    for k in 0..3 {
        let region = slot(&chart, direction, k, 1.0);
        assert_eq!(
            bbox(&flat, region, is_red),
            bbox(&grained, region, near_red)
        );
    }

    // A per-bar style override sets that bar's material and corners.
    let mut styled = plain.clone();
    styled[1] = with_overrides(
        plain[1].clone(),
        vec![
            CategoryBarOverride::new(CategoryBarTarget::new("a", "two")).with_style(Some(
                flat_style()
                    .with_material(Material::Paper)
                    .with_corner_radius(8.0),
            )),
        ],
    );
    let restyled = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &styled),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let a = slot(&chart, direction, 0, 1.0);
    let b = bbox(&flat, a, is_blue).unwrap();
    // The rounded top corners leave the bar's corner pixel clear.
    assert!(is_blue(pixel(&flat, b.0, b.1)));
    assert!(!is_blue(pixel(&restyled, b.0, b.1)));
    for k in [1, 2] {
        let region = slot(&chart, direction, k, 1.0);
        assert_eq!(
            bbox(&flat, region, is_blue),
            bbox(&restyled, region, is_blue)
        );
    }
}

/// The selected bar's outline traces the bar as drawn, overrides included:
/// a bar whose override rounds its corners is outlined with those corners,
/// the outline stays inside the bar, and no other bar is touched (#77).
#[test]
fn the_selection_outline_traces_an_overridden_bar() {
    let mut r = renderer(&ONE, &TWO);
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        let mut chart = chart(CategoryBarMode::Stacked, direction, (0.0, 40.0));
        let mut series = [bars("one", RED, direction), bars("two", BLUE, direction)];
        series[1] = with_overrides(
            series[1].clone(),
            vec![
                CategoryBarOverride::new(CategoryBarTarget::new("b", "two"))
                    .with_color(Some(GREEN))
                    .with_style(Some(flat_style().with_corner_radius(10.0))),
            ],
        );
        for scale in [1.0f32, 2.0] {
            let case = format!("{direction:?} {scale}x");
            chart.config_mut().picked_data = None;
            let painted = r
                .export_rgba(
                    renderer::ExportSource::chart(&chart, &series),
                    renderer::ExportOptions::panel(scale),
                )
                .block_on()
                .unwrap();
            let region = slot(&chart, direction, 1, scale);
            let bar = bbox(&painted, region, is_green).expect("the overridden bar paints");
            chart.config_mut().picked_data = Some(
                DataSelectionsConfig::new()
                    .with_visible(true)
                    .with_refs(vec![PickedDataRef::HistogramBin {
                        source_id: None,
                        series_id: "two".into(),
                        bin_index: 1,
                        half: None,
                    }])
                    .with_highlight_color(MAGENTA)
                    .with_outline_width_px(3.0)
                    .with_point_radius_extra_px(0.0)
                    .with_contour_width_extra_px(0.0),
            );
            let outlined = r
                .export_rgba(
                    renderer::ExportSource::chart(&chart, &series),
                    renderer::ExportOptions::panel(scale),
                )
                .block_on()
                .unwrap();
            let full = (0, 0, outlined.width, outlined.height);
            let ring = bbox(&outlined, full, is_magenta).expect("the selected bar is outlined");
            let edges = [
                (ring.0, bar.0),
                (ring.1, bar.1),
                (ring.2, bar.2),
                (ring.3, bar.3),
            ];
            assert!(
                edges.iter().all(|(a, b)| a.abs_diff(*b) <= 1),
                "{case}: the outline {ring:?} does not trace the painted bar {bar:?}"
            );
            // The exposed end is rounded: its outer corner pixel is not ring.
            let corner = match direction {
                CategoryBarDirection::Vertical => (ring.0, ring.1),
                CategoryBarDirection::Horizontal => (ring.2, ring.1),
            };
            assert!(!is_magenta(pixel(&outlined, corner.0, corner.1)), "{case}");
            // Nothing outside the selected bar changed.
            for k in [0, 2] {
                let other = slot(&chart, direction, k, scale);
                assert_eq!(
                    bbox(&outlined, other, is_magenta),
                    None,
                    "{case} category {k}"
                );
            }
        }
    }
}

/// The value-axis fit covers what the bars draw: the grouped values and
/// zero, the sum of the columns' positive maxima and negative minima for
/// stacks, or 0..100 for percent bars.
#[test]
fn the_value_axis_fits_the_drawn_extent() {
    let one = [10.0, 25.0, -5.0];
    let two = [20.0, -10.0, -5.0];
    let r = renderer(&one, &two);
    let fit = |mode, direction| {
        let mut chart = chart(mode, direction, (0.0, 1.0));
        let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
        chart
            .auto_fit_layer_union(&r, LayerRef::Base, &series, 0.0)
            .unwrap();
        let config = chart.config();
        match direction {
            CategoryBarDirection::Vertical => (config.left_y.min, config.left_y.max),
            CategoryBarDirection::Horizontal => (config.bottom_x.min, config.bottom_x.max),
        }
    };
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        let (min, max) = fit(CategoryBarMode::Grouped, direction);
        assert!(
            min <= -10.0 && max >= 25.0,
            "grouped {direction:?}: {min}..{max}"
        );
        // Stacks: a = 30, b = 25 and -10, c = -10. The fit sums each
        // column's extremes: -5 - 10 and 25 + 20.
        assert_eq!(
            fit(CategoryBarMode::Stacked, direction),
            (-15.0, 45.0),
            "stacked {direction:?}"
        );
        let (min, max) = fit(CategoryBarMode::PercentStacked, direction);
        assert!(
            min <= 0.0 && max >= 100.0,
            "percent {direction:?}: {min}..{max}"
        );
    }
    // The category axis keeps its category range.
    let mut chart = chart(
        CategoryBarMode::Grouped,
        CategoryBarDirection::Vertical,
        (0.0, 1.0),
    );
    let series = [
        bars("one", RED, CategoryBarDirection::Vertical),
        bars("two", BLUE, CategoryBarDirection::Vertical),
    ];
    chart
        .auto_fit_layer_union(&r, LayerRef::Base, &series, 0.0)
        .unwrap();
    assert_eq!(chart.config().bottom_x.data_range(), (-0.5, 2.5));
}

/// The value axis range `auto_fit_layer_union` gives the two series `one`
/// and `two` of `r` in `mode`, without padding.
fn value_fit(r: &Renderer, mode: CategoryBarMode, direction: CategoryBarDirection) -> (f64, f64) {
    let mut chart = chart(mode, direction, (0.0, 1.0));
    let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
    chart
        .auto_fit_layer_union(&r, LayerRef::Base, &series, 0.0)
        .unwrap();
    let config = chart.config();
    match direction {
        CategoryBarDirection::Vertical => (config.left_y.min, config.left_y.max),
        CategoryBarDirection::Horizontal => (config.bottom_x.min, config.bottom_x.max),
    }
}

/// A stacked group fits `[Σ min(0, min_i), Σ max(0, max_i)]` over its value
/// columns' statistics: positive columns from zero up, negative ones from
/// zero down, and a column with both signs its positive part up and its
/// negative part down.
#[test]
fn the_stacked_fit_sums_the_columns_extremes() {
    let cases: [(&str, [f64; 3], [f64; 3], (f64, f64)); 3] = [
        ("positive", [10.0, 20.0, 5.0], [5.0, 30.0, 1.0], (0.0, 50.0)),
        (
            "negative",
            [-10.0, -20.0, -5.0],
            [-5.0, -30.0, -1.0],
            (-50.0, 0.0),
        ),
        (
            "mixed",
            [10.0, 25.0, -5.0],
            [20.0, -10.0, -5.0],
            (-15.0, 45.0),
        ),
    ];
    for (name, one, two, expected) in cases {
        let r = renderer(&one, &two);
        for direction in DIRECTIONS {
            assert_eq!(
                value_fit(&r, CategoryBarMode::Stacked, direction),
                expected,
                "{name} {direction:?}"
            );
        }
    }
}

/// The fit reads only each column's own statistics, so a group uploaded
/// column by column fits exactly as the same group uploaded as one batch.
#[test]
fn a_stack_uploaded_column_by_column_fits_as_one_batch() {
    let one = [10.0, 25.0, -5.0];
    let two = [20.0, -10.0, -5.0];
    let batched = renderer(&one, &two);
    let (device, queue) = shared_device();
    let mut apart = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .unwrap();
    apart.add_column("pos", &col(vec![0.0, 1.0, 2.0])).unwrap();
    apart.add_column("one", &col(one.to_vec())).unwrap();
    apart.add_column("two", &col(two.to_vec())).unwrap();
    for direction in DIRECTIONS {
        for mode in [
            CategoryBarMode::Grouped,
            CategoryBarMode::Stacked,
            CategoryBarMode::PercentStacked,
        ] {
            assert_eq!(
                value_fit(&apart, mode, direction),
                value_fit(&batched, mode, direction),
                "{mode:?} {direction:?}"
            );
        }
    }
}

/// The stacked fit is an upper bound: when the series peak in different
/// categories, it is the sum of their peaks, past the tallest stack drawn.
#[test]
fn a_stack_peaking_in_different_categories_fits_the_sum_of_the_peaks() {
    // Stacks: a = 31, b = 2, c = 41; the peaks 30 and 40 sum to 70.
    let r = renderer(&[30.0, 1.0, 1.0], &[1.0, 1.0, 40.0]);
    for direction in DIRECTIONS {
        assert_eq!(
            value_fit(&r, CategoryBarMode::Stacked, direction),
            (0.0, 70.0),
            "{direction:?}"
        );
    }
}

/// Percent stacks fit `0..100` from the mode alone: the fit reads no value,
/// so a negative one does not move it (drawing refuses it, below).
#[test]
fn a_percent_stack_fits_zero_to_one_hundred() {
    for (one, two) in [
        ([10.0, 20.0, 5.0], [20.0, 10.0, 15.0]),
        ([10.0, -20.0, 5.0], [-20.0, 10.0, 15.0]),
    ] {
        let r = renderer(&one, &two);
        for direction in DIRECTIONS {
            assert_eq!(
                value_fit(&r, CategoryBarMode::PercentStacked, direction),
                (0.0, 100.0),
                "{one:?} {direction:?}"
            );
        }
    }
}

/// A percent group whose value column has a negative value is refused when
/// it is drawn, naming the series and the mode, at 1x and 2x (the first
/// member is fine: the error names the second); the same group draws in
/// `Stacked` mode.
#[test]
fn a_percent_stack_with_a_negative_value_is_refused() {
    let mut r = renderer(&[10.0, 20.0, 5.0], &[20.0, -10.0, 15.0]);
    let direction = CategoryBarDirection::Vertical;
    let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
    let percent = chart(CategoryBarMode::PercentStacked, direction, (0.0, 100.0));
    for scale in [1.0f32, 2.0] {
        match r
            .export_rgba(
                renderer::ExportSource::chart(&percent, &series),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
        {
            Err(renderer::FiggyError::InvalidSeriesConfig {
                series_id,
                kind:
                    renderer::RuleKind::PercentStackedNegative {
                        series_id: named, ..
                    },
            }) => {
                assert_eq!(series_id, "two", "{scale}x");
                assert_eq!(named, "two", "{scale}x");
            }
            Err(other) => panic!("{scale}x: expected InvalidSeriesConfig, got {other:?}"),
            Ok(_) => panic!("{scale}x: a negative value in a percent stack drew"),
        }
    }
    let stacked = chart(CategoryBarMode::Stacked, direction, (-20.0, 40.0));
    let image = r
        .export_rgba(
            renderer::ExportSource::chart(&stacked, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    assert!(
        bbox(&image, slot(&stacked, direction, 1, 1.0), is_blue).is_some(),
        "the negative bar draws in a stack"
    );
}

/// A categorical document read by `Config::from_categorical` draws through
/// this path: its uploads borrow the document's values, and every bar of
/// the document paints.
#[cfg(feature = "serde")]
#[test]
fn a_categorical_document_draws_as_category_bars() {
    let doc: renderer::CategoricalChart = serde_json::from_str(include_str!(
        "fixtures/released/model-0.12.1-categorical-edited.json"
    ))
    .unwrap();
    let (mut config, series, uploads) = renderer::config::Config::from_categorical(&doc);
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    });
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .unwrap();
    let (positions, values) = uploads.split_first().unwrap();
    r.add_column(&positions.column, &positions.values).unwrap();
    let columns: Vec<(&str, &dyn ColumnSource)> = values
        .iter()
        .map(|u| (u.column.as_str(), &u.values as &dyn ColumnSource))
        .collect();
    r.add_columns(&columns).unwrap();
    let mut chart = Chart::new(config);
    chart
        .auto_fit_layer_union(&r, LayerRef::Base, &series, 0.0)
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let with = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        let without = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &[]),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        // The document's override colour is drawn.
        let red = |p: &[u8]| p[3] > 200 && p[0] > 180 && p[1] < 70 && p[2] < 70;
        let full = (0, 0, with.width, with.height);
        assert!(
            bbox(&with, full, red).is_some(),
            "{scale}x: the q2 override paints"
        );
        let changed = with
            .rgba
            .chunks(4)
            .zip(without.rgba.chunks(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            changed > (2000.0 * scale * scale) as usize,
            "{scale}x: {changed}"
        );
    }
}

/// `cross_at` moves the axis line to the value of the perpendicular axis:
/// the category axis line of a chart with negative bars runs along the
/// value axis' zero, between the bars above and below it.
#[test]
fn the_category_axis_line_crosses_the_value_axis_at_zero() {
    let one = [10.0, -10.0, 5.0];
    let two = [5.0, -5.0, -5.0];
    let mut r = renderer(&one, &two);
    let direction = CategoryBarDirection::Vertical;
    let mut chart = chart(CategoryBarMode::Stacked, direction, (-20.0, 20.0));
    let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
    let dark = |p: &[u8]| p[3] > 200 && p[0] < 80 && p[1] < 80 && p[2] < 80;
    // The darkest full row inside the data area's horizontal span.
    let line_row = |img: &RasterImage, chart: &Chart| {
        let da = chart.config().data_area().unwrap();
        (da.y..da.y + da.height + 1)
            .max_by_key(|&y| {
                (da.x + 2..da.x + da.width - 2)
                    .filter(|&x| dark(pixel(img, x, y)))
                    .count()
            })
            .unwrap()
    };
    chart.config_mut().bottom_x.cross_at = None;
    let edge = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let da = chart.config().data_area().unwrap();
    assert!(line_row(&edge, &chart).abs_diff(da.y + da.height) <= 1);
    chart.config_mut().bottom_x.cross_at = Some(0.0);
    let crossed = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let zero = value_px(&chart, direction, 0.0, 1.0);
    let row = line_row(&crossed, &chart);
    assert!(
        (row as f32 - zero).abs() <= 1.5,
        "the axis line is at row {row}, zero at {zero}"
    );
    // Only the line moved: the bars are where they were, the line drawn
    // over their zero end at most.
    for k in 0..3 {
        let region = slot(&chart, direction, k, 1.0);
        let (a, b) = (
            bbox(&edge, region, is_red).unwrap(),
            bbox(&crossed, region, is_red).unwrap(),
        );
        assert!(
            [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)]
                .iter()
                .all(|(p, q)| p.abs_diff(*q) <= 1),
            "category {k}: {a:?} vs {b:?}"
        );
    }
}

/// An overlay and a subplot draw their own bar groups: an overlay series
/// is a group of its own over the parent's categories on the overlay's Y
/// range, and a subplot's series stack by the subplot's `bar_groups` on its
/// own categorical axis.
#[test]
fn overlays_and_subplots_draw_their_own_bar_groups() {
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Vertical;
    let mut parent = chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
    let mut overlay = renderer::OverlayLayer::default();
    overlay.y_axis.min = 0.0;
    overlay.y_axis.max = 50.0;
    overlay.y_axis.major_spacing = 10.0;
    overlay.series = vec!["two".into()];
    let mut sub = chart(CategoryBarMode::Stacked, direction, (0.0, 40.0))
        .config()
        .clone();
    sub.chart_area = ChartArea(Rect {
        x: 0,
        y: HEIGHT,
        width: WIDTH,
        height: HEIGHT,
    });
    let config = parent.config_mut();
    config.overlays.push(overlay);
    config.subplots.push(
        renderer::Subplot::new(sub, &["sub_one", "sub_two"]).with_text_scale(Default::default()),
    );
    let mut sub_one = bars("sub_one", GREEN, direction);
    sub_one.y_column = "one".into();
    let mut sub_two = bars("sub_two", MAGENTA, direction);
    sub_two.y_column = "two".into();
    let series = [
        bars("one", RED, direction),
        bars("two", BLUE, direction),
        sub_one,
        sub_two,
    ];
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&parent, &series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        let (w, h) = (img.width, img.height);
        assert_eq!(h, (2.0 * HEIGHT as f32 * scale) as u32);
        let top = (0, 0, w, h / 2);
        let bottom = (0, h / 2, w, h);
        let red = bbox(&img, top, is_red).expect("the parent's bars");
        let blue = bbox(&img, top, is_blue).expect("the overlay's bars");
        // The overlay is a group of its own: its bars take the whole group
        // width, as wide as the parent's two grouped bars and their gap.
        assert!(
            blue.2 - blue.0 > red.2 - red.0,
            "{scale}x: {red:?} {blue:?}"
        );
        assert_eq!(bbox(&img, bottom, is_red), None);
        assert_eq!(bbox(&img, bottom, is_blue), None);
        let all = bbox(&img, bottom, is_green).expect("the subplot's first series");
        // The first category's column of the subplot.
        let column = (all.0, h / 2, all.0 + (4.0 * scale) as u32, h);
        let green = bbox(&img, column, is_green).unwrap();
        let magenta = bbox(&img, column, is_magenta).expect("the subplot's second series");
        // Stacked: the second series sits on the first, in the same column.
        assert!(
            magenta.3 <= green.1 + 1 && magenta.1 < green.1,
            "{scale}x: {green:?} {magenta:?}"
        );
        assert_eq!(bbox(&img, top, is_green), None);

        // The typed pick finds the overlay's and the subplot's bars where
        // they are drawn.
        r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
            .unwrap();
        let id = r
            .register_chart(parent.config().clone(), series.to_vec())
            .unwrap();
        let pick = |r: &mut Renderer, x: u32, y: u32| {
            let request = renderer::GpuPickRequest::new(
                [x as f32 + 0.5, y as f32 + 0.5],
                Rect {
                    x: 0,
                    y: 0,
                    width: w,
                    height: h,
                },
                scale,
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
                Some(renderer::PickedData::HistogramBin { series_id, .. }) => Some(series_id),
                _ => None,
            }
        };
        // The overlay's bar of the first category, below the parent's bars'
        // top: the blue pixels there are the overlay's.
        let blue_first = bbox(&img, (blue.0, 0, blue.0 + 2, h / 2), is_blue).unwrap();
        let y = blue_first.3 - 2;
        assert!(is_blue(pixel(&img, blue.0 + 1, y)));
        // The data pick addresses the active layer.
        assert_eq!(pick(&mut r, blue.0 + 1, y).as_deref(), Some("one"));
        r.chart_mut(id)
            .unwrap()
            .set_active_layer(LayerRef::Overlay(0))
            .unwrap();
        assert_eq!(pick(&mut r, blue.0 + 1, y).as_deref(), Some("two"));
        r.chart_mut(id)
            .unwrap()
            .set_active_layer(LayerRef::Subplot(0))
            .unwrap();
        let y = green.3 - 2;
        assert!(is_green(pixel(&img, green.0 + 1, y)));
        assert_eq!(
            pick(&mut r, green.0 + 1, y).as_deref(),
            Some("sub_one"),
            "{scale}x"
        );
        r.chart_mut(id).unwrap().remove().unwrap();
    }
}

/// An inverted categorical axis walks its categories from the far end:
/// horizontal bars over an inverted `left_y` put the first category at the
/// top, its bar in the top slot, and the stack, the selection outline and
/// the pick follow it there.
#[test]
fn an_inverted_category_axis_puts_the_first_category_at_the_top() {
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Horizontal;
    let mut upright = chart(CategoryBarMode::Stacked, direction, (0.0, 40.0));
    let mut inverted = Chart::new(upright.config().clone());
    inverted.config_mut().left_y.inverted = true;
    let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
    for scale in [1.0f32, 2.0] {
        let a = r
            .export_rgba(
                renderer::ExportSource::chart(&upright, &series),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        let b = r
            .export_rgba(
                renderer::ExportSource::chart(&inverted, &series),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        // Slot `k` of the upright axis holds category `2 - k` when inverted.
        for k in 0..3 {
            let region = slot(&upright, direction, k, scale);
            let mirrored = slot(&upright, direction, 2 - k, scale);
            let span = |img: &RasterImage, region, pred: fn(&[u8]) -> bool| {
                bbox(img, region, pred).map(|b| value_span(b, direction))
            };
            assert_eq!(
                span(&b, region, is_red),
                span(&a, mirrored, is_red),
                "{scale}x slot {k}"
            );
            assert_eq!(
                span(&b, region, is_blue),
                span(&a, mirrored, is_blue),
                "{scale}x slot {k}"
            );
        }
        // The first category's bars are in the top slot.
        let top = slot(&upright, direction, 2, scale);
        let (start, end) = value_span(bbox(&b, top, is_red).unwrap(), direction);
        let want = value_px(&inverted, direction, ONE[0], scale);
        assert!((end - want).abs() <= 2.0 * scale && start < end, "{scale}x");
    }
    // The selected first bar is outlined in the top slot.
    inverted.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "one".into(),
                bin_index: 0,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0)
            .with_point_radius_extra_px(0.0)
            .with_contour_width_extra_px(0.0),
    );
    let outlined = r
        .export_rgba(
            renderer::ExportSource::chart(&inverted, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    assert!(bbox(&outlined, slot(&upright, direction, 2, 1.0), is_magenta).is_some());
    assert_eq!(
        bbox(&outlined, slot(&upright, direction, 0, 1.0), is_magenta),
        None
    );
    // The pick of a pixel in the top slot's red bar names category row 0.
    upright.config_mut().picked_data = None;
    inverted.config_mut().picked_data = None;
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(inverted.config().clone(), series.to_vec())
        .unwrap();
    let img = r
        .export_rgba(
            renderer::ExportSource::chart(&inverted, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let bar = bbox(&img, slot(&upright, direction, 2, 1.0), is_red).unwrap();
    let (x, y) = ((bar.0 + bar.2) / 2, (bar.1 + bar.3) / 2);
    let request = renderer::GpuPickRequest::new(
        [x as f32 + 0.5, y as f32 + 0.5],
        Rect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        },
        1.0,
        0.0,
    );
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
            Some(renderer::PickedData::HistogramBin { series_id, bin_index: 0, .. }) if series_id == "one"
        ),
        "{hit:?}"
    );
}

/// A 2x export is the 1x layout doubled: every bar's rect at 2x is twice
/// its 1x rect, in both directions and every mode, so the gap between
/// grouped bars (logical pixels in `bar_groups.bar_gap`) doubles and the
/// group width (a fraction of the slot) keeps its share.
#[test]
fn a_2x_export_is_the_1x_layout_doubled() {
    let mut r = renderer(&ONE, &TWO);
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        for mode in [
            CategoryBarMode::Grouped,
            CategoryBarMode::Stacked,
            CategoryBarMode::PercentStacked,
        ] {
            let value = match mode {
                CategoryBarMode::PercentStacked => (0.0, 100.0),
                _ => (0.0, 40.0),
            };
            let chart = chart(mode, direction, value);
            let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
            let one = r
                .export_rgba(
                    renderer::ExportSource::chart(&chart, &series),
                    renderer::ExportOptions::panel(1.0),
                )
                .block_on()
                .unwrap();
            let two = r
                .export_rgba(
                    renderer::ExportSource::chart(&chart, &series),
                    renderer::ExportOptions::panel(2.0),
                )
                .block_on()
                .unwrap();
            for k in 0..3 {
                for (name, pred) in [("red", is_red as fn(&[u8]) -> bool), ("blue", is_blue)] {
                    let case = format!("{direction:?} {mode:?} category {k} {name}");
                    let a = bbox(&one, slot(&chart, direction, k, 1.0), pred)
                        .unwrap_or_else(|| panic!("{case}: no bar at 1x"));
                    let b = bbox(&two, slot(&chart, direction, k, 2.0), pred)
                        .unwrap_or_else(|| panic!("{case}: no bar at 2x"));
                    // Inclusive pixel rect `a` covers `a.0..a.2 + 1` at 1x.
                    let doubled = (2 * a.0, 2 * a.1, 2 * a.2 + 1, 2 * a.3 + 1);
                    let near = [
                        (b.0, doubled.0),
                        (b.1, doubled.1),
                        (b.2, doubled.2),
                        (b.3, doubled.3),
                    ]
                    .iter()
                    .all(|&(x, y)| x.abs_diff(y) <= 2);
                    assert!(near, "{case}: 2x {b:?} for 1x {a:?} doubled {doubled:?}");
                }
            }
        }
    }
}

/// A categorical axis has no category cap and a bar group no bar cap
/// (#107): two series over 300 categories, past the old 64, are 600 bars,
/// past the old 512. Every sampled bar paints at 1x and 2x, the last bar
/// picks as its own row and its picked highlight outlines it. The value
/// labels are written for every category (`value_labels_render` draws
/// 300 of them, #107 R11).
#[test]
fn six_hundred_bars_over_three_hundred_categories_draw_pick_and_highlight() {
    const N: usize = 300;
    const WIDE: u32 = 3000;
    let one: Vec<f64> = (0..N).map(|k| 1.0 + (k % 10) as f64).collect();
    let two: Vec<f64> = (0..N).map(|k| 1.0 + ((k + 5) % 10) as f64).collect();
    let mut r = renderer(&one, &two);
    let direction = CategoryBarDirection::Vertical;
    let mut chart = chart(CategoryBarMode::Grouped, direction, (0.0, 12.0));
    {
        let config = chart.config_mut();
        config.chart_area = ChartArea(Rect {
            x: 0,
            y: 0,
            width: WIDE,
            height: HEIGHT,
        });
        config.bottom_x.categories = Some(
            (0..N)
                .map(|k| Category::new(format!("c{k}"), format!("{k}")))
                .collect(),
        );
        config.bar_groups_mut().bar_gap = 0.0;
    }
    let mut series = bars("one", RED, direction);
    if let DataRenderType::CategoryBars(CategoryBarSeries { labels, .. }) = &mut series.render_type
    {
        labels.text = (0..N).map(|k| format!("{k}")).collect();
    }
    let series = [series, bars("two", BLUE, direction)];
    // The export-pixel region of category `k`'s slot.
    let region = |chart: &Chart, k: usize, scale: f32| {
        let da = chart.config().data_area().expect("data area");
        let w = da.width as f32 / N as f32;
        let x0 = da.x as f32 + w * k as f32;
        let s = |v: f32| (v * scale).round() as u32;
        (
            s(x0),
            s(da.y as f32),
            s(x0 + w),
            s((da.y + da.height) as f32),
        )
    };
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &series),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        for k in [0, 63, 64, 150, N - 1] {
            let bar = bbox(&img, region(&chart, k, scale), is_red)
                .unwrap_or_else(|| panic!("{scale}x: no bar in category {k}"));
            let (_, top) = value_span(bar, direction);
            let want = value_px(&chart, direction, one[k], scale);
            assert!(
                (top - want).abs() <= 2.0 * scale,
                "{scale}x category {k}: top {top} want {want}"
            );
            let blue = bbox(&img, region(&chart, k, scale), is_blue)
                .unwrap_or_else(|| panic!("{scale}x: no second bar in category {k}"));
            let (_, top) = value_span(blue, direction);
            let want = value_px(&chart, direction, two[k], scale);
            assert!((top - want).abs() <= 2.0 * scale, "{scale}x category {k}");
        }
    }
    // The picked highlight outlines the last bar and no other.
    chart.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "one".into(),
                bin_index: N - 1,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(1.0)
            .with_point_radius_extra_px(0.0)
            .with_contour_width_extra_px(0.0),
    );
    // At 2x, where a bar is wide enough for a solid outline.
    let outlined = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(2.0),
        )
        .block_on()
        .unwrap();
    assert!(bbox(&outlined, region(&chart, N - 1, 2.0), is_magenta).is_some());
    assert_eq!(bbox(&outlined, region(&chart, 0, 2.0), is_magenta), None);
    chart.config_mut().picked_data = None;
    // A pick inside the last bar names its row.
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.to_vec())
        .unwrap();
    let img = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let bar = bbox(&img, region(&chart, N - 1, 1.0), is_red).unwrap();
    let (x, y) = ((bar.0 + bar.2) / 2, (bar.1 + bar.3) / 2);
    let request = renderer::GpuPickRequest::new(
        [x as f32 + 0.5, y as f32 + 0.5],
        Rect {
            x: 0,
            y: 0,
            width: WIDE,
            height: HEIGHT,
        },
        1.0,
        0.0,
    );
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
            Some(renderer::PickedData::HistogramBin { series_id, bin_index, .. })
                if series_id == "one" && *bin_index == N - 1
        ),
        "{hit:?}"
    );
}

/// A bar group has no series cap (#107 R3): 40 series, past the old 16,
/// over 50 categories, grouped and stacked. The member lane bases are the
/// series' lane table, a storage array sized by the group, so every member
/// is read: in a stack, series 20 (blue) spans 20..21 and series 39 (red)
/// 39..40 of every category; grouped, series 39 stands at the right edge
/// of its group. Both draw at 1x and 2x, the last member's bar picks as its
/// own row and its picked highlight outlines it. The stack walks every
/// member per bar (`O(members)` per bar, `O(members² · categories)` per
/// draw); the draw and pick times at 4 and 40 members are printed, not
/// capped (SHADER_COMMON.md §5.13).
#[test]
fn a_forty_series_group_over_fifty_categories_draws_and_picks() {
    const N: usize = 50;
    const M: usize = 40;
    // 8000 export pixels at 2x: the device's texture limit.
    const WIDE: u32 = 4000;
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_column("pos", &col((0..N).map(|i| i as f64).collect()))
        .unwrap();
    for k in 0..M {
        r.add_column(&format!("v{k}"), &col(vec![1.0; N])).unwrap();
    }
    let direction = CategoryBarDirection::Vertical;
    let series: Vec<SeriesConfig> = (0..M)
        .map(|k| {
            let color = match k {
                20 => BLUE,
                39 => RED,
                _ => GREEN,
            };
            let mut s = bars(&format!("v{k}"), color, direction);
            s.series_id = format!("s{k}");
            s
        })
        .collect();
    let wide_chart = |mode: CategoryBarMode, value: (f64, f64)| {
        let mut chart = chart(mode, direction, value);
        let config = chart.config_mut();
        config.chart_area = ChartArea(Rect {
            x: 0,
            y: 0,
            width: WIDE,
            height: HEIGHT,
        });
        config.bottom_x.categories = Some(
            (0..N)
                .map(|k| Category::new(format!("c{k}"), format!("{k}")))
                .collect(),
        );
        let groups = config.bar_groups_mut();
        groups.bar_gap = 0.0;
        groups.group_width = 0.95;
        chart
    };
    // The export-pixel region of category `k`'s slot and its centre.
    let region = |chart: &Chart, k: usize, scale: f32| {
        let da = chart.config().data_area().expect("data area");
        let w = da.width as f32 / N as f32;
        let x0 = da.x as f32 + w * k as f32;
        let s = |v: f32| (v * scale).round() as u32;
        (
            s(x0),
            s(da.y as f32),
            s(x0 + w),
            s((da.y + da.height) as f32),
        )
    };
    let pick_at = |r: &mut Renderer, chart: &Chart, x: u32, y: u32| {
        let id = r
            .register_chart(chart.config().clone(), series.clone())
            .unwrap();
        let request = renderer::GpuPickRequest::new(
            [x as f32 + 0.5, y as f32 + 0.5],
            Rect {
                x: 0,
                y: 0,
                width: WIDE,
                height: HEIGHT,
            },
            1.0,
            0.0,
        );
        test_gpu::block_on(
            r.chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve(),
        )
        .unwrap()
    };
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();

    // Stacked: every member stacks on the earlier ones.
    let mut stacked = wide_chart(CategoryBarMode::Stacked, (0.0, 41.0));
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&stacked, &series),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        for k in [0, 25, N - 1] {
            for (pred, low, name) in [
                (is_blue as fn(&[u8]) -> bool, 20.0, "s20"),
                (is_red, 39.0, "s39"),
            ] {
                let bar = bbox(&img, region(&stacked, k, scale), pred)
                    .unwrap_or_else(|| panic!("{scale}x stacked: no {name} bar in category {k}"));
                let (start, end) = value_span(bar, direction);
                let (want_start, want_end) = (
                    value_px(&stacked, direction, low, scale),
                    value_px(&stacked, direction, low + 1.0, scale),
                );
                assert!(
                    (start - want_start).abs() <= 2.0 * scale
                        && (end - want_end).abs() <= 2.0 * scale,
                    "{scale}x stacked {name} category {k}: {start}..{end} want {want_start}..{want_end}"
                );
            }
        }
    }
    let img = r
        .export_rgba(
            renderer::ExportSource::chart(&stacked, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let bar = bbox(&img, region(&stacked, N - 1, 1.0), is_red).unwrap();
    let hit = pick_at(&mut r, &stacked, (bar.0 + bar.2) / 2, (bar.1 + bar.3) / 2);
    assert!(
        matches!(
            &hit,
            Some(renderer::PickedData::HistogramBin { series_id, bin_index, .. })
                if series_id == "s39" && *bin_index == N - 1
        ),
        "stacked pick: {hit:?}"
    );
    stacked.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "s39".into(),
                bin_index: N - 1,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(1.0)
            .with_point_radius_extra_px(0.0)
            .with_contour_width_extra_px(0.0),
    );
    let outlined = r
        .export_rgba(
            renderer::ExportSource::chart(&stacked, &series),
            renderer::ExportOptions::panel(2.0),
        )
        .block_on()
        .unwrap();
    assert!(bbox(&outlined, region(&stacked, N - 1, 2.0), is_magenta).is_some());
    assert_eq!(bbox(&outlined, region(&stacked, 0, 2.0), is_magenta), None);

    // Grouped: series 39 is the last bar of its group.
    let grouped = wide_chart(CategoryBarMode::Grouped, (0.0, 2.0));
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&grouped, &series),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        for k in [0, 25, N - 1] {
            let slot = region(&grouped, k, scale);
            let bar = bbox(&img, slot, is_red)
                .unwrap_or_else(|| panic!("{scale}x grouped: no s39 bar in category {k}"));
            let (_, top) = value_span(bar, direction);
            let want = value_px(&grouped, direction, 1.0, scale);
            assert!(
                (top - want).abs() <= 2.0 * scale,
                "{scale}x grouped top {top} want {want}"
            );
            // The group covers 0.95 of the slot, centred: its right edge.
            let width = (slot.2 - slot.0) as f32;
            let right = slot.0 as f32 + width * 0.5 + width * 0.475;
            let (_, high) = across_span(bar, direction);
            assert!(
                (high as f32 + 1.0 - right).abs() <= 2.0 * scale,
                "{scale}x grouped category {k}: right edge {high} want {right}"
            );
            let blue = bbox(&img, slot, is_blue).expect("the s20 bar");
            assert!(across_span(blue, direction).1 < across_span(bar, direction).0);
        }
    }
    let img = r
        .export_rgba(
            renderer::ExportSource::chart(&grouped, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let bar = bbox(&img, region(&grouped, N - 1, 1.0), is_red).unwrap();
    let hit = pick_at(&mut r, &grouped, (bar.0 + bar.2) / 2, (bar.1 + bar.3) / 2);
    assert!(
        matches!(
            &hit,
            Some(renderer::PickedData::HistogramBin { series_id, bin_index, .. })
                if series_id == "s39" && *bin_index == N - 1
        ),
        "grouped pick: {hit:?}"
    );

    // The cost grows with the group; it is measured, never capped.
    let stacked = wide_chart(CategoryBarMode::Stacked, (0.0, 41.0));
    for members in [4, M] {
        let group = &series[..members];
        let _ = r
            .export_rgba(
                renderer::ExportSource::chart(&stacked, group),
                renderer::ExportOptions::panel(1.0),
            )
            .block_on()
            .unwrap();
        let start = std::time::Instant::now();
        let _ = r
            .export_rgba(
                renderer::ExportSource::chart(&stacked, group),
                renderer::ExportOptions::panel(1.0),
            )
            .block_on()
            .unwrap();
        let draw = start.elapsed();
        let id = r
            .register_chart(stacked.config().clone(), group.to_vec())
            .unwrap();
        let request = renderer::GpuPickRequest::new(
            [100.5, 100.5],
            Rect {
                x: 0,
                y: 0,
                width: WIDE,
                height: HEIGHT,
            },
            1.0,
            0.0,
        );
        let start = std::time::Instant::now();
        let _ = test_gpu::block_on(
            r.chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve(),
        )
        .unwrap();
        let pick = start.elapsed();
        eprintln!(
            "stacked group of {members} series over {N} categories: export {draw:?}, pick {pick:?}"
        );
    }
}

/// #442: category bars and range bars on a categorical axis export the
/// same bytes at 1x and 2x after the interactions that used to copy the
/// categories — a hover and a typed pick, a selection stepped forward and
/// back, a title moved and put back, a resize and back — and when the
/// document brings an equal copy of its category list instead of the
/// shared one.
#[test]
fn categorical_frames_are_unchanged_by_interactions_and_shared_categories() {
    const N: usize = 40;
    let one: Vec<f64> = (0..N).map(|k| 1.0 + (k % 7) as f64).collect();
    let two: Vec<f64> = (0..N).map(|k| 0.5 * (k % 3) as f64).collect();
    let mut r = renderer(&one, &two);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let direction = CategoryBarDirection::Vertical;
    let mut ranges = bars("one", BLUE, direction);
    ranges.render_type = DataRenderType::RangeBars(
        renderer::RangeBarSeries::new(BLUE, "two")
            .with_style(flat_style())
            .with_color_by(renderer::data_config::RangeColor::Single)
            .with_labels(Default::default()),
    );
    for series in [vec![bars("one", RED, direction)], vec![ranges]] {
        let mut chart = chart(CategoryBarMode::Grouped, direction, (0.0, 8.0));
        {
            let config = chart.config_mut();
            config.chart_title.visible = true;
            config.bottom_x.categories = Some(
                (0..N)
                    .map(|k| Category::new(format!("c{k}"), format!("C{k}")))
                    .collect(),
            );
            config.picked_data = Some(
                DataSelectionsConfig::new()
                    .with_visible(true)
                    .with_refs(vec![PickedDataRef::HistogramBin {
                        source_id: None,
                        series_id: "one".into(),
                        bin_index: 5,
                        half: None,
                    }])
                    .with_highlight_color(MAGENTA)
                    .with_outline_width_px(2.0)
                    .with_point_radius_extra_px(0.0)
                    .with_contour_width_extra_px(0.0),
            );
        }
        let export = |r: &mut Renderer, config: &renderer::Config| {
            [1.0f32, 2.0].map(|scale| {
                r.export_rgba(
                    renderer::ExportSource::chart(&Chart::new(config.clone()), &series),
                    renderer::ExportOptions::panel(scale),
                )
                .block_on()
                .unwrap()
                .rgba
            })
        };
        let before = export(&mut r, chart.config());
        let id = r
            .register_chart(chart.config().clone(), series.clone())
            .unwrap();
        r.chart_mut(id)
            .unwrap()
            .set_display(Some((WIDTH, HEIGHT)))
            .unwrap();
        let (display, panel, scale) = r.chart(id).unwrap().display_config();
        // The point pick reads the ink an on-screen prepare draws (#498).
        let display = display.into_owned();
        let mut view = r
            .create_chart_view(
                &Chart::new(display.clone()),
                panel,
                renderer::ViewOptions::new().with_display_scale(scale),
            )
            .unwrap();
        r.prepare_registered(&mut [renderer::RegisteredChartDrawItem {
            chart_id: id,
            view: &mut view,
        }])
        .unwrap();
        let area = display.data_area().unwrap().0;
        // The middle of category 20's bar, at value 4 of 0..8: inside the
        // bar (0 to 7) and the range (1 to 7).
        let request = renderer::GpuPickRequest::new(
            [
                area.x as f32 + area.width as f32 * (20.5 / N as f32),
                area.y as f32 + area.height as f32 * 0.5,
            ],
            panel,
            scale,
            2.0,
        );
        r.chart_mut(id)
            .unwrap()
            .pick(request)
            .unwrap()
            .resolve_full_blocking()
            .unwrap();
        let picked = r
            .chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve_full_blocking()
            .unwrap();
        assert!(picked.picked.is_some(), "the pick lands on a bar");
        for dx in [1, -1] {
            let mut config = r.chart(id).unwrap().config().clone();
            assert!(
                config
                    .step_selection(r.chart(id).unwrap().series(), dx, 0, |_| Some(N))
                    .unwrap()
            );
            r.chart_mut(id).unwrap().set_config(config).unwrap();
        }
        for offset in [12.0, -12.0] {
            let mut config = r.chart(id).unwrap().config().clone();
            config.chart_title.offset_x += offset;
            r.chart_mut(id).unwrap().set_config(config).unwrap();
        }
        r.chart_mut(id)
            .unwrap()
            .set_display(Some((WIDTH / 2, HEIGHT / 2)))
            .unwrap();
        r.chart_mut(id)
            .unwrap()
            .set_display(Some((WIDTH, HEIGHT)))
            .unwrap();
        let stored = r.chart(id).unwrap().config().clone();
        assert_eq!(&stored, chart.config());
        assert!(std::sync::Arc::ptr_eq(
            stored.bottom_x.categories.as_ref().unwrap(),
            chart.config().bottom_x.categories.as_ref().unwrap()
        ));
        assert!(export(&mut r, &stored) == before, "after the interactions");
        let mut copied = stored.clone();
        copied.bottom_x.categories = Some(
            stored
                .bottom_x
                .categories
                .as_deref()
                .unwrap()
                .to_vec()
                .into(),
        );
        assert!(export(&mut r, &copied) == before, "with a copied list");
    }
}

// ───── The renderer's stacked fit (#466) ─────
//
// `Chart::auto_fit_layer_union` has no device and fits the statistics bound
// above; the renderer's fits measure the actual per-category stacks on the
// GPU and read back only their two extremes.

/// `chart` over `n` categories on the direction's category axis.
fn chart_over(mode: CategoryBarMode, direction: CategoryBarDirection, n: usize) -> Chart {
    let mut chart = chart(mode, direction, (0.0, 1.0));
    let mut config = chart.config().clone();
    let categories = Some(harness::categories(n).into());
    match direction {
        CategoryBarDirection::Vertical => config.bottom_x.categories = categories,
        CategoryBarDirection::Horizontal => config.left_y.categories = categories,
    }
    *chart.config_mut() = config;
    chart
}

/// The value axis range of `config`.
fn value_range(config: &renderer::Config, direction: CategoryBarDirection) -> (f64, f64) {
    match direction {
        CategoryBarDirection::Vertical => (config.left_y.min, config.left_y.max),
        CategoryBarDirection::Horizontal => (config.bottom_x.min, config.bottom_x.max),
    }
}

/// The value axis ranges the renderer's fits give the series `one` and
/// `two` of `r` over `n` categories, without padding: the candidate fit
/// (`fit_config`, which waits for the readback on native), and the
/// whole-chart fit of a registered chart (`begin_auto_fit_all`, resolved
/// on this thread).
fn renderer_fits(
    r: &mut Renderer,
    mode: CategoryBarMode,
    direction: CategoryBarDirection,
    n: usize,
) -> [(f64, f64); 2] {
    let chart = chart_over(mode, direction, n);
    let series = vec![bars("one", RED, direction), bars("two", BLUE, direction)];
    let candidate = r.fit_config(chart.config(), &series, 0.0).unwrap();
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
    let whole = value_range(r.chart(id).unwrap().config(), direction);
    r.chart_mut(id).unwrap().remove().unwrap();
    [value_range(&candidate, direction), whole]
}

/// The issue's case: A = (100, 1) and B = (1, 100) both stack to 101, and
/// the renderer fits `0..101` in both directions, where the column
/// statistics bound 200.
#[test]
fn a_stacked_fit_reaches_the_tallest_actual_stack() {
    let mut r = renderer(&[100.0, 1.0], &[1.0, 100.0]);
    for direction in DIRECTIONS {
        assert_eq!(
            renderer_fits(&mut r, CategoryBarMode::Stacked, direction, 2),
            [(0.0, 101.0); 2],
            "{direction:?}"
        );
        // The device-less fit keeps the statistics bound.
        let mut chart = chart_over(CategoryBarMode::Stacked, direction, 2);
        let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
        chart
            .auto_fit_layer_union(&r, LayerRef::Base, &series, 0.0)
            .unwrap();
        assert_eq!(value_range(chart.config(), direction), (0.0, 200.0));
    }
    // The fitted chart draws, at 1x and 2x, with the tallest stack's top on
    // the data area's top edge.
    let direction = CategoryBarDirection::Vertical;
    let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
    let config = r
        .fit_config(
            chart_over(CategoryBarMode::Stacked, direction, 2).config(),
            &series,
            0.0,
        )
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&Chart::new(config.clone()), &series),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        assert!(
            harness::count(&img, is_red) > 0 && harness::count(&img, is_blue) > 0,
            "{scale}x"
        );
    }
}

/// Positive and negative peaks in different categories: the range
/// encloses the actual stacks on both sides of zero, inside the bound of
/// the columns' extremes on both sides.
#[test]
fn a_stacked_fit_encloses_both_signs_from_different_categories() {
    // Stacks: a = +30 and -25, b = +1 and -20, c = +41. The bound would be
    // -45..70.
    let mut r = renderer(&[30.0, -20.0, 1.0], &[-25.0, 1.0, 40.0]);
    for direction in DIRECTIONS {
        assert_eq!(
            renderer_fits(&mut r, CategoryBarMode::Stacked, direction, 3),
            [(-25.0, 41.0); 2],
            "{direction:?}"
        );
        assert_eq!(
            value_fit(&r, CategoryBarMode::Stacked, direction),
            (-45.0, 70.0),
            "the bound, {direction:?}"
        );
    }
}

/// Missing cells (NaN) are skipped by the stack, as the draw skips them.
#[test]
fn a_stacked_fit_ignores_missing_cells() {
    let mut r = renderer(&[100.0, f64::NAN, 1.0], &[1.0, 100.0, f64::NAN]);
    for direction in DIRECTIONS {
        assert_eq!(
            renderer_fits(&mut r, CategoryBarMode::Stacked, direction, 3),
            [(0.0, 101.0); 2],
            "{direction:?}"
        );
    }
}

/// Percent stacks keep `0..100` and grouped bars the union of their
/// columns: the renderer's fits give what the statistics give.
#[test]
fn percent_stacks_and_grouped_bars_fit_as_before() {
    let one = [10.0, 25.0, 5.0];
    let two = [20.0, 10.0, 15.0];
    let mut r = renderer(&one, &two);
    for direction in DIRECTIONS {
        for mode in [CategoryBarMode::PercentStacked, CategoryBarMode::Grouped] {
            let statistics = value_fit(&r, mode, direction);
            assert_eq!(
                renderer_fits(&mut r, mode, direction, 3),
                [statistics; 2],
                "{mode:?} {direction:?}"
            );
        }
        assert_eq!(
            value_fit(&r, CategoryBarMode::PercentStacked, direction),
            (0.0, 100.0)
        );
    }
}

/// No count limit (rule 10): a stacked group with more categories than one
/// dispatch dimension holds (65535 workgroups of 64) fits every one, the
/// tallest stack in the last category.
#[test]
fn a_stacked_fit_reads_past_one_dispatch_dimension() {
    let n = 65_535 * 64 + 3;
    let one: Vec<f64> = (0..n).map(|k| (k % 7) as f64).collect();
    let mut two: Vec<f64> = (0..n).map(|k| -((k % 5) as f64)).collect();
    two[n - 1] = 50.0;
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        96 * 1024 * 1024,
    )
    .unwrap();
    r.add_columns(&[
        ("one", &col(one.clone()) as &dyn ColumnSource),
        ("two", &col(two) as &dyn ColumnSource),
    ])
    .unwrap();
    r.add_column("pos", &col((0..n).map(|k| k as f64).collect()))
        .unwrap();
    let direction = CategoryBarDirection::Vertical;
    let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
    let config = r
        .fit_config(
            chart_over(CategoryBarMode::Stacked, direction, 3).config(),
            &series,
            0.0,
        )
        .unwrap();
    // The last category stacks (n - 1) % 7 + 50; the lowest is -4.
    let top = ((n - 1) % 7) as f64 + 50.0;
    assert_eq!(value_range(&config, direction), (-4.0, top));
}

/// Each layer's stacked group fits its own actual stacks (#466): the
/// parent's, an overlay's on its own value axis and a subplot's, through
/// the candidate fit and each layer's whole-chart fit.
#[test]
fn overlays_and_subplots_fit_their_own_stacks() {
    let mut r = renderer(&[100.0, 1.0], &[1.0, 100.0]);
    for (id, values) in [
        ("three", [5.0, -30.0]),
        ("four", [-40.0, 6.0]),
        ("five", [10.0, 50.0]),
        ("six", [45.0, 2.0]),
    ] {
        r.add_column(id, &col(values.to_vec())).unwrap();
    }
    let direction = CategoryBarDirection::Vertical;
    let mut parent = chart_over(CategoryBarMode::Stacked, direction, 2);
    let mut overlay = renderer::OverlayLayer::default();
    overlay.series = vec!["three".into(), "four".into()];
    let mut sub = chart_over(CategoryBarMode::Stacked, direction, 2)
        .config()
        .clone();
    sub.chart_area = ChartArea(Rect {
        x: 0,
        y: HEIGHT,
        width: WIDTH,
        height: HEIGHT,
    });
    let config = parent.config_mut();
    config.overlays.push(overlay);
    config
        .subplots
        .push(renderer::Subplot::new(sub, &["five", "six"]).with_text_scale(Default::default()));
    let series: Vec<SeriesConfig> = ["one", "two", "three", "four", "five", "six"]
        .into_iter()
        .map(|id| bars(id, RED, direction))
        .collect();
    // Overlay stacks: a = +5 and -40, b = +6 and -30. Subplot stacks: 55
    // and 52, where the bound is 95.
    let expected = |config: &renderer::Config| {
        assert_eq!((config.left_y.min, config.left_y.max), (0.0, 101.0));
        let overlay = &config.overlays[0].y_axis;
        assert_eq!((overlay.min, overlay.max), (-40.0, 6.0));
        let sub = &config.subplots[0].config.left_y;
        assert_eq!((sub.min, sub.max), (0.0, 55.0));
    };
    expected(&r.fit_config(parent.config(), &series, 0.0).unwrap());
    let id = r
        .register_chart_as_given(parent.config().clone(), series.clone())
        .unwrap();
    r.ensure_errorbar_extent_engine_blocking().unwrap();
    for layer in [LayerRef::Base, LayerRef::Overlay(0), LayerRef::Subplot(0)] {
        r.chart_mut(id).unwrap().set_active_layer(layer).unwrap();
        let resolved = r
            .chart(id)
            .unwrap()
            .begin_auto_fit_all(0.0)
            .unwrap()
            .resolve_blocking()
            .unwrap();
        r.commit_auto_fit_all(resolved).unwrap();
    }
    let mut fitted = r.chart(id).unwrap().config().clone();
    fitted.set_active_layer(parent.config().active_layer());
    expected(&fitted);
    // The fitted document draws at 1x and 2x.
    for scale in [1.0f32, 2.0] {
        r.export_rgba(
            renderer::ExportSource::chart(&Chart::new(fitted.clone()), &series),
            renderer::ExportOptions::document(scale),
        )
        .block_on()
        .unwrap();
    }
}

/// The stripes a row of `img` crosses inside `bar` (export pixels): runs of
/// pixels whose summed channels differ from the bar's most common colour by
/// more than `threshold`.
fn stripes(img: &RasterImage, bar: (u32, u32, u32, u32), threshold: i32) -> usize {
    let y = (bar.1 + bar.3) / 2;
    let row: Vec<i32> = (bar.0 + 2..bar.2.saturating_sub(1))
        .map(|x| pixel(img, x, y)[..3].iter().map(|&c| i32::from(c)).sum())
        .collect();
    let mut counts = std::collections::BTreeMap::<i32, usize>::new();
    for &v in &row {
        *counts.entry(v).or_default() += 1;
    }
    let base = counts
        .iter()
        .max_by_key(|(_, n)| **n)
        .map(|(v, _)| *v)
        .unwrap();
    let mut runs = 0;
    let mut inside = false;
    for &v in &row {
        let marked = (v - base).abs() > threshold;
        if marked && !inside {
            runs += 1;
        }
        inside = marked;
    }
    runs
}

/// Hatched bars (#790): the stripes keep their spacing in logical pixels at
/// every export scale, so a 2x export shows as many stripes as the screen,
/// and a black fill shows them too.
#[test]
fn hatch_stripes_keep_their_spacing_at_every_scale_and_show_on_black() {
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Horizontal;
    let chart = chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
    let black = Color::rgb(0.0, 0.0, 0.0);
    for color in [RED, black] {
        let mut series = [bars("one", color, direction)];
        let DataRenderType::CategoryBars(CategoryBarSeries { style, .. }) =
            &mut series[0].render_type
        else {
            unreachable!()
        };
        style.material = Material::Hatch;
        style.texture_strength = 1.0;
        let mut counts = Vec::new();
        for scale in [1.0f32, 2.0, 3.0] {
            let img = r
                .export_rgba(
                    renderer::ExportSource::chart(&chart, &series),
                    renderer::ExportOptions::panel(scale),
                )
                .block_on()
                .unwrap();
            // Category b's bar (value 20): the long one.
            let region = slot(&chart, direction, 1, scale);
            let bar = bbox(&img, region, |p| p[3] == 255 && p[..3] != [255, 255, 255])
                .expect("the hatched bar");
            counts.push(stripes(&img, bar, 24));
        }
        assert!(
            counts[0] >= 8,
            "{color:?}: the hatch shows stripes at 1x: {counts:?}"
        );
        for &n in &counts[1..] {
            assert!(
                n.abs_diff(counts[0]) <= 1,
                "{color:?}: stripes at 1x, 2x and 3x: {counts:?}"
            );
        }
    }
}

/// The rows a category bar series highlights (#651) are outlined as picked
/// rows are, in every mode and direction, at 1x and 2x.
#[test]
fn highlighted_rows_outline_as_picked_rows() {
    let mut r = renderer(&ONE, &TWO);
    for mode in [CategoryBarMode::Grouped, CategoryBarMode::Stacked] {
        for direction in DIRECTIONS {
            let chart = chart(mode, direction, (0.0, 40.0));
            let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
            harness::assert_highlight_draws_as_picked(
                &mut r,
                &chart,
                &series,
                "two",
                &[2, 0],
                harness::RowRefs::Bins,
            );
            // Dimmed (#1040): the highlighted rows redraw as the body draws them.
            harness::assert_dim_redraws_rows(
                &mut r,
                &chart,
                &series,
                "two",
                &(0..64).collect::<Vec<u32>>(),
                &[2, 0],
            );
        }
    }
}

/// The bar of category b (value 20) at `scale`, and its stripe count across
/// its middle row (#790).
fn patterned_bar(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    direction: CategoryBarDirection,
    scale: f32,
) -> (RasterImage, (u32, u32, u32, u32)) {
    let img = r
        .export_rgba(
            renderer::ExportSource::chart(chart, series),
            renderer::ExportOptions::panel(scale),
        )
        .block_on()
        .unwrap();
    let region = slot(chart, direction, 1, scale);
    let bar = bbox(&img, region, |p| p[3] == 255 && p[..3] != [255, 255, 255])
        .expect("the patterned bar");
    (img, bar)
}

/// A fill pattern (#790) keeps its spacing in logical pixels at 1x, 2x and
/// 3x, shows on a black fill, draws in its own colour when it has one,
/// and comes from a per-bar override's style; without a pattern the bar is
/// one flat colour.
#[test]
fn fill_patterns_keep_their_spacing_and_colour() {
    use renderer::{FillPattern, FillPatternKind};
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Horizontal;
    let chart = chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
    let black = Color::rgb(0.0, 0.0, 0.0);
    let with = |color: Color, pattern: Option<FillPattern>| {
        let mut series = [bars("one", color, direction)];
        let DataRenderType::CategoryBars(CategoryBarSeries { style, .. }) =
            &mut series[0].render_type
        else {
            unreachable!()
        };
        style.pattern = pattern;
        series
    };
    // No pattern: one colour across the bar.
    // (A plain bar may cross a grid line or two.)
    let (img, bar) = patterned_bar(&mut r, &chart, &with(RED, None), direction, 1.0);
    let plain = stripes(&img, bar, 24);
    assert!(plain <= 2, "a plain bar has no pattern: {plain}");
    for color in [RED, black] {
        // Vertical lines cross the horizontal bar's middle row.
        let series = with(
            color,
            Some(FillPattern::new(FillPatternKind::Vertical).with_spacing(6.0)),
        );
        let mut counts = Vec::new();
        for scale in [1.0f32, 2.0, 3.0] {
            let (img, bar) = patterned_bar(&mut r, &chart, &series, direction, scale);
            harness::save_png(
                &format!("fill_pattern_vertical_{}_{scale}x", counts.len()),
                &img,
            );
            counts.push(stripes(&img, bar, 24));
        }
        assert!(counts[0] >= plain + 8, "{color:?}: lines at 1x: {counts:?}");
        for &n in &counts[1..] {
            assert!(
                n.abs_diff(counts[0]) <= 1,
                "{color:?}: lines at 1x, 2x and 3x: {counts:?}"
            );
        }
    }
    // A coloured pattern draws its colour.
    let green = Color::rgb(0.0, 0.8, 0.0);
    let series = with(
        RED,
        Some(
            FillPattern::new(FillPatternKind::Cross)
                .with_spacing(6.0)
                .with_line_width(2.0)
                .with_color(Some(green)),
        ),
    );
    let (img, bar) = patterned_bar(&mut r, &chart, &series, direction, 2.0);
    harness::save_png("fill_pattern_cross_green_2x", &img);
    let greens = (bar.0 + 2..bar.2 - 2)
        .flat_map(|x| (bar.1 + 2..bar.3 - 2).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let p = pixel(&img, x, y);
            p[1] > 150 && p[0] < 60
        })
        .count();
    assert!(greens > 50, "the cross pattern draws green: {greens} px");
    // A per-bar override's style carries its own pattern.
    let mut series = with(RED, None);
    let DataRenderType::CategoryBars(CategoryBarSeries {
        overrides, style, ..
    }) = &mut series[0].render_type
    else {
        unreachable!()
    };
    let patterned = style.clone().with_pattern(Some(
        FillPattern::new(FillPatternKind::Vertical).with_spacing(6.0),
    ));
    let mut item = CategoryBarOverride::new(CategoryBarTarget::new("b", "one"));
    item.style = Some(patterned);
    *overrides = Some(vec![item]);
    let (img, bar) = patterned_bar(&mut r, &chart, &series, direction, 1.0);
    assert!(
        stripes(&img, bar, 24) >= plain + 8,
        "the override's pattern shows"
    );
}

/// A patterned series' legend swatch draws the pattern (#790): the swatch
/// of red bars with a green cross pattern shows green in the legend at 1x
/// and 2x, and a plain swatch shows none.
#[test]
fn legend_swatches_draw_the_fill_pattern() {
    use renderer::config::{append_legend_entry, series_symbol_segments};
    use renderer::{FillPattern, FillPatternKind};
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Vertical;
    let green = Color::rgb(0.0, 0.8, 0.0);
    // Green pixels of the whole export, with the legend shown and hidden:
    // the difference is the swatch's.
    let legend_greens = |r: &mut Renderer, pattern: Option<FillPattern>, scale: f32| {
        let mut series = [bars("one", RED, direction)];
        let DataRenderType::CategoryBars(CategoryBarSeries { style, .. }) =
            &mut series[0].render_type
        else {
            unreachable!()
        };
        style.pattern = pattern;
        let mut shown = None;
        let mut counts = [0usize; 2];
        for (k, visible) in [true, false].into_iter().enumerate() {
            let mut config = chart(CategoryBarMode::Grouped, direction, (0.0, 25.0))
                .config()
                .clone();
            config.legend.visible = visible;
            config.legend.content.segments.clear();
            append_legend_entry(
                &mut config.legend.content,
                series_symbol_segments(&series[0], None),
                "patterned",
            );
            let chart = Chart::new(config);
            let img = r
                .export_rgba(
                    renderer::ExportSource::chart(&chart, &series),
                    renderer::ExportOptions::panel(scale),
                )
                .block_on()
                .unwrap();
            counts[k] = harness::count(&img, |p| p[1] > 100 && p[1] > p[0]);
            if visible {
                shown = Some(img);
            }
        }
        (shown.unwrap(), counts[0].saturating_sub(counts[1]))
    };
    let (_, plain) = legend_greens(&mut r, None, 1.0);
    assert_eq!(plain, 0, "a plain swatch has no pattern");
    let pattern = FillPattern::new(FillPatternKind::Cross)
        .with_line_width(2.0)
        .with_color(Some(green));
    for scale in [1.0f32, 2.0] {
        let (img, greens) = legend_greens(&mut r, Some(pattern), scale);
        harness::save_png(&format!("fill_pattern_legend_{scale}x"), &img);
        assert!(
            greens >= (4.0 * scale * scale) as usize,
            "the swatch draws its pattern at {scale}x: {greens} px"
        );
    }
}

/// A fill pattern (#790) changes no coverage: a pick over the pattern's
/// lines and between them names the same bar as without a pattern, and the
/// picked highlight outlines the patterned bar.
#[test]
fn fill_patterns_change_no_pick() {
    use renderer::{FillPattern, FillPatternKind};
    let mut r = renderer(&ONE, &TWO);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let direction = CategoryBarDirection::Vertical;
    let mut chart = chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
    let plain = [bars("one", RED, direction)];
    let mut patterned = plain.clone();
    let DataRenderType::CategoryBars(CategoryBarSeries { style, .. }) =
        &mut patterned[0].render_type
    else {
        unreachable!()
    };
    style.pattern = Some(
        FillPattern::new(FillPatternKind::Vertical)
            .with_spacing(4.0)
            .with_line_width(2.0)
            .with_color(Some(BLUE)),
    );
    let img = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &plain),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let bar = bbox(&img, slot(&chart, direction, 1, 1.0), is_red).unwrap();
    let picks = |r: &mut Renderer, series: &[SeriesConfig]| {
        let id = r
            .register_chart(chart.config().clone(), series.to_vec())
            .unwrap();
        let y = (bar.1 + bar.3) / 2;
        let hits: Vec<_> = (bar.0..=bar.2)
            .map(|x| {
                let request = renderer::GpuPickRequest::new(
                    [x as f32 + 0.5, y as f32 + 0.5],
                    Rect {
                        x: 0,
                        y: 0,
                        width: WIDTH,
                        height: HEIGHT,
                    },
                    1.0,
                    0.0,
                );
                test_gpu::block_on(
                    r.chart_mut(id)
                        .unwrap()
                        .pick_data(request)
                        .unwrap()
                        .resolve(),
                )
                .unwrap()
            })
            .collect();
        hits
    };
    let without = picks(&mut r, &plain);
    let with = picks(&mut r, &patterned);
    assert!(
        without.iter().any(|h| h.is_some()),
        "the row crosses the bar"
    );
    assert_eq!(with, without, "the pattern moves no pick");
    chart.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "one".into(),
                bin_index: 1,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0)
            .with_point_radius_extra_px(0.0)
            .with_contour_width_extra_px(0.0),
    );
    let outlined = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &patterned),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let ring = bbox(&outlined, slot(&chart, direction, 1, 1.0), is_magenta)
        .expect("the patterned bar is outlined");
    assert!(
        ring.0 <= bar.0 + 1 && ring.2 + 1 >= bar.2,
        "{ring:?} around {bar:?}"
    );
}

/// Export `series` of `chart` at `scale`.
fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::panel(scale),
    )
    .block_on()
    .unwrap()
}

/// #826: bars start from the group's baseline, up or down; a stack stacks
/// away from it; superimposed bars share the whole slot, later series in
/// front, and the front bar wins the pick; the fit takes the baseline in.
#[test]
fn bars_start_from_the_baseline_and_superimpose_in_series_order() {
    let mut r = renderer(&ONE, &TWO);
    for direction in DIRECTIONS {
        let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
        for scale in [1.0f32, 2.0] {
            // Grouped from 8: up to 10 and 20, down to 5.
            let mut grouped = chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
            grouped.config_mut().bar_groups_mut().baseline = Some(8.0);
            let img = export(&mut r, &grouped, &series, scale);
            let slack = 2.0 * scale;
            for k in 0..3 {
                let case = format!("grouped {direction:?} {scale}x category {k}");
                let region = slot(&grouped, direction, k, scale);
                for (pred, value) in [(is_red as fn(&[u8]) -> bool, ONE[k]), (is_blue, TWO[k])] {
                    let (a, b) = value_span(bbox(&img, region, pred).expect(&case), direction);
                    let (from, to) = (
                        value_px(&grouped, direction, 8.0, scale),
                        value_px(&grouped, direction, value, scale),
                    );
                    assert!(
                        (a.min(b) - from.min(to)).abs() <= slack
                            && (a.max(b) - from.max(to)).abs() <= slack,
                        "{case}: {a}..{b}, expected {from}..{to}"
                    );
                }
            }
            // Stacked from 5: one 5..5+ONE, two on top.
            let mut stacked = chart(CategoryBarMode::Stacked, direction, (0.0, 45.0));
            stacked.config_mut().bar_groups_mut().baseline = Some(5.0);
            let img = export(&mut r, &stacked, &series, scale);
            for k in 0..3 {
                let case = format!("stacked {direction:?} {scale}x category {k}");
                let region = slot(&stacked, direction, k, scale);
                for (pred, from, to) in [
                    (is_red as fn(&[u8]) -> bool, 5.0, 5.0 + ONE[k]),
                    (is_blue, 5.0 + ONE[k], 5.0 + ONE[k] + TWO[k]),
                ] {
                    let (a, b) = value_span(bbox(&img, region, pred).expect(&case), direction);
                    let (from, to) = (
                        value_px(&stacked, direction, from, scale),
                        value_px(&stacked, direction, to, scale),
                    );
                    assert!(
                        (a - from).abs() <= slack && (b - to).abs() <= slack,
                        "{case}: {a}..{b}, expected {from}..{to}"
                    );
                }
            }
            // Superimposed: one column, blue in front. In a, blue (20)
            // hides red (10); in b, red shows past blue (10) up to 20.
            let sup = chart(CategoryBarMode::Superimposed, direction, (0.0, 25.0));
            let img = export(&mut r, &sup, &series, scale);
            let case = format!("superimposed {direction:?} {scale}x");
            assert_eq!(
                bbox(&img, slot(&sup, direction, 0, scale), is_red),
                None,
                "{case}"
            );
            let region = slot(&sup, direction, 1, scale);
            let red = bbox(&img, region, is_red).expect(&case);
            let blue = bbox(&img, region, is_blue).expect(&case);
            let (ra, rb) = (across_span(red, direction), across_span(blue, direction));
            assert!(
                ra.0.abs_diff(rb.0) <= 1 && ra.1.abs_diff(rb.1) <= 1,
                "{case}: {ra:?} {rb:?}"
            );
            let (_, red_end) = value_span(red, direction);
            let want = value_px(&sup, direction, 20.0, scale);
            assert!(
                (red_end - want).abs() <= slack,
                "{case}: {red_end} vs {want}"
            );
        }
    }
    // The fit takes the baseline in as it takes in 0.
    let fit = |mode, baseline| {
        let mut c = chart(mode, CategoryBarDirection::Vertical, (0.0, 1.0));
        c.config_mut().bar_groups_mut().baseline = Some(baseline);
        let series = [
            bars("one", RED, CategoryBarDirection::Vertical),
            bars("two", BLUE, CategoryBarDirection::Vertical),
        ];
        c.auto_fit_layer_union(&r, LayerRef::Base, &series, 0.0)
            .unwrap();
        (c.config().left_y.min, c.config().left_y.max)
    };
    let (min, max) = fit(CategoryBarMode::Grouped, 30.0);
    assert!(min <= 5.0 && max >= 30.0, "grouped {min}..{max}");
    // The stacked fit is the one without a baseline, moved by it.
    let (min, max) = fit(CategoryBarMode::Stacked, 0.0);
    assert_eq!(fit(CategoryBarMode::Stacked, 5.0), (min + 5.0, max + 5.0));
    let (min, max) = fit(CategoryBarMode::Superimposed, -3.0);
    assert!(min <= -3.0 && max >= 20.0, "superimposed {min}..{max}");
}

/// #826: where superimposed bars overlap, the pick names the series drawn
/// in front, the later one.
#[test]
fn the_front_superimposed_bar_wins_the_pick() {
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Vertical;
    let chart = chart(CategoryBarMode::Superimposed, direction, (0.0, 25.0));
    let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
    let img = export(&mut r, &chart, &series, 1.0);
    let blue = bbox(&img, slot(&chart, direction, 1, 1.0), is_blue).unwrap();
    let red = bbox(&img, slot(&chart, direction, 1, 1.0), is_red).unwrap();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.to_vec())
        .unwrap();
    let mut pick = |x: u32, y: u32| {
        let request = renderer::GpuPickRequest::new(
            [x as f32 + 0.5, y as f32 + 0.5],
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
            Some(renderer::PickedData::HistogramBin { series_id, .. }) => Some(series_id),
            _ => None,
        }
    };
    let x = (blue.0 + blue.2) / 2;
    // Inside both bars: the front one.
    assert_eq!(pick(x, blue.3 - 2).as_deref(), Some("two"));
    // Above blue, inside red alone.
    assert_eq!(pick(x, red.1 + 2).as_deref(), Some("one"));
}

/// #826: a gap given as a share of a bar's slot keeps the bars' look at any
/// plot size, where the pixel gap does not.
#[test]
fn a_gap_fraction_keeps_its_share_at_any_size() {
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Vertical;
    let series = [bars("one", RED, direction), bars("two", BLUE, direction)];
    let ratio = |r: &mut Renderer, width: u32, fraction: Option<f32>| {
        let mut c = chart(CategoryBarMode::Grouped, direction, (0.0, 25.0));
        c.config_mut().chart_area = ChartArea(Rect {
            x: 0,
            y: 0,
            width,
            height: HEIGHT,
        });
        c.config_mut().bar_groups_mut().bar_gap_fraction = fraction;
        let img = export(r, &c, &series, 1.0);
        let da = c.config().data_area().unwrap();
        let region = (da.x, da.y, da.x + da.width / 3, da.y + da.height);
        let red = bbox(&img, region, is_red).unwrap();
        let blue = bbox(&img, region, is_blue).unwrap();
        let gap = (blue.0 - red.2 - 1) as f32;
        gap / (red.2 - red.0 + 1) as f32
    };
    let (small, large) = (
        ratio(&mut r, 360, Some(0.25)),
        ratio(&mut r, 960, Some(0.25)),
    );
    assert!((small - large).abs() < 0.05, "{small} vs {large}");
    // gap = 0.25 of a bar's slot: gap / bar = 0.25 / (1 - 0.125).
    assert!((large - 0.25 / 0.875).abs() < 0.03, "{large}");
    let (small, large) = (ratio(&mut r, 360, None), ratio(&mut r, 960, None));
    assert!(small > large + 0.05, "the pixel gap: {small} vs {large}");
}

/// #826: the baseline, the gap fraction and the superimposed mode round
/// trip through JSON, and are omitted while unset, so older documents read
/// and save unchanged.
#[test]
fn baselines_and_gap_fractions_round_trip() {
    let off = BarGroups::new();
    let json = serde_json::to_value(off).unwrap();
    assert!(
        json.get("baseline").is_none() && json.get("bar_gap_fraction").is_none(),
        "{json}"
    );
    let on = BarGroups::new()
        .with_mode(CategoryBarMode::Superimposed)
        .with_baseline(Some(100.0))
        .with_bar_gap_fraction(Some(0.2));
    let text = serde_json::to_string(&on).unwrap();
    assert!(
        text.contains("\"Superimposed\"") && text.contains("\"baseline\":100.0"),
        "{text}"
    );
    assert_eq!(serde_json::from_str::<BarGroups>(&text).unwrap(), on);
    let released: BarGroups = serde_json::from_str(
        r#"{"mode":"Grouped","direction":"Vertical","group_width":0.7,"bar_gap":3.0}"#,
    )
    .unwrap();
    assert_eq!(released, off);
}

/// #823: a translucent fill keeps its alpha; where an opaque outline
/// overlaps its own fill the ring is the outline once; and two translucent
/// segments of a stack meet with no doubled seam. At 1x and 2x.
#[test]
fn translucent_fills_blend_once() {
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Vertical;
    let half_red = Color::new(1.0, 0.0, 0.0, 0.5);
    let half_blue = Color::new(0.0, 0.0, 1.0, 0.5);
    let translucent = |id: &str, color: Color, outline: bool| {
        let mut s = bars(id, color, direction);
        if let DataRenderType::CategoryBars(b) = &mut s.render_type {
            b.style = flat_style()
                .with_outline(outline)
                .with_outline_width(3.0)
                .with_outline_color(Color::new(1.0, 0.0, 0.0, 1.0));
        }
        s
    };
    for scale in [1.0f32, 2.0] {
        // A stack of two half-transparent segments over white.
        let chart = chart(CategoryBarMode::Stacked, direction, (0.0, 40.0));
        let series = [
            translucent("one", half_red, false),
            translucent("two", half_blue, false),
        ];
        let img = export(&mut r, &chart, &series, scale);
        let region = slot(&chart, direction, 0, scale);
        let cx = (region.0 + region.2) / 2;
        let y_of = |v: f64| value_px(&chart, direction, v, scale).round() as u32;
        let red_mid = pixel(&img, cx, y_of(ONE[0] * 0.5));
        let blue_mid = pixel(&img, cx, y_of(ONE[0] + TWO[0] * 0.5));
        // The panel export is transparent: straight colour at the fill's
        // alpha.
        let near = |p: &[u8], want: [u8; 4]| p.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 3);
        assert!(near(red_mid, [255, 0, 0, 128]), "{scale}x red {red_mid:?}");
        assert!(
            near(blue_mid, [0, 0, 255, 128]),
            "{scale}x blue {blue_mid:?}"
        );
        // Across the shared edge each pixel belongs to one segment: its
        // alpha stays the fill's, with no doubled seam.
        let seam = y_of(ONE[0]);
        for y in seam.saturating_sub(2)..=seam + 2 {
            let p = pixel(&img, cx, y);
            assert!(p[3].abs_diff(128) <= 3, "{scale}x seam row {y}: {p:?}");
        }
        // An opaque outline of the fill's own hue over a translucent fill:
        // the ring is the outline, the inside the blended fill.
        let grouped = chart_with_outline(&mut r, scale, &[translucent("one", half_red, true)]);
        let (img, chart) = grouped;
        let region = slot(&chart, direction, 1, scale);
        let red = bbox(&img, region, |p| p[0] > 200 && p[3] > 100).expect("bar");
        let inside = pixel(&img, (red.0 + red.2) / 2, (red.1 + red.3) / 2);
        assert!(near(inside, [255, 0, 0, 128]), "{scale}x inside {inside:?}");
        // The ring is the opaque outline once, not the outline over a
        // second coat of fill.
        let ring = pixel(&img, red.0 + (scale as u32), (red.1 + red.3) / 2);
        assert!(near(ring, [255, 0, 0, 255]), "{scale}x ring {ring:?}");
    }
}

/// A grouped chart of `series` exported at `scale`, with the chart.
fn chart_with_outline(
    r: &mut Renderer,
    scale: f32,
    series: &[SeriesConfig],
) -> (RasterImage, Chart) {
    let chart = chart(
        CategoryBarMode::Grouped,
        CategoryBarDirection::Vertical,
        (0.0, 25.0),
    );
    (export(r, &chart, series, scale), chart)
}

/// A picked bar's outline is as wide in logical pixels in a 2x export as
/// at 1x.
#[test]
fn the_bar_highlight_keeps_its_width_at_2x() {
    let mut r = renderer(&ONE, &TWO);
    let direction = CategoryBarDirection::Vertical;
    harness::check_highlight_scales(
        "category bars",
        &mut r,
        chart(CategoryBarMode::Grouped, direction, (0.0, 40.0)).config(),
        &bars("two", BLUE, direction),
        &[bars("one", RED, direction)],
        PickedDataRef::HistogramBin {
            source_id: None,
            series_id: "two".into(),
            bin_index: 1,
            half: None,
        },
        None,
    );
}

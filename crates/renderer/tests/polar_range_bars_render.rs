//! Range bars on polar axes (#666): annular sectors through the public
//! renderer API. Horizontal bars run along the angle in radial slots (a
//! Circos track's intervals), vertical ones along the radius in angular
//! slots; each sector stands where its ends and slot put it at 1x and 2x,
//! picks as its row, is ringed when picked, and the parts with no polar
//! form are refused. A million intervals draw.
#![cfg(feature = "bar")]
use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{BLUE, MAGENTA, RED, col, flat_style, is_blue, is_magenta, is_red, pixel};
use test_gpu::shared_device;

use renderer::config::Category;
use renderer::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarLabels, CategoryBarMode, CategoryBarSeriesLabels,
    RangeColor, RangeWhiskers,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, Config, DataRenderType, DataSelectionsConfig, PickedDataRef, PolarOptions,
    RangeBarSeries, RasterImage, Renderer, RendererDevice, SeriesConfig,
};

const SIDE: u32 = 400;

/// Two horizontal intervals at radial positions 1 and 2 (angle values in
/// degrees, the second one crossing the zero angle), and the same rows
/// read as vertical bars over categories 0 and 1 (radius values 20..60
/// and 50..90).
fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init");
    r.add_column("lane", &col(vec![1.0, 2.0])).unwrap();
    r.add_column("from", &col(vec![30.0, 300.0])).unwrap();
    r.add_column("to", &col(vec![120.0, 400.0])).unwrap();
    r.add_column("cat", &col(vec![0.0, 1.0])).unwrap();
    r.add_column("low", &col(vec![20.0, 50.0])).unwrap();
    r.add_column("high", &col(vec![60.0, 90.0])).unwrap();
    r
}

fn bars(id: &str, position: &str, end: &str, start: &str, slot: Option<f64>) -> SeriesConfig {
    SeriesConfig::new(
        id,
        position,
        end,
        DataRenderType::RangeBars(
            RangeBarSeries::new(RED, start)
                .with_style(flat_style())
                .with_color_by(RangeColor::ByRow {
                    colors: vec![RED, BLUE],
                })
                .with_slot_width(slot),
        ),
    )
}

/// A polar chart with a hole, no decorations: horizontal intervals on a
/// 0..360 angle over radial positions 0.5..2.5, or vertical bars over two
/// angle categories and a 0..100 radius.
fn chart(direction: CategoryBarDirection) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: SIDE,
        height: SIDE,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = renderer::config::TickVisibility::None;
        axis.major_tick_length = 0.0;
    }
    config.set_polar(Some(
        PolarOptions::default()
            .with_zero_angle_degrees(90.0)
            .with_clockwise(true)
            .with_inner_radius_fraction(0.2),
    ));
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Grouped)
            .with_direction(direction)
            .with_group_width(0.8)
            .with_bar_gap(0.0),
    ));
    match direction {
        CategoryBarDirection::Horizontal => {
            config.bottom_x.min = 0.0;
            config.bottom_x.max = 360.0;
            config.left_y.min = 0.5;
            config.left_y.max = 2.5;
        }
        CategoryBarDirection::Vertical => {
            config.bottom_x.categories =
                Some(vec![Category::new("a", "A"), Category::new("b", "B")].into());
            config.left_y.min = 0.0;
            config.left_y.max = 100.0;
        }
    }
    Chart::new(config)
}

fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::document(scale),
    )
    .block_on()
    .unwrap()
}

/// The chart-area pixel of angle value `angle` at radius value `radius`.
fn at(config: &Config, angle: f64, radius: f64) -> [f32; 2] {
    let g = config.polar_geometry().unwrap();
    let a = config.polar_angle_map().unwrap().screen_angle(angle);
    let t = ((radius - config.left_y.min) / (config.left_y.max - config.left_y.min)) as f32;
    let r = g.inner_radius + (g.radius - g.inner_radius) * t;
    [
        g.center[0] + r * a.cos() as f32,
        g.center[1] - r * a.sin() as f32,
    ]
}

fn probe(img: &RasterImage, p: [f32; 2], scale: f32) -> Vec<u8> {
    pixel(img, (p[0] * scale) as u32, (p[1] * scale) as u32).to_vec()
}

/// Horizontal range bars are annular sectors between their ends along the
/// angle, in their radial slots: each colour fills its interval's middle
/// and ends inside it, and nothing lies past the ends or across the slot
/// at 1x and 2x; the interval past 360 wraps over the zero angle.
#[test]
fn horizontal_bars_are_sectors_along_the_angle_at_1x_and_2x() {
    let mut r = renderer();
    let chart = chart(CategoryBarDirection::Horizontal);
    let series = [bars("tracks", "lane", "to", "from", Some(1.0))];
    let config = chart.config().clone();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save_png(&format!("polar_range_bars_h_{scale}x"), &img);
        assert_eq!(img.rgba, export(&mut r, &chart, &series, scale).rgba);
        for angle in [34.0, 75.0, 116.0] {
            assert!(
                is_red(&probe(&img, at(&config, angle, 1.0), scale)),
                "{angle} at {scale}x"
            );
            // The slot covers 0.8 of a lane: 0.62..1.38 stays red.
            assert!(is_red(&probe(&img, at(&config, angle, 1.32), scale)));
        }
        for angle in [26.0, 124.0, 200.0] {
            let p = probe(&img, at(&config, angle, 1.0), scale);
            assert!(!is_red(&p) && !is_blue(&p), "{angle} at {scale}x: {p:?}");
        }
        assert!(!is_red(&probe(&img, at(&config, 75.0, 1.45), scale)));
        for angle in [305.0, 359.0, 5.0, 35.0] {
            assert!(
                is_blue(&probe(&img, at(&config, angle, 2.0), scale)),
                "{angle} at {scale}x"
            );
        }
        for angle in [295.0, 45.0] {
            assert!(!is_blue(&probe(&img, at(&config, angle, 2.0), scale)));
        }
    }
}

/// Vertical range bars are sectors along the radius in their category's
/// angular slot, from the start to the end value.
#[test]
fn vertical_bars_are_sectors_along_the_radius() {
    let mut r = renderer();
    let chart = chart(CategoryBarDirection::Vertical);
    let series = [bars("ranges", "cat", "high", "low", None)];
    let config = chart.config().clone();
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save_png(&format!("polar_range_bars_v_{scale}x"), &img);
        // Category `c`'s slot is centred on angle value `c`.
        assert!(is_red(&probe(&img, at(&config, 0.0, 40.0), scale)));
        assert!(is_red(&probe(&img, at(&config, 0.3, 23.0), scale)));
        assert!(!is_red(&probe(&img, at(&config, 0.0, 15.0), scale)));
        assert!(!is_red(&probe(&img, at(&config, 0.0, 66.0), scale)));
        assert!(is_blue(&probe(&img, at(&config, 1.0, 70.0), scale)));
        assert!(!is_blue(&probe(&img, at(&config, 1.0, 45.0), scale)));
        // Outside the 0.8 group width, between the slots.
        for edge in [0.47, -0.47] {
            let p = probe(&img, at(&config, edge, 40.0), scale);
            assert!(!is_red(&p) && !is_blue(&p), "{edge} at {scale}x");
        }
    }
}

/// A sector picks as its row, the picked sector is ringed round its own
/// pixels, and empty space picks nothing.
#[test]
fn a_sector_picks_its_row_and_is_ringed() {
    let mut r = renderer();
    let mut chart = chart(CategoryBarDirection::Horizontal);
    let series = vec![bars("tracks", "lane", "to", "from", Some(1.0))];
    let config = chart.config().clone();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.clone()).unwrap();
    let pick = |r: &mut Renderer, p: [f32; 2]| {
        let request = renderer::GpuPickRequest::new(p, config.document_area(), 1.0, 0.0);
        harness::show_for_pick(r, id, &request);
        match test_gpu::block_on(
            r.chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve(),
        )
        .unwrap()
        {
            Some(renderer::PickedData::HistogramBin {
                series_id,
                bin_index,
                ..
            }) => Some((series_id, bin_index)),
            None => None,
            Some(other) => panic!("picked {other:?}"),
        }
    };
    assert_eq!(
        pick(&mut r, at(&config, 75.0, 1.0)),
        Some(("tracks".into(), 0))
    );
    assert_eq!(
        pick(&mut r, at(&config, 350.0, 2.1)),
        Some(("tracks".into(), 1))
    );
    assert_eq!(pick(&mut r, at(&config, 200.0, 1.0)), None);
    // The ring of the picked sector traces its pixels.
    for scale in [1.0f32, 2.0] {
        chart.config_mut().picked_data = None;
        let plain = export(&mut r, &chart, &series, scale);
        let full = (0, 0, plain.width, plain.height);
        let body = harness::bbox(&plain, full, is_red).expect("row 0");
        chart.config_mut().picked_data = Some(
            DataSelectionsConfig::new()
                .with_visible(true)
                .with_refs(vec![PickedDataRef::HistogramBin {
                    source_id: None,
                    series_id: "tracks".into(),
                    bin_index: 0,
                    half: None,
                }])
                .with_highlight_color(MAGENTA)
                .with_outline_width_px(3.0)
                .with_point_radius_extra_px(0.0)
                .with_contour_width_extra_px(0.0),
        );
        let ringed = export(&mut r, &chart, &series, scale);
        harness::save_png(&format!("polar_range_bars_ring_{scale}x"), &ringed);
        let ring = harness::bbox(&ringed, full, is_magenta).expect("the sector is ringed");
        for (a, b) in [
            (ring.0, body.0),
            (ring.1, body.1),
            (ring.2, body.2),
            (ring.3, body.3),
        ] {
            assert!(a.abs_diff(b) <= 1, "{scale}x: ring {ring:?} body {body:?}");
        }
    }
}

/// The sectors a row set highlights (#651) are ringed exactly as the same
/// rows picked, at 1x and 2x, along the angle and along the radius.
#[test]
fn highlighted_sectors_ring_as_picked_ones() {
    let mut r = renderer();
    for (direction, series) in [
        (
            CategoryBarDirection::Horizontal,
            bars("tracks", "lane", "to", "from", Some(1.0)),
        ),
        (
            CategoryBarDirection::Vertical,
            bars("tracks", "cat", "high", "low", None),
        ),
    ] {
        harness::assert_highlight_draws_as_picked(
            &mut r,
            &chart(direction),
            std::slice::from_ref(&series),
            "tracks",
            &[1, 0],
            harness::RowRefs::Bins,
        );
        // Dimmed (#1040): the highlighted rows redraw as the body draws them.
        harness::assert_dim_redraws_rows(
            &mut r,
            &chart(direction),
            &[series],
            "tracks",
            &(0..64).collect::<Vec<u32>>(),
            &[1],
        );
    }
}

/// Whiskers, connectors, progress and labelled bars have no polar form and
/// are refused with `PolarRangeBars`; the body alone is accepted.
#[test]
fn polar_range_bar_parts_are_refused() {
    let chart = chart(CategoryBarDirection::Horizontal);
    let plain = bars("tracks", "lane", "to", "from", Some(1.0));
    assert!(
        chart
            .config()
            .validate_series(std::slice::from_ref(&plain))
            .is_ok()
    );
    let mut whiskered = plain.clone();
    if let DataRenderType::RangeBars(b) = &mut whiskered.render_type {
        b.whiskers = Some(RangeWhiskers::new("low", "high", 2.0));
    }
    let mut labelled = plain.clone();
    if let DataRenderType::RangeBars(b) = &mut labelled.render_type {
        b.labels = CategoryBarSeriesLabels::default();
        b.labels.placement = CategoryBarLabels::Inside;
        b.labels.text = vec!["a".into(), "b".into()];
    }
    for series in [whiskered, labelled] {
        let err = chart.config().validate_series(&[series]).unwrap_err();
        assert_eq!(err.kind, renderer::RuleKind::PolarRangeBars, "{err:?}");
    }
}

/// A million intervals over two lanes register and draw (rule 10): both
/// rings are covered.
#[test]
fn a_million_intervals_draw() {
    const N: usize = 1_000_000;
    let mut r = renderer();
    r.add_column(
        "lane.m",
        &col((0..N).map(|i| 1.0 + (i % 2) as f64).collect()),
    )
    .unwrap();
    r.add_column(
        "from.m",
        &col((0..N)
            .map(|i| (i / 2) as f64 * 360.0 / (N / 2) as f64)
            .collect()),
    )
    .unwrap();
    r.add_column(
        "to.m",
        &col((0..N)
            .map(|i| (i / 2 + 1) as f64 * 360.0 / (N / 2) as f64)
            .collect()),
    )
    .unwrap();
    let chart = chart(CategoryBarDirection::Horizontal);
    let mut series = bars("many", "lane.m", "to.m", "from.m", Some(1.0));
    if let DataRenderType::RangeBars(b) = &mut series.render_type {
        b.color_by = RangeColor::Single;
        b.color = Color::from_rgb8(255, 0, 0);
    }
    let img = export(&mut r, &chart, &[series], 1.0);
    harness::save_png("polar_range_bars_million", &img);
    let config = chart.config().clone();
    // Every pixel inside each ring, every half degree round it and across
    // the middle of its lane: the intervals meet end to start, so none is
    // left out (on WARP, whose sines are coarse, the sectors' edge lines
    // left most pixels empty before the ends were tested exactly).
    for angle in (0..720).map(|k| f64::from(k) * 0.5 + 0.25) {
        for lane in [0.8, 1.0, 1.2, 1.8, 2.0, 2.2] {
            // Each interval is far under a pixel wide: its coverage
            // blends with its neighbours', so the ring is red, not pure:
            // four intervals of one sample each over the white background
            // leave 0.75⁴ of it, green and blue 81. A sample no interval
            // owns leaves more: 108 for one (#666).
            let p = probe(&img, at(&config, angle, lane), 1.0);
            assert!(
                p[0] > 200 && p[1] < 90 && p[2] < 90,
                "{angle} {lane}: {p:?}"
            );
        }
    }
}

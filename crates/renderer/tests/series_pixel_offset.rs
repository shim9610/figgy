//! A series drawn a few logical pixels beside its data
//! (`SeriesConfig::pixel_offset`, #903), through the public renderer API.
//!
//! - The draw: a series with markers, a line, error bars and a picked
//!   point, drawn with an offset, is the same series drawn without it moved
//!   by the offset times the export scale, at 1x and 2x, on a linear, a
//!   logarithmic and a broken axis of either style.
//! - The SVG and PDF marks exports write the offset series where the PNG
//!   draws it.
//! - The nearest pick and the box and lasso region selections find the
//!   series where it is drawn and answer with its own rows.
//! - A changed offset redraws (SSOT invalidation).
//! - The refusals: a non-finite offset, a kind other than an xy series, a
//!   panel that is not rectangular and a streamed source (rule 8).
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
use harness::{BLUE, RED, SCALES, upload};
use test_gpu::shared_device;

use renderer::config::{AxisBreak, AxisBreakStyle, AxisBreaks, AxisOptions, AxisScale};
use renderer::data_config::{
    DataErrorBarStyleConfig, DataLineStyleConfig, DataScatterStyleConfig, ErrorBars, ErrorRef,
    ScatterShape, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, Config, DataRenderType, ExportOptions, ExportSource, FiggyError, GpuPickRequest,
    RasterImage, Renderer, RendererDevice, RuleKind, SeriesConfig, VectorData,
};

const WIDTH: u32 = 420;
const HEIGHT: u32 = 320;

/// The offset under test, in logical pixels: right and up.
const OFFSET: [f32; 2] = [7.0, -5.0];

/// The points, in x 0..10 and y 1..100 (positive for the log axis), away
/// from the axis ends and from the breaks below.
const POINTS: [(f64, f64); 4] = [(1.5, 8.0), (3.0, 20.0), (7.0, 60.0), (8.5, 70.0)];

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        16 * 1024 * 1024,
    )
    .expect("renderer init");
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    r
}

/// A chart with grid, legend, title and axis lines off, x over 0..10 and
/// y over 1..100.
fn bare() -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.chart_title.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.line_visible = false;
    }
    let mut chart = Chart::new(config);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(1.0, 100.0);
    chart.config().clone()
}

/// The axes the draw is checked on: linear, a logarithmic y, a y broken
/// between the points (continuous) and an x broken into panels.
fn axes() -> Vec<(&'static str, Config)> {
    let linear = bare();
    let mut log = bare();
    log.left_y.scale = AxisScale::Logarithmic;
    let mut broken_y = bare();
    broken_y.left_y.breaks = Some(
        AxisBreaks::new()
            .with_ranges(vec![AxisBreak::new(30.0, 50.0)])
            .with_style(AxisBreakStyle::Continuous),
    );
    let mut panels_x = bare();
    panels_x.bottom_x.breaks = Some(
        AxisBreaks::new()
            .with_ranges(vec![AxisBreak::new(4.5, 5.5)])
            .with_style(AxisBreakStyle::Panels),
    );
    vec![
        ("linear", linear),
        ("log", log),
        ("broken y", broken_y),
        ("panels x", panels_x),
    ]
}

fn columns(r: &mut Renderer) {
    upload(r, "x", POINTS.iter().map(|p| p.0).collect());
    upload(r, "y", POINTS.iter().map(|p| p.1).collect());
    upload(r, "e", POINTS.iter().map(|p| p.1 * 0.1).collect());
}

/// Markers, a line and y error bars over the columns, in `color`.
fn full(id: &str, color: Color) -> SeriesConfig {
    SeriesConfig::new(
        id,
        "x",
        "y",
        DataRenderType::Xy(
            XySeries::new(
                Some(
                    DataScatterStyleConfig::new()
                        .with_point_color(color)
                        .with_point_shape(ScatterShape::SquareFilled)
                        .with_point_size(8.0),
                ),
                Some(
                    DataLineStyleConfig::new()
                        .with_line_color(color)
                        .with_line_width(2.0),
                ),
            )
            .with_errors(Some(ErrorBars::new(
                None,
                Some(ErrorRef::Symmetric { column: "e".into() }),
                DataErrorBarStyleConfig::new().with_error_bar_color(color),
            ))),
        ),
    )
}

/// Markers alone, in `color`.
fn markers(id: &str, color: Color) -> SeriesConfig {
    harness::markers(id, "x", "y", color)
}

fn png(r: &mut Renderer, config: &Config, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let chart = Chart::new(config.clone());
    r.export_rgba(
        ExportSource::Chart {
            chart: &chart,
            series,
        },
        ExportOptions::document(scale),
    )
    .block_on()
    .expect("PNG export")
}

/// Where `(x, y)` lands at `scale`.
fn placed(config: &Config, x: f64, y: f64, scale: f32) -> [f32; 2] {
    let scaled = config.scaled(scale);
    let area = scaled.data_area().unwrap().0;
    let (ax, ay, aw, ah) = (
        area.x as f32,
        area.y as f32,
        area.width as f32,
        area.height as f32,
    );
    let fx = renderer::layout::axis_fraction(x, &scaled.bottom_x, aw);
    let fy = renderer::layout::axis_fraction(y, &scaled.left_y, ah);
    [ax + aw * fx, ay + ah * (1.0 - fy)]
}

fn rgba(image: &RasterImage, x: i32, y: i32) -> [u8; 4] {
    if x < 0 || y < 0 || x >= image.width as i32 || y >= image.height as i32 {
        return [0; 4];
    }
    let at = (y as usize * image.width as usize + x as usize) * 4;
    image.rgba[at..at + 4].try_into().unwrap()
}

/// Whether a pixel is the series' ink: saturated (red, or the yellow
/// ring), never the grey chrome.
fn series_ink(p: [u8; 4]) -> bool {
    p[3] > 0 && p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) > 60
}

/// The series' ink in the window of half size `half` around each point of
/// `moved` is the ink of `plain` `shift` device pixels back: the same
/// coverage-weighted centre within a tenth of a pixel, and every pixel's
/// premultiplied colour within one of the four coverage samples (an edge
/// that lies exactly on a sample may round to either side of it), and each
/// window holds ink.
fn assert_moved(
    plain: &RasterImage,
    moved: &RasterImage,
    centres: &[[f32; 2]],
    shift: [i32; 2],
    half: i32,
    label: &str,
) {
    let premul = |p: [u8; 4]| {
        [0, 1, 2, 3].map(|c| {
            if c == 3 {
                i32::from(p[3])
            } else {
                i32::from(p[c]) * i32::from(p[3]) / 255
            }
        })
    };
    for (k, centre) in centres.iter().enumerate() {
        let (cx, cy) = (centre[0].round() as i32, centre[1].round() as i32);
        let mut worst = 0;
        let mut weight = [0.0f64; 2];
        let mut sum = [[0.0f64; 2]; 2];
        for y in cy - half..=cy + half {
            for x in cx - half..=cx + half {
                let a = rgba(plain, x, y);
                let b = rgba(moved, x + shift[0], y + shift[1]);
                // The axes and their labels stay put: only the series' own
                // (saturated) ink is compared.
                for (n, p) in [a, b].into_iter().enumerate() {
                    if series_ink(p) {
                        let w = f64::from(p[3]);
                        weight[n] += w;
                        sum[n][0] += w * f64::from(x);
                        sum[n][1] += w * f64::from(y);
                    }
                }
                if !series_ink(a) && !series_ink(b) {
                    continue;
                }
                let (pa, pb) = (premul(a), premul(b));
                let diff = (0..4).map(|c| (pa[c] - pb[c]).abs()).max().unwrap();
                if diff > 136 {
                    worst += 1;
                }
            }
        }
        assert!(
            weight[0] > 2550.0,
            "{label}: point {k} draws ink in its window"
        );
        let at = |n: usize| [sum[n][0] / weight[n], sum[n][1] / weight[n]];
        let (pa, pb) = (at(0), at(1));
        assert!(
            (pa[0] - pb[0]).abs() < 0.1 && (pa[1] - pb[1]).abs() < 0.1,
            "{label}: point {k}: the ink centre {pa:?} moved to {pb:?}, not by {shift:?}"
        );
        // The shift is a float add in the transform, so an edge sample may
        // flip: a pixel may differ by two of the four coverage samples (64
        // each). A few more may differ where the moved ink crosses the axis
        // ticks, which stay put. The ink centre above is the position proof.
        assert!(
            worst <= 4,
            "{label}: point {k}: {worst} pixels differ by more than two samples after the shift"
        );
    }
}

/// The draw moves by the offset times the scale, markers, line, error bars
/// and the picked ring together, on every axis, at 1x and 2x.
#[test]
fn an_offset_series_is_the_plain_series_moved() {
    let mut r = renderer();
    columns(&mut r);
    for (name, config) in axes() {
        let config = harness::picked(config, "s", 2);
        for scale in SCALES {
            let plain = png(&mut r, &config, &[full("s", RED)], scale);
            let moved = png(
                &mut r,
                &config,
                &[full("s", RED).with_pixel_offset(OFFSET)],
                scale,
            );
            let shift = [
                (OFFSET[0] * scale).round() as i32,
                (OFFSET[1] * scale).round() as i32,
            ];
            let centres: Vec<_> = POINTS
                .iter()
                .map(|&(x, y)| placed(&config, x, y, scale))
                .collect();
            for (tag, image) in [("plain", &plain), ("moved", &moved)] {
                harness::save(
                    &format!("pixel_offset_{}_{scale}x_{tag}", name.replace(' ', "_")),
                    image,
                );
            }
            assert_moved(
                &plain,
                &moved,
                &centres,
                shift,
                (12.0 * scale) as i32,
                &format!("{name} at {scale}x"),
            );
            assert_ne!(plain.rgba, moved.rgba, "{name} at {scale}x: the draw moved");
        }
    }
}

/// A zero offset draws byte for byte what a series without one draws.
#[test]
fn a_zero_offset_draws_the_same_bytes() {
    let mut r = renderer();
    columns(&mut r);
    let config = bare();
    for scale in SCALES {
        let plain = png(&mut r, &config, &[full("s", RED)], scale);
        let zero = png(
            &mut r,
            &config,
            &[full("s", RED).with_pixel_offset([0.0, 0.0])],
            scale,
        );
        assert_eq!(plain.rgba, zero.rgba, "{scale}x");
    }
}

/// The SVG and PDF marks exports write the offset series, its line, error
/// bars and picked ring, where the PNG draws it, also on a panels axis.
#[test]
fn the_vector_export_writes_the_series_where_the_png_draws_it() {
    let mut r = renderer();
    columns(&mut r);
    for (name, config) in axes() {
        let config = harness::picked(config, "s", 1);
        let series = [
            markers("under", BLUE),
            full("s", RED).with_pixel_offset(OFFSET),
        ];
        let chart = Chart::new(config.clone());
        for scale in SCALES {
            let text = r
                .export_svg(
                    ExportSource::Chart {
                        chart: &chart,
                        series: &series,
                    },
                    ExportOptions::document(scale).with_vector_data(VectorData::Marks),
                )
                .block_on()
                .expect("SVG export");
            let drawn = png(&mut r, &config, &series, scale);
            let reach = scale.ceil() as u32 + 1;
            svg_raster::assert_same_picture(
                &drawn,
                &svg_raster::rasterize(&text),
                reach,
                8,
                &format!("{name} at {scale}x"),
            );
            let size = (drawn.width, drawn.height);
            svg_raster::assert_same_picture(
                &drawn,
                &pdf_raster::marks_picture(&mut r, &chart, &series, scale, &text, size),
                reach,
                8,
                &format!("{name} at {scale}x, PDF"),
            );
        }
    }
}

fn request(config: &Config, at: [f32; 2], scale: f32) -> GpuPickRequest {
    let document = config.document_area();
    GpuPickRequest::new(
        at,
        Rect {
            x: 0,
            y: 0,
            width: ((document.x + document.width) as f32 * scale) as u32,
            height: ((document.y + document.height) as f32 * scale) as u32,
        },
        scale,
        0.0,
    )
}

/// The nearest pick finds the offset series where it is drawn, answering
/// with its own row; at the data's own place the unshifted twin answers.
#[test]
fn the_nearest_pick_finds_the_series_where_it_is_drawn() {
    let mut r = renderer();
    columns(&mut r);
    for (name, config) in axes() {
        let series = vec![
            markers("plain", BLUE),
            markers("moved", RED).with_pixel_offset(OFFSET),
        ];
        let id = r.register_chart(config.clone(), series).unwrap();
        for scale in SCALES {
            for (index, &(x, y)) in POINTS.iter().enumerate() {
                let [px, py] = placed(&config, x, y, scale);
                let shifted = [px + OFFSET[0] * scale, py + OFFSET[1] * scale];
                for (at, want) in [(shifted, "moved"), ([px, py], "plain")] {
                    let picked = r
                        .chart_mut(id)
                        .unwrap()
                        .pick_nearest(request(&config, at, scale))
                        .unwrap()
                        .resolve_blocking()
                        .unwrap();
                    let nearest = picked.nearest.as_ref().expect("a nearest datum");
                    assert_eq!(
                        (nearest.series_id.as_str(), nearest.point_index),
                        (want, index),
                        "{name} at {scale}x, point {index} at {at:?}"
                    );
                    assert!(
                        nearest.distance_px < 0.75,
                        "{name} at {scale}x: {nearest:?}"
                    );
                }
            }
        }
        r.chart_mut(id).unwrap().remove().unwrap();
    }
}

/// A box and a lasso around the drawn points select them; around the
/// data's own place, where nothing of the series is drawn, nothing.
#[cfg(feature = "region_select")]
#[test]
fn a_region_selection_selects_the_rows_where_they_are_drawn() {
    use renderer::{RegionSelectRequest, SelectionRegion};
    let mut r = renderer();
    columns(&mut r);
    // A larger offset, so a box around the data misses the drawn points.
    let offset = [40.0, 30.0];
    for (name, config) in axes() {
        let id = r
            .register_chart(
                config.clone(),
                vec![markers("moved", RED).with_pixel_offset(offset)],
            )
            .unwrap();
        for scale in SCALES {
            let document = config.document_area();
            let panel = Rect {
                x: 0,
                y: 0,
                width: ((document.x + document.width) as f32 * scale) as u32,
                height: ((document.y + document.height) as f32 * scale) as u32,
            };
            let mut select = |region: SelectionRegion<'_>| {
                r.chart_mut(id)
                    .unwrap()
                    .select_region(RegionSelectRequest::new("moved", region, panel, scale))
                    .unwrap()
                    .resolve_blocking()
                    .unwrap()
            };
            // Point 1 alone, a box 10 px around where it is drawn.
            let [px, py] = placed(&config, POINTS[1].0, POINTS[1].1, scale);
            let (dx, dy) = (offset[0] * scale, offset[1] * scale);
            let r10 = 10.0 * scale;
            let drawn = select(SelectionRegion::Box([
                px + dx - r10,
                py + dy - r10,
                px + dx + r10,
                py + dy + r10,
            ]));
            assert_eq!(
                drawn.rows().collect::<Vec<_>>(),
                [1],
                "{name} at {scale}x: the box at the drawn place"
            );
            let data = select(SelectionRegion::Box([
                px - r10,
                py - r10,
                px + r10,
                py + r10,
            ]));
            assert!(
                data.is_empty(),
                "{name} at {scale}x: nothing is drawn at the data's place"
            );
            let lasso = [
                [px + dx - r10, py + dy - r10],
                [px + dx + r10, py + dy - r10],
                [px + dx, py + dy + r10],
            ];
            let lassoed = select(SelectionRegion::Lasso(&lasso));
            assert_eq!(
                lassoed.rows().collect::<Vec<_>>(),
                [1],
                "{name} at {scale}x: the lasso at the drawn place"
            );
        }
        r.chart_mut(id).unwrap().remove().unwrap();
    }
}

/// Changing a registered series' offset moves its next pick (and draw):
/// the offset is part of the series the chart keeps.
#[test]
fn a_changed_offset_moves_the_registered_series() {
    let mut r = renderer();
    columns(&mut r);
    let config = bare();
    let id = r
        .register_chart(config.clone(), vec![markers("s", RED)])
        .unwrap();
    let [px, py] = placed(&config, POINTS[0].0, POINTS[0].1, 1.0);
    let at = [px + OFFSET[0], py + OFFSET[1]];
    let distance = |r: &mut Renderer| {
        r.chart_mut(id)
            .unwrap()
            .pick_nearest(request(&config, at, 1.0))
            .unwrap()
            .resolve_blocking()
            .unwrap()
            .nearest
            .unwrap()
            .distance_px
    };
    assert!(
        distance(&mut r) > 5.0,
        "unshifted: the cursor is off the point"
    );
    r.chart_mut(id)
        .unwrap()
        .set_series(vec![markers("s", RED).with_pixel_offset(OFFSET)])
        .unwrap();
    assert!(
        distance(&mut r) < 0.75,
        "shifted: the cursor is on the point"
    );
}

fn rule(result: Result<renderer::ChartId, FiggyError>) -> (String, RuleKind) {
    match result {
        Err(FiggyError::InvalidConfig { field, kind }) => (field.to_string(), kind),
        Err(FiggyError::InvalidSeriesConfig { series_id, kind }) => (series_id, kind),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

/// A non-finite offset, a kind other than an xy series, a panel that is
/// not rectangular and a streamed source are refused by name.
#[test]
fn the_refusals() {
    let mut r = renderer();
    columns(&mut r);
    let config = bare();
    for bad in [[f32::NAN, 0.0], [0.0, f32::INFINITY]] {
        assert_eq!(
            rule(r.register_chart(
                config.clone(),
                vec![markers("s", RED).with_pixel_offset(bad)]
            ))
            .1,
            RuleKind::PixelOffsetValue
        );
    }
    let bars = SeriesConfig::new(
        "bars",
        "x",
        "y",
        DataRenderType::Histogram(renderer::HistogramSeries::new()),
    )
    .with_pixel_offset(OFFSET);
    assert_eq!(
        rule(r.register_chart(config.clone(), vec![bars])).1,
        RuleKind::PixelOffsetKind
    );
    let mut polar = config.clone();
    polar.set_polar(Some(renderer::PolarOptions::default()));
    assert_eq!(
        rule(r.register_chart(polar, vec![markers("s", RED).with_pixel_offset(OFFSET)])).1,
        RuleKind::PixelOffsetCoordinates
    );
    r.register_streamed_columns(vec![renderer::StreamColumn {
        id: "sx".into(),
        len: 4,
        revision: 1,
        encoding: renderer::StreamEncoding::ScalarF32,
        replay: renderer::StreamReplay::RandomAccess,
        statistics: renderer::StreamStatistics::Unknown,
    }])
    .unwrap();
    let streamed = harness::markers("streamed", "sx", "y", RED).with_pixel_offset(OFFSET);
    assert_eq!(
        rule(r.register_chart(config.clone(), vec![streamed])),
        ("streamed".to_string(), RuleKind::PixelOffsetStreamed)
    );
    // Without an offset the same streamed series registers.
    assert!(
        r.register_chart(config, vec![harness::markers("streamed", "sx", "y", RED)])
            .is_ok()
    );
}

/// An unused helper keeps the axis import honest on every feature set.
#[allow(dead_code)]
fn _axis(_: AxisOptions) {}

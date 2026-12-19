//! First-frame, later-frame and first-pick measurements for column lanes
//! (#630), recorded in `ci/shader-compilation.md`. Each family whose pool
//! reads become lane-aware is measured here before and after, with its
//! columns registered as f64 (pairs) and as f32 (a single lane). Run one
//! scene per process, so every run compiles from nothing, with Mesa's
//! shader cache off:
//!
//! ```sh
//! for scene in scatter line-dashed line-fill errorbars histogram bars heatmap; do
//!   for lanes in f64 f32; do
//!     for run in 1 2 3; do
//!       MESA_SHADER_CACHE_DISABLE=true FIGGY_MEASURE_SCENE=$scene FIGGY_MEASURE_LANES=$lanes \
//!         cargo test --release -p figgy-renderer --test column_lanes_measure -- --ignored --nocapture
//!     done
//!   done
//! done
//! ```
//!
//! `scatter` is 4,096 filled circles; `line-dashed` the same points as a
//! dashed line (the vertex path and the arc-length storage reads);
//! `line-fill` a solid line filled to its baseline (the stroke's filler
//! slots and the area fill); `errorbars` the circles with symmetric y
//! error bars; `histogram` 4,095 histogram bins over the same columns;
//! `bars` eight category bars; `heatmap` a 64 × 64 matrix field.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use renderer::config::Category;
use renderer::data_config::{
    CategoryBarSeries, DataBarStyleConfig, DataErrorBarStyleConfig, DataLineStyleConfig,
    DataScatterStyleConfig, ErrorBars, ErrorRef, FieldFillConfig, FieldSeries, FillMode,
    HistogramSeries, LineFill, LineInterpolation, MatrixOrientation, MatrixRef, ScatterShape,
    Shading, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::line::LineStylePreset;
use renderer::{
    Chart, Color, Config, DataRenderType, GpuPickRequest, Renderer, RendererDevice, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;
const POINTS: usize = 4096;
const GRID: usize = 64;

fn base_config() -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config
}

fn scene(name: &str) -> (Config, Vec<SeriesConfig>) {
    let mut config = base_config();
    let series = match name {
        "scatter" | "line-dashed" | "line-fill" | "errorbars" | "histogram" => {
            config.bottom_x.min = 0.0;
            config.bottom_x.max = POINTS as f64;
            config.left_y.min = -1.5;
            config.left_y.max = 1.5;
            let markers = DataScatterStyleConfig::new()
                .with_point_color(Color::from_rgb8(31, 119, 180))
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(4.0);
            let line = |style, fill| {
                XySeries::line(
                    DataLineStyleConfig::new()
                        .with_line_style(style)
                        .with_line_color(Color::from_rgb8(200, 40, 40))
                        .with_line_width(2.0)
                        .with_fill(fill)
                        .with_fill_color(None)
                        .with_interpolation(LineInterpolation::Linear),
                )
            };
            let kind = match name {
                "scatter" => DataRenderType::Xy(XySeries::scatter(markers)),
                "line-dashed" => DataRenderType::Xy(line(LineStylePreset::Dash, None)),
                "line-fill" => DataRenderType::Xy(line(
                    LineStylePreset::Solid,
                    Some(LineFill::ToBaseline(0.0)),
                )),
                "errorbars" => DataRenderType::Xy(
                    XySeries::scatter(markers).with_errors(Some(ErrorBars::new(
                        None,
                        Some(ErrorRef::Symmetric {
                            column: "err".into(),
                        }),
                        DataErrorBarStyleConfig::new()
                            .with_error_bar_color(Color::from_rgb8(40, 40, 40))
                            .with_error_bar_width(1.0)
                            .with_error_bar_cap_size(3.0),
                    ))),
                ),
                _ => DataRenderType::Histogram(
                    HistogramSeries::new().with_bar(
                        DataBarStyleConfig::new()
                            .with_fill_color(Color::from_rgb8(40, 120, 60))
                            .with_baseline(-1.5),
                    ),
                ),
            };
            vec![SeriesConfig::new("s", "x", "y", kind)]
        }
        "bars" => {
            config.bottom_x.categories = Some(
                (0..8)
                    .map(|i| Category::new(format!("c{i}"), format!("C{i}")))
                    .collect(),
            );
            config.left_y.min = 0.0;
            config.left_y.max = 10.0;
            vec![SeriesConfig::new(
                "b",
                "pos",
                "heights",
                DataRenderType::CategoryBars(
                    CategoryBarSeries::new(Color::from_rgb8(40, 80, 200))
                        .with_labels(Default::default())
                        .with_label_format(Default::default()),
                ),
            )]
        }
        "heatmap" => {
            config.bottom_x.min = 0.0;
            config.bottom_x.max = (GRID - 1) as f64;
            config.left_y.min = 0.0;
            config.left_y.max = (GRID - 1) as f64;
            let mut bar = renderer::default::default_colorbar_options();
            bar.axis.min = -1.0;
            bar.axis.max = 1.0;
            bar.axis.major_spacing = 0.5;
            config.colorbar = Some(bar);
            let matrix = MatrixRef::new(
                (0..GRID).map(|c| format!("z{c}")).collect(),
                MatrixOrientation::ColumnsAreX,
            );
            let fill = FieldFillConfig::new()
                .with_mode(FillMode::Continuous)
                .with_shading(Shading::Flat)
                .with_opacity(1.0);
            vec![SeriesConfig::new(
                "field",
                "gx",
                "gy",
                DataRenderType::Field(FieldSeries::new(matrix).with_fill(Some(fill))),
            )]
        }
        other => panic!("scene {other}"),
    };
    (config, series)
}

/// The process's peak resident memory, in MiB (Linux).
fn peak_mib() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("VmHWM:"))
                .and_then(|line| line.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .map_or(f64::NAN, |kib| kib / 1024.0)
}

/// Registers `values` as f64 (pairs) or f32 (a single lane).
fn add(r: &mut Renderer, id: &str, values: Vec<f64>, f32_lanes: bool) {
    if f32_lanes {
        let values: Vec<f32> = values.into_iter().map(|v| v as f32).collect();
        r.add_column(id, &values).unwrap();
    } else {
        r.add_column(id, &values).unwrap();
    }
}

#[test]
#[ignore = "a measurement, run one scene per process (module docs)"]
fn first_frame_and_first_pick() {
    let name = std::env::var("FIGGY_MEASURE_SCENE").unwrap_or_else(|_| "scatter".into());
    let f32_lanes = std::env::var("FIGGY_MEASURE_LANES").is_ok_and(|lanes| lanes == "f32");
    let (device, queue) = test_gpu::device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        16 * 1024 * 1024,
    )
    .expect("renderer init");
    let points = POINTS as f64;
    add(
        &mut r,
        "x",
        (0..POINTS).map(|i| i as f64).collect(),
        f32_lanes,
    );
    add(
        &mut r,
        "y",
        (0..POINTS)
            .map(|i| (i as f64 / points * 12.0).sin())
            .collect(),
        f32_lanes,
    );
    add(
        &mut r,
        "err",
        (0..POINTS).map(|i| 0.05 + (i % 7) as f64 * 0.02).collect(),
        f32_lanes,
    );
    add(&mut r, "pos", (0..8).map(f64::from).collect(), f32_lanes);
    add(
        &mut r,
        "heights",
        (0..8).map(|i| 1.0 + f64::from(i)).collect(),
        f32_lanes,
    );
    add(
        &mut r,
        "gx",
        (0..GRID).map(|i| i as f64).collect(),
        f32_lanes,
    );
    add(
        &mut r,
        "gy",
        (0..GRID).map(|i| i as f64).collect(),
        f32_lanes,
    );
    for c in 0..GRID {
        add(
            &mut r,
            &format!("z{c}"),
            (0..GRID)
                .map(|row| ((c * row) as f64 / (GRID * GRID) as f64 * 9.0).cos())
                .collect(),
            f32_lanes,
        );
    }
    let (config, series) = scene(&name);
    let chart = Chart::new(config.clone());
    let export = |r: &mut Renderer| {
        r.export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap()
    };
    let started = std::time::Instant::now();
    let image = export(&mut r);
    let first_frame = started.elapsed();
    let peak_after_frame = peak_mib();
    assert!(image.rgba.iter().any(|&b| b != 0));
    let started = std::time::Instant::now();
    let _ = export(&mut r);
    let later_frame = started.elapsed();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r.register_chart(config.clone(), series.clone()).unwrap();
    let request = GpuPickRequest::new(
        [WIDTH as f32 * 0.5, HEIGHT as f32 * 0.5],
        config.chart_area.0,
        1.0,
        6.0,
    );
    // A pick hits the ink its on-screen prepare drew (#381); the prepare is
    // not part of the pick's time.
    harness::show_for_pick(&mut r, id, &request);
    let started = std::time::Instant::now();
    let _ = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    );
    let first_pick = started.elapsed();
    let lanes = if f32_lanes { "f32" } else { "f64" };
    eprintln!(
        "MEASURE {name} {lanes}: first frame {:.3} s, later frame {:.3} s, first pick {:.3} s, peak {:.0} MiB after the first frame, {:.0} MiB at the end",
        first_frame.as_secs_f64(),
        later_frame.as_secs_f64(),
        first_pick.as_secs_f64(),
        peak_after_frame,
        peak_mib(),
    );
}

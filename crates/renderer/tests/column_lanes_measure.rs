//! First-frame, later-frame and first-pick measurements for column lanes
//! (#630), recorded in `ci/shader-compilation.md`. Each family whose pool
//! reads become lane-aware is measured here before and after, with its
//! columns registered as f64 (pairs), as f32 (a single lane) and mixed
//! (every other column f32). Each run also prints the pool bytes its columns
//! take. Run one scene per process, so every run compiles from nothing,
//! with Mesa's shader cache off:
//!
//! ```sh
//! for scene in scatter line line-dashed line-fill errorbars histogram bars heatmap hexbin; do
//!   for lanes in f64 f32 mixed; do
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
//! `bars` eight category bars; `heatmap` a 64 × 64 matrix field;
//! `hexbin` the same matrix on a hexagonal grid (the lattice readback).
//!
//! `f64_f32_and_mixed_columns_draw_and_pick_the_same` (not ignored) checks
//! every scene at 1x and 2x: the same f32-exact values registered as f64,
//! f32 or mixed draw the same pixels and pick the same data.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use renderer::config::Category;
use renderer::data_config::{
    CategoryBarSeries, DataBarStyleConfig, DataErrorBarStyleConfig, DataLineStyleConfig,
    DataScatterStyleConfig, ErrorBars, ErrorRef, FieldFillConfig, FieldSeries, FillMode,
    GridLayout, HistogramSeries, LineFill, LineInterpolation, MatrixOrientation, MatrixRef,
    ScatterShape, Shading, XySeries,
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
        "scatter" | "line" | "line-dashed" | "line-fill" | "errorbars" | "histogram" => {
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
                "line" => DataRenderType::Xy(line(LineStylePreset::Solid, None)),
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
        "heatmap" | "hexbin" => {
            config.bottom_x.min = 0.0;
            config.bottom_x.max = (GRID - 1) as f64;
            config.left_y.min = 0.0;
            config.left_y.max = (GRID - 1) as f64;
            let mut bar = renderer::default::default_colorbar_options();
            bar.axis.min = -1.0;
            bar.axis.max = 1.0;
            bar.axis.major_spacing = 0.5;
            config.colorbar = Some(bar);
            let mut matrix = MatrixRef::new(
                (0..GRID).map(|c| format!("z{c}")).collect(),
                MatrixOrientation::ColumnsAreX,
            );
            if name == "hexbin" {
                matrix = matrix.with_grid_layout(GridLayout::Hexagonal);
            }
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
        // Measurement-only scenes (#651): the families whose selection
        // entries read a highlight's row set. `surface` is the heatmap's
        // matrix on a 3D chart; `trimesh` the same values on the grid's
        // vertices, two triangles per cell; `parallel` the scatter's rows
        // across three axes. `*-highlight` adds a row set of every 8th row
        // to the scene's series (the after build only).
        "surface" | "surface-highlight" => {
            let (mut config, mut series) = scene("heatmap");
            config.set_view_3d(Some(renderer::View3d::default()));
            if std::env::var_os("FIGGY_PICKED").is_some() {
                config.picked_data = Some(renderer::DataSelectionsConfig::new().with_refs(vec![
                    renderer::PickedDataRef::MatrixCell {
                        source_id: None,
                        series_id: "field".into(),
                        x_index: 10,
                        y_index: 3,
                    },
                ]));
            }
            if name.ends_with("-highlight") {
                series[0] = series[0].clone().with_highlight_rows(Some("hl".into()));
            }
            return (config, series);
        }
        "trimesh" | "trimesh-highlight" => {
            config.bottom_x.min = 0.0;
            config.bottom_x.max = (GRID - 1) as f64;
            config.left_y.min = 0.0;
            config.left_y.max = (GRID - 1) as f64;
            let mut bar = renderer::default::default_colorbar_options();
            bar.axis.min = -1.0;
            bar.axis.max = 1.0;
            bar.axis.major_spacing = 0.5;
            config.colorbar = Some(bar);
            let fill = FieldFillConfig::new()
                .with_mode(FillMode::Continuous)
                .with_shading(Shading::Interpolated)
                .with_opacity(1.0);
            let series = SeriesConfig::new(
                "mesh",
                "mx",
                "my",
                DataRenderType::TriMesh(
                    renderer::TriMeshSeries::new(
                        "tris",
                        renderer::MeshValues::new("mv", renderer::MeshValueLocation::Vertices),
                    )
                    .with_fill(Some(fill)),
                ),
            );
            vec![highlighted(name, series)]
        }
        "parallel" | "parallel-highlight" => {
            config.bottom_x.categories = Some(
                ["x", "y", "err"]
                    .iter()
                    .map(|id| Category::new(*id, id.to_uppercase()))
                    .collect(),
            );
            config.left_y.min = 0.0;
            config.left_y.max = 1.0;
            config.set_parallel(Some(renderer::ParallelOptions::new().with_axes(vec![
                renderer::ParallelAxis::new(0.0, POINTS as f64),
                renderer::ParallelAxis::new(-1.5, 1.5),
                renderer::ParallelAxis::new(0.0, 0.2),
            ])));
            vec![highlighted(
                name,
                SeriesConfig::parallel("rows", ["x", "y", "err"]),
            )]
        }
        "scatter-highlight" | "histogram-highlight" => {
            let (config, series) = scene(name.trim_end_matches("-highlight"));
            let series = series
                .into_iter()
                .map(|series| highlighted(name, series))
                .collect();
            return (config, series);
        }
        other => panic!("scene {other}"),
    };
    (config, series)
}

/// `series` highlighting the row set `hl` in a `*-highlight` scene.
fn highlighted(name: &str, series: SeriesConfig) -> SeriesConfig {
    if name.ends_with("-highlight") {
        series.with_highlight_rows(Some("hl".into()))
    } else {
        series
    }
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

/// How a run registers its columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lanes {
    /// Every column f64: `(hi, lo)` pairs.
    F64,
    /// Every column f32: a single lane.
    F32,
    /// Every other column f32, starting with the second (x stays f64).
    Mixed,
}

impl Lanes {
    fn from_env() -> Self {
        match std::env::var("FIGGY_MEASURE_LANES").as_deref() {
            Ok("f32") => Self::F32,
            Ok("mixed") => Self::Mixed,
            _ => Self::F64,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::F64 => "f64",
            Self::F32 => "f32",
            Self::Mixed => "mixed",
        }
    }
}

/// Registers `values`, rounded to f32 so every mode holds the same values,
/// as f64 (pairs) or f32 (a single lane): the `ordinal`th column of the
/// scene, which `Lanes::Mixed` registers as f32 when odd.
fn add(r: &mut Renderer, id: &str, values: Vec<f64>, lanes: Lanes, ordinal: usize) {
    let values: Vec<f32> = values.into_iter().map(|v| v as f32).collect();
    let single = match lanes {
        Lanes::F64 => false,
        Lanes::F32 => true,
        Lanes::Mixed => ordinal % 2 == 1,
    };
    if single {
        r.add_column(id, &values).unwrap();
    } else {
        let values: Vec<f64> = values.into_iter().map(f64::from).collect();
        r.add_column(id, &values).unwrap();
    }
}

/// Every column the scenes read, registered in `lanes`.
fn add_columns(r: &mut Renderer, lanes: Lanes) {
    let points = POINTS as f64;
    let mut ordinal = 0;
    let mut add = |r: &mut Renderer, id: &str, values: Vec<f64>| {
        add(r, id, values, lanes, ordinal);
        ordinal += 1;
    };
    add(r, "x", (0..POINTS).map(|i| i as f64).collect());
    add(
        r,
        "y",
        (0..POINTS)
            .map(|i| (i as f64 / points * 12.0).sin())
            .collect(),
    );
    add(
        r,
        "err",
        (0..POINTS).map(|i| 0.05 + (i % 7) as f64 * 0.02).collect(),
    );
    add(r, "pos", (0..8).map(f64::from).collect());
    add(r, "heights", (0..8).map(|i| 1.0 + f64::from(i)).collect());
    add(r, "gx", (0..GRID).map(|i| i as f64).collect());
    add(r, "gy", (0..GRID).map(|i| i as f64).collect());
    for c in 0..GRID {
        add(
            r,
            &format!("z{c}"),
            (0..GRID)
                .map(|row| ((c * row) as f64 / (GRID * GRID) as f64 * 9.0).cos())
                .collect(),
        );
    }
}

/// The `trimesh` scenes' vertices (the grid's, row by row, with the
/// heatmap's values) and their triangles, two per cell.
fn add_mesh(r: &mut Renderer, lanes: Lanes) {
    let n = GRID * GRID;
    add(
        r,
        "mx",
        (0..n).map(|i| (i % GRID) as f64).collect(),
        lanes,
        0,
    );
    add(
        r,
        "my",
        (0..n).map(|i| (i / GRID) as f64).collect(),
        lanes,
        1,
    );
    add(
        r,
        "mv",
        (0..n)
            .map(|i| ((i % GRID * (i / GRID)) as f64 / n as f64 * 9.0).cos())
            .collect(),
        lanes,
        2,
    );
    let mut indices = Vec::new();
    for row in 0..GRID as u32 - 1 {
        for col in 0..GRID as u32 - 1 {
            let v = row * GRID as u32 + col;
            let g = GRID as u32;
            indices.extend([v, v + 1, v + g + 1, v, v + g + 1, v + g]);
        }
    }
    r.upsert_triangles("tris", &renderer::TriangleSource { indices: &indices })
        .unwrap();
}

const SCENES: [&str; 9] = [
    "line",
    "scatter",
    "line-dashed",
    "line-fill",
    "errorbars",
    "histogram",
    "bars",
    "heatmap",
    "hexbin",
];

/// The same f32-exact values registered as f64, f32 or mixed draw the same
/// pixels at 1x and 2x and pick the same data on a grid of cursor
/// positions over the panel (#630): a single-lane column reads as the
/// `(value, 0)` pair its f64 twin stores.
#[test]
fn f64_f32_and_mixed_columns_draw_and_pick_the_same() {
    for name in SCENES {
        let (config, series) = scene(name);
        let chart = Chart::new(config.clone());
        let mut reference: Option<(Vec<Vec<u8>>, Vec<String>)> = None;
        for lanes in [Lanes::F64, Lanes::F32, Lanes::Mixed] {
            let (device, queue) = test_gpu::shared_device();
            let mut r = Renderer::try_new(
                RendererDevice::new(device, queue).expect("figgy poll thread"),
                wgpu::TextureFormat::Rgba8Unorm,
                16 * 1024 * 1024,
            )
            .expect("renderer init");
            add_columns(&mut r, lanes);
            let mut images = Vec::new();
            for scale in [1.0, 2.0] {
                let image = r
                    .export_rgba(
                        renderer::ExportSource::chart(&chart, &series),
                        renderer::ExportOptions::panel(scale),
                    )
                    .block_on()
                    .unwrap();
                assert!(image.rgba.iter().any(|&b| b != 0), "{name} {lanes:?}");
                images.push(image.rgba);
            }
            r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
                .unwrap();
            let id = r.register_chart(config.clone(), series.clone()).unwrap();
            let mut picks = Vec::new();
            for scale in [1u32, 2] {
                let (w, h) = (WIDTH * scale, HEIGHT * scale);
                for gy in 1..6 {
                    for gx in 1..8 {
                        let request = GpuPickRequest::new(
                            [(w * gx / 8) as f32 + 0.5, (h * gy / 6) as f32 + 0.5],
                            Rect {
                                x: 0,
                                y: 0,
                                width: w,
                                height: h,
                            },
                            scale as f32,
                            6.0 * scale as f32,
                        );
                        harness::show_for_pick(&mut r, id, &request);
                        let picked = test_gpu::block_on(
                            r.chart_mut(id)
                                .unwrap()
                                .pick_data(request)
                                .unwrap()
                                .resolve(),
                        )
                        .unwrap();
                        picks.push(format!("{scale}x ({gx}, {gy}): {picked:?}"));
                    }
                }
            }
            match &reference {
                None => {
                    assert!(
                        picks.iter().any(|pick| !pick.ends_with("None")),
                        "{name}: some cursor position picks data"
                    );
                    reference = Some((images, picks));
                }
                Some((ref_images, ref_picks)) => {
                    for (k, (image, expected)) in images.iter().zip(ref_images).enumerate() {
                        assert!(
                            image == expected,
                            "{name} {lanes:?} at {}x draws other pixels",
                            k + 1
                        );
                    }
                    assert_eq!(&picks, ref_picks, "{name} {lanes:?}");
                }
            }
        }
    }
}

#[test]
#[ignore = "a measurement, run one scene per process (module docs)"]
fn first_frame_and_first_pick() {
    let name = std::env::var("FIGGY_MEASURE_SCENE").unwrap_or_else(|_| "scatter".into());
    let lanes = Lanes::from_env();
    let (device, queue) = test_gpu::device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        16 * 1024 * 1024,
    )
    .expect("renderer init");
    add_columns(&mut r, lanes);
    if name.starts_with("trimesh") {
        add_mesh(&mut r, lanes);
    }
    if name.ends_with("-highlight") {
        let rows: Vec<u32> = (0..POINTS as u32)
            .step_by(
                std::env::var("FIGGY_HL_STEP")
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(8),
            )
            .collect();
        r.upsert_row_set("hl", &renderer::RowSetSource { rows: &rows })
            .unwrap();
    }
    let pool_bytes = r.pool().used_bytes();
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
    let lanes = lanes.name();
    eprintln!(
        "MEASURE {name} {lanes}: first frame {:.3} s, later frame {:.3} s, first pick {:.3} s, peak {:.0} MiB after the first frame, {:.0} MiB at the end, pool {pool_bytes} B",
        first_frame.as_secs_f64(),
        later_frame.as_secs_f64(),
        first_pick.as_secs_f64(),
        peak_after_frame,
        peak_mib(),
    );
}

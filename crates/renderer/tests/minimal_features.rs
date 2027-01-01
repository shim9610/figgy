//! A renderer built without any series-kind feature (#620) draws, picks and
//! exports scatter and line charts: no path creates a pipeline from a module
//! whose WGSL the build leaves out.
//!
//! A build without a feature leaves its modules' WGSL out of the binary, so
//! a pipeline created from one of them would fail at creation. This test
//! goes through the paths that create pipelines whatever the chart holds:
//! renderer creation, the prewarm of every pipeline, GPU picking (which
//! creates its typed data pick bundle), on-screen preparation in the basic and the full shader set, a
//! point and a data pick, and the PNG (1x and 2x) and SVG exports.
//!
//! Run it with
//! `cargo test -p figgy-renderer --no-default-features --features helpers,bundled-fonts --test minimal_features`.
//! With any series-kind feature on (the default test run) it compiles to
//! nothing. The map chart (`map`, which the crate's own tests always turn
//! on) creates its pipelines only for a map chart, so it does not count.
#![cfg(not(any(
    feature = "feynman",
    feature = "energy_levels",
    feature = "monotonic",
    feature = "bar",
    feature = "field",
    feature = "radial",
    feature = "three_d",
    feature = "molecule",
    feature = "vector",
    feature = "errorbar",
    feature = "parallel",
    feature = "ternary",
    feature = "streaming",
    feature = "genomic",
    feature = "hierarchy",
    feature = "tile_matrix",
    feature = "tracks",
    feature = "polygon",
    feature = "ribbon",
    feature = "network",
    feature = "sequence",
)))]

#[path = "support/gpu.rs"]
mod test_gpu;

use renderer::config::{AxisScale, ProbabilityScale};
use renderer::data_config::{DataScatterStyleConfig, ScatterShape, XySeries};
use renderer::layout::{ChartArea, Rect};
use renderer::line::LineStylePreset;
use renderer::{
    Chart, ChartId, Color, DataLineStyleConfig, DataRenderType, ExportOptions, ExportSource,
    GpuPickRequest, RasterImage, RegisteredChartDrawItem, Renderer, RendererDevice, SeriesConfig,
};
use test_gpu::BlockOn as _;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const RED: Color = Color::rgb(1.0, 0.0, 0.0);
const BLUE: Color = Color::rgb(0.0, 0.0, 1.0);

fn renderer() -> Renderer {
    let (device, queue) = test_gpu::shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Bgra8Unorm,
        4 * 1024 * 1024,
    )
    .expect("renderer init")
}

fn chart(scale: AxisScale) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.left_y.scale = scale;
    let mut chart = Chart::new(config);
    chart.set_x_range(0.5, 10.5);
    chart.set_y_range(0.01, 0.99);
    chart
}

fn series() -> Vec<SeriesConfig> {
    vec![
        SeriesConfig::new(
            "line",
            "x",
            "y_line",
            DataRenderType::Xy(XySeries::line(
                DataLineStyleConfig::new()
                    .with_line_style(LineStylePreset::Solid)
                    .with_line_color(BLUE)
                    .with_line_width(2.0),
            )),
        ),
        SeriesConfig::new(
            "points",
            "x",
            "y",
            DataRenderType::Xy(XySeries::scatter(
                DataScatterStyleConfig::new()
                    .with_point_color(RED)
                    .with_point_shape(ScatterShape::SquareFilled)
                    .with_point_size(6.0),
            )),
        ),
    ]
}

fn ink(image: &RasterImage, color: fn(&[u8]) -> bool) -> usize {
    image.rgba.chunks_exact(4).filter(|p| color(p)).count()
}

fn red(p: &[u8]) -> bool {
    p[3] > 200 && p[0] > 200 && p[1] < 60 && p[2] < 60
}

fn blue(p: &[u8]) -> bool {
    p[3] > 200 && p[2] > 200 && p[0] < 60 && p[1] < 60
}

/// Draws the registered chart on screen once, as a host frame does.
fn show(r: &mut Renderer, id: ChartId, chart: &Chart) {
    let mut view = r
        .create_chart_view(
            chart,
            chart.config().chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    r.prepare_registered(&mut [RegisteredChartDrawItem {
        chart_id: id,
        view: &mut view,
    }])
    .unwrap();
}

#[test]
fn scatter_and_line_draw_pick_and_export_without_any_series_kind() {
    let mut r = renderer();
    // The prewarm creates every pipeline the build has, whatever the charts.
    r.prewarm_all_blocking(renderer::PrewarmOptions::new())
        .unwrap();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let xs: Vec<f64> = (1..=10).map(f64::from).collect();
    let ys: Vec<f64> = xs.iter().map(|x| x / 11.0).collect();
    r.add_column("x", &xs).unwrap();
    r.add_column("y", &ys).unwrap();
    // The line runs below the points, so the points do not cover it.
    let below: Vec<f64> = ys.iter().map(|y| y * 0.5).collect();
    r.add_column("y_line", &below).unwrap();
    let declared = series();
    // A linear y axis draws through the basic shader set, a logarithmic one
    // too; a probability axis moves the renderer to the full set.
    for scale in [
        AxisScale::Linear,
        AxisScale::Logarithmic,
        AxisScale::Probability(ProbabilityScale::Normal),
    ] {
        let chart = chart(scale.clone());
        let id = r
            .register_chart(chart.config().clone(), declared.clone())
            .unwrap();
        show(&mut r, id, &chart);
        for scale_factor in [1.0, 2.0] {
            let image = r
                .export_rgba(
                    ExportSource::chart(&chart, &declared),
                    ExportOptions::document(scale_factor),
                )
                .block_on()
                .unwrap();
            assert!(
                ink(&image, red) > 0,
                "{scale:?} @{scale_factor}x: no points"
            );
            assert!(ink(&image, blue) > 0, "{scale:?} @{scale_factor}x: no line");
        }
        let svg = r
            .export_svg_blocking(
                ExportSource::chart(&chart, &declared),
                ExportOptions::document(1.0),
            )
            .unwrap();
        assert!(
            svg.starts_with("<svg") || svg.starts_with("<?xml"),
            "{scale:?}"
        );
        let area = chart.config().chart_area.0;
        let request = GpuPickRequest::new([area.width as f32 / 2.0, 0.0], area, 1.0, 8.0);
        let mut handle = r.chart_mut(id).unwrap();
        handle.prepare_picking().unwrap();
        // Whether either pick lands on a point does not matter here, only
        // that both run their pipelines without an error.
        test_gpu::block_on(handle.pick(request).unwrap().resolve()).unwrap();
        test_gpu::block_on(
            r.chart_mut(id)
                .unwrap()
                .pick_data(request)
                .unwrap()
                .resolve(),
        )
        .unwrap();
    }
}

/// Every preparation group (#722) begins, compiles, installs and is then
/// ready in a build without any series kind, and a renderer after
/// `prewarm_all` needs none of them: a group that still asked for a
/// pipeline of a module the build leaves out would fail to compile, and one
/// that waited for it would never be ready.
#[test]
fn every_preparation_group_becomes_ready_without_any_series_kind() {
    let mut r = renderer();
    for &feature in renderer::PreparationFeature::ALL {
        if let Some(job) = r.begin_preparation(feature) {
            let prepared = job
                .compile_blocking(&mut |_| {})
                .unwrap_or_else(|error| panic!("{feature:?}: {error}"));
            r.install_preparation(prepared).unwrap();
        }
        assert!(r.preparation_ready(feature), "{feature:?} is not ready");
        assert!(r.begin_preparation(feature).is_none(), "{feature:?}");
    }
    let mut r = renderer();
    r.prewarm_all_blocking(renderer::PrewarmOptions::new())
        .unwrap();
    for &feature in renderer::PreparationFeature::ALL {
        assert!(
            r.preparation_ready(feature),
            "{feature:?} is not ready after prewarm_all"
        );
    }
}

//! Heat map cells as vector data marks (#792).
//!
//! - A flat heat map on a rectangular lattice is written as rectangles, its
//!   cells' boundaries and colours from the field's own functions, and the
//!   file's picture is the PNG export's at 1x and 2x, in SVG and PDF: cell
//!   edges and centres, both orientations, a log axis, NaN cells, a
//!   colourmap with a fixed range and a translucent fill.
//! - Neighbours of one colour along a row are one rectangle.
//! - A grid past one chunk of records is written whole (rule 10).
//! - Interpolated shading, a banded fill, a hexagonal lattice and contour
//!   lines are refused, never rasterized or dropped.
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

use renderer::config::AxisScale;
use renderer::data_config::{
    ContourConfig, DataLineStyleConfig, FieldFillConfig, FieldSeries, FillMode, GridLayout,
    MatrixOrientation, MatrixRef, Shading,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, ColorBarOptions, ColorMap, ColumnSource, DataRenderType, DataSelectionsConfig,
    ExportOptions, ExportSource, FiggyError, PickedDataRef, Renderer, SeriesConfig, VectorData,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;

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

fn reach(scale: f32) -> u32 {
    scale.ceil() as u32 + 1
}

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
        // The colourbar's strip is chrome, written as an image in every
        // export; no other image is written.
        let images = text.matches("<image").count();
        assert!(
            images <= 1 && colorbar_strip_only(&text, scale),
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

/// Whether every image of `text` is narrower than the colourbar strip can
/// be (a data image covers the plot).
fn colorbar_strip_only(text: &str, scale: f32) -> bool {
    text.split("<image").skip(1).all(|image| {
        image
            .split("width=\"")
            .nth(1)
            .and_then(|w| w.split('"').next())
            .and_then(|w| w.parse::<f32>().ok())
            .is_some_and(|w| w < 40.0 * scale)
    })
}

fn upload(r: &mut Renderer, name: &str, values: &[f64]) {
    r.add_columns(&[(name, &values.to_vec() as &dyn ColumnSource)])
        .expect("upload");
}

fn colorbar(z_min: f64, z_max: f64) -> ColorBarOptions {
    let mut bar = renderer::default::default_colorbar_options();
    bar.colormap = ColorMap::Viridis;
    bar.nan_color = Color::new(1.0, 0.0, 1.0, 1.0);
    bar.axis.min = z_min;
    bar.axis.max = z_max;
    bar.axis.major_spacing = (z_max - z_min) / 4.0;
    bar
}

fn chart(bar: ColorBarOptions, log_x: bool, x: [f64; 2], y: [f64; 2]) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 360,
        height: 260,
    });
    config.legend.visible = false;
    if log_x {
        config.bottom_x.scale = AxisScale::Logarithmic;
    }
    [config.bottom_x.min, config.bottom_x.max] = x;
    [config.left_y.min, config.left_y.max] = y;
    config.colorbar = Some(bar);
    Chart::new(config)
}

fn heatmap(
    id: &str,
    columns: &[String],
    orientation: MatrixOrientation,
    layout: GridLayout,
    fill: FieldFillConfig,
) -> SeriesConfig {
    let matrix = MatrixRef::new(columns.to_vec(), orientation).with_grid_layout(layout);
    SeriesConfig::new(
        id,
        "gx",
        "gy",
        DataRenderType::Field(FieldSeries::new(matrix).with_fill(Some(fill))),
    )
}

fn flat() -> FieldFillConfig {
    FieldFillConfig::new()
        .with_mode(FillMode::Continuous)
        .with_shading(Shading::Flat)
        .with_opacity(1.0)
}

/// Upload a grid of `nx` columns of `ny` values, `z(c, r)`, as `prefix.c`.
fn upload_grid(
    r: &mut Renderer,
    prefix: &str,
    nx: usize,
    ny: usize,
    z: impl Fn(usize, usize) -> f64,
) -> Vec<String> {
    (0..nx)
        .map(|c| {
            let id = format!("{prefix}.{c}");
            let values: Vec<f64> = (0..ny).map(|row| z(c, row)).collect();
            upload(r, &id, &values);
            id
        })
        .collect()
}

#[test]
fn heat_maps_are_written_as_the_png_draws_them() {
    let mut r = renderer_with(POOL_BYTES);
    // Cell edges: 7 columns, 5 rows, uneven widths.
    upload(&mut r, "gx", &[1.0, 2.0, 3.5, 4.0, 6.0, 7.0, 9.0, 10.0]);
    upload(&mut r, "gy", &[0.0, 1.0, 1.5, 3.0, 4.0, 6.0]);
    let columns = upload_grid(&mut r, "edges", 7, 5, |c, row| {
        if c == 3 && row == 2 {
            f64::NAN
        } else {
            (c * 5 + row) as f64
        }
    });
    let series = [heatmap(
        "edges",
        &columns,
        MatrixOrientation::ColumnsAreX,
        GridLayout::Edges,
        flat(),
    )];
    let chart_lin = chart(colorbar(0.0, 34.0), false, [0.5, 10.5], [-0.5, 6.5]);
    assert_written_as_drawn(&mut r, &chart_lin, &series, "field_edges");
    let chart_log = chart(colorbar(0.0, 34.0), true, [0.8, 12.0], [-0.5, 6.5]);
    assert_written_as_drawn(&mut r, &chart_log, &series, "field_edges_log");
    // Picked cells: the outline inside each, over the cells written first.
    for (mut picked_chart, name) in [
        (chart_lin, "field_edges_picked"),
        (chart_log, "field_edges_log_picked"),
    ] {
        picked_chart.config_mut().picked_data = Some(picked("edges", &[(1, 1), (6, 4), (3, 2)]));
        assert_written_as_drawn(&mut r, &picked_chart, &series, name);
        // The same cells highlighted: row `y · 7 + x`.
        assert_linked_written_as_drawn(
            &mut r,
            &picked_chart,
            &series,
            &[("edges", &[8, 34, 17])],
            name,
        );
    }

    // Cell centres, columns along y, translucent.
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "gx", &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    upload(&mut r, "gy", &[0.0, 2.0, 4.0, 6.0]);
    let columns = upload_grid(&mut r, "centres", 4, 6, |c, row| (c * 6 + row) as f64);
    let banded = flat().with_opacity(0.6);
    let series = [SeriesConfig::new(
        "centres",
        "gx",
        "gy",
        DataRenderType::Field(
            FieldSeries::new(
                MatrixRef::new(columns, MatrixOrientation::ColumnsAreY)
                    .with_grid_layout(GridLayout::Centers),
            )
            .with_fill(Some(banded))
            .with_contour(None),
        ),
    )];
    let mut chart_centres = chart(colorbar(0.0, 23.0), false, [-1.0, 6.0], [-1.5, 7.5]);
    assert_written_as_drawn(&mut r, &chart_centres, &series, "field_centres");
    // A picked cell with columns along y: indices are canonical (x, y).
    let mut selection = picked("centres", &[(4, 2)]);
    selection.outline_width_px = 3.0;
    chart_centres.config_mut().picked_data = Some(selection);
    assert_written_as_drawn(&mut r, &chart_centres, &series, "field_centres_picked");
    // The same cell highlighted: row `y · 6 + x`.
    assert_linked_written_as_drawn(
        &mut r,
        &chart_centres,
        &series,
        &[("centres", &[16])],
        "field_centres_picked",
    );
}

/// Picked cells `(x_index, y_index)` of series `series_id`.
fn picked(series_id: &str, cells: &[(usize, usize)]) -> DataSelectionsConfig {
    DataSelectionsConfig::new()
        .with_visible(true)
        .with_highlight_color(Color::new(1.0, 0.2, 0.6, 1.0))
        .with_refs(
            cells
                .iter()
                .map(|&(x_index, y_index)| PickedDataRef::MatrixCell {
                    source_id: None,
                    series_id: series_id.into(),
                    x_index,
                    y_index,
                })
                .collect(),
        )
}

#[test]
fn equal_neighbours_are_one_rectangle() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "gx", &(0..=40).map(f64::from).collect::<Vec<_>>());
    upload(&mut r, "gy", &(0..=4).map(f64::from).collect::<Vec<_>>());
    // Every row one value: four rectangles, one per row.
    let columns = upload_grid(&mut r, "rows", 40, 4, |_, row| row as f64);
    let series = [heatmap(
        "rows",
        &columns,
        MatrixOrientation::ColumnsAreX,
        GridLayout::Edges,
        flat(),
    )];
    let chart = chart(colorbar(0.0, 3.0), false, [0.0, 40.0], [0.0, 4.0]);
    // The same grid with every cell its own colour: 160 rectangles.
    let checker = upload_grid(&mut r, "checker", 40, 4, |c, row| {
        ((c + row) % 2) as f64 * 3.0
    });
    let checkered = [heatmap(
        "checker",
        &checker,
        MatrixOrientation::ColumnsAreX,
        GridLayout::Edges,
        flat(),
    )];
    let moves = |series: &[SeriesConfig], r: &mut Renderer| {
        let text = svg(r, &chart, series, marks(1.0)).expect("SVG export");
        text.matches('M').count()
    };
    let joined = moves(&series, &mut r);
    let separate = moves(&checkered, &mut r);
    assert!(
        separate >= joined + 150,
        "40 equal cells per row are one rectangle: {joined} moves against {separate}"
    );
    assert_written_as_drawn(&mut r, &chart, &series, "field_rows");
}

#[test]
fn a_grid_past_one_chunk_is_written_whole() {
    let mut r = renderer_with(POOL_BYTES);
    // 120,000 cells: more than one 4 MiB chunk of 48-byte records.
    let (nx, ny) = (400usize, 300usize);
    upload(
        &mut r,
        "gx",
        &(0..=nx).map(|v| v as f64).collect::<Vec<_>>(),
    );
    upload(
        &mut r,
        "gy",
        &(0..=ny).map(|v| v as f64).collect::<Vec<_>>(),
    );
    let columns = upload_grid(&mut r, "big", nx, ny, |c, row| {
        ((c * 7 + row * 3) % 50) as f64
    });
    let series = [heatmap(
        "big",
        &columns,
        MatrixOrientation::ColumnsAreX,
        GridLayout::Edges,
        flat(),
    )];
    let chart = chart(colorbar(0.0, 49.0), false, [0.0, 400.0], [0.0, 300.0]);
    assert_written_as_drawn(&mut r, &chart, &series, "field_big");
}

#[test]
fn heat_maps_without_rectangles_are_refused() {
    let mut r = renderer_with(POOL_BYTES);
    upload(&mut r, "gx", &[0.0, 1.0, 2.0]);
    upload(&mut r, "gy", &[0.0, 1.0, 2.0]);
    let columns = upload_grid(&mut r, "g", 3, 3, |c, row| (c + row) as f64);
    let chart = chart(colorbar(0.0, 4.0), false, [0.0, 2.0], [0.0, 2.0]);
    let interpolated = heatmap(
        "interpolated",
        &columns,
        MatrixOrientation::ColumnsAreX,
        GridLayout::Centers,
        flat().with_shading(Shading::Interpolated),
    );
    let hexagonal = heatmap(
        "hexagonal",
        &columns,
        MatrixOrientation::ColumnsAreX,
        GridLayout::Hexagonal,
        flat(),
    );
    let contoured = SeriesConfig::new(
        "contoured",
        "gx",
        "gy",
        DataRenderType::Field(
            FieldSeries::new(MatrixRef::new(
                columns.clone(),
                MatrixOrientation::ColumnsAreX,
            ))
            .with_fill(Some(flat()))
            .with_contour(Some(ContourConfig::new(
                vec![1.0, 2.0],
                DataLineStyleConfig::new(),
            ))),
        ),
    );
    let banded = heatmap(
        "banded",
        &columns,
        MatrixOrientation::ColumnsAreX,
        GridLayout::Centers,
        flat().with_mode(FillMode::Bands),
    );
    // Cell borders, gaps and outlines (#827) are drawn by their own entry.
    let styled = heatmap(
        "styled",
        &columns,
        MatrixOrientation::ColumnsAreX,
        GridLayout::Centers,
        flat().with_cell_border(Some(renderer::data_config::CellBorder::new(
            Color::WHITE,
            1.0,
        ))),
    );
    for (series, reason) in [
        (interpolated, "interpolated shading"),
        (banded, "a banded fill"),
        (hexagonal, "a hexagonal lattice"),
        (contoured, "contour lines"),
        (styled, "cell borders, gaps or outlines"),
    ] {
        let id = series.series_id.to_string();
        let error = svg(&mut r, &chart, &[series], marks(1.0)).expect_err("refused");
        assert!(
            matches!(
                &error,
                FiggyError::VectorDataUnsupported { series_id, reason: why }
                    if *series_id == id && *why == reason
            ),
            "{id}: {error:?}"
        );
    }
}

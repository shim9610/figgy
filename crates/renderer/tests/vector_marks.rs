//! Vector data marks in the SVG export (#752, phase 1: scatter markers and
//! their picked highlight rings; lines, fills, error bars and stems are in
//! `vector_marks_lines.rs`).
//!
//! - The file's own picture (`support/svg_raster.rs` paints its elements in
//!   order, independently of the renderer) is the PNG export of the same
//!   document at 1x and 2x: every shape, filled and open, a colour map and
//!   a size map, decorations included.
//! - A series past one chunk of records is written whole, every point a
//!   mark (rule 10).
//! - The default export is byte for byte the image export; two exports of
//!   one document write the same bytes; series the emit does not write
//!   refuse marks with an error, never an image, in the SVG and the PDF
//!   export.
//! - The PDF export with marks (phase 6), painted by
//!   `support/pdf_raster.rs`, is the same PNG in every picture test of the
//!   vector marks files.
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

use renderer::data_config::{DataScatterStyleConfig, ScatterShape, XySeries};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, DataRenderType, ExportOptions, ExportSource, FiggyError, Renderer, SeriesConfig,
    VectorData,
};

const POOL_BYTES: u64 = 64 * 1024 * 1024;

const SHAPES: [ScatterShape; 26] = [
    ScatterShape::Circle,
    ScatterShape::Square,
    ScatterShape::Triangle,
    ScatterShape::Diamond,
    ScatterShape::Cross,
    ScatterShape::CircleFilled,
    ScatterShape::SquareFilled,
    ScatterShape::TriangleFilled,
    ScatterShape::DiamondFilled,
    ScatterShape::TriangleDown,
    ScatterShape::TriangleLeft,
    ScatterShape::TriangleRight,
    ScatterShape::Plus,
    ScatterShape::Pentagon,
    ScatterShape::Hexagon,
    ScatterShape::Octagon,
    ScatterShape::Star,
    ScatterShape::TriangleDownFilled,
    ScatterShape::TriangleLeftFilled,
    ScatterShape::TriangleRightFilled,
    ScatterShape::PlusFilled,
    ScatterShape::CrossFilled,
    ScatterShape::PentagonFilled,
    ScatterShape::HexagonFilled,
    ScatterShape::OctagonFilled,
    ScatterShape::StarFilled,
];

fn chart(width: u32, height: u32) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width,
        height,
    });
    config.legend.visible = false;
    let mut chart = Chart::new(config);
    chart.set_x_range(-0.5, 6.5);
    chart.set_y_range(-0.5, 4.5);
    chart
}

fn scatter(id: &str, x: &str, y: &str, style: DataScatterStyleConfig) -> SeriesConfig {
    SeriesConfig::new(id, x, y, DataRenderType::Xy(XySeries::scatter(style)))
}

fn upload(r: &mut Renderer, name: &str, values: Vec<f64>) {
    r.add_columns(&[(name, &values as &dyn renderer::ColumnSource)])
        .expect("upload");
}

/// One series per shape on a 7 × 4 grid, in two colours, half of them
/// translucent.
fn shape_grid(r: &mut Renderer) -> Vec<SeriesConfig> {
    SHAPES
        .iter()
        .enumerate()
        .map(|(i, shape)| {
            let (x, y) = ((i % 7) as f64, (i / 7) as f64);
            upload(r, &format!("x{i}"), vec![x]);
            upload(r, &format!("y{i}"), vec![y]);
            let color = if i % 2 == 0 {
                Color::from_rgb8(200, 40, 40)
            } else {
                Color::new(0.1, 0.3, 0.8, 0.6)
            };
            scatter(
                &format!("s{i}"),
                &format!("x{i}"),
                &format!("y{i}"),
                DataScatterStyleConfig::new()
                    .with_point_shape(shape.clone())
                    .with_point_size(14.0 + (i % 3) as f32 * 4.0)
                    .with_point_color(color),
            )
        })
        .collect()
}

fn marks(scale: f32) -> ExportOptions {
    ExportOptions::document(scale).with_vector_data(VectorData::Marks)
}

fn svg(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], options: ExportOptions) -> String {
    r.export_svg(ExportSource::Chart { chart, series }, options)
        .block_on()
        .expect("SVG export")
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

/// The `<image>`s of `text` that overlap the chart's data area at `scale`.
fn data_images(text: &str, chart: &Chart, scale: f32) -> usize {
    let config = chart.config().scaled(scale);
    let area = config.data_area().expect("a data area");
    let num = |tag: &str, key: &str| -> f32 {
        let at = tag.find(&format!(" {key}=\"")).expect("an image attribute") + key.len() + 3;
        tag[at..at + tag[at..].find('"').unwrap()].parse().unwrap()
    };
    text.match_indices("<image ")
        .filter(|(at, _)| {
            let tag = &text[*at..*at + text[*at..].find('>').unwrap()];
            let (x, y) = (num(tag, "x"), num(tag, "y"));
            let (w, h) = (num(tag, "width"), num(tag, "height"));
            x < (area.x + area.width) as f32
                && x + w > area.x as f32
                && y < (area.y + area.height) as f32
                && y + h > area.y as f32
        })
        .count()
}

/// How far an independent rasterizer's edges may lie from the PNG's.
fn reach(scale: f32) -> u32 {
    scale.ceil() as u32 + 1
}

#[test]
fn every_marker_shape_is_written_as_the_png_draws_it() {
    let gpu = harness::fresh_gpu();
    let _ = gpu;
    let mut r = renderer_with(POOL_BYTES);
    let series = shape_grid(&mut r);
    let chart = chart(420, 300);
    for scale in SCALES {
        let text = svg(&mut r, &chart, &series, marks(scale));
        assert_eq!(
            data_images(&text, &chart, scale),
            0,
            "{scale}x: a marks export embeds no data image"
        );
        let uses = text.matches("<use xlink:href=\"#m").count();
        let circles = text.matches("<circle").count();
        assert_eq!(uses + circles, SHAPES.len(), "{scale}x: one mark per point");
        let drawn = png(&mut r, &chart, &series, scale);
        svg_raster::assert_same_picture(
            &drawn,
            &svg_raster::rasterize(&text),
            reach(scale),
            8,
            &format!("shapes at {scale}x"),
        );
        let size = (drawn.width, drawn.height);
        svg_raster::assert_same_picture(
            &drawn,
            &pdf_raster::marks_picture(&mut r, &chart, &series, scale, &text, size),
            reach(scale),
            8,
            &format!("shapes at {scale}x, PDF"),
        );
    }
}

/// A series with a colour map, a size map (down to radius 0, where an open
/// marker is its stroke's disc), a style table indexed by a column and a
/// sparse override, two of its points picked.
fn mapped_series(r: &mut Renderer, chart: &mut Chart) -> Vec<SeriesConfig> {
    use renderer::config::{ColorBarOptions, DataSelectionsConfig, PickedDataRef};
    use renderer::data_config::{
        DataScatterPointStyleConfig, DataScatterPointStyleOverride, PointColorMap, PointSizeMap,
    };
    let n = 24;
    upload(r, "mx", (0..n).map(|i| (i % 6) as f64 + 0.2).collect());
    upload(r, "my", (0..n).map(|i| (i / 6) as f64 + 0.3).collect());
    upload(r, "mc", (0..n).map(|i| i as f64).collect());
    upload(
        r,
        "ms",
        (0..n).map(|i| ((i * 7 + 17) % 24) as f64).collect(),
    );
    upload(r, "mi", (0..n).map(|i| (i % 3) as f64).collect());
    let table = vec![
        DataScatterPointStyleConfig::new().with_point_shape(Some(ScatterShape::DiamondFilled)),
        DataScatterPointStyleConfig::new().with_point_shape(Some(ScatterShape::Star)),
        DataScatterPointStyleConfig::new()
            .with_point_shape(Some(ScatterShape::Square))
            .with_point_color(Some(Color::from_rgb8(30, 30, 30))),
    ];
    let overrides = vec![DataScatterPointStyleOverride {
        index: 5,
        style: DataScatterPointStyleConfig::new()
            .with_point_shape(Some(ScatterShape::PlusFilled))
            .with_point_size(Some(20.0)),
    }];
    let config = chart.config_mut();
    let mut bar = ColorBarOptions::new();
    bar.axis.min = 0.0;
    bar.axis.max = 23.0;
    config.colorbar = Some(bar);
    config.picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(
                [3, 17]
                    .map(|point_index| PickedDataRef::Point {
                        source_id: None,
                        series_id: "mapped".into(),
                        point_index,
                    })
                    .to_vec(),
            )
            .with_highlight_color(Color::new(1.0, 0.0, 1.0, 1.0))
            .with_outline_width_px(2.0),
    );
    vec![scatter(
        "mapped",
        "mx",
        "my",
        DataScatterStyleConfig::new()
            .with_point_shape(ScatterShape::CircleFilled)
            .with_point_size(8.0)
            .with_point_color(Color::from_rgb8(200, 40, 40))
            .with_point_style_table(Some(table))
            .with_point_style_index_column(Some("mi".into()))
            .with_point_style_overrides(Some(overrides))
            .with_point_color_map(Some(PointColorMap::new("mc")))
            .with_point_size_map(Some(PointSizeMap::new("ms", 0.0, 23.0, 0.0, 11.0))),
    )]
}

#[test]
fn mapped_styles_and_picked_rings_are_written_as_the_png_draws_them() {
    let mut r = renderer_with(POOL_BYTES);
    let mut chart = chart(420, 300);
    let series = mapped_series(&mut r, &mut chart);
    for scale in SCALES {
        let text = svg(&mut r, &chart, &series, marks(scale));
        if let Ok(dir) = std::env::var("FIGGY_PICTURE_DUMP") {
            std::fs::write(format!("{dir}/mapped_{scale}.svg"), &text).unwrap();
        }
        // The colour bar's ramp is chrome, an image beside the data.
        assert_eq!(
            data_images(&text, &chart, scale),
            0,
            "{scale}x: no data image"
        );
        let drawn = png(&mut r, &chart, &series, scale);
        svg_raster::assert_same_picture(
            &drawn,
            &svg_raster::rasterize(&text),
            reach(scale),
            8,
            &format!("mapped at {scale}x"),
        );
        let size = (drawn.width, drawn.height);
        svg_raster::assert_same_picture(
            &drawn,
            &pdf_raster::marks_picture(&mut r, &chart, &series, scale, &text, size),
            reach(scale),
            8,
            &format!("mapped at {scale}x, PDF"),
        );
    }
}

/// The mapped series' picked points highlighted through a row set instead
/// (#651): ringed as the picked points are, in the PNG, the SVG and the
/// PDF, at 1x and 2x.
#[test]
fn highlighted_rows_are_written_as_their_picked_rings() {
    let mut r = renderer_with(POOL_BYTES);
    let mut chart = chart(420, 300);
    let series = mapped_series(&mut r, &mut chart);
    let (linked, linked_series) =
        harness::linked_rows(&mut r, &chart, &series, &[("mapped", &[3, 17])]);
    for scale in SCALES {
        let drawn = png(&mut r, &linked, &linked_series, scale);
        assert!(
            png(&mut r, &chart, &series, scale).rgba == drawn.rgba,
            "{scale}x: the highlighted points draw as the picked ones"
        );
        let text = svg(&mut r, &linked, &linked_series, marks(scale));
        assert_eq!(
            data_images(&text, &linked, scale),
            0,
            "{scale}x: no data image"
        );
        svg_raster::assert_same_picture(
            &drawn,
            &svg_raster::rasterize(&text),
            reach(scale),
            8,
            &format!("highlighted at {scale}x"),
        );
        let size = (drawn.width, drawn.height);
        svg_raster::assert_same_picture(
            &drawn,
            &pdf_raster::marks_picture(&mut r, &linked, &linked_series, scale, &text, size),
            reach(scale),
            8,
            &format!("highlighted at {scale}x, PDF"),
        );
    }
}

#[test]
fn the_default_export_is_the_image_export() {
    let mut r = renderer_with(POOL_BYTES);
    let series = shape_grid(&mut r);
    let chart = chart(420, 300);
    let image = svg(&mut r, &chart, &series, ExportOptions::document(1.0));
    let explicit = svg(
        &mut r,
        &chart,
        &series,
        ExportOptions::document(1.0).with_vector_data(VectorData::Image),
    );
    assert_eq!(image, explicit);
    assert!(image.contains("<image"));
    let a = svg(&mut r, &chart, &series, marks(2.0));
    let b = svg(&mut r, &chart, &series, marks(2.0));
    assert_eq!(a, b, "the same document writes the same bytes");
}

#[test]
fn a_series_past_one_chunk_is_written_whole() {
    let mut r = renderer_with(POOL_BYTES);
    // Past one chunk of records, so the export reads several chunks.
    let n = (renderer::VECTOR_MARKS_CHUNK_BYTES / 48) as usize * 2 + 1234;
    let xs: Vec<f64> = (0..n).map(|i| (i % 640) as f64 / 100.0).collect();
    let ys: Vec<f64> = (0..n).map(|i| (i / 640) as f64 / 100.0).collect();
    upload(&mut r, "bx", xs);
    upload(&mut r, "by", ys);
    let series = vec![scatter(
        "big",
        "bx",
        "by",
        DataScatterStyleConfig::new()
            .with_point_shape(ScatterShape::SquareFilled)
            .with_point_size(3.0)
            .with_point_color(Color::from_rgb8(20, 120, 60)),
    )];
    let text = svg(&mut r, &chart(300, 200), &series, marks(1.0));
    assert_eq!(text.matches("<use xlink:href=\"#m").count(), n);
}

#[test]
fn marks_are_refused_where_they_are_not_written() {
    let mut r = renderer_with(POOL_BYTES);
    let chart = chart(420, 300);
    upload(&mut r, "lx", vec![0.0, 1.0, 2.0]);
    upload(&mut r, "ly", vec![0.0, 2.0, 1.0]);
    let line = vec![SeriesConfig::new(
        "line",
        "lx",
        "ly",
        DataRenderType::Xy(XySeries::line(Default::default())),
    )];
    let mut config = chart.config().clone();
    config.draw_style = renderer::config::DrawStyle::Sketch(Default::default());
    let sketch = Chart::new(config);
    let refused = r
        .export_svg(
            ExportSource::Chart {
                chart: &sketch,
                series: &line,
            },
            marks(1.0),
        )
        .block_on();
    assert!(
        matches!(&refused, Err(FiggyError::VectorDataUnsupported { series_id, .. }) if series_id == "line"),
        "a sketched line is not written as marks: {refused:?}"
    );
    // The PDF export refuses it the same way (#752, phase 6).
    let refused = r
        .export_pdf(
            ExportSource::Chart {
                chart: &sketch,
                series: &line,
            },
            marks(1.0),
        )
        .block_on();
    assert!(
        matches!(&refused, Err(FiggyError::VectorDataUnsupported { series_id, .. }) if series_id == "line"),
        "a sketched line is not written as PDF marks: {refused:?}"
    );
}

#[test]
fn the_stepped_export_writes_the_same_marks_and_refuses_a_stale_column() {
    use renderer::VectorExportStep;
    let mut r = renderer_with(POOL_BYTES);
    let n = (renderer::VECTOR_MARKS_CHUNK_BYTES / 48) as usize + 10;
    upload(
        &mut r,
        "bx",
        (0..n).map(|i| (i % 600) as f64 / 100.0).collect(),
    );
    upload(
        &mut r,
        "by",
        (0..n).map(|i| (i / 600) as f64 / 40.0).collect(),
    );
    let mut series = shape_grid(&mut r);
    series.push(scatter(
        "big",
        "bx",
        "by",
        DataScatterStyleConfig::new()
            .with_point_shape(ScatterShape::Circle)
            .with_point_size(2.0)
            .with_point_color(Color::from_rgb8(20, 120, 60)),
    ));
    let chart = chart(420, 300);
    let source = ExportSource::Chart {
        chart: &chart,
        series: &series,
    };
    let awaited = svg(&mut r, &chart, &series, marks(1.0));
    let mut step = r.begin_export_svg(source, marks(1.0)).unwrap();
    let mut chunks = 0;
    let stepped = loop {
        step = match step {
            VectorExportStep::Marks(export, ticket) => {
                chunks += 1;
                // The renderer is free while the marks are read back.
                png(&mut r, &chart, &series, 1.0);
                let marks = ticket.resolve().block_on().unwrap();
                r.continue_vector_export_marks(export, marks).unwrap()
            }
            VectorExportStep::Done(renderer::VectorDocument::Svg(text)) => break text,
            VectorExportStep::Image(..) => panic!("a marks export of scatters draws no image"),
            _ => panic!("an SVG on native"),
        };
    };
    assert_eq!(stepped, awaited);
    assert!(
        chunks >= SHAPES.len() + 2,
        "one chunk per layer, two for the big one"
    );

    let VectorExportStep::Marks(export, ticket) = r.begin_export_svg(source, marks(1.0)).unwrap()
    else {
        panic!("the first step emits marks");
    };
    let marks = ticket.resolve().block_on().unwrap();
    upload(&mut r, "late", vec![1.0]);
    let stale = r.continue_vector_export_marks(export, marks);
    assert!(
        matches!(stale, Err(FiggyError::StaleStateToken { .. })),
        "an upload between steps fails the next step"
    );
}

/// A stepped marks export cancelled while its chunk is being read back
/// keeps the chunk's readback buffer, charged, until the chunk is dropped,
/// as a raster export's ticket holds its target: the buffer is never
/// retired and destroyed while it is mapped (#758 review).
#[test]
fn a_cancelled_export_keeps_its_chunk_buffer_until_the_chunk_is_dropped() {
    use renderer::{GpuResourceKind, VectorExportStep};
    let mut r = renderer_with(POOL_BYTES);
    let series = shape_grid(&mut r);
    let chart = chart(420, 300);
    let source = ExportSource::Chart {
        chart: &chart,
        series: &series,
    };
    let readback = |r: &mut Renderer| {
        r.end_gpu_frame();
        r.gpu_memory_usage()
            .live_bytes_of(GpuResourceKind::Readback)
    };
    let idle = readback(&mut r);
    let chunk = renderer::VECTOR_MARKS_CHUNK_BYTES as u64;
    // Cancelled before the ticket resolves.
    let VectorExportStep::Marks(export, ticket) = r.begin_export_svg(source, marks(1.0)).unwrap()
    else {
        panic!("the first step emits marks");
    };
    r.cancel_vector_export(export);
    png(&mut r, &chart, &series, 1.0);
    assert!(
        readback(&mut r) >= idle + chunk,
        "the pending chunk holds its readback buffer"
    );
    let read = ticket.resolve().block_on();
    assert!(read.is_ok(), "the chunk's map completes: {:?}", read.err());
    drop(read);
    assert_eq!(readback(&mut r), idle, "dropping the chunk releases it");
    // Cancelled after the ticket resolved, before the chunk is written.
    let VectorExportStep::Marks(export, ticket) = r.begin_export_svg(source, marks(1.0)).unwrap()
    else {
        panic!("the first step emits marks");
    };
    let read = ticket.resolve().block_on().unwrap();
    r.cancel_vector_export(export);
    png(&mut r, &chart, &series, 1.0);
    assert!(
        readback(&mut r) >= idle + chunk,
        "the mapped chunk holds its readback buffer"
    );
    drop(read);
    assert_eq!(readback(&mut r), idle, "dropping the chunk releases it");
    // A whole export still runs.
    svg(&mut r, &chart, &series, marks(1.0));
}

/// A document without series writes no data image and waits for no
/// readback (#792), with marks or without; its decorations are written.
#[test]
fn a_document_without_series_writes_no_data_image() {
    let mut r = renderer_with(POOL_BYTES);
    let chart = chart(420, 300);
    for options in [ExportOptions::document(1.0), marks(2.0)] {
        let text = svg(&mut r, &chart, &[], options);
        assert!(!text.contains("<image"), "{options:?}: {text}");
        assert!(text.contains("<path"), "the axes are written");
    }
}

#![cfg(target_arch = "wasm32")]
//! First-frame, later-frame and first-pick measurements of value labels
//! (#626) and of candle wicks (#688) in a browser, recorded in `ci/shader-compilation.md`. Not a
//! `*_browser` test, so CI does not run it: build it once per scene and run
//! each build in a fresh browser.
//!
//! ```sh
//! for scene in radar-labels bars-labels radar-plain; do
//!   FIGGY_MEASURE_SCENE=$scene cargo test -p figgy --target wasm32-unknown-unknown \
//!     --test value_label_timing --no-run --message-format=json > build.jsonl
//!   for run in 1 2 3; do xvfb-run -a node ci/wasm_browser_test.cjs build.jsonl; done
//! done
//! ```
//!
//! The scenes are those of `crates/renderer/tests/value_label_measure.rs`,
//! and `line` (#692): one line of `LINE_POINTS` noisy samples, whose later
//! frame moves the x range, and `hexbin` (#692): a hexagonal grid of
//! `HEX_COLS` × `HEX_ROWS` cells, whose first frame runs the GPU lattice
//! check. `xy` (#630): `XY_POINTS` samples drawn as a filled solid line,
//! filled-circle markers and symmetric y error bars, the vertex-buffer
//! families whose pipelines take per-slot lanes. `FIGGY_MEASURE_LANES`
//! (`f64`, the default, `f32` or `mixed`, every other column f32) sets how
//! the `xy`, `line` and `hexbin` scenes register their columns, and the line printed
//! ends with the column pool's used bytes. `points-linear`,
//! `points-probability` and `points-mercator` (#699) are 1,000 markers on a
//! linear, a normal probability and a Web Mercator y axis; their later frame
//! moves the x range. `bars-errors` (#902) is the `bars-labels` bars with
//! symmetric error bars. `rose-labels` (#714) is the `bars-labels` bars as a
//! grouped rose with automatic labels, one wedge at the ring; `vector-fit`
//! (#712) 1,000 data-scaled arrows centred on their anchors, whose line
//! adds the first and a later `autoFitAll` (the first compiles the GPU
//! extent kernel). `track-linear`, `track-genomic`, `genes-linear` and
//! `genes-genomic` (#645) are a dashed filled line and horizontal range
//! bars on a linear and on a genomic x (`track-compressed`, #670, the
//! genomic track with two kept intervals in each segment), and
//! `genes-polar` (#666) the genomic bars as annular sectors, as in
//! `value_label_measure.rs`, as
//! are `ribbon-bands`, `ribbon-genomic`, `ribbon-chords` and `ribbon-arcs`
//! (#649), 1,000 ribbons each. `points-highlight` (#651) is
//! `points-linear` with every eighth row highlighted through a row set.
//! `cells` (#650) is 2,000 hexagonal polygons coloured by category with an
//! outline, as in `value_label_measure.rs`, as are `polygon-ring`, one
//! polygon of 5,000 vertices with a hole of 500, and `edges` (#669),
//! 1,000 nodes and 3,000 edges.
//! `tiles` (#648) is an oncoprint tile matrix of 40 samples by 10 genes.
//! `tree` (#646) is a balanced binary tree of 512 leaves (1,023 nodes)
//! drawn as elbow edges.
//! `fish` (#674) is 364 clones of a six-level ternary tree over 24 times
//! as one centred fish series.
//! drawn as elbow edges; `tree-colors` (#664) colours each node's edge by
//! a code column and `tree-leaders` (#664) adds dotted tip leaders.
//! `heatmap` (#663) is a 200 × 200 grid heatmap and
//! `hic-diagonal` the same matrix turned 45°, as in `value_label_measure.rs`.
//! `rgb-image` (#662) reads that matrix as each channel of an RGB image and
//! `channel-image` as four channels of a channel image, each with its own
//! colour and window.
//! `contours-mercator` is a 64 x 48 grid filled and contoured at five
//! levels on a Web Mercator y axis, as in `value_label_measure.rs`.
//! With `FIGGY_MEASURE_EXPORTS` set at build time (#795), every scene's
//! line adds two PNG exports and a PDF export after the first pick, and
//! with `FIGGY_MEASURE_PREPARE` too, a `prepareExport` before them.

use renderer::config::{Category, TickVisibility};
use renderer::data_config::{
    BarGroups, CategoryBarDirection, CategoryBarLabels, CategoryBarMode, CategoryBarSeriesLabels,
    RangeColor, RangeWhiskers,
};
use renderer::{
    CategoryBarSeries, Color, Config, DataRenderType, PolarOptions, RadarLabels,
    RadarPolygonSeries, RadarSeriesLabels, SeriesConfig,
};
use support::PageChart;
use wasm_bindgen_test::*;

mod support;
use support::canvas_800x500 as canvas;

wasm_bindgen_test_configure!(run_in_browser);

fn categories(n: usize) -> std::sync::Arc<[Category]> {
    (0..n)
        .map(|i| Category::new(format!("c{i}"), format!("C{i}")))
        .collect()
}

/// The candle scene's columns: 64 rows of rising and falling candles.
fn candle_columns() -> Vec<(&'static str, Vec<f64>)> {
    let t: Vec<f64> = (0..64).map(f64::from).collect();
    let open: Vec<f64> = t.iter().map(|t| 100.0 + 5.0 * (t * 0.3).sin()).collect();
    let close: Vec<f64> = t
        .iter()
        .map(|t| 100.0 + 5.0 * (t * 0.3 + 0.7).sin())
        .collect();
    let low = open
        .iter()
        .zip(&close)
        .map(|(o, c)| o.min(*c) - 1.5)
        .collect();
    let high = open
        .iter()
        .zip(&close)
        .map(|(o, c)| o.max(*c) + 1.5)
        .collect();
    vec![
        ("cd.t", t),
        ("cd.open", open),
        ("cd.close", close),
        ("cd.low", low),
        ("cd.high", high),
    ]
}

/// `candles`: 64 candles coloured by direction over low–high wicks that
/// take their bar's fill (#688); `candles-inked` the same with one wick
/// colour, the control.
fn candles(name: &str, mut config: Config) -> (Config, Vec<SeriesConfig>) {
    config.bottom_x.min = -1.0;
    config.bottom_x.max = 64.0;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 90.0;
        axis.max = 110.0;
    }
    config.set_bar_groups(Some(BarGroups::new().with_group_width(0.7)));
    let mut series = SeriesConfig::range_bars("candles", "cd.t", "cd.open", "cd.close");
    if let DataRenderType::RangeBars(bars) = &mut series.render_type {
        let wick = RangeWhiskers::new("cd.low", "cd.high", 1.5);
        bars.whiskers = Some(if name == "candles-inked" {
            wick.with_color(Some(Color::from_rgb8(70, 70, 70)))
        } else {
            wick
        });
        bars.color_by = RangeColor::Direction {
            up: Color::from_rgb8(38, 166, 154),
            down: Color::from_rgb8(239, 83, 80),
            total: None,
        };
        bars.slot_width = Some(1.0);
    }
    (config, vec![series])
}

/// The `vector-fit` scene's columns (#712): 1,000 anchors on a spiral and
/// their components.
fn vector_columns() -> Vec<(&'static str, Vec<f64>)> {
    let n = 1000;
    let t: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
    vec![
        (
            "vf.x",
            t.iter().map(|t| 5.0 + 4.0 * t * (t * 25.0).cos()).collect(),
        ),
        (
            "vf.y",
            t.iter().map(|t| 5.0 + 4.0 * t * (t * 25.0).sin()).collect(),
        ),
        ("vf.u", t.iter().map(|t| -(t * 25.0).sin()).collect()),
        ("vf.v", t.iter().map(|t| (t * 25.0).cos()).collect()),
    ]
}

/// 1,000 arrows scaled in data units and centred on their anchors (#712).
fn vector_fit(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{VectorComponents, VectorPivot, VectorScale, VectorStyle};
    for axis in [
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.min = 0.0;
        axis.max = 10.0;
    }
    let style = VectorStyle::new()
        .with_color(Color::from_rgb8(200, 40, 40))
        .with_scale(VectorScale::Data { factor: 0.3 })
        .with_pivot(VectorPivot::Middle)
        .with_auto_scale(false);
    let series = SeriesConfig::new(
        "arrows",
        "vf.x",
        "vf.y",
        DataRenderType::Vector(
            renderer::VectorSeries::new(VectorComponents::Points {
                u: "vf.u".into(),
                v: "vf.v".into(),
                w: None,
            })
            .with_style(style),
        ),
    );
    (config, vec![series])
}

fn scene(name: &str, mut config: Config) -> (Config, Vec<SeriesConfig>) {
    config.bottom_x.tick = TickVisibility::None;
    let radar = |id: &str, column: &str, values: &[f64], labelled: bool| {
        let mut series = RadarPolygonSeries::new(Color::from_rgb8(200, 40, 40));
        if labelled {
            series = series.with_labels(
                RadarSeriesLabels::new()
                    .with_placement(RadarLabels::Values)
                    .with_text(values.iter().map(|v| format!("{v}")).collect()),
            );
        }
        SeriesConfig::new(id, "cat", column, DataRenderType::Radar(series))
    };
    match name {
        "radar-labels" | "radar-plain" => {
            let labelled = name == "radar-labels";
            config.bottom_x.categories = Some(categories(4));
            config.set_polar(Some(
                PolarOptions::new()
                    .with_zero_angle_degrees(90.0)
                    .with_clockwise(true),
            ));
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = 0.0;
                axis.max = 1.0;
            }
            let series = vec![
                radar("a", "radar.a", &[0.6, 0.5, 0.7, 0.4], labelled),
                radar("b", "radar.b", &[0.3, 0.53, 0.7, 0.405], labelled),
            ];
            (config, series)
        }
        "bars-labels" | "bars-errors" => {
            config.bottom_x.categories = Some(categories(3));
            config.set_bar_groups(Some(
                BarGroups::new()
                    .with_mode(CategoryBarMode::Grouped)
                    .with_direction(CategoryBarDirection::Vertical)
                    .with_group_width(0.8)
                    .with_bar_gap(4.0),
            ));
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = 0.0;
                axis.max = 25.0;
            }
            let bars = |id: &str, column: &str, text: &[&str]| {
                SeriesConfig::new(
                    id,
                    "pos",
                    column,
                    DataRenderType::CategoryBars(
                        CategoryBarSeries::new(Color::from_rgb8(40, 80, 200))
                            .with_labels(
                                CategoryBarSeriesLabels::new()
                                    .with_placement(CategoryBarLabels::Outside)
                                    .with_text(text.iter().map(|t| t.to_string()).collect()),
                            )
                            .with_label_format(Default::default())
                            .with_errors((name == "bars-errors").then(|| {
                                renderer::data_config::BarErrors::new(
                                    renderer::ErrorRef::Symmetric {
                                        column: "err".into(),
                                    },
                                    renderer::DataErrorBarStyleConfig::new(),
                                )
                            })),
                    ),
                )
            };
            let series = vec![
                bars("one", "one", &["10", "20", "5"]),
                bars("two", "two", &["20", "10", "15"]),
            ];
            (config, series)
        }
        "rose-labels" => {
            config.bottom_x.categories = Some(categories(3));
            config.set_polar(Some(
                PolarOptions::new()
                    .with_zero_angle_degrees(90.0)
                    .with_clockwise(true),
            ));
            config.set_bar_groups(Some(BarGroups::new().with_mode(CategoryBarMode::Grouped)));
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = 0.0;
                axis.max = 20.0;
            }
            let bars = |id: &str, column: &str, text: &[&str]| {
                SeriesConfig::new(
                    id,
                    "pos",
                    column,
                    DataRenderType::CategoryBars(
                        CategoryBarSeries::new(Color::from_rgb8(254, 183, 85)).with_labels(
                            CategoryBarSeriesLabels::new()
                                .with_placement(CategoryBarLabels::Auto)
                                .with_text(text.iter().map(|t| t.to_string()).collect()),
                        ),
                    ),
                )
            };
            let series = vec![
                bars("one", "one", &["10", "20", "5"]),
                bars("two", "two", &["20", "10", "15"]),
            ];
            (config, series)
        }
        // Two flat bar series stacked (#671's stack order): the stack
        // path of every stacked chart.
        "bars-stacked" => {
            config.bottom_x.categories = Some(categories(3));
            config.set_bar_groups(Some(BarGroups::new().with_mode(CategoryBarMode::Stacked)));
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = 0.0;
                axis.max = 40.0;
            }
            let style = renderer::CategoryBarStyle::new()
                .with_material(renderer::Material::Flat)
                .with_corner_radius(0.0)
                .with_outline(false);
            let bars = |id: &str| {
                SeriesConfig::new(
                    id,
                    "pos",
                    id,
                    DataRenderType::CategoryBars(
                        CategoryBarSeries::new(Color::from_rgb8(40, 80, 200))
                            .with_style(style.clone()),
                    ),
                )
            };
            (config, vec![bars("one"), bars("two")])
        }
        "logo" | "logo-large" => logo(name, config),
        "tile-letters" => tile_letters(config),
        "vector-fit" => vector_fit(config),
        "tiles" => tiles(config),
        "candles" | "candles-inked" => candles(name, config),
        "hexbin" => hexbin(config),
        "edges" => edges_scene(config),
        "heatmap" => hic(config, false),
        "hic-diagonal" => hic(config, true),
        "rgb-image" => image_scene(config, false),
        "channel-image" => image_scene(config, true),
        "contours-mercator" => contours(config),
        "heatmap-cells" | "heatmap-styled" => heatmap(name, config),
        "cells" => cells(config),
        "polygon-ring" => polygon_ring(config),
        "xy" => xy(config),
        "points-linear" | "points-probability" | "points-mercator" | "points-genomic"
        | "points-highlight" => points(name, config),
        "track-linear" | "track-genomic" | "track-compressed" | "genes-linear"
        | "genes-genomic" | "genes-polar" => genomic_scene(name, config),
        #[cfg(feature = "ribbon")]
        "ribbon-bands" | "ribbon-genomic" | "ribbon-chords" | "ribbon-arcs" => {
            ribbon_scene(name, config)
        }
        "fish" => fish_scene(config),
        "tree" | "tree-colors" | "tree-leaders" => {
            tree_scene(config, name == "tree-colors", name == "tree-leaders")
        }
        "line" => {
            config.bottom_x.min = 0.0;
            config.bottom_x.max = 100.0;
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = -2.0;
                axis.max = 2.0;
            }
            (config, vec![SeriesConfig::line("noise", "ln.x", "ln.y")])
        }
        other => panic!("scene {other}"),
    }
}

/// The `xy` scene's sample count (#630).
const XY_POINTS: usize = 4096;

/// The `xy` scene's columns: a sine over x 0..`XY_POINTS` and its error.
fn xy_columns() -> Vec<(&'static str, Vec<f64>)> {
    let x: Vec<f64> = (0..XY_POINTS).map(|i| i as f64).collect();
    let y = x
        .iter()
        .map(|x| (x / XY_POINTS as f64 * 12.0).sin())
        .collect();
    let err = (0..XY_POINTS)
        .map(|i| 0.05 + (i % 7) as f64 * 0.02)
        .collect();
    vec![("xy.x", x), ("xy.y", y), ("xy.err", err)]
}

/// The `xy` series (#630): one series with a line filled to its baseline,
/// markers and y error bars.
fn xy(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{
        DataErrorBarStyleConfig, DataLineStyleConfig, DataScatterStyleConfig, ErrorBars, ErrorRef,
        LineFill, LineInterpolation, ScatterShape, XySeries,
    };
    config.bottom_x.min = 0.0;
    config.bottom_x.max = XY_POINTS as f64;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = -1.5;
        axis.max = 1.5;
    }
    let kind = XySeries::new(
        Some(
            DataScatterStyleConfig::new()
                .with_point_color(Color::from_rgb8(31, 119, 180))
                .with_point_shape(ScatterShape::CircleFilled)
                .with_point_size(4.0),
        ),
        Some(
            DataLineStyleConfig::new()
                .with_line_style(renderer::line::LineStylePreset::Solid)
                .with_line_color(Color::from_rgb8(200, 40, 40))
                .with_line_width(2.0)
                .with_fill(Some(LineFill::ToBaseline(0.0)))
                .with_fill_color(None)
                .with_interpolation(LineInterpolation::Linear),
        ),
    )
    .with_errors(Some(ErrorBars::new(
        None,
        Some(ErrorRef::Symmetric {
            column: "xy.err".into(),
        }),
        DataErrorBarStyleConfig::new()
            .with_error_bar_color(Color::from_rgb8(40, 40, 40))
            .with_error_bar_width(1.0)
            .with_error_bar_cap_size(3.0),
    )));
    (
        config,
        vec![SeriesConfig::new(
            "xy",
            "xy.x",
            "xy.y",
            DataRenderType::Xy(kind),
        )],
    )
}

/// The `line` scene's sample count (#692).
const LINE_POINTS: usize = 1_000_000;

/// The `line` scene's columns: a sine with a faster cosine and
/// deterministic noise, over x 0..100.
fn line_columns() -> Vec<(&'static str, Vec<f64>)> {
    let step = 100.0 / (LINE_POINTS - 1) as f64;
    let x: Vec<f64> = (0..LINE_POINTS).map(|i| i as f64 * step).collect();
    let mut state = 1u64;
    let y = x
        .iter()
        .map(|x| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let noise = ((state >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * 0.2;
            x.sin() + 0.2 * (4.0 * x).cos() + noise
        })
        .collect();
    vec![("ln.x", x), ("ln.y", y)]
}

/// The `hexbin` scene's lattice (#692): `HEX_COLS` columns by `HEX_ROWS`
/// rows of flat-topped hexagons on uniform coordinates, the GPU lattice
/// check's input.
const HEX_COLS: usize = 200;
const HEX_ROWS: usize = 150;

/// The `hexbin` scene's columns: the coordinates `hx`, `hy` and one count
/// column per lattice column.
fn hex_columns() -> Vec<(String, Vec<f64>)> {
    let py = 2.0 / 3f64.sqrt();
    let mut columns = vec![
        ("hx".to_string(), (0..HEX_COLS).map(|c| c as f64).collect()),
        (
            "hy".to_string(),
            (0..HEX_ROWS).map(|r| r as f64 * py).collect(),
        ),
    ];
    for c in 0..HEX_COLS {
        columns.push((
            format!("hz{c}"),
            (0..HEX_ROWS)
                .map(|r| ((c * 7 + r * 13) % 50) as f64)
                .collect(),
        ));
    }
    columns
}

/// The `heatmap` and `hic-diagonal` scenes' matrix (#663): `HIC_BINS`
/// bins of width 1 on centres, read by both coordinate columns.
const HIC_BINS: usize = 200;

fn hic_columns() -> Vec<(String, Vec<f64>)> {
    let mut columns = vec![(
        "hic.bins".to_string(),
        (0..HIC_BINS).map(|k| k as f64 + 0.5).collect(),
    )];
    for i in 0..HIC_BINS {
        columns.push((
            format!("hic{i}"),
            (0..HIC_BINS)
                .map(|j| 100.0 / (1.0 + i.abs_diff(j) as f64))
                .collect(),
        ));
    }
    columns
}

/// The `rgb-image` and `channel-image` scenes (#662): the `hic_columns`
/// matrix read as every channel of an RGB image, or of a four-channel
/// image with its own colours and windows.
fn image_scene(mut config: Config, channels: bool) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{MatrixOrientation, MatrixRef};
    config.colorbar = None;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = HIC_BINS as f64;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = HIC_BINS as f64;
    }
    let matrix = || {
        MatrixRef::new(
            (0..HIC_BINS).map(|i| format!("hic{i}")).collect(),
            MatrixOrientation::ColumnsAreX,
        )
    };
    let render_type = if channels {
        {
            let tint = |r: u8, g: u8, b: u8| renderer::Color::from_rgb8(r, g, b);
            DataRenderType::ChannelImage(renderer::ChannelImageSeries::new(vec![
                renderer::ImageChannel::new(matrix(), tint(40, 90, 255), [0.0, 100.0]),
                renderer::ImageChannel::new(matrix(), tint(40, 230, 60), [5.0, 60.0])
                    .with_gamma(0.8),
                renderer::ImageChannel::new(matrix(), tint(255, 40, 220), [10.0, 40.0]),
                renderer::ImageChannel::new(matrix(), tint(255, 60, 40), [0.0, 20.0]),
            ]))
        }
    } else {
        DataRenderType::RgbImage(
            renderer::RgbImageSeries::new(matrix(), matrix(), matrix()).with_range([0.0, 100.0]),
        )
    };
    let series = SeriesConfig::new("img", "hic.bins", "hic.bins", render_type);
    (config, vec![series])
}

/// A heatmap of the `hic_columns` matrix, on its grid or turned 45°.
fn hic(mut config: Config, diagonal: bool) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{
        FieldFillConfig, FieldSeries, FillMode, MatrixOrientation, MatrixRef, Shading,
    };
    let mut bar = renderer::default::default_colorbar_options();
    bar.axis.min = 0.0;
    bar.axis.max = 100.0;
    config.colorbar = Some(bar);
    config.bottom_x.min = 0.0;
    config.bottom_x.max = HIC_BINS as f64;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = HIC_BINS as f64;
    }
    let ids = (0..HIC_BINS).map(|i| format!("hic{i}")).collect();
    let mut field = FieldSeries::new(MatrixRef::new(ids, MatrixOrientation::ColumnsAreX))
        .with_fill(Some(
            FieldFillConfig::new()
                .with_mode(FillMode::Continuous)
                .with_shading(Shading::Flat)
                .with_opacity(1.0),
        ));
    if diagonal {
        field = field.with_projection(renderer::data_config::FieldProjection::Diagonal);
    }
    let series = SeriesConfig::new("hic", "hic.bins", "hic.bins", DataRenderType::Field(field));
    (config, vec![series])
}

/// The `hexbin` series and the config it needs: a colourbar and axes
/// around the lattice.
fn hexbin(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{
        FieldFillConfig, FieldSeries, FillMode, GridLayout, MatrixOrientation, MatrixRef, Shading,
    };
    config.colorbar = Some(renderer::default::default_colorbar_options());
    config.bottom_x.min = -1.0;
    config.bottom_x.max = HEX_COLS as f64;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = -1.0;
        axis.max = HEX_ROWS as f64 * 2.0 / 3f64.sqrt();
    }
    let ids = (0..HEX_COLS).map(|c| format!("hz{c}")).collect();
    let series = SeriesConfig::new(
        "hex",
        "hx",
        "hy",
        DataRenderType::Field(
            FieldSeries::new(
                MatrixRef::new(ids, MatrixOrientation::ColumnsAreX)
                    .with_grid_layout(GridLayout::Hexagonal),
            )
            .with_fill(Some(
                FieldFillConfig::new()
                    .with_mode(FillMode::Continuous)
                    .with_shading(Shading::Flat)
                    .with_opacity(1.0),
            )),
        ),
    );
    (config, vec![series])
}

/// The `contours-mercator` scene's columns: a 64 x 48 grid over longitude
/// and latitude, one column of 48 values per longitude.
fn contour_columns() -> Vec<(String, Vec<f64>)> {
    let lon: Vec<f64> = (0..64).map(|c| -180.0 + 360.0 * c as f64 / 63.0).collect();
    let lat: Vec<f64> = (0..48).map(|r| -60.0 + 135.0 * r as f64 / 47.0).collect();
    let mut columns = vec![
        ("cx".to_string(), lon.clone()),
        ("cy".to_string(), lat.clone()),
    ];
    for (c, x) in lon.iter().enumerate() {
        columns.push((
            format!("cz{c}"),
            lat.iter()
                .map(|y| (x.to_radians() * 2.0).sin() * (y.to_radians() * 3.0).cos())
                .collect(),
        ));
    }
    columns
}

/// The `contours-mercator` series: the grid filled and contoured at five
/// levels on a Web Mercator y axis, which the full shader set draws.
fn contours(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::config::AxisScale;
    use renderer::data_config::{
        ContourConfig, DataLineStyleConfig, FieldFillConfig, FieldSeries, FillMode,
        MatrixOrientation, MatrixRef, Shading,
    };
    config.colorbar = Some(renderer::default::default_colorbar_options());
    config.bottom_x.min = -180.0;
    config.bottom_x.max = 180.0;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.scale = AxisScale::WebMercator;
        axis.min = -60.0;
        axis.max = 75.0;
        axis.major_spacing = 20.0;
    }
    let ids = (0..64).map(|c| format!("cz{c}")).collect();
    let line = DataLineStyleConfig::new()
        .with_line_style(renderer::line::LineStylePreset::Solid)
        .with_line_color(Color::from_rgb8(20, 20, 20))
        .with_line_width(1.5)
        .with_fill(None)
        .with_fill_color(None);
    let series = SeriesConfig::new(
        "contours",
        "cx",
        "cy",
        DataRenderType::Field(
            FieldSeries::new(MatrixRef::new(ids, MatrixOrientation::ColumnsAreX))
                .with_fill(Some(
                    FieldFillConfig::new()
                        .with_mode(FillMode::Continuous)
                        .with_shading(Shading::Flat)
                        .with_opacity(1.0),
                ))
                .with_contour(Some(ContourConfig::new(
                    vec![-0.6, -0.3, 0.0, 0.3, 0.6],
                    line,
                ))),
        ),
    );
    (config, vec![series])
}

/// The `heatmap-cells` scene (#827): the `hexbin` scene's columns as a
/// rectangular heat map of cell centres; `heatmap-styled` adds a border, a
/// gap after every tenth column and row, and 50 outlined cells.
fn heatmap(name: &str, config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{FieldSeries, GridLayout, MatrixOrientation, MatrixRef};
    let (config, mut series) = hexbin(config);
    let field = &mut series[0];
    if let DataRenderType::Field(FieldSeries { matrix, fill, .. }) = &mut field.render_type {
        *matrix = MatrixRef::new(matrix.columns.clone(), MatrixOrientation::ColumnsAreX)
            .with_grid_layout(GridLayout::Centers);
        if name == "heatmap-styled"
            && let Some(plain) = fill.take()
        {
            use renderer::data_config::{CellBorder, CellGaps, CellOutlines};
            let every_tenth = |n: usize| (9..n as u32).step_by(10).collect();
            let cells = (0..50u32).map(|k| [k * 4, k % 20]).collect();
            *fill = Some(
                plain
                    .with_cell_border(Some(CellBorder::new(Color::WHITE, 1.0)))
                    .with_cell_gaps(Some(CellGaps::new(
                        every_tenth(HEX_COLS),
                        every_tenth(HEX_ROWS),
                        3.0,
                    )))
                    .with_outlined_cells(Some(CellOutlines::new(cells, Color::BLACK, 2.0))),
            );
        }
    }
    (config, series)
}

/// The `tree` scene's tree (#646): a balanced binary tree of 512 leaves
/// The `fish` scene's clones (#674): a ternary tree six levels deep (364
/// clones) in pre-order over 24 times, as the fish column's rows. Each
/// clone's own share varies with time; the fractions are those shares
/// scaled to a total of 1 and summed up the tree.
const FISH_TIMES: usize = 24;

fn fish_rows() -> Vec<f64> {
    fn grow(parent: usize, depth: u32, parents: &mut Vec<usize>) {
        let row = parents.len();
        parents.push(parent);
        if depth < 5 {
            for _ in 0..3 {
                grow(row, depth + 1, parents);
            }
        }
    }
    let mut parents = Vec::new();
    grow(usize::MAX, 0, &mut parents);
    let clones = parents.len();
    let mut fractions = vec![0.0; clones * FISH_TIMES];
    for t in 0..FISH_TIMES {
        let own = |c: usize| 1.0 + 0.5 * (c as f64 * 0.7 + t as f64 * 0.3).sin();
        let total: f64 = (0..clones).map(own).sum();
        for c in 0..clones {
            fractions[c * FISH_TIMES + t] = own(c) / total;
        }
    }
    for c in (1..clones).rev() {
        for t in 0..FISH_TIMES {
            fractions[parents[c] * FISH_TIMES + t] += fractions[c * FISH_TIMES + t];
        }
    }
    let mut rows = Vec::with_capacity(clones * (FISH_TIMES + 1));
    for c in 0..clones {
        rows.push(if c == 0 {
            f64::from(renderer::TREE_ROOT)
        } else {
            parents[c] as f64
        });
        rows.extend_from_slice(&fractions[c * FISH_TIMES..(c + 1) * FISH_TIMES]);
    }
    rows
}

/// The `fish` scene (#674): the clones as one centred fish series over
/// times 0..23, each coloured by its row through eight categories.
fn fish_scene(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    config.bottom_x.min = 0.0;
    config.bottom_x.max = (FISH_TIMES - 1) as f64;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = 1.0;
    }
    let categories: std::sync::Arc<[renderer::PolygonCategory]> = (0..8)
        .map(|k| {
            renderer::PolygonCategory::new(
                format!("clone {k}"),
                Color::from_rgb8(40 + 25 * k as u8, 200 - 20 * k as u8, 120),
            )
        })
        .collect();
    let series = SeriesConfig::new(
        "fish",
        "fish.time",
        "fish.rows",
        DataRenderType::Fish(
            renderer::FishSeries::new(Color::from_rgb8(90, 90, 90)).with_color_by(
                renderer::PolygonColor::Category {
                    column: "fish.cat".into(),
                    categories,
                },
            ),
        ),
    );
    (config, vec![series])
}

/// (1,023 nodes) in pre-order, each node's distance its edge count.
fn tree_columns() -> (Vec<u32>, Vec<f64>) {
    fn grow(parent: u32, depth: u32, parents: &mut Vec<u32>, distances: &mut Vec<f64>) {
        let row = parents.len() as u32;
        parents.push(parent);
        distances.push(f64::from(depth));
        if depth < 9 {
            grow(row, depth + 1, parents, distances);
            grow(row, depth + 1, parents, distances);
        }
    }
    let (mut parents, mut distances) = (Vec::new(), Vec::new());
    grow(renderer::TREE_ROOT, 0, &mut parents, &mut distances);
    (parents, distances)
}

/// The `tree` scene (#646): the tree's elbow edges, depth along x; with
/// `colors` (`tree-colors`, #664) each node's edge in its code's colour;
/// with `leaders` (`tree-leaders`, #664) dotted leaders from every tip.
fn tree_scene(mut config: Config, colors: bool, leaders: bool) -> (Config, Vec<SeriesConfig>) {
    config.bottom_x.min = -0.5;
    config.bottom_x.max = 10.0;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = -0.5;
        axis.max = 511.5;
    }
    let line = renderer::data_config::DataLineStyleConfig::new()
        .with_line_style(renderer::line::LineStylePreset::Solid)
        .with_line_color(Color::from_rgb8(200, 40, 40))
        .with_line_width(1.0)
        .with_fill(None)
        .with_interpolation(renderer::data_config::LineInterpolation::Linear);
    let leader = line
        .clone()
        .with_line_style(renderer::line::LineStylePreset::Dot)
        .with_line_color(Color::from_rgb8(150, 150, 160));
    let tree = renderer::hierarchy::TreeSeries::new(line)
        .with_node_colors(colors.then(|| {
            renderer::hierarchy::TreeColors::new(
                vec![
                    Color::from_rgb8(200, 40, 40),
                    Color::from_rgb8(40, 120, 200),
                    Color::from_rgb8(40, 160, 80),
                    Color::from_rgb8(200, 140, 20),
                ],
                "tree.clade",
            )
        }))
        .with_tip_leaders(leaders.then_some(leader));
    let series = SeriesConfig::new(
        "tree",
        "tree.distance",
        "tree.nodes",
        DataRenderType::Tree(tree),
    );
    (config, vec![series])
}

/// The `points-*` scenes (#699), as in `value_label_measure.rs`: 1,000
/// markers on a linear, a normal probability or a Web Mercator y axis.
fn points_columns() -> Vec<(&'static str, Vec<f64>)> {
    let n = 1000;
    let t: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
    vec![
        ("px", t.iter().map(|t| t * 10.0).collect()),
        ("plin", t.iter().map(|t| 10.0 * t * t).collect()),
        ("pprob", t.iter().map(|t| 0.02 + 0.96 * t * t).collect()),
        ("pmerc", t.iter().map(|t| -60.0 + 130.0 * t * t).collect()),
        // `points-genomic` (#645): the same x over four segments of 2.5.
        (
            "pseg",
            t.iter().map(|t| (t * 4.0).floor().min(3.0)).collect(),
        ),
        (
            "pgpos",
            t.iter()
                .map(|t| t * 10.0 - (t * 4.0).floor().min(3.0) * 2.5)
                .collect(),
        ),
    ]
}

fn points(name: &str, mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::config::{AxisScale, ProbabilityScale};
    let (scale, min, max, column) = match name {
        "points-linear" | "points-genomic" | "points-highlight" => {
            (AxisScale::Linear, 0.0, 10.0, "plin")
        }
        "points-probability" => (
            AxisScale::Probability(ProbabilityScale::Normal),
            0.01,
            0.99,
            "pprob",
        ),
        _ => (AxisScale::WebMercator, -65.0, 75.0, "pmerc"),
    };
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 10.0;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.scale = scale.clone();
        axis.min = min;
        axis.max = max;
        // Degrees of latitude take the linear spacing: 20° majors, where
        // the default spacing of 1 would draw 140 labels.
        if axis.scale == AxisScale::WebMercator {
            axis.major_spacing = 20.0;
        }
    }
    let style = renderer::data_config::DataScatterStyleConfig::new()
        .with_point_color(Color::from_rgb8(200, 40, 40))
        .with_point_size(4.0);
    let series = SeriesConfig::new(
        "points",
        "px",
        column,
        DataRenderType::Xy(renderer::data_config::XySeries::scatter(style)),
    );
    // `points-genomic` (#645): x on a genomic axis of four segments, the
    // y axis linear.
    if name == "points-genomic" {
        use renderer::genomic::{GenomicAxis, GenomicSegment};
        let genomic = GenomicAxis::new(
            (1..=4)
                .map(|i| GenomicSegment::new(format!("chr{i}"), 2.5))
                .collect::<Vec<_>>(),
        );
        (config.bottom_x.min, config.bottom_x.max) = genomic.full_range();
        config.bottom_x.genomic = Some(genomic);
        let series = series
            .with_x_column("pgpos".into())
            .with_x_segment_column(Some("pseg".into()));
        return (config, vec![series]);
    }
    // `points-highlight` (#651): the linear points with every eighth row
    // highlighted through row set `hl`.
    if name == "points-highlight" {
        return (config, vec![series.with_highlight_rows(Some("hl".into()))]);
    }
    (config, vec![series])
}

/// The ribbon scenes' columns (#649): 1,000 links between intervals of
/// width 0.05 on 0..10, the target mirrored, with their genomic segments
/// (four of 2.5) and positions, and their angles in degrees.
fn ribbon_columns() -> Vec<(&'static str, Vec<f64>)> {
    let m = 1000;
    let s0: Vec<f64> = (0..m).map(|i| 9.9 * f64::from(i) / f64::from(m)).collect();
    let t0: Vec<f64> = s0.iter().map(|s| 9.9 - s).collect();
    let seg = |x: f64| (x / 2.5).floor().min(3.0);
    let pos = |v: &[f64], w: f64| v.iter().map(|&x| x - seg(x) * 2.5 + w).collect::<Vec<_>>();
    let deg = |v: &[f64], w: f64| v.iter().map(|&x| (x + w) * 36.0).collect::<Vec<_>>();
    vec![
        ("rib.s1", s0.iter().map(|s| s + 0.05).collect()),
        ("rib.t1", t0.iter().map(|t| t + 0.05).collect()),
        ("rib.sseg", s0.iter().map(|&x| seg(x)).collect()),
        ("rib.tseg", t0.iter().map(|&x| seg(x)).collect()),
        ("rib.gs0", pos(&s0, 0.0)),
        ("rib.gs1", pos(&s0, 0.05)),
        ("rib.gt0", pos(&t0, 0.0)),
        ("rib.gt1", pos(&t0, 0.05)),
        ("rib.as0", deg(&s0, 0.0)),
        ("rib.as1", deg(&s0, 0.05)),
        ("rib.at0", deg(&t0, 0.0)),
        ("rib.at1", deg(&t0, 0.05)),
        ("rib.s0", s0),
        ("rib.t0", t0),
    ]
}

/// Ribbons (#649): `ribbon-bands` 1,000 bands between two lanes on a
/// linear x over 0..10, `ribbon-genomic` the same on a genomic x of four
/// segments of 2.5, `ribbon-chords` 1,000 chords on a polar chart, and
/// `ribbon-arcs` 1,000 dashed arcs over one lane.
#[cfg(feature = "ribbon")]
fn ribbon_scene(name: &str, mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::genomic::{GenomicAxis, GenomicSegment};
    use renderer::{RibbonEnd, RibbonLane, RibbonMode, RibbonSeries};
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 10.0;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = 5.0;
    }
    let (s0, s1, t0, t1) = match name {
        "ribbon-genomic" => ("rib.gs0", "rib.gs1", "rib.gt0", "rib.gt1"),
        "ribbon-chords" => ("rib.as0", "rib.as1", "rib.at0", "rib.at1"),
        _ => ("rib.s0", "rib.s1", "rib.t0", "rib.t1"),
    };
    let (source_lane, target_lane) = match name {
        "ribbon-arcs" => (2.0, 2.0),
        "ribbon-chords" => (5.0, 5.0),
        _ => (1.0, 4.0),
    };
    let mut source = RibbonEnd::new(s0, Some(s1.into()), RibbonLane::Fixed(source_lane));
    let mut target = RibbonEnd::new(t0, Some(t1.into()), RibbonLane::Fixed(target_lane));
    if name == "ribbon-genomic" {
        let axis = GenomicAxis::new(
            (1..=4)
                .map(|i| GenomicSegment::new(format!("chr{i}"), 2.5))
                .collect::<Vec<_>>(),
        );
        (config.bottom_x.min, config.bottom_x.max) = axis.full_range();
        config.bottom_x.genomic = Some(axis);
        source = source.with_segment(Some("rib.sseg".into()));
        target = target.with_segment(Some("rib.tseg".into()));
    }
    if name == "ribbon-chords" {
        config.set_polar(Some(PolarOptions::default()));
        config.bottom_x.max = 360.0;
    }
    let mut ribbon = RibbonSeries::new(
        source,
        target,
        RibbonMode::Band,
        Color::from_rgba8(40, 80, 200, 64),
    );
    if name == "ribbon-arcs" {
        ribbon = ribbon
            .with_mode(RibbonMode::Stroke)
            .with_line_style(renderer::line::LineStylePreset::Dash);
    }
    let series = SeriesConfig::of_kind("links", "", "", DataRenderType::Ribbon(ribbon));
    (config, vec![series])
}

/// The `track-*` and `genes-*` scenes' columns (#645): 4,096 samples over
/// x in 0..10 and 1,000 bars, with their segment of four of 2.5 and their
/// position in it.
fn genomic_columns() -> Vec<(&'static str, Vec<f64>)> {
    let seg = |x: f64| (x / 2.5).floor().min(3.0);
    let n = 4096;
    let x: Vec<f64> = (0..n).map(|i| 10.0 * i as f64 / (n - 1) as f64).collect();
    let y = x.iter().map(|x| 0.5 + 0.4 * (x * 3.0).sin()).collect();
    let m = 1000;
    let start: Vec<f64> = (0..m).map(|i| 9.9 * i as f64 / m as f64).collect();
    vec![
        ("trk.seg", x.iter().map(|&x| seg(x)).collect()),
        ("trk.pos", x.iter().map(|&x| x - seg(x) * 2.5).collect()),
        ("trk.x", x),
        ("trk.y", y),
        ("gene.track", (0..m).map(|i| f64::from(1 + i % 4)).collect()),
        ("gene.seg", start.iter().map(|&s| seg(s)).collect()),
        (
            "gene.start",
            start.iter().map(|&s| s - seg(s) * 2.5).collect(),
        ),
        (
            "gene.end",
            start.iter().map(|&s| s - seg(s) * 2.5 + 0.02).collect(),
        ),
        (
            "gene.low",
            start.iter().map(|&s| s - seg(s) * 2.5 - 0.01).collect(),
        ),
        (
            "gene.high",
            start.iter().map(|&s| s - seg(s) * 2.5 + 0.03).collect(),
        ),
        ("gene.gstart", start.clone()),
        ("gene.gend", start.iter().map(|s| s + 0.02).collect()),
        ("gene.glow", start.iter().map(|s| s - 0.01).collect()),
        ("gene.ghigh", start.iter().map(|s| s + 0.03).collect()),
    ]
}

/// A coverage track or gene models (#645) on a linear x over 0..10 or on a
/// genomic x of four segments of 2.5 (the same drawn coordinates).
fn genomic_scene(name: &str, mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{DataLineStyleConfig, RangeBarSeries, XySeries};
    use renderer::genomic::{GenomicAxis, GenomicSegment};
    use renderer::line::LineStylePreset;
    let compressed = name.ends_with("-compressed");
    // `genes-polar` (#666): the genomic genes as annular sectors.
    let polar = name == "genes-polar";
    let genomic = name.ends_with("-genomic") || compressed || polar;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 10.0;
    if genomic {
        let mut axis = GenomicAxis::new(
            (1..=4)
                .map(|i| GenomicSegment::new(format!("chr{i}"), 2.5))
                .collect::<Vec<_>>(),
        );
        // #670: two kept intervals in each segment, the rest squeezed.
        if compressed {
            use renderer::genomic::{GenomicCompression, GenomicInterval};
            let keep: Vec<GenomicInterval> = (0..4u32)
                .flat_map(|s| {
                    [
                        GenomicInterval::new(s, 0.2, 0.8),
                        GenomicInterval::new(s, 1.4, 2.0),
                    ]
                })
                .collect();
            axis = axis.with_compress(Some(GenomicCompression::new(keep)));
        }
        (config.bottom_x.min, config.bottom_x.max) = axis.full_range();
        config.bottom_x.genomic = Some(axis);
    }
    let segment = |series: SeriesConfig, column: &str| {
        if genomic {
            series.with_x_segment_column(Some(column.into()))
        } else {
            series
        }
    };
    if name.starts_with("track-") {
        for axis in [&mut config.left_y, &mut config.right_y] {
            axis.min = 0.0;
            axis.max = 1.0;
        }
        let series = SeriesConfig::new(
            "track",
            if genomic { "trk.pos" } else { "trk.x" },
            "trk.y",
            DataRenderType::Xy(XySeries::line(
                DataLineStyleConfig::new()
                    .with_line_color(Color::from_rgb8(200, 40, 40))
                    .with_line_width(2.0)
                    .with_line_style(LineStylePreset::Dash)
                    .with_fill(Some(renderer::LineFill::ToBaseline(0.0))),
            )),
        );
        return (config, vec![segment(series, "trk.seg")]);
    }
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = 5.0;
    }
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.6)
            .with_bar_gap(0.0),
    ));
    let (start, end, low, high) = if genomic {
        ("gene.start", "gene.end", "gene.low", "gene.high")
    } else {
        ("gene.gstart", "gene.gend", "gene.glow", "gene.ghigh")
    };
    let series = SeriesConfig::new(
        "genes",
        "gene.track",
        end,
        DataRenderType::RangeBars(
            RangeBarSeries::new(Color::from_rgb8(40, 80, 200), start)
                .with_slot_width(Some(1.0))
                .with_whiskers((!polar).then(|| RangeWhiskers::new(low, high, 1.0))),
        ),
    );
    if polar {
        config.set_polar(Some(
            renderer::PolarOptions::default().with_inner_radius_fraction(0.3),
        ));
    }
    (config, vec![segment(series, "gene.seg")])
}

/// The `cells` scene's polygons (#650), as `value_label_measure.rs`
/// uploads them: the ragged x values and offsets, the y column and a
/// category per cell.
fn cells_columns() -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
    let (mut xs, mut ys, mut offsets, mut cat) = (Vec::new(), Vec::new(), vec![0.0], Vec::new());
    for k in 0..2000usize {
        let (cx, cy) = ((k % 50) as f64 + 0.5, (k / 50) as f64 + 0.5);
        let ring = |xs: &mut Vec<f64>, ys: &mut Vec<f64>, radius: f64| {
            for v in 0..6 {
                let a = std::f64::consts::TAU * v as f64 / 6.0;
                xs.push(cx + radius * a.cos());
                ys.push(cy + radius * a.sin());
            }
        };
        ring(&mut xs, &mut ys, 0.48);
        if k % 5 == 0 {
            xs.push(f64::NAN);
            ys.push(f64::NAN);
            ring(&mut xs, &mut ys, 0.2);
        }
        offsets.push(xs.len() as f64);
        cat.push((k * 7 % 8) as f64);
    }
    (xs, offsets, ys, cat)
}

fn cells(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 50.0;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = 40.0;
    }
    let categories: std::sync::Arc<[renderer::PolygonCategory]> = (0..8)
        .map(|k| {
            renderer::PolygonCategory::new(
                format!("type {k}"),
                Color::from_rgb8(40 + 25 * k as u8, 200 - 20 * k as u8, 120),
            )
        })
        .collect();
    let series = SeriesConfig::new(
        "cells",
        "cells.x",
        "cells.y",
        DataRenderType::Polygons(
            renderer::PolygonSeries::new(Color::from_rgb8(90, 90, 90))
                .with_color_by(renderer::PolygonColor::Category {
                    column: "cells.cat".into(),
                    categories,
                })
                .with_fill_opacity(0.8)
                .with_outline(Some(renderer::PolygonOutline::new(1.0))),
        ),
    );
    (config, vec![series])
}

/// The `edges` scene's columns (#669): 1,000 nodes on a 40 × 25 grid, and
/// edges as `f32` node rows: 2,000 straight with a bar head, 1,000 bent
/// with an arrow head.
fn edge_columns() -> (Vec<f64>, Vec<f64>, [Vec<f32>; 4]) {
    let xs: Vec<f64> = (0..1000).map(|k| (k % 40) as f64 + 0.5).collect();
    let ys: Vec<f64> = (0..1000).map(|k| (k / 40) as f64 + 0.5).collect();
    let mut rows: [Vec<f32>; 4] = Default::default();
    for k in 0..3000usize {
        let (a, b) = (k % 1000, (k * 37 + 11) % 1000);
        let (s, t) = if k < 2000 { (0, 1) } else { (2, 3) };
        rows[s].push(a as f32);
        rows[t].push(b as f32);
    }
    (xs, ys, rows)
}

fn edges_scene(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 40.0;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = 25.0;
    }
    let edges = |id: &str, style: renderer::EdgeSeries| {
        SeriesConfig::new(
            id,
            format!("{id}.src"),
            format!("{id}.dst"),
            DataRenderType::Edges(style),
        )
    };
    let series = vec![
        edges(
            "edges.links",
            renderer::EdgeSeries::new("edges.nodes", Color::from_rgb8(60, 70, 90), 1.2)
                .with_head(renderer::EdgeHead::Bar),
        ),
        edges(
            "edges.bent",
            renderer::EdgeSeries::new("edges.nodes", Color::from_rgb8(200, 40, 40), 1.2)
                .with_head(renderer::EdgeHead::Arrow)
                .with_bend(0.3),
        ),
        SeriesConfig::scatter("edges.nodes", "edges.x", "edges.y")
            .marker(renderer::data_config::ScatterShape::CircleFilled, 6.0),
    ];
    (config, series)
}

/// The `polygon-ring` scene's vertices (#650): one ring of 5,000 vertices
/// of radius 18 around `(25, 20)` and a hole of 500 of radius 6, joined by
/// a NaN vertex, as one polygon.
fn polygon_ring_columns() -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for (n, radius) in [(5_000usize, 18.0f64), (500, 6.0)] {
        if !xs.is_empty() {
            xs.push(f64::NAN);
            ys.push(f64::NAN);
        }
        for v in 0..n {
            let a = std::f64::consts::TAU * v as f64 / n as f64;
            xs.push(25.0 + radius * a.cos());
            ys.push(20.0 + radius * a.sin());
        }
    }
    let offsets = vec![0.0, xs.len() as f64];
    (xs, offsets, ys)
}

fn polygon_ring(config: Config) -> (Config, Vec<SeriesConfig>) {
    let (config, _) = cells(config);
    let series = SeriesConfig::new(
        "ring",
        "ring.x",
        "ring.y",
        DataRenderType::Polygons(
            renderer::PolygonSeries::new(Color::from_rgb8(40, 110, 200))
                .with_fill_opacity(0.8)
                .with_outline(Some(renderer::PolygonOutline::new(1.0))),
        ),
    );
    (config, vec![series])
}

/// The `tiles` scene's columns (#648): 200 entries over 40 samples and 10
/// genes, three glyphs.
fn tile_columns() -> Vec<(&'static str, Vec<f64>)> {
    vec![
        ("tile.col", (0..200).map(|i| f64::from(i % 40)).collect()),
        (
            "tile.row",
            (0..200).map(|i| f64::from((i * 7) % 10)).collect(),
        ),
        ("tile.glyph", (0..200).map(|i| f64::from(i % 3)).collect()),
    ]
}

/// `tiles` (#648): an oncoprint tile matrix of 40 samples by 10 genes, 200
/// entries of three glyphs over grey background cells.
fn tiles(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{TileGlyph, TileMatrixSeries};
    let names = |prefix: &str, n: usize| -> std::sync::Arc<[Category]> {
        (0..n)
            .map(|i| Category::new(format!("{prefix}{i}"), format!("{prefix}{i}")))
            .collect()
    };
    config.bottom_x.categories = Some(names("s", 40));
    config.left_y.categories = Some(names("g", 10));
    let series = SeriesConfig::new(
        "tiles",
        "tile.col",
        "tile.row",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(vec![
                TileGlyph::new("Amplification", Color::from_rgb8(200, 40, 40)),
                TileGlyph::new("Deletion", Color::from_rgb8(40, 40, 200)),
                TileGlyph::new("Missense", Color::from_rgb8(40, 160, 40)).with_bounds([
                    0.0,
                    1.0 / 3.0,
                    1.0,
                    2.0 / 3.0,
                ]),
            ])
            .with_glyph_column(Some("tile.glyph".into()))
            .with_background(Some(Color::from_rgb8(220, 220, 220)))
            .with_cell_gap([2.0, 2.0]),
        ),
    );
    (config, vec![series])
}

/// The logos' positions and letters (#671).
fn logo_size(name: &str) -> (usize, usize) {
    if name == "logo" {
        (16, 4)
    } else {
        (30_000, 20)
    }
}

/// The logos' columns: the positions and each letter's heights, a
/// different order at each position.
fn logo_columns(name: &str) -> Vec<(String, Vec<f64>)> {
    let (positions, letters) = logo_size(name);
    let mut columns = vec![(
        "logo.pos".to_string(),
        (0..positions).map(|p| p as f64).collect(),
    )];
    for k in 0..letters {
        columns.push((
            format!("logo.{k}"),
            (0..positions)
                .map(|p| (((p * 7 + k * 13) % letters) + 1) as f64 / (letters * 5) as f64)
                .collect(),
        ));
    }
    columns
}

/// `logo` and `logo-large` (#671): letter bar series stacked by size.
fn logo(name: &str, mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::StackOrder;
    let (positions, letters) = logo_size(name);
    config.bottom_x.categories = Some(categories(positions));
    config.bottom_x.label_style.visible = false;
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Stacked)
            .with_group_width(0.95)
            .with_stack_order(StackOrder::Ascending),
    ));
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = 2.2;
    }
    let series = "ACDEFGHIKLMNPQRSTVWY"
        .chars()
        .take(letters)
        .enumerate()
        .map(|(k, letter)| {
            SeriesConfig::new(
                letter.to_string(),
                "logo.pos",
                format!("logo.{k}"),
                DataRenderType::CategoryBars(
                    CategoryBarSeries::new(Color::from_rgb8((k * 12) as u8, 60, 200))
                        .with_style(
                            renderer::CategoryBarStyle::new()
                                .with_material(renderer::Material::Flat)
                                .with_corner_radius(0.0)
                                .with_outline(false),
                        )
                        .with_letter(Some(letter)),
                ),
            )
        })
        .collect();
    (config, series)
}

/// `tile-letters` (#672): a dense tile matrix of 60 by 12 residue letters.
fn tile_letters(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{TileGlyph, TileMatrixSeries, TileShape};
    config.bottom_x.categories = Some(categories(60));
    config.left_y.categories = Some(categories(12));
    config.bottom_x.label_style.visible = false;
    let series = SeriesConfig::new(
        "letters",
        "",
        "",
        DataRenderType::TileMatrix(
            TileMatrixSeries::new(
                "ACDEFGHIKLMNPQRSTVWY"
                    .chars()
                    .map(|c| {
                        TileGlyph::new(c.to_string(), Color::from_rgb8(30, 30, 40))
                            .with_shape(TileShape::Letter(c))
                    })
                    .collect::<Vec<_>>(),
            )
            .with_glyph_column(Some("tile.residue".into()))
            .with_dense_columns(Some(60)),
        ),
    );
    (config, vec![series])
}

fn now() -> f64 {
    js_sys::eval("performance.now()").unwrap().as_f64().unwrap()
}

#[wasm_bindgen_test(async)]
async fn first_frame_and_first_pick() {
    let name = option_env!("FIGGY_MEASURE_SCENE").unwrap_or("radar-labels");
    let mut chart = PageChart::create(canvas()).await.unwrap();
    chart.first_frame_ready().await.unwrap();
    let lanes = option_env!("FIGGY_MEASURE_LANES").unwrap_or("f64");
    let scene_columns = match name {
        "line" => line_columns(),
        "xy" => xy_columns(),
        "points-linear" | "points-probability" | "points-mercator" | "points-genomic"
        | "points-highlight" => points_columns(),
        "vector-fit" => vector_columns(),
        "track-linear" | "track-genomic" | "track-compressed" | "genes-linear"
        | "genes-genomic" | "genes-polar" => genomic_columns(),
        "ribbon-bands" | "ribbon-genomic" | "ribbon-chords" | "ribbon-arcs" => ribbon_columns(),
        "tiles" => tile_columns(),
        _ => Vec::new(),
    };
    for (k, (id, values)) in scene_columns.into_iter().enumerate() {
        let single = match lanes {
            "f32" => true,
            "mixed" => k % 2 == 1,
            _ => false,
        };
        if single {
            let values: Vec<f32> = values.iter().map(|&v| v as f32).collect();
            chart.register_column_f32(id, &values).unwrap();
        } else {
            chart.register_column_f64(id, &values).unwrap();
        }
    }
    for (id, values) in [
        ("cat", vec![0.0, 1.0, 2.0, 3.0]),
        ("radar.a", vec![0.6, 0.5, 0.7, 0.4]),
        ("radar.b", vec![0.3, 0.53, 0.7, 0.405]),
        ("pos", vec![0.0, 1.0, 2.0]),
        ("one", vec![10.0, 20.0, 5.0]),
        ("two", vec![20.0, 10.0, 15.0]),
        ("err", vec![2.0, 3.0, 1.5]),
    ]
    .into_iter()
    .chain(candle_columns())
    {
        chart.register_column_f64(id, &values).unwrap();
    }
    if name == "logo" || name == "logo-large" {
        for (id, values) in logo_columns(name) {
            chart.register_column_f64(&id, &values).unwrap();
        }
    }
    if name == "tile-letters" {
        let residues: Vec<f64> = (0..720).map(|i| f64::from((i * 7) % 20)).collect();
        chart
            .register_column_f64("tile.residue", &residues)
            .unwrap();
    }
    if name == "cells" {
        let (xs, offsets, ys, cat) = cells_columns();
        chart.register_ragged("cells.x", &xs, &offsets).unwrap();
        chart.register_column_f64("cells.y", &ys).unwrap();
        chart.register_column_f64("cells.cat", &cat).unwrap();
    }
    if name == "edges" {
        let (xs, ys, rows) = edge_columns();
        chart.register_column_f64("edges.x", &xs).unwrap();
        chart.register_column_f64("edges.y", &ys).unwrap();
        for (id, values) in [
            "edges.links.src",
            "edges.links.dst",
            "edges.bent.src",
            "edges.bent.dst",
        ]
        .into_iter()
        .zip(&rows)
        {
            chart.register_column_f32(id, values).unwrap();
        }
    }
    if name == "polygon-ring" {
        let (xs, offsets, ys) = polygon_ring_columns();
        chart.register_ragged("ring.x", &xs, &offsets).unwrap();
        chart.register_column_f64("ring.y", &ys).unwrap();
    }
    if name.starts_with("tree") {
        let (parents, distances) = tree_columns();
        chart.register_tree("tree.nodes", &parents).unwrap();
        chart
            .register_column_f64("tree.distance", &distances)
            .unwrap();
        // Each node's code: its row's quarter of the tree.
        let clade: Vec<f64> = (0..parents.len())
            .map(|v| (v * 4 / parents.len()) as f64)
            .collect();
        chart.register_column_f64("tree.clade", &clade).unwrap();
    }
    if name == "heatmap" || name == "hic-diagonal" || name == "rgb-image" || name == "channel-image"
    {
        for (id, values) in hic_columns() {
            chart.register_column_f64(&id, &values).unwrap();
        }
    }
    if name == "contours-mercator" {
        for (id, values) in contour_columns() {
            chart.register_column_f64(&id, &values).unwrap();
        }
    }
    if name == "fish" {
        let rows = fish_rows();
        chart
            .register_fish("fish.rows", &rows, FISH_TIMES as u32)
            .unwrap();
        let times: Vec<f64> = (0..FISH_TIMES).map(|t| t as f64).collect();
        chart.register_column_f64("fish.time", &times).unwrap();
        let clones = rows.len() / (FISH_TIMES + 1);
        let cat: Vec<f64> = (0..clones).map(|c| (c % 8) as f64).collect();
        chart.register_column_f64("fish.cat", &cat).unwrap();
    }
    if name == "points-highlight" {
        let rows: Vec<u32> = (0..1000).step_by(8).collect();
        chart
            .page
            .upsert_row_set("hl", js_sys::Uint32Array::from(&rows[..]))
            .unwrap();
    }
    if matches!(name, "hexbin" | "heatmap-cells" | "heatmap-styled") {
        for (k, (id, values)) in hex_columns().into_iter().enumerate() {
            if lanes == "f32" || (lanes == "mixed" && k % 2 == 1) {
                let values: Vec<f32> = values.iter().map(|&v| v as f32).collect();
                chart.register_column_f32(&id, &values).unwrap();
            } else {
                chart.register_column_f64(&id, &values).unwrap();
            }
        }
    }
    let current: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    let mut base = renderer::default::default_config();
    base.chart_area = current.chart_area;
    let (config, series) = scene(name, base);
    // The first complete frame: `first_frame_ready` after the series is set.
    let started = now();
    chart
        .set_config_json(&serde_json::to_string(&config).unwrap())
        .unwrap();
    chart
        .set_series_json(&serde_json::to_string(&series).unwrap())
        .unwrap();
    chart.first_frame_ready().await.unwrap();
    let first_frame = now() - started;
    // A later frame: the value axis' top moved, so the labels and the
    // series are placed again with every pipeline compiled.
    let mut moved: Config = serde_json::from_str(&chart.get_config_json().unwrap()).unwrap();
    if name == "line" || name.starts_with("points-") || name == "track-linear" {
        moved.bottom_x.min += 0.2;
        moved.bottom_x.max += 0.2;
    } else {
        for axis in [&mut moved.left_y, &mut moved.right_y] {
            axis.max *= 1.05;
        }
    }
    let started = now();
    chart
        .set_config_json(&serde_json::to_string(&moved).unwrap())
        .unwrap();
    chart.frame().unwrap();
    chart.wait_submitted_work().await.unwrap();
    let later_frame = now() - started;
    // The picker's own pipelines (gate, reduce, nearest datum) first, so
    // the first pick's time is the series' typed kernels: the first frame
    // overlaps the picker's warm-up by a scene-dependent amount.
    let started = now();
    chart.prewarm_gpu_picking().await.unwrap();
    let picker = now() - started;
    // The first typed pick: at the middle of the plot, which runs the
    // series' value label kernel.
    let area = moved.chart_area.0;
    let started = now();
    let picked = chart
        .pick_data(
            area.x as f32 + area.width as f32 * 0.5,
            area.y as f32 + area.height as f32 * 0.4,
            6.0,
        )
        .await
        .unwrap();
    let first_pick = now() - started;
    // The GPU extent of the fit (#712): the first compiles the extent
    // kernel, the later one reuses it.
    let mut fit = String::new();
    if name == "vector-fit" {
        let started = now();
        chart.auto_fit_all(0.05).await.unwrap();
        let first = now() - started;
        let started = now();
        chart.auto_fit_all(0.05).await.unwrap();
        let later = now() - started;
        fit = format!(" first_fit_ms={first:.1} later_fit_ms={later:.1}");
    }
    // The PNG and PDF exports after the screen drew (#795), where
    // `FIGGY_MEASURE_EXPORTS` is set at build time: the first builds the
    // export's pipelines, the later one builds them again over the
    // modules the first kept.
    if option_env!("FIGGY_MEASURE_EXPORTS").is_some() {
        // With `FIGGY_MEASURE_PREPARE` too, `prepareExport` runs first and
        // the first export draws with what it kept.
        if option_env!("FIGGY_MEASURE_PREPARE").is_some() {
            let started = now();
            chart.prepare_export(1.0).await.unwrap();
            fit += &format!(" prepare_ms={:.1}", now() - started);
        }
        let mut times = Vec::new();
        for _ in 0..2 {
            let started = now();
            chart.export_png(1.0).await.unwrap();
            times.push(now() - started);
        }
        let started = now();
        chart.export_pdf(1.0).await.unwrap();
        times.push(now() - started);
        fit += &format!(
            " first_png_ms={:.1} later_png_ms={:.1} pdf_ms={:.1}",
            times[0], times[1], times[2]
        );
    }
    let status = chart.gpu_memory_status().unwrap();
    let pool = js_sys::Reflect::get(&status, &"pool".into()).unwrap();
    let pool_bytes = js_sys::Reflect::get(&pool, &"used_bytes".into())
        .unwrap()
        .as_f64()
        .unwrap_or(f64::NAN);
    let line = format!(
        "MEASURE scene={name} lanes={lanes} first_frame_ms={first_frame:.1} later_frame_ms={later_frame:.1} picker_ms={picker:.1} first_pick_ms={first_pick:.1} picked={} pool_bytes={pool_bytes}{fit}",
        !picked.is_undefined()
    );
    console_log!("{line}");
    let _ = js_sys::eval(&format!(
        "document.querySelector('#output').textContent += '\\n{line}\\n'"
    ));
}

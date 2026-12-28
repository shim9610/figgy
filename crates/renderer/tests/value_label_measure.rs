//! First-frame, later-frame and first-pick measurements of value labels
//! (#626) and of candle wicks (#688, scenes `candles` and `candles-inked`),
//! recorded in `ci/shader-compilation.md`. Run one scene per
//! process, so every run compiles from nothing, with Mesa's shader cache
//! off:
//!
//! ```sh
//! for scene in radar-labels bars-labels radar-plain; do
//!   for run in 1 2 3; do
//!     MESA_SHADER_CACHE_DISABLE=true FIGGY_MEASURE_SCENE=$scene \
//!       cargo test --release -p figgy-renderer --test value_label_measure -- --ignored --nocapture
//!   done
//! done
//! ```
//!
//! `radar-labels` is a radar chart of two series over four categories, each
//! labelled with its values (the egui radar test's scene); `bars-labels` two
//! grouped category bar series over three categories with their values
//! outside the bars; `radar-plain` the radar chart without labels, the
//! control. `hexbin` (#692) is a hexagonal grid of 200 × 150 cells, whose
//! first frame runs the GPU lattice check. `points-linear`,
//! `points-probability` and `points-mercator` (#699) are 1,000 markers on a
//! linear, a normal probability and a Web Mercator y axis; their scenes also
//! time the SVG export with vector data marks (#752), whose first run
//! compiles the marker emit, then the PDF export with marks and both file
//! sizes (phase 6). `bars-flat` (the `bars-labels` bars, flat
//! with rounded corners and an outline, no labels; `bars-errors` the same
//! bars with symmetric error bars, #902) and `histogram-bins`
//! (256 bordered bins), with `candles`, time it too where
//! `FIGGY_MEASURE_MARKS` is set (#752 phase 3), as do `box-plots` (two flat
//! notched box series over eight categories with means and outliers) and
//! `violins` (split violins over eight categories with a box and 4,000 raw
//! points) (#752 phase 4). `rose-labels` (#714) is the `bars-labels` bars
//! as a grouped rose with automatic labels, one wedge at the ring;
//! `vector-fit` (#712) 1,000 data-scaled arrows centred on their anchors,
//! whose scene also times the GPU extent of the fit (the first compiles
//! the extent kernel) before its first frame. `track-linear` and
//! `track-genomic` (#645) are a
//! dashed line of 4,096 samples filled to a baseline on a linear x and on a
//! genomic x of four segments; `genes-linear` and `genes-genomic` 1,000
//! horizontal range bars with whiskers on four tracks, on the same two x
//! axes; `track-compressed` (#670) the genomic track with two kept
//! intervals in each segment and the rest squeezed; `genes-polar` (#666)
//! the genomic genes without whiskers on a polar chart, as annular
//! sectors. `ribbon-bands`, `ribbon-genomic`, `ribbon-chords` and
//! `ribbon-arcs` (#649) are 1,000 ribbons: bands between two lanes on a
//! linear and on a genomic x, chords on a polar chart, and dashed arcs
//! over one lane.
//! `cells` (#650) is 2,000 hexagonal polygons (every fifth with a
//! hexagonal hole) coloured by eight categories, with an outline;
//! `polygon-ring` (#650) one polygon of 5,000 vertices with a hole of 500
//! over most of the plot, which the edge index serves.
//! `edges` (#669) is 1,000 nodes and 3,000 edges: 2,000 straight with a
//! bar head and 1,000 bent with an arrow head.
//! `tiles` (#648) is an oncoprint tile matrix of 40 samples by 10
//! genes: 200 entries of three glyphs over grey background cells.
//! `tree` (#646) is a balanced binary tree of 512 leaves (1,023 nodes)
//! drawn as elbow edges.
//! `fish` (#674) is 364 clones of a six-level ternary tree over 24 times
//! as one centred fish series.
//! drawn as elbow edges; `tree-colors` (#664) draws it with each node's
//! edge in one of four colours by a code column; `tree-leaders` (#664)
//! draws it with dotted tip leaders.
//! `heatmap` (#663) is a 200 × 200 grid heatmap,
//! `hic-diagonal` the same matrix turned 45° (`FieldProjection::Diagonal`).
//! `rgb-image` (#662) reads that matrix as each channel of an RGB image and
//! `channel-image` as four channels of a channel image, each with its own
//! colour and window.
//! `contours-mercator` is a 64 x 48 grid filled and contoured at five
//! levels on a Web Mercator y axis (the full shader set): its first pick
//! compiles the field contour pick.
//! `heatmap-cells` (#792) is the `hexbin` counts as a flat
//! heat map of 200 × 150 rectangular cells; with `FIGGY_MEASURE_MARKS` it
//! times the SVG and PDF exports with marks too.

use test_gpu::BlockOn as _;
#[path = "support/gpu.rs"]
mod test_gpu;
use renderer::config::{Category, TickVisibility};
use renderer::data_config::{
    BarErrors, BarGroups, BoxPlotSeriesLabels, BoxPlotStyle, BoxPoints, BoxPointsStyle,
    CategoryBarDirection, CategoryBarLabels, CategoryBarMode, CategoryBarSeriesLabels, RangeColor,
    RangeWhiskers, Violin, ViolinBody, ViolinHalf, ViolinStyle,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    BOX_PLOT_RECORD, BoxSeries, CategoryBarSeries, Chart, Color, ColumnSource, Config,
    DataErrorBarStyleConfig, DataRenderType, ErrorRef, GpuPickRequest, PolarOptions, RadarLabels,
    RadarPolygonSeries, RadarSeriesLabels, RaggedSource, RecordSource, Renderer, RendererDevice,
    SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;

fn categories(n: usize) -> std::sync::Arc<[Category]> {
    (0..n)
        .map(|i| Category::new(format!("c{i}"), format!("C{i}")))
        .collect()
}

fn base_config() -> Config {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.bottom_x.tick = TickVisibility::None;
    config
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

/// The `heatmap-cells` scene (#792): the `hexbin` counts as a flat heat map of
/// rectangular cells centred on uniform coordinates.
fn heatmap_cells(config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::data_config::{DataRenderType as D, GridLayout};
    let (config, mut series) = hexbin(config);
    if let D::Field(field) = &mut series[0].render_type {
        field.matrix = field.matrix.clone().with_grid_layout(GridLayout::Centers);
    }
    series[0].y_column = "hy.rect".into();
    (config, series)
}

/// The `heatmap` and `hic-diagonal` scenes' matrix (#663): `HIC_BINS`
/// bins of width 1 on centres, read by both coordinate columns, with a
/// contact-like decay from the diagonal.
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
    use renderer::data_config::{FieldFillConfig, FieldSeries, FillMode, MatrixRef, Shading};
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
    let matrix = MatrixRef::new(ids, renderer::data_config::MatrixOrientation::ColumnsAreX);
    let mut field = FieldSeries::new(matrix).with_fill(Some(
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

/// The `points-*` scenes (#699): a line with markers through 1,000 rows on
/// a linear, a normal probability or a Web Mercator y axis. The first is
/// drawn by the basic shader set, the other two by the full one.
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
        "points-linear" | "points-genomic" => (AxisScale::Linear, 0.0, 10.0, "plin"),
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
    (config, vec![series])
}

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

/// The `tree` scene's tree (#646): a balanced binary tree of 512 leaves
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
    let series = SeriesConfig::new(
        "tree",
        "tree.distance",
        "tree.nodes",
        DataRenderType::Tree(
            renderer::hierarchy::TreeSeries::new(line)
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
                .with_tip_leaders(leaders.then_some(leader)),
        ),
    );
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

/// A coverage track or gene models (#645) on a linear x over 0..10 or on a
/// genomic x of four segments of 2.5 (the same drawn coordinates).
/// The `flow-sankey` scene's links (#678): each node of stages 0-2 sends
/// 20 links to nodes of the next stage.
#[cfg(feature = "ribbon")]
fn flow_columns() -> (Vec<u32>, Vec<u32>, Vec<f64>) {
    let (mut from, mut to, mut weight) = (Vec::new(), Vec::new(), Vec::new());
    for stage in 0..3u32 {
        for node in 0..50u32 {
            for k in 0..20u32 {
                from.push(stage * 50 + node);
                to.push((stage + 1) * 50 + (node * 7 + k * 3) % 50);
                weight.push(1.0 + f64::from((node + k) % 5));
            }
        }
    }
    (from, to, weight)
}

/// A Sankey of [`flow_columns`] (#678): links in their source's colour,
/// named nodes.
#[cfg(feature = "ribbon")]
fn flow_scene(mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::{FlowColor, FlowLayout, FlowNode, FlowPart, RibbonSeries, SankeyLayout};
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 3.2;
    for axis in [&mut config.left_y, &mut config.right_y] {
        axis.min = 0.0;
        axis.max = 700.0;
    }
    let nodes: Vec<FlowNode> = (0..200u32)
        .map(|k| FlowNode::new(Color::from_rgb8((k * 37 % 255) as u8, 90, 160)).with_stage(k / 50))
        .collect();
    let mut links = RibbonSeries::flow_links("flow", "nodes", Color::from_rgb8(40, 90, 200));
    if let Some(flow) = links.flow.as_mut()
        && let FlowPart::Links { color, .. } = &mut flow.part
    {
        *color = FlowColor::Source;
    }
    let names = (0..200).map(|k| format!("n{k}")).collect();
    let node_series =
        RibbonSeries::flow_nodes("flow", nodes, FlowLayout::Sankey(SankeyLayout::new()))
            .with_flow_names(names);
    (
        config,
        vec![
            SeriesConfig::of_kind("links", "", "", DataRenderType::Ribbon(links)),
            SeriesConfig::of_kind("nodes", "", "", DataRenderType::Ribbon(node_series)),
        ],
    )
}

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

/// The `histogram-bins` scene's columns (#752): 256 bins.
fn histogram_columns() -> Vec<(&'static str, Vec<f64>)> {
    vec![
        (
            "hist.edges",
            (0..=256).map(|i| f64::from(i) / 32.0).collect(),
        ),
        (
            "hist.counts",
            (0..256)
                .map(|i| 4.0 + 3.0 * (f64::from(i) * 0.05).sin() + (f64::from(i) * 0.7).cos())
                .collect(),
        ),
    ]
}

/// The `xy-*` scenes' columns (#752): the web timing's `xy` scene, 4,096
/// samples of a sine and its error, placed in (0, 1) for the probability
/// axis.
fn xy_columns() -> Vec<(&'static str, Vec<f64>)> {
    let n = 4096;
    let x: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let y = x
        .iter()
        .map(|x| 0.5 + 0.4 * (x / n as f64 * 12.0).sin())
        .collect();
    let err = (0..n).map(|i| 0.01 + (i % 7) as f64 * 0.005).collect();
    vec![("xy.x", x), ("xy.y", y), ("xy.err", err)]
}

/// One series with a line filled to a baseline, markers and y error bars,
/// on a linear (basic shader set) or probability (full set) y axis.
fn xy(name: &str, mut config: Config) -> (Config, Vec<SeriesConfig>) {
    use renderer::config::{AxisScale, ProbabilityScale};
    use renderer::data_config::{
        DataErrorBarStyleConfig, DataLineStyleConfig, DataScatterStyleConfig, ErrorBars, ErrorRef,
        ScatterShape, XySeries,
    };
    config.bottom_x.min = 0.0;
    config.bottom_x.max = 4096.0;
    for axis in [&mut config.left_y, &mut config.right_y] {
        if name == "xy-probability" {
            axis.scale = AxisScale::Probability(ProbabilityScale::Normal);
            axis.min = 0.01;
            axis.max = 0.99;
        } else {
            axis.min = 0.0;
            axis.max = 1.0;
        }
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
                .with_line_color(Color::from_rgb8(200, 40, 40))
                .with_line_width(2.0)
                .with_fill(Some(renderer::LineFill::ToBaseline(0.5))),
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

fn scene(name: &str) -> (Config, Vec<SeriesConfig>) {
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
            let mut config = base_config();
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
        #[cfg(feature = "tile_matrix")]
        "tiles" => {
            use renderer::data_config::{TileGlyph, TileMatrixSeries};
            let mut config = base_config();
            config.bottom_x.categories = Some(categories(40));
            config.left_y.categories = Some(categories(10));
            let series =
                SeriesConfig::new(
                    "tiles",
                    "tile.col",
                    "tile.row",
                    DataRenderType::TileMatrix(
                        TileMatrixSeries::new(vec![
                            TileGlyph::new("Amplification", Color::from_rgb8(200, 40, 40)),
                            TileGlyph::new("Deletion", Color::from_rgb8(40, 40, 200)),
                            TileGlyph::new("Missense", Color::from_rgb8(40, 160, 40))
                                .with_bounds([0.0, 1.0 / 3.0, 1.0, 2.0 / 3.0]),
                        ])
                        .with_glyph_column(Some("tile.glyph".into()))
                        .with_background(Some(Color::from_rgb8(220, 220, 220)))
                        .with_cell_gap([2.0, 2.0]),
                    ),
                );
            (config, vec![series])
        }
        // A DNA logo of 16 positions (#671): four letter bar series
        // stacked by size; `logo-large` 30,000 positions by 20 letters.
        #[cfg(feature = "sequence")]
        "logo" | "logo-large" => {
            use renderer::data_config::StackOrder;
            let (positions, letters) = if name == "logo" {
                (16, 4)
            } else {
                (30_000, 20)
            };
            let mut config = base_config();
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
        // An alignment's residue letters (#672): a dense tile matrix of 60
        // columns by 12 rows, each cell's letter its residue.
        #[cfg(all(feature = "tile_matrix", feature = "sequence"))]
        "tile-letters" => {
            use renderer::data_config::{TileGlyph, TileMatrixSeries, TileShape};
            let mut config = base_config();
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
        "bars-labels" => {
            let mut config = base_config();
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
                            .with_label_format(Default::default()),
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
            let mut config = base_config();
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
        "vector-fit" => vector_fit(base_config()),
        "candles" | "candles-inked" => candles(name, base_config()),
        "hexbin" => hexbin(base_config()),
        "heatmap-cells" => heatmap_cells(base_config()),
        "heatmap" => hic(base_config(), false),
        "hic-diagonal" => hic(base_config(), true),
        "rgb-image" => image_scene(base_config(), false),
        "channel-image" => image_scene(base_config(), true),
        "contours-mercator" => contours(base_config()),
        "points-linear" | "points-probability" | "points-mercator" | "points-genomic" => {
            points(name, base_config())
        }
        "xy-linear" | "xy-probability" => xy(name, base_config()),
        "edges" => edges_scene(base_config()),
        "cells" => cells(base_config()),
        "polygon-ring" => polygon_ring(base_config()),
        "track-linear" | "track-genomic" | "track-compressed" | "genes-linear"
        | "genes-genomic" | "genes-polar" => genomic_scene(name, base_config()),
        #[cfg(feature = "ribbon")]
        "ribbon-bands" | "ribbon-genomic" | "ribbon-chords" | "ribbon-arcs" => {
            ribbon_scene(name, base_config())
        }
        #[cfg(feature = "ribbon")]
        "flow-sankey" => flow_scene(base_config()),
        "fish" => fish_scene(base_config()),
        "tree" | "tree-colors" | "tree-leaders" => {
            tree_scene(base_config(), name == "tree-colors", name == "tree-leaders")
        }
        // Flat bars without labels, which the SVG export with marks writes
        // (#752): `bars-flat` the `bars-labels` bars with rounded corners
        // and an outline, `histogram-bins` 256 bordered bins.
        "bars-flat" | "bars-stacked" | "bars-errors" => {
            let mut config = base_config();
            config.bottom_x.categories = Some(categories(3));
            config.set_bar_groups(Some(
                BarGroups::new()
                    .with_mode(if name == "bars-stacked" {
                        CategoryBarMode::Stacked
                    } else {
                        CategoryBarMode::Grouped
                    })
                    .with_direction(CategoryBarDirection::Vertical)
                    .with_group_width(0.8)
                    .with_bar_gap(4.0),
            ));
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = 0.0;
                axis.max = 25.0;
            }
            let style = renderer::CategoryBarStyle::new()
                .with_material(renderer::Material::Flat)
                .with_corner_radius(6.0)
                .with_outline(true)
                .with_outline_width(1.5);
            let bars = |id: &str| {
                SeriesConfig::new(
                    id,
                    "pos",
                    id,
                    DataRenderType::CategoryBars(
                        CategoryBarSeries::new(Color::from_rgb8(40, 80, 200))
                            .with_style(style.clone())
                            .with_labels(CategoryBarSeriesLabels::new())
                            .with_label_format(Default::default())
                            .with_errors((name == "bars-errors").then(|| {
                                BarErrors::new(
                                    ErrorRef::Symmetric {
                                        column: "err".into(),
                                    },
                                    DataErrorBarStyleConfig::new(),
                                )
                            })),
                    ),
                )
            };
            (config, vec![bars("one"), bars("two")])
        }
        // Box plots and violins, which the SVG export with marks writes
        // (#752 phase 4).
        "box-plots" | "violins" => {
            let mut config = base_config();
            config.bottom_x.categories = Some(categories(BOX_GROUPS));
            config.set_bar_groups(Some(
                BarGroups::new()
                    .with_mode(CategoryBarMode::Grouped)
                    .with_direction(CategoryBarDirection::Vertical)
                    .with_group_width(0.8)
                    .with_bar_gap(4.0),
            ));
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = 0.0;
                axis.max = 100.0;
            }
            let style = BoxPlotStyle::new()
                .with_material(renderer::Material::Flat)
                .with_corner_radius(3.0)
                .with_outline(true)
                .with_outline_width(1.5)
                .with_notched(name == "box-plots")
                .with_show_mean(true)
                .with_show_outliers(true);
            let boxes = |color: Color| {
                BoxSeries::new(color)
                    .with_style(style.clone())
                    .with_labels(BoxPlotSeriesLabels::default())
                    .with_outliers(Some("bx.outliers".into()))
            };
            let series = if name == "box-plots" {
                vec![
                    SeriesConfig::new(
                        "one",
                        "bx.pos",
                        "bx.one",
                        DataRenderType::BoxPlot(boxes(Color::from_rgb8(220, 70, 60))),
                    ),
                    SeriesConfig::new(
                        "two",
                        "bx.pos",
                        "bx.two",
                        DataRenderType::BoxPlot(boxes(Color::from_rgb8(60, 110, 220))),
                    ),
                ]
            } else {
                let half = |curve: &str, fill: Color| {
                    ViolinHalf::new(curve, format!("{curve}.density"), 1.0).with_style(
                        ViolinStyle::new()
                            .with_fill(Some(fill))
                            .with_outline(true)
                            .with_outline_width(1.5),
                    )
                };
                let body = ViolinBody::Split {
                    low: Some(half("vl.lo", Color::from_rgb8(230, 150, 150))),
                    high: Some(half("vl.hi", Color::from_rgb8(150, 210, 150))),
                };
                vec![SeriesConfig::new(
                    "v",
                    "bx.pos",
                    "bx.one",
                    DataRenderType::BoxPlot(
                        boxes(Color::from_rgb8(240, 240, 240))
                            .with_violin(Some(Violin::new(body).with_box_width(0.25)))
                            .with_points(Some(
                                BoxPoints::new("pt.cat", "pt.value").with_style(
                                    BoxPointsStyle::new()
                                        .with_color(Color::from_rgb8(230, 120, 20))
                                        .with_size(3.0)
                                        .with_jitter(0.6),
                                ),
                            )),
                    ),
                )]
            };
            (config, series)
        }
        "histogram-bins" => {
            let mut config = base_config();
            config.bottom_x.min = 0.0;
            config.bottom_x.max = 8.0;
            for axis in [&mut config.left_y, &mut config.right_y] {
                axis.min = 0.0;
                axis.max = 9.0;
            }
            let series = SeriesConfig::new(
                "hist",
                "hist.edges",
                "hist.counts",
                DataRenderType::Histogram(
                    renderer::HistogramSeries::new().with_bar(
                        renderer::data_config::DataBarStyleConfig::new()
                            .with_fill_color(Color::from_rgb8(90, 140, 220))
                            .with_border_color(Color::from_rgb8(20, 30, 60))
                            .with_border_width(1.0)
                            .with_baseline(0.0),
                    ),
                ),
            );
            (config, vec![series])
        }
        other => panic!("scene {other}"),
    }
}

/// The `cells` scene's polygons (#650): a 50 × 40 grid of hexagons over
/// `0..50 × 0..40`, every fifth with a hole, and a category per cell.
fn upload_cells(r: &mut Renderer) {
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
    r.upsert_ragged(
        "cells.x",
        &RaggedSource {
            values: &xs,
            offsets: &offsets,
        },
    )
    .unwrap();
    r.add_column("cells.y", &ys).unwrap();
    r.add_column("cells.cat", &cat).unwrap();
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

/// The categories of the `box-plots` and `violins` scenes.
const BOX_GROUPS: usize = 8;

/// The `box-plots` and `violins` scenes' data: two box records, outliers,
/// two density curves per category and 4,000 raw points.
fn upload_box_data(r: &mut Renderer) {
    let pos: Vec<f64> = (0..BOX_GROUPS).map(|g| g as f64).collect();
    r.add_column("bx.pos", &pos).unwrap();
    for (id, shift) in [("bx.one", 0.0), ("bx.two", 8.0)] {
        // median, q1, q3, whisker low, whisker high, mean, CI low, CI high
        let at = |k: usize| {
            (0..BOX_GROUPS)
                .map(|g| {
                    let m = 40.0 + shift + 3.0 * g as f64;
                    [
                        m,
                        m - 10.0,
                        m + 12.0,
                        m - 25.0,
                        m + 28.0,
                        m + 2.0,
                        m - 4.0,
                        m + 4.0,
                    ][k]
                })
                .collect::<Vec<f64>>()
        };
        let columns: Vec<Vec<f64>> = (0..8).map(at).collect();
        let names = [
            "median",
            "q1",
            "q3",
            "whisker_low",
            "whisker_high",
            "mean",
            "ci_low",
            "ci_high",
        ];
        let fields: Vec<(&str, &dyn ColumnSource)> = names
            .iter()
            .zip(&columns)
            .map(|(name, column)| (*name, column as &dyn ColumnSource))
            .collect();
        r.upsert_record(
            id,
            &RecordSource {
                schema: BOX_PLOT_RECORD,
                fields: &fields,
            },
        )
        .unwrap();
    }
    let ragged = |r: &mut Renderer, id: &str, groups: &[Vec<f64>]| {
        let values: Vec<f64> = groups.iter().flatten().copied().collect();
        let mut offsets = vec![0.0];
        for g in groups {
            offsets.push(offsets.last().unwrap() + g.len() as f64);
        }
        r.upsert_ragged(
            id,
            &RaggedSource {
                values: &values,
                offsets: &offsets,
            },
        )
        .unwrap();
    };
    let outliers: Vec<Vec<f64>> = (0..BOX_GROUPS)
        .map(|g| vec![5.0 + g as f64, 95.0 - g as f64])
        .collect();
    ragged(r, "bx.outliers", &outliers);
    for (id, peak) in [("vl.lo", 35.0), ("vl.hi", 65.0)] {
        let grid = 128;
        let groups: Vec<Vec<f64>> = (0..BOX_GROUPS)
            .map(|_| {
                (0..grid)
                    .map(|k| 10.0 + 80.0 * k as f64 / (grid - 1) as f64)
                    .collect()
            })
            .collect();
        let density: Vec<f64> = groups
            .iter()
            .flatten()
            .map(|v| (1.0 - ((v - peak) / 25.0).powi(2)).max(0.05))
            .collect();
        ragged(r, id, &groups);
        r.add_column(format!("{id}.density").as_str(), &density)
            .unwrap();
    }
    let n = 4000;
    let cat: Vec<f64> = (0..n).map(|i| (i % BOX_GROUPS) as f64).collect();
    let value: Vec<f64> = (0..n).map(|i| 20.0 + ((i * 37) % 61) as f64).collect();
    r.add_column("pt.cat", &cat).unwrap();
    r.add_column("pt.value", &value).unwrap();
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

#[test]
#[ignore = "a measurement, run one scene per process (module docs)"]
fn first_frame_and_first_pick() {
    let name = std::env::var("FIGGY_MEASURE_SCENE").unwrap_or_else(|_| "radar-labels".into());
    let (device, queue) = test_gpu::device();
    let mut r = Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        if name == "logo-large" { 64 } else { 4 } * 1024 * 1024,
    )
    .expect("renderer init");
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
    .chain(points_columns())
    .chain(xy_columns())
    .chain(histogram_columns())
    .chain(vector_columns())
    .chain(genomic_columns())
    .chain(ribbon_columns())
    .chain(tile_columns())
    {
        r.add_column(id, &values).unwrap();
    }
    if name == "box-plots" || name == "violins" {
        upload_box_data(&mut r);
    }
    if name == "cells" {
        upload_cells(&mut r);
    }
    if name == "edges" {
        let (xs, ys, rows) = edge_columns();
        r.add_column("edges.x", &xs).unwrap();
        r.add_column("edges.y", &ys).unwrap();
        for (id, values) in [
            "edges.links.src",
            "edges.links.dst",
            "edges.bent.src",
            "edges.bent.dst",
        ]
        .into_iter()
        .zip(&rows)
        {
            r.add_column(id, values).unwrap();
        }
    }
    if name == "heatmap" || name == "hic-diagonal" || name == "rgb-image" || name == "channel-image"
    {
        for (id, values) in hic_columns() {
            r.add_column(id.as_str(), &values).unwrap();
        }
    }
    // The logos' heights (#671): letter k at position p, a different
    // order at each position; the alignment's residues (#672).
    if name == "logo" || name == "logo-large" {
        let (positions, letters) = if name == "logo" {
            (16, 4)
        } else {
            (30_000, 20)
        };
        r.add_column(
            "logo.pos",
            &(0..positions).map(|p| p as f32).collect::<Vec<_>>(),
        )
        .unwrap();
        for k in 0..letters {
            let heights: Vec<f32> = (0..positions)
                .map(|p| (((p * 7 + k * 13) % letters) + 1) as f32 / (letters * 5) as f32)
                .collect();
            r.add_column(format!("logo.{k}").as_str(), &heights)
                .unwrap();
        }
    }
    if name == "tile-letters" {
        r.add_column(
            "tile.residue",
            &(0..720u32).map(|i| (i * 7) % 20).collect::<Vec<_>>(),
        )
        .unwrap();
    }
    if name == "polygon-ring" {
        let (xs, offsets, ys) = polygon_ring_columns();
        r.upsert_ragged(
            "ring.x",
            &RaggedSource {
                values: &xs,
                offsets: &offsets,
            },
        )
        .unwrap();
        r.add_column("ring.y", &ys).unwrap();
    }
    if name == "hexbin" || name == "heatmap-cells" {
        for (id, values) in hex_columns() {
            r.add_column(id.as_str(), &values).unwrap();
        }
        let rows: Vec<f64> = (0..HEX_ROWS).map(|r| r as f64).collect();
        r.add_column("hy.rect", &rows).unwrap();
    }
    // #678: 4,000 links between 4 stages of 50 nodes.
    #[cfg(feature = "ribbon")]
    if name == "flow-sankey" {
        let (from, to, weight) = flow_columns();
        r.upsert_flow(
            "flow",
            &renderer::FlowSource {
                from: &from,
                to: &to,
                weight: &weight,
            },
        )
        .unwrap();
    }
    if name == "contours-mercator" {
        for (id, values) in contour_columns() {
            r.add_column(id.as_str(), &values).unwrap();
        }
    }
    if name.starts_with("tree") {
        let (parents, distances) = tree_columns();
        r.upsert_tree("tree.nodes", &renderer::TreeSource { parent: &parents })
            .unwrap();
        r.add_column("tree.distance", &distances).unwrap();
        // Each node's code: its row's quarter of the tree.
        let clade: Vec<u32> = (0..parents.len() as u32)
            .map(|v| v * 4 / parents.len() as u32)
            .collect();
        r.add_column("tree.clade", &clade).unwrap();
    }
    if name == "fish" {
        let rows = fish_rows();
        r.upsert_fish(
            "fish.rows",
            &renderer::FishSource {
                rows: &rows.as_slice(),
                times: FISH_TIMES,
            },
        )
        .unwrap();
        let times: Vec<f64> = (0..FISH_TIMES).map(|t| t as f64).collect();
        r.add_column("fish.time", &times).unwrap();
        let clones = rows.len() / (FISH_TIMES + 1);
        let cat: Vec<f64> = (0..clones).map(|c| (c % 8) as f64).collect();
        r.add_column("fish.cat", &cat).unwrap();
    }
    let (config, series) = scene(&name);
    // The GPU extent of the fit (#712), before the first frame: the first
    // compiles the extent kernel, the later one reuses it.
    if name == "vector-fit" {
        let fit = |r: &mut Renderer| {
            let started = std::time::Instant::now();
            test_gpu::block_on(r.ensure_errorbar_extent_engine()).unwrap();
            let ticket = r.begin_series_fit_extent(&series[0]).unwrap().unwrap();
            let extent = test_gpu::block_on(ticket.resolve()).unwrap().unwrap();
            assert!(extent.x.min < extent.x.max);
            started.elapsed()
        };
        let first = fit(&mut r);
        let later = fit(&mut r);
        eprintln!(
            "MEASURE {name} fit: first extent {:.3} s, later extent {:.3} s",
            first.as_secs_f64(),
            later.as_secs_f64(),
        );
    }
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
    if name.starts_with("points-")
        || name.starts_with("xy-")
        || name.starts_with("track-")
        || name == "edges"
    {
        // A marker's pick reads the ink an on-screen prepare drew (#381):
        // show the chart once, outside the timed pick.
        let mut view = r
            .create_chart_view(&chart, config.chart_area.0, renderer::ViewOptions::new())
            .unwrap();
        r.prepare_registered(&mut [renderer::RegisteredChartDrawItem {
            chart_id: id,
            view: &mut view,
        }])
        .unwrap();
    }
    let request = GpuPickRequest::new(
        [WIDTH as f32 * 0.5, HEIGHT as f32 * 0.4],
        config.chart_area.0,
        1.0,
        6.0,
    );
    let started = std::time::Instant::now();
    let _ = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    );
    let first_pick = started.elapsed();
    // The SVG export with vector data marks (#752): the first compiles the
    // emits, the later one reuses them.
    // The bar scenes' marks only where the build writes bars as marks
    // (`FIGGY_MEASURE_MARKS`, after #752 phase 3).
    let bar_marks = std::env::var_os("FIGGY_MEASURE_MARKS").is_some()
        && matches!(
            name.as_str(),
            "bars-flat"
                | "bars-stacked"
                | "bars-errors"
                | "histogram-bins"
                | "candles"
                | "box-plots"
                | "violins"
                | "heatmap-cells"
        );
    let marks = if (name.starts_with("points-") && name != "points-genomic")
        || name.starts_with("xy-")
        || bar_marks
    {
        let options =
            renderer::ExportOptions::document(1.0).with_vector_data(renderer::VectorData::Marks);
        let svg = |r: &mut Renderer| {
            let started = std::time::Instant::now();
            let text = r
                .export_svg(renderer::ExportSource::chart(&chart, &series), options)
                .block_on()
                .unwrap();
            (started.elapsed(), text.len())
        };
        let (first, _) = svg(&mut r);
        let (later, svg_bytes) = svg(&mut r);
        // The PDF export with marks (phase 6), after the emits compiled.
        let started = std::time::Instant::now();
        let pdf = r
            .export_pdf(renderer::ExportSource::chart(&chart, &series), options)
            .block_on()
            .unwrap();
        Some((first, later, svg_bytes, started.elapsed(), pdf.len()))
    } else {
        None
    };
    for (module, _) in renderer::shader_assembly::MODULES_BY_SET {
        for set in [
            renderer::shader_assembly::AssemblySet::Basic,
            renderer::shader_assembly::AssemblySet::Full,
            renderer::shader_assembly::AssemblySet::Mercator,
        ] {
            let bytes = renderer::shader_assembly::module_by_set(module, set)
                .map_or(0, |source| source.len());
            eprintln!("MEASURE {module} module {set:?}: {bytes} WGSL bytes");
        }
    }
    for (module, assembled) in renderer::shader_assembly::MODULES {
        if *module == "hex_lattice" {
            eprintln!(
                "MEASURE {module} module: {} WGSL bytes",
                assembled.source().len()
            );
        }
    }
    eprintln!(
        "MEASURE {name}: first frame {:.3} s, later frame {:.3} s, first pick {:.3} s, peak {:.0} MiB after the first frame, {:.0} MiB at the end",
        first_frame.as_secs_f64(),
        later_frame.as_secs_f64(),
        first_pick.as_secs_f64(),
        peak_after_frame,
        peak_mib(),
    );
    if let Some((first, later, svg_bytes, pdf, pdf_bytes)) = marks {
        eprintln!(
            "MEASURE {name} marks: first SVG export {:.3} s, later SVG export {:.3} s, \
             PDF export {:.3} s, SVG {svg_bytes} B, PDF {pdf_bytes} B",
            first.as_secs_f64(),
            later.as_secs_f64(),
            pdf.as_secs_f64(),
        );
    }
}

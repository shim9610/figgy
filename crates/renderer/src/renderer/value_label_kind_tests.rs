//! Each value label kind draws and picks through its own entries (#626):
//! the same bytes and the same answers as the single entry they replaced,
//! which branched on the series' label kind at run time
//! (`data_render::value_label_oracle`).

use super::*;
use crate::config::{Category, TickVisibility};
use crate::data_config::{
    BarGroups, BoxPlotLabels, BoxPlotSeriesLabels, BoxPlotStyle, CategoryBarDirection,
    CategoryBarLabels, CategoryBarMode, CategoryBarSeriesLabels, CategoryBarStyle,
};
use crate::layout::{ChartArea, Rect};
use crate::test_gpu::BlockOn as _;
use crate::{
    BOX_PLOT_RECORD, BoxSeries, CategoryBarSeries, ColumnSource, DataSelectionsConfig, Material,
    PickedDataRef, PolarOptions, RadarLabels, RadarMarker, RadarPolygonSeries, RadarSeriesLabels,
    RadarSeriesStyle, RaggedSource, RangeBarSeries, RecordSource,
};

const WIDTH: u32 = 360;
const HEIGHT: u32 = 260;
const RED: Color = Color::from_rgb8(200, 40, 40);
const BLUE: Color = Color::from_rgb8(40, 80, 200);

fn test_renderer() -> Option<Renderer> {
    let (device, queue) = crate::data_render::shared_device()?;
    Some(
        Renderer::try_new(
            RendererDevice::new(device, queue).expect("figgy poll thread"),
            wgpu::TextureFormat::Rgba8Unorm,
            8 * 1024 * 1024,
        )
        .expect("required GPU test: renderer initialization failed"),
    )
}

/// The columns every scene reads: three categories of bars, ranges and
/// boxes, and four radar spokes of two series.
fn add_columns(r: &mut Renderer) {
    let col = |v: &[f64]| v.to_vec();
    r.add_column("pos", &col(&[0.0, 1.0, 2.0])).unwrap();
    r.add_column("one", &col(&[10.0, 20.0, 5.0])).unwrap();
    r.add_column("two", &col(&[20.0, 10.0, 15.0])).unwrap();
    r.add_column("start", &col(&[4.0, 12.0, 2.0])).unwrap();
    let boxes: [[f64; 5]; 3] = [
        [10.0, 20.0, 30.0, 40.0, 50.0],
        [20.0, 30.0, 45.0, 60.0, 70.0],
        [5.0, 15.0, 25.0, 35.0, 45.0],
    ];
    let field = |k: usize| col(&boxes.map(|b| b[k]));
    let columns = [field(2), field(1), field(3), field(0), field(4)];
    let names = ["median", "q1", "q3", "whisker_low", "whisker_high"];
    let fields: Vec<(&str, &dyn ColumnSource)> = names
        .iter()
        .zip(&columns)
        .map(|(name, column)| (*name, column as &dyn ColumnSource))
        .collect();
    r.upsert_record(
        "box",
        &RecordSource {
            schema: BOX_PLOT_RECORD,
            fields: &fields,
        },
    )
    .unwrap();
    r.upsert_ragged(
        "box.outliers",
        &RaggedSource {
            values: &col(&[85.0]),
            offsets: &col(&[0.0, 1.0, 1.0, 1.0]),
        },
    )
    .unwrap();
    r.add_column("cat", &col(&[0.0, 1.0, 2.0, 3.0])).unwrap();
    r.add_column("radar", &col(&[0.6, 0.5, 0.7, 0.4])).unwrap();
    r.add_column("radar.b", &col(&[0.3, 0.53, 0.7, 0.405]))
        .unwrap();
}

fn categories(n: usize) -> std::sync::Arc<[Category]> {
    (0..n)
        .map(|i| Category::new(format!("c{i}"), format!("C{i}")))
        .collect()
}

/// A chart with no grid, legend, title or axis ink.
fn bare_config() -> Config {
    let mut config = crate::default::default_config();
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
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.line_visible = false;
        axis.label_style.visible = false;
        axis.tick = TickVisibility::None;
        axis.title_option.visible = false;
    }
    config
}

fn bar_config(mode: CategoryBarMode, direction: CategoryBarDirection, top: f64) -> Config {
    let mut config = bare_config();
    let cats = Some(categories(3));
    match direction {
        CategoryBarDirection::Vertical => config.bottom_x.categories = cats,
        CategoryBarDirection::Horizontal => config.left_y.categories = cats,
    }
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(mode)
            .with_direction(direction)
            .with_group_width(0.8)
            .with_bar_gap(4.0),
    ));
    let value = match direction {
        CategoryBarDirection::Vertical => [&mut config.left_y, &mut config.right_y],
        CategoryBarDirection::Horizontal => [&mut config.bottom_x, &mut config.top_x],
    };
    for axis in value {
        axis.min = 0.0;
        axis.max = top;
    }
    config
}

fn labels(placement: CategoryBarLabels, text: &[&str]) -> CategoryBarSeriesLabels {
    CategoryBarSeriesLabels::new()
        .with_placement(placement)
        .with_text(text.iter().map(|t| t.to_string()).collect())
}

fn bars(id: &str, column: &str, color: Color, labels: CategoryBarSeriesLabels) -> SeriesConfig {
    SeriesConfig::new(
        id,
        "pos",
        column,
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(color)
                .with_style(
                    CategoryBarStyle::new()
                        .with_material(Material::Flat)
                        .with_corner_radius(0.0)
                        .with_outline(false),
                )
                .with_labels(labels)
                .with_label_format(Default::default()),
        ),
    )
}

fn radar(id: &str, column: &str, placement: RadarLabels, text: &[&str]) -> SeriesConfig {
    SeriesConfig::new(
        id,
        "cat",
        column,
        DataRenderType::Radar(
            RadarPolygonSeries::new(RED)
                .with_style(
                    RadarSeriesStyle::new()
                        .with_line_width_px(Some(2.0))
                        .with_marker(Some(RadarMarker::None)),
                )
                .with_labels(
                    RadarSeriesLabels::new()
                        .with_placement(placement)
                        .with_text(text.iter().map(|t| t.to_string()).collect()),
                ),
        ),
    )
}

/// Every label kind (bars both ways and stacked, a dragged label, boxes, a group of two radar series with emphasized
/// labels, range bars with contrast ink), and bars on an overlay and a
/// subplot, each with nothing selected and with a label selected.
fn scenes() -> Vec<(&'static str, Config, Vec<SeriesConfig>)> {
    let mut out = Vec::new();
    let mut dragged = labels(CategoryBarLabels::Outside, &["10", "20", "5"]);
    dragged.offsets = vec![[0.0, 0.0], [6.0, -9.0], [0.0, 0.0]];
    let inside = labels(CategoryBarLabels::Inside, &["20", "10", "15"]);
    out.push((
        "grouped bars",
        bar_config(
            CategoryBarMode::Grouped,
            CategoryBarDirection::Vertical,
            25.0,
        ),
        vec![
            bars("one", "one", RED, dragged),
            bars("two", "two", BLUE, inside),
        ],
    ));
    let horizontal = |id: &str, column: &str, color: Color, l: CategoryBarSeriesLabels| {
        let mut s = bars(id, column, color, l);
        std::mem::swap(&mut s.x_column, &mut s.y_column);
        s
    };
    out.push((
        "stacked horizontal bars",
        bar_config(
            CategoryBarMode::Stacked,
            CategoryBarDirection::Horizontal,
            50.0,
        ),
        vec![
            horizontal(
                "one",
                "one",
                RED,
                labels(CategoryBarLabels::Auto, &["a", "b", "c"]),
            ),
            horizontal(
                "two",
                "two",
                BLUE,
                labels(CategoryBarLabels::Inside, &["d", "e", "f"]),
            ),
        ],
    ));
    let mut boxes = bar_config(
        CategoryBarMode::Grouped,
        CategoryBarDirection::Vertical,
        100.0,
    );
    boxes.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(CategoryBarMode::Grouped)
            .with_direction(CategoryBarDirection::Vertical)
            .with_group_width(0.6)
            .with_bar_gap(4.0),
    ));
    out.push((
        "boxes",
        boxes,
        vec![SeriesConfig::new(
            "box",
            "pos",
            "box",
            DataRenderType::BoxPlot(
                BoxSeries::new(RED)
                    .with_style(
                        BoxPlotStyle::new()
                            .with_material(Material::Flat)
                            .with_outline(false),
                    )
                    .with_labels(
                        BoxPlotSeriesLabels::new()
                            .with_placement(BoxPlotLabels::Median)
                            .with_text(vec!["m0".into(), "m1".into(), "m2".into()]),
                    )
                    .with_outliers(Some("box.outliers".into())),
            ),
        )],
    ));
    let mut polar = bare_config();
    polar.bottom_x.categories = Some(categories(4));
    polar.set_polar(Some(
        PolarOptions::new()
            .with_zero_angle_degrees(90.0)
            .with_clockwise(true),
    ));
    for axis in [&mut polar.left_y, &mut polar.right_y] {
        axis.min = 0.0;
        axis.max = 1.0;
    }
    // Two labelled radar series place their labels at each spoke together
    // (#272): the second series' labels at the right and left spokes are
    // within the visual gap of the first's and move.
    out.push((
        "radar group",
        polar.clone(),
        vec![
            radar(
                "radar",
                "radar",
                RadarLabels::Values,
                &["0.6", "0.5", "0.7", "0.4"],
            ),
            radar(
                "radar.b",
                "radar.b",
                RadarLabels::Values,
                &["0.3", "0.53", "0.7", "0.405"],
            ),
        ],
    ));
    out.push((
        "radar emphasized",
        polar,
        vec![radar(
            "radar.b",
            "radar.b",
            RadarLabels::Emphasized,
            &["0.3", "0.53", "0.7", "0.405"],
        )],
    ));
    let mut range_labels = labels(CategoryBarLabels::Inside, &["r0", "r1", "r2"]);
    range_labels.contrast_ink = Some([Color::BLACK, Color::WHITE]);
    // Range bars on a value axis, as candlesticks are drawn.
    let mut range_config = bare_config();
    for axis in [&mut range_config.bottom_x, &mut range_config.top_x] {
        axis.min = -1.0;
        axis.max = 3.0;
    }
    for axis in [&mut range_config.left_y, &mut range_config.right_y] {
        axis.min = 0.0;
        axis.max = 25.0;
    }
    out.push((
        "range bars",
        range_config,
        vec![SeriesConfig::new(
            "range",
            "pos",
            "two",
            DataRenderType::RangeBars(
                RangeBarSeries::new(BLUE, "start")
                    .with_style(Default::default())
                    .with_color_by(Default::default())
                    .with_slot_width(Some(0.8))
                    .with_labels(range_labels),
            ),
        )],
    ));
    // Bars on an overlay and on a subplot: each panel draws and picks its
    // own labels.
    let mut parent = bar_config(
        CategoryBarMode::Grouped,
        CategoryBarDirection::Vertical,
        25.0,
    );
    let mut overlay = crate::OverlayLayer::default();
    overlay.y_axis.min = 0.0;
    overlay.y_axis.max = 50.0;
    overlay.series = vec!["two".into()];
    let mut sub = bar_config(
        CategoryBarMode::Grouped,
        CategoryBarDirection::Vertical,
        25.0,
    );
    sub.chart_area = ChartArea(Rect {
        x: 0,
        y: HEIGHT,
        width: WIDTH,
        height: HEIGHT,
    });
    parent.overlays.push(overlay);
    parent
        .subplots
        .push(crate::Subplot::new(sub, &["sub"]).with_text_scale(Default::default()));
    out.push((
        "overlay and subplot",
        parent,
        vec![
            bars(
                "one",
                "one",
                RED,
                labels(CategoryBarLabels::None, &["x", "y", "z"]),
            ),
            bars(
                "two",
                "two",
                BLUE,
                labels(CategoryBarLabels::Outside, &["20", "10", "15"]),
            ),
            bars(
                "sub",
                "one",
                RED,
                labels(CategoryBarLabels::Outside, &["s0", "s1", "s2"]),
            ),
        ],
    ));
    // Each scene again with its first labelled series' second label
    // selected: the selection box pipelines.
    let selected: Vec<_> = out
        .iter()
        .map(|(name, config, series)| {
            let mut config = config.clone();
            let labelled = series
                .iter()
                .find(|s| crate::data_render::value_label_kind(&s.render_type, true).is_some())
                .unwrap();
            config.picked_data =
                Some(
                    DataSelectionsConfig::new().with_refs(vec![PickedDataRef::ValueLabel {
                        source_id: None,
                        series_id: labelled.series_id.clone(),
                        category_index: 1,
                        part: None,
                    }]),
                );
            (*name, config, series.clone())
        })
        .collect();
    out.extend(selected);
    out
}

fn export(r: &mut Renderer, config: &Config, series: &[SeriesConfig], scale: f32) -> Vec<u8> {
    r.export_rgba(
        crate::ExportSource::chart(&Chart::new(config.clone()), series),
        crate::ExportOptions::document(scale),
    )
    .block_on()
    .unwrap()
    .rgba
}

/// Every label kind draws the same bytes through its own pipelines as
/// through the single entry it replaced, at 1x and 2x, with and without a
/// selected label (#626).
#[test]
fn value_label_kinds_draw_the_bytes_of_the_entry_they_replaced() {
    let Some(mut r) = test_renderer() else {
        return;
    };
    add_columns(&mut r);
    for (name, config, series) in scenes() {
        // Every scene is a valid registered chart.
        let id = r.register_chart(config.clone(), series.clone()).unwrap();
        r.remove_chart(id).unwrap();
        if let Some(dir) = std::env::var_os("FIGGY_VALUE_LABEL_KIND_PNG") {
            let img = r
                .export_rgba(
                    crate::ExportSource::chart(&Chart::new(config.clone()), &series),
                    crate::ExportOptions::document(1.0),
                )
                .block_on()
                .unwrap();
            let path = std::path::Path::new(&dir).join(format!(
                "{}{}.png",
                name.replace(' ', "_"),
                if config.picked_data.is_some() {
                    "_selected"
                } else {
                    ""
                }
            ));
            std::fs::write(&path, super::export::encode_png(&img).unwrap()).unwrap();
        }
        for scale in [1.0f32, 2.0] {
            let kinds = export(&mut r, &config, &series, scale);
            super::device::VALUE_LABEL_ORACLE.with(|o| o.set(true));
            let oracle = export(&mut r, &config, &series, scale);
            super::device::VALUE_LABEL_ORACLE.with(|o| o.set(false));
            assert!(!kinds.iter().all(|&b| b == 0), "{name} {scale}x: drawn");
            assert!(
                kinds == oracle,
                "{name} {scale}x: per-kind and oracle bytes differ"
            );
        }
    }
}

/// Every label kind's pick kernel answers what the single kernel it
/// replaced answered (#626), on a grid of cursors over each scene with no
/// reach and a reach of 6 px, at display scales 1 and 2.
#[test]
fn value_label_kinds_pick_as_the_kernel_they_replaced() {
    let (Some(mut kinds), Some(mut oracle)) = (test_renderer(), test_renderer()) else {
        return;
    };
    add_columns(&mut kinds);
    add_columns(&mut oracle);
    kinds.enable_gpu_picking_now().unwrap();
    oracle.enable_gpu_picking_now().unwrap();
    // The radar scenes need the full shaders, and the switch to them
    // rebuilds the picker: both renderers switch first, then the oracle's
    // kernels are set to the replaced entry.
    for r in [&mut kinds, &mut oracle] {
        let (_, polar, series) = scenes()
            .into_iter()
            .find(|(name, ..)| *name == "radar group")
            .unwrap();
        let id = r.register_chart(polar, series).unwrap();
        r.remove_chart(id).unwrap();
        assert_eq!(
            r.pipelines.shaders.set,
            crate::shader_assembly::AssemblySet::Full
        );
    }
    oracle.picker.data_kernels.value_label_oracle = true;
    for (name, config, series) in scenes() {
        let mut labels_hit = 0;
        let a = kinds
            .register_chart(config.clone(), series.clone())
            .unwrap();
        let b = oracle.register_chart(config.clone(), series).unwrap();
        let area = config.document_area();
        for scale in [1.0f32, 2.0] {
            for reach in [0.0f32, 6.0] {
                for i in 0..48 {
                    for j in 0..36 {
                        let request = GpuPickRequest {
                            canvas_position_px: [
                                (i as f32 + 0.5) / 48.0 * area.width as f32 * scale,
                                (j as f32 + 0.5) / 36.0 * area.height as f32 * scale,
                            ],
                            display_panel_px: Rect {
                                x: 0,
                                y: 0,
                                width: (area.width as f32 * scale) as u32,
                                height: (area.height as f32 * scale) as u32,
                            },
                            display_scale: scale,
                            max_distance_px: reach * scale,
                        };
                        let got = kinds
                            .pick_chart_data(a, request)
                            .unwrap()
                            .resolve_full_blocking()
                            .unwrap();
                        let want = oracle
                            .pick_chart_data(b, request)
                            .unwrap()
                            .resolve_full_blocking()
                            .unwrap();
                        assert_eq!(
                            format!("{got:?}"),
                            format!("{want:?}"),
                            "{name} {scale}x reach {reach}: cursor {i},{j}"
                        );
                        if matches!(got.data, Some(crate::PickedData::ValueLabel { .. })) {
                            labels_hit += 1;
                        }
                    }
                }
            }
        }
        kinds.remove_chart(a).unwrap();
        oracle.remove_chart(b).unwrap();
        // Emphasized radar labels show at a selected vertex only.
        if name != "radar emphasized" || config.picked_data.is_some() {
            assert!(
                labels_hit > 8,
                "{name}: the grid hits labels ({labels_hit})"
            );
        }
    }
}

/// A chart creates only the value label pipelines and kernel of the label
/// kinds it draws (#626): a radar chart's draw, selection box and pick
/// create the radar kinds alone, and a bar chart's then the bar kinds.
#[test]
fn a_chart_compiles_only_its_own_label_kinds() {
    let Some(mut r) = test_renderer() else {
        return;
    };
    add_columns(&mut r);
    r.enable_gpu_picking_now().unwrap();
    use super::device::PrecisePipeline as P;
    use crate::gpu_data_pick::DataPickKernel as D;
    let draws = [
        (
            P::ValueLabelBars,
            P::ValueLabelBarsSelection,
            D::ValueLabelsBars,
        ),
        (
            P::ValueLabelBoxes,
            P::ValueLabelBoxesSelection,
            D::ValueLabelsBoxes,
        ),
        (
            P::ValueLabelRadar,
            P::ValueLabelRadarSelection,
            D::ValueLabelsRadar,
        ),
        (
            P::ValueLabelRange,
            P::ValueLabelRangeSelection,
            D::ValueLabelsRange,
        ),
    ];
    let live = |r: &Renderer| -> Vec<bool> {
        draws
            .iter()
            .flat_map(|&(draw, selection, kernel)| {
                [
                    r.pipelines.precise[draw as usize].is_some(),
                    r.pipelines.precise[selection as usize].is_some(),
                    r.picker.data_kernels.get(kernel).is_some(),
                ]
            })
            .collect()
    };
    let mut expected = vec![false; 12];
    for (scene, slot) in [("radar group", 2), ("grouped bars", 0)] {
        let (_, config, series) = scenes()
            .into_iter()
            .find(|(name, config, _)| *name == scene && config.picked_data.is_some())
            .unwrap();
        let id = r.register_chart(config.clone(), series).unwrap();
        let chart = Chart::new(config.clone());
        let mut view = r
            .create_chart_view(&chart, config.chart_area.0, crate::ViewOptions::new())
            .unwrap();
        r.prepare_registered(&mut [RegisteredChartDrawItem {
            chart_id: id,
            view: &mut view,
        }])
        .unwrap();
        let area = config.chart_area.0;
        let request = GpuPickRequest {
            canvas_position_px: [area.width as f32 * 0.5, area.height as f32 * 0.5],
            display_panel_px: area,
            display_scale: 1.0,
            max_distance_px: 4.0,
        };
        r.pick_chart_data(id, request)
            .unwrap()
            .resolve_full_blocking()
            .unwrap();
        // The switch to the full shaders for the radar chart rebuilt the
        // target's pipelines before it drew, so only what it drew is live.
        expected[slot * 3..slot * 3 + 3].fill(true);
        assert_eq!(live(&r), expected, "after the {scene}");
        r.remove_chart(id).unwrap();
    }
}

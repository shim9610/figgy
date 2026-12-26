//! Energy-level (Grotrian) diagrams (#203): a DataLess series drawn on the
//! CPU and composited in the data slot. Every test exports at 1x and 2x.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/playground_scenes.rs"]
mod scenes;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, MID_GREEN as GREEN, ORANGE, RED, export, is_orange, pixel, renderer_rgba as renderer,
};

use renderer::config::{AxisBreak, AxisBreakStyle, AxisBreaks, BreakMark, Category};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Chart, Color, DataRenderType, DataSelectionsConfig, PickedDataRef, RasterImage, Renderer,
    SeriesConfig,
};
use renderer::{EnergyLevel, EnergyLevelSeries, IonizationLimit, LevelRole, LevelView, Transition};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;
fn level(id: &str, column: &str, energy: f64) -> EnergyLevel {
    EnergyLevel::new(id, column, energy).with_role(LevelRole::Level)
}

fn transition(id: &str, lower: &str, upper: &str) -> Transition {
    Transition::new(id, lower, upper)
}

/// Levels at 20, 40 and 60 in columns a, b and c (b's has a hidden
/// component), a limit at 90 and a transition from 60 down to 20.
fn records() -> EnergyLevelSeries {
    let mut levels = EnergyLevelSeries::new()
        .with_levels(vec![
            level("low", "a", 20.0),
            level("mid", "b", 40.0).with_role(LevelRole::Centroid),
            level("mid1", "b", 45.0).with_role(LevelRole::Component {
                multiplet: "mid".into(),
            }),
            level("high", "c", 60.0),
        ])
        .with_limits(vec![IonizationLimit::new("ion", 90.0)])
        .with_transitions(vec![transition("t", "low", "high")]);
    levels.style.level.color = RED;
    levels.style.level.width = 4.0;
    levels.style.limit.color = BLUE;
    levels.style.limit.width = 3.0;
    levels.style.limit.style = renderer::line::LineStylePreset::Solid;
    levels.style.transition.color = GREEN;
    levels.style.transition.width = 3.0;
    levels
}

fn series(id: &str, levels: EnergyLevelSeries) -> SeriesConfig {
    SeriesConfig::new(
        id,
        String::new(),
        String::new(),
        DataRenderType::EnergyLevels(levels),
    )
}

fn chart() -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.chart_title.visible = false;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.line_visible = false;
    }
    config.bottom_x.categories = Some(
        vec![
            Category::new("a", "A"),
            Category::new("b", "B"),
            Category::new("c", "C"),
        ]
        .into(),
    );
    let mut chart = Chart::new(config);
    chart.set_y_range(0.0, 100.0);
    chart
}

fn is_red(p: &[u8]) -> bool {
    p[3] > 200 && p[0] > 200 && p[1] < 80 && p[2] < 80
}
fn is_blue(p: &[u8]) -> bool {
    p[3] > 200 && p[2] > 200 && p[0] < 80 && p[1] < 80
}
fn is_green(p: &[u8]) -> bool {
    p[3] > 200 && p[1] > 150 && p[0] < 80 && p[2] < 80
}

/// The export pixel of data coordinate `(x, y)`: `x` a category index, `y`
/// on `left_y`'s 0..100.
fn at(chart: &Chart, x: f64, y: f64, scale: f32) -> (u32, u32) {
    let da = chart.config().data_area().expect("data area");
    let px = da.x as f64 + (x + 0.5) / 3.0 * da.width as f64;
    let py = da.y as f64 + (1.0 - y / 100.0) * da.height as f64;
    (
        (px * scale as f64).round() as u32,
        (py * scale as f64).round() as u32,
    )
}

/// Whether `pred` holds within `r` export pixels of `(x, y)`.
fn near(img: &RasterImage, (x, y): (u32, u32), r: u32, pred: fn(&[u8]) -> bool) -> bool {
    (y.saturating_sub(r)..=(y + r).min(img.height - 1)).any(|py| {
        (x.saturating_sub(r)..=(x + r).min(img.width - 1)).any(|px| pred(pixel(img, px, py)))
    })
}

#[test]
fn levels_limits_and_transitions_draw_where_their_values_place_them() {
    let mut r = renderer();
    let chart = chart();
    let list = [series("he", records())];
    assert_eq!(chart.config().validate_series(&list), Ok(()));
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &list, scale);
        let s = (2.0 * scale).ceil() as u32;
        // Each level's stroke spans its slot at its energy, off its centre.
        for (x, y) in [(0.0, 20.0), (1.0, 40.0)] {
            let left = at(&chart, x - 0.25, y, scale);
            assert!(near(&img, left, s, is_red), "{scale}x level at ({x}, {y})");
        }
        // The component is not drawn in the main view.
        assert!(
            !near(&img, at(&chart, 1.0 - 0.25, 45.0, scale), s, is_red),
            "{scale}x a component stays out of the main view"
        );
        // The limit crosses the plot.
        for x in [-0.4, 1.0, 2.4] {
            assert!(
                near(&img, at(&chart, x, 90.0, scale), s, is_blue),
                "{scale}x limit at {x}"
            );
        }
        // The transition joins the two levels' centres, a straight line.
        let mid = at(&chart, 1.0, 40.0, scale);
        assert!(
            near(&img, mid, s + 1, is_green),
            "{scale}x the arrow's middle"
        );
        // Nothing far from every part.
        assert!(!near(&img, at(&chart, 0.0, 70.0, scale), s, is_red));
    }
}

/// A registered chart whose root has a numeric X axis and whose subplot
/// is categorical (#325): the series is held to the subplot's axis, and
/// the registered chart draws it there.
#[test]
fn a_registered_categorical_subplot_beside_a_numeric_root_draws_its_levels() {
    let mut r = renderer();
    let mut root = renderer::default::default_config();
    root.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    assert!(root.bottom_x.categories.is_none(), "the root stays numeric");
    let mut cell = chart().config().clone();
    cell.chart_area = ChartArea(Rect {
        x: 0,
        y: HEIGHT,
        width: WIDTH,
        height: HEIGHT,
    });
    let placed = Chart::new(cell.clone());
    root.subplots.push(renderer::Subplot::new(cell, &["he"]));
    let list = vec![series("he", records())];
    let id = r
        .register_chart(root, list)
        .expect("validated against the categorical subplot");
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        let s = (2.0 * scale).ceil() as u32;
        for (x, y) in [(0.0, 20.0), (1.0, 40.0)] {
            let left = at(&placed, x - 0.25, y, scale);
            assert!(near(&img, left, s, is_red), "{scale}x level at ({x}, {y})");
        }
    }
    r.chart_mut(id).unwrap().remove().unwrap();
}

#[test]
fn the_picked_level_is_drawn_wider() {
    let mut r = renderer();
    let mut chart = chart();
    let list = [series("he", records())];
    let probe = crate::chart();
    let thickness = |img: &RasterImage, scale: f32| {
        let (x, y) = at(&probe, 0.0, 20.0, scale);
        let x = x - (0.2 * scale * 160.0 / 3.0) as u32;
        (y.saturating_sub(20)..y + 20)
            .filter(|&py| is_red(pixel(img, x, py)))
            .count()
    };
    let plain = export(&mut r, &chart, &list, 1.0);
    let before = thickness(&plain, 1.0);
    chart.config_mut().picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "he".into(),
                bin_index: 0,
                half: None,
            }]),
        );
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &list, scale);
        let after = thickness(&img, scale);
        assert!(
            after as f32 >= before as f32 * 1.5 * scale,
            "{scale}x picked {after} vs plain {before}"
        );
    }
}

#[test]
fn a_continuous_break_moves_the_levels_with_the_axis_and_draws_none_in_the_gap() {
    let mut r = renderer();
    let mut chart = chart();
    chart.config_mut().left_y.breaks = Some(
        AxisBreaks::new()
            .with_ranges(vec![AxisBreak::new(25.0, 35.0)])
            .with_style(AxisBreakStyle::Continuous)
            .with_gap_px(24.0)
            .with_mark(BreakMark::default())
            .with_frame_each_panel(false)
            .with_sizing(Default::default()),
    );
    let mut levels = records();
    // A level inside the cut is not placed.
    levels.levels.push(level("cut", "a", 30.0));
    let list = [series("he", levels)];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &list, scale);
        // Every level is still drawn, on the broken axis' map.
        let space = renderer::pixel_space_for_config(&chart.config().scaled(scale));
        use renderer::AnnotationSpace as _;
        for (x, y) in [(0.0, 20.0), (1.0, 40.0), (2.0, 60.0)] {
            let px = space
                .value_to_px(renderer::AnnotationAxis::X, x - 0.25)
                .unwrap();
            let py = space.value_to_px(renderer::AnnotationAxis::Y, y).unwrap();
            assert!(
                near(&img, (px.round() as u32, py.round() as u32), 3, is_red),
                "{scale}x level ({x}, {y})"
            );
        }
    }
}

#[test]
fn a_components_view_draws_the_source_records_without_a_copy() {
    let mut r = renderer();
    let chart = chart();
    let view = EnergyLevelSeries::new()
        .with_source(Some("he".into()))
        .with_show(LevelView::Components)
        .with_style(records().style);
    let list = [
        series("inset", view),
        series("he", EnergyLevelSeries::default()),
    ];
    // The source named by the view has no records here: nothing is drawn.
    let img = export(&mut r, &chart, &list[..1], 1.0);
    assert!(!near(&img, at(&chart, 0.75, 45.0, 1.0), 2, is_red));
    let list = [series("he", records()), list[0].clone()];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &list, scale);
        let s = (2.0 * scale).ceil() as u32;
        // The view draws the component at 45, from the source's records.
        assert!(
            near(&img, at(&chart, 0.75, 45.0, scale), s, is_red),
            "{scale}x component"
        );
    }
}

#[test]
fn thousands_of_records_draw_with_no_count_limit() {
    // Past the 1024 annotation items and the 64 radial slices (rule 10).
    let mut r = renderer();
    let chart = chart();
    let mut levels = records();
    levels.transitions.clear();
    for i in 0..5_000 {
        levels.levels.push(level(
            &format!("x{i}"),
            "c",
            61.0 + 38.0 * i as f64 / 5_000.0,
        ));
    }
    for i in 0..1_500 {
        levels
            .transitions
            .push(transition(&format!("t{i}"), "low", &format!("x{i}")));
    }
    let list = [series("big", levels)];
    assert_eq!(chart.config().validate_series(&list), Ok(()));
    for scale in [1.0f32, 2.0] {
        let started = std::time::Instant::now();
        let img = export(&mut r, &chart, &list, scale);
        eprintln!(
            "energy levels: 5,004 levels + 1,500 transitions exported at {scale}x in {:?}",
            started.elapsed()
        );
        // The last level, at the top of the run, is drawn.
        assert!(near(
            &img,
            at(&chart, 1.75, 99.0 - 38.0 / 5_000.0, scale),
            3,
            is_red
        ));
    }
}

/// The typed pick at export pixel `at` of a registered chart displayed at
/// `scale`.
fn pick(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
    at: (u32, u32),
) -> Option<renderer::PickedData> {
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.to_vec())
        .unwrap();
    let request = renderer::GpuPickRequest::new(
        [at.0 as f32, at.1 as f32],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale) as u32,
            height: (HEIGHT as f32 * scale) as u32,
        },
        scale,
        4.0 * scale,
    );
    let hit = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    r.chart_mut(id).unwrap().remove().unwrap();
    hit
}

#[test]
fn levels_transitions_and_labels_pick_with_their_rows() {
    let mut r = renderer();
    let chart = chart();
    let mut levels = records();
    levels.levels[3].label = Some(renderer::text::RichText::plain(
        "3s",
        Color::BLACK,
        14.0,
        "",
    ));
    let list = [series("he", levels)];
    for scale in [1.0f32, 2.0] {
        // A level stroke, off its centre (the arrow leaves from its centre).
        match pick(&mut r, &chart, &list, scale, at(&chart, 1.2, 40.0, scale)) {
            Some(renderer::PickedData::HistogramBin {
                series_id,
                bin_index,
                ..
            }) => assert_eq!((series_id.as_str(), bin_index), ("he", 1), "{scale}x"),
            other => panic!("{scale}x a level: {other:?}"),
        }
        // The transition's middle.
        match pick(
            &mut r,
            &chart,
            &list,
            scale,
            at(&chart, 1.0, 40.0 - 0.0, scale),
        ) {
            Some(renderer::PickedData::Point { point_index, .. }) => {
                assert_eq!(point_index, 0, "{scale}x")
            }
            // The level at 40 lies under the arrow too; either is drawn
            // there, the arrow over the stroke.
            Some(renderer::PickedData::HistogramBin { bin_index: 1, .. }) => {}
            other => panic!("{scale}x the arrow: {other:?}"),
        }
        let (tx, ty) = at(&chart, 0.5, 30.0, scale);
        match pick(&mut r, &chart, &list, scale, (tx, ty)) {
            Some(renderer::PickedData::Point { point_index, .. }) => {
                assert_eq!(point_index, 0, "{scale}x")
            }
            other => panic!("{scale}x the arrow between levels: {other:?}"),
        }
        // The label of the 60 eV stroke: its column is the last, and the
        // label would leave the plot on the right, so it is drawn on the
        // left of the stroke (#205).
        let (lx, ly) = at(&chart, 2.0 - 0.35, 60.0, scale);
        match pick(
            &mut r,
            &chart,
            &list,
            scale,
            (lx - (14.0 * scale) as u32, ly),
        ) {
            Some(renderer::PickedData::ValueLabel {
                category_index,
                part,
                ..
            }) => assert_eq!(
                (category_index, part),
                (3, Some(renderer::LabelPart::Level)),
                "{scale}x"
            ),
            other => panic!("{scale}x a label: {other:?}"),
        }
        // Empty space answers nothing.
        assert_eq!(
            pick(&mut r, &chart, &list, scale, at(&chart, 0.0, 70.0, scale)),
            None
        );
        // A hit's reference round-trips into the selection it names.
        let hit = pick(&mut r, &chart, &list, scale, at(&chart, 1.2, 40.0, scale)).unwrap();
        assert_eq!(
            hit.to_ref(),
            PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "he".into(),
                bin_index: 1,
                half: None,
            }
        );
    }
}

#[test]
fn a_pick_inside_a_break_gap_answers_nothing() {
    let mut r = renderer();
    let mut chart = chart();
    chart.config_mut().left_y.breaks = Some(
        AxisBreaks::new()
            .with_ranges(vec![AxisBreak::new(25.0, 35.0)])
            .with_style(AxisBreakStyle::Continuous)
            .with_gap_px(40.0)
            .with_mark(BreakMark::default())
            .with_frame_each_panel(false)
            .with_sizing(Default::default()),
    );
    let list = [series("he", records())];
    for scale in [1.0f32, 2.0] {
        let space = renderer::pixel_space_for_config(&chart.config().scaled(scale));
        use renderer::AnnotationSpace as _;
        let y25 = space
            .value_to_px(renderer::AnnotationAxis::Y, 24.99)
            .unwrap();
        let y35 = space
            .value_to_px(renderer::AnnotationAxis::Y, 35.01)
            .unwrap();
        let x = space.value_to_px(renderer::AnnotationAxis::X, 0.5).unwrap();
        // The arrow from 20 to 60 crosses the gap: picked above and below
        // it, never in it.
        let mid = ((y25 + y35) / 2.0).round() as u32;
        let hit = pick(&mut r, &chart, &list, scale, (x.round() as u32, mid));
        assert!(
            !matches!(hit, Some(renderer::PickedData::Point { .. })),
            "{scale}x gap: {hit:?}"
        );
    }
}

#[test]
fn an_ssot_edit_of_the_series_redraws_it() {
    let mut r = renderer();
    let chart = chart();
    let id = r
        .register_chart(chart.config().clone(), vec![series("he", records())])
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let before = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        assert!(near(
            &before,
            at(&chart, 0.0 - 0.25, 20.0, scale),
            3,
            is_red
        ));
        // Move the lowest level from 20 to 70: the raster follows the SSOT.
        let mut moved = records();
        moved.levels[0].energy = 70.0;
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("he", moved)])
            .unwrap();
        let after = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        assert!(
            !near(&after, at(&chart, 0.0 - 0.25, 20.0, scale), 2, is_red),
            "{scale}x old"
        );
        assert!(
            near(&after, at(&chart, 0.0 - 0.25, 70.0, scale), 3, is_red),
            "{scale}x new"
        );
        // A style edit too.
        let mut blue = records();
        blue.style.level.color = BLUE;
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("he", blue)])
            .unwrap();
        let recolored = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        assert!(near(
            &recolored,
            at(&chart, 0.0 - 0.25, 20.0, scale),
            3,
            is_blue
        ));
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("he", records())])
            .unwrap();
    }
}

#[test]
fn a_document_with_the_series_round_trips_and_draws_the_same() {
    let mut r = renderer();
    let chart = chart();
    let list = vec![series("he", records())];
    let json = serde_json::to_string(&(chart.config(), &list)).unwrap();
    let (config, back): (renderer::config::Config, Vec<SeriesConfig>) =
        serde_json::from_str(&json).unwrap();
    assert_eq!(back, list);
    assert_eq!(&config, chart.config());
    let again = serde_json::to_string(&(&config, &back)).unwrap();
    assert_eq!(again, json, "re-serializes unchanged");
    for scale in [1.0f32, 2.0] {
        let a = export(&mut r, &chart, &list, scale);
        let b = export(&mut r, &Chart::new(config.clone()), &back, scale);
        assert_eq!(a.rgba, b.rgba, "{scale}x");
    }
}

#[test]
fn svg_and_pdf_exports_carry_the_series_as_vector_parts() {
    // The series is DataLess: the vector export writes it from the same
    // emit as its raster, as vector parts in the data slot (#234). A panel
    // with no other series writes no data image; the parts are clipped to
    // the data area, at 1x and 2x.
    let mut r = renderer();
    let chart = chart();
    let list = [series("he", records())];
    for scale in [1.0f32, 2.0] {
        let svg = r
            .export_svg(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        assert!(!svg.contains("<image"), "{scale}x: no data image");
        for (part, colour) in [
            ("level", "#ff0000"),
            ("limit", "#0000ff"),
            ("transition", "#00c800"),
        ] {
            assert!(
                svg.contains(&format!("stroke=\"{colour}\"")),
                "{scale}x: the {part} is a vector stroke"
            );
        }
        // The arrowheads are filled triangles of the transition colour.
        assert!(svg.contains("fill=\"#00c800\""), "{scale}x: arrowheads");
        // The export places the document as `place_document` does.
        let size = |n: u32| (n as f32 * scale).round() as u32;
        let target = Rect {
            x: 0,
            y: 0,
            width: size(WIDTH),
            height: size(HEIGHT),
        };
        let placed = renderer::place_document(chart.config(), scale, target);
        let da = placed.data_area().expect("data area").0;
        let clip = format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>",
            da.x, da.y, da.width, da.height
        );
        assert!(svg.contains(&clip), "{scale}x: clipped to {clip}");
        let pdf = r
            .export_pdf(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        assert!(pdf.starts_with(b"%PDF"), "{scale}x pdf");
        let text = String::from_utf8_lossy(&pdf);
        assert!(!text.contains("/Subtype /Image"), "{scale}x: no PDF image");
    }
}

/// The chart with an inset: a subplot in the parent's data area showing the
/// component of column b between 43 and 47, with its own plot fill.
fn chart_with_inset() -> Chart {
    let mut chart = chart();
    let parent = chart.config().data_area().unwrap().0;
    let mut inset = renderer::default::default_config();
    inset.chart_area = ChartArea(Rect {
        x: parent.x + parent.width - 170,
        y: parent.y + 10,
        width: 160,
        height: 120,
    });
    inset.legend.visible = false;
    inset.chart_title.visible = false;
    inset.grid.show_major_x = false;
    inset.grid.show_minor_x = false;
    inset.grid.show_minor_y = false;
    inset.grid.show_major_y = false;
    for axis in [&mut inset.top_x, &mut inset.right_y] {
        axis.out_margin = 4.0;
    }
    inset.bottom_x.out_margin = 22.0;
    inset.left_y.out_margin = 34.0;
    inset.bottom_x.categories = Some(vec![Category::new("b", "B")].into());
    inset.left_y.min = 43.0;
    inset.left_y.max = 47.0;
    inset.plot_background = Some(Color::from_rgb8(250, 250, 250));
    chart
        .config_mut()
        .subplots
        .push(renderer::Subplot::new(inset, &["inset"]).with_text_scale(Default::default()));
    chart
}

fn inset_series() -> SeriesConfig {
    series(
        "inset",
        EnergyLevelSeries::new()
            .with_source(Some("he".into()))
            .with_show(LevelView::Components)
            .with_style(records().style),
    )
}

#[test]
fn an_inset_covers_its_parent_and_takes_the_pointer() {
    let mut r = renderer();
    let chart = chart_with_inset();
    // The parent draws a level under the inset that must not show through.
    let mut levels = records();
    levels.levels.push(level("under", "c", 92.0));
    let list = [series("he", levels), inset_series()];
    assert_eq!(chart.config().validate_series(&list[..1]), Ok(()));
    let mut chart = chart;
    let inset = chart.config().subplots[0].config.clone();
    let inset_area = inset.data_area().unwrap().0;
    // A parent reference line through the inset's probe row: drawn on the
    // document's annotation overlay, it lies over the inset (#414).
    {
        use renderer::AnnotationSpace as _;
        let parent = renderer::pixel_space_for_config(chart.config());
        let probe_y = inset_area.y as f32 + inset_area.height as f32 * 0.75;
        let value = parent
            .px_to_value(renderer::AnnotationAxis::Y, probe_y)
            .unwrap();
        chart.config_mut().annotations.items.push(
            renderer::Annotation::new(renderer::AnnotationKind::ReferenceLine {
                axis: renderer::AnnotationAxis::Y,
                value,
                style: renderer::AnnotationLineStyle::new()
                    .with_color(BLUE)
                    .with_width(6.0)
                    .with_style(renderer::line::LineStylePreset::Solid),
                label: None,
                below: false,
            })
            .with_id("through".into()),
        );
    }
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        if let Ok(dir) = std::env::var("FIGGY_ENERGY_DUMP") {
            std::fs::write(
                format!("{dir}/inset-{scale}x.rgba"),
                [
                    &img.width.to_le_bytes()[..],
                    &img.height.to_le_bytes()[..],
                    &img.rgba[..],
                ]
                .concat(),
            )
            .unwrap();
        }
        let s = |v: f32| (v * scale).round() as u32;
        // The annotation overlay is the document's top layer (#414): the
        // parent's reference line crosses the inset a quarter up its plot.
        let centre = (
            s(inset_area.x as f32 + inset_area.width as f32 * 0.5),
            s(inset_area.y as f32 + inset_area.height as f32 * 0.75),
        );
        assert!(
            is_blue(pixel(&img, centre.0, centre.1)),
            "{scale}x the reference line over the inset"
        );
        // Off the line, the inset's fill covers the parent's data inside it:
        // a quarter down its plot, between its axes and off the component.
        let fill = pixel(
            &img,
            s(inset_area.x as f32 + inset_area.width as f32 * 0.3),
            s(inset_area.y as f32 + inset_area.height as f32 * 0.25),
        );
        assert!(
            fill[0] >= 245 && fill[1] >= 245 && fill[2] >= 245,
            "{scale}x inset fill {fill:?}"
        );
        // The component at 45 is drawn in the inset's own axes.
        let space = renderer::pixel_space_for_config(&inset.scaled(scale));
        use renderer::AnnotationSpace as _;
        let px = space
            .value_to_px(renderer::AnnotationAxis::X, -0.25)
            .unwrap();
        let py = space
            .value_to_px(renderer::AnnotationAxis::Y, 45.0)
            .unwrap();
        assert!(
            near(&img, (px.round() as u32, py.round() as u32), 3, is_red),
            "{scale}x the inset's component"
        );
        // A pointer on it picks the inset's series, the parent's covered.
        match pick(
            &mut r,
            &chart,
            &list,
            scale,
            (px.round() as u32, py.round() as u32),
        ) {
            Some(renderer::PickedData::HistogramBin {
                series_id,
                bin_index,
                ..
            }) => assert_eq!((series_id.as_str(), bin_index), ("inset", 2), "{scale}x"),
            other => panic!("{scale}x inset pick: {other:?}"),
        }
    }
}

// #205: insets draw as units in their tree order. An inset listed before
// the inset it is nested in is still drawn over it, a later sibling covers
// both, and the pointer goes to the inset drawn on top.
#[test]
fn nested_and_overlapping_insets_draw_and_pick_in_tree_order() {
    let mut r = renderer();
    let mut chart = chart_with_inset();
    // A, made large enough to hold an inset of its own.
    chart.config_mut().chart_area.0.width = 640;
    chart.config_mut().chart_area.0.height = 480;
    let parent = chart.config().data_area().unwrap().0;
    chart.config_mut().subplots[0].config.chart_area = ChartArea(Rect {
        x: parent.x + parent.width - 270,
        y: parent.y + 10,
        width: 260,
        height: 200,
    });
    let a = chart.config().subplots[0].config.clone();
    let a_data = a.data_area().unwrap().0;
    let filled = |area: Rect, fill: Color| {
        let mut inset = a.clone();
        inset.chart_area = ChartArea(area);
        inset.plot_background = Some(fill);
        renderer::Subplot::new(inset, &[])
            .with_series(Vec::new())
            .with_text_scale(Default::default())
    };
    const GREEN: Color = Color::from_rgb8(190, 235, 190);
    const CREAM: Color = Color::from_rgb8(255, 236, 190);
    // N, nested in A's data area, listed first.
    let nested = filled(
        Rect {
            x: a_data.x + 1,
            y: a_data.y + 1,
            width: a_data.width - 2,
            height: a_data.height - 2,
        },
        GREEN,
    );
    let n_data = nested.config.data_area().unwrap().0;
    // B, a sibling of A, over N's lower-left corner.
    let b_area = Rect {
        x: n_data.x + n_data.width / 2 - 160,
        y: n_data.y - 20,
        width: 160,
        height: 120,
    };
    let sibling = filled(b_area, CREAM);
    let b_data = sibling.config.data_area().unwrap().0;
    chart.config_mut().subplots.insert(0, nested);
    chart.config_mut().subplots.push(sibling);
    let list = [series("he", records()), inset_series()];
    // Points in N alone, in N under B, and in B's plot.
    let n_only = (n_data.x + n_data.width - 6, n_data.y + 6);
    let under_b = (b_data.x + b_data.width - 6, n_data.y + n_data.height - 6);
    assert!(
        under_b.0 > n_data.x && under_b.1 > b_data.y,
        "{n_data:?} {b_data:?}"
    );
    let config = chart.config();
    let at = |p: (u32, u32)| config.nested_subplot_at(p.0 as f32 + 0.5, p.1 as f32 + 0.5);
    let a_area = chart.config().subplots[1].config.chart_area.0;
    assert!(a_area.within(&parent), "{a_area:?} in {parent:?}");
    assert_eq!(at(n_only), Some(0), "N over A");
    assert_eq!(at(under_b), Some(2), "B over N");
    let a_only = (a_data.x + a_data.width - 1, a.chart_area.0.y + 2);
    assert_eq!(at(a_only), Some(1), "A outside N");
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        let s = |p: (u32, u32)| ((p.0 as f32 * scale) as u32, (p.1 as f32 * scale) as u32);
        let colour = |p: (u32, u32)| {
            let (x, y) = s(p);
            pixel(&img, x, y).to_vec()
        };
        assert_eq!(colour(n_only)[..3], [190, 235, 190], "{scale}x N over A");
        assert_eq!(colour(under_b)[..3], [255, 236, 190], "{scale}x B over N");
    }
}

// #205: a categorical axis takes a view's range as its category window.
// Only the slots inside it are drawn and picked, the annotation space
// follows it, and the full range clears it again.
#[test]
fn a_category_window_draws_and_picks_only_its_slots() {
    let mut r = renderer();
    let mut chart = chart();
    chart.set_x_range(0.5, 2.5);
    assert_eq!(chart.config().bottom_x.category_window, Some([0.5, 2.5]));
    assert_eq!(chart.config().validate_chart(), Ok(()));
    let list = [series("he", records())];
    let da = chart.config().data_area().unwrap().0;
    // Category `i` of the window sits at `(i - 0.5) / 2` of the plot.
    let at = |x: f64, y: f64, scale: f32| {
        let px = da.x as f64 + (x - 0.5) / 2.0 * da.width as f64;
        let py = da.y as f64 + (1.0 - y / 100.0) * da.height as f64;
        (
            (px * scale as f64).round() as u32,
            (py * scale as f64).round() as u32,
        )
    };
    {
        use renderer::AnnotationSpace as _;
        let space = renderer::pixel_space_for_config(chart.config());
        let px = space.value_to_px(renderer::AnnotationAxis::X, 2.0).unwrap();
        assert!(
            (px - at(2.0, 0.0, 1.0).0 as f32).abs() <= 1.0,
            "annotation x {px}"
        );
    }
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &list, scale);
        // Column c at 60 is drawn where the window puts it, and column a's
        // level (centre -0.25 of the plot) leaves no stroke in the plot.
        assert!(near(&img, at(2.0, 60.0, scale), 2, is_red), "{scale}x c");
        let left = (((da.x as f32 + 2.0) * scale) as u32, at(0.0, 20.0, scale).1);
        assert!(!near(&img, left, 1, is_red), "{scale}x a is outside");
        // Off the transition's end at the level's centre.
        match pick(&mut r, &chart, &list, scale, at(2.3, 60.0, scale)) {
            Some(renderer::PickedData::HistogramBin { bin_index, .. }) => {
                assert_eq!(bin_index, 3, "{scale}x")
            }
            other => panic!("{scale}x window pick: {other:?}"),
        }
    }
    chart.set_x_range(-0.5, 2.5);
    assert_eq!(chart.config().bottom_x.category_window, None);
}

fn is_magenta(p: &[u8]) -> bool {
    p[3] > 200 && p[0] > 200 && p[2] > 200 && p[1] < 80
}

// #205: the SSOT marker is drawn on every frame from the inset: the window
// around the parent slot the inset shows, and connectors that follow the
// inset when it moves. At 1x and 2x.
#[test]
fn the_inset_marker_is_drawn_and_follows_the_inset() {
    let mut r = renderer();
    let mut chart = chart_with_inset();
    chart.config_mut().chart_area.0.width = 640;
    chart.config_mut().chart_area.0.height = 480;
    let plot = chart.config().data_area().unwrap().0;
    // Right of the window around column b, then moved left of it.
    let place = |x: u32| Rect {
        x,
        y: plot.y + 8,
        width: 160,
        height: 120,
    };
    chart.config_mut().subplots[0].config.chart_area =
        ChartArea(place(plot.x + plot.width * 2 / 3 + 8));
    chart.config_mut().subplots[0].marker = Some(
        renderer::InsetMarker::new().with_line(
            renderer::AnnotationLineStyle::new()
                .with_color(Color::from_rgb8(255, 0, 255))
                .with_width(2.0)
                .with_style(renderer::line::LineStylePreset::Solid),
        ),
    );
    let list = [series("he", records()), inset_series()];
    for moved in [false, true] {
        if moved {
            chart.config_mut().subplots[0].config.chart_area = ChartArea(place(plot.x + 4));
        }
        let parts = chart.config().inset_marker_parts(0).expect("a marker");
        let [link, _] = parts.links.expect("connectors");
        for scale in [1.0f32, 2.0] {
            let img = export(&mut r, &chart, &list, scale);
            let s = |p: [f32; 2]| ((p[0] * scale).round() as u32, (p[1] * scale).round() as u32);
            let w = parts.window;
            // The window's bottom edge, off the level drawn at its centre.
            let edge = s([w.x + w.width * 0.25, w.y + w.height]);
            assert!(
                near(&img, edge, 2, is_magenta),
                "{scale}x window, moved {moved}"
            );
            // A point a third of the way along the first connector.
            let along = s([
                link[0][0] + (link[1][0] - link[0][0]) / 3.0,
                link[0][1] + (link[1][1] - link[0][1]) / 3.0,
            ]);
            assert!(
                near(&img, along, 2, is_magenta),
                "{scale}x connector, moved {moved}"
            );
        }
    }
}

// #414: an inset anchored in a subplot draws its marker in that subplot's
// panel: the window projected with the subplot's axes and the connectors to
// the inset, none of it on the root panel. Document export at 1x and 2x.
#[test]
fn an_inset_marker_lands_in_its_parent_subplot() {
    let mut r = renderer();
    let mut chart = chart();
    chart.config_mut().chart_area.0.width = 400;
    let blank = |area: Rect| {
        let mut config = renderer::default::default_config();
        config.chart_area = ChartArea(area);
        config.legend.visible = false;
        config.chart_title.visible = false;
        config
    };
    let right = blank(Rect {
        x: 420,
        y: 0,
        width: 400,
        height: HEIGHT,
    });
    let right_plot = right.data_area().unwrap().0;
    let zoom = blank(Rect {
        x: right_plot.x + 90,
        y: right_plot.y,
        width: 220,
        height: 200,
    });
    let subplot = |config, anchor, marker| {
        renderer::Subplot::new(config, &[])
            .with_series(Vec::new())
            .with_marker(marker)
            .with_text_scale(Default::default())
            .with_anchor(anchor)
    };
    let magenta = renderer::InsetMarker::new()
        .with_window(Some([[0.1, 0.3], [0.2, 0.4]]))
        .with_line(
            renderer::AnnotationLineStyle::new()
                .with_color(Color::from_rgb8(255, 0, 255))
                .with_width(2.0)
                .with_style(renderer::line::LineStylePreset::Solid),
        );
    let anchor =
        renderer::InsetAnchor::new(renderer::CellRef::Subplot(0), [[0.4, 0.95], [0.0, 0.7]]);
    let config = chart.config_mut();
    config.subplots.push(subplot(right, None, None));
    config
        .subplots
        .push(subplot(zoom, Some(anchor), Some(magenta)));
    let root = chart.config().chart_area.0;
    let parts = chart.config().inset_marker_parts(1).expect("a marker");
    let w = parts.window;
    assert!(w.x >= right_plot.x as f32, "{w:?} not in {right_plot:?}");
    let zoom_plot = chart
        .config()
        .subplot_config(1)
        .unwrap()
        .data_area()
        .unwrap()
        .0;
    assert!(
        w.x + w.width < zoom_plot.x as f32,
        "{w:?} left of {zoom_plot:?}"
    );
    let [link, _] = parts.links.expect("connectors");
    let list = [series("he", records())];
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        let s = |p: [f32; 2]| ((p[0] * scale).round() as u32, (p[1] * scale).round() as u32);
        // The window's edges and a third of the way along a connector.
        for (what, p) in [
            ("bottom edge", [w.x + w.width * 0.5, w.y + w.height]),
            ("left edge", [w.x, w.y + w.height * 0.5]),
            (
                "connector",
                [
                    link[0][0] + (link[1][0] - link[0][0]) / 3.0,
                    link[0][1] + (link[1][1] - link[0][1]) / 3.0,
                ],
            ),
        ] {
            assert!(near(&img, s(p), 2, is_magenta), "{scale}x {what} at {p:?}");
        }
        // Nothing of the marker on the root panel.
        let edge = ((root.x + root.width) as f32 * scale) as u32;
        let stray = (0..img.height)
            .flat_map(|y| (0..edge.min(img.width)).map(move |x| (x, y)))
            .find(|&(x, y)| is_magenta(pixel(&img, x, y)));
        assert_eq!(stray, None, "{scale}x marker ink on the root panel");
    }
}

/// The anchor space and text measure of `chart`'s panel at 1x.
fn layout_of(
    chart: &Chart,
    _levels: &EnergyLevelSeries,
) -> (renderer::PixelSpace, renderer::CpuTextMeasure) {
    let config = chart.config();
    (
        renderer::pixel_space_for_config(config),
        renderer::CpuTextMeasure::for_style(&config.draw_style),
    )
}

fn labelled(id: &str, column: &str, energy: f64) -> EnergyLevel {
    level(id, column, energy).with_label(Some(renderer::text::RichText::plain(
        id,
        Color::BLACK,
        12.0,
        "",
    )))
}

// #205: a crowd that a stack would push far from its strokes collapses
// its dense run to a bracket, so every drawn label stays within one and a
// half label heights of its own level; an isolated label is not moved.
#[test]
fn a_crowd_collapses_instead_of_fanning_out() {
    let chart = chart();
    let mut levels = EnergyLevelSeries::default();
    // Twelve levels about two thirds of a label apart: too far apart for
    // the dense-run rule, too close to stack near their strokes.
    for k in 0..12 {
        levels
            .levels
            .push(labelled(&format!("c{k}"), "b", 20.0 + 3.5 * k as f64));
    }
    levels.levels.push(labelled("alone", "b", 92.0));
    let (space, measure) = layout_of(&chart, &levels);
    let placement = renderer::energy_levels::LevelPlacement {
        space: &space,
        categories: chart.config().bottom_x.categories.as_deref().unwrap(),
        view: LevelView::Main,
        colorbar: None,
        picked: None,
    };
    let layout = placement.layout(&levels, &levels.style, &measure);
    let label = |i: usize| {
        placement.label(
            &levels,
            &levels.style,
            &layout,
            renderer::LabelPart::Level,
            i,
            &measure,
        )
    };
    let drawn: Vec<usize> = (0..12).filter(|&i| label(i).is_some()).collect();
    assert!(drawn.len() < 12, "the crowd collapses: {drawn:?}");
    assert!(
        drawn.contains(&0) && drawn.contains(&11),
        "its ends stay: {drawn:?}"
    );
    use renderer::AnnotationSpace as _;
    for i in (0..levels.levels.len()).filter(|&i| label(i).is_some()) {
        let rect = label(i).unwrap().rect();
        let stroke = space
            .value_to_px(renderer::AnnotationAxis::Y, levels.levels[i].energy)
            .unwrap();
        let shift = (rect.y + rect.height / 2.0 - stroke).abs();
        assert!(
            shift <= 1.5 * rect.height + 0.5,
            "label {i} moved {shift} px"
        );
    }
    let alone = label(12).expect("the isolated label").rect();
    let stroke = space
        .value_to_px(renderer::AnnotationAxis::Y, 92.0)
        .unwrap();
    assert!(
        (alone.y + alone.height / 2.0 - stroke).abs() < 1.0,
        "not moved"
    );
}

// #205: crowded labels in one column stack clear of each other, and a
// dense run (strokes closer than half a label) keeps only its first and
// last labels, joined by a bracket.
#[test]
fn crowded_labels_stack_apart_and_dense_runs_collapse() {
    let chart = chart();
    let mut levels = EnergyLevelSeries::default();
    // Five levels a little closer than a label is tall, then a run of
    // twenty a fraction of a label apart.
    for k in 0..5 {
        levels
            .levels
            .push(labelled(&format!("a{k}"), "b", 20.0 + 3.5 * k as f64));
    }
    for k in 0..20 {
        levels
            .levels
            .push(labelled(&format!("r{k}"), "b", 60.0 + 0.2 * k as f64));
    }
    let (space, measure) = layout_of(&chart, &levels);
    let placement = renderer::energy_levels::LevelPlacement {
        space: &space,
        categories: chart.config().bottom_x.categories.as_deref().unwrap(),
        view: LevelView::Main,
        colorbar: None,
        picked: None,
    };
    let layout = placement.layout(&levels, &levels.style, &measure);
    let label = |i: usize| {
        placement.label(
            &levels,
            &levels.style,
            &layout,
            renderer::LabelPart::Level,
            i,
            &measure,
        )
    };
    let rects: Vec<_> = (0..levels.levels.len())
        .filter_map(|i| label(i).map(|t| (i, t.rect())))
        .collect();
    // Every drawn label is clear of every other.
    for (n, (i, a)) in rects.iter().enumerate() {
        for (j, b) in &rects[n + 1..] {
            let apart = a.x + a.width <= b.x
                || b.x + b.width <= a.x
                || a.y + a.height <= b.y
                || b.y + b.height <= a.y;
            assert!(apart, "labels {i} and {j} overlap: {a:?} {b:?}");
        }
    }
    // The spaced five are all drawn; the dense run keeps its ends only.
    for i in 0..5 {
        assert!(label(i).is_some(), "label a{i}");
    }
    assert!(label(5).is_some() && label(24).is_some(), "the run's ends");
    assert!((6..24).all(|i| label(i).is_none()), "the run's middle");
}

// #205: a band fills its run, answers a pick on its fill for its first
// level, and its label picks as the band part.
#[test]
fn a_band_fills_its_run_and_answers_picks() {
    let mut r = renderer();
    let chart = chart();
    let mut levels = records();
    for (k, e) in [50.0, 52.0, 54.0, 56.0, 58.0].into_iter().enumerate() {
        levels.levels.push(level(&format!("n{k}"), "b", e));
    }
    levels.bands.push(
        renderer::energy_levels::LevelBand::new("run", "b", "n0", "n4").with_label(Some(
            renderer::text::RichText::plain("n ≥ 5", Color::BLACK, 14.0, ""),
        )),
    );
    levels.style.band.fill = Color::from_rgb8(0, 200, 200);
    levels.validate().unwrap();
    let list = [series("he", levels.clone())];
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &list, scale);
        // The fill between two strokes of the run.
        let (x, y) = at(&chart, 1.0, 51.0, scale);
        let p = pixel(&img, x, y);
        assert!(
            p[0] < 40 && p[1] > 150 && p[2] > 150,
            "{scale}x band fill {p:?}"
        );
        // A pick on the fill answers for the run's first level.
        let first = levels.levels.iter().position(|l| l.id == "n0").unwrap();
        match pick(&mut r, &chart, &list, scale, (x, y)) {
            Some(renderer::PickedData::HistogramBin { bin_index, .. }) => {
                assert_eq!(bin_index, first, "{scale}x band body")
            }
            other => panic!("{scale}x band body: {other:?}"),
        }
        // The band's label, right of the band's middle.
        let (bx, by) = at(&chart, 1.0 + 0.35, 54.0, scale);
        match pick(
            &mut r,
            &chart,
            &list,
            scale,
            (bx + (12.0 * scale) as u32, by),
        ) {
            Some(renderer::PickedData::ValueLabel {
                category_index,
                part,
                ..
            }) => assert_eq!(
                (category_index, part),
                (0, Some(renderer::LabelPart::Band)),
                "{scale}x band label"
            ),
            other => panic!("{scale}x band label: {other:?}"),
        }
    }
}

// #205: on the base layer a press on an inset's plot selects its frame. The
// frame's selection box and its eight handles lie inside the frame, so the
// box is composited into the inset's own panel wherever the inset is, at 1x
// and 2x; the parent's plot beside the inset stays the parent's.
#[test]
fn a_subplot_frame_selects_and_its_box_lies_inside_the_frame() {
    use renderer::axis_render::{AxisLayerKind, try_raster_chart_layer_to_rgba_with_selection_at};
    use renderer::layout::RectF;
    let r = renderer();
    let chart = chart_with_inset();
    let config = chart.config();
    let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
    let map = renderer::select::HitMap::for_active_layer(config);
    let plot = config.subplot_config(0).unwrap().data_area().unwrap().0;
    let centre = (
        plot.x as f32 + plot.width as f32 / 2.0,
        plot.y as f32 + plot.height as f32 / 2.0,
    );
    let hit = map
        .hit_test(config, &measure, centre.0, centre.1)
        .expect("the inset's plot is hit");
    assert_eq!(map.get(hit).unwrap().element_id(), "subplot_0:frame");
    let parent = config.data_area().unwrap().0;
    let beside = map
        .hit_test(
            config,
            &measure,
            parent.x as f32 + parent.width as f32 * 0.25,
            parent.y as f32 + parent.height as f32 * 0.75,
        )
        .expect("the parent's plot is hit");
    assert_eq!(map.get(beside).unwrap().element_id(), "data_area");
    for scale in [1.0f32, 2.0] {
        let scaled = Chart::new(config.scaled(scale));
        let sb = r
            .selection_box(&scaled, "subplot_0:frame")
            .expect("a selection box");
        let frame = RectF::from_rect(&scaled.config().subplots[0].config.chart_area.0);
        let rect = sb.rect();
        assert!(
            rect.x > frame.x
                && rect.y > frame.y
                && rect.x + rect.width < frame.x + frame.width
                && rect.y + rect.height < frame.y + frame.height,
            "{scale}x box {rect:?} inside frame {frame:?}"
        );
        let handles = sb.handles();
        assert_eq!(handles.len(), 8, "{scale}x");
        for handle in handles {
            assert!(
                frame.contains(handle.x, handle.y)
                    && frame.contains(handle.x + handle.width, handle.y + handle.height),
                "{scale}x handle {handle:?} inside frame {frame:?}"
            );
        }
        // Rastered into the inset's own panel, the highlight is drawn.
        let panel = scaled.config().subplot_config(0).unwrap();
        let plain = try_raster_chart_layer_to_rgba_with_selection_at(
            &panel,
            AxisLayerKind::Decoration,
            &[],
            1.0,
        )
        .unwrap();
        let selected = try_raster_chart_layer_to_rgba_with_selection_at(
            &panel,
            AxisLayerKind::Decoration,
            std::slice::from_ref(&sb),
            1.0,
        )
        .unwrap();
        let changed = plain
            .chunks(4)
            .zip(selected.chunks(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            changed > 0,
            "{scale}x the box is drawn in the inset's panel"
        );
    }
}

// #205: a subplot moved out of its parent is a panel of its own: the
// document grows to hold it, it draws there at 1x and 2x, a base-layer pick
// in it answers its series and steps over them, the vector exports carry
// it, and the moved document round-trips.
#[test]
fn a_subplot_moved_out_of_its_parent_draws_picks_and_exports_there() {
    let mut r = renderer();
    let mut chart = chart_with_inset();
    let list = vec![series("he", records()), inset_series()];
    let parent = chart.config().chart_area.0;
    let frame = Rect {
        x: parent.x + parent.width + 20,
        y: 30,
        width: 160,
        height: 120,
    };
    chart
        .config_mut()
        .set_subplot_area(0, ChartArea(frame))
        .unwrap();
    assert_eq!(chart.config().insets().count(), 0, "a panel of its own");
    assert_eq!(
        chart
            .config()
            .subplot_at(frame.x as f32 + 80.0, frame.y as f32 + 60.0),
        Some(0)
    );
    assert_eq!(
        chart
            .config()
            .subplot_at(parent.x as f32 + 40.0, parent.y as f32 + 40.0),
        None
    );
    let document = chart.config().document_area();
    assert_eq!((document.x, document.y), (0, 0));
    assert_eq!(document.x + document.width, frame.x + frame.width);
    let inset = chart.config().subplot_config(0).unwrap();
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), list.clone())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let s = |v: u32| (v as f32 * scale).round() as u32;
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        assert_eq!(
            (img.width, img.height),
            (s(document.width), s(document.height)),
            "{scale}x document size"
        );
        // The parent's lowest level still draws in column a.
        assert!(
            near(&img, at(&chart, -0.25, 20.0, scale), 3, is_red),
            "{scale}x parent"
        );
        // The subplot's component at 45 draws in its own axes at the new place.
        let space = renderer::pixel_space_for_config(&inset.scaled(scale));
        use renderer::AnnotationSpace as _;
        let px = space
            .value_to_px(renderer::AnnotationAxis::X, -0.25)
            .unwrap();
        let py = space
            .value_to_px(renderer::AnnotationAxis::Y, 45.0)
            .unwrap();
        let at_inset = (px.round() as u32, py.round() as u32);
        assert!(
            near(&img, at_inset, 3, is_red),
            "{scale}x the moved subplot's component"
        );
        // A base-layer pick there answers the subplot's series.
        let request = renderer::GpuPickRequest::new(
            [at_inset.0 as f32, at_inset.1 as f32],
            Rect {
                x: 0,
                y: 0,
                width: s(document.width),
                height: s(document.height),
            },
            scale,
            4.0 * scale,
        );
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
            }) => assert_eq!((series_id.as_str(), bin_index), ("inset", 2), "{scale}x"),
            other => panic!("{scale}x pick in the moved subplot: {other:?}"),
        }
        let svg = r
            .export_svg(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        // The subplot's levels are vector strokes of the level colour, in
        // the subplot's own clipped data slot (#234).
        assert!(!svg.contains("<image"), "{scale}x svg: no data image");
        assert!(
            svg.contains("stroke=\"#ff0000\""),
            "{scale}x svg: the levels are vector strokes"
        );
        let pdf = r
            .export_pdf(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        assert!(pdf.starts_with(b"%PDF"), "{scale}x pdf");
    }
    // The base-layer pick's selection steps over the subplot's drawn rows
    // as any energy-level selection does: the series list is the chart's.
    let mut stepped = chart.config().clone();
    stepped.picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "inset".into(),
                bin_index: 2,
                half: None,
            }]),
        );
    assert_eq!(stepped.step_selection(&list, 1, 0, |_| None), Ok(true));
    assert!(
        matches!(
            stepped.picked_data.as_ref().unwrap().refs[0],
            PickedDataRef::HistogramBin { bin_index: 3, .. }
        ),
        "{:?}",
        stepped.picked_data
    );
    assert_eq!(stepped.step_selection(&list, -1, 0, |_| None), Ok(true));
    assert!(matches!(
        stepped.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::HistogramBin { bin_index: 2, .. }
    ));
    r.chart_mut(id).unwrap().remove().unwrap();
    let json = serde_json::to_string(chart.config()).unwrap();
    let back: renderer::config::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, chart.config());
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
}

// #205: a frame move is an SSOT edit of the document: the registered chart
// redraws the inset at its new place at 1x and 2x.
#[test]
fn a_moved_frame_redraws_the_inset_where_it_now_is() {
    let mut r = renderer();
    let mut chart = chart_with_inset();
    chart.config_mut().subplots[0].config.plot_background = Some(Color::from_rgb8(255, 250, 200));
    let list = vec![series("he", records()), inset_series()];
    let id = r.register_chart(chart.config().clone(), list).unwrap();
    let before = chart.config().subplots[0].config.chart_area.0;
    let after = Rect {
        y: before.y + 60,
        ..before
    };
    // A quarter up the inset's plot, off the component's stroke.
    let probe = |frame: Rect, scale: f32| {
        let mut inset = chart.config().subplots[0].config.clone();
        inset.chart_area = ChartArea(frame);
        let plot = inset.data_area().unwrap().0;
        (
            ((plot.x as f32 + plot.width as f32 * 0.5) * scale).round() as u32,
            ((plot.y as f32 + plot.height as f32 * 0.75) * scale).round() as u32,
        )
    };
    let is_cream = |p: &[u8]| p[0] >= 250 && p[1] >= 245 && (150..=215).contains(&p[2]);
    for scale in [1.0f32, 2.0] {
        let first = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        let (x, y) = probe(before, scale);
        assert!(
            is_cream(pixel(&first, x, y)),
            "{scale}x the inset's fill at its first place"
        );
        let (x, y) = probe(after, scale);
        assert!(
            !is_cream(pixel(&first, x, y)),
            "{scale}x nothing of it at the next place yet"
        );
        let mut moved = chart.config().clone();
        moved.set_subplot_area(0, ChartArea(after)).unwrap();
        r.chart_mut(id).unwrap().set_config(moved).unwrap();
        let second = r
            .export_rgba(
                renderer::ExportSource::Registered(id),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        let (x, y) = probe(after, scale);
        assert!(
            is_cream(pixel(&second, x, y)),
            "{scale}x the fill follows the frame"
        );
        let (x, y) = probe(before, scale);
        assert!(
            !is_cream(pixel(&second, x, y)),
            "{scale}x and leaves its first place"
        );
        r.chart_mut(id)
            .unwrap()
            .set_config(chart.config().clone())
            .unwrap();
    }
}

// #205: while a host holds the display placement, a frame moved past the
// document's edge grows the document without rescaling the page under the
// pointer; the release fits the document to the surface again.
#[test]
fn a_held_display_keeps_its_scale_and_origin_while_a_frame_grows_the_document() {
    let mut r = renderer();
    let chart = chart_with_inset();
    let id = r
        .register_chart(
            chart.config().clone(),
            vec![series("he", records()), inset_series()],
        )
        .unwrap();
    let surface = (WIDTH * 2, HEIGHT * 2);
    r.chart_mut(id).unwrap().set_display(Some(surface)).unwrap();
    let (origin, scale) = {
        let (placed, _, scale) = r.chart(id).unwrap().display_config();
        (placed.chart_area.0, scale)
    };
    assert_eq!(scale, 2.0);
    r.chart_mut(id)
        .unwrap()
        .hold_display(renderer::DisplayHold::Held)
        .unwrap();
    let far = Rect {
        x: WIDTH + 20,
        y: 30,
        width: 160,
        height: 120,
    };
    let mut moved = chart.config().clone();
    moved.set_subplot_area(0, ChartArea(far)).unwrap();
    r.chart_mut(id).unwrap().set_config(moved.clone()).unwrap();
    {
        let (held, _, held_scale) = r.chart(id).unwrap().display_config();
        assert_eq!(held_scale, 2.0, "the hold keeps the scale");
        assert_eq!(held.chart_area.0, origin, "and the parent's place");
        assert_eq!(
            held.subplots[0].config.chart_area.0,
            Rect {
                x: origin.x + far.x * 2,
                y: origin.y + far.y * 2,
                width: far.width * 2,
                height: far.height * 2,
            },
            "the subplot is placed at the held scale from the parent's origin"
        );
    }
    r.chart_mut(id)
        .unwrap()
        .hold_display(renderer::DisplayHold::Released)
        .unwrap();
    let (_, _, fitted) = r.chart(id).unwrap().display_config();
    let document = moved.document_area();
    let (expected, _) = renderer::fit_display_panel((document.width, document.height), surface);
    assert_eq!(
        fitted, expected,
        "released, the document fits the surface again"
    );
    assert!(fitted < 2.0);
}

/// Whether `a` and `b` overlap by more than a hair.
fn rects_overlap(a: renderer::layout::RectF, b: renderer::layout::RectF) -> bool {
    a.x < b.x + b.width - 0.5
        && b.x < a.x + a.width - 0.5
        && a.y < b.y + b.height - 0.5
        && b.y < a.y + a.height - 0.5
}

/// The drawn level and band labels of `records` in `placement` that lie
/// on a level stroke or band fill of another column, on a limit line or on
/// another drawn label, and the transition labels that lie on another
/// drawn label, described.
fn labels_on_other_columns(
    placement: &renderer::energy_levels::LevelPlacement<'_>,
    records: &EnergyLevelSeries,
    style: &renderer::EnergyLevelStyle,
    measure: &renderer::CpuTextMeasure,
) -> Vec<String> {
    use renderer::LabelPart;
    use renderer::layout::RectF;
    let layout = placement.layout(records, style, measure);
    let half = style.level.width / 2.0;
    let stroke_rect = |row: usize| {
        placement
            .level_stroke(records, style, row)
            .map(|(a, b)| RectF {
                x: a[0].min(b[0]),
                y: a[1] - half,
                width: (b[0] - a[0]).abs(),
                height: half * 2.0,
            })
    };
    let row_of = |id: &str| records.levels.iter().position(|l| l.id == id);
    // Every obstacle with the column it belongs to.
    let mut obstacles: Vec<(RectF, &str, String)> = Vec::new();
    for (row, level) in records.levels.iter().enumerate() {
        if let Some(rect) = stroke_rect(row) {
            obstacles.push((rect, level.column.as_str(), format!("level {}", level.id)));
        }
    }
    for band in &records.bands {
        let (Some(first), Some(last)) = (row_of(&band.first), row_of(&band.last)) else {
            continue;
        };
        if let (Some(a), Some(b)) = (stroke_rect(first), stroke_rect(last)) {
            let top = a.y.min(b.y);
            let bottom = (a.y + a.height).max(b.y + b.height);
            obstacles.push((
                RectF {
                    x: a.x,
                    y: top,
                    width: a.width,
                    height: bottom - top,
                },
                band.column.as_str(),
                format!("band {}", band.id),
            ));
        }
    }
    // The limit lines, across the plot: no column owns them.
    for (index, limit) in records.limits.iter().enumerate() {
        if let Some((a, b)) = placement.limit_line(records, index) {
            obstacles.push((
                RectF {
                    x: a[0],
                    y: a[1] - 0.5,
                    width: b[0] - a[0],
                    height: 1.0,
                },
                "",
                format!("limit {}", limit.id),
            ));
        }
    }
    let mut found = Vec::new();
    let mut drawn: Vec<(String, RectF)> = Vec::new();
    for (part, len) in [
        (LabelPart::Level, records.levels.len()),
        (LabelPart::Band, records.bands.len()),
        (LabelPart::Transition, records.transitions.len()),
    ] {
        for index in 0..len {
            let Some(text) = placement.label(records, style, &layout, part, index, measure) else {
                continue;
            };
            let (column, id) = match part {
                LabelPart::Level => (&records.levels[index].column, &records.levels[index].id),
                LabelPart::Band => (&records.bands[index].column, &records.bands[index].id),
                _ => {
                    // A transition label crosses columns: only other labels
                    // count against it.
                    let rect = text.rect();
                    let id = &records.transitions[index].id;
                    for (name, other) in &drawn {
                        if rects_overlap(rect, *other) {
                            found.push(format!("{part:?} {id} on label {name}"));
                        }
                    }
                    drawn.push((format!("{part:?} {id}"), rect));
                    continue;
                }
            };
            let rect = text.rect();
            for (obstacle, owner, name) in &obstacles {
                if *owner != column.as_str() && rects_overlap(rect, *obstacle) {
                    found.push(format!("{part:?} {id} on {name}"));
                }
            }
            for (name, other) in &drawn {
                if rects_overlap(rect, *other) {
                    found.push(format!("{part:?} {id} on label {name}"));
                }
            }
            drawn.push((format!("{part:?} {id}"), rect));
        }
    }
    found
}

/// The level placement of every energy-level series in `config`'s panels.
fn each_level_panel(
    config: &renderer::Config,
    series: &[SeriesConfig],
    mut each: impl FnMut(
        &renderer::energy_levels::LevelPlacement<'_>,
        &EnergyLevelSeries,
        &EnergyLevelSeries,
        &renderer::CpuTextMeasure,
    ),
) {
    let expansion = config.expand().expect("the scene expands");
    for panel in &expansion.panels {
        let panel = &panel.config;
        let Some(categories) = panel.bottom_x.categories.as_deref() else {
            continue;
        };
        let space = renderer::pixel_space_for_config(panel);
        let measure = renderer::CpuTextMeasure::for_style(&panel.draw_style);
        for cfg in series {
            let Some(levels) = cfg.render_type.energy_levels() else {
                continue;
            };
            let records = match &levels.source {
                None => levels,
                Some(source) => match series
                    .iter()
                    .find(|s| s.series_id == *source)
                    .and_then(|s| s.render_type.energy_levels())
                {
                    Some(found) => found,
                    None => continue,
                },
            };
            let placement = renderer::energy_levels::LevelPlacement {
                space: &space,
                categories,
                view: levels.show,
                colorbar: panel.colorbar.as_ref(),
                picked: None,
            };
            each(&placement, levels, records, &measure);
        }
    }
}

// #248: a level label that would lie on the next column's band is drawn on
// its column's other side; the same label dragged by the host keeps its
// side.
#[test]
fn a_label_on_the_next_column_moves_to_its_other_side() {
    use renderer::{LabelPart, energy_levels::LevelBand};
    let chart = chart();
    let long = |id: &str, column: &str, energy: f64| {
        level(id, column, energy).with_label(Some(renderer::text::RichText::plain(
            "wide label",
            Color::BLACK,
            12.0,
            "",
        )))
    };
    let mut levels = EnergyLevelSeries::default();
    levels.levels.push(long("x", "b", 50.0));
    for k in 0..6 {
        levels
            .levels
            .push(level(&format!("c{k}"), "c", 40.0 + 4.0 * k as f64));
    }
    levels.bands.push(LevelBand::new("c-band", "c", "c0", "c5"));
    let (space, measure) = layout_of(&chart, &levels);
    let placement = renderer::energy_levels::LevelPlacement {
        space: &space,
        categories: chart.config().bottom_x.categories.as_deref().unwrap(),
        view: LevelView::Main,
        colorbar: None,
        picked: None,
    };
    let label_x = |levels: &EnergyLevelSeries| {
        let layout = placement.layout(levels, &levels.style, &measure);
        placement
            .label(
                levels,
                &levels.style,
                &layout,
                LabelPart::Level,
                0,
                &measure,
            )
            .expect("the label is drawn")
            .rect()
    };
    let (a, _) = placement
        .level_stroke(&levels, &levels.style, 0)
        .expect("the level is drawn");
    // On its right it would reach the band of column c.
    let mut right = levels.clone();
    right.style.label_side = renderer::energy_levels::LevelLabelSide::Right;
    right.levels[0].label_offset = [0.0, 0.5];
    assert!(
        !labels_on_other_columns(&placement, &right, &right.style, &measure).is_empty(),
        "the fixture puts the right-hand label on the band"
    );
    let rect = label_x(&right);
    assert!(rect.x > a[0], "a dragged label keeps its side: {rect:?}");
    // Undragged, it moves left of its stroke and clear of the band.
    let rect = label_x(&levels);
    assert!(
        rect.x + rect.width <= a[0],
        "the label is left of its stroke: {rect:?}, stroke from {}",
        a[0]
    );
    assert!(labels_on_other_columns(&placement, &levels, &levels.style, &measure).is_empty());
}

/// Whether segments `a` and `b` cross away from their ends.
fn segments_cross(a: ([f32; 2], [f32; 2]), b: ([f32; 2], [f32; 2])) -> bool {
    let side = |p: [f32; 2], q: [f32; 2], r: [f32; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let (d1, d2) = (side(b.0, b.1, a.0), side(b.0, b.1, a.1));
    let (d3, d4) = (side(a.0, a.1, b.0), side(a.0, a.1, b.1));
    d1 * d2 < -1e-3 && d3 * d4 < -1e-3
}

// #357: in the He, Ar and Cu scenes, at their own size and at 800x600, the
// arrows of a bundle (the transitions between the same two columns) never
// cross, no two arrow ends on one level meet (they are at least a step
// apart, or spread evenly over a stroke too short for that), and every end
// stays on its level's stroke. The scenes export at 1x and 2x.
#[test]
fn bundled_arrows_spread_along_their_levels_without_crossing() {
    let mut r = renderer();
    let mut found = Vec::new();
    for kind in [
        scenes::SceneKind::EnergyLevels,
        scenes::SceneKind::EnergyLevelsAr,
        scenes::SceneKind::EnergyLevelsCu,
    ] {
        for size in [None, Some((800, 600))] {
            let scene = scenes::build(&mut r, kind, 1_000).expect("scene");
            let mut chart = Chart::new(scene.config.clone());
            if let Some((w, h)) = size {
                chart.set_area(0, 0, w, h);
                chart.fit_layout();
            }
            let name = format!("{kind:?} {size:?}");
            each_level_panel(
                chart.config(),
                &scene.series,
                |placement, levels, records, measure| {
                    let style = &levels.style;
                    let layout = placement.layout(records, style, measure);
                    let row = |id: &str| records.levels.iter().position(|l| l.id == id);
                    let column = |id: &str| row(id).map(|i| records.levels[i].column.clone());
                    let mut drawn = Vec::new();
                    for (index, t) in records.transitions.iter().enumerate() {
                        let Some(arrow) = placement.transition_arrow(&layout, index) else {
                            continue;
                        };
                        let (Some(lower), Some(upper)) = (row(&t.lower), row(&t.upper)) else {
                            continue;
                        };
                        // Each end lies on its level's stroke.
                        for (end, level) in [
                            (arrow.0, upper),
                            (arrow.1, lower),
                            (arrow.0, lower),
                            (arrow.1, upper),
                        ] {
                            if let Some((a, b)) = placement.level_stroke(records, style, level)
                                && (end[1] - a[1]).abs() < 0.5
                                && t.x_offset == 0.0
                                && (end[0] < a[0].min(b[0]) - 0.5 || end[0] > a[0].max(b[0]) + 0.5)
                            {
                                found.push(format!(
                                    "{name}: {} leaves level {}",
                                    t.id, records.levels[level].id
                                ));
                            }
                        }
                        drawn.push((index, (column(&t.lower), column(&t.upper)), arrow));
                    }
                    for (i, (a, bundle_a, arrow_a)) in drawn.iter().enumerate() {
                        for (b, bundle_b, arrow_b) in &drawn[i + 1..] {
                            let (ta, tb) = (&records.transitions[*a], &records.transitions[*b]);
                            if bundle_a == bundle_b && segments_cross(*arrow_a, *arrow_b) {
                                found.push(format!("{name}: {} crosses {}", ta.id, tb.id));
                            }
                            // No two ends on one level meet.
                            for p in [arrow_a.0, arrow_a.1] {
                                for q in [arrow_b.0, arrow_b.1] {
                                    if (p[0] - q[0]).abs() < 1.0 && (p[1] - q[1]).abs() < 0.5 {
                                        found.push(format!(
                                            "{name}: {} and {} meet at {p:?}",
                                            ta.id, tb.id
                                        ));
                                    }
                                }
                            }
                        }
                    }
                },
            );
            for scale in [1.0, 2.0] {
                let options = renderer::ExportOptions::panel(scale).with_clear(Color::WHITE);
                let image = r
                    .export_rgba_blocking(
                        renderer::ExportSource::chart(&chart, &scene.series),
                        options,
                    )
                    .expect("export");
                assert_eq!(
                    image.width,
                    (chart.config().chart_area.0.width as f32 * scale) as u32,
                    "{name} {scale}x"
                );
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

// #411: two upper levels in columns a and c emit to one lower level in b.
// The two arrivals tie on their candidate end offset; the one from the
// left takes the left end and the one from the right the right end, in
// both record orders, so the shafts never cross above b. The geometry
// and the 1x and 2x exports are the same whichever transition is listed
// first.
#[test]
fn arrivals_at_one_level_take_the_side_they_come_from_in_any_order() {
    use renderer::energy_levels::LevelPlacement;
    let records = |right_first: bool| {
        let mut transitions = vec![
            transition("left", "lower", "upper_a"),
            transition("right", "lower", "upper_c"),
        ];
        if right_first {
            transitions.reverse();
        }
        EnergyLevelSeries::new()
            .with_levels(vec![
                level("upper_a", "a", 60.0),
                level("lower", "b", 20.0),
                level("upper_c", "c", 60.0),
            ])
            .with_transitions(transitions)
    };
    let mut r = renderer();
    let mut drawn = Vec::new();
    for right_first in [false, true] {
        let levels = records(right_first);
        let chart = chart();
        let (space, measure) = layout_of(&chart, &levels);
        let placement = LevelPlacement {
            space: &space,
            categories: chart.config().bottom_x.categories.as_deref().unwrap(),
            view: LevelView::Main,
            colorbar: None,
            picked: None,
        };
        let layout = placement.layout(&levels, &levels.style, &measure);
        let arrow = |id: &str| {
            let index = levels.transitions.iter().position(|t| t.id == id).unwrap();
            placement.transition_arrow(&layout, index).expect("drawn")
        };
        // Emission: from the upper level (`.0`) to the lower (`.1`).
        let (left, right) = (arrow("left"), arrow("right"));
        assert!(
            left.1[0] < right.1[0],
            "right_first {right_first}: {left:?} {right:?}"
        );
        assert!(!segments_cross(left, right), "{left:?} {right:?}");
        let series = [series("e", levels.clone())];
        let images: Vec<_> = [1.0, 2.0]
            .into_iter()
            .map(|scale| export(&mut r, &chart, &series, scale))
            .collect();
        drawn.push(((left, right), images));
    }
    assert_eq!(drawn[0].0, drawn[1].0, "the same arrows in both orders");
    for (a, b) in drawn[0].1.iter().zip(&drawn[1].1) {
        assert!(a.rgba == b.rgba, "the same image in both orders");
    }
}

/// The chart of #413's reproduction: 1000x800, columns A, B and C over
/// -0.5..2.5 and energies over 20..24, from the series' default config.
fn issue_413_chart(levels: &EnergyLevelSeries) -> Chart {
    let mut config = renderer::default::config_for_series(&mut [series("e", levels.clone())]);
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: 1000,
        height: 800,
    });
    config.bottom_x.categories = Some(
        vec![
            Category::new("A", "A"),
            Category::new("B", "B"),
            Category::new("C", "C"),
        ]
        .into(),
    );
    for x in [&mut config.bottom_x, &mut config.top_x] {
        (x.min, x.max, x.major_spacing) = (-0.5, 2.5, 1.0);
    }
    for y in [&mut config.left_y, &mut config.right_y] {
        (y.min, y.max, y.major_spacing) = (20.0, 24.0, 1.0);
    }
    Chart::new(config)
}

/// Every order of `items`, by Heap's algorithm.
fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    fn heap<T: Clone>(k: usize, items: &mut Vec<T>, out: &mut Vec<Vec<T>>) {
        if k <= 1 {
            out.push(items.clone());
            return;
        }
        for i in 0..k {
            heap(k - 1, items, out);
            let j = if k % 2 == 0 { i } else { 0 };
            items.swap(j, k - 1);
        }
    }
    let mut out = Vec::new();
    heap(items.len(), &mut items.to_vec(), &mut out);
    out
}

/// The arrows of `levels` in `chart` by transition id, emission from the
/// upper level (`.0`) to the lower (`.1`), in the order of `ids`.
fn arrows_by_id(
    chart: &Chart,
    levels: &EnergyLevelSeries,
    ids: &[&str],
) -> Vec<([f32; 2], [f32; 2])> {
    use renderer::energy_levels::LevelPlacement;
    let (space, measure) = layout_of(chart, levels);
    let placement = LevelPlacement {
        space: &space,
        categories: chart.config().bottom_x.categories.as_deref().unwrap(),
        view: LevelView::Main,
        colorbar: None,
        picked: None,
    };
    let layout = placement.layout(levels, &levels.style, &measure);
    ids.iter()
        .map(|id| {
            let index = levels.transitions.iter().position(|t| t.id == *id).unwrap();
            placement.transition_arrow(&layout, index).expect("drawn")
        })
        .collect()
}

/// Checks the arrows meeting one lower level, listed left arrivals first
/// in their order and then right arrivals in theirs: each takes its end in
/// that order, every two arrowheads are at least a head apart, and no
/// shaft crosses another.
fn assert_arrivals_in_order(name: &str, arrows: &[([f32; 2], [f32; 2])], head: f32) {
    for pair in arrows.windows(2) {
        assert!(
            pair[1].1[0] - pair[0].1[0] >= head,
            "{name}: ends out of order or overlapping: {arrows:?}"
        );
    }
    for (i, a) in arrows.iter().enumerate() {
        for b in &arrows[i + 1..] {
            assert!(!segments_cross(*a, *b), "{name}: {a:?} crosses {b:?}");
        }
    }
}

// #413: an upper level in column A and two in column C emit to one lower
// level in B, the reproduction of the issue. The two C arrows are a bundle
// whose offsets put its first end left of the centre, where the A arrow's
// end lay, so the A arrow crossed one of them just above B. The arrival
// from the left now takes the leftmost end, the two from the right keep
// their order (the steeper one from the higher level left of the other),
// the three arrowheads are a head apart and no shaft crosses another. The
// geometry and the 1x and 2x exports are the same for every order of the
// three records.
#[test]
fn a_left_arrival_takes_the_left_end_beside_a_right_bundle_in_any_order() {
    let ids = ["left", "right-high", "right-low"];
    let records = |order: &[&str]| {
        let mut levels = EnergyLevelSeries::new()
            .with_levels(vec![
                level("left", "A", 22.72),
                level("lower", "B", 20.96),
                level("right-low", "C", 23.07),
                level("right-high", "C", 23.74),
            ])
            .with_transitions(
                order
                    .iter()
                    .map(|upper| transition(upper, "lower", upper))
                    .collect(),
            );
        levels.style.transition.width = 2.0;
        levels
    };
    let mut r = renderer();
    let mut drawn = Vec::new();
    for order in permutations(&["right-high", "right-low", "left"]) {
        let levels = records(&order);
        let chart = issue_413_chart(&levels);
        let arrows = arrows_by_id(&chart, &levels, &ids);
        let head = levels.style.transition.head_width;
        assert!(head > 0.0);
        assert_arrivals_in_order(&format!("{order:?}"), &arrows, head);
        let series = [series("e", levels.clone())];
        let images: Vec<_> = [1.0, 2.0]
            .into_iter()
            .map(|scale| export(&mut r, &chart, &series, scale))
            .collect();
        drawn.push((order, arrows, images));
    }
    assert_eq!(drawn.len(), 6);
    let (_, arrows, images) = &drawn[0];
    for (order, other, other_images) in &drawn[1..] {
        assert_eq!(arrows, other, "{order:?}: the same arrows in every order");
        for (a, b) in images.iter().zip(other_images) {
            assert!(a.rgba == b.rgba, "{order:?}: the same image in every order");
        }
    }

    // An explicit `x_offset` still wins (Studio's He example sets -0.14 on
    // the left arrival): that arrow moves by exactly its offset, the others
    // keep their ends, and it stays the leftmost, a head clear of the rest.
    let mut offset = records(&["right-high", "right-low", "left"]);
    offset.transitions[2].x_offset = -0.14;
    let chart = issue_413_chart(&offset);
    let moved = arrows_by_id(&chart, &offset, &ids);
    use renderer::AnnotationSpace as _;
    let space = renderer::pixel_space_for_config(chart.config());
    let column = |x: f64| {
        space
            .value_to_px(renderer::AnnotationAxis::X, x)
            .expect("on the axis")
    };
    let shift = column(1.0 - 0.14) - column(1.0);
    assert!(shift < -1.0, "{shift}");
    for (end, start) in [(moved[0].0, arrows[0].0), (moved[0].1, arrows[0].1)] {
        assert!((end[0] - (start[0] + shift)).abs() < 1e-3, "{moved:?}");
        assert_eq!(end[1], start[1]);
    }
    assert_eq!(
        moved[1..],
        arrows[1..],
        "the right arrivals keep their ends"
    );
    assert_arrivals_in_order("x_offset", &moved, offset.style.transition.head_width);
    let series = [series("e", offset)];
    for scale in [1.0, 2.0] {
        let image = export(&mut r, &chart, &series, scale);
        assert_eq!(image.width, (1000.0 * scale) as u32);
    }
}

// #413: two upper levels in column A and two in column C emit to one lower
// level in B, a bundle on each side. Both arrivals from the left take ends
// left of both from the right, each bundle keeps its order, the four
// arrowheads are a head apart and no shaft crosses another, for every order
// of the records; the 1x and 2x exports are the same in every order.
#[test]
fn bundles_from_both_sides_take_their_own_sides_in_any_order() {
    let ids = ["left-low", "left-high", "right-high", "right-low"];
    let records = |order: &[&str]| {
        EnergyLevelSeries::new()
            .with_levels(vec![
                level("left-low", "A", 22.72),
                level("left-high", "A", 23.52),
                level("lower", "B", 20.96),
                level("right-low", "C", 23.07),
                level("right-high", "C", 23.74),
            ])
            .with_transitions(
                order
                    .iter()
                    .map(|upper| transition(upper, "lower", upper))
                    .collect(),
            )
    };
    let mut r = renderer();
    let mut first: Option<(Vec<_>, Vec<RasterImage>)> = None;
    for (n, order) in permutations(&ids).into_iter().enumerate() {
        let levels = records(&order);
        let chart = issue_413_chart(&levels);
        let arrows = arrows_by_id(&chart, &levels, &ids);
        // Left arrivals: the flatter one from the lower level outermost,
        // as the right bundle's flatter one is.
        assert_arrivals_in_order(
            &format!("{order:?}"),
            &arrows,
            levels.style.transition.head_width,
        );
        // Every order is checked for its geometry; the first, a middle and
        // the last also for their images.
        let images: Vec<RasterImage> = if [0, 11, 23].contains(&n) {
            let series = [series("e", levels.clone())];
            [1.0, 2.0]
                .into_iter()
                .map(|scale| export(&mut r, &chart, &series, scale))
                .collect()
        } else {
            Vec::new()
        };
        match &first {
            None => first = Some((arrows, images)),
            Some((a, i)) => {
                assert_eq!(*a, arrows, "{order:?}: the same arrows in every order");
                for (x, y) in i.iter().zip(&images) {
                    assert!(x.rgba == y.rgba, "{order:?}: the same image");
                }
            }
        }
    }
}

// #413: in the He, Ar, Cu and U scenes, at their own size and at 800x600,
// two arrows that meet one level from the same half (both above it, or
// both below) and from opposite sides never cross: the one from the left
// takes the end left of the one from the right. Before #413 the Cu 4p
// levels broke this below them, where the 324.8 and 327.4 nm lines to the
// left left from right of the 510.6 and 578.2 nm lines to the right. The
// scenes export at 1x and 2x.
#[test]
fn scene_arrows_from_opposite_sides_never_cross_at_a_shared_level() {
    let mut r = renderer();
    let mut found = Vec::new();
    for kind in [
        scenes::SceneKind::EnergyLevels,
        scenes::SceneKind::EnergyLevelsAr,
        scenes::SceneKind::EnergyLevelsCu,
        scenes::SceneKind::EnergyLevelsU,
    ] {
        for size in [None, Some((800, 600))] {
            let scene = scenes::build(&mut r, kind, 1_000).expect("scene");
            let mut chart = Chart::new(scene.config.clone());
            if let Some((w, h)) = size {
                chart.set_area(0, 0, w, h);
                chart.fit_layout();
            }
            let name = format!("{kind:?} {size:?}");
            each_level_panel(
                chart.config(),
                &scene.series,
                |placement, levels, records, measure| {
                    let layout = placement.layout(records, &levels.style, measure);
                    let row = |id: &str| records.levels.iter().position(|l| l.id == id);
                    // Per drawn arrow: its index and its two (row, end,
                    // other end) meetings.
                    let mut meetings = Vec::new();
                    for (index, t) in records.transitions.iter().enumerate() {
                        let Some(arrow) = placement.transition_arrow(&layout, index) else {
                            continue;
                        };
                        let (Some(lower), Some(upper)) = (row(&t.lower), row(&t.upper)) else {
                            continue;
                        };
                        // Emission: from the upper level (`.0`) to the lower.
                        meetings.push((index, lower, arrow.1, arrow.0, arrow));
                        meetings.push((index, upper, arrow.0, arrow.1, arrow));
                    }
                    for (i, a) in meetings.iter().enumerate() {
                        for b in &meetings[i + 1..] {
                            let (here_a, there_a, here_b, there_b) = (a.2, a.3, b.2, b.3);
                            let same_half = (there_a[1] - here_a[1]).signum()
                                == (there_b[1] - here_b[1]).signum();
                            let opposite =
                                (there_a[0] - here_a[0]) * (there_b[0] - here_b[0]) < 0.0;
                            if a.0 != b.0
                                && a.1 == b.1
                                && same_half
                                && opposite
                                && segments_cross(a.4, b.4)
                            {
                                let id = |k: usize| records.transitions[k].id.clone();
                                found.push(format!(
                                    "{name}: {} crosses {} at level {}",
                                    id(a.0),
                                    id(b.0),
                                    records.levels[a.1].id
                                ));
                            }
                        }
                    }
                },
            );
            for scale in [1.0, 2.0] {
                let image = export(&mut r, &chart, &scene.series, scale);
                assert_eq!(
                    image.width,
                    (chart.config().chart_area.0.width as f32 * scale) as u32,
                    "{name} {scale}x"
                );
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

// #248: in the He, Ar, Cu, U and every-level Ar scenes no drawn level or
// band label lies on another column's level stroke or band fill, on a limit
// line, or on another label, and no transition label on another label.
#[test]
fn scene_level_labels_stay_off_other_columns() {
    let mut r = renderer();
    let mut all = Vec::new();
    for kind in [
        scenes::SceneKind::EnergyLevels,
        scenes::SceneKind::EnergyLevelsAr,
        scenes::SceneKind::EnergyLevelsCu,
        scenes::SceneKind::EnergyLevelsU,
        scenes::SceneKind::EnergyLevelsArAll,
    ] {
        let scene = scenes::build(&mut r, kind, 1_000).expect("scene");
        let mut found = Vec::new();
        each_level_panel(
            &scene.config,
            &scene.series,
            |placement, levels, records, measure| {
                found.extend(labels_on_other_columns(
                    placement,
                    records,
                    &levels.style,
                    measure,
                ));
            },
        );
        all.extend(found.into_iter().map(|f| format!("{kind:?}: {f}")));
    }
    assert!(all.is_empty(), "{all:#?}");
}

/// Every level and band label of the series in `config` that lies on a
/// stroke or fill of its own column's neighbours, on a limit line or on
/// another label, described per `name`.
fn scene_collisions(name: &str, config: &renderer::Config, series: &[SeriesConfig]) -> Vec<String> {
    let mut found = Vec::new();
    each_level_panel(config, series, |placement, levels, records, measure| {
        found.extend(
            labels_on_other_columns(placement, records, &levels.style, measure)
                .into_iter()
                .map(|f| format!("{name}: {f}")),
        );
    });
    found
}

fn slot_fractions(series: &[SeriesConfig]) -> Vec<f32> {
    series
        .iter()
        .filter_map(|s| s.render_type.energy_levels())
        .map(|l| l.style.level.slot_fraction)
        .collect()
}

// #357: registration narrows each Grotrian series' strokes once so its level
// labels fit before the next column, at the scene's size and in an 800x600
// chart; the value is written to the SSOT, a second fit keeps it, and the
// `as_given` opt-out and a `Fixed` document keep the stored share. The
// registered chart exports at 1x and 2x as its stored document does.
#[test]
fn registration_fits_the_level_slots_once() {
    let mut r = renderer();
    let mut all = Vec::new();
    let mut narrowed = 0;
    for kind in [
        scenes::SceneKind::EnergyLevels,
        scenes::SceneKind::EnergyLevelsAr,
        scenes::SceneKind::EnergyLevelsCu,
    ] {
        for size in [None, Some((800, 600))] {
            let scene = scenes::build(&mut r, kind, 1_000).expect("scene");
            // A new document keeps its layout fitted, as the gallery's do.
            let mut config = scene.config.clone();
            config.layout_state = renderer::LayoutState::Fitted;
            let mut chart = Chart::new(config);
            if let Some((w, h)) = size {
                chart.set_area(0, 0, w, h);
                chart.fit_layout();
            }
            let name = format!("{kind:?} {size:?}");
            let given = slot_fractions(&scene.series);
            let id = r
                .register_chart(chart.config().clone(), scene.series.clone())
                .expect("register");
            let config = r.chart(id).unwrap().config().clone();
            let series = r.chart(id).unwrap().series().to_vec();
            let fitted = slot_fractions(&series);
            for (g, f) in given.iter().zip(&fitted) {
                assert!(f <= g && *f >= 0.35f32.min(*g), "{name}: {g} -> {f}");
                if f < g {
                    narrowed += 1;
                }
            }
            all.extend(scene_collisions(&name, &config, &series));

            // A second fit keeps the stored share.
            let mut held = Chart::new(config.clone());
            let mut again = series.clone();
            r.fit_ranges(&mut held, &mut again).unwrap();
            assert_eq!(slot_fractions(&again), fitted, "{name}: refit");

            // The opt-outs keep the share as given.
            let as_given = r
                .register_chart_as_given(chart.config().clone(), scene.series.clone())
                .expect("register as given");
            assert_eq!(
                slot_fractions(r.chart(as_given).unwrap().series()),
                given,
                "{name}: as given"
            );
            let mut fixed = chart.config().clone();
            fixed.layout_state = renderer::LayoutState::Fixed;
            let fixed = r.register_chart(fixed, scene.series.clone()).unwrap();
            assert_eq!(
                slot_fractions(r.chart(fixed).unwrap().series()),
                given,
                "{name}: fixed"
            );

            if size.is_some() {
                let stored = Chart::as_given(config.clone());
                for scale in [1.0, 2.0] {
                    let options = renderer::ExportOptions::panel(scale).with_clear(Color::WHITE);
                    let registered = r
                        .export_rgba_blocking(renderer::ExportSource::Registered(id), options)
                        .unwrap();
                    let own = r
                        .export_rgba_blocking(
                            renderer::ExportSource::chart(&stored, &series),
                            options,
                        )
                        .unwrap();
                    assert_eq!(registered.rgba, own.rgba, "{name} {scale}x");
                }
            }
            for chart in [id, as_given, fixed] {
                r.chart_mut(chart).unwrap().remove().unwrap();
            }
        }
    }
    assert!(narrowed > 0, "some scene is narrowed");
    assert!(all.is_empty(), "{all:#?}");
}

// Wavelength labels and the corner note (#258) -------------------------

const MAGENTA: Color = Color::from_rgb8(255, 0, 255);
/// The pixels of `img` inside the logical `rect` drawn at `scale` for which
/// `pred` holds.
fn ink_in(
    img: &RasterImage,
    rect: renderer::layout::RectF,
    scale: f32,
    pred: fn(&[u8]) -> bool,
) -> usize {
    let x0 = (rect.x * scale).floor().max(0.0) as u32;
    let y0 = (rect.y * scale).floor().max(0.0) as u32;
    let x1 = (((rect.x + rect.width) * scale).ceil() as u32).min(img.width);
    let y1 = (((rect.y + rect.height) * scale).ceil() as u32).min(img.height);
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| pred(pixel(img, x, y)))
        .count()
}

fn centre_px(rect: renderer::layout::RectF, scale: f32) -> (u32, u32) {
    (
        ((rect.x + rect.width / 2.0) * scale).round() as u32,
        ((rect.y + rect.height / 2.0) * scale).round() as u32,
    )
}

/// Labels written from the wavelengths: one decimal and the labels' own
/// unit, `nm`, in magenta.
fn wavelength_labels() -> renderer::WavelengthLabels {
    renderer::WavelengthLabels::new()
        .with_format(
            renderer::format::PlainNumberFormat::new()
                .with_decimals(Some(1))
                .with_trim_zeros(false),
        )
        .with_unit(Some("nm".into()))
        .with_text(renderer::text::RichText::plain("", MAGENTA, 14.0, ""))
}

/// `records()` with its line at 587.56 nm, labelled by the renderer.
fn labelled_records() -> EnergyLevelSeries {
    let mut levels = records();
    levels.transitions[0].wavelength = Some(587.56);
    levels.style.wavelength_labels = Some(wavelength_labels());
    levels
}

/// The drawn label of transition 0 of `levels` in the main view of
/// `chart`, at 1x: its characters and its rectangle.
fn transition_label(
    chart: &Chart,
    levels: &EnergyLevelSeries,
) -> Option<(String, renderer::layout::RectF)> {
    use renderer::{LabelPart, energy_levels::LevelPlacement};
    let (space, measure) = layout_of(chart, levels);
    let placement = LevelPlacement {
        space: &space,
        categories: chart.config().bottom_x.categories.as_deref().unwrap_or(&[]),
        view: LevelView::Main,
        colorbar: None,
        picked: None,
    };
    let layout = placement.layout(levels, &levels.style, &measure);
    let text = placement.label(
        levels,
        &levels.style,
        &layout,
        LabelPart::Transition,
        0,
        &measure,
    )?;
    let renderer::sink::TextRef::Rich(rich) = text.text else {
        return None;
    };
    Some((rich.segments.iter().map(|s| s.text).collect(), text.rect()))
}

// #258: a label the renderer writes from a transition's wavelength is
// drawn, picked as the transition's value label and moved by its drag
// offset, exactly as a host label; a host label wins over it. At 1x and
// 2x.
#[test]
fn a_wavelength_label_draws_picks_and_drags_like_a_host_label() {
    use renderer::LabelPart;
    let mut r = renderer();
    let chart = chart();
    let mut levels = labelled_records();
    let (text, rect) = transition_label(&chart, &levels).expect("a formatted label");
    assert_eq!(text, "587.6 nm");
    let mut unlabelled = labelled_records();
    unlabelled.style.wavelength_labels = None;
    assert_eq!(transition_label(&chart, &unlabelled), None);
    let picked_label = |r: &mut Renderer, levels: &EnergyLevelSeries, rect, scale| match pick(
        r,
        &chart,
        &[series("he", levels.clone())],
        scale,
        centre_px(rect, scale),
    ) {
        Some(renderer::PickedData::ValueLabel {
            category_index,
            part,
            ..
        }) => (category_index, part),
        other => panic!("{scale}x the label: {other:?}"),
    };
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[series("he", levels.clone())], scale);
        assert!(
            ink_in(&img, rect, scale, is_magenta) > 0,
            "{scale}x the label is drawn"
        );
        let none = export(&mut r, &chart, &[series("he", unlabelled.clone())], scale);
        assert_eq!(ink_in(&none, rect, scale, is_magenta), 0, "{scale}x");
        assert_eq!(
            picked_label(&mut r, &levels, rect, scale),
            (0, Some(LabelPart::Transition)),
            "{scale}x"
        );
    }
    // Dragged: drawn and picked where its offset puts it.
    assert_eq!(
        levels.drag_label(LabelPart::Transition, 0, 30.0, -40.0),
        renderer::layout::NudgeResult::Moved
    );
    let (_, moved) = transition_label(&chart, &levels).unwrap();
    assert!(
        (moved.x - rect.x).abs() > 10.0 || (moved.y - rect.y).abs() > 10.0,
        "{rect:?} -> {moved:?}"
    );
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &[series("he", levels.clone())], scale);
        assert!(ink_in(&img, moved, scale, is_magenta) > 0, "{scale}x moved");
        assert_eq!(
            picked_label(&mut r, &levels, moved, scale),
            (0, Some(LabelPart::Transition)),
            "{scale}x moved"
        );
    }
    // A host label wins over the formatted one.
    levels.transitions[0].label = Some(renderer::text::RichText::plain("He", BLUE, 14.0, ""));
    assert_eq!(transition_label(&chart, &levels).unwrap().0, "He");
}

/// The arrow of transition 0 of `levels` in the main view of `chart`, at
/// 1x, tail then tip.
fn transition_0_arrow(chart: &Chart, levels: &EnergyLevelSeries) -> ([f32; 2], [f32; 2]) {
    use renderer::energy_levels::LevelPlacement;
    let (space, measure) = layout_of(chart, levels);
    let placement = LevelPlacement {
        space: &space,
        categories: chart.config().bottom_x.categories.as_deref().unwrap_or(&[]),
        view: LevelView::Main,
        colorbar: chart.config().colorbar.as_ref(),
        picked: None,
    };
    let layout = placement.layout(levels, &levels.style, &measure);
    placement
        .transition_arrow(&layout, 0)
        .expect("the arrow is drawn")
}

/// The pixel `t` of the way along `arrow`, at `scale`.
fn along(arrow: ([f32; 2], [f32; 2]), t: f32, scale: f32) -> (u32, u32) {
    let (a, b) = arrow;
    (
        ((a[0] + (b[0] - a[0]) * t) * scale) as u32,
        ((a[1] + (b[1] - a[1]) * t) * scale) as u32,
    )
}

/// The mean colour of the 3 x 3 pixels around `p`.
fn mean_rgb(img: &RasterImage, p: (u32, u32)) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    for dy in 0..3 {
        for dx in 0..3 {
            let px = pixel(img, p.0 + dx - 1, p.1 + dy - 1);
            for c in 0..3 {
                sum[c] += f32::from(px[c]) / 255.0 / 9.0;
            }
        }
    }
    sum
}

// #357: an arrow's colour is its own (`Transition.color`), else its
// wavelength's (`color_by_wavelength`), else its value's through the colour
// bar (`color_by_value`), else the style's; the wavelength is never
// rewritten, and a formatted label takes its arrow's own colour, darkened
// for contrast on a light chart. A label's knockout breaks every shaft under
// its box, the arrow still picks on both sides of the gap, the picked
// highlight draws the gap too, and the fields round-trip and are omitted
// while unset. At 1x and 2x.
#[test]
fn transition_colours_follow_their_precedence_and_labels_knock_out_shafts() {
    use renderer::{LabelPart, SpectralColors};
    let mut r = renderer();
    let mut chart = chart();
    chart.config_mut().colorbar = Some(renderer::config::ColorBarOptions::default());
    let colorbar = chart.config().colorbar.clone().unwrap();
    let mut levels = labelled_records();
    levels.style.transition.label_knockout = false;
    levels.transitions[0].value = Some(colorbar.axis.min);
    let arrow = transition_0_arrow(&chart, &levels);
    let colour_at = |r: &mut Renderer, levels: &EnergyLevelSeries, scale: f32| {
        let img = export(r, &chart, &[series("he", levels.clone())], scale);
        mean_rgb(&img, along(arrow, 0.15, scale))
    };
    let near = |got: [f32; 3], want: Color, what: &str| {
        let d = (got[0] - want.r).abs() + (got[1] - want.g).abs() + (got[2] - want.b).abs();
        assert!(d < 0.35, "{what}: {got:?} vs {want:?}");
    };
    let spectral = SpectralColors::default();
    let yellow = spectral.color(587.56).unwrap();
    assert!(
        yellow.r > 0.9 && yellow.g > 0.8 && yellow.b < 0.1,
        "{yellow:?}"
    );
    let mapped = colorbar
        .colormap
        .sample(colorbar.normalized_z(colorbar.axis.min).unwrap());
    for scale in [1.0f32, 2.0] {
        // The style's colour.
        near(
            colour_at(&mut r, &levels, scale),
            GREEN,
            &format!("{scale}x style"),
        );
        // The value's, through the colour bar.
        let mut by_value = levels.clone();
        by_value.style.transition.color_by_value = true;
        near(
            colour_at(&mut r, &by_value, scale),
            mapped,
            &format!("{scale}x value"),
        );
        // The wavelength's, over the value's.
        let mut by_wavelength = by_value.clone();
        by_wavelength.style.transition.color_by_wavelength = Some(spectral);
        near(
            colour_at(&mut r, &by_wavelength, scale),
            yellow,
            &format!("{scale}x wavelength"),
        );
        assert_eq!(by_wavelength.transitions[0].wavelength, Some(587.56));
        // The host's, over every mapping.
        let mut own = by_wavelength.clone();
        own.transitions[0].color = Some(BLUE);
        near(
            colour_at(&mut r, &own, scale),
            BLUE,
            &format!("{scale}x own"),
        );
    }
    // The formatted label takes its arrow's own colour as it is. A colour
    // below 4.5:1 on the chart (587.6 nm yellow on white) is outlined in
    // near-black; one that reads (447 nm blue) stays plain, as does a host
    // label.
    let label_of = |levels: &EnergyLevelSeries| {
        let (space, measure) = layout_of(&chart, levels);
        let placement = renderer::energy_levels::LevelPlacement {
            space: &space,
            categories: chart.config().bottom_x.categories.as_deref().unwrap_or(&[]),
            view: LevelView::Main,
            colorbar: None,
            picked: None,
        };
        let layout = placement.layout(levels, &levels.style, &measure);
        let text = placement
            .label(
                levels,
                &levels.style,
                &layout,
                LabelPart::Transition,
                0,
                &measure,
            )
            .expect("the label");
        let renderer::sink::TextRef::Rich(rich) = text.text else {
            panic!("a rich label");
        };
        (rich.color, text.outline, text.rect())
    };
    let mut by_wavelength = levels.clone();
    by_wavelength.style.transition.color_by_wavelength = Some(spectral);
    let (ink, outline, outlined_rect) = label_of(&by_wavelength);
    assert_eq!(ink, yellow, "the label keeps its arrow's hue");
    let outline = outline.expect("a faint label is outlined");
    assert!(outline.color.r < 0.2 && outline.width == 1.0, "{outline:?}");
    let mut blue = by_wavelength.clone();
    blue.transitions[0].wavelength = Some(447.15);
    let (ink, outline, _) = label_of(&blue);
    assert_eq!(Some(ink), spectral.color(447.15));
    assert_eq!(outline, None, "a readable label stays plain");
    let mut hosted = by_wavelength.clone();
    hosted.transitions[0].label = Some(renderer::text::RichText::plain("x", BLUE, 14.0, ""));
    assert_eq!(label_of(&hosted).1, None, "a host label is not outlined");
    let (_, _, plain_rect) = label_of(&levels);
    assert_eq!(outlined_rect, plain_rect, "the outline leaves the hit box");
    // Drawn: dark outline pixels ring the yellow glyphs at 1x and 2x, with
    // four times the count at 2x (2x is 1x scaled), and the label still
    // picks as before.
    let is_dark = |p: &[u8]| p[0] < 60 && p[1] < 60 && p[2] < 70;
    let mut counts = Vec::new();
    for scale in [1.0f32, 2.0] {
        let lit = export(
            &mut r,
            &chart,
            &[series("he", by_wavelength.clone())],
            scale,
        );
        let plain = export(&mut r, &chart, &[series("he", blue.clone())], scale);
        // The pixels the faint label darkens over the same chart with a
        // readable label: its outline.
        let (x0, y0) = (
            (outlined_rect.x * scale) as u32,
            (outlined_rect.y * scale) as u32,
        );
        let (x1, y1) = (
            ((outlined_rect.x + outlined_rect.width) * scale).ceil() as u32,
            ((outlined_rect.y + outlined_rect.height) * scale).ceil() as u32,
        );
        let added = (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| is_dark(pixel(&lit, x, y)) && !is_dark(pixel(&plain, x, y)))
            .count();
        assert!(added > 20, "{scale}x the outline is drawn: {added}");
        counts.push(added as f32);
        match pick(
            &mut r,
            &chart,
            &[series("he", by_wavelength.clone())],
            scale,
            centre_px(outlined_rect, scale),
        ) {
            Some(renderer::PickedData::ValueLabel {
                part: Some(LabelPart::Transition),
                ..
            }) => {}
            other => panic!("{scale}x the outlined label picks: {other:?}"),
        }
    }
    let ratio = counts[1] / counts[0];
    assert!((2.5..=5.5).contains(&ratio), "2x outline ink {ratio} x 1x");
    // SVG and PDF carry the stroke under the fill.
    let svg = r
        .export_svg_blocking(
            renderer::ExportSource::chart(&chart, &[series("he", by_wavelength.clone())]),
            renderer::ExportOptions::document(1.0),
        )
        .expect("svg");
    assert!(
        svg.contains("paint-order=\"stroke\""),
        "the SVG strokes the glyphs"
    );
    let plain_svg = r
        .export_svg_blocking(
            renderer::ExportSource::chart(&chart, &[series("he", blue.clone())]),
            renderer::ExportOptions::document(1.0),
        )
        .expect("svg");
    assert!(
        !plain_svg.contains("paint-order"),
        "no stroke without an outline"
    );
    let pdf = r
        .export_pdf_blocking(
            renderer::ExportSource::chart(&chart, &[series("he", by_wavelength.clone())]),
            renderer::ExportOptions::document(1.0),
        )
        .expect("pdf");
    let plain_pdf = r
        .export_pdf_blocking(
            renderer::ExportSource::chart(&chart, &[series("he", blue.clone())]),
            renderer::ExportOptions::document(1.0),
        )
        .expect("pdf");
    assert!(pdf.len() > plain_pdf.len(), "the PDF strokes the glyphs");

    // Knockout: a label dragged onto the middle of its arrow. The shaft is
    // broken only under the glyphs' ink: under every glyph no shaft ink is
    // left, while a spaced label's empty middle leaves the shaft whole.
    use renderer::text::MeasureText as _;
    let placed = |levels: &EnergyLevelSeries| {
        let (space, measure) = layout_of(&chart, levels);
        let placement = renderer::energy_levels::LevelPlacement {
            space: &space,
            categories: chart.config().bottom_x.categories.as_deref().unwrap_or(&[]),
            view: LevelView::Main,
            colorbar: None,
            picked: None,
        };
        let layout = placement.layout(levels, &levels.style, &measure);
        let text = placement
            .label(
                levels,
                &levels.style,
                &layout,
                LabelPart::Transition,
                0,
                &measure,
            )
            .expect("the label");
        let (rich, _) = text.text.rich().expect("a rich label");
        let mut ink = Vec::new();
        measure.ink_boxes(rich, text.origin, &mut |r| ink.push(r));
        (text.rect(), ink)
    };
    // The label's place depends on its offset only through the drag, so a
    // few corrections centre it on the arrow's middle.
    let onto_middle = |levels: &mut EnergyLevelSeries| {
        let mid = [
            (arrow.0[0] + arrow.1[0]) / 2.0,
            (arrow.0[1] + arrow.1[1]) / 2.0,
        ];
        for _ in 0..4 {
            let (rect, _) = placed(levels);
            let offset = &mut levels.transitions[0].label_offset;
            offset[0] += mid[0] - (rect.x + rect.width / 2.0);
            offset[1] += mid[1] - (rect.y + rect.height / 2.0);
        }
    };
    // Points along the arrow's centre line: those inside a glyph's ink, and
    // those inside the label's rectangle at least 3 px from every glyph.
    let samples = |rect: renderer::layout::RectF, ink: &[renderer::layout::RectF]| {
        let inside = |r: &renderer::layout::RectF, p: [f32; 2], m: f32| {
            p[0] >= r.x - m
                && p[0] <= r.x + r.width + m
                && p[1] >= r.y - m
                && p[1] <= r.y + r.height + m
        };
        let (mut under, mut clear) = (Vec::new(), Vec::new());
        for k in 0..=400 {
            let t = k as f32 / 400.0;
            let p = [
                arrow.0[0] + (arrow.1[0] - arrow.0[0]) * t,
                arrow.0[1] + (arrow.1[1] - arrow.0[1]) * t,
            ];
            if ink.iter().any(|r| inside(r, p, -0.5)) {
                under.push(p);
            } else if inside(&rect, p, 0.0) && ink.iter().all(|r| !inside(r, p, 3.0)) {
                clear.push(p);
            }
        }
        (under, clear)
    };
    let green_at = |img: &RasterImage, p: [f32; 2], scale: f32| {
        is_green(pixel(img, (p[0] * scale) as u32, (p[1] * scale) as u32))
    };
    let mut knocked = levels.clone();
    knocked.style.transition.label_knockout = true;
    onto_middle(&mut knocked);
    let (on, ink) = placed(&knocked);
    let (under, _) = samples(on, &ink);
    assert!(!under.is_empty(), "the arrow passes under the glyphs");
    // A label with an empty middle: two glyphs far apart.
    let mut spaced = knocked.clone();
    spaced.transitions[0].label = Some(renderer::text::RichText::plain(
        "a                    a",
        MAGENTA,
        14.0,
        "",
    ));
    onto_middle(&mut spaced);
    let (spaced_rect, spaced_ink) = placed(&spaced);
    let (_, clear) = samples(spaced_rect, &spaced_ink);
    assert!(
        !clear.is_empty(),
        "the arrow crosses the label's empty middle"
    );
    let mut unknocked = knocked.clone();
    unknocked.style.transition.label_knockout = false;
    for scale in [1.0f32, 2.0] {
        let plain = export(&mut r, &chart, &[series("he", unknocked.clone())], scale);
        let cut = export(&mut r, &chart, &[series("he", knocked.clone())], scale);
        assert!(
            under.iter().any(|p| green_at(&plain, *p, scale)),
            "{scale}x without the knockout the shaft runs under the glyphs"
        );
        assert!(
            under.iter().all(|p| !green_at(&cut, *p, scale)),
            "{scale}x the shaft is cut under the glyphs"
        );
        assert!(
            ink_in(&cut, on, scale, is_magenta) > 0,
            "{scale}x the label draws"
        );
        let open = export(&mut r, &chart, &[series("he", spaced.clone())], scale);
        assert!(
            clear.iter().all(|p| green_at(&open, *p, scale)),
            "{scale}x the shaft stays whole across the label's empty area"
        );
        // Both sides of the gap still pick the arrow.
        for t in [0.2f32, 0.8] {
            match pick(
                &mut r,
                &chart,
                &[series("he", knocked.clone())],
                scale,
                along(arrow, t, scale),
            ) {
                Some(renderer::PickedData::Point { point_index: 0, .. }) => {}
                other => panic!("{scale}x {t}: {other:?}"),
            }
        }
        // The picked highlight draws the same gap.
        let mut picked = Chart::new(chart.config().clone());
        picked.config_mut().picked_data =
            Some(
                DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
                    source_id: None,
                    series_id: "he".into(),
                    point_index: 0,
                }]),
            );
        let lit = export(&mut r, &picked, &[series("he", knocked.clone())], scale);
        assert!(
            under.iter().all(|p| !green_at(&lit, *p, scale)),
            "{scale}x picked"
        );
        assert!(
            ink_in(
                &lit,
                renderer::layout::RectF {
                    x: on.x - 30.0,
                    width: on.width + 60.0,
                    ..on
                },
                scale,
                is_green
            ) > 0,
            "{scale}x picked arrow drawn"
        );
    }

    // The fields round-trip and are omitted while unset.
    let mut all = knocked.clone();
    all.style.transition.color_by_wavelength =
        Some(spectral.with_unit(renderer::WavelengthUnit::Angstrom));
    all.transitions[0].color = Some(BLUE);
    let json = serde_json::to_string(&all).unwrap();
    assert!(json.contains("label_knockout") && json.contains("color_by_wavelength"));
    let back: EnergyLevelSeries = serde_json::from_str(&json).unwrap();
    assert_eq!(back, all);
    let mut unset = all.clone();
    unset.style.transition.label_knockout = false;
    unset.style.transition.color_by_wavelength = None;
    unset.transitions[0].color = None;
    let json = serde_json::to_string(&unset).unwrap();
    assert!(
        !json.contains("label_knockout") && !json.contains("color_by_wavelength"),
        "{json}"
    );
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(
        value["transitions"][0].get("color").is_none(),
        "no transition colour: {json}"
    );
    // A document written before the fields reads them unset.
    let back: EnergyLevelSeries = serde_json::from_str(&json).unwrap();
    assert_eq!(back, unset);
}

// #258: a picked transition is widened under its formatted label, which
// draws as it does unpicked, and a picked formatted label draws as an
// unpicked one, as a host label does. An inset's view of the series writes
// its components' labels from the source's wavelengths in its own style.
#[test]
fn formatted_labels_follow_the_selection_and_the_inset_view() {
    use renderer::LabelPart;
    let mut r = renderer();
    let mut chart = chart();
    let levels = labelled_records();
    let (_, rect) = transition_label(&chart, &levels).unwrap();
    let list = [series("he", levels.clone())];
    let select = |chart: &mut Chart, reference: Option<PickedDataRef>| {
        chart.config_mut().picked_data =
            reference.map(|reference| DataSelectionsConfig::new().with_refs(vec![reference]));
    };
    for scale in [1.0f32, 2.0] {
        select(&mut chart, None);
        let plain = export(&mut r, &chart, &list, scale);
        select(
            &mut chart,
            Some(PickedDataRef::ValueLabel {
                source_id: None,
                series_id: "he".into(),
                category_index: 0,
                part: Some(LabelPart::Transition),
            }),
        );
        let label_picked = export(&mut r, &chart, &list, scale);
        assert_eq!(
            ink_in(&label_picked, rect, scale, is_magenta),
            ink_in(&plain, rect, scale, is_magenta),
            "{scale}x a picked label draws as an unpicked one"
        );
        select(
            &mut chart,
            Some(PickedDataRef::Point {
                source_id: None,
                series_id: "he".into(),
                point_index: 0,
            }),
        );
        let arrow_picked = export(&mut r, &chart, &list, scale);
        let whole = renderer::layout::RectF {
            x: 0.0,
            y: 0.0,
            width: WIDTH as f32,
            height: HEIGHT as f32,
        };
        assert!(
            ink_in(&arrow_picked, whole, scale, is_green) > ink_in(&plain, whole, scale, is_green),
            "{scale}x the picked arrow is wider"
        );
        assert!(
            ink_in(&arrow_picked, rect, scale, is_magenta) > 0,
            "{scale}x the label stays"
        );
    }
    // The inset draws the components and a line between two of them,
    // labelled from the source's records.
    let chart = chart_with_inset();
    let mut levels = labelled_records();
    levels
        .levels
        .push(level("mid2", "b", 46.0).with_role(LevelRole::Component {
            multiplet: "mid".into(),
        }));
    levels
        .transitions
        .push(transition("fine", "mid1", "mid2").with_wavelength(Some(1083.33)));
    // The view's own style asks for the formatted labels and names their
    // unit; the wavelengths are the source's.
    let mut view = inset_series();
    if let DataRenderType::EnergyLevels(inset) = &mut view.render_type {
        inset.style.wavelength_labels = Some(wavelength_labels());
    }
    let list = [series("he", levels), view];
    let mut inset_labels = Vec::new();
    each_level_panel(
        chart.config(),
        &list,
        |placement, levels, records, measure| {
            if levels.source.is_none() {
                return;
            }
            let layout = placement.layout(records, &levels.style, measure);
            if let Some(text) = placement.label(
                records,
                &levels.style,
                &layout,
                LabelPart::Transition,
                1,
                measure,
            ) && let renderer::sink::TextRef::Rich(rich) = text.text
            {
                let chars: String = rich.segments.iter().map(|s| s.text).collect();
                inset_labels.push((chars, text.rect()));
            }
        },
    );
    // The helper walks every panel; the inset's label starts in its frame.
    let frame = chart.config().subplots[0].config.chart_area.0;
    inset_labels.retain(|(_, r)| r.x >= frame.x as f32 && r.x < (frame.x + frame.width) as f32);
    let [(text, rect)] = &inset_labels[..] else {
        panic!("one inset label in {frame:?}: {inset_labels:?}");
    };
    assert_eq!(text, "1083.3 nm");
    for scale in [1.0f32, 2.0] {
        let img = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        assert!(
            ink_in(&img, *rect, scale, is_magenta) > 0,
            "{scale}x the inset's label"
        );
    }
}

/// `chart` with an orange note `λ / nm` in the plot's lower-right corner:
/// the note's index.
fn add_note(chart: &mut Chart) -> usize {
    chart.config_mut().annotations.add_corner_note(
        renderer::text::RichText::plain("λ / nm", ORANGE, 14.0, ""),
        renderer::NoteAlign::BottomRight,
    )
}

/// The bounds of drawn note `index` of `chart` in the annotation map of a
/// view at 1x, `None` when it is not drawn.
fn note_bounds(r: &Renderer, chart: &Chart, index: usize) -> Option<renderer::layout::RectF> {
    let view = r
        .create_chart_view(
            chart,
            chart.config().chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    let map = view.annotation_map();
    map.find(index).and_then(|id| map.bounds(id))
}

// #258: a corner note is a text item that owns its text: it draws at the
// corner its alignment names, is hit, selected without handles and dragged
// by its anchor through the annotation map with its alignment kept, and
// draws nothing hidden. At 1x and 2x.
#[test]
fn a_corner_note_draws_at_its_corner_and_selects_drags_and_hides() {
    let mut r = renderer();
    let mut chart = chart();
    let index = add_note(&mut chart);
    let list = [series("he", labelled_records())];
    let view = r
        .create_chart_view(
            &chart,
            chart.config().chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    let map = view.annotation_map();
    let id = map.find(index).expect("the note is drawn");
    let bounds = map.bounds(id).unwrap();
    let plot = chart.config().data_area().unwrap().0;
    // In the plot's lower-right corner.
    let (right, bottom) = ((plot.x + plot.width) as f32, (plot.y + plot.height) as f32);
    assert!(
        (bounds.x + bounds.width - right).abs() < 1.5
            && (bounds.y + bounds.height - bottom).abs() < 1.5,
        "{bounds:?} in {plot:?}"
    );
    assert!(bounds.width > 20.0, "the whole text: {bounds:?}");
    // The other corners and edges: the block inside the plot, the named
    // point of it on the plot's.
    for corner in [
        renderer::NoteAlign::TopLeft,
        renderer::NoteAlign::Top,
        renderer::NoteAlign::Left,
        renderer::NoteAlign::Center,
    ] {
        let mut other = Chart::new(chart.config().clone());
        other.config_mut().annotations.items.truncate(index);
        let i = other.config_mut().annotations.add_corner_note(
            renderer::text::RichText::plain("λ / nm", ORANGE, 14.0, ""),
            corner,
        );
        let b = note_bounds(&r, &other, i).expect("drawn");
        let [fx, fy] = corner.fractions();
        let at = (
            plot.x as f32 + fx * plot.width as f32,
            plot.y as f32 + fy * plot.height as f32,
        );
        assert!(
            (b.x + fx * b.width - at.0).abs() < 1.5 && (b.y + fy * b.height - at.1).abs() < 1.5,
            "{corner:?}: {b:?} in {plot:?}"
        );
    }
    // Hit and selected as one box with no handles.
    let centre = [
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    ];
    assert_eq!(map.hit_test(centre), Some(id));
    assert!(map.selection_box(id).unwrap().handles().is_empty());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &list, scale);
        assert!(ink_in(&img, bounds, scale, is_orange) > 0, "{scale}x");
    }
    // Dragged by its anchor: drawn where it now is, still aligned by its
    // lower-right corner.
    let mut layer = chart.config().annotations.clone();
    assert_eq!(
        map.drag_by(&mut layer, id, -120.0, -80.0),
        Some(renderer::layout::NudgeResult::Moved)
    );
    let mut moved = Chart::new(chart.config().clone());
    moved.config_mut().annotations = layer;
    assert!(matches!(
        &moved.config().annotations.items[index].kind,
        renderer::AnnotationKind::Text {
            anchor: renderer::Anchor::Ratio { .. },
            align: renderer::NoteAlign::BottomRight,
            ..
        }
    ));
    let after = note_bounds(&r, &moved, index).unwrap();
    assert!((after.x - (bounds.x - 120.0)).abs() < 1.0, "{after:?}");
    assert!((after.y - (bounds.y - 80.0)).abs() < 1.0, "{after:?}");
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &moved, &list, scale);
        assert!(ink_in(&img, after, scale, is_orange) > 0, "{scale}x moved");
        assert_eq!(ink_in(&img, bounds, scale, is_orange), 0, "{scale}x old");
    }
    // Hidden: not drawn, not hit and not reported as a skipped item.
    let mut hidden = Chart::new(chart.config().clone());
    hidden.config_mut().annotations.items[index].visible = false;
    let view = r
        .create_chart_view(
            &hidden,
            hidden.config().chart_area.0,
            renderer::ViewOptions::new(),
        )
        .unwrap();
    assert_eq!(view.annotation_map().find(index), None);
    assert!(view.render_warnings().is_empty());
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &hidden, &list, scale);
        assert_eq!(ink_in(&img, bounds, scale, is_orange), 0, "{scale}x hidden");
    }
}

// #258: the SVG and PDF exports write the corner note and the formatted
// labels, with or without the labels' unit, as the raster draws them, at
// 1x and 2x.
#[test]
fn svg_and_pdf_exports_write_the_corner_note_and_the_formatted_labels() {
    let mut r = renderer();
    let mut chart = chart();
    add_note(&mut chart);
    let with_unit = |unit: Option<&str>| {
        let mut levels = labelled_records();
        if let Some(labels) = levels.style.wavelength_labels.as_mut() {
            labels.unit = unit.map(Into::into);
        }
        [series("he", levels)]
    };
    // Glyphs drawn in a colour: one `<use>` each.
    let glyphs = |svg: &str, colour: &str| svg.matches(&format!("fill=\"{colour}\"/>")).count();
    let count = |text: &str| text.chars().count();
    for scale in [1.0f32, 2.0] {
        let mut svg = |unit| {
            r.export_svg(
                renderer::ExportSource::chart(&chart, &with_unit(unit)),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap()
        };
        let (nm, air, none) = (svg(Some("nm")), svg(Some("nm (air)")), svg(None));
        // The note writes its own text whatever the labels' unit.
        for written in [&nm, &air, &none] {
            assert_eq!(
                glyphs(written, "#ff8000"),
                count("λ / nm"),
                "{scale}x the note"
            );
        }
        // The label with its unit, and the number alone without one.
        assert_eq!(
            glyphs(&nm, "#ff00ff"),
            count("587.6 nm"),
            "{scale}x the label"
        );
        assert_eq!(
            glyphs(&air, "#ff00ff"),
            count("587.6 nm (air)"),
            "{scale}x the longer unit"
        );
        assert_eq!(
            glyphs(&none, "#ff00ff"),
            count("587.6"),
            "{scale}x the number alone"
        );
        let mut pdf = |unit| {
            r.export_pdf(
                renderer::ExportSource::chart(&chart, &with_unit(unit)),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap()
        };
        let (a, b) = (pdf(Some("nm")), pdf(None));
        assert!(a.starts_with(b"%PDF") && b.starts_with(b"%PDF"));
        assert_ne!(a, b, "{scale}x the PDF writes the unit");
    }
}

// #258: an SSOT edit of the labels' unit or format redraws the labels and
// leaves the annotation layer alone; an edit of the note's text
// re-rasterizes the annotation layer.
#[test]
fn label_and_note_edits_redraw_what_they_own() {
    let mut r = renderer();
    let mut chart = chart();
    let index = add_note(&mut chart);
    let id = r
        .register_chart(
            chart.config().clone(),
            vec![series("he", labelled_records())],
        )
        .unwrap();
    let bounds = note_bounds(&r, &chart, index).unwrap();
    let registered = |r: &mut Renderer, scale: f32| {
        r.export_rgba(
            renderer::ExportSource::Registered(id),
            renderer::ExportOptions::panel(scale),
        )
        .block_on()
        .unwrap()
    };
    let crop = |img: &RasterImage, rect: renderer::layout::RectF, scale: f32| {
        let mut out = Vec::new();
        for y in (rect.y * scale) as u32..((rect.y + rect.height) * scale) as u32 {
            for x in (rect.x * scale) as u32..((rect.x + rect.width) * scale) as u32 {
                out.extend_from_slice(pixel(img, x, y));
            }
        }
        out
    };
    let (_, label) = transition_label(&chart, &labelled_records()).unwrap();
    for scale in [1.0f32, 2.0] {
        let before = registered(&mut r, scale);
        let stamp = r.chart(id).unwrap().render_stamp();
        // The labels' unit: the labels follow, the note does not move.
        let mut angstrom = labelled_records();
        angstrom.style.wavelength_labels.as_mut().unwrap().unit = Some("Å".into());
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("he", angstrom)])
            .unwrap();
        let next = r.chart(id).unwrap().render_stamp();
        assert!(
            !next.needs_annotation_raster_since(Some(&stamp)),
            "{scale}x"
        );
        let after = registered(&mut r, scale);
        assert_ne!(
            crop(&before, label, scale),
            crop(&after, label, scale),
            "{scale}x label"
        );
        assert_eq!(
            crop(&before, bounds, scale),
            crop(&after, bounds, scale),
            "{scale}x note"
        );
        // The format: two decimals redraw the label.
        let mut two = labelled_records();
        two.style
            .wavelength_labels
            .as_mut()
            .unwrap()
            .format
            .decimals = Some(2);
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("he", two)])
            .unwrap();
        let wider = registered(&mut r, scale);
        assert_ne!(
            crop(&before, label, scale),
            crop(&wider, label, scale),
            "{scale}x format"
        );
        r.chart_mut(id)
            .unwrap()
            .set_series(vec![series("he", labelled_records())])
            .unwrap();
        assert_eq!(registered(&mut r, scale).rgba, before.rgba, "{scale}x back");
        // The note's text: the annotation layer is drawn again.
        let stamp = r.chart(id).unwrap().render_stamp();
        let mut config = chart.config().clone();
        if let renderer::AnnotationKind::Text { text, .. } =
            &mut config.annotations.items[index].kind
        {
            *text = renderer::text::RichText::plain("λ / Å", ORANGE, 14.0, "");
        }
        r.chart_mut(id).unwrap().set_config(config).unwrap();
        let edited = r.chart(id).unwrap().render_stamp();
        assert!(
            edited.needs_annotation_raster_since(Some(&stamp)),
            "{scale}x"
        );
        assert_ne!(
            crop(&before, bounds, scale),
            crop(&registered(&mut r, scale), bounds, scale),
            "{scale}x note text"
        );
        r.chart_mut(id)
            .unwrap()
            .set_config(chart.config().clone())
            .unwrap();
        assert_eq!(registered(&mut r, scale).rgba, before.rgba, "{scale}x back");
    }
}

// #258: a document with formatted labels and a corner note round-trips
// and draws the same.
#[test]
fn a_document_with_formatted_labels_and_a_note_round_trips() {
    let mut r = renderer();
    let mut chart = chart();
    add_note(&mut chart);
    let list = vec![series("he", labelled_records())];
    let json = serde_json::to_string(&(chart.config(), &list)).unwrap();
    assert!(
        json.contains("\"align\":\"BottomRight\"")
            && json.contains("\"wavelength_labels\"")
            && json.contains("\"unit\":\"nm\""),
        "{json}"
    );
    let (config, back): (renderer::config::Config, Vec<SeriesConfig>) =
        serde_json::from_str(&json).unwrap();
    assert_eq!(back, list);
    assert_eq!(&config, chart.config());
    assert_eq!(serde_json::to_string(&(&config, &back)).unwrap(), json);
    for scale in [1.0f32, 2.0] {
        let a = export(&mut r, &chart, &list, scale);
        let b = export(&mut r, &Chart::new(config.clone()), &back, scale);
        assert_eq!(a.rgba, b.rgba, "{scale}x");
    }
}

/// The transition labels of `records` in `placement` that leave the plot
/// or the panel, or overlap any other drawn label (level, band, limit or
/// transition), described.
fn transition_label_faults(
    placement: &renderer::energy_levels::LevelPlacement<'_>,
    records: &EnergyLevelSeries,
    style: &renderer::EnergyLevelStyle,
    measure: &renderer::CpuTextMeasure,
) -> Vec<String> {
    use renderer::LabelPart;
    let layout = placement.layout(records, style, measure);
    let plot = placement.space.plot_rect();
    let inside = |r: renderer::layout::RectF| {
        r.x >= plot.x - 0.5
            && r.y >= plot.y - 0.5
            && r.x + r.width <= plot.x + plot.width + 0.5
            && r.y + r.height <= plot.y + plot.height + 0.5
    };
    let mut drawn: Vec<(String, renderer::layout::RectF)> = Vec::new();
    for (part, len) in [
        (LabelPart::Level, records.levels.len()),
        (LabelPart::Band, records.bands.len()),
        (LabelPart::Limit, records.limits.len()),
        (LabelPart::Transition, records.transitions.len()),
    ] {
        for index in 0..len {
            if let Some(text) = placement.label(records, style, &layout, part, index, measure) {
                drawn.push((format!("{part:?} {index}"), text.rect()));
            }
        }
    }
    let mut found = Vec::new();
    for (i, (name, rect)) in drawn.iter().enumerate() {
        if !name.starts_with("Transition") {
            continue;
        }
        let id = &records.transitions[name[11..].parse::<usize>().unwrap()].id;
        if !inside(*rect) {
            found.push(format!(
                "transition {id} clipped: {rect:?} outside {plot:?}"
            ));
        }
        for (j, (other, rect2)) in drawn.iter().enumerate() {
            if i != j && rects_overlap(*rect, *rect2) && (j > i || !other.starts_with("Transition"))
            {
                found.push(format!("transition {id} on {other}"));
            }
        }
    }
    found
}

// #357: in the He, Ar and Cu diagrams, at their own size and at 800 × 600
// in the Gallery theme, at 1x and 2x, no transition (wavelength) label is
// clipped by the plot and no label box overlaps another. The renderer lays
// a 2x drawing out in logical pixels (`logical_space`), as here.
#[test]
fn transition_labels_stay_inside_the_plot_and_off_other_labels() {
    let mut r = renderer();
    let mut all = Vec::new();
    for kind in [
        scenes::SceneKind::EnergyLevels,
        scenes::SceneKind::EnergyLevelsAr,
        scenes::SceneKind::EnergyLevelsCu,
    ] {
        let scene = scenes::build(&mut r, kind, 1_000).expect("scene");
        let mut gallery_series = scene.series.clone();
        let mut gallery = Chart::new(scene.config.clone());
        gallery.set_area(0, 0, 800, 600);
        gallery
            .apply_theme("gallery", &mut gallery_series)
            .expect("the gallery theme");
        gallery.fit_layout();
        for (look, config, series) in [
            ("scene", scene.config.clone(), scene.series.clone()),
            ("gallery 800x600", gallery.config().clone(), gallery_series),
        ] {
            for scale in [1.0f32, 2.0] {
                let scaled = config.scaled(scale);
                let expansion = scaled.expand().expect("the scene expands");
                for panel in &expansion.panels {
                    let panel = &panel.config;
                    let Some(categories) = panel.bottom_x.categories.as_deref() else {
                        continue;
                    };
                    let mut space = renderer::pixel_space_for_config(panel);
                    let logical = |r: renderer::layout::RectF| renderer::layout::RectF {
                        x: r.x / scale,
                        y: r.y / scale,
                        width: r.width / scale,
                        height: r.height / scale,
                    };
                    space.panel = logical(space.panel);
                    space.plot = logical(space.plot);
                    let measure = renderer::CpuTextMeasure::for_style(&panel.draw_style);
                    for cfg in &series {
                        let Some(levels) = cfg.render_type.energy_levels() else {
                            continue;
                        };
                        if levels.source.is_some() {
                            continue;
                        }
                        let placement = renderer::energy_levels::LevelPlacement {
                            space: &space,
                            categories,
                            view: levels.show,
                            colorbar: panel.colorbar.as_ref(),
                            picked: None,
                        };
                        all.extend(
                            transition_label_faults(&placement, levels, &levels.style, &measure)
                                .into_iter()
                                .map(|f| format!("{kind:?} {look} {scale}x: {f}")),
                        );
                    }
                }
            }
        }
    }
    assert!(all.is_empty(), "{all:#?}");
}

// #357: the steep 1s4/1s5 fan of Ar I sets its wavelength labels in one
// aligned column beside it: one x, even spacing, no two meeting, each with
// a leader from its own arrow to its label. A label in the column picks as
// itself, and dragged, it and its leader move together while the rest of
// the column stays.
#[test]
fn a_crowded_fan_sets_its_labels_in_a_column_with_leaders() {
    use renderer::sink::{DrawnPart, Parts};
    use renderer::{LabelPart, energy_levels::LevelHit};
    let mut r = renderer();
    let scene = scenes::build(&mut r, scenes::SceneKind::EnergyLevelsAr, 1_000).expect("scene");
    let mut checked = false;
    each_level_panel(
        &scene.config,
        &scene.series,
        |placement, levels, records, measure| {
            let style = &levels.style;
            let rects = |records: &EnergyLevelSeries| -> Vec<Option<renderer::layout::RectF>> {
                let layout = placement.layout(records, style, measure);
                (0..records.transitions.len())
                    .map(|i| {
                        placement
                            .label(records, style, &layout, LabelPart::Transition, i, measure)
                            .map(|t| t.rect())
                    })
                    .collect()
            };
            let leaders = |records: &EnergyLevelSeries| {
                let mut segments = Vec::new();
                let mut sink = Parts(&mut |part| {
                    if let DrawnPart::Segment { a, b, width } = part
                        && (width - 0.6).abs() < 1e-6
                    {
                        segments.push((a, b));
                    }
                });
                placement.emit(records, style, measure, &mut sink);
                segments
            };
            // A leader ends just off its label's near edge, at its middle.
            let ends_at = |rect: renderer::layout::RectF, p: [f32; 2]| {
                let mid = rect.y + rect.height / 2.0;
                (p[1] - mid).abs() < 0.01
                    && ((p[0] - (rect.x - 1.0)).abs() < 0.01
                        || (p[0] - (rect.x + rect.width + 1.0)).abs() < 0.01)
            };
            let placed = rects(records);
            // The column: the labels that share one left edge.
            let mut by_x: Vec<(i64, usize)> = placed
                .iter()
                .enumerate()
                .filter_map(|(i, r)| r.map(|r| ((r.x * 10.0).round() as i64, i)))
                .collect();
            by_x.sort();
            let Some(column) = by_x
                .chunk_by(|a, b| a.0 == b.0)
                .map(|run| run.iter().map(|(_, i)| *i).collect::<Vec<_>>())
                .max_by_key(Vec::len)
            else {
                return;
            };
            if column.len() < 4 {
                return;
            }
            checked = true;
            let mut tops: Vec<f32> = column.iter().map(|&i| placed[i].unwrap().y).collect();
            tops.sort_by(f32::total_cmp);
            let steps: Vec<f32> = tops.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(
                steps.iter().all(|s| (s - steps[0]).abs() < 1.0 && *s > 0.0),
                "evenly spaced: {steps:?}"
            );
            let segments = leaders(records);
            for &i in &column {
                let rect = placed[i].unwrap();
                assert!(
                    segments.iter().any(|(_, b)| ends_at(rect, *b)),
                    "transition {i} has a leader to its label"
                );
                let centre = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
                let hit = placement.pick(records, style, measure, centre, 4.0);
                assert_eq!(
                    hit.map(|h| h.0),
                    Some(LevelHit::Label(LabelPart::Transition, i))
                );
            }
            // Dragged, one label moves with its leader; the column stays.
            let moved = column[1];
            let mut dragged = records.clone();
            dragged.drag_label(LabelPart::Transition, moved, 6.0, -5.0);
            let after = rects(&dragged);
            let (a, b) = (placed[moved].unwrap(), after[moved].unwrap());
            assert!(
                (b.x - a.x - 6.0).abs() < 0.01 && (b.y - a.y + 5.0).abs() < 0.01,
                "{a:?} {b:?}"
            );
            for &i in column.iter().filter(|&&i| i != moved) {
                assert_eq!(after[i], placed[i], "the rest of the column stays");
            }
            assert!(
                leaders(&dragged).iter().any(|(_, p)| ends_at(b, *p)),
                "the leader follows its label"
            );
        },
    );
    assert!(checked, "the Ar fan sets a column");
}

/// The edges of subplot 0's frame as fractions of the parent's plot:
/// left, top, right, bottom (#392).
fn inset_fractions(config: &renderer::Config) -> [f64; 4] {
    let plot = config.data_area().unwrap().0;
    let frame = config.subplots[0].config.chart_area.0;
    let fx = |v: u32| (f64::from(v) - f64::from(plot.x)) / f64::from(plot.width);
    let fy = |v: u32| (f64::from(v) - f64::from(plot.y)) / f64::from(plot.height);
    [
        fx(frame.x),
        fy(frame.y),
        fx(frame.x + frame.width),
        fy(frame.y + frame.height),
    ]
}

/// Each edge of subplot 0's frame within `px` pixels of where `expected`
/// puts it in the parent's plot.
fn assert_inset_in_place(config: &renderer::Config, expected: [f64; 4], px: f64, context: &str) {
    let plot = config.data_area().unwrap().0;
    let got = inset_fractions(config);
    let span = [plot.width, plot.height, plot.width, plot.height];
    for k in 0..4 {
        let off = (got[k] - expected[k]).abs() * f64::from(span[k]);
        assert!(
            off <= px + 1e-9,
            "{context}: edge {k} {off} px off ({got:?} vs {expected:?})"
        );
    }
    assert_eq!(config.insets().collect::<Vec<_>>(), vec![0], "{context}");
}

// #392: the He I scene's inset keeps its place in the parent's plot through
// a resize sequence (smaller, larger, two other aspects, a layout fit after
// each), stays drawable when the chart is shrunk below what the inset's own
// plot needs, and is back exactly where it was when the chart grows back.
// Every export at 2x is the 1x frame scaled: the inset's plot fill sits at
// its scaled place and the image is twice the size.
#[test]
fn the_he_inset_follows_its_parent_through_a_resize_sequence() {
    let mut r = renderer();
    let scene = scenes::build(&mut r, scenes::SceneKind::EnergyLevels, 1_000).expect("scene");
    let mut chart = Chart::new(scene.config.clone());
    let start = inset_fractions(chart.config());
    let original = chart.config().chart_area.0;
    // The scene's layout fitted at its own size: the frame to come back to.
    chart.fit_layout();
    assert_inset_in_place(chart.config(), start, 0.5, "fitted");
    let frame = chart.config().subplots[0].config.chart_area.0;
    let plot_at_start = chart.config().data_area().unwrap().0;
    let steps = [
        (720, 540, true),
        (1600, 1100, true),
        (1400, 600, true),
        (900, 1000, true),
        // Below what the inset's own plot needs.
        (420, 300, false),
        (original.width, original.height, true),
    ];
    for (step, (w, h, in_place)) in steps.into_iter().enumerate() {
        chart.set_area(0, 0, w, h);
        chart.fit_layout();
        let context = format!("{w}x{h}");
        if in_place {
            // Derived from the remembered placement every time: no drift.
            assert_inset_in_place(chart.config(), start, 0.5, &context);
        }
        let inset = chart.config().subplot_config(0).unwrap();
        let plot = inset.data_area().expect("the inset keeps a plot").0;
        let parent = chart.config().data_area().unwrap().0;
        if plot.width < parent.width && plot.height < parent.height {
            assert!(
                inset.chart_area.0.within(&parent) || !in_place,
                "{context}: inside the parent's plot"
            );
        }
        let images = [1.0f32, 2.0].map(|scale| {
            r.export_rgba(
                renderer::ExportSource::chart(&chart, &scene.series),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap()
        });
        assert_eq!(
            (images[1].width, images[1].height),
            (images[0].width * 2, images[0].height * 2),
            "{context}"
        );
        for (img, scale) in images.iter().zip([1u32, 2]) {
            if let Ok(dir) = std::env::var("FIGGY_INSET_DUMP") {
                std::fs::write(
                    format!("{dir}/he-{step}-{w}x{h}-{scale}x.rgba"),
                    [
                        &img.width.to_le_bytes()[..],
                        &img.height.to_le_bytes()[..],
                        &img.rgba[..],
                    ]
                    .concat(),
                )
                .unwrap();
            }
            // The inset's opaque plot fill, a few pixels inside its corner;
            // a plot kept at its smallest is checked for being drawn.
            let fill = pixel(
                img,
                (plot.x + 3) * scale,
                (plot.y + plot.height - 3) * scale,
            );
            if plot.width >= 12 && plot.height >= 12 {
                assert!(
                    fill[0] >= 245 && fill[1] >= 245 && fill[2] >= 245,
                    "{context} {scale}x inset fill {fill:?}"
                );
            } else {
                assert_eq!(fill[3], 255, "{context} {scale}x inset drawn");
            }
        }
        // The pointer on the inset's plot belongs to the inset.
        let centre = (
            plot.x as f32 + plot.width as f32 / 2.0,
            plot.y as f32 + plot.height as f32 / 2.0,
        );
        assert_eq!(chart.config().subplot_at(centre.0, centre.1), Some(0));
        assert_eq!(
            chart.config().nested_subplot_at(centre.0, centre.1),
            Some(0)
        );
    }
    // Back at the first size the plot is where it was, and so is the
    // inset: exactly the frame it started with.
    assert_eq!(chart.config().data_area().unwrap().0, plot_at_start);
    assert_eq!(chart.config().subplots[0].config.chart_area.0, frame);
}

// #392: an inset follows `set_area` with its picks, its frame selection and
// drag, and the document round trips; an inset the user dragged follows a
// later resize from where it was put.
#[test]
fn a_dragged_inset_follows_later_resizes_and_keeps_its_picks() {
    use renderer::{HitMap, LayerRef};
    let mut r = renderer();
    let mut chart = chart_with_inset();
    chart.config_mut().chart_area.0 = Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 480,
    };
    let list = [series("he", records()), inset_series()];
    // The user drags the inset's frame left and down on the base layer.
    let measure = renderer::CpuTextMeasure::default();
    let frame = chart.config().subplots[0].config.chart_area.0;
    let map = HitMap::for_active_layer(chart.config());
    assert_eq!(chart.config().active_layer(), LayerRef::Base);
    let id = map.find("subplot_0:frame").expect("frame element");
    let element = map.get(id).unwrap();
    let grab = [frame.x as f32 + 4.0, frame.y as f32 + 4.0];
    assert_eq!(
        element
            .as_draggable()
            .unwrap()
            .drag_from(chart.config_mut(), &measure, grab, -90.0, 40.0),
        renderer::layout::NudgeResult::Moved
    );
    let dropped = chart.config().subplots[0].config.chart_area.0;
    assert_eq!((dropped.x, dropped.y), (frame.x - 90, frame.y + 40));
    let placed = inset_fractions(chart.config());
    for (w, h) in [(560, 420), (960, 720), (900, 560)] {
        chart.set_area(0, 0, w, h);
        let context = format!("{w}x{h}");
        assert_inset_in_place(chart.config(), placed, 1.5, &context);
        // The inset's component at 45 still picks as the inset's row.
        let inset = chart.config().subplots[0].config.clone();
        let space = renderer::pixel_space_for_config(&inset);
        use renderer::AnnotationSpace as _;
        let px = space
            .value_to_px(renderer::AnnotationAxis::X, -0.25)
            .unwrap();
        let py = space
            .value_to_px(renderer::AnnotationAxis::Y, 45.0)
            .unwrap();
        let panel = chart.config().chart_area.0;
        for scale in [1.0f32, 2.0] {
            let id = r
                .register_chart(chart.config().clone(), list.to_vec())
                .unwrap();
            r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
                .unwrap();
            let request = renderer::GpuPickRequest::new(
                [px * scale, py * scale],
                Rect {
                    x: 0,
                    y: 0,
                    width: (panel.width as f32 * scale) as u32,
                    height: (panel.height as f32 * scale) as u32,
                },
                scale,
                4.0 * scale,
            );
            let hit = test_gpu::block_on(
                r.chart_mut(id)
                    .unwrap()
                    .pick_data(request)
                    .unwrap()
                    .resolve(),
            )
            .unwrap();
            r.chart_mut(id).unwrap().remove().unwrap();
            match hit {
                Some(renderer::PickedData::HistogramBin {
                    series_id,
                    bin_index,
                    ..
                }) => assert_eq!((series_id.as_str(), bin_index), ("inset", 2), "{context}"),
                other => panic!("{context} {scale}x inset pick: {other:?}"),
            }
        }
        // The frame is still the element under the pointer and selects.
        let map = HitMap::for_active_layer(chart.config());
        let plot = inset.data_area().unwrap().0;
        let at = (
            plot.x as f32 + plot.width as f32 / 2.0,
            plot.y as f32 + plot.height as f32 / 2.0,
        );
        let hit = map.hit_test(chart.config(), &measure, at.0, at.1).unwrap();
        assert_eq!(
            map.get(hit).unwrap().element_id(),
            "subplot_0:frame",
            "{context}"
        );
    }
    // The document round trips and draws the same.
    let json = serde_json::to_string(chart.config()).unwrap();
    // The dragged placement is stored as the inset's anchor.
    assert!(chart.config().subplots[0].anchor.is_some());
    assert!(json.contains("\"anchor\""), "anchor serialized");
    let back: renderer::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, chart.config());
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
    let reloaded = Chart::new(back);
    for scale in [1.0f32, 2.0] {
        let a = export(&mut r, &chart, &list, scale);
        let b = export(&mut r, &reloaded, &list, scale);
        assert_eq!(a.rgba, b.rgba, "{scale}x");
    }
}

// #500: every candidate fit, the layer fit and the whole-chart auto-fit
// cover the levels an energy-level series draws, read from its SSOT (its
// X and Y column ids stay empty), with the requested padding,
// and keep the configured break. The fitted chart exports at 1x and 2x
// with its lowest and highest level inside the plot.
#[test]
fn every_fit_covers_the_drawn_levels_and_keeps_the_break() {
    let mut r = renderer();
    let scene = scenes::build(&mut r, scenes::SceneKind::EnergyLevels, 1_000).expect("scene");
    let series = scene.series.clone();
    let levels = series[0]
        .render_type
        .energy_levels()
        .expect("energy levels");
    assert!(series[0].x_column.is_empty() && series[0].y_column.is_empty());
    let categories = scene.config.bottom_x.categories.as_deref().unwrap();
    let drawn: Vec<f64> = levels
        .levels
        .iter()
        .filter(|l| l.role.drawn_in(levels.show) && categories.iter().any(|c| c.id == l.column))
        .map(|l| l.energy)
        .collect();
    let lowest = drawn.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = drawn.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let breaks = scene.config.left_y.breaks.clone();
    assert!(breaks.is_some(), "the scene has a break");
    let mut wide = scene.config.clone();
    wide.left_y.min = -100.0;
    wide.left_y.max = 100.0;
    let padding = 0.05;
    let check = |name: &str, config: &renderer::Config| {
        let (min, max) = (config.left_y.min, config.left_y.max);
        assert!((min, max) != (-100.0, 100.0), "{name}: the range moved");
        assert!(min <= lowest && max >= highest, "{name}: {min}..{max}");
        let pad = padding * (highest - lowest);
        assert!(
            min >= lowest - 2.0 * pad && max <= highest + 2.0 * pad,
            "{name}: {min}..{max}"
        );
        assert_eq!(config.left_y.breaks, breaks, "{name}: the break is kept");
        assert_eq!(
            config.bottom_x.categories, wide.bottom_x.categories,
            "{name}"
        );
    };

    check(
        "fit_config",
        &r.fit_config(&wide, &series, padding).unwrap(),
    );
    check(
        "fit_y_axes_config",
        &r.fit_y_axes_config(&wide, &series, padding).unwrap(),
    );
    let mut chart = Chart::as_given(wide.clone());
    chart
        .auto_fit_layer_union(&r, renderer::LayerRef::Base, &series, padding)
        .unwrap();
    check("auto_fit_layer_union", chart.config());

    // `fit_ranges`, the registration fit, keeps the range the host chose
    // (and derived its break from), so its level-slot fit is kept on a
    // second fit.
    let mut held = Chart::as_given(wide.clone());
    r.fit_ranges(&mut held, &mut series.clone()).unwrap();
    let kept = &held.config().left_y;
    assert_eq!((kept.min, kept.max), (-100.0, 100.0), "fit_ranges");

    r.ensure_errorbar_extent_engine_blocking().unwrap();
    let id = r
        .register_chart_as_given(wide.clone(), series.clone())
        .unwrap();
    let resolved = r
        .chart(id)
        .unwrap()
        .begin_auto_fit_all(padding)
        .unwrap()
        .resolve_blocking()
        .unwrap();
    r.commit_auto_fit_all(resolved).unwrap();
    let fitted = r.chart(id).unwrap().config().clone();
    check("auto_fit_all", &fitted);

    // The fitted chart draws: its lowest and highest levels lie inside the
    // plot at 1x and 2x.
    use renderer::AnnotationSpace as _;
    for scale in [1.0f32, 2.0] {
        let options = renderer::ExportOptions::panel(scale).with_clear(Color::WHITE);
        let img = r
            .export_rgba_blocking(renderer::ExportSource::Registered(id), options)
            .unwrap();
        assert_eq!(img.width, (fitted.chart_area.0.width as f32 * scale) as u32);
        let space = renderer::pixel_space_for_config(&fitted.scaled(scale));
        let plot = fitted.scaled(scale).data_area().unwrap().0;
        for energy in [lowest, highest] {
            let y = space
                .value_to_px(renderer::AnnotationAxis::Y, energy)
                .unwrap();
            assert!(
                y >= plot.y as f32 && y <= (plot.y + plot.height) as f32,
                "{scale}x: {energy} at {y}"
            );
        }
    }
    r.chart_mut(id).unwrap().remove().unwrap();
}

// #500: an inset subplot over a category window in the components view
// fits the components it draws, read from its source, not the source's
// other levels; the parent fits its own main view.
#[test]
fn an_inset_fit_covers_only_its_window() {
    let r = renderer();
    let mut parent = records();
    parent
        .levels
        .push(level("mid2", "b", 47.0).with_role(LevelRole::Component {
            multiplet: "mid".into(),
        }));
    let list = vec![series("he", parent), inset_series()];
    let mut config = chart_with_inset().config().clone();
    config.left_y.min = -100.0;
    config.left_y.max = 100.0;
    config.subplots[0].config.left_y.min = -100.0;
    config.subplots[0].config.left_y.max = 100.0;
    let fitted = r.fit_config(&config, &list, 0.0).unwrap();
    // The parent's main view: 20 (a), the centroid 40 (b) and 60 (c). The
    // tick plan may round outward.
    let (min, max) = (fitted.left_y.min, fitted.left_y.max);
    assert!(
        min <= 20.0 && max >= 60.0 && min > 0.0 && max < 80.0,
        "{min}..{max}"
    );
    // The inset: b's components at 45 and 47; b's centroid is not drawn in
    // the components view and a and c are off its window.
    let inset = &fitted.subplots[0].config.left_y;
    let (min, max) = (inset.min, inset.max);
    assert!(
        min <= 45.0 && max >= 47.0 && min > 40.0 && max < 60.0,
        "{min}..{max}"
    );
}

/// #518: four vertical transitions on a series with a 1 px shaft, the
/// ones in columns b and c (rows 1 and 2) widened to 2.5 px by their own
/// `width_px`; rows 0 and 3 share column a. No labels, no limit.
fn widths_records(overridden: bool) -> EnergyLevelSeries {
    let mut levels = EnergyLevelSeries::new()
        .with_levels(vec![
            level("a0", "a", 5.0),
            level("a1", "a", 25.0),
            level("a2", "a", 55.0),
            level("a3", "a", 85.0),
            level("b0", "b", 20.0),
            level("b1", "b", 60.0),
            level("c0", "c", 30.0),
            level("c1", "c", 70.0),
        ])
        .with_transitions(vec![
            transition("t0", "a0", "a1"),
            transition("t1", "b0", "b1"),
            transition("t2", "c0", "c1"),
            transition("t3", "a2", "a3"),
        ]);
    levels.style.level.color = RED;
    levels.style.transition.color = GREEN;
    levels.style.transition.width = 1.0;
    if overridden {
        for row in [1, 2] {
            levels.transitions[row].width_px = Some(2.5);
        }
    }
    levels
}

/// Transition `index`'s arrow, tail to tip, logical pixels.
fn arrow_of(chart: &Chart, levels: &EnergyLevelSeries, index: usize) -> ([f32; 2], [f32; 2]) {
    use renderer::energy_levels::LevelPlacement;
    let (space, measure) = layout_of(chart, levels);
    let placement = LevelPlacement {
        space: &space,
        categories: chart.config().bottom_x.categories.as_deref().unwrap_or(&[]),
        view: LevelView::Main,
        colorbar: chart.config().colorbar.as_ref(),
        picked: None,
    };
    let layout = placement.layout(levels, &levels.style, &measure);
    placement
        .transition_arrow(&layout, index)
        .expect("the arrow is drawn")
}

/// The ink coverage across a vertical shaft at its middle, export pixels:
/// the summed alpha of the row through `arrow`'s midpoint within 8 logical
/// pixels of it, which is the drawn width for a vertical stroke.
fn shaft_coverage(img: &RasterImage, arrow: ([f32; 2], [f32; 2]), scale: f32) -> f32 {
    let (x, y) = along(arrow, 0.5, scale);
    let reach = (8.0 * scale) as u32;
    (x - reach..=x + reach)
        .map(|px| f32::from(pixel(img, px, y)[3]) / 255.0)
        .sum()
}

// #518: a transition's `width_px` widens its own shaft and no other: on a
// 1 px series two transitions at 2.5 px draw 2.5 px wide, the other two
// keep 1 px and every pixel away from the two widened shafts is the
// unwidened series', at 1x and 2x. The picked highlight widens the
// override, and the SVG strokes carry each effective width.
#[test]
fn a_transition_width_override_widens_only_its_shaft() {
    let mut r = renderer();
    let chart = chart();
    let plain = widths_records(false);
    let wide = widths_records(true);
    let arrows: Vec<_> = (0..4).map(|i| arrow_of(&chart, &wide, i)).collect();
    // The override moves no end.
    for (index, arrow) in arrows.iter().enumerate() {
        assert_eq!(*arrow, arrow_of(&chart, &plain, index), "arrow {index}");
        assert!((arrow.0[0] - arrow.1[0]).abs() < 1e-3, "vertical {arrow:?}");
    }
    for scale in [1.0f32, 2.0] {
        let before = export(&mut r, &chart, &[series("he", plain.clone())], scale);
        let after = export(&mut r, &chart, &[series("he", wide.clone())], scale);
        for (index, arrow) in arrows.iter().enumerate() {
            let want = if matches!(index, 1 | 2) { 2.5 } else { 1.0 };
            let got = shaft_coverage(&after, *arrow, scale);
            assert!(
                (got - want * scale).abs() < 0.5 * scale,
                "{scale}x arrow {index}: {got} px across, want {want}"
            );
            let unwidened = shaft_coverage(&before, *arrow, scale);
            assert!(
                (unwidened - scale).abs() < 0.5 * scale,
                "{scale}x plain arrow {index}: {unwidened}"
            );
        }
        // Away from the two widened shafts, nothing moves.
        let far = |x: u32| {
            [1, 2]
                .iter()
                .all(|&i| (x as f32 / scale - arrows[i].0[0]).abs() > 8.0)
        };
        for y in 0..after.height {
            for x in (0..after.width).filter(|&x| far(x)) {
                assert_eq!(
                    pixel(&after, x, y),
                    pixel(&before, x, y),
                    "{scale}x ({x}, {y})"
                );
            }
        }
        // SVG and PDF draw each shaft at its effective width.
        let list = [series("he", wide.clone())];
        let svg = r
            .export_svg(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        let stroke = |w: f32| format!("stroke=\"#00c800\" stroke-width=\"{}\"", w * scale);
        assert!(svg.contains(&stroke(2.5)), "{scale}x: {svg}");
        assert!(svg.contains(&stroke(1.0)), "{scale}x: {svg}");
        let pdf = r
            .export_pdf(
                renderer::ExportSource::chart(&chart, &list),
                renderer::ExportOptions::document(scale),
            )
            .block_on()
            .unwrap();
        assert!(pdf.starts_with(b"%PDF"), "{scale}x pdf");
    }
    // The picked highlight widens the effective width.
    let mut picked = crate::chart();
    picked.config_mut().picked_data =
        Some(
            DataSelectionsConfig::new().with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "he".into(),
                point_index: 1,
            }]),
        );
    let scale_by = wide.style.picked_width_scale;
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &picked, &[series("he", wide.clone())], scale);
        let got = shaft_coverage(&img, arrows[1], scale);
        let want = 2.5 * scale_by * scale;
        assert!(
            (got - want).abs() < 0.6 * scale,
            "{scale}x picked: {got} vs {want}"
        );
        let other = shaft_coverage(&img, arrows[2], scale);
        assert!(
            (other - 2.5 * scale).abs() < 0.5 * scale,
            "{scale}x: {other}"
        );
    }
}

// #518: the stroke pick follows the effective width: a cursor 7 px beside
// a 1 px shaft with a 2 px head is past the 4 px pick distance, and beside
// the same shaft widened to 10 px it is on its ink. At 1x and 2x.
#[test]
fn a_transition_pick_follows_its_effective_width() {
    let mut r = renderer();
    let chart = chart();
    let mut thin = widths_records(false);
    thin.style.transition.head_width = 2.0;
    let mut thick = thin.clone();
    thick.transitions[1].width_px = Some(10.0);
    let arrow = arrow_of(&chart, &thin, 1);
    for scale in [1.0f32, 2.0] {
        let (x, y) = along(arrow, 0.5, scale);
        let beside = (x + (7.0 * scale) as u32, y);
        assert_eq!(
            pick(&mut r, &chart, &[series("he", thin.clone())], scale, beside),
            None,
            "{scale}x thin"
        );
        match pick(
            &mut r,
            &chart,
            &[series("he", thick.clone())],
            scale,
            beside,
        ) {
            Some(renderer::PickedData::Point { point_index, .. }) => {
                assert_eq!(point_index, 1, "{scale}x")
            }
            other => panic!("{scale}x the widened arrow: {other:?}"),
        }
    }
}

// #518: a document with a width override round-trips and draws the same,
// and one without the key reads as no override.
#[test]
fn a_document_with_a_transition_width_round_trips_and_draws_the_same() {
    let mut r = renderer();
    let chart = chart();
    let list = [series("he", widths_records(true))];
    let json = serde_json::to_string(&list[0]).unwrap();
    assert!(json.contains("\"width_px\":2.5"), "{json}");
    let back: SeriesConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(back, list[0]);
    for scale in [1.0f32, 2.0] {
        assert_eq!(
            export(&mut r, &chart, &list, scale).rgba,
            export(&mut r, &chart, std::slice::from_ref(&back), scale).rgba,
            "{scale}x"
        );
    }
    let plain = serde_json::to_string(&series("he", widths_records(false))).unwrap();
    assert!(!plain.contains("width_px"), "{plain}");
}

// #518: a width override set on a registered chart's series redraws the
// shaft, and clearing it restores the series' width (the raster cache is
// keyed by the series' SSOT). At 1x and 2x.
#[test]
fn a_transition_width_edit_redraws_a_registered_chart() {
    let mut r = renderer();
    let chart = chart();
    let plain = widths_records(false);
    let arrow = arrow_of(&chart, &plain, 1);
    let id = r
        .register_chart(chart.config().clone(), vec![series("he", plain.clone())])
        .unwrap();
    let mut wide = plain.clone();
    wide.transitions[1].width_px = Some(4.0);
    for scale in [1.0f32, 2.0] {
        let drawn = |r: &mut Renderer| {
            let img = r
                .export_rgba(
                    renderer::ExportSource::Registered(id),
                    renderer::ExportOptions::panel(scale),
                )
                .block_on()
                .unwrap();
            shaft_coverage(&img, arrow, scale)
        };
        for (levels, want) in [(&wide, 4.0), (&plain, 1.0)] {
            r.chart_mut(id)
                .unwrap()
                .set_series(vec![series("he", levels.clone())])
                .unwrap();
            let got = drawn(&mut r);
            assert!(
                (got - want * scale).abs() < 0.5 * scale,
                "{scale}x: {got} vs {want}"
            );
        }
    }
}

// #549: a formatted wavelength label of an arrow coloured by its value
// through the colour bar takes that mapped colour, as the arrow does, and
// follows a palette change; an arrow in the style's colour keeps the
// labels' own ink, and a host label keeps its own style.
#[test]
fn formatted_labels_take_their_arrows_mapped_colour() {
    use renderer::{LabelPart, colormap::ColorMap};
    let chart = chart();
    let mut levels = labelled_records();
    levels.transitions = vec![
        transition("t", "low", "high"),
        transition("u", "low", "mid"),
    ];
    levels.transitions[0].wavelength = Some(587.56);
    levels.transitions[1].wavelength = Some(656.28);
    let labels_of = |levels: &EnergyLevelSeries, colorbar: &renderer::config::ColorBarOptions| {
        let (space, measure) = layout_of(&chart, levels);
        let placement = renderer::energy_levels::LevelPlacement {
            space: &space,
            categories: chart.config().bottom_x.categories.as_deref().unwrap_or(&[]),
            view: LevelView::Main,
            colorbar: Some(colorbar),
            picked: None,
        };
        let layout = placement.layout(levels, &levels.style, &measure);
        (0..levels.transitions.len())
            .map(|index| {
                let text = placement
                    .label(
                        levels,
                        &levels.style,
                        &layout,
                        LabelPart::Transition,
                        index,
                        &measure,
                    )
                    .expect("the label");
                let renderer::sink::TextRef::Rich(rich) = text.text else {
                    panic!("a rich label");
                };
                rich.color
            })
            .collect::<Vec<_>>()
    };
    let mut colorbar = renderer::config::ColorBarOptions::default();
    levels.transitions[0].value = Some(colorbar.axis.min);
    levels.transitions[1].value = Some(colorbar.axis.max);
    let mapped = |bar: &renderer::config::ColorBarOptions, value: f64| {
        bar.colormap.sample(bar.normalized_z(value).unwrap())
    };
    // The style's colour: the labels keep their own ink.
    let ink = wavelength_labels().text.color;
    assert_eq!(labels_of(&levels, &colorbar), [ink, ink]);
    // Mapped by value: each label takes its arrow's colour.
    levels.style.transition.color_by_value = true;
    for map in [ColorMap::Viridis, ColorMap::Magma] {
        colorbar.colormap = map.clone();
        let want = [
            mapped(&colorbar, colorbar.axis.min),
            mapped(&colorbar, colorbar.axis.max),
        ];
        assert_ne!(want[0], want[1]);
        assert_eq!(labels_of(&levels, &colorbar), want, "{map:?}");
    }
    // A host label keeps its own colour.
    levels.transitions[0].label = Some(renderer::text::RichText::plain("x", BLUE, 14.0, ""));
    assert_eq!(labels_of(&levels, &colorbar)[0], BLUE);
}

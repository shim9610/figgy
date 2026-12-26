//! Swimmer and spider plots (#675, #683) through the public renderer API:
//! one horizontal range bar per patient coloured by response class through
//! a state column, event markers on the patients' rows, and the spider
//! plot's per-patient lines in one series per class, broken by NaN between
//! patients, over threshold reference lines. Nothing here is new renderer
//! code: the tests pin that the existing parts compose into the charts, at
//! 1x and 2x.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, RED, data_to_px, export, is_blue, is_green, is_magenta, is_red, pick_at,
    pixel_at, renderer_bgra as renderer, save,
};

use renderer::config::{DataSelectionsConfig, PickedDataRef, TickVisibility};
use renderer::data_config::{
    BarGroups, CategoryBarDirection, DataLineStyleConfig, DataRenderType, DataScatterStyleConfig,
    RangeBarSeries, RangeColor, RangeStateStyle, ScatterShape, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    Annotation, AnnotationAxis, Category, Chart, Color, Config, Renderer, SeriesConfig,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

/// A panel with no grid, legend, axes or labels.
fn panel(x: (f64, f64), y: (f64, f64)) -> Config {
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
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.label_style.visible = false;
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
        axis.title_option.visible = false;
    }
    (config.bottom_x.min, config.bottom_x.max) = x;
    (config.left_y.min, config.left_y.max) = y;
    config
}

/// What a click at `at` picks: a range bar answers its row as a bin
/// (#381's typed hit for a body series), a marker its point.
fn hit_at(
    r: &mut Renderer,
    config: &Config,
    series: &[SeriesConfig],
    at: (f32, f32),
    scale: f32,
) -> Option<(String, usize)> {
    let id = r.register_chart(config.clone(), series.to_vec()).unwrap();
    let request = renderer::GpuPickRequest::new(
        [at.0, at.1],
        Rect {
            x: 0,
            y: 0,
            width: (WIDTH as f32 * scale) as u32,
            height: (HEIGHT as f32 * scale) as u32,
        },
        scale,
        6.0 * scale,
    );
    harness::show_for_pick(r, id, &request);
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
        }) => Some((series_id, bin_index)),
        Some(renderer::PickedData::Point {
            series_id,
            point_index,
            ..
        }) => Some((series_id, point_index)),
        None => None,
        Some(other) => panic!("picked {other:?}"),
    }
}

// ── Swimmer ────────────────────────────────────────────────────────────

/// (months on treatment, response class) of each patient, bottom row first.
const PATIENTS: [(f64, f64); 4] = [(4.0, 2.0), (9.0, 1.0), (14.0, 0.0), (18.0, 1.0)];
/// The class colours: complete, partial, progressive.
const CLASS_COLORS: [Color; 3] = [GREEN, BLUE, RED];
/// The progression markers: (month, row).
const PROGRESSION: [(f64, f64); 2] = [(4.0, 0.0), (9.0, 1.0)];

fn swimmer_config(rows: usize, months: f64) -> Config {
    let mut config = panel((0.0, months), (-0.5, rows as f64 - 0.5));
    config.left_y.categories = Some(
        (0..rows)
            .map(|k| Category::new(format!("p{k}"), format!("P{k}")))
            .collect(),
    );
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_direction(CategoryBarDirection::Horizontal)
            .with_group_width(0.6)
            .with_bar_gap(0.0),
    ));
    config
}

fn upload_swimmer(r: &mut Renderer, patients: &[(f64, f64)], events: &[(f64, f64)]) {
    let columns: [(&str, Vec<f64>); 6] = [
        ("bar.row", (0..patients.len()).map(|k| k as f64).collect()),
        ("bar.start", vec![0.0; patients.len()]),
        ("bar.end", patients.iter().map(|p| p.0).collect()),
        ("bar.class", patients.iter().map(|p| p.1).collect()),
        ("event.x", events.iter().map(|e| e.0).collect()),
        ("event.y", events.iter().map(|e| e.1).collect()),
    ];
    for (id, column) in columns {
        r.remove_column(id).unwrap();
        r.add_column(id, &column).unwrap();
    }
}

fn swimmer_series() -> Vec<SeriesConfig> {
    let mut bars = RangeBarSeries::new(Color::BLACK, "bar.start");
    bars.color_by = RangeColor::State {
        column: "bar.class".into(),
        styles: CLASS_COLORS
            .iter()
            .map(|&c| RangeStateStyle::new(c))
            .collect(),
    };
    vec![
        SeriesConfig::new(
            "bars",
            "bar.row",
            "bar.end",
            DataRenderType::RangeBars(bars),
        ),
        SeriesConfig::new(
            "progression",
            "event.x",
            "event.y",
            DataRenderType::Xy(XySeries::scatter(
                DataScatterStyleConfig::new()
                    .with_point_color(MAGENTA)
                    .with_point_shape(ScatterShape::DiamondFilled)
                    .with_point_size(12.0),
            )),
        ),
    ]
}

fn class_painted(class: f64, p: &[u8]) -> bool {
    match class as usize {
        0 => is_green(p),
        1 => is_blue(p),
        _ => is_red(p),
    }
}

/// Each patient's bar runs from 0 to its months on its row in its class's
/// colour, and each progression marker sits on its patient's row at its
/// month, at 1x and 2x.
#[test]
fn bars_and_events_sit_on_the_patients_rows() {
    let mut r = renderer();
    upload_swimmer(&mut r, &PATIENTS, &PROGRESSION);
    let chart = Chart::new(swimmer_config(PATIENTS.len(), 20.0));
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &swimmer_series(), scale);
        save(&format!("swimmer-{scale}x"), &img);
        for (row, &(months, class)) in PATIENTS.iter().enumerate() {
            let y = row as f64;
            // Inside the bar, away from the marker at its end.
            let inside = pixel_at(&img, data_to_px(&chart, months * 0.5, y, s));
            assert!(
                class_painted(class, &inside),
                "row {row} bar ({scale}x): {inside:?}"
            );
            // Past its end, nothing of the bar.
            let past = pixel_at(&img, data_to_px(&chart, months + 1.2, y, s));
            assert!(
                !class_painted(class, &past),
                "row {row} past its end ({scale}x)"
            );
        }
        for &(month, row) in &PROGRESSION {
            let at = pixel_at(&img, data_to_px(&chart, month, row, s));
            assert!(
                is_magenta(&at),
                "progression on row {row} ({scale}x): {at:?}"
            );
        }
    }
}

/// A click on a bar picks its patient's row and a click on a marker picks
/// the event's row, at 1x and 2x; a picked bar is outlined and the
/// selection steps through the patients.
#[test]
fn bars_and_events_pick_ring_and_step() {
    let mut r = renderer();
    upload_swimmer(&mut r, &PATIENTS, &PROGRESSION);
    let config = swimmer_config(PATIENTS.len(), 20.0);
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        for (row, &(months, _)) in PATIENTS.iter().enumerate() {
            let (x, y) = data_to_px(&chart, months * 0.5, row as f64, s);
            assert_eq!(
                hit_at(
                    &mut r,
                    &config,
                    &swimmer_series(),
                    (x as f32, y as f32),
                    scale
                ),
                Some(("bars".into(), row)),
                "bar row {row} ({scale}x)"
            );
        }
        for (k, &(month, row)) in PROGRESSION.iter().enumerate() {
            let (x, y) = data_to_px(&chart, month, row, s);
            assert_eq!(
                hit_at(
                    &mut r,
                    &config,
                    &swimmer_series(),
                    (x as f32, y as f32),
                    scale
                ),
                Some(("progression".into(), k)),
                "event {k} ({scale}x)"
            );
        }
    }
    let mut picked = config.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "bars".into(),
                bin_index: 2,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0),
    );
    let ringed = Chart::new(picked.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &ringed, &swimmer_series()[..1], scale);
        save(&format!("swimmer-ring-{scale}x"), &img);
        let (_, row_y) = data_to_px(&ringed, 0.0, 2.0, s);
        let (mut near, mut far) = (0, 0);
        for (i, px) in img.rgba.chunks_exact(4).enumerate() {
            if is_magenta(px) {
                let y = (i as u32 / img.width) as f64 + 0.5;
                if (y - row_y).abs() < 30.0 * s {
                    near += 1;
                } else {
                    far += 1;
                }
            }
        }
        assert!(near > 40, "{scale}x: {near} outline pixels");
        assert_eq!(far, 0, "{scale}x: outline pixels away from the bar");
    }
    // Horizontal bars run their rows along y: `dy` steps to the next patient.
    let len = |id: &str| id.starts_with("bar.").then_some(PATIENTS.len());
    assert_eq!(
        picked.step_selection(&swimmer_series(), 0, 1, len),
        Ok(true)
    );
    assert!(matches!(
        &picked.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::HistogramBin { series_id, bin_index: 3, .. } if series_id == "bars"
    ));
}

// ── Spider ─────────────────────────────────────────────────────────────

/// Two responders' scans then a NaN break, and one progressor's.
const RESPONDERS: [(f64, f64); 7] = [
    (0.0, 0.0),
    (6.0, -40.0),
    (12.0, -60.0),
    (f64::NAN, f64::NAN),
    (0.0, 0.0),
    (6.0, -20.0),
    (12.0, -45.0),
];
const PROGRESSORS: [(f64, f64); 3] = [(0.0, 0.0), (6.0, 30.0), (12.0, 70.0)];

fn upload_spider(r: &mut Renderer, responders: &[(f64, f64)], progressors: &[(f64, f64)]) {
    for (k, scans) in [responders, progressors].into_iter().enumerate() {
        let week: Vec<f64> = scans.iter().map(|s| s.0).collect();
        let change: Vec<f64> = scans.iter().map(|s| s.1).collect();
        for (id, column) in [(format!("week.{k}"), week), (format!("change.{k}"), change)] {
            r.remove_column(&id).unwrap();
            r.add_column(id, &column).unwrap();
        }
    }
}

fn spider_series() -> Vec<SeriesConfig> {
    [BLUE, RED]
        .into_iter()
        .enumerate()
        .map(|(k, color)| {
            SeriesConfig::new(
                format!("spider.{k}"),
                format!("week.{k}"),
                format!("change.{k}"),
                DataRenderType::Xy(XySeries::new(
                    Some(
                        DataScatterStyleConfig::new()
                            .with_point_color(color)
                            .with_point_shape(ScatterShape::SquareFilled)
                            .with_point_size(8.0),
                    ),
                    Some(
                        DataLineStyleConfig::new()
                            .with_line_color(color)
                            .with_line_width(3.0),
                    ),
                )),
            )
        })
        .collect()
}

fn spider_config() -> Config {
    let mut config = panel((-1.0, 14.0), (-100.0, 100.0));
    config.annotations.items = vec![
        Annotation::reference_line(AnnotationAxis::Y, 20.0, GREEN, 2.0),
        Annotation::reference_line(AnnotationAxis::Y, -30.0, GREEN, 2.0),
    ];
    config
}

/// Each patient's line runs through its scans in its class's colour, the
/// NaN break leaves no line between two patients, and the thresholds run
/// across the plot, at 1x and 2x.
#[test]
fn spider_lines_follow_each_patient() {
    let mut r = renderer();
    upload_spider(&mut r, &RESPONDERS, &PROGRESSORS);
    let chart = Chart::new(spider_config());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &spider_series(), scale);
        save(&format!("spider-{scale}x"), &img);
        // Midway along each patient's first segment.
        for (x, y, painted) in [
            (3.0, -20.0, is_blue as fn(&[u8]) -> bool),
            (3.0, -10.0, is_blue),
            (9.0, 50.0, is_red),
        ] {
            let at = pixel_at(&img, data_to_px(&chart, x, y, s));
            assert!(painted(&at), "line at ({x}, {y}) ({scale}x): {at:?}");
        }
        // No line from the first responder's last scan back to the second's
        // first: (12, −60) to (0, 0) would cross (6, −30).
        let gap = pixel_at(&img, data_to_px(&chart, 6.0, -30.0, s));
        assert!(!is_blue(&gap), "joined across the NaN break ({scale}x)");
        for x in [-0.5, 13.5] {
            for y in [20.0, -30.0] {
                let at = pixel_at(&img, data_to_px(&chart, x, y, s));
                assert!(is_green(&at), "threshold {y} at {x} ({scale}x)");
            }
        }
    }
}

/// A click on a scan picks its row, the NaN break counted, at 1x and 2x;
/// the selection steps along the series.
#[test]
fn spider_scans_pick_and_step() {
    let mut r = renderer();
    upload_spider(&mut r, &RESPONDERS, &PROGRESSORS);
    let config = spider_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        for (row, &(week, change)) in RESPONDERS.iter().enumerate() {
            if week.is_nan() || week == 0.0 {
                // The break, and the shared baseline scans at (0, 0).
                continue;
            }
            let (x, y) = data_to_px(&chart, week, change, s);
            assert_eq!(
                pick_at(
                    &mut r,
                    &config,
                    &spider_series(),
                    (x as f32, y as f32),
                    scale
                ),
                Some(("spider.0".into(), row)),
                "responder scan {row} ({scale}x)"
            );
        }
    }
    let mut picked = config.clone();
    picked.picked_data = Some(
        DataSelectionsConfig::new()
            .with_refs(vec![PickedDataRef::Point {
                source_id: None,
                series_id: "spider.1".into(),
                point_index: 1,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(3.0),
    );
    let ringed = Chart::new(picked.clone());
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &ringed, &spider_series(), scale);
        save(&format!("spider-ring-{scale}x"), &img);
        let centre = data_to_px(&ringed, PROGRESSORS[1].0, PROGRESSORS[1].1, s);
        let (mut near, mut far) = (0, 0);
        for (i, px) in img.rgba.chunks_exact(4).enumerate() {
            if harness::is_magenta(px) {
                let x = (i as u32 % img.width) as f64 + 0.5;
                let y = (i as u32 / img.width) as f64 + 0.5;
                if (x - centre.0).hypot(y - centre.1) < 20.0 * s {
                    near += 1;
                } else {
                    far += 1;
                }
            }
        }
        assert!(near > 20, "{scale}x: {near} highlight pixels");
        assert_eq!(far, 0, "{scale}x: highlight pixels away from the pick");
    }
    picked.picked_data.as_mut().unwrap().refs[0] = PickedDataRef::Point {
        source_id: None,
        series_id: "spider.1".into(),
        point_index: 0,
    };
    let len = |id: &str| id.ends_with(".1").then_some(PROGRESSORS.len());
    assert_eq!(picked.step_selection(&spider_series(), 1, 0, len), Ok(true));
    assert!(matches!(
        &picked.picked_data.as_ref().unwrap().refs[0],
        PickedDataRef::Point { series_id, point_index: 1, .. } if series_id == "spider.1"
    ));
}

/// Both documents and their series read back from JSON as the same values
/// and draw the same pixels at 1x and 2x.
#[test]
fn the_documents_round_trip() {
    let mut r = renderer();
    upload_swimmer(&mut r, &PATIENTS, &PROGRESSION);
    upload_spider(&mut r, &RESPONDERS, &PROGRESSORS);
    for (config, series) in [
        (swimmer_config(PATIENTS.len(), 20.0), swimmer_series()),
        (spider_config(), spider_series()),
    ] {
        let json = serde_json::to_string(&config).unwrap();
        let read: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(read, config);
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
        let json = serde_json::to_string(&series).unwrap();
        let read_series: Vec<SeriesConfig> = serde_json::from_str(&json).unwrap();
        assert_eq!(read_series, series);
        for scale in [1.0f32, 2.0] {
            let before = export(&mut r, &Chart::new(config.clone()), &series, scale);
            let after = export(&mut r, &Chart::new(read.clone()), &read_series, scale);
            assert!(before.rgba == after.rgba, "{scale}x");
        }
    }
}

/// 200,000 patients and 1,000,000 scans draw and pick with no cap or
/// thinning (CLAUDE.md rule 10): a block of 20,000 long bars in the middle
/// rows (each row a fraction of a pixel, so one alone has no visible
/// coverage) is drawn in its class's colour and picks a row inside it; a
/// lone scan far above the others picks its row, at 1x and 2x.
#[test]
fn many_patients_and_scans_draw_and_pick() {
    let mut r = harness::renderer_with(256 * 1024 * 1024);
    let n = 200_000usize;
    let long = 110_000..130_000usize;
    let patients: Vec<(f64, f64)> = (0..n)
        .map(|k| {
            if long.contains(&k) {
                (19.0, 0.0)
            } else {
                (3.0, (k % 3) as f64)
            }
        })
        .collect();
    upload_swimmer(&mut r, &patients, &[(1.0, 0.0)]);
    let config = swimmer_config(n, 20.0);
    let chart = Chart::new(config.clone());
    let row = 120_000.0;
    for scale in [1.0f32, 2.0] {
        let s = f64::from(scale);
        let img = export(&mut r, &chart, &swimmer_series(), scale);
        save(&format!("swimmer-many-{scale}x"), &img);
        let (x, y) = data_to_px(&chart, 15.0, row, s);
        assert!(
            // Each row's bar covers 0.6 of its slot: the ink is partial.
            harness::is_green_ink(&pixel_at(&img, (x, y))),
            "the long bars ({scale}x)"
        );
        let hit = hit_at(
            &mut r,
            &config,
            &swimmer_series(),
            (x as f32, y as f32),
            scale,
        );
        assert!(
            matches!(&hit, Some((id, k)) if id == "bars" && long.contains(k)),
            "{scale}x: {hit:?}"
        );
    }
    let m = 1_000_000usize;
    let lone = 765_432usize;
    let scans: Vec<(f64, f64)> = (0..m)
        .map(|i| {
            if i == lone {
                (7.0, 90.0)
            } else if i % 4 == 3 {
                (f64::NAN, f64::NAN)
            } else {
                ((i % 4) as f64 * 6.0, -50.0 + (i % 97) as f64 * 0.5)
            }
        })
        .collect();
    upload_spider(&mut r, &scans, &PROGRESSORS);
    let config = spider_config();
    let chart = Chart::new(config.clone());
    for scale in [1.0f32, 2.0] {
        let (x, y) = data_to_px(&chart, 7.0, 90.0, f64::from(scale));
        assert_eq!(
            pick_at(
                &mut r,
                &config,
                &spider_series(),
                (x as f32, y as f32),
                scale
            ),
            Some(("spider.0".into(), lone)),
            "{scale}x"
        );
    }
}

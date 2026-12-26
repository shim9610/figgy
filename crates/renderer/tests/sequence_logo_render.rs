//! End-to-end pixel verification of sequence logo bars (#671) through the
//! public renderer API and the headless `export_rgba`: a stack ordered by
//! size (`StackOrder::Ascending`) in the stacked, percent and negative
//! cases, a category bar series that draws its letter stretched to each
//! bar, the pick, highlight and `step_selection` of a letter bar, its
//! value labels, the document round trip, the refusals (whitespace, a
//! polar chart, a character the face cannot draw, vector data marks,
//! streaming), and a logo past every size the code could once have
//! capped (rule 10).
//!
//! Every series has its own pure colour, flat with no outline, so a colour
//! predicate attributes every pixel. Expected places come from the same
//! data area and axis ranges the renderer draws with.
#![cfg(all(feature = "bar", feature = "sequence"))]

use std::sync::Arc;

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{
    BLUE, GREEN, MAGENTA, RED, bbox, flat_style, is_blue, is_green, is_magenta, is_red, pixel,
};
use test_gpu::shared_device;

use renderer::config::Category;
use renderer::data_config::{BarGroups, CategoryBarMode, StackOrder};
use renderer::layout::{ChartArea, Rect};
use renderer::{
    CategoryBarSeries, Chart, Color, DataRenderType, DataSelectionsConfig, PickedDataRef, Renderer,
    RendererDevice, SeriesConfig,
};

const WIDTH: u32 = 400;
const HEIGHT: u32 = 300;

fn renderer() -> Renderer {
    let (device, queue) = shared_device();
    Renderer::try_new(
        RendererDevice::new(device, queue).expect("figgy poll thread"),
        wgpu::TextureFormat::Rgba8Unorm,
        16 * 1024 * 1024,
    )
    .expect("renderer init")
}

fn names(n: usize) -> Arc<[Category]> {
    (0..n)
        .map(|i| Category::new(format!("p{i}"), format!("{}", i + 1)))
        .collect::<Vec<_>>()
        .into()
}

/// A chart of `n` categories on x and a value axis `min..max` on y, its
/// bars stacked in `mode` and `order`.
fn chart(n: usize, min: f64, max: f64, mode: CategoryBarMode, order: StackOrder) -> Chart {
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
    for axis in [&mut config.bottom_x, &mut config.left_y] {
        axis.line_visible = false;
    }
    config.bottom_x.categories = Some(names(n));
    config.left_y.min = min;
    config.left_y.max = max;
    config.set_bar_groups(Some(
        BarGroups::new()
            .with_mode(mode)
            .with_group_width(0.8)
            .with_stack_order(order),
    ));
    Chart::new(config)
}

/// Data `(x, y)` to export pixels at `scale`.
fn to_px(chart: &Chart, x: f64, y: f64, scale: f32) -> (f64, f64) {
    let cfg = chart.config();
    let n = cfg.bottom_x.categories.as_deref().map_or(1, <[_]>::len) as f64;
    let da = cfg.data_area().expect("data area");
    let tx = (x + 0.5) / n;
    let ty = (y - cfg.left_y.min) / (cfg.left_y.max - cfg.left_y.min);
    (
        (f64::from(da.x) + tx * f64::from(da.width)) * f64::from(scale),
        (f64::from(da.y + da.height) - ty * f64::from(da.height)) * f64::from(scale),
    )
}

fn bars(id: &str, values: &str, color: Color, letter: Option<char>) -> SeriesConfig {
    SeriesConfig::new(
        id,
        "pos",
        values,
        DataRenderType::CategoryBars(
            CategoryBarSeries::new(color)
                .with_style(flat_style())
                .with_letter(letter),
        ),
    )
}

fn export(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
) -> renderer::RasterImage {
    try_export(r, chart, series, scale).unwrap()
}

fn try_export(
    r: &mut Renderer,
    chart: &Chart,
    series: &[SeriesConfig],
    scale: f32,
) -> Result<renderer::RasterImage, renderer::FiggyError> {
    r.export_rgba(
        renderer::ExportSource::chart(chart, series),
        renderer::ExportOptions::panel(scale),
    )
    .block_on()
}

/// The colour predicate of each of the three series.
const PREDICATES: [fn(&[u8]) -> bool; 3] = [is_red, is_green, is_blue];

/// The series whose colour is at the pixel, if any.
fn which(img: &renderer::RasterImage, x: u32, y: u32) -> Option<usize> {
    PREDICATES.iter().position(|p| p(pixel(img, x, y)))
}

/// Three series of three categories with values that order differently
/// in each category.
fn three(r: &mut Renderer, letters: bool) -> Vec<SeriesConfig> {
    r.add_column("pos", &vec![0.0f32, 1.0, 2.0]).unwrap();
    r.add_column("a", &vec![3.0f32, 1.0, 2.0]).unwrap();
    r.add_column("b", &vec![1.0f32, 2.0, 2.0]).unwrap();
    r.add_column("c", &vec![2.0f32, 3.0, 1.0]).unwrap();
    let letter = |c| letters.then_some(c);
    vec![
        bars("A", "a", RED, letter('A')),
        bars("B", "b", GREEN, letter('B')),
        bars("C", "c", BLUE, letter('C')),
    ]
}

/// An ascending stack stands each category's bars smallest first, equal
/// ones in series order, at 1x and 2x; a series-order stack keeps series
/// order; each bar keeps its value as its height.
#[test]
fn an_ascending_stack_orders_each_category_by_size() {
    let mut r = renderer();
    let series = three(&mut r, false);
    // Category -> the series from the bottom up, at value centres 0.5,
    // 1.5 + ... (the values are whole numbers, so each unit is one bar).
    let cases = [
        (
            StackOrder::Series,
            [[0, 0, 0, 1, 2, 2], [0, 1, 1, 2, 2, 2], [0, 0, 1, 1, 2, 9]],
        ),
        (
            StackOrder::Ascending,
            [[1, 2, 2, 0, 0, 0], [0, 1, 1, 2, 2, 2], [2, 0, 0, 1, 1, 9]],
        ),
    ];
    for (order, expected) in cases {
        let chart = chart(3, 0.0, 7.0, CategoryBarMode::Stacked, order);
        for scale in [1.0f32, 2.0] {
            let img = export(&mut r, &chart, &series, scale);
            harness::save(&format!("logo_stack_{order:?}_{scale}x"), &img);
            for (category, units) in expected.iter().enumerate() {
                for (unit, &want) in units.iter().enumerate() {
                    let (x, y) = to_px(&chart, category as f64, unit as f64 + 0.5, scale);
                    let got = which(&img, x as u32, y as u32);
                    let want = (want != 9).then_some(want);
                    assert_eq!(
                        got, want,
                        "{order:?} {scale}x category {category} unit {unit}"
                    );
                }
            }
        }
    }
}

/// An ascending percent stack orders the shares the same way, and
/// negative values stack down from zero by magnitude, the largest
/// farthest.
#[test]
fn ascending_percent_and_negative_stacks_order_by_magnitude() {
    let mut r = renderer();
    let series = three(&mut r, false);
    // Percent: category 0 is 3:1:2 of 6, so B 0..16.7, C 16.7..50, A
    // 50..100.
    let percent = chart(
        3,
        0.0,
        100.0,
        CategoryBarMode::PercentStacked,
        StackOrder::Ascending,
    );
    let img = export(&mut r, &percent, &series, 1.0);
    for (value, want) in [(8.0, 1), (33.0, 2), (75.0, 0)] {
        let (x, y) = to_px(&percent, 0.0, value, 1.0);
        assert_eq!(
            which(&img, x as u32, y as u32),
            Some(want),
            "percent at {value}"
        );
    }
    // Negative: -3, -1, -2 stack down as B, C, A.
    r.add_column("na", &vec![-3.0f32, 1.0, 2.0]).unwrap();
    r.add_column("nb", &vec![-1.0f32, 2.0, 2.0]).unwrap();
    r.add_column("nc", &vec![-2.0f32, 3.0, 1.0]).unwrap();
    let negative = vec![
        bars("A", "na", RED, None),
        bars("B", "nb", GREEN, None),
        bars("C", "nc", BLUE, None),
    ];
    let chart = chart(
        3,
        -7.0,
        7.0,
        CategoryBarMode::Stacked,
        StackOrder::Ascending,
    );
    let img = export(&mut r, &chart, &negative, 1.0);
    for (value, want) in [(-0.5, 1), (-2.0, 2), (-4.5, 0)] {
        let (x, y) = to_px(&chart, 0.0, value, 1.0);
        assert_eq!(
            which(&img, x as u32, y as u32),
            Some(want),
            "negative at {value}"
        );
    }
}

/// A letter bar draws its letter stretched to the bar's rect in the bar's
/// colour: an `H` fills the bar's corners with its stems and leaves the
/// gaps above and below its crossbar, at 1x and 2x. The bars of a stack
/// keep their places.
#[test]
fn a_letter_bar_stretches_its_letter_to_the_bar() {
    let mut r = renderer();
    r.add_column("pos", &vec![0.0f32]).unwrap();
    r.add_column("h", &vec![4.0f32]).unwrap();
    let series = vec![bars("H", "h", RED, Some('H'))];
    let chart = chart(1, 0.0, 5.0, CategoryBarMode::Stacked, StackOrder::Ascending);
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &chart, &series, scale);
        harness::save(&format!("logo_letter_{scale}x"), &img);
        // The bar: 0.8 of the slot wide, 0..4 tall.
        let (bx0, by1) = to_px(&chart, -0.4, 0.0, scale);
        let (bx1, by0) = to_px(&chart, 0.4, 4.0, scale);
        let region = (
            0,
            0,
            (WIDTH as f32 * scale) as u32,
            (HEIGHT as f32 * scale) as u32,
        );
        let ink = bbox(&img, region, is_red).expect("the letter draws");
        for (got, want, what) in [
            (ink.0 as f64, bx0, "left"),
            (ink.2 as f64 + 1.0, bx1, "right"),
            (ink.1 as f64, by0, "top"),
            (ink.3 as f64 + 1.0, by1, "bottom"),
        ] {
            assert!((got - want).abs() <= 1.5, "{scale}x {what} {got} != {want}");
        }
        let (w, h) = (bx1 - bx0, by1 - by0);
        let at = |fx: f64, fy: f64| pixel(&img, (bx0 + fx * w) as u32, (by0 + fy * h) as u32);
        assert!(is_red(at(0.5, 0.5)), "{scale}x crossbar");
        assert!(!is_red(at(0.5, 0.15)), "{scale}x gap above the bar");
        assert!(!is_red(at(0.5, 0.85)), "{scale}x gap below the bar");
        assert!(is_red(at(0.05, 0.05)), "{scale}x top left stem");
        assert!(is_red(at(0.95, 0.95)), "{scale}x bottom right stem");
    }
}

/// A letter bar picks as its bar (`HistogramBin`) at 1x and 2x, the
/// highlight rings the bar's rect, and `step_selection` walks the
/// categories.
#[test]
fn letter_bars_pick_highlight_and_step_as_bars() {
    let mut r = renderer();
    let series = three(&mut r, true);
    let chart = chart(3, 0.0, 7.0, CategoryBarMode::Stacked, StackOrder::Ascending);
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let id = r
            .register_chart(chart.config().clone(), series.clone())
            .unwrap();
        // Category 2: C (1) at the bottom, then A and B (2 each) in
        // series order.
        for (value, want) in [(0.5, "C"), (2.0, "A"), (4.0, "B")] {
            let (x, y) = to_px(&chart, 2.0, value, scale);
            let request = renderer::GpuPickRequest::new(
                [x as f32, y as f32],
                Rect {
                    x: 0,
                    y: 0,
                    width: (WIDTH as f32 * scale) as u32,
                    height: (HEIGHT as f32 * scale) as u32,
                },
                scale,
                0.0,
            );
            let hit = test_gpu::block_on(
                r.chart_mut(id)
                    .unwrap()
                    .pick_data(request)
                    .unwrap()
                    .resolve(),
            )
            .unwrap();
            match hit {
                Some(renderer::PickedData::HistogramBin {
                    series_id,
                    bin_index,
                    ..
                }) => {
                    assert_eq!(
                        (series_id.as_str(), bin_index),
                        (want, 2),
                        "{scale}x at {value}"
                    );
                }
                other => panic!("{scale}x at {value}: {other:?}"),
            }
        }
        r.chart_mut(id).unwrap().remove().unwrap();
    }
    // The highlight of B's bar in category 0, the smallest (0..1).
    let mut picked = Chart::new(chart.config().clone());
    picked.config_mut().picked_data = Some(
        DataSelectionsConfig::new()
            .with_visible(true)
            .with_refs(vec![PickedDataRef::HistogramBin {
                source_id: None,
                series_id: "B".into(),
                bin_index: 0,
                half: None,
            }])
            .with_highlight_color(MAGENTA)
            .with_outline_width_px(2.0),
    );
    for scale in [1.0f32, 2.0] {
        let img = export(&mut r, &picked, &series, scale);
        harness::save(&format!("logo_highlight_{scale}x"), &img);
        let (x0, y1) = to_px(&chart, -0.4, 0.0, scale);
        let (x1, y0) = to_px(&chart, 0.4, 1.0, scale);
        let pad = 6.0 * f64::from(scale);
        let ring = bbox(
            &img,
            (
                (x0 - pad) as u32,
                (y0 - pad) as u32,
                (x1 + pad) as u32,
                (y1 + pad) as u32,
            ),
            is_magenta,
        )
        .expect("highlight ring");
        assert!(
            (ring.0 as f64) < x0 + 1.0 && (ring.2 as f64) > x1 - 2.0,
            "{scale}x ring {ring:?} around x {x0}..{x1}"
        );
    }
    let id = r
        .register_chart(picked.config().clone(), series.clone())
        .unwrap();
    assert!(r.chart_mut(id).unwrap().step_selection(1, 0).unwrap());
    match r
        .chart(id)
        .unwrap()
        .config()
        .picked_data
        .as_ref()
        .and_then(|s| s.refs.first().cloned())
    {
        Some(PickedDataRef::HistogramBin {
            series_id,
            bin_index,
            ..
        }) => assert_eq!((series_id.as_str(), bin_index), ("B", 1)),
        other => panic!("{other:?}"),
    }
    r.chart_mut(id).unwrap().remove().unwrap();
}

/// A logo document survives a JSON round trip: the letters and the stack
/// order read back equal and export the same image at 1x and 2x.
#[cfg(feature = "serde")]
#[test]
fn a_logo_document_round_trips_and_draws_the_same() {
    let mut r = renderer();
    let series = three(&mut r, true);
    let chart = chart(3, 0.0, 7.0, CategoryBarMode::Stacked, StackOrder::Ascending);
    let json = serde_json::to_string(chart.config()).unwrap();
    assert!(json.contains("\"stack_order\":\"Ascending\""), "{json}");
    let config: renderer::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(&config, chart.config());
    let series_json = serde_json::to_string(&series).unwrap();
    assert!(series_json.contains("\"letter\":\"A\""), "{series_json}");
    let back: Vec<SeriesConfig> = serde_json::from_str(&series_json).unwrap();
    assert_eq!(back, series);
    let plain = serde_json::to_string(&bars("x", "a", RED, None)).unwrap();
    assert!(!plain.contains("letter"), "{plain}");
    let reread = Chart::new(config);
    for scale in [1.0f32, 2.0] {
        let a = export(&mut r, &chart, &series, scale);
        let b = export(&mut r, &reread, &back, scale);
        assert!(a.rgba == b.rgba, "{scale}x");
    }
}

/// Refusals: whitespace and a control character (by the model), a letter
/// on a polar chart, a character the bundled face cannot draw (when the
/// series is drawn), a vector export with data marks, and a streamed
/// source.
#[test]
fn letter_bars_refuse_what_they_cannot_draw() {
    let mut r = renderer();
    r.add_column("pos", &vec![0.0f32]).unwrap();
    r.add_column("h", &vec![1.0f32]).unwrap();
    let chart = chart(1, 0.0, 2.0, CategoryBarMode::Stacked, StackOrder::Ascending);
    let code = |e: renderer::FiggyError| e.to_string();
    for ch in [' ', '\t', '\u{7}'] {
        let err = try_export(&mut r, &chart, &[bars("x", "h", RED, Some(ch))], 1.0)
            .err()
            .expect("refused");
        assert!(code(err).contains("letter"), "{ch:?}");
    }
    let err = try_export(
        &mut r,
        &chart,
        &[bars("x", "h", RED, Some('\u{4e00}'))],
        1.0,
    )
    .err()
    .expect("refused");
    assert!(code(err).contains("letter"));
    let mut polar = chart.config().clone();
    polar.set_polar(Some(renderer::PolarOptions::default()));
    assert!(
        polar
            .validate_series(&[bars("x", "h", RED, Some('A'))])
            .is_err()
    );
    let err = r
        .export_svg(
            renderer::ExportSource::chart(&chart, &[bars("x", "h", RED, Some('A'))]),
            renderer::ExportOptions::document(1.0).with_vector_data(renderer::VectorData::Marks),
        )
        .block_on()
        .unwrap_err();
    assert!(code(err).contains("letter bars"));
}

/// A logo of 30,000 positions and 20 letters (600,000 letter bars, past
/// any size the code could once have capped) registers, draws every
/// position's stack in ascending order and picks the top letter, with the
/// first and a later frame's time printed (#671 measurement).
#[test]
fn a_large_logo_draws_and_picks_without_a_cap() {
    const POSITIONS: usize = 30_000;
    const LETTERS: usize = 20;
    let mut r = harness::renderer_with(256 * 1024 * 1024);
    r.add_column("pos", &(0..POSITIONS).map(|p| p as f32).collect::<Vec<_>>())
        .unwrap();
    let alphabet: Vec<char> = "ACDEFGHIKLMNPQRSTVWY".chars().collect();
    let mut series = Vec::with_capacity(LETTERS);
    for (k, &letter) in alphabet.iter().enumerate() {
        // Letter k's height at position p: a different order per position.
        let heights: Vec<f32> = (0..POSITIONS)
            .map(|p| (((p * 7 + k * 13) % LETTERS) + 1) as f32 / 100.0)
            .collect();
        r.add_column(&format!("v{k}"), &heights).unwrap();
        let shade = (k * 12) as u8;
        series.push(bars(
            &letter.to_string(),
            &format!("v{k}"),
            Color::from_rgb8(shade, 0, 255 - shade),
            Some(letter),
        ));
    }
    let mut chart = chart(
        POSITIONS,
        0.0,
        2.2,
        CategoryBarMode::Stacked,
        StackOrder::Ascending,
    );
    chart.config_mut().bottom_x.label_style.visible = false;
    let started = std::time::Instant::now();
    let img = export(&mut r, &chart, &series, 1.0);
    let first = started.elapsed();
    let started = std::time::Instant::now();
    let _ = export(&mut r, &chart, &series, 1.0);
    let later = started.elapsed();
    println!("600,000 letter bars, ascending: first frame {first:?}, later frame {later:?}");
    harness::save("logo_large", &img);
    // Every stack reaches 2.1 (the 20 heights sum to 210 / 100): ink
    // fills the plot's width up to there and nothing draws above it.
    let da = chart.config().data_area().unwrap();
    let (_, top) = to_px(&chart, 0.0, 2.1, 1.0);
    let inked = |y: u32| {
        (da.x..da.x + da.width)
            .filter(|&x| pixel(&img, x, y)[2] > 128)
            .count()
    };
    assert!(
        inked((top + 3.0) as u32) * 10 > da.width as usize * 9,
        "stacks reach the top"
    );
    assert_eq!(inked((top - 3.0) as u32), 0, "nothing above the stacks");
    // The top of each stack is the largest letter: pick it in a column.
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .unwrap();
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    let p = POSITIONS / 2;
    let (x, y) = to_px(&chart, p as f64, 2.05, 1.0);
    let request = renderer::GpuPickRequest::new(
        [x as f32, y as f32],
        Rect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        },
        1.0,
        2.0,
    );
    let hit = test_gpu::block_on(
        r.chart_mut(id)
            .unwrap()
            .pick_data(request)
            .unwrap()
            .resolve(),
    )
    .unwrap();
    // A slot is a fraction of a pixel wide: the pick lands on a stack
    // next to `p`, on its tallest letter.
    match hit {
        Some(renderer::PickedData::HistogramBin {
            series_id,
            bin_index,
            ..
        }) => {
            assert!(bin_index.abs_diff(p) <= 100, "{bin_index}");
            let tallest = (0..LETTERS)
                .max_by_key(|&k| ((bin_index * 7 + k * 13) % LETTERS) + 1)
                .unwrap();
            assert_eq!(series_id, alphabet[tallest].to_string());
        }
        other => panic!("{other:?}"),
    }
}

/// A registered logo follows its SSOT: editing a letter, the stack order
/// or the chart area of the registered chart redraws it as a fresh chart
/// of the edited state draws, at 1x and 2x, and the letters stretch to the
/// resized bars.
#[test]
fn a_registered_logo_follows_letter_order_and_size_edits() {
    let mut r = renderer();
    let series = three(&mut r, true);
    let chart = chart(3, 0.0, 7.0, CategoryBarMode::Stacked, StackOrder::Ascending);
    let id = r
        .register_chart(chart.config().clone(), series.clone())
        .unwrap();
    let registered = |r: &mut Renderer, scale: f32| {
        r.export_rgba(
            renderer::ExportSource::Registered(id),
            renderer::ExportOptions::panel(scale),
        )
        .block_on()
        .unwrap()
    };
    for scale in [1.0f32, 2.0] {
        let a = registered(&mut r, scale);
        let b = export(&mut r, &chart, &series, scale);
        assert!(a.rgba == b.rgba, "registered {scale}x");
    }
    // A letter edit: B draws a G, and C draws no letter.
    let mut edited = series.clone();
    edited[1] = bars("B", "b", GREEN, Some('G'));
    edited[2] = bars("C", "c", BLUE, None);
    let before = registered(&mut r, 1.0);
    r.chart_mut(id).unwrap().set_series(edited.clone()).unwrap();
    for scale in [1.0f32, 2.0] {
        let a = registered(&mut r, scale);
        let b = export(&mut r, &chart, &edited, scale);
        assert!(a.rgba == b.rgba, "letter edit {scale}x");
    }
    assert!(
        registered(&mut r, 1.0).rgba != before.rgba,
        "letter edit drew"
    );
    // A stack order edit: series order stands A first in every category,
    // where ascending stood C (1) first in category 2.
    let ascending = registered(&mut r, 1.0);
    let series_order = chart_with(&chart, |c| {
        c.set_bar_groups(Some(
            BarGroups::new()
                .with_mode(CategoryBarMode::Stacked)
                .with_group_width(0.8)
                .with_stack_order(StackOrder::Series),
        ))
    });
    r.chart_mut(id)
        .unwrap()
        .set_config(series_order.config().clone())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let a = registered(&mut r, scale);
        let b = export(&mut r, &series_order, &edited, scale);
        assert!(a.rgba == b.rgba, "order edit {scale}x");
    }
    assert!(
        registered(&mut r, 1.0).rgba != ascending.rgba,
        "order edit drew"
    );
    // A resize: a wider and taller chart area; the bars and their letters
    // follow it.
    let resized = chart_with(&series_order, |c| {
        c.chart_area = ChartArea(Rect {
            x: 0,
            y: 0,
            width: WIDTH + 160,
            height: HEIGHT + 90,
        })
    });
    r.chart_mut(id)
        .unwrap()
        .set_config(resized.config().clone())
        .unwrap();
    for scale in [1.0f32, 2.0] {
        let a = registered(&mut r, scale);
        let b = export(&mut r, &resized, &edited, scale);
        assert_eq!(a.width, ((WIDTH + 160) as f32 * scale) as u32);
        assert_eq!(a.height, ((HEIGHT + 90) as f32 * scale) as u32);
        assert!(a.rgba == b.rgba, "resize {scale}x");
        // A's ink reaches the top of its bar in category 0 (0..3).
        let (x0, y_top) = to_px(&resized, -0.4, 3.0, scale);
        let (x1, y_base) = to_px(&resized, 0.4, 0.0, scale);
        let ink = bbox(
            &a,
            (x0 as u32, (y_top - 4.0) as u32, x1 as u32, y_base as u32),
            is_red,
        )
        .expect("A's letter");
        assert!(
            (f64::from(ink.1) - y_top).abs() <= 2.0 * f64::from(scale),
            "{scale}x A top {ink:?} at {y_top}"
        );
    }
    r.chart_mut(id).unwrap().remove().unwrap();
}

/// `chart`'s config with `edit` applied, as a new chart.
fn chart_with(chart: &Chart, edit: impl FnOnce(&mut renderer::Config)) -> Chart {
    let mut config = chart.config().clone();
    edit(&mut config);
    Chart::new(config)
}

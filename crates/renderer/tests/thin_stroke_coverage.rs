//! Error bars and stems thinner than one device pixel (#765): drawn into a
//! single-sample target, every stem and cap keeps ink in proportion to its
//! width wherever it falls between pixel centres, as a line of that width
//! does. The quads carry a coverage fringe (`errorbar_columnar.wgsl`),
//! so a quad that covers no pixel centre still paints the pixels it
//! overlaps, faintly.
//!
//! Each case draws 40 strokes at x positions that walk across the pixel
//! grid, through the on-screen path at display scales whose stroke widths
//! run from just over one pixel down to under half a pixel, and sums the
//! ink each stroke leaves across its profile. A stroke that vanishes sums to
//! zero.

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::RED;

use renderer::data_config::{
    CategoryBarDirection, DataErrorBarPointStyleConfig, DataErrorBarStyleConfig, ErrorBars,
    ErrorRef, Stem, XySeries,
};
use renderer::layout::{ChartArea, Rect};
use renderer::line::LineStylePreset;
use renderer::{
    Chart, Color, DataRenderType, DataScatterStyleConfig, GpuPickRequest, RasterImage, Renderer,
    ScatterShape, SeriesConfig,
};

const WIDTH: u32 = 1000;
const HEIGHT: u32 = 500;
const COUNT: usize = 40;
/// The stroke width at 1x; the display scales below take it from 1.08 px
/// down to 0.48 px, the widths #765 measured.
const STROKE: f32 = 1.2;
const SCALES: [f32; 6] = [0.9, 0.8, 0.7, 0.6, 0.5, 0.4];
const CAP_HALF: f32 = 10.0;
/// The look test's bounds over every inked pixel, the worst premultiplied
/// channel difference. Measured on lavapipe: mean 10.2 and p95 25 at 1x
/// (thin strokes are nearly all edge), 5.6 and 26 at 2x; off the edges
/// nothing changes.
const MEAN_BOUND: f64 = 16.0;
const P95_BOUND: u8 = 48;

/// A chart with no grid, legend, title, ticks or labels, so the data area
/// is nearly the whole chart and only the series paints inside it.
fn bare_chart(width: u32, height: u32) -> Chart {
    let mut config = renderer::default::default_config();
    config.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width,
        height,
    });
    config.legend.visible = false;
    config.grid.show_major_x = false;
    config.grid.show_major_y = false;
    config.grid.show_minor_x = false;
    config.grid.show_minor_y = false;
    config.chart_title.top_margin = 0.0;
    config.chart_title.visible = false;
    for axis in [
        &mut config.top_x,
        &mut config.bottom_x,
        &mut config.left_y,
        &mut config.right_y,
    ] {
        axis.out_margin = 0.0;
        axis.major_tick_length = 0.0;
        axis.minor_tick_length = 0.0;
        axis.label_style.visible = false;
        axis.title_option.visible = false;
    }
    Chart::new(config)
}

/// Invisible markers, so only the error bars or stems paint.
fn hidden_markers() -> DataScatterStyleConfig {
    DataScatterStyleConfig::new()
        .with_point_color(Color {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 0.0,
        })
        .with_point_shape(ScatterShape::CircleFilled)
        .with_point_size(1.0)
        .with_point_style_table(None)
        .with_point_style_index_column(None)
        .with_point_style_overrides(None)
        .with_point_color_map(None)
        .with_point_size_map(None)
}

fn bar_style() -> DataErrorBarStyleConfig {
    DataErrorBarStyleConfig::new()
        .with_error_bar_color(RED)
        .with_error_bar_width(STROKE)
        .with_error_bar_cap_size(CAP_HALF)
        .with_cap_width(STROKE)
        .with_error_bar_style_table(None)
        .with_error_bar_style_index_column(None)
        .with_error_bar_style_overrides(None)
}

/// The same widths through the per-point style map (`vs_mapped`): every
/// point takes slot 0, which sets the stem and cap widths.
fn mapped_bar_style() -> DataErrorBarStyleConfig {
    let mut style = bar_style().with_error_bar_width(4.0).with_cap_width(4.0);
    style.error_bar_style_index_column = Some("slot".into());
    style.error_bar_style_table = Some(vec![
        DataErrorBarPointStyleConfig::new()
            .with_error_bar_color(None)
            .with_error_bar_width(Some(STROKE))
            .with_error_bar_cap_size(None)
            .with_cap_width(Some(STROKE)),
    ]);
    style
}

fn bars(x: Option<&str>, y: Option<&str>, style: DataErrorBarStyleConfig) -> SeriesConfig {
    let symmetric = |c: &str| ErrorRef::Symmetric { column: c.into() };
    SeriesConfig::new(
        "subject",
        "x",
        "y",
        DataRenderType::Xy(
            XySeries::scatter(hidden_markers()).with_errors(Some(ErrorBars::new(
                x.map(symmetric),
                y.map(symmetric),
                style,
            ))),
        ),
    )
}

fn stems(direction: CategoryBarDirection) -> SeriesConfig {
    let stem = Stem::new()
        .with_baseline(0.0)
        .with_direction(direction)
        .with_color(RED)
        .with_width(STROKE)
        .with_line_style(LineStylePreset::Solid);
    SeriesConfig::new(
        "subject",
        "x",
        "y",
        DataRenderType::Xy(XySeries::scatter(hidden_markers()).with_stem(Some(stem))),
    )
}

fn upload(r: &mut Renderer, xs: Vec<f64>, ys: Vec<f64>) {
    let n = xs.len();
    for id in ["x", "y", "e", "slot"] {
        let _ = r.remove_column(id);
    }
    r.add_columns(&[
        ("x", &xs as &dyn renderer::ColumnSource),
        ("y", &ys as &dyn renderer::ColumnSource),
        ("e", &vec![0.8_f64; n] as &dyn renderer::ColumnSource),
        ("slot", &vec![0.0_f64; n] as &dyn renderer::ColumnSource),
    ])
    .expect("upload");
}

/// The on-screen image of `series` on `chart` at display scale `scale`,
/// drawn into a single-sample target (`harness::screen_rgba`).
fn screen(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig], scale: f32) -> RasterImage {
    let id = r
        .register_chart(chart.config().clone(), series.to_vec())
        .expect("register chart");
    let request = GpuPickRequest::new(
        [0.0, 0.0],
        Rect {
            x: 0,
            y: 0,
            width: (chart.config().chart_area.0.width as f32 * scale).round() as u32,
            height: (chart.config().chart_area.0.height as f32 * scale).round() as u32,
        },
        scale,
        0.0,
    );
    let image = harness::screen_rgba(r, id, &request);
    r.chart_mut(id).unwrap().remove().unwrap();
    image
}

/// Data (x, y) → screen pixel at `scale`, through the chart's data area.
fn data_to_px(chart: &Chart, x: f64, y: f64, scale: f32) -> (f64, f64) {
    let cfg = chart.config().scaled(scale);
    let da = cfg.data_area().expect("data area");
    let tx = (x - cfg.bottom_x.min) / (cfg.bottom_x.max - cfg.bottom_x.min);
    let ty = (y - cfg.left_y.min) / (cfg.left_y.max - cfg.left_y.min);
    (
        da.x as f64 + tx * da.width as f64,
        (da.y + da.height) as f64 - ty * da.height as f64,
    )
}

/// The premultiplied red ink at one pixel, 0 to 1.
fn ink(img: &RasterImage, x: i64, y: i64) -> f64 {
    if x < 0 || y < 0 || x >= i64::from(img.width) || y >= i64::from(img.height) {
        return 0.0;
    }
    let i = ((y as u32 * img.width + x as u32) * 4) as usize;
    f64::from(img.rgba[i]) * f64::from(img.rgba[i + 3]) / (255.0 * 255.0)
}

/// The ink a stroke leaves across its profile: the pixels within two of
/// `centre` along the axis `across` (0: a row, 1: a column) at the fixed
/// coordinate `at`.
fn profile(img: &RasterImage, across: usize, centre: f64, at: f64) -> f64 {
    let c = centre.floor() as i64;
    let at = at.floor() as i64;
    (c - 2..=c + 2)
        .map(|p| {
            if across == 0 {
                ink(img, p, at)
            } else {
                ink(img, at, p)
            }
        })
        .sum()
}

/// Every stroke of `profiles` (one ink sum per stroke) carries the ink of
/// its width, within 15 %: the box-filter coverage of the bare quad, wherever
/// it falls between pixel centres.
fn assert_strokes(what: &str, scale: f32, profiles: &[f64]) {
    let width_px = f64::from(STROKE * scale);
    let thin: Vec<(usize, f64)> = profiles
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, sum)| sum < 0.85 * width_px)
        .collect();
    assert!(
        thin.is_empty(),
        "{what} at {width_px:.2} px: {} of {} strokes lost their ink (sums {:?})",
        thin.len(),
        profiles.len(),
        thin
    );
    let heavy = profiles.iter().copied().fold(0.0_f64, f64::max);
    assert!(
        heavy <= 1.15 * width_px,
        "{what} at {width_px:.2} px: a stroke carries {heavy:.2} px of ink"
    );
}

/// Vertical stems (Y error bars) at x positions that walk across the pixel
/// grid, and their caps, each keep their ink at every width.
#[test]
fn thin_y_error_bars_and_caps_keep_their_ink() {
    let mut r = harness::renderer_bgra();
    let xs: Vec<f64> = (0..COUNT).map(|i| i as f64 * 1.013).collect();
    upload(&mut r, xs.clone(), vec![3.0; COUNT]);
    let mut chart = bare_chart(WIDTH, HEIGHT);
    chart.set_x_range(-1.0, 41.0);
    chart.set_y_range(0.0, 4.0);
    for (what, style) in [("precise", bar_style()), ("style map", mapped_bar_style())] {
        let series = [bars(None, Some("e"), style)];
        for scale in SCALES {
            let img = screen(&mut r, &chart, &series, scale);
            // The stem, between the point and the upper cap.
            let stems: Vec<f64> = xs
                .iter()
                .map(|&x| {
                    let (px, py) = data_to_px(&chart, x, 3.4, scale);
                    profile(&img, 0, px, py)
                })
                .collect();
            assert_strokes(&format!("{what} Y stems"), scale, &stems);
            // Both caps, half a cap from the stem.
            for y in [2.2, 3.8] {
                let caps: Vec<f64> = xs
                    .iter()
                    .map(|&x| {
                        let (px, py) = data_to_px(&chart, x, y, scale);
                        let off = f64::from(CAP_HALF * scale) * 0.5;
                        profile(&img, 1, py, px + off)
                    })
                    .collect();
                assert_strokes(&format!("{what} caps at y {y}"), scale, &caps);
            }
        }
    }
}

/// Horizontal stems (X error bars) at y positions that walk across the
/// pixel grid each keep their ink at every width.
#[test]
fn thin_x_error_bars_keep_their_ink() {
    let mut r = harness::renderer_bgra();
    let ys: Vec<f64> = (0..COUNT).map(|i| i as f64 * 1.013).collect();
    upload(&mut r, vec![3.0; COUNT], ys.clone());
    let mut chart = bare_chart(HEIGHT, WIDTH);
    chart.set_x_range(0.0, 4.0);
    chart.set_y_range(-1.0, 41.0);
    let series = [bars(Some("e"), None, bar_style())];
    for scale in SCALES {
        let img = screen(&mut r, &chart, &series, scale);
        let strokes: Vec<f64> = ys
            .iter()
            .map(|&y| {
                let (px, py) = data_to_px(&chart, 3.4, y, scale);
                profile(&img, 1, py, px)
            })
            .collect();
        assert_strokes("X stems", scale, &strokes);
    }
}

/// Stems (#206) from a baseline, vertical and horizontal, keep their ink
/// at every width, as error bars do: they are built the same way.
#[test]
fn thin_stems_keep_their_ink() {
    let mut r = harness::renderer_bgra();
    let at: Vec<f64> = (0..COUNT).map(|i| i as f64 * 1.013).collect();
    for direction in [
        CategoryBarDirection::Vertical,
        CategoryBarDirection::Horizontal,
    ] {
        let vertical = matches!(direction, CategoryBarDirection::Vertical);
        let mut chart = if vertical {
            upload(&mut r, at.clone(), vec![3.0; COUNT]);
            let mut chart = bare_chart(WIDTH, HEIGHT);
            chart.set_x_range(-1.0, 41.0);
            chart.set_y_range(-1.0, 4.0);
            chart
        } else {
            upload(&mut r, vec![3.0; COUNT], at.clone());
            let mut chart = bare_chart(HEIGHT, WIDTH);
            chart.set_x_range(-1.0, 4.0);
            chart.set_y_range(-1.0, 41.0);
            chart
        };
        chart.config_mut().legend.visible = false;
        let series = [stems(direction)];
        for scale in SCALES {
            let img = screen(&mut r, &chart, &series, scale);
            let strokes: Vec<f64> = at
                .iter()
                .map(|&v| {
                    if vertical {
                        let (px, py) = data_to_px(&chart, v, 1.5, scale);
                        profile(&img, 0, px, py)
                    } else {
                        let (px, py) = data_to_px(&chart, 1.5, v, scale);
                        profile(&img, 1, py, px)
                    }
                })
                .collect();
            assert_strokes(&format!("{direction:?} stems"), scale, &strokes);
        }
    }
}

fn fixture(scale: u32) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/fixtures/errorbar_flat_quads_{scale}x.png"))
}

/// The look scene: X and Y error bars with caps, asymmetric bars through the
/// style map, and dashed and solid stems, exported (multisampled) at
/// `scale`, with the series-free export as the background.
fn look_scene(r: &mut Renderer, scale: f32) -> (RasterImage, RasterImage) {
    for id in ["x", "y", "e", "slot", "sx", "sy", "dx", "dy"] {
        let _ = r.remove_column(id);
    }
    r.add_columns(&[
        (
            "x",
            &vec![1.0_f64, 2.3, 3.6, 4.9] as &dyn renderer::ColumnSource,
        ),
        (
            "y",
            &vec![6.0_f64, 7.2, 5.4, 8.1] as &dyn renderer::ColumnSource,
        ),
        (
            "e",
            &vec![0.6_f64, 1.1, 0.4, 0.9] as &dyn renderer::ColumnSource,
        ),
        (
            "slot",
            &vec![0.0_f64, 0.0, 0.0, 0.0] as &dyn renderer::ColumnSource,
        ),
        (
            "sx",
            &vec![6.0_f64, 6.7, 7.4, 8.1, 8.8] as &dyn renderer::ColumnSource,
        ),
        (
            "sy",
            &vec![1.5_f64, 3.2, 2.1, 4.4, 2.8] as &dyn renderer::ColumnSource,
        ),
        (
            "dx",
            &vec![6.35_f64, 7.05, 7.75, 8.45] as &dyn renderer::ColumnSource,
        ),
        (
            "dy",
            &vec![3.0_f64, 4.0, 2.5, 3.5] as &dyn renderer::ColumnSource,
        ),
    ])
    .expect("upload");
    let mut chart = bare_chart(300, 200);
    chart.set_x_range(0.0, 10.0);
    chart.set_y_range(0.0, 10.0);
    let plain = bar_style()
        .with_error_bar_width(1.5)
        .with_error_bar_cap_size(5.0)
        .with_cap_width(1.2);
    let mut xy = bars(Some("e"), Some("e"), plain);
    xy.series_id = "xy".into();
    let mut mapped = bars(None, Some("e"), mapped_bar_style());
    mapped.series_id = "mapped".into();
    mapped.x_column = "dx".into();
    let stem = |id: &str, width: f32, line_style| {
        let mut s = stems(CategoryBarDirection::Vertical);
        s.series_id = id.into();
        let DataRenderType::Xy(xy) = &mut s.render_type else {
            unreachable!()
        };
        xy.stem = Some(
            xy.stem
                .clone()
                .unwrap()
                .with_width(width)
                .with_baseline(1.0)
                .with_line_style(line_style),
        );
        s
    };
    let mut solid = stem("solid", 2.0, LineStylePreset::Solid);
    solid.x_column = "sx".into();
    solid.y_column = "sy".into();
    let mut dashed = stem("dashed", 1.5, LineStylePreset::Dash);
    dashed.x_column = "dx".into();
    dashed.y_column = "dy".into();
    let series = [xy, mapped, solid, dashed];
    let export = |r: &mut Renderer, series: &[SeriesConfig]| {
        use test_gpu::BlockOn as _;
        r.export_rgba(
            renderer::ExportSource::chart(&chart, series),
            renderer::ExportOptions::panel(scale),
        )
        .block_on()
        .unwrap()
    };
    let img = export(r, &series);
    let background = export(r, &[]);
    (img, background)
}

/// The fringe changes only the antialiasing of error bars and stems in the
/// multisampled export: against the flat quads they had before (#765), which
/// rendered `tests/fixtures/errorbar_flat_quads_{1,2}x.png`, the worst
/// premultiplied channel difference per inked pixel keeps a small mean, the pixels off an
/// ink edge keep their colour, and no ink moves beyond a pixel.
/// `FIGGY_UPDATE_ERRORBAR_REFERENCE=1` rewrites the references from the
/// current renderer.
#[test]
fn the_fringe_look_stays_within_tolerance_of_the_flat_quads() {
    for scale in [1u32, 2] {
        let mut r = harness::renderer_bgra();
        let (img, background) = look_scene(&mut r, scale as f32);
        if std::env::var_os("FIGGY_UPDATE_ERRORBAR_REFERENCE").is_some() {
            std::fs::write(fixture(scale), renderer::encode_png(&img).unwrap()).unwrap();
            continue;
        }
        if let Ok(dir) = std::env::var("FIGGY_INTERACTION_ARTIFACTS") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join(format!("errorbar_fringe_{scale}x.png")),
                renderer::encode_png(&img).unwrap(),
            )
            .unwrap();
        }
        let bytes = std::fs::read(fixture(scale)).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut reference = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut reference).unwrap();
        assert_eq!((info.width, info.height), (img.width, img.height));
        let ink =
            |rgba: &[u8], i: usize| rgba[4 * i..4 * i + 4] != background.rgba[4 * i..4 * i + 4];
        let (w, h) = (img.width as usize, img.height as usize);
        let inked: [Vec<bool>; 2] =
            [&img.rgba, &reference].map(|rgba| (0..w * h).map(|i| ink(rgba, i)).collect());
        let around = |i: usize| {
            let (x, y) = (i % w, i / w);
            (y.saturating_sub(1)..=(y + 1).min(h - 1)).flat_map(move |v| {
                (x.saturating_sub(1)..=(x + 1).min(w - 1)).map(move |u| v * w + u)
            })
        };
        // A pixel of an ink edge: one of its neighbours differs in inking,
        // in either image. The fringe settles these pixels.
        let on_edge = |i: usize| {
            inked
                .iter()
                .any(|mask| around(i).any(|j| mask[j] != mask[i]))
        };
        let (mut all, mut interior) = (Vec::new(), Vec::new());
        let mut stray = 0usize;
        for i in 0..w * h {
            let (a, b) = (inked[0][i], inked[1][i]);
            if !(a || b) {
                continue;
            }
            if a != b && !around(i).any(|j| inked[usize::from(a)][j]) {
                stray += 1;
            }
            // Premultiplied: a faint fringe pixel weighs by its coverage.
            let premul = |rgba: &[u8], c: usize| {
                let a = u32::from(rgba[4 * i + 3]);
                if c == 3 {
                    a
                } else {
                    (u32::from(rgba[4 * i + c]) * a + 127) / 255
                }
            };
            let worst = (0..4)
                .map(|c| premul(&img.rgba, c).abs_diff(premul(&reference, c)))
                .max()
                .unwrap() as u8;
            all.push(worst);
            if !on_edge(i) {
                interior.push(worst);
            }
        }
        all.sort_unstable();
        interior.sort_unstable();
        let mean = all.iter().map(|&d| f64::from(d)).sum::<f64>() / all.len() as f64;
        let p95 = all[all.len() * 95 / 100];
        let interior_p99 = interior
            .get(interior.len() * 99 / 100)
            .copied()
            .unwrap_or(0);
        println!(
            "{scale}x: {} ink pixels ({} off an edge), mean {mean:.2}, p95 {p95}, \
             interior p99 {interior_p99}, beyond a pixel {stray}",
            all.len(),
            interior.len()
        );
        assert!(mean < MEAN_BOUND, "{scale}x mean {mean}");
        assert!(p95 <= P95_BOUND, "{scale}x p95 {p95}");
        assert!(interior_p99 <= 8, "{scale}x interior p99 {interior_p99}");
        assert_eq!(stray, 0, "{scale}x: ink moved beyond a pixel");
    }
}

/// A negative stroke width draws its magnitude, as the bare quad did before
/// the fringe and as the pick measures it (`|half_stroke|`).
#[test]
fn negative_widths_draw_their_magnitude() {
    let mut r = harness::renderer_bgra();
    let xs: Vec<f64> = (0..COUNT).map(|i| i as f64 * 1.013).collect();
    upload(&mut r, xs.clone(), vec![3.0; COUNT]);
    let mut chart = bare_chart(WIDTH, HEIGHT);
    chart.set_x_range(-1.0, 41.0);
    chart.set_y_range(0.0, 4.0);
    let series = [bars(
        None,
        Some("e"),
        bar_style()
            .with_error_bar_width(-STROKE)
            .with_cap_width(-STROKE),
    )];
    let scale = 0.6;
    let img = screen(&mut r, &chart, &series, scale);
    let stems: Vec<f64> = xs
        .iter()
        .map(|&x| {
            let (px, py) = data_to_px(&chart, x, 3.4, scale);
            profile(&img, 0, px, py)
        })
        .collect();
    assert_strokes("negative-width Y stems", scale, &stems);
}

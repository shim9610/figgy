//! Ordinary lines drawn as one shape (#1028): a dense opaque line, and
//! every translucent line, gathers its pieces' coverage with `max` and
//! blends its colour once, so where its pieces overlap the stroke is
//! neither wider nor darker than its width and colour.
//!
//! - **Flank ink.** On a steep flank of a dense line each row holds the
//!   stroke's width of ink (opacity times the width for a translucent
//!   line), at 1x and 2x, for 1, 1.5 and 3 px strokes.
//! - **Self-crossing.** A translucent line crossing itself paints the
//!   crossing at its own opacity, not darker.
//! - **Sparse opaque lines** keep their pieces' own blending: two charts
//!   of the same line, one with an extra hidden-by-nothing translucent
//!   series elsewhere, draw it byte-identically.
//! - **Screen against export.** The screen's cached display, the four
//!   1-sample passes (`FIGGY_TEST_FOUR_PASS=on`) and the split passes
//!   (`FIGGY_TEST_STROKE_SPLIT`) draw the shape as the export does.
//! - **Picks** are unchanged: the shape is how the line looks, not where
//!   its points are.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::renderer_bgra as renderer;

use renderer::layout::{ChartArea, Rect};
use renderer::{ChartId, Color, ExportOptions, ExportSource, RasterImage, Renderer, SeriesConfig};

/// A chart with grid and legend off, so the images hold the series and the
/// axes only.
fn bare_config(width: u32, height: u32, x: (f64, f64), y: (f64, f64)) -> renderer::Config {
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
    config.bottom_x.min = x.0;
    config.bottom_x.max = x.1;
    config.left_y.min = y.0;
    config.left_y.max = y.1;
    config
}

const BLUE: Color = Color {
    r: 0.1,
    g: 0.2,
    b: 0.9,
    a: 1.0,
};

fn export(r: &mut Renderer, id: ChartId, scale: f32) -> RasterImage {
    r.export_rgba(ExportSource::Registered(id), ExportOptions::panel(scale))
        .block_on()
        .expect("export")
}

/// What the screen shows of registered chart `id` through a view made now.
fn shown(r: &mut Renderer, id: ChartId) -> RasterImage {
    let config = r.chart(id).expect("chart").config().clone();
    let area = config.chart_area.0;
    let mut view = r
        .create_chart_view(
            &renderer::Chart::new(config),
            area,
            renderer::ViewOptions::new(),
        )
        .expect("view");
    let prepared = r
        .prepare_registered(&mut [renderer::RegisteredChartDrawItem {
            chart_id: id,
            view: &mut view,
        }])
        .expect("prepare");
    harness::capture_prepared(r, &prepared, (area.x + area.width, area.y + area.height))
}

/// A sine of `n` points over three periods, steep at its zero crossings.
fn sine(n: usize, amplitude: f64) -> (Vec<f64>, Vec<f64>) {
    let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let ys: Vec<f64> = (0..n)
        .map(|i| amplitude * (i as f64 / n as f64 * 6.0 * std::f64::consts::TAU).sin())
        .collect();
    (xs, ys)
}

/// A renderer holding `xs`/`ys` as columns "x"/"y" and a chart drawing
/// them as one line of `width` px at `opacity`.
fn line_chart(
    config: &renderer::Config,
    (xs, ys): &(Vec<f64>, Vec<f64>),
    width: f32,
    opacity: f32,
) -> (Renderer, ChartId) {
    let mut r = renderer();
    r.upsert_column("x", xs).expect("x");
    r.upsert_column("y", ys).expect("y");
    let id = r
        .register_chart(
            config.clone(),
            vec![
                SeriesConfig::line("line", "x", "y")
                    .color(Color { a: opacity, ..BLUE })
                    .width(width),
            ],
        )
        .expect("chart");
    (r, id)
}

fn alpha(img: &RasterImage, x: u32, y: u32) -> u8 {
    img.rgba[((y * img.width + x) * 4 + 3) as usize]
}

/// The ink of each row of the steep flank at a twelfth of the plot (the
/// first falling zero crossing of [`sine`]), in px of an opaque stroke:
/// alpha summed over 12 px each side, divided by the scale and opacity.
fn flank_rows(img: &RasterImage, area: Rect, scale: f32, opacity: f32) -> Vec<f32> {
    let s = scale as u32;
    let centre = (area.x as f32 + area.width as f32 / 12.0) * scale;
    let (x0, x1) = (
        (centre - 12.0 * scale) as u32,
        (centre + 12.0 * scale) as u32,
    );
    let (y0, y1) = (
        (area.y + area.height / 3) * s,
        (area.y + area.height * 2 / 3) * s,
    );
    (y0..y1)
        .map(|y| {
            (x0..x1).map(|x| f32::from(alpha(img, x, y))).sum::<f32>() / 255.0 / scale / opacity
        })
        .collect()
}

fn dump(img: &RasterImage, name: &str) {
    if let Some(dir) = std::env::var_os("FIGGY_TEST_DENSE_DUMP") {
        img.save_png(std::path::PathBuf::from(dir).join(name))
            .expect("dump");
    }
}

/// A dense line's steep flank holds the stroke's width of ink per row, at
/// 1x and 2x, opaque and translucent, thin and thick. Before #1028 a
/// 1.5 px line of a million points read 2.5 px, and at half opacity 5 px.
#[test]
fn dense_flanks_draw_the_stroke_width() {
    let n = 1_000_000;
    let data = sine(n, 0.155);
    let config = bare_config(800, 500, (0.0, (n - 1) as f64), (-0.2, 0.2));
    let area = config.data_area().expect("area").0;
    for (width, opacity) in [(1.5f32, 1.0f32), (1.5, 0.5), (1.0, 1.0), (3.0, 1.0)] {
        let (mut r, id) = line_chart(&config, &data, width, opacity);
        for scale in [1.0f32, 2.0] {
            let img = export(&mut r, id, scale);
            dump(&img, &format!("flank_w{width}_o{opacity}_{scale}x.png"));
            let rows = flank_rows(&img, area, scale, opacity);
            let mean = rows.iter().sum::<f32>() / rows.len() as f32;
            let (least, most) = rows
                .iter()
                .fold((f32::MAX, 0.0f32), |(l, m), &r| (l.min(r), m.max(r)));
            assert!(
                (mean - width).abs() <= 0.1 && least >= width - 0.25 && most <= width + 0.3,
                "{width} px at opacity {opacity}, {scale}x: the flank's rows hold \
                 {least:.2}..{most:.2} px of ink (mean {mean:.2})"
            );
        }
    }
}

/// A translucent line that crosses itself paints the crossing at its own
/// opacity: the largest alpha anywhere is the stroke's, where before #1028
/// the crossing blended the colour twice.
#[test]
fn a_translucent_line_is_not_darker_where_it_crosses_itself() {
    // A bow tie: four points whose middle segments cross.
    let xs = vec![0.0, 10.0, 0.0, 10.0];
    let ys = vec![0.0, 10.0, 10.0, 0.0];
    let config = bare_config(400, 300, (-1.0, 11.0), (-1.0, 11.0));
    for scale in [1.0f32, 2.0] {
        let (mut r, id) = line_chart(&config, &(xs.clone(), ys.clone()), 6.0, 0.5);
        let img = export(&mut r, id, scale);
        dump(&img, &format!("bowtie_{scale}x.png"));
        // Round the crossing, at the plot's middle, away from the ticks.
        let area = config.data_area().expect("area").0;
        let (cx, cy) = (area.x + area.width / 2, area.y + area.height / 2);
        let s = scale as u32;
        let most = ((cy - 30) * s..(cy + 30) * s)
            .flat_map(|y| ((cx - 30) * s..(cx + 30) * s).map(move |x| (x, y)))
            .map(|(x, y)| alpha(&img, x, y))
            .max()
            .unwrap_or(0);
        // Half opacity, within the 8-bit rounding of the blend.
        assert!(
            (126..=129).contains(&most),
            "{scale}x: the crossing reads alpha {most}, the stroke's is 128"
        );
    }
}

/// A sparse opaque line keeps its pieces' own blending: it draws as it does
/// beside a translucent line, which takes the shape, below its rows. The
/// export draws a panel with a shape through its composite, as the screen
/// does, so the two differ only by the composite's rounding: one level.
#[test]
fn a_sparse_opaque_line_draws_as_before() {
    let config = bare_config(600, 400, (0.0, 30.0), (0.0, 10.0));
    let xs: Vec<f64> = (0..31).map(f64::from).collect();
    let ys: Vec<f64> = (0..31)
        .map(|i| 6.0 + 2.0 * (f64::from(i) * 0.7).sin())
        .collect();
    let draw = |translucent_neighbour: bool| {
        let mut r = renderer();
        r.upsert_column("x", &xs).expect("x");
        r.upsert_column("y", &ys).expect("y");
        r.upsert_column("y2", &vec![1.0; xs.len()]).expect("y2");
        let mut series = vec![SeriesConfig::line("line", "x", "y").color(BLUE).width(2.0)];
        if translucent_neighbour {
            series.push(
                SeriesConfig::line("other", "x", "y2")
                    .color(Color { a: 0.5, ..BLUE })
                    .width(2.0),
            );
        }
        let id = r.register_chart(config.clone(), series).expect("chart");
        [1.0f32, 2.0].map(|scale| export(&mut r, id, scale))
    };
    let alone = draw(false);
    let beside = draw(true);
    for (a, b) in alone.iter().zip(&beside) {
        let s = a.width / 600;
        // Every row above the neighbour's (y = 1, near the bottom).
        let area = config.data_area().expect("area").0;
        let bottom = (area.y + area.height * 3 / 4) * s;
        for y in 0..bottom {
            for x in 0..a.width {
                let i = ((y * a.width + x) * 4) as usize;
                let (p, q) = (&a.rgba[i..i + 4], &b.rgba[i..i + 4]);
                assert!(
                    p[3].abs_diff(q[3]) <= 1,
                    "{s}x pixel ({x}, {y}): {p:?} against {q:?}"
                );
            }
        }
    }
}

/// How many pixels of two images differ by more than one level in alpha,
/// or in a premultiplied colour channel (the straight colour of a faint
/// pixel moves by many levels when its alpha rounds the other way).
fn differing(a: &RasterImage, b: &RasterImage) -> usize {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let premultiplied = |p: &[u8], c: usize| f32::from(p[c]) * f32::from(p[3]) / 255.0;
    a.rgba
        .chunks_exact(4)
        .zip(b.rgba.chunks_exact(4))
        .filter(|(p, q)| {
            p[3].abs_diff(q[3]) > 1
                || (0..3).any(|c| (premultiplied(p, c) - premultiplied(q, c)).abs() > 2.0)
        })
        .count()
}

/// The screen's cached display draws a dense and a translucent line as
/// the export does: within one level, the export's panel composite and the
/// screen's being the same draw.
#[test]
fn the_screen_draws_the_shape_as_the_export_does() {
    let n = 200_000;
    let data = sine(n, 0.155);
    let config = bare_config(600, 300, (0.0, (n - 1) as f64), (-0.2, 0.2));
    for opacity in [1.0f32, 0.5] {
        let (mut r, id) = line_chart(&config, &data, 1.5, opacity);
        let screen = shown(&mut r, id);
        let exported = export(&mut r, id, 1.0);
        dump(&screen, &format!("screen_o{opacity}.png"));
        dump(&exported, &format!("export_o{opacity}.png"));
        let over = differing(&screen, &exported);
        assert_eq!(over, 0, "opacity {opacity}: {over} pixels differ");
    }
}

/// A pick on a line finds the same point whether or not the line takes
/// the shape: the shape changes how the line looks only. A sparse opaque
/// line keeps its pieces, the same line at 99% opacity takes the shape.
#[test]
fn picks_find_the_same_points() {
    let n = 200;
    let data = sine(n, 0.155);
    let config = bare_config(600, 300, (0.0, (n - 1) as f64), (-0.2, 0.2));
    let area = config.data_area().expect("area").0;
    let picks = |opacity: f32| {
        let (mut r, id) = line_chart(&config, &data, 2.0, opacity);
        r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
            .expect("picker");
        (0..12usize)
            .map(|k| {
                let i = (k * 37 + 5) % n;
                let x = area.x as f32 + area.width as f32 * i as f32 / (n - 1) as f32;
                let y = area.y as f32 + area.height as f32 * (0.2 - data.1[i] as f32) / 0.4;
                let request = renderer::GpuPickRequest::new([x, y], config.chart_area.0, 1.0, 3.0);
                harness::show_for_pick(&mut r, id, &request);
                match r
                    .chart_mut(id)
                    .expect("pick")
                    .pick_data(request)
                    .expect("pick")
                    .resolve_blocking()
                    .expect("resolve")
                {
                    Some(renderer::PickedData::Point { point_index, .. }) => Some(point_index),
                    _ => None,
                }
            })
            .collect::<Vec<_>>()
    };
    let opaque = picks(1.0);
    assert!(opaque.iter().all(Option::is_some), "{opaque:?}");
    assert_eq!(opaque, picks(0.99));
}
